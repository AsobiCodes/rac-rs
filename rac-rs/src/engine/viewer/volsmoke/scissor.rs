//! [PC] build 118 C8: the smoke's three passes only where the smoke can be (RAC_C8; GPUCOST.md 3.6). The march (`fs_smoke`) returns
//! `(0, 0, 0, 1)` for every grid texel whose ray hits no volume (`nh == 0`); the CPU bounds each volume's screen box (`march_rects`:
//! the ellipsoid grown by the shader's float error, projected), so the march runs only inside those boxes and the rest of the target
//! is cleared to that same value. The resolve (`fs_resolve`) clamps the history to the 3x3 neighbourhood of the march result: where
//! that neighbourhood is all `(0, 0, 0, 1)` the output is `mix((0,0,0,1), (0,0,0,1), a)` = `(0, 0, 0, 1)` whatever the history held,
//! so it runs only in the boxes grown by one texel (the rest cleared). The apply (`fs_apply`) weights four history texels: all four
//! `(0, 0, 0, 1)` gives rgb 0 and alpha wsum / wsum (1 within the GPU division's few ulps), a blend `picture x a + 0` that the
//! 8 / 10 / 16-bit picture target rounds back to the picture: it runs only over the full-size pixels whose taps reach a box
//! (`Areas::apply`, disjoint: the blend must not be applied twice). A volume reaching the near plane draws the whole target.
//! RAC_C8=0 = today's full-screen passes, RAC_C8=1 = the march only, unset / 2 = all three.

use super::Vol;

/// A rectangle in pixels: x0, y0, x1, y1 (x1 / y1 excluded).
pub(super) type Rect = [u32; 4];

/// RAC_C8 (read once): 0 = the old full-screen passes, 1 = the march in the boxes only, 2 (default) = march, resolve and apply.
pub(super) fn mode() -> u8 {
	static M: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
	*M.get_or_init(|| match std::env::var("RAC_C8").ok().as_deref().map(str::trim) {
		Some("0") => 0,
		Some("1") => 1,
		_ => 2,
	})
}

/// Most areas drawn (more are merged: the cost of an area is a scissor change and a draw).
const MAX_AREAS: usize = 8;

/// Where the three passes draw (`plan`).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Areas {
	/// Grid texels the march draws (disjoint).
	pub march: Vec<Rect>,
	/// Grid texels the resolve draws (the march boxes grown by one texel; may overlap: the resolve does not blend).
	pub resolve: Vec<Rect>,
	/// Full-size pixels the apply draws (disjoint).
	pub apply: Vec<Rect>,
}

/// The box of volume `v` (its ellipsoid as the march tests it, grown by the float error of that test) in grid pixels, or Err(())
/// when it reaches the near plane (draw everything); Ok(None) when no ray of the grid can hit it. `cam` = the shader's `f.cam` rows,
/// `grid` = the march target size, `cap` = `f.march.y` (no ray goes past it).
fn vol_rect(cam: &[[f32; 4]; 4], grid: (u32, u32), cap: f32, v: &Vol) -> Result<Option<Rect>, ()> {
	let c = [v.c[0] as f64, v.c[1] as f64, v.c[2] as f64];
	let r = (v.c[3] as f64).abs();
	let tall = (v.mo[3] as f64).max(1.0);
	if !(c.iter().all(|x| x.is_finite()) && r.is_finite() && tall.is_finite()) {
		return Err(());
	}
	let row = |i: usize| [cam[i][0] as f64, cam[i][1] as f64, cam[i][2] as f64];
	let (eye, fwd, rx, uy) = (row(0), row(1), row(2), row(3));
	let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
	let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
	let (rr, uu) = (dot(rx, rx), dot(uy, uy));
	if !(rr > 0.0 && uu > 0.0) {
		return Err(());
	}
	// The shader's `disc` (f32) errs by a few ulps of |oc|^2: a ray up to ~sqrt(2 k eps) |oc| outside the sphere (squashed space) can
	// count as a hit. 0.004 |oc| covers k = 128 ulps; 1 % + 1 cm on the radius.
	let dist = dot(sub(c, eye), sub(c, eye)).sqrt();
	let rg = r * 1.01 + 0.004 * dist + 0.01;
	let (mut zmin, mut zmax) = (f64::MAX, f64::MIN);
	let (mut nx0, mut nx1, mut ny0, mut ny1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
	for k in 0..8 {
		let s = |bit: usize| if k & bit != 0 { 1.0 } else { -1.0 };
		let p = [c[0] + s(1) * rg, c[1] + s(2) * rg, c[2] + s(4) * rg * tall];
		let rel = sub(p, eye);
		let z = dot(rel, fwd);
		(zmin, zmax) = (zmin.min(z), zmax.max(z));
		if z > 0.0 {
			let (nx, ny) = (dot(rel, rx) / (z * rr), dot(rel, uy) / (z * uu));
			(nx0, nx1, ny0, ny1) = (nx0.min(nx), nx1.max(nx), ny0.min(ny), ny1.max(ny));
		}
	}
	// Every hit lies at a view depth > 0.1 (`t0 = max(e.x, 0.1)`) and < the cap (`t1 = min(e.y, t_end)`); margins for the f32 roots.
	if zmax < 0.05 || zmin > cap as f64 * 1.001 + 0.05 {
		return Ok(None);
	}
	if zmin < 0.05 {
		return Err(());
	}
	let (w, h) = (grid.0 as f64, grid.1 as f64);
	// Pixel centre p + 0.5 maps to n = (p + 0.5) 2 / w - 1 (x), 1 - (p + 0.5) 2 / h (y): two pixels of margin for the f32 mapping.
	let px = |n: f64| (n + 1.0) * w * 0.5 - 0.5;
	let py = |n: f64| (1.0 - n) * h * 0.5 - 0.5;
	let (x0, x1, y0, y1) = (px(nx0).floor() - 2.0, px(nx1).ceil() + 3.0, py(ny1).floor() - 2.0, py(ny0).ceil() + 3.0);
	let cl = |v: f64, m: f64| v.clamp(0.0, m) as u32;
	let rect = [cl(x0, w), cl(y0, h), cl(x1, w), cl(y1, h)];
	Ok((rect[0] < rect[2] && rect[1] < rect[3]).then_some(rect))
}

/// The march boxes of `vols` (one per volume that can be hit), or None = the whole grid.
pub(super) fn march_rects(cam: &[[f32; 4]; 4], grid: (u32, u32), cap: f32, vols: &[Vol]) -> Option<Vec<Rect>> {
	let mut out = Vec::with_capacity(vols.len());
	for v in vols.iter().take(64) {
		match vol_rect(cam, grid, cap, v) {
			Err(()) => return None,
			Ok(Some(r)) => out.push(r),
			Ok(None) => {}
		}
	}
	Some(out)
}

fn union(a: Rect, b: Rect) -> Rect {
	[a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

fn overlap(a: Rect, b: Rect) -> bool {
	a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

fn area(a: Rect) -> u64 {
	(a[2] - a[0]) as u64 * (a[3] - a[1]) as u64
}

/// Grid box `r` grown by one texel (the resolve's 3x3 neighbourhood), clamped to the grid.
fn grow(r: Rect, grid: (u32, u32)) -> Rect {
	[r[0].saturating_sub(1), r[1].saturating_sub(1), (r[2] + 1).min(grid.0), (r[3] + 1).min(grid.1)]
}

/// The full-size pixels whose four apply taps (`smoke_taps`: grid texel floor(pos / (2 div) - 0.5) and the next) can reach grid box
/// `g`: pixel x needs one of them in [g0, g1 - 1], i.e. x >= (g0 - 0.5) 2 div - 0.5 and x < (g1 + 0.5) 2 div - 0.5.
fn foot(g: Rect, div: u32, size: (u32, u32)) -> Rect {
	let s = 2 * div.max(1);
	[g[0].saturating_sub(1) * s, g[1].saturating_sub(1) * s, ((g[2] + 1) * s).min(size.0), ((g[3] + 1) * s).min(size.1)]
}

/// The three passes' areas from the march boxes (`march_rects`): boxes whose apply areas overlap are merged (so the apply never
/// blends a pixel twice), then the closest pairs until at most `MAX_AREAS` are left. `grid` = the march target, `size` = the
/// picture, `div` = the grid's divisor of the half-size grid.
pub(super) fn plan(mut boxes: Vec<Rect>, grid: (u32, u32), size: (u32, u32), div: u32) -> Areas {
	let ap = |r: Rect| foot(grow(r, grid), div, size);
	loop {
		let mut merged = false;
		'scan: for i in 0..boxes.len() {
			for j in i + 1..boxes.len() {
				if overlap(ap(boxes[i]), ap(boxes[j])) {
					boxes[i] = union(boxes[i], boxes[j]);
					boxes.swap_remove(j);
					merged = true;
					break 'scan;
				}
			}
		}
		if merged {
			continue;
		}
		if boxes.len() <= MAX_AREAS {
			break;
		}
		// Too many: merge the pair whose union is smallest, then check the overlaps again.
		let mut best = (u64::MAX, 0, 1);
		for i in 0..boxes.len() {
			for j in i + 1..boxes.len() {
				let a = area(union(boxes[i], boxes[j]));
				if a < best.0 {
					best = (a, i, j);
				}
			}
		}
		boxes[best.1] = union(boxes[best.1], boxes[best.2]);
		boxes.swap_remove(best.2);
	}
	let resolve = boxes.iter().map(|&r| grow(r, grid)).collect();
	let apply = boxes.iter().map(|&r| ap(r)).filter(|r| r[0] < r[2] && r[1] < r[3]).collect();
	Areas { march: boxes, resolve, apply }
}

/// Whether a blend `picture x (1 +- a few ulps of f32) + 0` rounds back to the picture in `format` (8 / 10 / 16-bit and the small
/// floats: the change is far below half a step). A 32-bit float picture would keep it: the apply then draws the whole picture.
pub(super) fn apply_exact(format: wgpu::TextureFormat) -> bool {
	use wgpu::TextureFormat as F;
	matches!(format, F::Rgba8Unorm | F::Rgba8UnormSrgb | F::Bgra8Unorm | F::Bgra8UnormSrgb | F::Rgb10a2Unorm | F::Rgba16Float | F::Rgba16Unorm | F::Rg11b10Ufloat)
}

/// One pass drawing the full-screen triangle, over `rects` only (scissored) or the whole target (None).
#[allow(clippy::too_many_arguments)]
pub(super) fn pass(enc: &mut wgpu::CommandEncoder, label: &str, target: &wgpu::TextureView, pipeline: &wgpu::RenderPipeline, g: &wgpu::BindGroup, load: wgpu::LoadOp<wgpu::Color>, rects: Option<&[Rect]>) {
	let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
		label: Some(label),
		color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: target, resolve_target: None, depth_slice: None, ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } })],
		depth_stencil_attachment: None,
		timestamp_writes: crate::viewer::passtime::rw(label),
		occlusion_query_set: None,
		multiview_mask: None,
	});
	p.set_pipeline(pipeline);
	p.set_bind_group(0, g, &[]);
	match rects {
		None => p.draw(0..3, 0..1),
		Some(list) => {
			for r in list.iter().filter(|r| r[0] < r[2] && r[1] < r[3]) {
				p.set_scissor_rect(r[0], r[1], r[2] - r[0], r[3] - r[1]);
				p.draw(0..3, 0..1);
			}
		}
	}
}

/// The clear value of a target the march / resolve draw only in part: what they return where no smoke is.
pub(super) const EMPTY: wgpu::Color = wgpu::Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };

#[cfg(test)]
#[path = "scissor_tests.rs"]
mod tests;
