//! [PC] b134 MV: the Enhanced lava's plane in the upscaler inputs (motion.wgsl `lava_depth`). The lava surface (viewer/lavafx) is
//! drawn in the post chain over the top of each lava box, where the scene depth may be the lava's BED (lava that writes no depth):
//! the camera motion vectors and the depth the upscalers (DLSS / DLAA / FSR) and frame generation get were then those of the bed
//! below, so the crust smeared under a moving camera (wrong parallax). The motion pass now intersects each pixel's view ray with
//! the boxes' tops and, where the plane is in front of the scene depth inside a box, reprojects (and reports) the plane's point,
//! the rule lavafx.wgsl draws its surface by. Game-neutral: it knows only the lava boxes the frame drew (gpu/draw/pass_post.rs).
//! Nothing set (no Enhanced lava drawn this frame: Original, Lighting Classic, under water, no box) = count 0 = the old vectors.
//! Split view: the boxes come only from lava the frame drew, which hangs on `lavafx::gpu::wanted` = `splitview::fx`.

use super::M4;

/// The most boxes the motion pass reads (= what lavafx draws, `lavafx::MAX_BOX`).
pub const MAX: usize = 6;

/// The rows of motion.wgsl `U.lava`: per box (min x, min y, max x, max y), (top, -, -, -); and the box count (`U.lava_n.x`).
pub type Rows = ([[f32; 4]; 2 * MAX], f32);

/// The boxes the motion pass reads for an eye at `eye`: finite, non-empty, the eye above the top (lavafx's own rule), not farther
/// than lavafx's `FAR` x its view scale in plan, the nearest `MAX`; duplicates once. Boxes are (min x, y, z, max x, y, z), z up, the top = max z.
pub fn rows(boxes: &[[f32; 6]], eye: [f32; 3], far: f32, grow: (f32, f32)) -> Rows {
	let mut on: Vec<(f32, [f32; 6])> = Vec::with_capacity(boxes.len());
	for b in boxes {
		let top = b[5];
		if ![b[0], b[1], b[3], b[4], top].iter().all(|x| x.is_finite()) || b[3] <= b[0] || b[4] <= b[1] || eye[2] <= top + 0.05 {
			continue;
		}
		if on.iter().any(|o| o.1[0] == b[0] && o.1[1] == b[1] && o.1[3] == b[3] && o.1[4] == b[4] && o.1[5] == top) {
			continue;
		}
		// [b135 U] RV134 A n3: lavafx's own pick (`lavafx.rs plan`): the 3D distance to the box GROWN by the light's reach and height
		// (`grow` = the style's reach, height), so both passes take the same nearest boxes (lavafx's screen test is not repeated here).
		let lo = [b[0] - grow.0, b[1] - grow.0, top - 0.2];
		let hi = [b[3] + grow.0, b[4] + grow.0, top + grow.1.max(3.0)];
		let q: [f32; 3] = std::array::from_fn(|i| (lo[i] - eye[i]).max(eye[i] - hi[i]).max(0.0));
		let d = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt();
		// [b136 L3] RV135 m3: lavafx's cut, `far` x the view scale over this box (a sea seen from a cliff keeps its far rows).
		if d <= far * crate::viewer::lavafx::view_scale(eye[2] - top) {
			on.push((d, *b));
		}
	}
	on.sort_by(|a, b| a.0.total_cmp(&b.0));
	on.truncate(MAX);
	let mut r = [[0.0; 4]; 2 * MAX];
	for (i, (_, b)) in on.iter().enumerate() {
		r[2 * i] = [b[0], b[1], b[3], b[4]];
		r[2 * i + 1] = [b[5], 0.0, 0.0, 0.0];
	}
	(r, on.len() as f32)
}

/// CPU twin of motion.wgsl `lava_depth`: the depth the motion pass uses at pixel centre `uv` (render UV, y down) whose scene depth
/// is `d` (0 near .. 1 far), with `inv` the jittered inverse world matrix and `cur` the plain one (depth does not move with jitter).
pub fn lava_depth(inv: &M4, cur: &M4, lava: &Rows, uv: [f32; 2], d: f32) -> f32 {
	let mul = |m: &M4, v: [f32; 4]| -> [f32; 4] { std::array::from_fn(|r| m[0][r] * v[0] + m[1][r] * v[1] + m[2][r] * v[2] + m[3][r] * v[3]) };
	let n = [uv[0] * 2.0 - 1.0, 1.0 - uv[1] * 2.0];
	let (a, b) = (mul(inv, [n[0], n[1], 0.0, 1.0]), mul(inv, [n[0], n[1], 1.0, 1.0]));
	let (p0, p1) = ([a[0] / a[3], a[1] / a[3], a[2] / a[3]], [b[0] / b[3], b[1] / b[3], b[2] / b[3]]);
	let mut best = d;
	for i in 0..(lava.1 as usize).min(MAX) {
		let (lo, top) = (lava.0[2 * i], lava.0[2 * i + 1][0]);
		let dz = p1[2] - p0[2];
		if p0[2] <= top || dz >= -1e-6 {
			continue;
		}
		let t = (top - p0[2]) / dz;
		if !(0.0..=1.0).contains(&t) {
			continue;
		}
		let p = [p0[0] + t * (p1[0] - p0[0]), p0[1] + t * (p1[1] - p0[1]), top];
		if p[0] < lo[0] || p[0] > lo[2] || p[1] < lo[1] || p[1] > lo[3] {
			continue;
		}
		let c = mul(cur, [p[0], p[1], p[2], 1.0]);
		if c[3] <= 1e-6 {
			continue;
		}
		best = best.min(c[2] / c[3]);
	}
	best
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::viewer::projection::{view_proj, RETAIL_FAR, RETAIL_NEAR, TAN_HALF_FOV};
	use crate::viewer::Camera;

	fn mul(m: &M4, v: [f32; 4]) -> [f32; 4] {
		std::array::from_fn(|r| m[0][r] * v[0] + m[1][r] * v[1] + m[2][r] * v[2] + m[3][r] * v[3])
	}

	/// The default lava style's (reach, height): `looks::LavaStyle::DEFAULT`.
	const GROW: (f32, f32) = (5.0, 7.0);
	const POOL: [f32; 6] = [10.0, -10.0, -5.0, 40.0, 10.0, 0.0];

	#[test]
	fn rows_keep_the_nearest_boxes_the_eye_is_above() {
		let below = [0.0, 0.0, -5.0, 5.0, 5.0, 20.0];
		let far = [1000.0, 0.0, -1.0, 1010.0, 5.0, 0.0];
		let (r, n) = rows(&[POOL, below, far, POOL], [0.0, 0.0, 3.0], 240.0, GROW);
		assert_eq!(n, 1.0, "eye below the top, beyond far and the duplicate are dropped");
		assert_eq!(r[0], [10.0, -10.0, 40.0, 10.0]);
		assert_eq!(r[1][0], 0.0);
		let many: Vec<[f32; 6]> = (0..9).map(|i| [10.0 * i as f32, 0.0, -1.0, 10.0 * i as f32 + 5.0, 5.0, 0.0]).collect();
		let (r, n) = rows(&many, [100.0, 0.0, 3.0], 240.0, GROW);
		assert_eq!(n, MAX as f32);
		assert_eq!(r[0][0], 80.0, "the nearest first");
		assert!(rows(&[[f32::NAN, 0.0, 0.0, 1.0, 1.0, 0.0]], [0.0; 3], 240.0, GROW).1 == 0.0);
	}

	/// A pixel that sees the bed through lava that wrote no depth gets the plane's depth; a wall in front keeps its own; outside the
	/// box or with no box nothing changes; the plane's depth is exactly where the camera draws the plane's point.
	#[test]
	fn the_plane_replaces_a_bed_behind_it_only() {
		let cam = Camera { pos: [0.0, 0.0, 3.0], yaw: 0.0, pitch: -0.3, tan_half: TAN_HALF_FOV, up: [0.0, 0.0, 1.0] };
		let vp = view_proj(&cam, 16.0 / 9.0, RETAIL_NEAR, RETAIL_FAR);
		let inv = crate::viewer::mirror::inverse(&vp).expect("inverse");
		let lava = rows(&[POOL], cam.pos, 240.0, GROW);
		let on_plane = [20.0, 2.0, 0.0, 1.0];
		let c = mul(&vp, on_plane);
		let (uv, plane_d) = ([0.5 + 0.5 * c[0] / c[3], 0.5 - 0.5 * c[1] / c[3]], c[2] / c[3]);
		let bed = mul(&vp, [20.0 * 1.2, 2.0 * 1.2, -3.0 * 0.2 - 0.0, 1.0]);
		let bed_d = (bed[2] / bed[3]).max(plane_d + 1e-4);
		let got = lava_depth(&inv, &vp, &lava, uv, bed_d);
		assert!((got - plane_d).abs() < 1e-5, "bed behind the plane -> the plane: {got} vs {plane_d}");
		let wall_d = plane_d - 1e-3;
		assert_eq!(lava_depth(&inv, &vp, &lava, uv, wall_d), wall_d, "something in front keeps its depth");
		assert_eq!(lava_depth(&inv, &vp, &(lava.0, 0.0), uv, bed_d), bed_d, "no box: unchanged");
		let off = mul(&vp, [20.0, 30.0, 0.0, 1.0]);
		let uv_off = [0.5 + 0.5 * off[0] / off[3], 0.5 - 0.5 * off[1] / off[3]];
		assert_eq!(lava_depth(&inv, &vp, &lava, uv_off, 0.9999), 0.9999, "outside the box: unchanged");
	}
}
