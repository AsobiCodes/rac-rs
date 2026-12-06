//! [b82 E] Sharp mod text: `omni.draw.text` in the modern menus' vector font (Barlow SemiBold, ui/fonts, parsed by ui/font.rs) rasterised
//! at the window's real pixel size into a glyph atlas of its own, instead of the game's 16-texel HUD font magnified 2..8x (blurry and
//! blocky at 1440p: a game pixel is 5 x 3.2 window pixels there).
//!
//! Meaning of a text command (as draw_quads.rs `text`): size 1 = a 16 game-pixel line; the capitals are as tall as the game font's (`CAP`)
//! and sit on the game font's baseline (`BASE`, both measured on the level font: rac2/omni_art.rs test `game_font_metrics`); alignment uses
//! the vector widths; the shadow is one size step down and right; the colour is straight (the game font sheet needs x2, this does not);
//! `h` (the `width` option) scales the glyphs and advances horizontally. Glyphs keep their true shape on any window aspect (window pixels
//! are square), so the square-text scale of `set_square_text` is not used here: the text is narrower in game units on a wide window.
//! Placement: the baseline on a whole window pixel, the pen at one of `SUBS` sub-pixel x positions (each its own bitmap), every bitmap on
//! whole pixels, so a glyph is drawn 1:1 from the atlas.
//!
//! When: engine default OFF (R&C1 unchanged); a pack turns it on (`set_sharp_text`, R&C2 rac2/omni_art.rs `publish`, player key
//! `modtext`). A command falls back to the game font (or the 5x7 font) when the switch is off, the text holds a control code (the game
//! font's button glyphs 0x10..0x13 exist only there), the size is under 4 or over `MAX_EM_PX` window pixels, or the atlas is full.
//! Atlas: R8 on the CPU (ui/atlas.rs shelf packer, 512 -> 1024 -> 2048, at most 4 MiB), uploaded by the overlay pass (pass_omni.rs) as
//! RGBA (white, alpha = coverage) only when it changed (`upload_due`): only the changed rows into the kept texture, all of it only after a
//! growth or a clear (b104 RV4-F1). A new window scale (resize) clears it at the next frame start, a full atlas at a frame start at
//! least `FULL_RETRY` frames after the last clear (`begin_frame`, never during a frame). Quads of this font carry `TEX` and their UV in atlas TEXELS (the atlas can
//! grow during a frame); the pass divides by the uploaded size. Cost: rasterising only for a new (character, size, width, sub-pixel);
//! per frame a map lookup per glyph. Display only: nothing touches the game's RAM.

use super::cabi::OmniDrawCmd;
use super::draw_map::Layout;
use super::draw_quads::{rgba, text_xscale};
use crate::level::Texture;
use crate::overlay::Quad;
use crate::ui::atlas::Atlas;
use crate::ui::font::FontSet;
use crate::ui::prim::FontRole;
use ab_glyph::{point, Font, Glyph, PxScale};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Slot marker of a sharp-text quad (pass_omni.rs binds the glyph atlas for it).
pub const TEX: usize = usize::MAX - 1;
/// The face: SemiBold reads like the game's bold HUD font at every size used (0.48..1.5).
const ROLE: FontRole = FontRole::SemiBold;
/// Sub-pixel pen positions per pixel.
pub const SUBS: f32 = 4.0;
/// The largest em drawn sharp (window pixels); bigger text takes the game font (a glyph bitmap stays well inside the atlas).
pub const MAX_EM_PX: f32 = 400.0;
const MIN_EM_PX: f32 = 4.0;
/// Atlas sides.
pub const START: u32 = 512;
pub const MAX: u32 = 2048;

/// [C b82, rac2/omni_art.rs `game_font_metrics`, R&C2 level 2 font] Cap height of the game font in game pixels at size 1 ('H' ink rows 2..12 of the 16-texel line; letters average 11.35, digits 13 advance).
pub const CAP: f32 = 10.0;
/// [C same] The game font's baseline below the line top in game pixels at size 1 (the row under 'H').
pub const BASE: f32 = 12.0;

/// (cap height, baseline) of the game font at size 1 (game pixels).
pub fn game_metrics() -> (f32, f32) {
	(CAP, BASE)
}

static SHARP: AtomicBool = AtomicBool::new(false);

/// A pack turns sharp mod text on (R&C2); off = the game font as before.
pub fn set_sharp_text(on: bool) {
	SHARP.store(on, Ordering::Relaxed);
}

pub fn sharp_on() -> bool {
	SHARP.load(Ordering::Relaxed)
}

/// Cap height of the face in em ('H' outline; Barlow 0.7).
pub fn cap_em() -> f32 {
	static C: OnceLock<f32> = OnceLock::new();
	*C.get_or_init(|| {
		let f = FontSet::get().font(ROLE);
		let upem = f.units_per_em().unwrap_or(1000.0);
		f.outline(f.glyph_id('H')).map(|o| (o.bounds.max.y - o.bounds.min.y).abs() / upem).filter(|v| *v > 0.3 && *v < 1.0).unwrap_or(0.7)
	})
}

/// The em of size-1 text in game pixels (vertical): the em whose capitals are `CAP` tall.
pub fn em_game() -> f32 {
	CAP / cap_em()
}

/// Average advance of the letters and digits (A-Z, a-z, 0-9) in em.
pub fn avg_advance_em() -> f32 {
	static A: OnceLock<f32> = OnceLock::new();
	*A.get_or_init(|| {
		let fs = FontSet::get();
		let cs: Vec<char> = ('A'..='Z').chain('a'..='z').chain('0'..='9').collect();
		cs.iter().map(|&c| fs.advance(ROLE, c)).sum::<f32>() / cs.len() as f32
	})
}

/// For a mod: the average advance of one letter / digit in GAME pixels (x) at size 1 and width 1 on a window of `scale` (`Layout::scale`,
/// window px per game px in x, y). 0 when the scale is unknown.
pub fn avg_advance_game(scale: [f32; 2]) -> f32 {
	let [kx, ky] = scale;
	if !(kx.is_finite() && ky.is_finite() && kx > 0.0 && ky > 0.0) {
		return 0.0;
	}
	avg_advance_em() * em_game() * ky / kx
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Key {
	ch: char,
	/// Em in quarter window pixels.
	em_q: u16,
	/// Horizontal scale in 1/256.
	xs_q: u16,
	sub: u8,
}

/// Where a bitmap sits in the atlas and how it hangs off the pen: top-left at (pen floor + dx, baseline + dy).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
	pub x: u32,
	pub y: u32,
	pub w: u32,
	pub h: u32,
	pub dx: i32,
	pub dy: i32,
}

/// The glyph atlas (CPU side).
pub struct Glyphs {
	atlas: Atlas,
	/// R8, `size` x `size`.
	pixels: Vec<u8>,
	/// None = a glyph without ink (space).
	map: HashMap<Key, Option<Slot>>,
	/// Counts every change (new bitmap, growth, clear); 0 = never changed.
	era: u64,
	scale_bits: u32,
	/// A bitmap found no room at the largest size: cleared at a later frame start (at most once per `FULL_RETRY`).
	full: bool,
	/// [b104 RV4-F1, b105 M] When the atlas was last cleared (None = long ago): a full atlas is cleared only `FULL_RETRY` after the last
	/// clear, so a frame that needs more than the largest atlas does not clear + rasterise + upload it again on every frame. Wall time,
	/// not a frame count: `begin_frame` runs once per omni pass (2 per display frame in the split view, 240 per second on a fast display).
	cleared_at: Option<Instant>,
	/// [b104 RV4-F1] Atlas rows changed since the last `upload_due` (first, end); `whole` = size changed or cleared: upload all of it.
	dirty: Option<(u32, u32)>,
	whole: bool,
}

/// How long a full atlas waits after its last clear before it is cleared again: the text that does not fit meanwhile
/// takes the game font, as it did for the frame that filled it.
const FULL_RETRY: Duration = Duration::from_secs(1);

/// [b104 RV4-F1] What the render thread uploads (`upload_due`): rows `y0 .. y0 + rgba.len() / size` of the `size` x `size` atlas as RGBA
/// (white, alpha = coverage); `whole` = make the texture again at `size` (first upload, growth, clear) and write all rows.
pub struct Upload {
	pub era: u64,
	pub size: u32,
	pub whole: bool,
	pub y0: u32,
	pub rgba: Vec<[u8; 4]>,
}

impl Default for Glyphs {
	fn default() -> Self {
		Glyphs::with_limits(START, MAX)
	}
}

impl Glyphs {
	pub fn with_limits(size: u32, max: u32) -> Glyphs {
		Glyphs { atlas: Atlas::new(size, max), pixels: vec![0; (size * size) as usize], map: HashMap::new(), era: 0, scale_bits: 0, full: false, cleared_at: None, dirty: None, whole: true }
	}

	pub fn size(&self) -> u32 {
		self.atlas.size()
	}

	pub fn generation(&self) -> u64 {
		self.era
	}

	pub fn len(&self) -> usize {
		self.map.len()
	}

	pub fn is_empty(&self) -> bool {
		self.map.is_empty()
	}

	/// Frame start at a window scale `ky` (window px per game px, y): a new scale or a full atlas starts over.
	pub fn begin_frame(&mut self, ky: f32) {
		self.begin_frame_at(ky, Instant::now());
	}

	/// `begin_frame` at the time `now` (the test clock).
	pub fn begin_frame_at(&mut self, ky: f32, now: Instant) {
		let retry = self.full && self.cleared_at.map_or(true, |t| now.saturating_duration_since(t) >= FULL_RETRY);
		if retry || ky.to_bits() != self.scale_bits {
			self.scale_bits = ky.to_bits();
			if !self.map.is_empty() || self.full {
				self.atlas.clear();
				self.map.clear();
				self.pixels.fill(0);
				self.era += 1;
				self.whole = true;
				self.cleared_at = Some(now);
			}
			self.full = false;
		}
	}

	/// Is the atlas full (new bitmaps are refused until a later frame start clears it)?
	pub fn is_full(&self) -> bool {
		self.full
	}

	/// The changes since the last call as an `Upload` (`kept` = the era the caller holds; 0 = it holds nothing: all of it), None = nothing new.
	pub fn take_upload(&mut self, kept: u64) -> Option<Upload> {
		if self.era == 0 || self.era == kept {
			return None;
		}
		let size = self.atlas.size();
		let whole = self.whole || kept == 0;
		let (y0, y1) = if whole { (0, size) } else { self.dirty.unwrap_or((0, 0)) };
		self.whole = false;
		self.dirty = None;
		let px = &self.pixels[(y0 * size) as usize..(y1 * size) as usize];
		Some(Upload { era: self.era, size, whole, y0, rgba: px.iter().map(|&a| [255, 255, 255, a]).collect() })
	}

	fn grow(&mut self) -> bool {
		let old = self.atlas.size();
		if !self.atlas.grow() {
			return false;
		}
		let new = self.atlas.size();
		let mut px = vec![0u8; (new * new) as usize];
		for y in 0..old {
			px[(y * new) as usize..(y * new + old) as usize].copy_from_slice(&self.pixels[(y * old) as usize..((y + 1) * old) as usize]);
		}
		self.pixels = px;
		self.whole = true;
		true
	}

	fn reserve(&mut self, w: u32, h: u32) -> Option<(u32, u32)> {
		loop {
			if let Some(at) = self.atlas.alloc(w, h) {
				return Some(at);
			}
			if !self.grow() {
				return None;
			}
		}
	}

	/// The bitmap of `k` (rasterised on first use). Err = no room (the atlas is then cleared at the next frame start).
	fn ensure(&mut self, k: Key) -> Result<Option<Slot>, ()> {
		if let Some(s) = self.map.get(&k) {
			return Ok(*s);
		}
		if self.full {
			return Err(());
		}
		let slot = match raster(k) {
			None => None,
			Some((w, h, dx, dy, bits)) => {
				if w + 1 > self.atlas.max() || h + 1 > self.atlas.max() {
					return Err(());
				}
				let Some((x, y)) = self.reserve(w, h) else {
					self.full = true;
					return Err(());
				};
				let size = self.atlas.size();
				for j in 0..h {
					let row = ((y + j) * size + x) as usize;
					self.pixels[row..row + w as usize].copy_from_slice(&bits[(j * w) as usize..((j + 1) * w) as usize]);
				}
				self.era += 1;
				self.dirty = Some(self.dirty.map_or((y, y + h), |(a, b)| (a.min(y), b.max(y + h))));
				Some(Slot { x, y, w, h, dx, dy })
			}
		};
		self.map.insert(k, slot);
		Ok(slot)
	}

	/// The atlas as an RGBA texture (white, alpha = coverage).
	pub fn texture(&self) -> Texture {
		let s = self.atlas.size() as usize;
		Texture { w: s, h: s, rgba: self.pixels.iter().map(|&a| [255, 255, 255, a]).collect() }
	}
}

/// Rasterises `k`: (w, h, dx, dy, coverage bytes), None = no ink.
fn raster(k: Key) -> Option<(u32, u32, i32, i32, Vec<u8>)> {
	let fs = FontSet::get();
	let font = fs.font(ROLE);
	let s = fs.px_scale(ROLE, k.em_q as f32 / 4.0);
	let scale = PxScale { x: s.x * k.xs_q as f32 / 256.0, y: s.y };
	let og = font.outline_glyph(Glyph { id: font.glyph_id(k.ch), scale, position: point(k.sub as f32 / SUBS, 0.0) })?;
	let b = og.px_bounds();
	let (w, h) = ((b.max.x - b.min.x).ceil().max(0.0) as u32, (b.max.y - b.min.y).ceil().max(0.0) as u32);
	if w == 0 || h == 0 {
		return None;
	}
	let mut bits = vec![0u8; (w * h) as usize];
	og.draw(|x, y, c| {
		if x < w && y < h {
			bits[(y * w + x) as usize] = (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
		}
	});
	Some((w, h, b.min.x.floor() as i32, b.min.y.floor() as i32, bits))
}

static GLYPHS: Mutex<Option<Glyphs>> = Mutex::new(None);

/// Render thread, before the frame's list is built: see `Glyphs::begin_frame` (nothing while sharp text is off or never drew).
pub fn begin_frame(ky: f32) {
	if let Some(g) = GLYPHS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
		g.begin_frame(ky);
	}
}

/// Render thread: the atlas's changes since generation `kept` (`Glyphs::take_upload`: the changed rows, or all of it after a growth / clear
/// or for `kept` = 0); None = nothing new (or no atlas).
pub fn upload_due(kept: u64) -> Option<Upload> {
	GLYPHS.lock().unwrap_or_else(|e| e.into_inner()).as_mut()?.take_upload(kept)
}

/// The atlas's generation now (0 = no atlas yet): `pass_omni` keeps its built quads while it stays the same.
pub fn generation() -> u64 {
	GLYPHS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(0, |g| g.era)
}

/// Is the sharp font in use for the mods' text (the switch; the host field `rac2.pc.sharp_text`)?
pub fn active() -> bool {
	sharp_on()
}

/// draw_quads.rs `text`: draws `s` of command `c` sharp and answers true, or false = not drawn (the caller takes the game font).
pub(super) fn text(out: &mut Vec<Quad>, l: &Layout, s: &str, c: &OmniDrawCmd, limit: usize) -> bool {
	if !sharp_on() {
		return false;
	}
	let mut g = GLYPHS.lock().unwrap_or_else(|e| e.into_inner());
	text_in(g.get_or_insert_with(Glyphs::default), out, l, s, c, limit)
}

/// Pen positions (window px from the run start) per character and the run's advance width, at `em` window px and horizontal scale `xs`.
pub fn place(s: &str, em: f32, xs: f32) -> (Vec<(char, f32)>, f32) {
	let fs = FontSet::get();
	let mut v = Vec::with_capacity(s.len());
	let (mut pen, mut prev) = (0.0f32, None::<char>);
	for ch in s.chars() {
		let ch = if fs.has(ROLE, ch) || ch == ' ' { ch } else { '?' };
		if let Some(p) = prev {
			pen += fs.kern(ROLE, p, ch) * em * xs;
		}
		v.push((ch, pen));
		pen += fs.advance(ROLE, ch) * em * xs;
		prev = Some(ch);
	}
	(v, pen)
}

/// The size of a text command (`w`; 0 / bad = 1, at most 16), as draw_quads.rs.
fn size_of(c: &OmniDrawCmd) -> f32 {
	if c.w.is_finite() && c.w > 0.0 { c.w.min(16.0) } else { 1.0 }
}

/// `text` with the atlas given (tests use their own).
pub fn text_in(g: &mut Glyphs, out: &mut Vec<Quad>, l: &Layout, s: &str, c: &OmniDrawCmd, limit: usize) -> bool {
	if s.chars().any(|ch| (ch as u32) < 0x20 || ch == '\u{7f}') {
		return false;
	}
	let [kx, ky] = l.scale();
	if !(kx.is_finite() && ky.is_finite() && kx > 0.0 && ky > 0.0) {
		return false;
	}
	let size = size_of(c);
	let xs = text_xscale(c);
	let em_q = (em_game() * size * ky * 4.0).round();
	if !(MIN_EM_PX * 4.0..=MAX_EM_PX * 4.0).contains(&em_q) {
		return false;
	}
	let (em, xs_q) = (em_q / 4.0, (xs * 256.0).round() as u16);
	let xs = xs_q as f32 / 256.0;
	let (pens, width_px) = place(s, em, xs);
	let w = width_px / kx;
	let x = match c.align {
		1 => c.x - w / 2.0,
		2 => c.x - w,
		_ => c.x,
	};
	let [x0, by] = l.to_window(x, c.y + BASE * size);
	let base = by.round();
	// Every glyph first: one that finds no room sends the whole command to the game font.
	let mut glyphs = Vec::with_capacity(pens.len());
	for (ch, p) in pens {
		let px = x0 + p;
		let fl = px.floor();
		let sub = (((px - fl) * SUBS) as u8).min(SUBS as u8 - 1);
		match g.ensure(Key { ch, em_q: em_q as u16, xs_q, sub }) {
			Err(()) => return false,
			Ok(Some(slot)) => glyphs.push((fl, slot)),
			Ok(None) => {}
		}
	}
	let mut put = |dx: f32, dy: f32, colour: [f32; 4]| {
		if colour[3] <= 0.0 {
			return;
		}
		for &(fl, s) in &glyphs {
			if out.len() >= limit {
				break;
			}
			let (qx, qy) = (fl + s.dx as f32 + dx, base + s.dy as f32 + dy);
			out.push(Quad { tex: TEX, rect: [qx, qy, s.w as f32, s.h as f32], uv: [s.x as f32, s.y as f32, (s.x + s.w) as f32, (s.y + s.h) as f32], colour, angle: 0.0, corners: None });
		}
	};
	// Shadow (colour2, 0 = none): one size step down and right (as the game-font path), on whole pixels.
	if c.color2 & 255 != 0 {
		put((size * xs * kx).round().max(1.0), (size * ky).round().max(1.0), rgba(c.color2));
	}
	put(0.0, 0.0, rgba(c.color));
	true
}

/// Width in game pixels (x) of `s` at `size` and horizontal scale `xs` on a window of `scale` (the width `text_in` aligns with).
pub fn text_width(s: &str, size: f32, xs: f32, scale: [f32; 2]) -> f32 {
	let em = (em_game() * size * scale[1] * 4.0).round() / 4.0;
	let xs = (xs * 256.0).round() / 256.0;
	place(s, em, xs).1 / scale[0]
}

#[cfg(test)]
#[path = "draw_font_tests.rs"]
mod tests;
