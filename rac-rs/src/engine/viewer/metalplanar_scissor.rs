//! [PC] build 118 C5: the planar floor mirror (metalplanar.rs) drawn only where the level pass can read it.
//!
//! The one reader of the planar colour is the level pass (metalenv.rs `entries_for(true)`, binding 9; every other pass binds a 1 x 1
//! stand-in): metalfx.wgsl `metal_planar_w` lets a metal pixel read it only when its point p lies within 3 x MK_PL_TOL (0.18) of the
//! mirror height (and the camera is above it: `Floors::pick` needs eye.z > h + 0.3); `metal_planar` then reads, at p's own screen
//! uv (u.view_proj), level 0 bilinear and four taps `exp2(lod) * 0.5` level-0 texels away at a trilinear lod <= the top level. So
//! every texel ever read lies in the screen box of (the view frustum cut by the slab |z - h| <= 0.18) grown by the taps' reach and
//! the bilinear footprints of each level, and of the mip passes (metalenv.rs `fs_mip`: one bilinear read of the level below at the
//! texel centre) that build them. `read_box` is that screen box (exact: the frustum is the hull of its 8 corners, so slab ∩ frustum
//! is a convex polytope whose vertices are the corners inside the slab plus the frustum edges' crossings of the slab planes; the
//! projection of a convex polytope is the hull of its vertices' projections), `level_rects` the texel rect each planar level must
//! hold. The mirror draw and the contact pass (metalcontact.rs: per-pixel, its own depth texel only) need level 0's rect, mip pass m
//! level m's. Outside a rect the target keeps its clear (LoadOp::Clear clears the whole attachment, scissor or not), never read.
//! Anything unclear (the matrix not invertible, a corner at infinity or behind the eye, nothing of the slab in view) = None = the
//! whole target, as before. `RAC_C5=0`: never a rect (today's passes).

use std::sync::OnceLock;

/// The slab half-height `metal_planar_w` lets through (3 x MK_PL_TOL = 0.18) plus slack for f32 interpolation of p.
pub(super) const SLAB: f64 = 0.18 + 0.02;
/// Slack in level-0 texels round the projected box: a pixel centre outside a triangle (MSAA, p extrapolated), jitter, rounding.
/// The render size is never smaller than the planar target (metal_detail.rs `planar_size`), so a render pixel is at most a texel.
pub(super) const PAD: f64 = 3.0;

/// `RAC_C5=0` = no scissor (today's path); read once.
pub(super) fn enabled() -> bool {
	static ON: OnceLock<bool> = OnceLock::new();
	*ON.get_or_init(|| std::env::var("RAC_C5").map_or(true, |v| v.trim() != "0"))
}

type M64 = [[f64; 4]; 4];

/// Column-major `m` (m[c][r], WGSL) times (x, y, z, w).
fn apply(m: &M64, p: [f64; 4]) -> [f64; 4] {
	std::array::from_fn(|r| (0..4).map(|c| m[c][r] * p[c]).sum())
}

/// The inverse of a column-major 4 x 4 (Gauss-Jordan with partial pivoting, f64); None when singular.
fn inverse(m: &M64) -> Option<M64> {
	// Row-major a[r][c] | identity.
	let mut a: [[f64; 8]; 4] = std::array::from_fn(|r| std::array::from_fn(|c| if c < 4 { m[c][r] } else if c - 4 == r { 1.0 } else { 0.0 }));
	let scale = m.iter().flatten().fold(0.0f64, |s, v| s.max(v.abs()));
	if !(scale.is_finite() && scale > 0.0) {
		return None;
	}
	for col in 0..4 {
		let piv = (col..4).max_by(|&x, &y| a[x][col].abs().total_cmp(&a[y][col].abs()))?;
		if a[piv][col].abs() <= scale * 1e-12 {
			return None;
		}
		a.swap(col, piv);
		let d = a[col][col];
		for v in a[col].iter_mut() {
			*v /= d;
		}
		for r in 0..4 {
			if r != col {
				let f = a[r][col];
				if f != 0.0 {
					let row = a[col];
					for (v, s) in a[r].iter_mut().zip(row) {
						*v -= f * s;
					}
				}
			}
		}
	}
	// Back to column-major: inv[c][r] = a[r][4 + c].
	Some(std::array::from_fn(|c| std::array::from_fn(|r| a[r][4 + c])))
}

/// The screen-uv box [u0, v0, u1, v1] (u right, v down, 0..1) where a level pixel can read the planar mirror about height `h` this
/// frame (see the module doc); `vp` = the level pass's view-projection (u.view_proj). None = whole screen.
pub(super) fn read_box(vp: &[[f32; 4]; 4], h: f32) -> Option<[f64; 4]> {
	let m: M64 = std::array::from_fn(|c| std::array::from_fn(|r| vp[c][r] as f64));
	let inv = inverse(&m)?;
	// The frustum's corners in world space: NDC x, y in -1..1, z in 0..1 (wgpu's clip volume).
	let mut corners = [[0.0f64; 3]; 8];
	let mut sign = 0.0f64;
	for (i, c) in corners.iter_mut().enumerate() {
		let ndc = [if i & 1 == 0 { -1.0 } else { 1.0 }, if i & 2 == 0 { -1.0 } else { 1.0 }, if i & 4 == 0 { 0.0 } else { 1.0 }, 1.0];
		let p = apply(&inv, ndc);
		if !(p[3].is_finite() && p[3].abs() > 1e-12) || (sign != 0.0 && p[3].signum() != sign) {
			return None;
		}
		sign = p[3].signum();
		*c = [p[0] / p[3], p[1] / p[3], p[2] / p[3]];
		if !c.iter().all(|v| v.is_finite()) {
			return None;
		}
	}
	let (lo, hi) = (h as f64 - SLAB, h as f64 + SLAB);
	let mut verts: Vec<[f64; 3]> = corners.iter().copied().filter(|c| c[2] >= lo && c[2] <= hi).collect();
	// The 12 edges: corner pairs differing in one index bit.
	for a in 0..8usize {
		for bit in [1usize, 2, 4] {
			let b = a | bit;
			if b == a {
				continue;
			}
			let (p, q) = (corners[a], corners[b]);
			for zp in [lo, hi] {
				let (dp, dq) = (p[2] - zp, q[2] - zp);
				if (dp < 0.0 && dq > 0.0) || (dp > 0.0 && dq < 0.0) {
					let t = dp / (dp - dq);
					verts.push([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, zp]);
				}
			}
		}
	}
	if verts.is_empty() {
		return None;
	}
	let mut bx = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
	for v in verts {
		let c = apply(&m, [v[0], v[1], v[2], 1.0]);
		if !(c[3].is_finite() && c[3] > 0.0) {
			return None;
		}
		let (u, w) = ((c[0] / c[3]).clamp(-1.0, 1.0) * 0.5 + 0.5, 0.5 - (c[1] / c[3]).clamp(-1.0, 1.0) * 0.5);
		bx = [bx[0].min(u), bx[1].min(w), bx[2].max(u), bx[3].max(w)];
	}
	bx.iter().all(|v| v.is_finite()).then_some(bx)
}

/// One axis: the texel span [a, b] (inclusive, level size `n`) a bilinear read at any uv in [u0, u1] touches, one texel of slack
/// each side, clamped.
fn span(u0: f64, u1: f64, n: u32) -> (i64, i64) {
	let n = n.max(1) as f64;
	let a = (u0 * n - 0.5).floor() as i64 - 1;
	let b = (u1 * n - 0.5).floor() as i64 + 2;
	(a.max(0), b.min(n as i64 - 1))
}

/// The texel rect [x, y, w, h] of every planar level (`dims`, level 0 first; the shader's top level = the last) that the level
/// shader's reads inside the screen box `bx` (`read_box`) and the mip passes building the levels it reads can touch.
pub(super) fn level_rects(bx: [f64; 4], dims: &[(u32, u32)]) -> Vec<[u32; 4]> {
	let Some(&(w0, h0)) = dims.first() else { return Vec::new() };
	let top = dims.len() - 1;
	// The taps' reach: exp2(lod) * 0.5 level-0 texels, lod <= top; plus PAD.
	let reach = 2f64.powi(top as i32) * 0.5 + PAD;
	let (u0, u1) = (bx[0] - reach / w0.max(1) as f64, bx[2] + reach / w0.max(1) as f64);
	let (v0, v1) = (bx[1] - reach / h0.max(1) as f64, bx[3] + reach / h0.max(1) as f64);
	let mut need: Vec<((i64, i64), (i64, i64))> = dims.iter().map(|&(w, h)| (span(u0, u1, w), span(v0, v1, h))).collect();
	// Top down: level l also holds what `fs_mip` reads to build level l + 1's needed texels (the texel centres, bilinear).
	for l in (0..top).rev() {
		let ((xa, xb), (ya, yb)) = need[l + 1];
		let (w1, h1) = dims[l + 1];
		let (w, h) = dims[l];
		let x = span((xa as f64 + 0.5) / w1.max(1) as f64, (xb as f64 + 0.5) / w1.max(1) as f64, w);
		let y = span((ya as f64 + 0.5) / h1.max(1) as f64, (yb as f64 + 0.5) / h1.max(1) as f64, h);
		let cur = &mut need[l];
		*cur = ((cur.0 .0.min(x.0), cur.0 .1.max(x.1)), (cur.1 .0.min(y.0), cur.1 .1.max(y.1)));
	}
	need.iter()
		.zip(dims)
		.map(|(&((xa, xb), (ya, yb)), &(w, h))| {
			// Never empty: a clamped-away span keeps one texel (the rect is then unread anyway).
			let (xa, ya) = (xa.min(w.max(1) as i64 - 1).max(0), ya.min(h.max(1) as i64 - 1).max(0));
			let (xb, yb) = (xb.max(xa), yb.max(ya));
			[xa as u32, ya as u32, (xb - xa + 1) as u32, (yb - ya + 1) as u32]
		})
		.collect()
}

/// The rects for this frame (None = whole targets): `vp` the level pass's view-projection, `h` the mirror height, `dims` the planar
/// levels' sizes. None when switched off (`RAC_C5=0`) or when `read_box` has no box.
pub(super) fn rects(vp: &[[f32; 4]; 4], h: f32, dims: &[(u32, u32)]) -> Option<Vec<[u32; 4]>> {
	if !enabled() {
		return None;
	}
	let bx = read_box(vp, h)?;
	let r = level_rects(bx, dims);
	(r.len() == dims.len()).then_some(r)
}

#[cfg(test)]
#[path = "metalplanar_scissor_tests.rs"]
mod tests;
