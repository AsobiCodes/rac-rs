//! [b100 E1] Modern 2.0 skin tests (no GPU): the slice maths of `skin_art`, the chamfer / art / glow instances (clip, clamps) and the
//! kind numbers against ui.wgsl.
use super::font::FontSet;
use super::glyph_cache::GlyphCache;
use super::gpu_pipes;
use super::instances::{self, K_ART, K_CHAMFER, K_GLOW, K_IMAGE, K_RRECT, K_TEXT};
use super::kit::Scale;
use super::prim::{Border, Glow, Prim, Rect, Rgba};
use super::skin_art::{self, Art};

const WHITE: Rgba = Rgba::rgba(255, 255, 255, 1.0);

fn build(prims: &[Prim]) -> Vec<instances::Inst> {
	let (fonts, sc, mut cache) = (FontSet::get(), Scale::fit(1280, 720), GlyphCache::default());
	instances::build(prims, &sc, fonts, &mut cache).insts
}

#[test]
fn kind_numbers_match_the_shader() {
	let wgsl = gpu_pipes::BUILT_IN;
	for (name, v) in [("K_RRECT", K_RRECT), ("K_TEXT", K_TEXT), ("K_IMAGE", K_IMAGE), ("K_CHAMFER", K_CHAMFER), ("K_ART", K_ART), ("K_GLOW", K_GLOW)] {
		assert!(wgsl.contains(&format!("const {name}: f32 = {v:?};")), "{name} = {v:?} is not what ui.wgsl says");
	}
}

#[test]
fn slice9_edges_keep_the_corners_and_clamp_to_half() {
	let a = Art::Frame;
	let (w, h) = skin_art::size(a);
	let r = Rect::new(10.0, 20.0, 200.0, 100.0);
	let (xs, ys, us, vs) = skin_art::slice9_edges(r, a, 16.0, 12.0);
	assert_eq!((xs, ys), ([10.0, 22.0, 198.0, 210.0], [20.0, 32.0, 108.0, 120.0]));
	assert_eq!(us, [0.0, 16.0 / w as f32, 1.0 - 16.0 / w as f32, 1.0]);
	assert_eq!(vs, [0.0, 16.0 / h as f32, 1.0 - 16.0 / h as f32, 1.0]);
	// A border wider than half the box is cut to half the shorter side; a source border over half the picture is cut to half.
	let (xs, ys, us, vs) = skin_art::slice9_edges(Rect::new(0.0, 0.0, 40.0, 20.0), a, 1.0e9, 1.0e9);
	assert_eq!((xs, ys), ([0.0, 10.0, 30.0, 40.0], [0.0, 10.0, 10.0, 20.0]));
	assert_eq!((us[1], us[2], vs[1], vs[2]), (0.5, 0.5, 0.5, 0.5));
	// A negative border is none.
	let (xs, _, _, _) = skin_art::slice9_edges(r, a, 4.0, -3.0);
	assert_eq!(xs, [10.0, 10.0, 210.0, 210.0]);
}

#[test]
fn slice9_makes_nine_pieces_and_the_ring_eight() {
	let r = Rect::new(0.0, 0.0, 100.0, 60.0);
	let (mut full, mut ring) = (Vec::new(), Vec::new());
	skin_art::slice9(&mut full, r, Art::Frame, 8.0, 10.0, WHITE);
	skin_art::slice9_ring(&mut ring, r, Art::Frame, 8.0, 10.0, WHITE);
	assert_eq!((full.len(), ring.len()), (9, 8));
	let area: f32 = full.iter().map(|p| if let Prim::Art { rect, .. } = p { rect.w * rect.h } else { 0.0 }).sum();
	assert!((area - 6000.0).abs() < 0.01, "the pieces tile the box: {area}");
	let mut none = Vec::new();
	skin_art::slice9(&mut none, Rect::new(0.0, 0.0, 0.0, 10.0), Art::Frame, 8.0, 10.0, WHITE);
	assert!(none.is_empty());
}

#[test]
fn strip3_caps_keep_their_aspect_and_shrink_together() {
	let parts = [Art::HeaderL, Art::HeaderM, Art::HeaderR];
	let (lw, lh) = skin_art::size(parts[0]);
	let (rw, rh) = skin_art::size(parts[2]);
	let mut out = Vec::new();
	skin_art::strip3(&mut out, Rect::new(0.0, 0.0, 4000.0, 50.0), parts, WHITE);
	assert_eq!(out.len(), 3);
	let rects: Vec<Rect> = out.iter().map(|p| if let Prim::Art { rect, .. } = p { *rect } else { panic!("not art") }).collect();
	assert!((rects[0].w - 50.0 * lw as f32 / lh as f32).abs() < 1e-3 && (rects[2].w - 50.0 * rw as f32 / rh as f32).abs() < 1e-3);
	assert!((rects[0].w + rects[1].w + rects[2].w - 4000.0).abs() < 1e-2, "the three pieces fill the bar");
	// A bar narrower than both caps: the caps shrink together and fill it, the middle has no width (not drawn).
	let mut small = Vec::new();
	skin_art::strip3(&mut small, Rect::new(0.0, 0.0, 10.0, 50.0), parts, WHITE);
	let w: f32 = small.iter().map(|p| if let Prim::Art { rect, .. } = p { rect.w } else { 0.0 }).sum();
	assert!(small.len() <= 3 && (w - 10.0).abs() < 1e-2, "{} pieces, {w} wide", small.len());
}

#[test]
fn half_averages_two_by_two_and_repeats_the_odd_edge() {
	let px = |v: u8| [v, v, v, 255];
	let src: Vec<u8> = [px(0), px(100), px(200), px(255)].iter().flatten().copied().collect();
	let (out, w, h) = skin_art::half(&src, 2, 2);
	assert_eq!((w, h, out.len()), (1, 1, 4));
	assert_eq!(out[0], ((0 + 100 + 200 + 255 + 2) / 4) as u8);
	assert_eq!(out[3], 255);
	let src: Vec<u8> = [px(10), px(30), px(50)].iter().flatten().copied().collect();
	let (out, w, h) = skin_art::half(&src, 3, 1);
	assert_eq!((w, h), (1, 1));
	assert_eq!(out[0], 20);
	let (_, w, h) = skin_art::half(&[1, 2, 3, 4], 1, 1);
	assert_eq!((w, h), (1, 1));
}

#[test]
fn premultiply_scales_colour_by_alpha() {
	assert_eq!(skin_art::premultiply(&[[255, 128, 0, 128], [10, 20, 30, 0], [9, 8, 7, 255]]), vec![128, 64, 0, 128, 0, 0, 0, 0, 9, 8, 7, 255]);
}

#[test]
fn every_art_piece_decodes_with_a_full_mip_chain() {
	for a in skin_art::ALL {
		let px = skin_art::decode(a).unwrap_or_else(|| panic!("{} does not decode", a.name()));
		assert_eq!((px.w, px.h), skin_art::size(a), "{}", a.name());
		let want = 32 - px.w.max(px.h).leading_zeros() as usize;
		assert_eq!(px.levels.len(), want, "{}", a.name());
		for (k, l) in px.levels.iter().enumerate() {
			let (w, h) = px.level_size(k);
			assert_eq!(l.len(), (w * h * 4) as usize, "{} level {k}", a.name());
		}
		assert_eq!(px.level_size(px.levels.len() - 1), (1, 1));
	}
}

#[test]
fn a_chamfer_is_one_box_instance_with_cut_and_border_clamped() {
	let sc = Scale::fit(1280, 720);
	let rect = Rect::new(100.0, 100.0, 60.0, 20.0);
	let top = Rgba::rgba(10, 20, 30, 1.0);
	let bottom = Rgba::rgba(40, 50, 60, 1.0);
	let border = Some(Border { width: 500.0, colour: Rgba::rgba(1, 2, 3, 1.0) });
	let v = build(&[Prim::Chamfer { rect, cut: 999.0, top, bottom, border, glow: None }]);
	assert_eq!(v.len(), 1);
	let (i, w) = (&v[0], sc.to_window(rect));
	assert_eq!(i.q[2], K_CHAMFER);
	assert_eq!(i.rect, [w.x, w.y, w.w, w.h]);
	assert!(i.q[0] <= w.h * 0.5 + 1e-3 && i.q[1] <= w.h * 0.5 + 1e-3, "cut {} and border {} are cut to half the short side", i.q[0], i.q[1]);
	assert_eq!((i.fill, i.uv), (top.to_f32(), bottom.to_f32()));
	assert!(build(&[Prim::Chamfer { rect: Rect::new(0.0, 0.0, 0.0, 10.0), cut: 4.0, top, bottom, border: None, glow: None }]).is_empty());
	let far = Prim::Chamfer { rect: Rect::new(900.0, 500.0, 50.0, 50.0), cut: 4.0, top, bottom, border: None, glow: None };
	let clipped = [Prim::ClipPush { rect: Rect::new(0.0, 0.0, 100.0, 100.0), radius: 0.0 }, far, Prim::ClipPop];
	assert!(build(&clipped).is_empty());
}

#[test]
fn a_chamfer_glow_comes_first_and_is_culled_with_its_reach() {
	let gold = Rgba::rgba(255, 179, 71, 1.0);
	let glow = Some(Glow { colour: gold, radius: 20.0 });
	let mk = |x: f32, glow| Prim::Chamfer { rect: Rect::new(x, 100.0, 60.0, 30.0), cut: 6.0, top: gold, bottom: gold, border: None, glow };
	let v = build(&[mk(100.0, glow)]);
	assert_eq!(v.len(), 2);
	assert_eq!((v[0].q[2], v[1].q[2]), (K_GLOW, K_CHAMFER));
	assert!(v[0].q[3] > 0.0, "the glow radius is in q.w");
	assert_eq!(build(&[mk(100.0, None)]).len(), 1);
	assert_eq!(build(&[mk(100.0, Some(Glow { colour: gold, radius: 0.0 }))]).len(), 1);
	assert_eq!(build(&[mk(100.0, Some(Glow { colour: Rgba::rgba(255, 179, 71, 0.0), radius: 20.0 }))]).len(), 1);
	// A box just right of the clip whose glow still reaches into it keeps the glow; the box itself is dropped.
	let clip = Prim::ClipPush { rect: Rect::new(0.0, 0.0, 100.0, 300.0), radius: 0.0 };
	let v = build(&[clip, mk(105.0, glow), Prim::ClipPop]);
	assert_eq!(v.iter().map(|i| i.q[2]).collect::<Vec<_>>(), vec![K_GLOW]);
}

#[test]
fn an_art_prim_is_one_instance_with_uv_corners_and_unknown_ids_draw_nothing() {
	let rect = Rect::new(10.0, 10.0, 40.0, 30.0);
	let art = |id: u32, rect: Rect| Prim::Art { rect, id, uv: [0.25, 0.5, 0.5, 0.25], tint: WHITE };
	let v = build(&[art(Art::Frame.id(), rect)]);
	assert_eq!(v.len(), 1);
	assert_eq!((v[0].q[2], v[0].q[3]), (K_ART, Art::Frame.id() as f32));
	assert_eq!(v[0].uv, [0.25, 0.5, 0.75, 0.75], "x, y, w, h -> u0, v0, u1, v1");
	assert!(build(&[art(skin_art::COUNT as u32, rect)]).is_empty(), "an unknown id draws nothing");
	assert!(build(&[art(0, Rect::new(10.0, 10.0, 0.0, 30.0))]).is_empty(), "an empty rect draws nothing");
	let clipped = [Prim::ClipPush { rect: Rect::new(0.0, 0.0, 100.0, 100.0), radius: 0.0 }, art(0, Rect::new(500.0, 500.0, 40.0, 30.0)), art(0, rect), Prim::ClipPop];
	assert_eq!(build(&clipped).len(), 1, "the piece outside the clip is dropped");
}
