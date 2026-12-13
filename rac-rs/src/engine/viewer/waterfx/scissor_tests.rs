use super::*;

/// A simple perspective view-projection, column-major (vp[c][r]): camera at the origin looking down +y, z up; clip.w = y.
fn vp() -> [[f32; 4]; 4] {
	// clip.x = x, clip.y = z, clip.z = y * 0.5, clip.w = y
	[[1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.5, 1.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.0]]
}

#[test]
fn ripple_sum_matches_the_derivation() {
	assert!((ripple_sum() - 0.729).abs() < 0.002, "{}", ripple_sum());
}

#[test]
fn box_in_front_projects_round_its_corners() {
	let r = project_box(&vp(), [-1.0, 2.0, -1.0, 1.0, 4.0, 1.0], 0.0).unwrap();
	// x / y at y = 2: +-0.5 -> uv 0.25 .. 0.75
	assert!((r[0] - 0.25).abs() < 1e-6 && (r[2] - 0.75).abs() < 1e-6, "{r:?}");
	assert!((r[1] - 0.25).abs() < 1e-6 && (r[3] - 0.75).abs() < 1e-6, "{r:?}");
	let g = project_box(&vp(), [-1.0, 2.0, -1.0, 1.0, 4.0, 1.0], 1.0).unwrap();
	// The bend grows the box in world x / y (the water plane); in this view world y is depth, so the screen rect only widens
	// (and may grow in v too): it must contain the plain rect and be wider in u.
	assert!(g[0] < r[0] && g[2] > r[2] && g[1] <= r[1] && g[3] >= r[3], "grown box must contain the plain one: {g:?}");
}

#[test]
fn corner_behind_the_camera_is_full() {
	assert_eq!(project_box(&vp(), [-1.0, -1.0, -1.0, 1.0, 4.0, 1.0], 0.0), None);
	assert_eq!(project_box(&vp(), [-1.0, 0.0, -1.0, 1.0, 4.0, 1.0], 0.0), None);
	let r = rects_of(&vp(), [(Some([-1.0, -1.0, -1.0, 1.0, 4.0, 1.0]), 0.0)].into_iter(), (100.0, 100.0));
	assert_eq!(r, Rects::default());
}

#[test]
fn a_draw_without_a_box_or_no_draw_is_full() {
	let r = rects_of(&vp(), [(Some([-1.0, 2.0, -1.0, 1.0, 4.0, 1.0]), 0.0), (None, 0.0)].into_iter(), (100.0, 100.0));
	assert_eq!(r, Rects::default());
	assert_eq!(rects_of(&vp(), std::iter::empty::<(Option<[f32; 6]>, f32)>(), (100.0, 100.0)), Rects::default());
}

#[test]
fn union_of_two_boxes_with_margins() {
	let r = rects_of(&vp(), [(Some([-1.0, 2.0, -1.0, -0.5, 4.0, -0.5]), 0.0), (Some([0.5, 2.0, 0.5, 1.0, 4.0, 1.0]), 0.0)].into_iter(), (100.0, 200.0));
	let w = r.water.unwrap();
	assert!((w[0] - (0.25 - WATER_PX / 100.0)).abs() < 1e-6 && (w[2] - (0.75 + WATER_PX / 100.0)).abs() < 1e-6, "{w:?}");
	assert!((w[1] - (0.25 - WATER_PX / 200.0)).abs() < 1e-6 && (w[3] - (0.75 + WATER_PX / 200.0)).abs() < 1e-6, "{w:?}");
	let m = r.mirror.unwrap();
	assert!(m[0] <= w[0] - (MIRROR_PX - WATER_PX) / 100.0 + 1e-6 && m[2] >= w[2] + (MIRROR_PX - WATER_PX) / 100.0 - 1e-6, "{m:?}");
}

#[test]
fn texels_round_outward_through_the_target_size() {
	// Half-size target of an odd 1281 x 721 screen: 640 x 360 texels; uv 0.125 .. 0.25 -> 80 .. 160 / 45 .. 90, + 1 pad.
	assert_eq!(texels(Some([0.125, 0.125, 0.25, 0.25]), (1281 / 2, 721 / 2), 1), Some([79, 44, 82, 47]));
	// A fractional edge rounds outward: 0.10001 * 640 = 64.006 -> floor 64; 0.19999 * 640 = 127.99 -> ceil 128.
	assert_eq!(texels(Some([0.10001, 0.5, 0.19999, 0.625]), (640, 100), 0), Some([64, 50, 64, 13]));
	// Every texel a uv inside the rectangle samples (floor(uv * n)) and its bilinear neighbour lie inside.
	let r = texels(Some([0.3127, 0.411, 0.6533, 0.7]), (333, 177), 1).unwrap();
	for uv in [0.3127f32, 0.5, 0.6533] {
		let t = (uv * 333.0).floor() as u32;
		assert!(t >= r[0] + 1 && t + 1 < r[0] + r[2], "{uv} -> {t} in {r:?}");
	}
}

#[test]
fn texels_clamp_off_screen_and_empty_is_full() {
	assert_eq!(texels(Some([-0.5, -0.5, 1.5, 1.5]), (64, 32), 1), Some([0, 0, 64, 32]));
	assert_eq!(texels(Some([1.2, 0.1, 1.5, 0.2]), (64, 32), 1), None);
	assert_eq!(texels(Some([0.1, 0.1, f32::NAN, 0.2]), (64, 32), 1), None);
	assert_eq!(texels(None, (64, 32), 1), None);
}

#[test]
fn bend_bound_grows_with_rings_and_the_sea() {
	let mut u: WaterU = bytemuck::Zeroable::zeroed();
	u.look[0] = 1.0;
	let calm = bend_bound(&u, false, false);
	assert!(calm > 0.0);
	assert!(bend_bound(&u, true, false) > calm);
	u.rn[0] = 1.0;
	u.rings[1][0] = 2.0;
	assert!(bend_bound(&u, false, false) > calm + 0.25 * 1.36 * 2.0);
	u.wave = [1.0, 0.0, 2.0, 0.0];
	assert!(bend_bound(&u, false, true) > bend_bound(&u, false, false));
}
