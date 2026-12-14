use super::*;

const ROCK_IN: RockIn = RockIn { quality: 3, near: 0.03125, far: 1000.0 };

#[path = "tests_rocks.rs"]
mod rocks_tests;

/// An eye 10 units over the origin looking along +y, a little down; 1920 x 1080, 60 degree vertical view.
fn view() -> View {
	let f = {
		let (s, c) = (0.3f32.sin(), 0.3f32.cos());
		[0.0, c, -s]
	};
	let r = [1.0, 0.0, 0.0];
	let u = [r[1] * f[2] - r[2] * f[1], r[2] * f[0] - r[0] * f[2], r[0] * f[1] - r[1] * f[0]];
	let ty = (30f32).to_radians().tan();
	View { eye: [0.0, 0.0, 10.0], f, r, u, tx: ty * 16.0 / 9.0, ty, w: 1920, h: 1080 }
}

#[test]
fn a_box_below_the_eye_in_view_is_planned_and_one_above_is_not() {
	let st = LavaStyle::DEFAULT;
	let p = plan(&view(), &[[-20.0, 5.0, 0.0, 20.0, 60.0, 0.0]], &st).expect("lava ahead");
	assert_eq!(p.boxes.len(), 1);
	assert_eq!(p.boxes[0][0], [-20.0, 5.0, 20.0, 60.0]);
	assert_eq!(p.boxes[0][1][0], 0.0, "the top");
	assert!(p.rect[2] > p.rect[0] && p.rect[3] > p.rect[1] && p.rect[2] <= 1920 && p.rect[3] <= 1080);
	assert_eq!(plan(&view(), &[[-20.0, 5.0, 12.0, 20.0, 60.0, 12.0]], &st), None, "the eye under the lava top");
	assert_eq!(plan(&view(), &[[-20.0, -90.0, 0.0, 20.0, -60.0, 0.0]], &st), None, "behind the eye");
	assert_eq!(plan(&view(), &[[-20.0, 400.0, 0.0, 20.0, 500.0, 0.0]], &st), None, "beyond FAR");
	assert_eq!(plan(&view(), &[], &st), None);
}

#[test]
fn repeats_are_dropped_the_nearest_kept_and_surface_marks_read_by_the_top() {
	let st = LavaStyle::DEFAULT;
	let b = [-5.0, 10.0, 0.0, 5.0, 20.0, 0.0];
	let marked = crate::viewer::haze_lava::surface_bound(b);
	let p = plan(&view(), &[b, b, marked], &st).expect("plan");
	assert_eq!(p.boxes.len(), 1, "one box, however often it is handed");
	let many: Vec<[f32; 6]> = (0..10).map(|k| [-2.0, 10.0 + 8.0 * k as f32, 0.0, 2.0, 14.0 + 8.0 * k as f32, 0.0]).rev().collect();
	let p = plan(&view(), &many, &st).expect("plan");
	assert_eq!(p.boxes.len(), MAX_BOX);
	assert_eq!(p.boxes[0][0][1], 10.0, "the nearest first");
	assert!(p.boxes.iter().all(|b| b[1][1].is_finite() && (0.0..std::f32::consts::TAU).contains(&b[1][1])), "flicker phases");
}

#[test]
fn the_eye_over_a_box_draws_the_whole_screen() {
	let p = plan(&view(), &[[-50.0, -50.0, 0.0, 50.0, 50.0, 0.0]], &LavaStyle::DEFAULT).expect("plan");
	assert_eq!(p.rect, [0, 0, 1920, 1080]);
}

#[test]
fn the_uniform_carries_the_boxes_the_clock_and_a_seamless_flow() {
	let st = LavaStyle::DEFAULT;
	let p = plan(&view(), &[[-20.0, 5.0, 0.0, 20.0, 60.0, 1.5]], &st).expect("plan");
	let u = uniform(&view(), &p, 100.0, &st, &ROCK_IN);
	assert_eq!(std::mem::size_of::<LavaU>(), 16 * (11 + 2 * MAX_BOX + 1 + crate::ground_crater::MAX_VISUAL)); // [b157] + the crater rows
	assert_eq!((u.air, u.air2), air(ROCK_IN.quality), "[b134 LV5] the air's amounts");
	assert_eq!((u.rock[0] * u.rock[1], u.rock2[0], u.rock2[3]), (9.0 * 5.0, rocks::window(3).0 as f32, 1000.0), "lattice drift = the tile flow, window, far");
	assert_eq!((u.eye[3], u.up[3], u.boxes[1][0]), (100.0, 1.0, 1.5));
	// A whole number of tiles flows by in the clock's 512 s period: the scroll at the wrap is a whole tile.
	assert!((u.sty[3] * 512.0 - st.flow as f32).abs() < 1e-4 && st.flow > 0);
	// [b134 F1] RV133 A n2: no rock pipeline: no rock window, the rest unchanged.
	let n = u.without_rocks();
	assert_eq!((n.rock2[0], n.rock2[1], n.rock[0], n.boxes[1][0]), (0.0, u.rock2[1], u.rock[0], 1.5));
}

#[test]
fn the_crust_tile_unpacks_and_its_mips_reach_one_texel() {
	let l = atlas::levels();
	assert_eq!(l.len(), 10);
	assert_eq!(l[0].len(), (atlas::SIDE * atlas::SIDE * 4) as usize);
	assert_eq!(l.last().map(|v| v.len()), Some(4));
	let heat: u64 = l[0].chunks_exact(4).map(|p| p[0] as u64).sum();
	assert!(heat > 0, "the tile is not the broken-tile fallback");
	assert_eq!(atlas::mips(vec![0, 0, 0, 0, 4, 4, 4, 4, 8, 8, 8, 8, 12, 12, 12, 12], 2)[1], vec![6, 6, 6, 6]);
}

#[test]
fn shader_validates() {
	let m = naga::front::wgsl::parse_str(SHADER).unwrap_or_else(|e| panic!("wgsl parse: {}", e.emit_to_string(SHADER)));
	naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).unwrap_or_else(|e| panic!("wgsl validate: {e:?}"));
	// [b136 L3] the box check's hysteresis reads the previous slot (.z) and the trust flag (.w) of the box rows; the veil's mask
	assert!(SHADER.contains("u.boxes[2 * k + 1].w > 0.5") && SHADER.contains("i32(u.boxes[2 * k + 1].z)") && SHADER.contains("fn molten("));
	for e in ["vs_full", "fs_surface", "fs_light", "vs_ember", "fs_ember", "vs_wisp", "fs_wisp", "vs_rock", "fs_rock", "fs_boxes", "vs_veil", "fs_veil"] {
		assert!(m.entry_points.iter().any(|p| p.name == e), "entry point {e}");
	}
	assert!(SHADER.contains(&format!("EMBERS: u32 = {EMBERS}u")) && SHADER.contains(&format!("WISPS: u32 = {WISPS}u")));
	assert!(SHADER.contains(&format!("boxes: array<vec4<f32>, {}>", 2 * MAX_BOX)));
	assert!(SHADER.contains(&format!("FADE_NEAR: f32 = {FADE_NEAR:.1}")) && SHADER.contains(&format!("FAR: f32 = {FAR:.1}")));
	// [b135 L2] the view scale's twin (`vscale`)
	for (name, v) in [("VS_LOW", VS_LOW), ("VS_PER", VS_PER), ("VS_MAX", VS_MAX)] {
		assert!(SHADER.contains(&format!("const {name}: f32 = {v:?};")), "{name} = {v:?} in the shader");
	}
	// [LV3] The rocks' constants agree with rocks.rs (the twin of `rock_at`).
	use rocks::*;
	assert!(SHADER.contains(&format!("ROCK_VERTS: u32 = {VERTS}u")) && SHADER.contains(&format!("ROCK_VARIANTS: u32 = {VARIANTS}u")));
	for (name, v) in [("ROCK_TOP", TOP), ("FLOAT_Z", FLOAT_Z), ("SINK_Z", SINK_Z), ("BOB_Z", BOB_Z), ("SHRINK", SHRINK), ("ROCK_FADE0", ROCK_FADE0), ("ROCK_FAR", ROCK_FAR)] {
		assert!(SHADER.contains(&format!("const {name}: f32 = {v:?};")), "{name} = {v:?} in the shader");
	}
}

/// [b134 LV5] The ember / wisp counts are the shader's cell windows; the box check has a texel per box; the air thins out with the
/// Particles quality and stays in range.
#[test]
fn the_air_windows_and_amounts_agree() {
	for (name, v) in [("EMB_NEAR", 20u32), ("EMB_FAR", 16), ("WISP_SIDE", 10)] {
		assert!(SHADER.contains(&format!("const {name}: u32 = {v}u;")), "{name}");
	}
	assert_eq!(EMBERS, 20 * 20 + 16 * 16);
	assert_eq!(WISPS, 10 * 10);
	assert!(OK_TEXELS as usize >= MAX_BOX);
	let (lo, hi) = (air(1), air(3));
	assert!(lo.0[0] < hi.0[0] && lo.0[3] < hi.0[3], "fewer embers and wisps on Low");
	assert_eq!((hi.0[0], hi.0[1], hi.0[2], hi.0[3], hi.1[0]), (1.0, 1.0, 3.0, 1.0, 1.0), "the shipped amounts (RAC_TUNE unset)");
}

/// [b135 L2] A low view keeps scale 1 (its picture as before); Snivelak's 39 m cliff ~2.45; capped at 3; a box far out that a low view
/// drops (beyond FAR) is kept from a high view.
#[test]
fn the_view_scale_grows_only_from_high_views() {
	assert_eq!((view_scale(0.0), view_scale(15.0), view_scale(f32::NAN)), (1.0, 1.0, 1.0));
	assert!((view_scale(38.9) - 2.195).abs() < 1e-3);
	assert_eq!(view_scale(500.0), VS_MAX);
	let st = LavaStyle::DEFAULT;
	let b = [-20.0, 400.0, 0.0, 20.0, 500.0, 0.0];
	assert_eq!(plan(&view(), &[b], &st), None, "low: beyond FAR");
	let mut hi = view();
	hi.eye[2] = 60.0;
	assert!(plan(&hi, &[b], &st).is_some(), "high: within FAR x the view scale");
}

/// [b136 L3] R65: the pack's lava oceans (the first `trusted` boxes) are marked so the box check never votes them off; the others
/// are checked; no box starts linked.
#[test]
fn trusted_boxes_are_marked_and_start_unlinked() {
	let st = LavaStyle::DEFAULT;
	let ocean = [-50.0, 5.0, 0.0, 50.0, 80.0, 0.0];
	let sheet = [-10.0, 10.0, 1.0, 10.0, 30.0, 1.0];
	let p = plan_t(&view(), &[ocean, sheet], 1, &st).expect("plan");
	let row = |b: [f32; 6]| p.boxes.iter().find(|x| x[0] == [b[0], b[1], b[3], b[4]]).expect("planned")[1];
	assert_eq!(row(ocean)[3], 1.0, "the ocean is trusted");
	assert_eq!(row(sheet)[3], 0.0, "the pack's sheet is checked");
	assert!(p.boxes.iter().all(|b| b[1][2] == -1.0), "no previous slot before `link`");
	assert!(plan(&view(), &[ocean], &st).expect("plan").boxes.iter().all(|b| b[1][3] == 0.0), "`plan` trusts nothing");
}

/// [b136 L3] R65: a box keeps its box-check slot from the previous frame when it overlaps it at the same top (the camera moved and the
/// ocean's patch box shifted), even when the order changed; a box at another height or elsewhere votes afresh; a slot is used once.
#[test]
fn link_follows_a_moving_box_and_not_another() {
	let row = |b: [f32; 4], top: f32| [b, [top, 0.0, -1.0, 0.0]];
	let prev = vec![row([0.0, 0.0, 10.0, 10.0], 2.0), row([50.0, 50.0, 60.0, 60.0], 2.0)];
	let mut p = Plan { boxes: vec![row([52.0, 49.0, 63.0, 61.0], 2.1), row([1.0, 0.5, 11.0, 9.0], 2.0), row([1.0, 0.5, 11.0, 9.0], 2.0), row([0.0, 0.0, 10.0, 10.0], 5.0), row([200.0, 0.0, 210.0, 10.0], 2.0)], rect: [0, 0, 1, 1] };
	link(&prev, &mut p);
	let slots: Vec<f32> = p.boxes.iter().map(|b| b[1][2]).collect();
	assert_eq!(slots, vec![1.0, 0.0, -1.0, -1.0, -1.0]);
}

/// [b157] The shown craters reach the shader's rows: count and rim reach in row 0, then (x, y, z, R) each, at most MAX_VISUAL; the
/// shader declares exactly that many rows (`crater: array<vec4<f32>, 33>`).
#[test]
fn the_shown_craters_fill_the_crater_rows_up_to_the_cap() {
	use crate::ground_crater::{Crater, MAX_VISUAL, RIM_OUT};
	let none = <LavaU as bytemuck::Zeroable>::zeroed().with_craters(&[]);
	assert_eq!(none.crater[0][0], 0.0);
	let c = Crater { at: [233.5, 304.3, 26.02], r: 1.5, d: 0.4 };
	let one = <LavaU as bytemuck::Zeroable>::zeroed().with_craters(&[c]);
	assert_eq!(one.crater[0], [1.0, RIM_OUT, 0.0, 0.0]);
	assert_eq!(one.crater[1], [233.5, 304.3, 26.02, 1.5]);
	let many = vec![c; MAX_VISUAL + 5];
	let full = <LavaU as bytemuck::Zeroable>::zeroed().with_craters(&many);
	assert_eq!(full.crater[0][0], MAX_VISUAL as f32);
	assert_eq!(full.crater.len(), 1 + MAX_VISUAL);
	assert!(SHADER.contains(&format!("crater: array<vec4<f32>, {}>", 1 + MAX_VISUAL)), "the shader's rows match the uniform");
}
