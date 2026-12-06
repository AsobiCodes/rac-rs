//! [b82 E] Sharp mod text (draw_font.rs). Every test uses its own `Glyphs` and `text_in`: the process switch `set_sharp_text` stays off, so
//! draw_quads.rs's tests (game font) run unchanged beside these.
use super::*;

fn cmd(x: f32, y: f32, size: f32, len: usize) -> OmniDrawCmd {
	OmniDrawCmd { kind: super::super::draw_quads::KIND_TEXT, x, y, w: size, text_len: len as u32, color: 0xFFFFFFFF, ..Default::default() }
}

/// `k` window pixels per game pixel in both axes.
fn layout(k: f32) -> Layout {
	Layout { rect: [0.0, 0.0, 512.0 * k, 448.0 * k], uv: [0.0, 0.0, 1.0, 1.0] }
}

#[test]
fn the_face_has_barlows_cap_height() {
	let c = cap_em();
	assert!((0.6..0.8).contains(&c), "{c}");
	assert!((em_game() * c - CAP).abs() < 1e-4);
	assert_eq!(game_metrics(), (CAP, BASE));
	assert!(avg_advance_em() > 0.3 && avg_advance_em() < 0.7, "{}", avg_advance_em());
}

#[test]
fn glyphs_are_whole_pixel_quads_drawn_one_to_one() {
	let mut g = Glyphs::default();
	let mut out = Vec::new();
	let l = layout(3.2);
	assert!(text_in(&mut g, &mut out, &l, "Hello 42", &cmd(100.3, 50.7, 1.0, 8), usize::MAX));
	// 7 inked characters (the space has none).
	assert_eq!(out.len(), 7);
	for q in &out {
		assert_eq!(q.tex, TEX);
		assert_eq!(q.rect[0].fract(), 0.0, "{:?}", q.rect);
		assert_eq!(q.rect[1].fract(), 0.0, "{:?}", q.rect);
		// UV in atlas texels, as wide and tall as the quad.
		assert_eq!(q.uv[2] - q.uv[0], q.rect[2]);
		assert_eq!(q.uv[3] - q.uv[1], q.rect[3]);
		// The colour is straight (the game font's sheet needs x2, this does not).
		assert_eq!(q.colour, [1.0; 4]);
	}
	assert!(g.generation() > 0 && g.len() >= 6);
}

#[test]
fn capitals_match_the_game_font_height_and_baseline() {
	let mut g = Glyphs::default();
	let mut out = Vec::new();
	let k = 4.0;
	let l = layout(k);
	assert!(text_in(&mut g, &mut out, &l, "H", &cmd(10.0, 20.0, 1.5, 1), usize::MAX));
	let q = out[0];
	let (cap, base) = (CAP * 1.5 * k, (20.0 + BASE * 1.5) * k);
	assert!((q.rect[3] - cap).abs() <= 1.5, "cap {} vs {cap}", q.rect[3]);
	assert!((q.rect[1] + q.rect[3] - base).abs() <= 1.0, "bottom {} vs {base}", q.rect[1] + q.rect[3]);
}

#[test]
fn alignment_uses_the_vector_widths() {
	let l = layout(2.0);
	let w = text_width("Gizmo", 1.0, 1.0, l.scale());
	assert!(w > 10.0 && w < 80.0, "{w}");
	let left_of = |align: u32| {
		let mut g = Glyphs::default();
		let mut out = Vec::new();
		let mut c = cmd(256.0, 10.0, 1.0, 5);
		c.align = align;
		assert!(text_in(&mut g, &mut out, &l, "Gizmo", &c, usize::MAX));
		out[0].rect[0]
	};
	let (a, b, c) = (left_of(0), left_of(1), left_of(2));
	// Centre: half the width to the left; right: the whole width (window px = game px * 2; whole-pixel rounding).
	assert!((a - b - w).abs() <= 1.5, "{a} {b} {w}");
	assert!((a - c - 2.0 * w).abs() <= 1.5, "{a} {c} {w}");
}

#[test]
fn width_option_scales_widths_not_heights() {
	let l = layout(3.0);
	let w1 = text_width("WEAPON", 1.0, 1.0, l.scale());
	let w2 = text_width("WEAPON", 1.0, 0.5, l.scale());
	assert!((w2 / w1 - 0.5).abs() < 0.02, "{w1} {w2}");
	let (mut g, mut a, mut b) = (Glyphs::default(), Vec::new(), Vec::new());
	let mut c = cmd(0.0, 0.0, 1.0, 1);
	assert!(text_in(&mut g, &mut a, &l, "W", &c, usize::MAX));
	c.h = 0.5;
	assert!(text_in(&mut g, &mut b, &l, "W", &c, usize::MAX));
	assert!((b[0].rect[2] - a[0].rect[2] * 0.5).abs() <= 1.5 && a[0].rect[3] == b[0].rect[3]);
}

#[test]
fn true_shape_on_a_wide_window() {
	// 16:9 over the 512 x 448 space: x 5 / y 3.21 window px per game px. The glyph is as wide in window pixels as on a square window of
	// the same height, so in game units it is narrower by ky / kx.
	let wide = Layout { rect: [0.0, 0.0, 2560.0, 1440.0], uv: [0.0, 0.0, 1.0, 1.0] };
	let [kx, ky] = wide.scale();
	let sq = layout(ky);
	let (ww, ws) = (text_width("Mastery", 1.0, 1.0, wide.scale()), text_width("Mastery", 1.0, 1.0, sq.scale()));
	assert!((ww / ws - ky / kx).abs() < 1e-3, "{ww} {ws}");
	assert!((avg_advance_game(wide.scale()) / avg_advance_game(sq.scale()) - ky / kx).abs() < 1e-4);
	assert_eq!(avg_advance_game([0.0, 1.0]), 0.0);
	assert_eq!(avg_advance_game([f32::NAN, 1.0]), 0.0);
}

#[test]
fn shadow_is_drawn_first_on_whole_pixels() {
	let mut g = Glyphs::default();
	let mut out = Vec::new();
	let mut c = cmd(40.0, 40.0, 1.0, 2);
	c.color2 = 0x000000FF;
	let l = layout(3.0);
	assert!(text_in(&mut g, &mut out, &l, "AB", &c, usize::MAX));
	assert_eq!(out.len(), 4);
	assert_eq!(out[0].colour, [0.0, 0.0, 0.0, 1.0]);
	assert_eq!(out[2].colour, [1.0; 4]);
	assert_eq!((out[0].rect[0] - out[2].rect[0], out[0].rect[1] - out[2].rect[1]), (3.0, 3.0));
	// A clear main colour draws only the shadow; a shadow alpha of 0 none.
	c.color = 0xFFFFFF00;
	out.clear();
	assert!(text_in(&mut g, &mut out, &l, "AB", &c, usize::MAX));
	assert_eq!(out.len(), 2);
}

#[test]
fn the_budget_stops_the_quads() {
	let mut g = Glyphs::default();
	let mut out = Vec::new();
	let mut c = cmd(0.0, 0.0, 1.0, 10);
	c.color2 = 0x000000FF;
	assert!(text_in(&mut g, &mut out, &layout(2.0), "ABCDEFGHIJ", &c, 5));
	assert_eq!(out.len(), 5);
}

#[test]
fn fallbacks_to_the_game_font() {
	let mut g = Glyphs::default();
	let mut out = Vec::new();
	let l = layout(3.0);
	// Control codes (the game font's button glyphs 0x10..0x13): the whole command takes the game font.
	assert!(!text_in(&mut g, &mut out, &l, "Press \u{10}", &cmd(0.0, 0.0, 1.0, 7), usize::MAX));
	// Under 4 window px of em, or over MAX_EM_PX.
	assert!(!text_in(&mut g, &mut out, &layout(0.05), "A", &cmd(0.0, 0.0, 1.0, 1), usize::MAX));
	assert!(!text_in(&mut g, &mut out, &layout(40.0), "A", &cmd(0.0, 0.0, 16.0, 1), usize::MAX));
	// A broken layout.
	let bad = Layout { rect: [0.0, 0.0, 0.0, 0.0], uv: [0.0, 0.0, 1.0, 1.0] };
	assert!(!text_in(&mut g, &mut out, &bad, "A", &cmd(0.0, 0.0, 1.0, 1), usize::MAX));
	assert!(out.is_empty());
	// Characters the face lacks draw as '?', never panic; non-Latin text too.
	assert!(text_in(&mut g, &mut out, &l, "a\u{4e2d}", &cmd(0.0, 0.0, 1.0, 2), usize::MAX));
	assert_eq!(out.len(), 2);
}

#[test]
fn rasterising_happens_once_per_glyph_and_size() {
	let mut g = Glyphs::default();
	g.begin_frame(3.0); // the pass starts every frame before the build (pass_omni.rs), so the scale is known before any text
	let l = layout(3.0);
	let c = cmd(10.0, 10.0, 1.0, 4);
	assert!(text_in(&mut g, &mut Vec::new(), &l, "1234", &c, usize::MAX));
	let (gen0, n) = (g.generation(), g.len());
	// The same text again: nothing new (no upload).
	assert!(text_in(&mut g, &mut Vec::new(), &l, "1234", &c, usize::MAX));
	assert_eq!((g.generation(), g.len()), (gen0, n));
	// The same frame scale: kept; a new scale (a resize) starts over at the next frame.
	g.begin_frame(3.0);
	g.begin_frame(3.0);
	assert_eq!(g.len(), n);
	assert!(g.generation() >= gen0);
	let before = g.generation();
	g.begin_frame(2.0);
	assert_eq!(g.len(), 0);
	assert_eq!(g.generation(), before + 1);
}

#[test]
fn a_full_atlas_falls_back_and_clears_at_the_next_frame() {
	// A 32 x 32 atlas that cannot grow: big glyphs find no room.
	let mut g = Glyphs::with_limits(32, 32);
	g.begin_frame(6.0);
	let l = layout(6.0);
	assert!(!text_in(&mut g, &mut Vec::new(), &l, "WWWWWWWW", &cmd(0.0, 0.0, 1.0, 8), usize::MAX));
	g.begin_frame(6.0);
	assert_eq!(g.len(), 0);
}

#[test]
fn the_atlas_texture_is_white_with_coverage_alpha() {
	let mut g = Glyphs::default();
	assert!(text_in(&mut g, &mut Vec::new(), &layout(3.0), "M", &cmd(0.0, 0.0, 1.0, 1), usize::MAX));
	let t = g.texture();
	assert_eq!((t.w, t.h), (START as usize, START as usize));
	assert!(t.rgba.iter().all(|p| p[0] == 255 && p[1] == 255 && p[2] == 255));
	assert!(t.rgba.iter().any(|p| p[3] == 255));
}

#[test]
fn growth_keeps_the_texels() {
	// Many sizes: the atlas grows from 512 and the earlier glyphs keep their place.
	let mut g = Glyphs::default();
	let mut first = Vec::new();
	assert!(text_in(&mut g, &mut first, &layout(3.0), "A", &cmd(0.0, 0.0, 1.0, 1), usize::MAX));
	let s = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
	for k in 1..12 {
		assert!(text_in(&mut g, &mut Vec::new(), &layout(3.0), s, &cmd(0.0, 0.0, 1.0 + k as f32 * 0.1, s.len()), usize::MAX));
	}
	assert!(g.size() > START);
	let mut again = Vec::new();
	assert!(text_in(&mut g, &mut again, &layout(3.0), "A", &cmd(0.0, 0.0, 1.0, 1), usize::MAX));
	assert_eq!(first[0].uv, again[0].uv);
}

/// [b104 RV4-F1, b105 M] A frame that fills the atlas again right after a clear does not clear it on every frame: the next clear waits
/// `FULL_RETRY` of wall time, however many frame starts (split view, fast display) come meanwhile; a new window scale still clears at once.
#[test]
fn a_full_atlas_is_not_cleared_every_frame() {
	let mut g = Glyphs::with_limits(32, 32);
	let t0 = Instant::now();
	g.begin_frame_at(3.0, t0);
	let l = layout(3.0);
	// Many different letters that each fit the 32 x 32 atlas but not all together (one repeated letter would never fill it).
	let s = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
	assert!(!text_in(&mut g, &mut Vec::new(), &l, s, &cmd(0.0, 0.0, 1.0, s.len()), usize::MAX));
	g.begin_frame_at(3.0, t0); // the first full: cleared (long since the last clear)
	assert_eq!(g.len(), 0);
	assert!(!text_in(&mut g, &mut Vec::new(), &l, s, &cmd(0.0, 0.0, 1.0, s.len()), usize::MAX));
	assert!(g.is_full());
	let (era, kept) = (g.generation(), g.len());
	// 1000 frame starts within 0.9 s (a 1000 Hz caller): no clear, no new raster while full.
	for i in 1..=1000u32 {
		g.begin_frame_at(3.0, t0 + FULL_RETRY * 9 / 10 * i / 1000);
		assert!(!text_in(&mut g, &mut Vec::new(), &l, s, &cmd(0.0, 0.0, 1.0, s.len()), usize::MAX));
		assert_eq!((g.generation(), g.len()), (era, kept), "no clear, no new raster while full");
	}
	g.begin_frame_at(3.0, t0 + FULL_RETRY);
	assert_eq!(g.len(), 0, "cleared again after FULL_RETRY");
	assert!(!g.is_full());
}

/// [b104 RV4-F1] The first upload is the whole atlas; after that only the rows of new glyphs; nothing when nothing changed; all of it
/// again after a clear; a caller holding nothing (era 0) gets all of it.
#[test]
fn uploads_carry_only_the_changed_rows() {
	let mut g = Glyphs::default();
	g.begin_frame(3.0);
	assert!(g.take_upload(0).is_none(), "no atlas yet");
	assert!(text_in(&mut g, &mut Vec::new(), &layout(3.0), "M", &cmd(0.0, 0.0, 1.0, 1), usize::MAX));
	let u = g.take_upload(0).unwrap();
	assert!(u.whole);
	assert_eq!((u.size, u.y0, u.rgba.len()), (START, 0, (START * START) as usize));
	assert!(u.rgba.iter().all(|p| p[0] == 255 && p[1] == 255 && p[2] == 255) && u.rgba.iter().any(|p| p[3] == 255));
	assert!(g.take_upload(u.era).is_none(), "nothing new");
	// A much bigger glyph lands on a new shelf: only its rows come.
	let mut q = Vec::new();
	assert!(text_in(&mut g, &mut q, &layout(3.0), "Q", &cmd(0.0, 0.0, 6.0, 1), usize::MAX));
	let d = g.take_upload(u.era).unwrap();
	assert!(!d.whole);
	let rows = d.rgba.len() as u32 / d.size;
	assert!(rows > 0 && rows < START, "a part of the atlas: {rows} rows");
	let full = g.texture();
	let at = (d.y0 * d.size) as usize;
	assert!(d.rgba.iter().zip(&full.rgba[at..at + d.rgba.len()]).all(|(a, b)| a == b), "the rows match the atlas");
	assert!(g.take_upload(0).unwrap().whole, "a caller with nothing gets all of it");
	g.begin_frame(2.0); // a new scale clears
	assert!(g.take_upload(d.era).unwrap().whole);
}
