//! A mod's draw list -> overlay `Quad`s in window pixels (draw_map.rs places the game's 512 x 448 space in the window).
//!
//! Text uses the game's default font (draw_art.rs `Art::font`: the level's glyph cells and advances, size 1 = the font's own 16-texel line, as
//! the retail HUD and menus draw it) and falls back to the built-in 5x7 font of `overlay.rs` (slot `overlay::FONT`, always uploaded) while the
//! art is not loaded (title, before the first level). The fallback's size 1 = a 16 game-pixel line; its glyph advance is 0.643 of the height so
//! that glyphs are 6:8 on screen at the game's own 4:3 stretch (a game pixel is 1.167 times wider than tall there).
//! [b80 T] A text command's `h` is its horizontal scale (the loader's `omni.draw.text` option `width`; 0 = 1 = the look so far): glyph
//! widths, advances and the aligned width are multiplied by it, the height is not. A mod on a wide window passes e.g. `1.167 / a` (a = the
//! window pixel aspect of a game pixel) to keep the font's 4:3 proportions.
//! [b80 T2] Square text (`set_square_text`, default off; R&C2 turns it on): a text command whose own `h` is 0 gets the horizontal scale
//! 1.1667 / a instead, a = window px per game px in x / in y (`Layout::scale`): 1 at the game's own 4:3, 0.75 for a 16:9 window. A
//! non-zero `h` still wins.
//! [b82 E] Sharp text (draw_font.rs, `set_sharp_text`, default off; R&C2 turns it on): text in the modern menus' vector font rasterised at
//! the window's pixel size; this file's game-font path is its fallback.
//! Order: every `hud`-layer command in list order, then every `menu`-layer command (the GS overlay holds retail's HUD and menus as one picture,
//! so both layers sit above both; see HANDOFF_D.md).

use super::cabi::OmniDrawCmd;
use super::draw::Frame;
use super::draw_art::Art;
use super::draw_map::Layout;
use crate::hud::Glyph;
use crate::overlay::{Quad, FONT};

pub const KIND_TEXT: u32 = 1;
pub const KIND_RECT: u32 = 2;
pub const KIND_BAR: u32 = 3;
pub const KIND_ICON: u32 = 4;

/// Height in game pixels of a text line at size 1.
pub const LINE: f32 = 16.0;
/// Glyph advance as a share of the line height.
pub const ADVANCE: f32 = 0.643;

// The font atlas of overlay.rs (16 glyphs a row, 6 x 8 cells from ' ').
const COLS: usize = 16;
const CELL_W: f32 = 6.0;
const CELL_H: f32 = 8.0;
const FIRST: u8 = 32;
const COUNT: usize = 96;
const ATLAS_W: f32 = COLS as f32 * CELL_W;
const ATLAS_H: f32 = (COUNT.div_ceil(COLS)) as f32 * CELL_H;

/// 0xRRGGBBAA to straight RGBA floats.
pub fn rgba(c: u32) -> [f32; 4] {
	[(c >> 24) as f32 / 255.0, ((c >> 16) & 255) as f32 / 255.0, ((c >> 8) & 255) as f32 / 255.0, (c & 255) as f32 / 255.0]
}

/// The glyph a character draws: ASCII as is (lowercase shows as the font's capitals), anything else as '?'.
fn glyph_of(ch: char) -> u8 {
	if ch.is_ascii() {
		(ch as u8).to_ascii_uppercase().clamp(FIRST, FIRST + COUNT as u8 - 2)
	} else {
		b'?'
	}
}

/// Width in game pixels of `text` at `size`.
pub fn text_width(text: &str, size: f32) -> f32 {
	text.chars().count() as f32 * LINE * size * ADVANCE
}

pub(super) fn solid(out: &mut Vec<Quad>, l: &Layout, x: f32, y: f32, w: f32, h: f32, colour: [f32; 4]) {
	if colour[3] <= 0.0 || w <= 0.0 || h <= 0.0 {
		return;
	}
	let [x0, y0] = l.to_window(x, y);
	let [x1, y1] = l.to_window(x + w, y + h);
	// The font's block glyph (127), inset one texel so the edges stay solid.
	let g = (127 - FIRST) as usize;
	let (u, v) = (((g % COLS) * 6) as f32 + 1.0, ((g / COLS) * 8) as f32 + 1.0);
	out.push(Quad { tex: FONT, rect: [x0, y0, x1 - x0, y1 - y0], uv: [u / ATLAS_W, v / ATLAS_H, (u + 3.0) / ATLAS_W, (v + 5.0) / ATLAS_H], colour, angle: 0.0, corners: None });
}

/// [b80 T2] The game pixel aspect of the PS2's own 4:3 picture (512 x 448 shown at 4:3): text at this aspect keeps scale 1.
pub const PS2_PX_ASPECT: f32 = (4.0 / 3.0) / (512.0 / 448.0);

static SQUARE_TEXT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// [b104 RV4-F2] The square-text switch now (pass_omni.rs keeps its build while it stays the same).
pub fn square_text() -> bool {
	SQUARE_TEXT.load(std::sync::atomic::Ordering::Relaxed)
}

/// [b80 T2] A pack turns the automatic square text on (R&C2 maps the mods' space over the whole window); off = today's look.
pub fn set_square_text(on: bool) {
	SQUARE_TEXT.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// [b80 T2] The scale `text` uses: the command's own `h` when set (`text_xscale`), else with square text on `PS2_PX_ASPECT / aspect`
/// (aspect = window px per game px in x / in y; a broken aspect = 1), within 0.25..4.
pub fn auto_xscale(c: &OmniDrawCmd, square: bool, aspect: f32) -> f32 {
	if (c.h.is_finite() && c.h > 0.0) || !square || !(aspect.is_finite() && aspect > 0.0) {
		return text_xscale(c);
	}
	(PS2_PX_ASPECT / aspect).clamp(0.25, 4.0)
}

/// [b80 T] The horizontal scale of a text command (`h`; 0, negative or not finite = 1), kept within 0.25..4.
pub fn text_xscale(c: &OmniDrawCmd) -> f32 {
	if c.h.is_finite() && c.h > 0.0 { c.h.clamp(0.25, 4.0) } else { 1.0 }
}

/// `limit`: `out` never grows past this many quads (the frame's glyph budget, `build`). `xs`: horizontal scale (`text_xscale`).
#[allow(clippy::too_many_arguments)]
fn glyphs(out: &mut Vec<Quad>, l: &Layout, text: &str, x: f32, y: f32, size: f32, xs: f32, colour: [f32; 4], limit: usize) {
	if colour[3] <= 0.0 {
		return;
	}
	let (h, adv) = (LINE * size, LINE * size * ADVANCE * xs);
	for (i, ch) in text.chars().enumerate() {
		if out.len() >= limit {
			break;
		}
		let g = glyph_of(ch);
		if g == b' ' {
			continue;
		}
		let k = (g - FIRST) as usize;
		let (u, v) = (((k % COLS) * 6) as f32, ((k / COLS) * 8) as f32);
		let [x0, y0] = l.to_window(x + i as f32 * adv, y);
		let [x1, y1] = l.to_window(x + (i + 1) as f32 * adv, y + h);
		out.push(Quad { tex: FONT, rect: [x0, y0, x1 - x0, y1 - y0], uv: [u / ATLAS_W, v / ATLAS_H, (u + CELL_W) / ATLAS_W, (v + CELL_H) / ATLAS_H], colour, angle: 0.0, corners: None });
	}
}

/// The game font's glyph for a character: ASCII and the font's own codes as is, anything else as '?'; control codes without a glyph give None.
fn game_glyph(font: &(usize, Vec<Glyph>), ch: char) -> Option<Glyph> {
	let at = |c: char| font.1.get(c as usize).copied().filter(|g| g.adv != 0);
	at(ch).or_else(|| at('?'))
}

/// Width in game pixels of `text` in the game font at `size` (1 = the font's own 16-texel cell, one texel one game pixel).
pub fn game_text_width(font: &(usize, Vec<Glyph>), text: &str, size: f32) -> f32 {
	text.chars().filter_map(|ch| game_glyph(font, ch)).map(|g| g.adv as f32 * size).sum()
}

/// `text` in the game's default font (the same cells and advances as the retail HUD text, viewer/hudart.rs `HudArt::font`); `xs` = horizontal scale.
#[allow(clippy::too_many_arguments)]
fn game_glyphs(out: &mut Vec<Quad>, l: &Layout, font: &(usize, Vec<Glyph>), text: &str, x: f32, y: f32, size: f32, xs: f32, colour: [f32; 4], limit: usize) {
	if colour[3] <= 0.0 {
		return;
	}
	// The font sheet is mid-grey: the PS2 draws it with vertex colour 0x80 = x1 and up to 0xFF = x2, so a mod's 0xFF (white) must double.
	let colour = [colour[0] * 2.0, colour[1] * 2.0, colour[2] * 2.0, colour[3]];
	let mut cx = x;
	for ch in text.chars() {
		if out.len() >= limit {
			break;
		}
		let Some(g) = game_glyph(font, ch) else { continue };
		if ch != ' ' {
			let [x0, y0] = l.to_window(cx, y + g.dy as f32 * size);
			let [x1, y1] = l.to_window(cx + 16.0 * size * xs, y + (g.dy as f32 + 16.0) * size);
			let (u, v) = (g.u as f32, g.v as f32);
			out.push(Quad { tex: font.0, rect: [x0, y0, x1 - x0, y1 - y0], uv: [u / 256.0, v / 128.0, (u + 16.0) / 256.0, (v + 16.0) / 128.0], colour, angle: 0.0, corners: None });
		}
		cx += g.adv as f32 * size * xs;
	}
}

/// `room`: at most this many more quads are added (a mod's text can be a megabyte long; the frame's quads must fit the device's buffers).
pub(super) fn text(out: &mut Vec<Quad>, l: &Layout, art: Option<&Art>, f: &Frame, c: &OmniDrawCmd, room: usize) {
	let limit = out.len().saturating_add(room);
	let s = f.text(c);
	// [b82 E] Sharp text (draw_font.rs; a pack's switch, off by default): the vector font at the window's pixel size, else the game font.
	if super::draw_font::text(out, l, s, c, limit) {
		return;
	}
	let size = if c.w.is_finite() && c.w > 0.0 { c.w.min(16.0) } else { 1.0 };
	let font = art.and_then(|a| a.font.as_ref());
	let [kx, ky] = l.scale();
	let xs = auto_xscale(c, SQUARE_TEXT.load(std::sync::atomic::Ordering::Relaxed), kx / ky);
	let w = xs * font.map_or_else(|| text_width(s, size), |ft| game_text_width(ft, s, size));
	let x = match c.align {
		1 => c.x - w / 2.0,
		2 => c.x - w,
		_ => c.x,
	};
	let mut put = |dx: f32, colour: [f32; 4]| match font {
		Some(ft) => game_glyphs(out, l, ft, s, x + dx * xs, c.y + dx, size, xs, colour, limit),
		None => glyphs(out, l, s, x + dx * xs, c.y + dx, size, xs, colour, limit),
	};
	// Shadow (colour2, 0 = none): one game pixel down and right, scaled with the size.
	if c.color2 & 255 != 0 {
		put(size, rgba(c.color2));
	}
	put(0.0, rgba(c.color));
}

/// An icon of the game's HUD art (draw_art.rs table) tinted by `color` (0 = no tint); a width or height of 0 draws it at its own size.
/// An icon the level's art does not hold, or no art at all, draws nothing. Indices after the game's icons are the mods' own images (`image`).
pub(super) fn icon(out: &mut Vec<Quad>, l: &Layout, art: Option<&Art>, c: &OmniDrawCmd) {
	let Some(a) = art else { return };
	let i = c.icon as usize;
	if i >= a.icons.len() {
		return image(out, l, a, i - a.icons.len(), c);
	}
	let Some(&Some((slot, tw, th))) = a.icons.get(i) else { return };
	let (w, h) = if c.w > 0.0 && c.h > 0.0 { (c.w, c.h) } else { (tw, th) };
	let colour = if c.color == 0 { [1.0; 4] } else { rgba(c.color) };
	if colour[3] <= 0.0 || !w.is_finite() || !h.is_finite() {
		return;
	}
	let [x0, y0] = l.to_window(c.x, c.y);
	let [x1, y1] = l.to_window(c.x + w, c.y + h);
	out.push(Quad { tex: slot, rect: [x0, y0, x1 - x0, y1 - y0], uv: [0.0, 0.0, 1.0, 1.0], colour, angle: 0.0, corners: None });
}

/// [b79 P3] Mod image `k` (draw_art.rs `Art::images`, draw_images.rs): `w` x `h` game pixels; one of them 0 = keep the image's aspect, both
/// 0 = one image pixel per game pixel. The size step drawn is the smallest that still covers the quad's window pixels (sharp at any window).
fn image(out: &mut Vec<Quad>, l: &Layout, a: &Art, k: usize, c: &OmniDrawCmd) {
	let Some(chain) = a.images.get(k) else { return };
	let Some(&(_, iw, ih)) = chain.first() else { return };
	let (w, h) = match (c.w > 0.0, c.h > 0.0) {
		(true, true) => (c.w, c.h),
		(true, false) => (c.w, c.w * ih / iw),
		(false, true) => (c.h * iw / ih, c.h),
		(false, false) => (iw, ih),
	};
	let colour = if c.color == 0 { [1.0; 4] } else { rgba(c.color) };
	if colour[3] <= 0.0 || !w.is_finite() || !h.is_finite() {
		return;
	}
	let [x0, y0] = l.to_window(c.x, c.y);
	let [x1, y1] = l.to_window(c.x + w, c.y + h);
	let Some((slot, _, _)) = super::draw_art::images::pick(chain, x1 - x0, y1 - y0) else { return };
	out.push(Quad { tex: slot, rect: [x0, y0, x1 - x0, y1 - y0], uv: [0.0, 0.0, 1.0, 1.0], colour, angle: 0.0, corners: None });
}

fn bar(out: &mut Vec<Quad>, l: &Layout, c: &OmniDrawCmd) {
	solid(out, l, c.x, c.y, c.w, c.h, rgba(c.color2));
	let frac = if c.value.is_finite() { c.value.clamp(0.0, 1.0) } else { 0.0 };
	solid(out, l, c.x, c.y, c.w * frac, c.h, rgba(c.color));
}

/// The most text and icon quads one frame may hold. The draw pass keeps its vertex / index buffers for the session (they only grow), so the
/// budget is a fixed 64K quads (a 64-byte `Vertex`: 16 MiB of vertices plus 1.5 MiB of indices), not the device's largest buffer: one huge text must not pin hundreds of MB.
pub const QUAD_BUDGET: usize = 65_536;

/// `QUAD_BUDGET`, or fewer when the device's largest buffer cannot hold 4 vertices of `vertex_bytes` per quad.
pub fn quad_budget(max_buffer_size: u64, vertex_bytes: u64) -> usize {
	let fits = max_buffer_size / (4 * vertex_bytes.max(1));
	(fits.min(QUAD_BUDGET as u64)) as usize
}

/// All quads of a list, `hud` layer first. `max_quads`: the most text and icon quads the frame may hold (`quad_budget`); the rest of
/// the text is not drawn.
pub fn build(f: &Frame, l: &Layout, art: Option<&Art>, max_quads: usize) -> Vec<Quad> {
	let mut out = Vec::with_capacity(f.cmds.len() * 4);
	for layer in [0u32, 1] {
		for c in f.cmds.iter().filter(|c| (c.layer != 0) as u32 == layer) {
			match c.kind {
				KIND_TEXT => {
					let room = max_quads.saturating_sub(out.len());
					text(&mut out, l, art, f, c, room);
				}
				KIND_RECT => solid(&mut out, l, c.x, c.y, c.w, c.h, rgba(c.color)),
				KIND_BAR => bar(&mut out, l, c),
				KIND_ICON if out.len() < max_quads => icon(&mut out, l, art, c),
				// Unknown kinds are ignored.
				_ => {}
			}
		}
	}
	out
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::omni::draw::Slot;

	fn frame(cmds: &[OmniDrawCmd], pool: &[u8]) -> std::sync::Arc<Frame> {
		let s = Slot::new();
		s.submit(cmds, pool);
		s.current().expect("frame")
	}

	fn cmd(kind: u32, layer: u32) -> OmniDrawCmd {
		OmniDrawCmd { kind, layer, ..Default::default() }
	}

	#[test]
	fn colours_are_rrggbbaa() {
		assert_eq!(rgba(0xFF8000FF), [1.0, 128.0 / 255.0, 0.0, 1.0]);
		assert_eq!(rgba(0x00000000)[3], 0.0);
	}

	#[test]
	fn a_rect_lands_on_the_mapped_pixels() {
		let mut r = cmd(KIND_RECT, 0);
		(r.x, r.y, r.w, r.h, r.color) = (0.0, 0.0, 512.0, 448.0, 0xFFFFFFFF);
		let l = Layout::plain(1920.0, 1080.0);
		let q = build(&frame(&[r], &[]), &l, None, usize::MAX);
		assert_eq!(q.len(), 1);
		assert!((q[0].rect[0] - 240.0).abs() < 0.01 && (q[0].rect[2] - 1440.0).abs() < 0.01 && (q[0].rect[3] - 1080.0).abs() < 0.01);
	}

	#[test]
	fn a_bar_is_a_back_rect_and_a_fraction_of_fill() {
		let mut b = cmd(KIND_BAR, 0);
		(b.x, b.y, b.w, b.h, b.value, b.color, b.color2) = (100.0, 50.0, 200.0, 10.0, 0.25, 0x00FF00FF, 0x000000FF);
		let l = Layout::plain(1024.0, 768.0);
		let q = build(&frame(&[b], &[]), &l, None, usize::MAX);
		assert_eq!(q.len(), 2);
		assert!((q[1].rect[2] / q[0].rect[2] - 0.25).abs() < 1e-4);
		// A fraction outside 0..1 or NaN is clamped.
		b.value = f32::NAN;
		assert_eq!(build(&frame(&[b], &[]), &l, None, usize::MAX).len(), 1);
		b.value = 7.0;
		let q = build(&frame(&[b], &[]), &l, None, usize::MAX);
		assert!((q[1].rect[2] - q[0].rect[2]).abs() < 1e-3);
	}

	#[test]
	fn text_aligns_and_shadows() {
		let mut t = cmd(KIND_TEXT, 0);
		(t.x, t.y, t.w, t.text_len, t.color) = (256.0, 20.0, 1.0, 4, 0xFFFFFFFF);
		let l = Layout::plain(1024.0, 768.0);
		let left = build(&frame(&[t], b"TEST"), &l, None, usize::MAX);
		assert_eq!(left.len(), 4);
		t.align = 1;
		let centre = build(&frame(&[t], b"TEST"), &l, None, usize::MAX);
		let width = text_width("TEST", 1.0);
		assert!((centre[0].rect[0] - (l.to_window(256.0 - width / 2.0, 0.0)[0])).abs() < 0.01);
		t.align = 2;
		let right = build(&frame(&[t], b"TEST"), &l, None, usize::MAX);
		assert!((right[3].rect[0] + right[3].rect[2] - l.to_window(256.0, 0.0)[0]).abs() < 0.01);
		// A shadow doubles the glyph quads and is drawn first.
		t.color2 = 0x000000FF;
		let shadowed = build(&frame(&[t], b"TEST"), &l, None, usize::MAX);
		assert_eq!(shadowed.len(), 8);
		assert_eq!(shadowed[0].colour[3], 1.0);
		assert_eq!(shadowed[0].colour[0], 0.0);
	}

	#[test]
	fn the_frame_never_holds_more_quads_than_the_budget() {
		let mut t = cmd(KIND_TEXT, 0);
		(t.x, t.y, t.w, t.text_len, t.color, t.color2) = (0.0, 0.0, 1.0, 100, 0xFFFFFFFF, 0x000000FF);
		let pool = vec![b'A'; 100];
		let l = Layout::plain(1024.0, 768.0);
		// One 100-glyph command with a shadow would be 200 quads; 10 is all the budget gives, over several commands too.
		assert_eq!(build(&frame(&[t], &pool), &l, None, 10).len(), 10);
		assert_eq!(build(&frame(&[t, t, t], &pool), &l, None, 150).len(), 150);
		assert_eq!(build(&frame(&[t], &pool), &l, None, 0).len(), 0);
		// Icons stop at the budget as well; rects and bars are never text and stay (their count is bounded by the command cap).
		let mut r = cmd(KIND_RECT, 0);
		(r.w, r.h, r.color) = (4.0, 4.0, 0xFFFFFFFF);
		assert_eq!(build(&frame(&[r, t, r], &pool), &l, None, 5).len(), 6);
	}

	#[test]
	fn the_quad_budget_is_64k_unless_the_device_holds_fewer() {
		// The default 256 MiB buffer limit would allow ~1M quads of a 64-byte vertex: the budget stays 64K.
		assert_eq!(quad_budget(256 << 20, 64), 65_536);
		assert_eq!(quad_budget(u64::MAX, 64), 65_536);
		// A small device buffer (4 vertices * 64 bytes = 256 bytes per quad) cuts it further; zero stays zero.
		assert_eq!(quad_budget(256 * 100, 64), 100);
		assert_eq!(quad_budget(0, 64), 0);
		// The one text of a mod, 1M glyphs, is cut at the budget.
		let mut t = cmd(KIND_TEXT, 0);
		(t.x, t.y, t.w, t.text_len, t.color) = (0.0, 0.0, 1.0, 200_000, 0xFFFFFFFF);
		let pool = vec![b'A'; 200_000];
		let l = Layout::plain(1024.0, 768.0);
		assert_eq!(build(&frame(&[t], &pool), &l, None, quad_budget(256 << 20, 64)).len(), QUAD_BUDGET);
	}

	#[test]
	fn layers_and_unknown_kinds() {
		let mut a = cmd(KIND_RECT, 1);
		(a.w, a.h, a.color, a.x) = (10.0, 10.0, 0xFF0000FF, 1.0);
		let mut b = cmd(KIND_RECT, 0);
		(b.w, b.h, b.color, b.x) = (10.0, 10.0, 0x00FF00FF, 2.0);
		let l = Layout::plain(512.0, 448.0 * 0.75 * 1.0);
		let q = build(&frame(&[a, b, cmd(99, 0), cmd(KIND_ICON, 0)], &[]), &l, None, usize::MAX);
		// Two rects: the hud layer one (green) first although it came second in the list.
		assert_eq!(q.len(), 2);
		assert_eq!(q[0].colour[1], 1.0);
		assert_eq!(q[1].colour[0], 1.0);
	}

	/// One window pixel per game pixel.
	fn ident() -> Layout {
		Layout { rect: [0.0, 0.0, 512.0, 448.0], uv: [0.0, 0.0, 1.0, 1.0] }
	}

	/// A font with 'A' (code 65, adv 10, drawn 2 lower) and '?' (63, adv 8) and nothing else.
	fn art() -> Art {
		let mut glyphs = vec![Glyph { u: 0, v: 0, dy: 0, adv: 0 }; 128];
		glyphs[65] = Glyph { u: 32, v: 16, dy: 2, adv: 10 };
		glyphs[63] = Glyph { u: 48, v: 0, dy: 0, adv: 8 };
		glyphs[32] = Glyph { u: 0, v: 0, dy: 0, adv: 5 };
		Art { font: Some((7, glyphs)), icons: vec![Some((9, 32.0, 16.0)), None], images: vec![vec![(20, 256.0, 128.0), (21, 181.0, 91.0), (22, 128.0, 64.0)], vec![]] }
	}

	#[test]
	fn game_font_text_uses_the_glyph_cells_and_advances() {
		let mut t = cmd(KIND_TEXT, 0);
		(t.x, t.y, t.w, t.color) = (100.0, 50.0, 2.0, 0xFFFFFFFF);
		let s = b"A A?z";
		t.text_len = s.len() as u32;
		let l = ident();
		let a = art();
		let q = build(&frame(&[t], s), &l, Some(&a), usize::MAX);
		// 'A', 'A', '?', and 'z' (no glyph) as '?': four quads; the space draws none.
		assert_eq!(q.len(), 4);
		assert!(q.iter().all(|q| q.tex == 7));
		// The mid-grey font sheet needs x2 colour for white (PS2 vertex 0x80 = x1); alpha stays.
		assert_eq!(q[0].colour, [2.0, 2.0, 2.0, 1.0]);
		assert_eq!(q[0].uv, [32.0 / 256.0, 16.0 / 128.0, 48.0 / 256.0, 32.0 / 128.0]);
		// Size 2: 32 x 32 game pixels (one window pixel per game pixel), 'A' dy 2 -> y 50 + 4.
		assert!((q[0].rect[2] - 32.0).abs() < 1e-3 && (q[0].rect[3] - 32.0).abs() < 1e-3, "{:?}", q[0].rect);
		assert!((q[0].rect[1] - 54.0).abs() < 1e-3);
		// The second 'A' starts one advance (10 * 2) plus the space (5 * 2) later.
		assert!((q[1].rect[0] - q[0].rect[0] - 30.0).abs() < 1e-3);
		assert!((game_text_width(a.font.as_ref().unwrap(), "A A", 1.0) - 25.0).abs() < 1e-4);
	}

	#[test]
	fn game_font_text_aligns_and_shadows_with_the_game_widths() {
		let mut t = cmd(KIND_TEXT, 0);
		(t.x, t.y, t.w, t.color, t.align) = (256.0, 10.0, 1.0, 0xFFFFFFFF, 1);
		let s = b"AA";
		t.text_len = 2;
		let l = ident();
		let a = art();
		let q = build(&frame(&[t], s), &l, Some(&a), usize::MAX);
		assert!((q[0].rect[0] - (256.0 - 10.0)).abs() < 1e-3);
		t.color2 = 0x000000FF;
		let q = build(&frame(&[t], s), &l, Some(&a), usize::MAX);
		assert_eq!(q.len(), 4);
		assert_eq!(q[0].colour[0], 0.0);
		assert!((q[0].rect[0] - q[2].rect[0] - 1.0).abs() < 1e-3);
		// Without the art the 5x7 font answers (slot FONT).
		let q = build(&frame(&[t], s), &l, None, usize::MAX);
		assert!(q.iter().all(|q| q.tex == FONT));
	}

	#[test]
	fn icons_use_their_slot_size_and_tint() {
		let mut i = cmd(KIND_ICON, 0);
		(i.x, i.y, i.w, i.h, i.icon, i.color) = (10.0, 20.0, 0.0, 0.0, 0, 0);
		let l = ident();
		let a = art();
		let q = build(&frame(&[i], &[]), &l, Some(&a), usize::MAX);
		assert_eq!(q.len(), 1);
		assert_eq!(q[0].tex, 9);
		assert_eq!(q[0].rect, [10.0, 20.0, 32.0, 16.0]);
		assert_eq!(q[0].colour, [1.0; 4]);
		// Given size and tint.
		(i.w, i.h, i.color) = (64.0, 64.0, 0xFF000080);
		let q = build(&frame(&[i], &[]), &l, Some(&a), usize::MAX);
		assert_eq!(q[0].rect, [10.0, 20.0, 64.0, 64.0]);
		assert!((q[0].colour[3] - 128.0 / 255.0).abs() < 1e-4);
		// An icon the level does not hold, an index outside the table, and no art at all draw nothing.
		i.icon = 1;
		assert!(build(&frame(&[i], &[]), &l, Some(&a), usize::MAX).is_empty());
		i.icon = 500;
		assert!(build(&frame(&[i], &[]), &l, Some(&a), usize::MAX).is_empty());
		i.icon = 0;
		assert!(build(&frame(&[i], &[]), &l, None, usize::MAX).is_empty());
	}

	#[test]
	fn mod_images_follow_the_game_icons_and_pick_their_size_step() {
		let mut i = cmd(KIND_ICON, 0);
		let l = ident();
		let a = art();
		// Index 2 = the first image (two game icons before it); both sides 0 = one image pixel per game pixel = the full-size step.
		(i.x, i.y, i.w, i.h, i.icon) = (5.0, 6.0, 0.0, 0.0, 2);
		let q = build(&frame(&[i], &[]), &l, Some(&a), usize::MAX);
		assert_eq!((q[0].tex, q[0].rect), (20, [5.0, 6.0, 256.0, 128.0]));
		// 150 x 75 window pixels: the 181-wide step is the smallest that covers it; 128 x 64 exactly: the 128 step.
		(i.w, i.h) = (150.0, 75.0);
		assert_eq!(build(&frame(&[i], &[]), &l, Some(&a), usize::MAX)[0].tex, 21);
		(i.w, i.h) = (128.0, 64.0);
		assert_eq!(build(&frame(&[i], &[]), &l, Some(&a), usize::MAX)[0].tex, 22);
		// Bigger than the image: the full size (magnified).
		(i.w, i.h) = (400.0, 200.0);
		assert_eq!(build(&frame(&[i], &[]), &l, Some(&a), usize::MAX)[0].tex, 20);
		// One side 0 keeps the aspect (2:1).
		(i.w, i.h) = (100.0, 0.0);
		assert_eq!(build(&frame(&[i], &[]), &l, Some(&a), usize::MAX)[0].rect, [5.0, 6.0, 100.0, 50.0]);
		(i.w, i.h) = (0.0, 30.0);
		assert_eq!(build(&frame(&[i], &[]), &l, Some(&a), usize::MAX)[0].rect, [5.0, 6.0, 60.0, 30.0]);
		// The window scale counts: at 2 window pixels per game pixel a 64 x 32 quad is 128 x 64 pixels.
		let l2 = Layout { rect: [0.0, 0.0, 1024.0, 896.0], uv: [0.0, 0.0, 1.0, 1.0] };
		(i.w, i.h) = (64.0, 32.0);
		assert_eq!(build(&frame(&[i], &[]), &l2, Some(&a), usize::MAX)[0].tex, 22);
		// A refused image (empty chain), an index past the list and a clear tint draw nothing.
		i.icon = 3;
		assert!(build(&frame(&[i], &[]), &l, Some(&a), usize::MAX).is_empty());
		i.icon = 4;
		assert!(build(&frame(&[i], &[]), &l, Some(&a), usize::MAX).is_empty());
		(i.icon, i.color) = (2, 0xFFFFFF00);
		assert!(build(&frame(&[i], &[]), &l, Some(&a), usize::MAX).is_empty());
	}

	// [b80 T] `h` of a text command scales the glyphs horizontally (widths, advances, alignment, shadow offset); 0 keeps today's look.
	#[test]
	fn text_width_option_scales_only_horizontally() {
		let l = ident();
		let a = art();
		let mut t = cmd(KIND_TEXT, 0);
		(t.x, t.y, t.w, t.color, t.text_len) = (100.0, 50.0, 2.0, 0xFFFFFFFF, 2);
		let base = build(&frame(&[t], b"AA"), &l, Some(&a), usize::MAX);
		t.h = 0.5;
		let half = build(&frame(&[t], b"AA"), &l, Some(&a), usize::MAX);
		assert!((half[0].rect[2] - base[0].rect[2] * 0.5).abs() < 1e-3 && (half[0].rect[3] - base[0].rect[3]).abs() < 1e-3);
		assert!((half[1].rect[0] - half[0].rect[0] - 10.0).abs() < 1e-3, "advance 10 * size 2 * 0.5");
		// Right-aligned: the scaled text still ends at x.
		t.align = 2;
		let r = build(&frame(&[t], b"AA"), &l, Some(&a), usize::MAX);
		assert!((r[0].rect[0] - (100.0 - 20.0)).abs() < 1e-3, "{:?}", r[0].rect);
		// The 5x7 fallback scales the same way; a shadow moves by the scaled size in x only.
		t.align = 0;
		let f0 = build(&frame(&[OmniDrawCmd { h: 0.0, ..t }], b"AA"), &l, None, usize::MAX);
		let f1 = build(&frame(&[t], b"AA"), &l, None, usize::MAX);
		assert!((f1[0].rect[2] - f0[0].rect[2] * 0.5).abs() < 1e-3);
		t.color2 = 0x000000FF;
		let sh = build(&frame(&[OmniDrawCmd { text_len: 1, ..t }], b"A"), &l, Some(&a), usize::MAX);
		assert!((sh[0].rect[0] - sh[1].rect[0] - 1.0).abs() < 1e-3 && (sh[0].rect[1] - sh[1].rect[1] - 2.0).abs() < 1e-3);
		// Odd values: 0 / negative / NaN = 1, huge = 4.
		for (h, want) in [(0.0, 1.0), (-2.0, 1.0), (f32::NAN, 1.0), (f32::INFINITY, 1.0), (100.0, 4.0), (0.01, 0.25)] {
			assert_eq!(text_xscale(&OmniDrawCmd { h, ..t }), want);
		}
	}

	#[test]
	fn square_text_scales_by_the_window_aspect_unless_h_is_set() {
		let mut t = cmd(KIND_TEXT, 0);
		t.h = 0.0;
		// Off: today's look at any aspect.
		assert_eq!(auto_xscale(&t, false, 1.556), 1.0);
		// On: 1 at the PS2's own 4:3, 0.75 at 16:9 (1.5556), wider windows narrower.
		assert!((auto_xscale(&t, true, PS2_PX_ASPECT) - 1.0).abs() < 1e-6);
		assert!((auto_xscale(&t, true, 16.0 / 9.0 * 448.0 / 512.0) - 0.75).abs() < 1e-4);
		assert!((auto_xscale(&t, true, 64.0 / 27.0 * 448.0 / 512.0) - 0.5625).abs() < 1e-4);
		// A broken aspect = 1; a mod's own h wins.
		assert_eq!(auto_xscale(&t, true, f32::NAN), 1.0);
		assert_eq!(auto_xscale(&t, true, 0.0), 1.0);
		t.h = 0.5;
		assert_eq!(auto_xscale(&t, true, 1.556), 0.5);
	}

	#[test]
	fn non_ascii_text_draws_question_marks_and_never_panics() {
		let mut t = cmd(KIND_TEXT, 0);
		(t.w, t.color) = (1.0, 0xFFFFFFFF);
		let s = "a\u{e9}\u{4e2d}".as_bytes();
		t.text_len = s.len() as u32;
		let q = build(&frame(&[t], s), &Layout::plain(640.0, 480.0), None, usize::MAX);
		assert_eq!(q.len(), 3);
	}
}
