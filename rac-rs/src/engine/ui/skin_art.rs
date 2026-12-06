//! [b100 E1] The skin art of Modern 2.0: procedural pictures (our own generator scripts, `b100\art`) embedded in the exe from
//! `src/engine/ui/art/<snake_case id>.png`, drawn through `Prim::Art`. Independent of the pack's picture set (`images.rs`, which
//! every level load replaces): the GPU (`gpu.rs`) uploads every piece ONCE as its own texture with a mip chain (the art is shown at
//! many window sizes) and keeps it until the UI is released. The pixels are decoded once, premultiplied, on a background thread
//! started by `skin::set(Skin::V2)` (`prefetch`), and kept in RAM (`take`, about 13 MB) so a re-upload never decodes on the render thread.
//! Helpers here turn a picture into prims: `whole`, `piece`, `slice9` (corners kept, edges and centre stretched), `slice9_ring`
//! (no centre: the full-window frame) and `strip3` (three pictures, caps keep their aspect).
use super::prim::{Prim, Rect, Rgba};
use crate::omni::draw_art::png as draw_png;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum Art {
	/// Full-window steel frame: border only, transparent centre, 9-slice safe.
	Frame = 0,
	FrameNotchTop,
	FrameNotchBottom,
	/// The header bar's left cap / stretched middle / right cap.
	HeaderL,
	HeaderM,
	HeaderR,
	/// 9-slice side panel.
	SidePanel,
	/// The round badge left of the header (pause glyph drawn over it).
	Badge,
	/// Honeycomb plates and the cursor ring round the selected one.
	PlateEmpty,
	PlateOwned,
	PlateSelected,
	CursorRing,
	/// The hex-nut bolt icon.
	Bolt,
}

pub const COUNT: usize = 13;

pub const ALL: [Art; COUNT] = [
	Art::Frame,
	Art::FrameNotchTop,
	Art::FrameNotchBottom,
	Art::HeaderL,
	Art::HeaderM,
	Art::HeaderR,
	Art::SidePanel,
	Art::Badge,
	Art::PlateEmpty,
	Art::PlateOwned,
	Art::PlateSelected,
	Art::CursorRing,
	Art::Bolt,
];

/// File name (without `.png`) and the embedded bytes, in `ALL` order.
const FILES: [(&str, &[u8]); COUNT] = [
	("frame", include_bytes!("art/frame.png")),
	("frame_notch_top", include_bytes!("art/frame_notch_top.png")),
	("frame_notch_bottom", include_bytes!("art/frame_notch_bottom.png")),
	("header_l", include_bytes!("art/header_l.png")),
	("header_m", include_bytes!("art/header_m.png")),
	("header_r", include_bytes!("art/header_r.png")),
	("side_panel", include_bytes!("art/side_panel.png")),
	("badge", include_bytes!("art/badge.png")),
	("plate_empty", include_bytes!("art/plate_empty.png")),
	("plate_owned", include_bytes!("art/plate_owned.png")),
	("plate_selected", include_bytes!("art/plate_selected.png")),
	("cursor_ring", include_bytes!("art/cursor_ring.png")),
	("bolt", include_bytes!("art/bolt.png")),
];

impl Art {
	pub const fn id(self) -> u32 {
		self as u32
	}
	pub fn from_id(id: u32) -> Option<Art> {
		ALL.get(id as usize).copied()
	}
	/// The file name without `.png` (= the id in snake case).
	pub fn name(self) -> &'static str {
		FILES[self as usize].0
	}
	/// The embedded PNG file.
	pub fn png(self) -> &'static [u8] {
		FILES[self as usize].1
	}
}

/// The picture's size in pixels (from the PNG header; (1, 1) for a broken file, which then draws nothing).
pub fn size(a: Art) -> (u32, u32) {
	draw_png::peek(a.png()).filter(|&(w, h)| w > 0 && h > 0).unwrap_or((1, 1))
}

/// One art prim over `rect` with the picture's sub-rectangle `uv` (x, y, w, h in 0..1); nothing for an empty rect.
pub fn piece(out: &mut Vec<Prim>, rect: Rect, a: Art, uv: [f32; 4], tint: Rgba) {
	if rect.w > 0.0 && rect.h > 0.0 {
		out.push(Prim::Art { rect, id: a.id(), uv, tint });
	}
}

/// The whole picture stretched over `rect`.
pub fn whole(out: &mut Vec<Prim>, rect: Rect, a: Art, tint: Rgba) {
	piece(out, rect, a, [0.0, 0.0, 1.0, 1.0], tint);
}

/// The edges of a 9-slice: `src_border_px` source pixels on every side of the picture become `dst_border` design units on every
/// side of `rect` (both clamped to half the size). Returns the x and y edges in design units and the u and v edges in 0..1.
pub fn slice9_edges(rect: Rect, a: Art, src_border_px: f32, dst_border: f32) -> ([f32; 4], [f32; 4], [f32; 4], [f32; 4]) {
	let (w, h) = size(a);
	let bu = (src_border_px / w as f32).clamp(0.0, 0.5);
	let bv = (src_border_px / h as f32).clamp(0.0, 0.5);
	let d = dst_border.max(0.0).min(rect.w * 0.5).min(rect.h * 0.5);
	let xs = [rect.x, rect.x + d, rect.right() - d, rect.right()];
	let ys = [rect.y, rect.y + d, rect.bottom() - d, rect.bottom()];
	(xs, ys, [0.0, bu, 1.0 - bu, 1.0], [0.0, bv, 1.0 - bv, 1.0])
}

fn slice9_cells(out: &mut Vec<Prim>, rect: Rect, a: Art, src_border_px: f32, dst_border: f32, tint: Rgba, centre: bool) {
	let (xs, ys, us, vs) = slice9_edges(rect, a, src_border_px, dst_border);
	for j in 0..3 {
		for i in 0..3 {
			if i == 1 && j == 1 && !centre {
				continue;
			}
			let r = Rect::new(xs[i], ys[j], xs[i + 1] - xs[i], ys[j + 1] - ys[j]);
			piece(out, r, a, [us[i], vs[j], us[i + 1] - us[i], vs[j + 1] - vs[j]], tint);
		}
	}
}

/// 9-slice: the four corners keep their shape (`src_border_px` source pixels -> `dst_border` design units), the edges stretch
/// along, the centre both ways. Up to 9 prims, row by row.
pub fn slice9(out: &mut Vec<Prim>, rect: Rect, a: Art, src_border_px: f32, dst_border: f32, tint: Rgba) {
	slice9_cells(out, rect, a, src_border_px, dst_border, tint, true);
}

/// `slice9` without the centre (addition to the contract): the full-window frame, whose centre is clear, costs no fill there.
pub fn slice9_ring(out: &mut Vec<Prim>, rect: Rect, a: Art, src_border_px: f32, dst_border: f32, tint: Rgba) {
	slice9_cells(out, rect, a, src_border_px, dst_border, tint, false);
}

/// Three pictures side by side (addition to the contract: the header bar `[HeaderL, HeaderM, HeaderR]`): the caps keep their
/// aspect at `rect.h` (both shrink together when the bar is narrower than the two caps), the middle stretches between them.
pub fn strip3(out: &mut Vec<Prim>, rect: Rect, parts: [Art; 3], tint: Rgba) {
	let cap = |a: Art| {
		let (w, h) = size(a);
		rect.h * w as f32 / h as f32
	};
	let (mut l, mut r) = (cap(parts[0]), cap(parts[2]));
	if l + r > rect.w && l + r > 0.0 {
		let f = rect.w / (l + r);
		(l, r) = (l * f, r * f);
	}
	whole(out, Rect::new(rect.x, rect.y, l, rect.h), parts[0], tint);
	whole(out, Rect::new(rect.x + l, rect.y, rect.w - l - r, rect.h), parts[1], tint);
	whole(out, Rect::new(rect.right() - r, rect.y, r, rect.h), parts[2], tint);
}

/// A decoded picture: PREMULTIPLIED RGBA8 (so the linear filter and the mips never darken an edge against clear texels), level 0
/// first, each next level half the previous (floor, at least 1) down to 1 x 1.
pub struct Pixels {
	pub w: u32,
	pub h: u32,
	pub levels: Vec<Vec<u8>>,
}

impl Pixels {
	/// The size of mip level `k`.
	pub fn level_size(&self, k: usize) -> (u32, u32) {
		((self.w >> k).max(1), (self.h >> k).max(1))
	}
}

/// The 2x2 box average of a premultiplied level (odd sides: the last column / row is read twice).
pub fn half(src: &[u8], w: u32, h: u32) -> (Vec<u8>, u32, u32) {
	let (w2, h2) = ((w / 2).max(1), (h / 2).max(1));
	let mut out = vec![0u8; (w2 * h2 * 4) as usize];
	for y in 0..h2 {
		let (y0, y1) = ((2 * y).min(h - 1), (2 * y + 1).min(h - 1));
		for x in 0..w2 {
			let (x0, x1) = ((2 * x).min(w - 1), (2 * x + 1).min(w - 1));
			for c in 0..4 {
				let at = |xx: u32, yy: u32| src[((yy * w + xx) * 4 + c) as usize] as u32;
				out[((y * w2 + x) * 4 + c) as usize] = ((at(x0, y0) + at(x1, y0) + at(x0, y1) + at(x1, y1) + 2) / 4) as u8;
			}
		}
	}
	(out, w2, h2)
}

/// Straight RGBA texels -> premultiplied bytes.
pub fn premultiply(px: &[[u8; 4]]) -> Vec<u8> {
	let mut out = Vec::with_capacity(px.len() * 4);
	for p in px {
		let a = p[3] as u32;
		for &c in &p[..3] {
			out.push(((c as u32 * a + 127) / 255) as u8);
		}
		out.push(p[3]);
	}
	out
}

/// Decodes one piece with its mip chain (None for a broken file, printed).
pub fn decode(a: Art) -> Option<Pixels> {
	let (w, h, px) = match draw_png::decode(a.png()) {
		Ok(v) => v,
		Err(e) => {
			eprintln!("ui skin art: {}.png: {e}", a.name());
			return None;
		}
	};
	let (w, h) = (w as u32, h as u32);
	if w == 0 || h == 0 || px.len() != (w * h) as usize {
		return None;
	}
	let mut levels = vec![premultiply(&px)];
	let (mut lw, mut lh) = (w, h);
	while lw > 1 || lh > 1 {
		let (next, nw, nh) = half(levels.last().map(|v| &v[..]).unwrap_or(&[]), lw, lh);
		levels.push(next);
		(lw, lh) = (nw, nh);
	}
	Some(Pixels { w, h, levels })
}

/// Every piece in `ALL` order.
pub fn decode_all() -> Vec<Option<Pixels>> {
	ALL.iter().map(|&a| decode(a)).collect()
}

static STARTED: AtomicBool = AtomicBool::new(false);
static PENDING: Mutex<Option<JoinHandle<Vec<Option<Pixels>>>>> = Mutex::new(None);
static DONE: OnceLock<Arc<Vec<Option<Pixels>>>> = OnceLock::new();

/// Starts decoding the art on a background thread (once per run; later calls do nothing). The PENDING lock is held across the
/// flag, the spawn and the store, so `take` either sees the handle or runs before any of it.
pub fn prefetch() {
	let mut slot = PENDING.lock().unwrap_or_else(|e| e.into_inner());
	if DONE.get().is_some() || STARTED.swap(true, Ordering::Relaxed) {
		return;
	}
	if let Ok(h) = std::thread::Builder::new().name("ui skin art".into()).spawn(decode_all) {
		*slot = Some(h);
	}
}

/// The decoded pieces for an upload: the prefetched ones (waiting for the thread if it still runs), else decoded now. They are
/// KEPT (about 13 MB), so a later upload (a swapchain format change, a release) never decodes on the render thread again.
pub fn take() -> Arc<Vec<Option<Pixels>>> {
	if let Some(v) = DONE.get() {
		return v.clone();
	}
	let mut slot = PENDING.lock().unwrap_or_else(|e| e.into_inner());
	if let Some(v) = DONE.get() {
		return v.clone();
	}
	STARTED.store(true, Ordering::Relaxed);
	let handle = slot.take();
	// Join / decode WITHOUT the guard: a prefetch() meanwhile (style change) must not wait for the whole decode.
	drop(slot);
	let all = match handle.map(|h| h.join()) {
		Some(Ok(v)) if v.len() == COUNT => v,
		_ => decode_all(),
	};
	DONE.get_or_init(|| Arc::new(all)).clone()
}
