use super::*;
use crate::fmath::Fm;
use crate::retail::Cam;
use late_look::{late_of, turn_cam, turn_cam_in, Drive};

const FLOOR: f32 = 10.0;
const PIV: [f32; 3] = [3.0, -2.0, FLOOR + 1.0];

/// Retail's segment test against the plane z = `z` (the floor when `below`, else a ceiling): the contact point.
fn plane_probe(z: f32, below: bool) -> impl FnMut([f32; 3], [f32; 3]) -> Option<[f32; 3]> {
	move |a: [f32; 3], b: [f32; 3]| {
		let crosses = if below { b[2] < z && a[2] >= z } else { b[2] > z && a[2] <= z };
		crosses.then(|| {
			let t = (z - a[2]) / (b[2] - a[2]);
			[a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, z]
		})
	}
}

fn fwd(c: &Cam) -> [f32; 3] {
	let ((sy, cy), (sp, cp)) = (c.1.fsin_cos(), c.2.fsin_cos());
	[cy * cp, sy * cp, sp]
}

/// The shown camera of a boom `len` behind the pivot at yaw / shown pitch (+ = up).
fn cam_at(piv: [f32; 3], yaw: f32, pitch: f32, len: f32) -> Cam {
	let f = fwd(&([0.0; 3], yaw, pitch, 0.7));
	([piv[0] - f[0] * len, piv[1] - f[1] * len, piv[2] - f[2] * len], yaw, pitch, 0.7)
}

fn bits(c: &Cam) -> [u32; 6] {
	[c.0[0].to_bits(), c.0[1].to_bits(), c.0[2].to_bits(), c.1.to_bits(), c.2.to_bits(), c.3.to_bits()]
}

#[test]
fn the_up_stop_finds_the_floor_and_the_down_stop_the_ceiling() {
	let w = walls_of(&mut plane_probe(FLOOR, true), (PIV, 0.3, 0.2, 6.0));
	assert!(w[0][..3] == [0.0, 0.0, -1.0] && (w[0][3] + FLOOR).abs() < 1e-5, "floor {:?}", w[0]);
	assert_eq!(w[1..], [[0.0; 4]; 3], "nothing above, the sides at pitch 0.2 (eye above the pivot) hit nothing");
	let w = walls_of(&mut plane_probe(FLOOR + 3.0, false), (PIV, 0.3, 0.2, 6.0));
	assert!(w[1][..3] == [0.0, 0.0, 1.0] && (w[1][3] - (FLOOR + 3.0)).abs() < 1e-5, "ceiling {:?}", w[1]);
	assert_eq!(walls_of(&mut plane_probe(FLOOR, true), (PIV, 0.3, 0.2, f32::NAN)), [[0.0; 4]; 4], "no goal, no tests");
}

#[test]
fn a_side_wall_is_vertical_and_along_the_boom() {
	// A wall at y = PIV.y + 1.5 (the camera's left at yaw 0: rows()[1] = [0, 1, 0]).
	let wy = PIV[1] + 1.5;
	let mut probe = |a: [f32; 3], b: [f32; 3]| (b[1] > wy && a[1] <= wy).then(|| {
		let t = (wy - a[1]) / (b[1] - a[1]);
		[a[0] + (b[0] - a[0]) * t, wy, a[2] + (b[2] - a[2]) * t]
	});
	let w = walls_of(&mut probe, (PIV, 0.0, 0.2, 6.0));
	// The yaw that swings the eye toward +y finds it (yaw - YAW_MAX: the eye behind the pivot moves to the camera's left); the other
	// side finds nothing.
	assert!(w[3][..3] == [0.0, 1.0, 0.0] && (w[3][3] - wy).abs() < 1e-5, "wall {:?}", w[3]);
	assert_eq!(w[2], [0.0; 4], "nothing on the other side");
}

#[test]
fn no_walls_in_the_way_keep_the_orbit_bit_for_bit() {
	let c = ([1.0, 2.0, 3.0], 0.3, -0.2, 0.7);
	let far = [[0.0, 0.0, -1.0, 100.0], [0.0, 0.0, 1.0, 100.0], [0.0; 4], [0.0; 4]];
	for (dy, dp) in [(0.1f32, -0.2f32), (-0.3, 0.25), (0.0, 0.05)] {
		assert_eq!(bits(&turn_cam(c, dy, dp, 5.0)), bits(&turn_cam_in(c, dy, dp, 5.0, &far, WallFrame::default())), "{dy} {dp}");
	}
}

#[test]
fn a_flick_up_into_the_floor_keeps_the_eye_above_it() {
	// The fault (rac-rs#132): the Modern camera 6 m behind the pivot 1 m over the floor, looking a little down; a mouse flick up
	// orbits the long boom under the floor until the next field's wall test pulls it in. With the hand's planes the eye stays 0.2 m
	// over the floor's contact along the boom (or more); without them it goes under.
	let w = walls_of(&mut plane_probe(FLOOR, true), (PIV, 0.3, 0.2, 6.0));
	let wf = WallFrame { piv: Some(PIV), smooth: false, skipped: false, reach: None };
	for dp in [0.2f32, 0.35, 0.5, 0.7] {
		let c = cam_at(PIV, 0.3, -0.2, 6.0);
		let bare = turn_cam(c, 0.0, dp, 6.0);
		let t = turn_cam_in(c, 0.0, dp, 6.0, &w, wf);
		assert!(t.0[2] > FLOOR, "dpitch {dp}: eye z {} under the floor", t.0[2]);
		assert_eq!((t.1.to_bits(), t.2.to_bits()), (bare.1.to_bits(), bare.2.to_bits()), "the view turns as without the floor");
		// The pivot stays where it is on screen.
		let (fc, ft) = (fwd(&c), fwd(&t));
		let (pc, pt): ([f32; 3], [f32; 3]) = (std::array::from_fn(|i| c.0[i] + fc[i] * 6.0), std::array::from_fn(|i| t.0[i] + ft[i] * 6.0));
		assert!(pc.iter().zip(PIV).all(|(a, b)| (a - b).abs() < 1e-3), "{pc:?}");
		let l = (0..3).map(|i| (pt[i] - t.0[i]).powi(2)).sum::<f32>().sqrt();
		assert!(l <= 6.0 + 1e-4, "never longer than the boom: {l} {pt:?}");
	}
	let bare = turn_cam(cam_at(PIV, 0.3, -0.2, 6.0), 0.0, 0.7, 6.0);
	assert!(bare.0[2] < FLOOR - 1.0, "without the walls the old orbit goes under the floor: {}", bare.0[2]);
}

#[test]
fn a_flick_sideways_in_a_corridor_stays_inside_it() {
	// Corridor walls 1.5 m to each side of the pivot along x; the camera looks down +x. A 0.6 rad flick swings the 6 m boom 3.4 m
	// sideways: without the walls through the wall, with them in front of it by the margin.
	let half = 1.5f32;
	let (lo, hi) = (PIV[1] - half, PIV[1] + half);
	let mut probe = |a: [f32; 3], b: [f32; 3]| {
		let y = if b[1] > hi { hi } else if b[1] < lo { lo } else { return None };
		let t = (y - a[1]) / (b[1] - a[1]);
		Some([a[0] + (b[0] - a[0]) * t, y, a[2] + (b[2] - a[2]) * t])
	};
	let w = walls_of(&mut probe, (PIV, 0.0, 0.2, 6.0));
	assert!(w[2][3] != 0.0 && w[3][3] != 0.0, "both side walls: {w:?}");
	let wf = WallFrame { piv: Some(PIV), smooth: false, skipped: false, reach: None };
	for dy in [-0.6f32, -0.3, 0.3, 0.6] {
		let c = cam_at(PIV, 0.0, -0.2, 6.0);
		let t = turn_cam_in(c, dy, 0.0, 6.0, &w, wf);
		assert!(t.0[1] > lo && t.0[1] < hi, "yaw {dy}: eye y {} outside the corridor {lo}..{hi}", t.0[1]);
		let bare = turn_cam(c, dy, 0.0, 6.0);
		assert!(dy.abs() < 0.5 || bare.0[1] < lo || bare.0[1] > hi, "without the walls the eye leaves the corridor: {}", bare.0[1]);
	}
}

#[test]
fn a_pivot_past_a_plane_turns_in_place_and_the_floor_of_the_cap_follows_the_mode() {
	let c = cam_at(PIV, 0.3, -0.2, 6.0);
	let under = [[0.0, 0.0, -1.0, -(PIV[2] + 0.3)], [0.0; 4], [0.0; 4], [0.0; 4]];
	let t = turn_cam_in(c, 0.1, 0.3, 6.0, &under, WallFrame::default());
	assert_eq!(t.0, c.0, "pivot 0.3 m under the floor: in place");
	assert!((t.1 - (c.1 + 0.1)).abs() < 1e-6, "the view still turns");
	// A floor 0.1 m under the pivot: Static stops at MIN_LEN 0.2, Smooth at min(0.2, half the contact).
	let near = [[0.0, 0.0, -1.0, -(PIV[2] - 0.1)], [0.0; 4], [0.0; 4], [0.0; 4]];
	let orbit = |smooth: bool| {
		let t = turn_cam_in(c, 0.0, 0.9, 6.0, &near, WallFrame { piv: None, smooth, skipped: false, reach: None });
		(0..3).map(|i| (t.0[i] - PIV[i]).powi(2)).sum::<f32>().sqrt()
	};
	let (st, sm) = (orbit(false), orbit(true));
	assert!((st - 0.2).abs() < 1e-3, "Static {st}");
	assert!(sm < 0.15 && sm > 0.05, "Smooth {sm}");
}

#[test]
fn skipped_wall_tests_add_no_third_person_turn() {
	let d = |len: f32, skipped: bool| Drive { on: true, len, k: [0.003, 0.003], room: [1.0, 1.0], walls: [[0.0; 4]; 4], frame: WallFrame { skipped, ..WallFrame::default() } };
	assert!(late_of(&d(5.0, false), [10.0, 0.0]).is_some());
	assert_eq!(late_of(&d(5.0, true), [10.0, 0.0]), None, "third person, no tests ran: the drawn view as is");
	assert!(late_of(&d(0.0, true), [10.0, 0.0]).is_some(), "first person turns in place: no walls needed");
	assert_eq!(of_field(u32::MAX - 7).1.skipped, true, "a field the hand did not record counts as skipped");
}

#[test]
fn the_drawn_boom_longer_than_the_new_one_orbits_the_real_pivot_at_the_new_boom() {
	// Build 129 tour item 7 / build 130 tour B item 6: the hand pulled the boom in to 3.5 m (a wall behind the new direction) while
	// the drawn eye still holds the old 6 m boom. The orbit runs about the real pivot (not eye + forward x 3.5) with an arm no longer
	// than the new boom (build 130 kept the drawn 6 m arm and swung the eye into the rock).
	let c = cam_at(PIV, 0.3, -0.2, 6.0);
	let wf = WallFrame { piv: Some(PIV), smooth: false, skipped: false, reach: None };
	let t = turn_cam_in(c, 0.3, 0.0, 3.5, &[[0.0; 4]; 4], wf);
	let l = (0..3).map(|i| (t.0[i] - PIV[i]).powi(2)).sum::<f32>().sqrt();
	assert!((l - 3.5).abs() < 1e-3, "distance to the real pivot {l}");
	let want = cam_at(PIV, 0.6, -0.2, 3.5);
	assert!((0..3).all(|i| (t.0[i] - want.0[i]).abs() < 1e-3), "eye {:?} != the new field's {:?}", t.0, want.0);
	let wrong = turn_cam_in(c, 0.3, 0.0, 3.5, &[[0.0; 4]; 4], WallFrame::default());
	let lw = (0..3).map(|i| (wrong.0[i] - t.0[i]).powi(2)).sum::<f32>().sqrt();
	assert!(lw > 0.3, "the old estimate put the eye elsewhere: {lw}");
	// A drawn boom SHORTER than the new one (the hand lets the boom out again): the arm keeps the drawn length (never lengthened).
	let s = cam_at(PIV, 0.3, -0.2, 2.0);
	let t = turn_cam_in(s, 0.3, 0.0, 3.5, &[[0.0; 4]; 4], wf);
	let l = (0..3).map(|i| (t.0[i] - PIV[i]).powi(2)).sum::<f32>().sqrt();
	assert!((l - 2.0).abs() < 1e-3, "short drawn boom {l}");
	// A wall 3 m to the side of the pivot (the planes of the field): the eye stays in front of it.
	let side = [[0.0; 4], [0.0; 4], [0.0, 1.0, 0.0, PIV[1] + 3.0], [0.0; 4]];
	let t = turn_cam_in(c, 0.5, 0.0, 3.5, &side, wf);
	assert!(t.0[1] < PIV[1] + 3.0, "eye y {} past the wall", t.0[1]);
}

#[test]
fn the_kerwan_side_flick_lands_on_the_hands_own_eye() {
	// The logged inputs of tour 130 B item 6 (Kerwan fg1\3_0044, feed 60-66:-60,0,0, `RAC_LATE_LOG`): field 65's redraws at blend
	// 0, 1/3, 2/3 with the counts still pending, the newest boom 3.56871 (modcam-log f=65). Build 130 drew 5.64 / 4.95 m out (rock);
	// every one must now show the hand's field 65 eye 209.250,144.158,57.714 (3.569 from the pivot).
	let piv = [209.940f32, 140.756, 56.884];
	let wf = WallFrame { piv: Some(piv), smooth: false, skipped: false, reach: None };
	let walls = [[0.0, 0.0, -1.0, -55.984375], [0.0; 4], [-0.98007274, -0.19863908, -0.0, -231.54268], [0.0; 4]];
	for (eye, yaw, dy) in [([209.830f32, 146.240, 58.196], -1.55083f32, 0.18f32), ([209.555, 145.554, 58.035], -1.49083, 0.12), ([209.362, 144.858, 57.875], -1.43083, 0.06)] {
		let t = turn_cam_in((eye, yaw, -0.23472, 0.7), dy, 0.0, 3.56871, &walls, wf);
		let l = (0..3).map(|i| (t.0[i] - piv[i]).powi(2)).sum::<f32>().sqrt();
		assert!(l < 3.5687 + 0.01, "eye {:?} {l} m from the pivot", t.0);
		let hand = [209.250f32, 144.158, 57.714];
		assert!((0..3).all(|i| (t.0[i] - hand[i]).abs() < 0.01), "eye {:?} != the hand's {hand:?}", t.0);
	}
}

/// [b131 C5] Retail's segment test against vertical walls along the polyline `poly` (x, y): the first contact.
fn poly_probe(poly: &'static [[f32; 2]]) -> impl FnMut([f32; 3], [f32; 3]) -> Option<[f32; 3]> {
	move |a: [f32; 3], b: [f32; 3]| {
		let r = [b[0] - a[0], b[1] - a[1]];
		let mut best: Option<f32> = None;
		for w in poly.windows(2) {
			let (p, q) = (w[0], w[1]);
			let s = [q[0] - p[0], q[1] - p[1]];
			let den = r[0] * s[1] - r[1] * s[0];
			if den.abs() < 1e-9 {
				continue;
			}
			let ap = [p[0] - a[0], p[1] - a[1]];
			let (t, u) = ((ap[0] * s[1] - ap[1] * s[0]) / den, (ap[0] * r[1] - ap[1] * r[0]) / den);
			if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) && best.is_none_or(|b| t < b) {
				best = Some(t);
			}
		}
		best.map(|t| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t])
	}
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
	(0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt()
}

/// The Kerwan pillar of tour 130 B item 6 (fg1\3_0044, feed 60-66:-60,0,0): the contacts the hand and the side tests logged on
/// fields 62..66 (`modcam-log` len + 0.2 at yaw -1.37 / -1.19, the side planes' hits at yaw + 0.6), joined by vertical walls, plus
/// the edge 0.2 m past the -1.37 contact (field 61's side test at -1.49 and field 64's boom at -1.55 hit nothing).
const KERWAN: [[f32; 2]; 8] = [[209.3625, 144.4799], [209.2119, 144.3483], [209.0274, 144.1871], [208.6366, 144.0196], [208.4425, 143.9371], [208.0255, 143.4379], [207.1788, 143.4379], [205.9417, 143.4379]];
const K_PIV: [f32; 3] = [209.940, 140.756, 56.884];

#[test]
fn the_reach_samples_run_six_more_tests_and_reuse_the_side_hits_and_the_hands_boom() {
	assert!((REACH_STEP * REACH_HALF as f32 - late_look::YAW_MAX).abs() < 1e-6, "the outermost samples are the side tests");
	let mut calls = 0;
	let mut probe = poly_probe(&KERWAN);
	let mut count = |a: [f32; 3], b: [f32; 3]| {
		calls += 1;
		probe(a, b)
	};
	let (w, r) = tests_of(&mut count, (K_PIV, -1.55083, 0.23472, 5.64), 5.64, false);
	assert_eq!(calls, 10, "4 plane tests + 6 reach samples");
	let r = r.expect("samples");
	assert_eq!(r.len[REACH_HALF], 5.64, "the middle is the hand's own boom limit");
	assert_eq!(w, walls_of(&mut poly_probe(&KERWAN), (K_PIV, -1.55083, 0.23472, 5.64)), "the same planes as before");
	// The side test at yaw + 0.6 meets the pillar: the outermost sample is its contact - 0.2.
	let h = poly_probe(&KERWAN)(K_PIV, FLAT.eye(K_PIV, -1.55083 + late_look::YAW_MAX, 0.23472, 5.64)).unwrap();
	assert!((r.len[REACH_N - 1] - (dist(h, K_PIV) - 0.2)).abs() < 1e-5, "{:?}", r.len);
	assert_eq!(tests_of(&mut poly_probe(&KERWAN), (K_PIV, -1.55083, 0.23472, 5.64), f32::NAN, false).1, None, "no boom limit, no samples");
	assert_eq!(reach_cap([1.0, 0.0, 0.0], WallFrame::default()), f32::INFINITY, "no samples, no cap");
}

#[test]
fn the_kerwan_flick_past_the_newest_tested_yaw_stays_in_front_of_the_pillar() {
	// The redraw of field 65 still on field 64's drive (boom 5.64, yaw -1.55083, pitch 0.23472): the late turn adds the 0.36 rad in
	// flight. Build 130 / C4 drew the eye 5.23 m out at yaw -1.19 (log `-> [208.053, 145.480, 58.101]`), where field 66's hand found
	// the rock at 3.613 m. With the reach samples it stays 0.2 m in front of the rock like the hand's own boom (3.413).
	let (walls, reach) = tests_of(&mut poly_probe(&KERWAN), (K_PIV, -1.55083, 0.23472, 5.64), 5.64, false);
	let logged = [-0.9998006f32, -0.019967735, 0.0, -210.84818];
	assert!((0..4).all(|i| (walls[2][i] - logged[i]).abs() < 2e-3), "the model gives field 64's logged side plane: {:?}", walls[2]);
	let c = ([209.830f32, 146.240, 58.196], -1.55083f32, -0.23472f32, 0.7f32);
	let wf = WallFrame { piv: Some(K_PIV), smooth: false, skipped: false, reach: None };
	let old = turn_cam_in(c, 0.36, 0.0, 5.64, &walls, wf);
	assert!(dist(old.0, [208.053, 145.480, 58.101]) < 0.01, "without the samples: the logged eye {:?}", old.0);
	let t = turn_cam_in(c, 0.36, 0.0, 5.64, &walls, WallFrame { reach, ..wf });
	let l = dist(t.0, K_PIV);
	eprintln!("kerwan: eye {:?} {l} m from the pivot (b130: {:?} {} m)", t.0, old.0, dist(old.0, K_PIV));
	assert!(l < 3.6134 - 0.15 && l > 3.2, "eye {:?} {l} m from the pivot (rock at 3.613)", t.0);
	assert!(poly_probe(&KERWAN)(K_PIV, t.0).is_none(), "the pivot sees the eye: it is in front of the rock");
	assert!((t.1 - old.1).abs() < 1e-6 && (t.2 - old.2).abs() < 1e-6, "the view turns as before");
	// The drive caught up (the shots: the counts of field 65 at blend 0 on field 65's drive): the newest yaw's own boom, unchanged.
	let (w65, r65) = tests_of(&mut poly_probe(&KERWAN), (K_PIV, -1.37083, 0.23472, 5.64), 3.56871, false);
	let a = turn_cam_in(c, 0.18, 0.0, 3.56871, &w65, WallFrame { reach: r65, ..wf });
	let b = turn_cam_in(c, 0.18, 0.0, 3.56871, &w65, wf);
	assert!(dist(a.0, b.0) < 1e-4, "at the newest yaw the samples give the hand's own boom: {:?} {:?}", a.0, b.0);
}

#[test]
fn turning_slowly_along_a_wall_keeps_the_boom_steady() {
	// A long wall 3 m behind the pivot (x = -3), met ever more obliquely as the boom turns 0.02 rad a field. The late eye
	// 0..0.05 rad past the newest yaw (the counts in flight) gets the boom the NEXT field's hand will give there to within 4 cm, and
	// at 0 the hand's own: the drawn boom does not pump. The min over the two samples around it would pull it in by up to the
	// whole next sample's difference at once (and back when the field lands).
	static WALL: [[f32; 2]; 2] = [[-3.0, 30.0], [-3.0, -30.0]];
	let piv = [0.0f32, 0.0, 1.0];
	let probe = || poly_probe(&WALL);
	let reach = |yaw: f32| match probe()(piv, FLAT.eye(piv, yaw, 0.2, 6.0)) {
		Some(h) => (dist(h, piv) - 0.2).max(MIN_LEN),
		None => 6.0,
	};
	for n in 0..20 {
		let yaw = 0.3 + 0.02 * n as f32;
		let (_, r) = tests_of(&mut probe(), (piv, yaw, 0.2, 6.0), reach(yaw), false);
		let wf = WallFrame { piv: Some(piv), smooth: false, skipped: false, reach: r };
		let r = r.unwrap();
		for o in [0.0f32, 0.005, 0.01, 0.02, 0.05] {
			let f1 = fwd(&([0.0; 3], yaw + o, -0.2, 0.7));
			let cap = reach_cap(f1, wf);
			assert!((cap - reach(yaw + o)).abs() < 0.04, "yaw {yaw} + {o}: cap {cap} vs the next field's {}", reach(yaw + o));
			if o == 0.0 {
				assert!((cap - r.len[REACH_HALF]).abs() < 1e-4, "at the newest yaw: the hand's own");
			}
		}
		let min_jump = (r.len[REACH_HALF] - r.len[REACH_HALF + 1]).abs().max((r.len[REACH_HALF] - r.len[REACH_HALF - 1]).abs());
		assert!(min_jump > 0.15, "a plain min would jump {min_jump} m");
	}
}

#[test]
fn the_reach_samples_cost_little_per_field_and_per_redraw() {
	// Pure cost (the segment tests themselves are retail's: about 6.5 us each in the build 130 log, 25.8 us for the four).
	// [b132 L, RV131 nit] Printed only: a wall-clock bound flakes on a loaded machine; the counted tests are
	// `the_reach_band_runs_only_the_tests_the_turn_can_reach`.
	let wf = WallFrame { piv: Some(K_PIV), smooth: false, skipped: false, reach: tests_of(&mut poly_probe(&KERWAN), (K_PIV, -1.55083, 0.23472, 5.64), 5.64, false).1 };
	let (walls, _) = tests_of(&mut poly_probe(&KERWAN), (K_PIV, -1.55083, 0.23472, 5.64), 5.64, false);
	let c = ([209.830f32, 146.240, 58.196], -1.55083f32, -0.23472f32, 0.7f32);
	let n = 20_000;
	let t = std::time::Instant::now();
	let mut acc = 0.0f32;
	for i in 0..n {
		acc += turn_cam_in(c, 0.36 + i as f32 * 1e-7, 0.0, 5.64, &walls, wf).0[0];
	}
	let redraw = t.elapsed().as_secs_f64() * 1e9 / n as f64;
	let t = std::time::Instant::now();
	for i in 0..n / 10 {
		let mut free = |_: [f32; 3], _: [f32; 3]| None;
		acc += tests_of(&mut free, (K_PIV, -1.55083 + i as f32 * 1e-7, 0.23472, 5.64), 5.64, false).1.map_or(0.0, |r| r.len[0]);
	}
	let field = t.elapsed().as_secs_f64() * 1e9 / (n / 10) as f64;
	eprintln!("late walls bench: turn_cam_in {redraw:.0} ns per redraw, tests_of (free probe) {field:.0} ns per field ({acc})");
	assert!(redraw.is_finite() && field.is_finite() && acc.is_finite());
}

/// The segment tests one field runs for `want` (4 planes + the reach samples).
fn calls_of(want: [usize; 2]) -> (u32, Option<Reach>) {
	let mut calls = 0;
	let mut probe = poly_probe(&KERWAN);
	let mut count = |a: [f32; 3], b: [f32; 3]| {
		calls += 1;
		probe(a, b)
	};
	let r = tests_in(&mut count, (K_PIV, -1.55083, 0.23472, 5.64), 5.64, false, want).1;
	(calls, r)
}

#[test]
fn the_reach_band_runs_only_the_tests_the_turn_can_reach() {
	// [b132 L] Tour 131 B F1: build 131 ran all six reach samples every field (late walls 36 -> 88 us mean). Now: none while the
	// mouse rests on x (build 130's four plane tests), one for a slow turn, up to three on the turn's side for a flick, all six when
	// the field before is not known. At ~6.5..13 us a retail segment test (b130 / b131 logs) a resting field is build 130's cost.
	assert_eq!(want_of(Some(0.0)), [0, 0]);
	assert_eq!(want_of(Some(0.02)), [1, 0], "slow turn left: one sample (0.15 rad covers 3 x 0.02 + pad)");
	assert_eq!(want_of(Some(-0.05)), [0, 2]);
	assert_eq!(want_of(Some(0.18)), [3, 0], "the Kerwan flick (0.18 rad a field, 0.36 in flight)");
	assert_eq!(want_of(Some(-2.0)), [0, 3]);
	assert_eq!(want_of(None), [3, 3]);
	assert_eq!(want_of(Some(f32::NAN)), [0, 0]);
	for (want, n) in [([0, 0], 4), ([1, 0], 5), ([0, 2], 6), ([3, 0], 7), ([3, 3], 10)] {
		let (calls, r) = calls_of(want);
		assert_eq!(calls, n, "{want:?}");
		let r = r.unwrap();
		assert_eq!(r.tested.count_ones() as usize, 3 + want[0] + want[1], "{want:?} {:#x}", r.tested);
		assert!(r.has(0) && r.has(REACH_HALF) && r.has(REACH_N - 1), "the ends and the middle are always known");
	}
	// The same samples where tested as the full set.
	let (_, full) = calls_of([3, 3]);
	let (_, part) = calls_of([3, 0]);
	let (full, part) = (full.unwrap(), part.unwrap());
	for k in 0..REACH_N {
		if part.has(k) {
			assert_eq!(part.len[k], full.len[k], "sample {k}");
			assert_eq!(part.hits(k), full.hits(k), "sample {k}");
		}
	}
	// The turn from the field before: wrapped, gaps unknown, no x count = rest.
	assert_eq!(turn_since(Some((9, 3.1)), 10, -3.1, true).map(|d| (d * 1e4).round()), Some(832.0), "wraps through pi");
	assert_eq!(turn_since(Some((8, 0.0)), 10, 0.3, true), None, "a gap: not known");
	assert_eq!(turn_since(Some((10, 0.0)), 10, 0.3, true), None, "the same field again");
	assert_eq!(turn_since(None, 10, 0.3, true), None);
	assert_eq!(turn_since(None, 10, 0.3, false), Some(0.0), "no x count: rest");
	let mut t = Turns::default();
	assert_eq!(t.see(10, 0.1), None);
	assert_eq!(t.see(11, 0.2), Some((10, 0.1)));
	assert_eq!(t.see(11, 0.25), Some((10, 0.1)), "a second call in field 11 turns against field 10");
	assert_eq!(t.see(12, 0.3), Some((11, 0.25)));
}

#[test]
fn the_kerwan_flick_with_the_band_stays_in_front_of_the_pillar() {
	// [b132 L] Field 64 (yaw -1.55083) after field 63 (-1.73083): turn 0.18 -> three samples on the + side; the redraw of field 65 on
	// field 64's drive (0.36 in flight) stays in front of the rock as with all six (C5's test).
	let turn = turn_since(Some((63, -1.73083)), 64, -1.55083, true);
	let want = want_of(turn);
	assert_eq!(want, [3, 0]);
	let (walls, reach) = tests_in(&mut poly_probe(&KERWAN), (K_PIV, -1.55083, 0.23472, 5.64), 5.64, false, want);
	let c = ([209.830f32, 146.240, 58.196], -1.55083f32, -0.23472f32, 0.7f32);
	let wf = WallFrame { piv: Some(K_PIV), smooth: false, skipped: false, reach };
	let t = turn_cam_in(c, 0.36, 0.0, 5.64, &walls, wf);
	let l = dist(t.0, K_PIV);
	assert!(l < 3.6134 - 0.15 && l > 3.2, "eye {:?} {l} m from the pivot (rock at 3.613)", t.0);
	assert!(poly_probe(&KERWAN)(K_PIV, t.0).is_none(), "in front of the rock");
	let (_, full) = tests_of(&mut poly_probe(&KERWAN), (K_PIV, -1.55083, 0.23472, 5.64), 5.64, false);
	let a = turn_cam_in(c, 0.36, 0.0, 5.64, &walls, WallFrame { reach: full, ..wf });
	assert!(dist(a.0, t.0) < 1e-4, "the same eye as with all six samples: {:?} {:?}", a.0, t.0);
}

/// [b132 L] RV131 m1's numbers: the newest yaw free (5.64), the next sample (+0.15) hits the rock at 3.61 (holds 3.41), the rest free.
fn edge_reach() -> Reach {
	let mut len = [5.64f32; REACH_N];
	len[REACH_HALF + 1] = 3.41;
	Reach { yaw: 0.0, len, tested: (1 << REACH_N) - 1, hit: 1 << (REACH_HALF + 1) }
}

#[test]
fn an_edge_between_a_free_sample_and_a_hit_caps_at_the_hits_hold() {
	// RV131 m1: edge at +0.05 rad, the late eye at +0.10: C5's line gave 5.64 + (3.41 - 5.64) x 0.667 = 4.15 m against the rock at
	// 3.61 (0.5 m inside). Now every eye past the newest yaw in that bracket gets the hit's hold.
	let r = edge_reach();
	let wf = WallFrame { piv: Some([0.0; 3]), smooth: false, skipped: false, reach: Some(r) };
	let f = |o: f32| fwd(&([0.0; 3], o, 0.0, 0.7));
	let cap = reach_cap(f(0.10), wf);
	assert!(cap <= 3.41 + 1e-5 && cap < 3.61 - 0.15, "cap {cap} (C5's line: 4.15)");
	for o in [0.002f32, 0.05, 0.10, 0.1499] {
		assert!((reach_cap(f(o), wf) - 3.41).abs() < 1e-5, "o {o}: {}", reach_cap(f(o), wf));
	}
	assert!((reach_cap(f(0.0), wf) - 5.64).abs() < 1e-5, "at the newest yaw: the hand's own boom");
	assert!((reach_cap(f(-0.1), wf) - 5.64).abs() < 1e-5, "the free side keeps the goal");
	// Past the hit toward the next free sample: also an edge bracket, the smaller.
	assert!((reach_cap(f(0.2), wf) - 3.41).abs() < 1e-5);
	// Two hits 0.41 m apart with no third hit in line beside them (b133 L2, RV132 m1: not known to be one wall): the smaller.
	let mut w = r;
	w.len[REACH_HALF + 2] = 3.0;
	w.hit |= 1 << (REACH_HALF + 2);
	let wf2 = WallFrame { reach: Some(w), ..wf };
	assert!((reach_cap(f(0.225), wf2) - 3.0).abs() < 1e-3, "{}", reach_cap(f(0.225), wf2));
	// An untested sample between: the line between the tested ones around it.
	let mut u = w;
	u.tested &= !(1 << (REACH_HALF + 1));
	let wf3 = WallFrame { reach: Some(u), ..wf };
	assert!((reach_cap(f(0.15), wf3) - (5.64 + (3.0 - 5.64) * 0.5)).abs() < 1e-3, "{}", reach_cap(f(0.15), wf3));
}

/// [b133 L2] A Reach with every sample tested: `len` holds, `hit` the samples that met a wall.
fn reach_of_lens(len: [f32; REACH_N], hit: u16) -> Reach {
	Reach { yaw: 0.0, len, tested: (1 << REACH_N) - 1, hit }
}

#[test]
fn two_hits_on_different_surfaces_cap_at_the_smaller() {
	// [b133 L2] RV132 m1: the hand's own boom held by a back wall (contact 5.5, hold 5.3 < goal 5.64: a hit), the pillar at +0.15
	// (contact 3.61, hold 3.41), its edge at +0.05, the late eye at +0.10 (t = 4.667). Build 132's line gave 4.04 m (0.4 m inside
	// the pillar); now the pillar's hold.
	let mut len = [5.64f32; REACH_N];
	len[REACH_HALF] = 5.3;
	len[REACH_HALF + 1] = 3.41;
	let r = reach_of_lens(len, 1 << REACH_HALF | 1 << (REACH_HALF + 1));
	let t = REACH_HALF as f32 + 0.10 / REACH_STEP;
	assert!((r.cap_at(t) - 3.41).abs() < 1e-5, "cap {} (b132's line: 4.04)", r.cap_at(t));
	assert!(!r.one_wall(REACH_HALF, REACH_HALF + 1));
	// The back wall also at -0.15 (in line with the newest yaw's contact) does not make the pillar the same wall.
	let mut b = len;
	b[REACH_HALF - 1] = 5.5 / (-REACH_STEP).fcos() - 0.2;
	let rb = reach_of_lens(b, 1 << (REACH_HALF - 1) | 1 << REACH_HALF | 1 << (REACH_HALF + 1));
	assert!((rb.cap_at(t) - 3.41).abs() < 1e-5, "{}", rb.cap_at(t));
	// Holds within 0.1 m of each other: the line (it never runs past the nearer contact).
	let mut c = len;
	c[REACH_HALF + 1] = 5.22;
	let rc = reach_of_lens(c, 1 << REACH_HALF | 1 << (REACH_HALF + 1));
	assert!((rc.cap_at(REACH_HALF as f32 + 0.5) - 5.26).abs() < 1e-5, "{}", rc.cap_at(REACH_HALF as f32 + 0.5));
}

#[test]
fn hits_in_line_with_a_third_are_one_wall_and_keep_the_line() {
	// [b133 L2] A flat wall met obliquely (normal 0.9 rad off the samples' yaw, 2 m from the pivot): every sample's contact
	// 2 / cos(o - 0.9) lies on one line, so two hits 0.6 m apart are joined by the line, also when only one other sample is tested.
	let o = |k: usize| (k as f32 - REACH_HALF as f32) * REACH_STEP;
	let mut len = [6.0f32; REACH_N];
	let mut hit = 0u16;
	for k in 0..REACH_N {
		let c = 2.0 / (o(k) - 0.9).fcos();
		if c < 6.0 {
			len[k] = c - 0.2;
			hit |= 1 << k;
		}
	}
	let r = reach_of_lens(len, hit);
	let (i, j) = (REACH_HALF + 1, REACH_HALF + 2);
	assert!(r.hits(i) && r.hits(j) && (len[i] - len[j]).abs() > 0.1, "{len:?}");
	assert!(r.one_wall(i, j));
	let mid = r.cap_at(i as f32 + 0.5);
	assert!((mid - 0.5 * (len[i] + len[j])).abs() < 1e-5, "the line: {mid}");
	// Only the bracket, the newest yaw and the ends tested (a slow turn's band): the newest yaw's contact is in line.
	let mut band = r;
	band.tested = 1 | 1 << REACH_HALF | 1 << i | 1 << j | 1 << (REACH_N - 1);
	assert!(band.one_wall(i, j));
	// Only the far end in line (sample 0 misses the wall, the newest yaw untested): the +0.6 contact is enough.
	band.tested = 1 | 1 << i | 1 << j | 1 << (REACH_N - 1);
	assert!(!band.hits(0) && band.hits(REACH_N - 1) && band.one_wall(i, j));
	// A third sample off the line (a pillar 1 m nearer at +0.45) and nothing in line on the other side: not one wall.
	let mut q = r;
	q.len[j + 1] -= 1.0;
	q.tested = 1 | 1 << i | 1 << j | 1 << (j + 1) | 1 << (REACH_N - 1);
	assert!(!q.one_wall(i, j), "only the pillar sample beside the bracket");
	assert!((q.cap_at(i as f32 + 0.5) - len[j]).abs() < 1e-5, "the smaller: {}", q.cap_at(i as f32 + 0.5));
}

#[test]
fn the_edge_bracket_ramps_in_from_the_newest_yaws_own_boom() {
	// [b133 L2] RV132 m2: build 132 gave 5.64 at t = 4 and 3.41 at t = 4 + 1e-4 (a float hair of the drawn blend), so the boom
	// alternated within one field at the end of a turn. Now a ramp over 0.01 sample (1.5 mrad): continuous, the hold reached at
	// 4.01 and kept to 4.99.
	let mut len = [5.64f32; REACH_N];
	len[REACH_HALF + 1] = 3.41;
	let r = reach_of_lens(len, 1 << (REACH_HALF + 1));
	let h = REACH_HALF as f32;
	assert_eq!(r.cap_at(h), 5.64);
	for d in [1e-5f32, 1e-4, 1.5e-4] {
		assert!((r.cap_at(h + d) - 5.64).abs() < 0.04, "+{d}: {}", r.cap_at(h + d));
		assert!((r.cap_at(h - d) - 5.64).abs() < 1e-5, "-{d}: {}", r.cap_at(h - d));
	}
	let mut last = r.cap_at(h);
	for n in 1..=12 {
		let c = r.cap_at(h + 0.001 * n as f32);
		assert!(c <= last + 1e-6 && c >= 3.41 - 1e-5, "step {n}: {c} after {last}");
		last = c;
	}
	for t in [h + 0.0101, h + 0.5, h + 0.989] {
		assert!((r.cap_at(t) - 3.41).abs() < 1e-5, "{t}: {}", r.cap_at(t));
	}
	// Toward the free sample after the hit: the hold, ramped out to the free sample's own goal.
	assert!((r.cap_at(h + 1.5) - 3.41).abs() < 1e-5);
	assert!((r.cap_at(h + 2.0 - 1e-4) - 5.64).abs() < 0.04 + 1e-3, "{}", r.cap_at(h + 2.0 - 1e-4));
	assert_eq!(r.cap_at(h + 2.0), 5.64);
}

#[test]
fn past_the_last_sample_the_cap_is_that_sample() {
	// [b133 L2] RV132 nit 2: a t above REACH_N - 1 gave infinity (no upper bracket).
	let mut len = [5.64f32; REACH_N];
	len[REACH_N - 1] = 2.5;
	len[0] = 1.5;
	let r = reach_of_lens(len, 1 | 1 << (REACH_N - 1));
	let end = (REACH_N - 1) as f32;
	assert_eq!(r.cap_at(end), 2.5);
	assert_eq!(r.cap_at(end + 0.5), 2.5);
	assert_eq!(r.cap_at(f32::INFINITY), 2.5);
	assert_eq!(r.cap_at(f32::NAN), f32::INFINITY);
	assert_eq!(r.cap_at(-0.5), 1.5, "below the first sample: the first");
	assert_eq!(r.cap_at(f32::NEG_INFINITY), 1.5);
	// An end not tested: the nearest tested sample.
	let mut u = r;
	u.tested &= !(1 << (REACH_N - 1));
	assert_eq!(u.cap_at(end + 3.0), 5.64);
	assert_eq!(Reach::default().cap_at(end + 1.0), f32::INFINITY, "nothing tested");
}
