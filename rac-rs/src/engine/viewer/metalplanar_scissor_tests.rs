use super::*;
use crate::viewer::{view_proj, Camera};

fn cam(eye: [f32; 3], pitch: f32) -> [[f32; 4]; 4] {
	let c = Camera { pos: eye, yaw: 0.7, pitch, tan_half: 0.6, up: [0.0, 0.0, 1.0] };
	view_proj(&c, 1.6, 0.5, 2000.0)
}

/// Every screen point whose ray meets the slab |z - h| <= 0.18 inside the clip volume (NDC z in 0..1) lies in `read_box`.
fn brute_inside(vp: &[[f32; 4]; 4], h: f32, bx: [f64; 4]) -> usize {
	let m: M64 = std::array::from_fn(|c| std::array::from_fn(|r| vp[c][r] as f64));
	let inv = inverse(&m).unwrap();
	let mut hits = 0;
	const N: usize = 97;
	for j in 0..=N {
		for i in 0..=N {
			let (x, y) = (-1.0 + 2.0 * i as f64 / N as f64, -1.0 + 2.0 * j as f64 / N as f64);
			for k in 0..=200 {
				let z = k as f64 / 200.0;
				let p = apply(&inv, [x, y, z, 1.0]);
				let wz = p[2] / p[3];
				if (wz - h as f64).abs() <= 0.18 {
					let (u, v) = (x * 0.5 + 0.5, 0.5 - y * 0.5);
					assert!(u >= bx[0] - 1e-6 && u <= bx[2] + 1e-6 && v >= bx[1] - 1e-6 && v <= bx[3] + 1e-6, "({u}, {v}) at z {z} outside {bx:?}");
					hits += 1;
				}
			}
		}
	}
	hits
}

#[test]
fn inverse_is_the_inverse() {
	let vp = cam([3.0, -2.0, 5.0], -0.3);
	let m: M64 = std::array::from_fn(|c| std::array::from_fn(|r| vp[c][r] as f64));
	let inv = inverse(&m).unwrap();
	for c in 0..4 {
		let col = apply(&m, apply(&inv, std::array::from_fn(|r| if r == c { 1.0 } else { 0.0 })));
		for (r, v) in col.iter().enumerate() {
			assert!((v - if r == c { 1.0 } else { 0.0 }).abs() < 1e-9, "{c} {r} {v}");
		}
	}
	assert!(inverse(&[[0.0; 4]; 4]).is_none());
}

/// A camera looking along a floor: the box runs from the horizon down to the bottom, full width, and holds every slab point.
#[test]
fn level_view_cuts_at_the_horizon() {
	let vp = cam([0.0, 0.0, 3.0], 0.05);
	let bx = read_box(&vp, 1.0).unwrap();
	assert!(bx[0] <= 1e-9 && bx[2] >= 1.0 - 1e-9, "{bx:?}");
	assert!((bx[3] - 1.0).abs() < 1e-9, "{bx:?}");
	assert!(bx[1] > 0.3 && bx[1] < 0.7, "the top sits near the horizon: {bx:?}");
	assert!(brute_inside(&vp, 1.0, bx) > 0);
}

/// Looking down at the floor: the whole screen; looking up away from it: no box (None = whole screen too).
#[test]
fn down_is_whole_screen_and_up_is_none() {
	let vp = cam([0.0, 0.0, 3.0], -1.2);
	let bx = read_box(&vp, 1.0).unwrap();
	assert!(bx[0] <= 1e-9 && bx[1] <= 1e-9 && bx[2] >= 1.0 - 1e-9 && bx[3] >= 1.0 - 1e-9, "{bx:?}");
	assert_eq!(read_box(&cam([0.0, 0.0, 3.0], 1.2), 1.0), None);
}

/// Many cameras: no slab point in the clip volume is ever outside the box.
#[test]
fn box_holds_every_slab_point() {
	for (eye, pitch, h) in [([0.0, 0.0, 3.0], -0.2, 1.0), ([10.0, 5.0, 1.6], 0.3, 1.0), ([-4.0, 2.0, 40.0], -0.6, 0.0), ([0.0, 0.0, 1.5], -0.05, 1.0)] {
		let vp = cam(eye, pitch);
		let Some(bx) = read_box(&vp, h) else { continue };
		brute_inside(&vp, h, bx);
	}
}

/// The level rects: inside each level, each holds the bilinear reads round the box grown by the taps' reach, and level l holds
/// what the mip pass reads to build level l + 1's rect.
#[test]
fn level_rects_cover_reads_and_mips() {
	let dims = [(640u32, 360u32), (320, 180), (160, 90), (80, 45)];
	let bx = [0.25, 0.5, 0.75, 1.0];
	let r = level_rects(bx, &dims);
	assert_eq!(r.len(), 4);
	for (l, (q, &(w, h))) in r.iter().zip(&dims).enumerate() {
		assert!(q[2] >= 1 && q[3] >= 1 && q[0] + q[2] <= w && q[1] + q[3] <= h, "level {l}: {q:?}");
		// The farthest tap: reach = 2^3 * 0.5 + PAD level-0 texels from the box, bilinear.
		let reach = 4.0 + PAD;
		let lo = ((bx[0] - reach / 640.0) * w as f64 - 0.5).floor().max(0.0) as u32;
		assert!(q[0] <= lo, "level {l}: {q:?} lo {lo}");
		assert_eq!(q[1] + q[3], h, "the box reaches the bottom");
	}
	for l in 0..3 {
		let (a, b) = (r[l], r[l + 1]);
		let src_lo = (((b[0] as f64 + 0.5) / dims[l + 1].0 as f64) * dims[l].0 as f64 - 0.5).floor() as u32;
		let src_hi = (((b[0] + b[2] - 1) as f64 + 0.5) / dims[l + 1].0 as f64 * dims[l].0 as f64 - 0.5).floor() as u32 + 1;
		assert!(a[0] <= src_lo && a[0] + a[2] > src_hi, "level {l} feeds {l}+1: {a:?} {b:?}");
	}
	// Whole box: whole levels.
	for (q, &(w, h)) in level_rects([0.0, 0.0, 1.0, 1.0], &dims).iter().zip(&dims) {
		assert_eq!(*q, [0, 0, w, h]);
	}
	// Odd sizes stay inside.
	let odd = [(641u32, 361u32), (320, 180), (160, 90)];
	for (q, &(w, h)) in level_rects([0.9, 0.0, 1.0, 0.1], &odd).iter().zip(&odd) {
		assert!(q[0] + q[2] <= w && q[1] + q[3] <= h && q[2] >= 1 && q[3] >= 1);
	}
}
