//! Tests of `crater_shape.rs`: walkable walls over many craters, the irregular outline and lopsided depth (the user's "less
//! symmetrical"), the depths (the user's "deeper", "shallow as hell"), the rounded-cone bowl, continuity, the reach, and the same shape from the same centre.

use super::*;

/// Crater centres spread like a level's (deterministic).
fn centres(n: usize) -> Vec<(f32, f32)> {
	(0..n as u32).map(|i| ((mix(i * 2 + 1) % 200_000) as f32 * 0.01 - 1000.0, (mix(i * 2 + 2) % 200_000) as f32 * 0.01 - 1000.0)).collect()
}

fn one(ax: f32, ay: f32, r: f32, d: f32, x: f32, y: f32) -> f32 {
	dz([(ax, ay, r, d)], x, y)
}

#[test]
fn crater_shape_walls_stay_walkable() {
	// The game walks ground up to 50 degrees; the shape keeps every wall and rim under 45.5 (SLOPE_K's promise, margin for rounding).
	let lim = 45.5f32.to_radians().tan();
	let mut worst = (0.0f32, 0.0f32, 0.0f32);
	for (i, (ax, ay)) in centres(40).into_iter().enumerate() {
		let r = [0.4f32, 0.8, 1.2, 1.6, 2.4][i % 5];
		let d = (SLOPE_K * r).min(MAX_DEPTH);
		let h = 0.004 * r;
		for ri in 1..=60 {
			let rr = RIM_OUT * r * ri as f32 / 60.0;
			for ti in 0..96 {
				let a = ti as f32 * (std::f32::consts::TAU / 96.0);
				let (x, y) = (ax + rr * a.cos(), ay + rr * a.sin());
				let gx = (one(ax, ay, r, d, x + h, y) - one(ax, ay, r, d, x - h, y)) / (2.0 * h);
				let gy = (one(ax, ay, r, d, x, y + h) - one(ax, ay, r, d, x, y - h)) / (2.0 * h);
				let g = (gx * gx + gy * gy).sqrt();
				if g > worst.0 {
					worst = (g, r, rr / r);
				}
			}
		}
	}
	assert!(worst.0 <= lim, "steepest {:.1} deg (R {}, at {:.2} R)", worst.0.atan().to_degrees(), worst.1, worst.2);
	assert!(worst.0 >= 40.0f32.to_radians().tan(), "the walls should be far steeper than the old 30 degree bowls: {}", worst.0);
}

#[test]
fn crater_shape_is_deeper_than_the_old_bowls() {
	// The old kinds were D 0.22 / 0.32 / 0.40 m at R 0.8 / 1.2 / 1.6; at SLOPE_K the new ones go about 1.9 to 2.1 times as deep.
	for (r, old) in [(0.8f32, 0.22f32), (1.2, 0.32), (1.6, 0.40)] {
		let d = (SLOPE_K * r).min(MAX_DEPTH);
		assert!(d >= 1.85 * old, "R {r}: {d} m vs the old {old} m");
		assert_eq!(one(10.0, 20.0, r, d, 10.0, 20.0), -d, "centre = -D");
	}
}

#[test]
fn crater_shape_outline_and_depth_are_not_round() {
	for (ax, ay) in centres(30) {
		let (r, d) = (1.2f32, SLOPE_K * 1.2);
		// The bowl's edge per direction (first radius where the bowl ends), and the depth half way out.
		let (mut emin, mut emax, mut hmin, mut hmax) = (f32::MAX, 0.0f32, f32::MAX, f32::MIN);
		for ti in 0..72 {
			let a = ti as f32 * (std::f32::consts::TAU / 72.0);
			let (c, s) = (a.cos(), a.sin());
			let edge = (1..=400).map(|k| k as f32 * r / 400.0).find(|&t| parts(ax, ay, r, d, ax + t * c, ay + t * s).0 >= 0.0).unwrap_or(r);
			emin = emin.min(edge);
			emax = emax.max(edge);
			let half = parts(ax, ay, r, d, ax + 0.45 * r * c, ay + 0.45 * r * s).0;
			hmin = hmin.min(half);
			hmax = hmax.max(half);
		}
		assert!(emin >= (1.0 - OUTLINE) * r - 0.01 && emax <= r + 0.01, "the edge stays between (1 - OUTLINE) R and R: {emin}..{emax}");
		assert!(emax - emin >= 0.05 * r, "({ax}, {ay}): the edge is nearly round: {emin}..{emax}");
		assert!(hmax - hmin >= 0.08 * d, "({ax}, {ay}): the bowl is nearly even: {hmin}..{hmax}");
	}
}

#[test]
fn crater_shape_rim_is_lumpy_and_rises_from_the_wall() {
	let (ax, ay, r) = (3.0f32, -7.0f32, 1.2f32);
	let d = SLOPE_K * r;
	let crest = |a: f32| (0..200).map(|k| RIM_IN * r + (RIM_OUT - RIM_IN) * r * k as f32 / 200.0).map(|t| one(ax, ay, r, d, ax + t * a.cos(), ay + t * a.sin())).fold(f32::MIN, f32::max);
	let tops: Vec<f32> = (0..36).map(|i| crest(i as f32 * (std::f32::consts::TAU / 36.0))).collect();
	let (lo, hi) = tops.iter().fold((f32::MAX, f32::MIN), |(l, h), &t| (l.min(t), h.max(t)));
	assert!(hi <= rim_height(r) + 1e-5 && hi >= 0.6 * rim_height(r), "crest {hi} of {}", rim_height(r));
	assert!(lo <= 0.8 * hi, "the rim is nearly even: {lo}..{hi}");
	// No crease: the profile along a ray changes slope smoothly through the bowl's edge (the old shape's "ring" line).
	for i in 0..8 {
		let a = i as f32 * 0.785;
		let f = |t: f32| one(ax, ay, r, d, ax + t * a.cos(), ay + t * a.sin());
		let h = 0.002;
		let mut prev = (f(0.5 * r + h) - f(0.5 * r - h)) / (2.0 * h);
		for k in 1..400 {
			let t = 0.5 * r + 0.75 * r * k as f32 / 400.0;
			let g = (f(t + h) - f(t - h)) / (2.0 * h);
			assert!((g - prev).abs() < 0.05, "a kink at {:.3} R along {a}: slope {prev} -> {g}", t / r);
			prev = g;
		}
	}
}

#[test]
fn crater_shape_has_no_jumps() {
	let list = [(0.0f32, 0.0f32, 1.2f32, 0.62f32), (1.4, 0.3, 0.8, 0.41), (-0.9, 1.1, 1.6, 0.83)];
	for j in 0..20 {
		let y = -2.0 + 0.2 * j as f32;
		let mut prev = dz(list, -3.5, y);
		for i in 1..4000 {
			let x = -3.5 + 7.0 * i as f32 / 4000.0;
			let z = dz(list, x, y);
			assert!((z - prev).abs() < 0.004, "a jump at ({x}, {y}): {prev} -> {z}");
			assert!(z >= -MAX_DEPTH - 1e-6);
			prev = z;
		}
	}
}

#[test]
fn crater_shape_bowl_is_a_rounded_cone() {
	// 1 at the centre, 0 at the edge, falling all the way; the slope starts and ends flat, is continuous (no ring in the light) and
	// holds its steepest over the wall.
	assert_eq!(bowl_frac(0.0), 1.0);
	assert!(bowl_frac(1.0).abs() < 1e-6);
	let k = 1.0 / (1.0 - 0.5 * (FLOOR + LIP));
	let h = 1e-3f32;
	let slope = |s: f32| (bowl_frac(s - h) - bowl_frac(s + h)) / (2.0 * h);
	let mut prev = slope(h);
	assert!(prev.abs() < 0.01 && slope(1.0 - h).abs() < 0.01, "flat floor centre and lip");
	for i in 1..1000 {
		let s = i as f32 / 1000.0;
		assert!(bowl_frac(s) < bowl_frac(s - 1e-3) + 1e-6, "falls at {s}");
		let g = slope(s);
		assert!(g <= k + 1e-3 && (g - prev).abs() < 0.02, "slope {prev} -> {g} at {s}");
		prev = g;
	}
	for s in [FLOOR + 0.01, 0.5, 1.0 - LIP - 0.01] {
		assert!((slope(s) - k).abs() < 2e-3, "straight wall at {s}: {}", slope(s));
	}
}

#[test]
fn crater_shape_reach_and_identity() {
	let (ax, ay, r, d) = (5.0f32, 5.0f32, 1.0f32, 0.45f32);
	for ti in 0..64 {
		let a = ti as f32 * (std::f32::consts::TAU / 64.0);
		assert_eq!(parts(ax, ay, r, d, ax + RIM_OUT * r * a.cos(), ay + RIM_OUT * r * a.sin()), (0.0, 0.0), "untouched from RIM_OUT R");
	}
	assert_eq!(Shape::of(1.5, -2.25), Shape::of(1.5, -2.25), "same centre, same shape");
	assert_ne!(Shape::of(1.5, -2.25), Shape::of(1.5, -2.2500002), "another centre, another shape");
	assert_eq!(dz(std::iter::empty(), 1.0, 1.0), 0.0);
	for h in [0u32, 1, 0x7fff, 0x8000, 0xffff, 0x8000_ffff, 0xffff_ffff, 0x1234_5678] {
		let [c, s] = unit(h);
		assert!(((c * c + s * s) - 1.0).abs() < 1e-6, "{h:#x}: |({c}, {s})| != 1");
	}
}
