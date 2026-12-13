//! [PC] Weapon effects (b126 B0): the points a pack feeds once per field for its `Src::Point` rows (a moby such as a bolt or a rocket,
//! both ends of a beam). The pack's worker thread calls `push` only while `wanted()` (some row of the level follows points); the renderer
//! takes the last two fields (`snapshot`) and draws the points between them at the frame smoothing's alpha (`Pair::blended`), pairing
//! the two fields' points by (tag, id).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// One point of a field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WfxPoint {
	/// The row tag (`Src::Point(tag)`).
	pub tag: u8,
	/// Stable over the source's life (moby slot, shot index): the frame smoothing pairs two fields by it, the kit tells births and deaths by it.
	pub id: u32,
	pub pos: [f32; 3],
	/// The other end of a beam or arc.
	pub to: Option<[f32; 3]>,
	/// The source's colour (1.0 = a GS byte of 0x80); None = white.
	pub rgb: Option<[f32; 3]>,
	/// The hit surface's normal (decals); None = up.
	pub normal: Option<[f32; 3]>,
}

/// More fields than this between the two kept fields: no blending (the older one is too old).
const GAP: u32 = 4;

static WANT: AtomicBool = AtomicBool::new(false);
static FEED: Mutex<Feed> = Mutex::new(Feed { pair: Pair { prev: Vec::new(), prev_frames: None, cur: Vec::new(), frames: None, lost: Vec::new() }, hist: Vec::new(), read: None });

/// Whether the kit wants points this frame (a row of the loaded level follows them and the kit draws).
pub fn wanted() -> bool {
	WANT.load(Ordering::Relaxed)
}

/// Set by the kit once a frame (`WeaponFx::begin`). Switching off drops what was fed.
pub(crate) fn set_wanted(on: bool) {
	if WANT.swap(on, Ordering::Relaxed) && !on {
		clear();
	}
}

/// The pack's points of field `frames` (its pool counter, `PoolFx::frames`). A second push for the same field replaces the first.
pub fn push(frames: u32, points: &[WfxPoint]) {
	if !wanted() {
		return;
	}
	if let Ok(mut f) = FEED.lock() {
		f.push(frames, points);
	}
}

/// The last two fields (a copy; only taken while a level has point rows). [b136 W4] `lost` = the fields fed since the previous read
/// that were never the newest at a read (the render ran slower than the game): each is handed ONCE, so a one-field point (a drip, a
/// splash, a muzzle flash) still reaches the kit.
pub(crate) fn snapshot() -> Pair {
	FEED.lock().map(|mut f| f.take()).unwrap_or_default()
}

/// Drops what was fed (a world swap, the kit switched off).
pub(crate) fn clear() {
	if let Ok(mut f) = FEED.lock() {
		*f = Feed::default();
	}
}

/// The points of the last two fields.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Pair {
	pub prev: Vec<WfxPoint>,
	pub prev_frames: Option<u32>,
	pub cur: Vec<WfxPoint>,
	pub frames: Option<u32>,
	/// [b136 W4] Fields fed since the last read, older than `frames`, never read as the newest (ascending, at most `GAP` before it).
	pub lost: Vec<(u32, Vec<WfxPoint>)>,
}

/// [b136 W4] The pair plus the last fields fed, to hand a field that went by between two reads once.
#[derive(Default)]
struct Feed {
	pair: Pair,
	hist: Vec<(u32, Vec<WfxPoint>)>,
	/// The newest field a read handed out as the newest.
	read: Option<u32>,
}

/// Fields kept for `Feed::take`.
const HIST: usize = 8;

impl Feed {
	fn push(&mut self, frames: u32, points: &[WfxPoint]) {
		self.pair.note(frames, points);
		match self.hist.iter_mut().find(|e| e.0 == frames) {
			Some(e) => {
				e.1.clear();
				e.1.extend_from_slice(points);
			}
			None => {
				self.hist.push((frames, points.to_vec()));
				self.hist.sort_by_key(|e| e.0);
				while self.hist.len() > HIST {
					self.hist.remove(0);
				}
			}
		}
	}

	/// A read: the pair, and the fields passed over since the previous read (each handed once; none when the render is faster).
	fn take(&mut self) -> Pair {
		let mut out = self.pair.clone();
		out.lost.clear();
		if let Some(cur) = self.pair.frames {
			// The counter went back (a new world): nothing was read of it yet.
			let read = self.read.filter(|&r| r <= cur);
			for e in self.hist.iter().filter(|_| read.is_some()) {
				if e.0 < cur && cur - e.0 <= GAP && read.is_some_and(|r| e.0 > r) {
					out.lost.push(e.clone());
				}
			}
			self.read = Some(cur);
		}
		out
	}
}

fn lerp(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
	std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

impl Pair {
	pub(crate) fn note(&mut self, frames: u32, points: &[WfxPoint]) {
		if self.frames != Some(frames) {
			self.prev = std::mem::take(&mut self.cur);
			self.prev_frames = self.frames;
			self.frames = Some(frames);
		}
		self.cur.clear();
		self.cur.extend_from_slice(points);
	}

	/// The newest field's points drawn at the smoothing's `alpha` (1.0 = the newest field): a point the older field also had (same tag
	/// and id, at most `GAP` fields before) is placed between its two places; a new one stands where it is.
	pub(crate) fn blended(&self, alpha: f32, out: &mut Vec<WfxPoint>) {
		out.clear();
		let near = match (self.prev_frames, self.frames) {
			(Some(a), Some(b)) => b.wrapping_sub(a) <= GAP && b != a,
			_ => false,
		};
		for c in &self.cur {
			let old = if near && alpha < 1.0 { self.prev.iter().find(|p| p.tag == c.tag && p.id == c.id) } else { None };
			out.push(match old {
				Some(p) => WfxPoint { pos: lerp(p.pos, c.pos, alpha), to: c.to.map(|t| p.to.map_or(t, |pt| lerp(pt, t, alpha))), ..*c },
				None => *c,
			});
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn pt(tag: u8, id: u32, x: f32) -> WfxPoint {
		WfxPoint { tag, id, pos: [x, 0.0, 0.0], to: None, rgb: None, normal: None }
	}

	#[test]
	fn points_pair_by_tag_and_id_and_blend() {
		let mut p = Pair::default();
		p.note(10, &[pt(1, 5, 0.0), pt(2, 5, 100.0)]);
		p.note(11, &[pt(2, 5, 110.0), pt(1, 5, 10.0)]);
		let mut out = Vec::new();
		p.blended(0.25, &mut out);
		assert_eq!(out[0].pos[0], 102.5);
		assert_eq!(out[1].pos[0], 2.5);
		p.blended(1.0, &mut out);
		assert_eq!(out[1].pos[0], 10.0, "alpha 1 = the newest field");
	}

	#[test]
	fn a_new_id_is_not_blended() {
		let mut p = Pair::default();
		p.note(10, &[pt(1, 5, 0.0)]);
		p.note(11, &[pt(1, 6, 10.0)]);
		let mut out = Vec::new();
		p.blended(0.5, &mut out);
		assert_eq!(out, vec![pt(1, 6, 10.0)]);
	}

	#[test]
	fn the_same_field_again_replaces_and_old_fields_do_not_blend() {
		let mut p = Pair::default();
		p.note(10, &[pt(1, 5, 0.0)]);
		p.note(11, &[pt(1, 5, 10.0)]);
		p.note(11, &[pt(1, 5, 20.0)]);
		assert_eq!(p.prev_frames, Some(10));
		let mut out = Vec::new();
		p.blended(0.5, &mut out);
		assert_eq!(out[0].pos[0], 10.0);
		p.note(30, &[pt(1, 5, 40.0)]);
		p.blended(0.5, &mut out);
		assert_eq!(out[0].pos[0], 40.0, "19 fields apart: drawn where it is");
	}

	fn feed(fields: &[u32]) -> Feed {
		let mut f = Feed::default();
		for &k in fields {
			f.push(k, &[pt(1, k, 0.0)]);
		}
		f
	}

	/// [b136 W4] RV135 m1: a render that skips fields still hands each skipped field's points once (build 135 kept only two fields).
	#[test]
	fn a_skipped_field_reaches_the_reader_once() {
		let mut f = feed(&[8, 9, 10]);
		assert!(f.take().lost.is_empty(), "the first read hands no older field");
		for k in [11, 12, 13, 14] {
			f.push(k, &[pt(1, k, 0.0)]);
		}
		let got = f.take();
		assert_eq!(got.frames, Some(14));
		assert_eq!(got.lost.iter().map(|e| e.0).collect::<Vec<_>>(), vec![11, 12, 13]);
		assert!(f.take().lost.is_empty(), "handed once");
	}

	/// [b136 W4] A render faster than the game (the previous field pushed first, then the newest, as `shown` does): no doubling.
	#[test]
	fn a_fast_render_hands_nothing_twice() {
		let mut f = feed(&[10, 11]);
		assert!(f.take().lost.is_empty());
		for _ in 0..3 {
			f.push(10, &[pt(1, 10, 0.0)]);
			f.push(11, &[pt(1, 11, 0.0)]);
			assert!(f.take().lost.is_empty());
		}
		f.push(11, &[pt(1, 11, 0.0)]);
		f.push(12, &[pt(1, 12, 0.0)]);
		assert!(f.take().lost.is_empty(), "one field forward: the old one was read");
	}

	/// [b136 W4] A counter that went back (a new world) or jumped far hands no stale fields.
	#[test]
	fn a_new_world_hands_no_old_fields() {
		let mut f = feed(&[500, 501]);
		f.take();
		f.push(3, &[pt(1, 3, 0.0)]);
		assert!(f.take().lost.is_empty());
		f.push(100_003, &[pt(1, 9, 0.0)]);
		assert!(f.take().lost.is_empty(), "past GAP");
	}

	#[test]
	fn beam_ends_blend_too() {
		let mut p = Pair::default();
		p.note(1, &[WfxPoint { to: Some([0.0; 3]), ..pt(3, 1, 0.0) }]);
		p.note(2, &[WfxPoint { to: Some([4.0, 0.0, 0.0]), ..pt(3, 1, 0.0) }]);
		let mut out = Vec::new();
		p.blended(0.5, &mut out);
		assert_eq!(out[0].to, Some([2.0, 0.0, 0.0]));
	}
}
