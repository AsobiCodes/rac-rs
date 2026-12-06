//! [PC] #81 #92 #97 #105: the run log's surface line. Players report lava and ice ground missing where the developer never sees it,
//! so the player's log.txt says, per level, what the liquid / ice surfaces drew: the window, Culling, Draw distance and Water rows,
//! and over the level's frames the RAM ocean batches and triangles (first pass) and the Gaspar second-pass lava triangles, the
//! queue-C pool strips (Hoven sea and ice floor) and how many of them took the ice / cold slots, as min / max over the frames that
//! had any, plus the frames where a surface the level had went empty. Two lines per level at most (after `FIRST` and `SECOND`
//! frames on it, and once more on leaving a level not reported yet); the per-frame cost is a few compares under one lock.
//! The adapter, backend and the scene MSAA count are logged once at start (gpu setup's `gpu:` / `render:` lines).

use std::sync::Mutex;

/// Frames on a level before the first line (a few seconds of play), and before the second.
const FIRST: u32 = 600;
const SECOND: u32 = 7200;

/// One frame's surface counts (`Gpu::pass_oceans`).
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(crate) struct Frame {
	pub batches: u32,
	pub ocean_tris: u32,
	pub lava_tris: u32,
	pub pools: u32,
	pub ice_pools: u32,
}

/// The settings the line names (read when it is written).
pub(crate) struct Setup {
	pub size: (u32, u32),
	pub culling: bool,
	pub draw: u8,
	pub water: u8,
}

/// min / max over the frames with a nonzero count, and the frames at 0 after the first nonzero one.
#[derive(Clone, Copy, Default, Debug)]
struct Span {
	min: u32,
	max: u32,
	gaps: u32,
}

impl Span {
	fn add(&mut self, v: u32) {
		if v == 0 {
			self.gaps += (self.max > 0) as u32;
			return;
		}
		self.min = if self.max == 0 { v } else { self.min.min(v) };
		self.max = self.max.max(v);
	}

	fn text(&self) -> String {
		format!("{}..{} (0 in {} frames)", self.min, self.max, self.gaps)
	}
}

#[derive(Default, Debug)]
pub(crate) struct Tally {
	level: Option<usize>,
	frames: u32,
	batches: u32,
	ocean: Span,
	lava: Span,
	pools: Span,
	ice: Span,
	lines: u8,
}

impl Tally {
	/// Counts one frame on `level`; returns the lines due now (a level change closes the old level's tally first).
	pub(crate) fn feed(&mut self, level: usize, f: Frame, setup: impl Fn() -> Setup) -> Vec<String> {
		let mut out = Vec::new();
		if self.level != Some(level) {
			if self.level.is_some() && self.lines == 0 && self.frames > 60 {
				out.push(self.line(&setup()));
			}
			*self = Tally { level: Some(level), ..Default::default() };
		}
		self.frames += 1;
		self.batches = self.batches.max(f.batches);
		self.ocean.add(f.ocean_tris);
		self.lava.add(f.lava_tris);
		self.pools.add(f.pools);
		self.ice.add(f.ice_pools);
		if self.frames == FIRST || self.frames == SECOND {
			out.push(self.line(&setup()));
			self.lines += 1;
		}
		out
	}

	fn line(&self, s: &Setup) -> String {
		format!(
			"surfaces: level {} after {} frames, window {}x{}, culling {}, draw distance {}, water {}; RAM ocean batches {}, ocean tris {}, lava second pass tris {}, pool strips {}, ice/cold pool strips {}",
			self.level.unwrap_or(0),
			self.frames,
			s.size.0,
			s.size.1,
			if s.culling { "on" } else { "off" },
			s.draw,
			s.water,
			self.batches,
			self.ocean.text(),
			self.lava.text(),
			self.pools.text(),
			self.ice.text()
		)
	}
}

static TALLY: Mutex<Option<Tally>> = Mutex::new(None);

/// Render thread, once per frame: counts the frame and writes the due lines to the run log.
pub(crate) fn frame(level: usize, f: Frame, setup: impl Fn() -> Setup) {
	let lines = {
		let mut t = TALLY.lock().unwrap_or_else(|e| e.into_inner());
		t.get_or_insert_with(Tally::default).feed(level, f, setup)
	};
	for l in lines {
		crate::loadlog::say(|| l);
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn setup() -> Setup {
		Setup { size: (3440, 1440), culling: true, draw: 2, water: 3 }
	}

	#[test]
	fn one_line_after_first_frames_with_spans_and_gaps() {
		let mut t = Tally::default();
		let mut lines = Vec::new();
		for k in 0..FIRST {
			let lava = if k % 10 == 0 { 0 } else { 40 + k % 3 };
			lines.extend(t.feed(9, Frame { batches: 1, ocean_tris: 900, lava_tris: lava, pools: 0, ice_pools: 0 }, setup));
		}
		assert_eq!(lines.len(), 1);
		let l = &lines[0];
		assert!(l.contains("level 9 after 600 frames, window 3440x1440, culling on"), "{l}");
		assert!(l.contains("ocean tris 900..900 (0 in 0 frames)"), "{l}");
		assert!(l.contains("lava second pass tris 40..42 (0 in 59 frames)"), "{l}");
		assert!(l.contains("pool strips 0..0 (0 in 0 frames)"), "{l}");
	}

	#[test]
	fn level_change_reports_an_unreported_level_once() {
		let mut t = Tally::default();
		for _ in 0..100 {
			assert!(t.feed(12, Frame { pools: 30, ice_pools: 12, ..Default::default() }, setup).is_empty());
		}
		let l = t.feed(9, Frame::default(), setup);
		assert_eq!(l.len(), 1);
		assert!(l[0].contains("level 12 after 100 frames") && l[0].contains("ice/cold pool strips 12..12"), "{}", l[0]);
		assert!(t.feed(12, Frame::default(), setup).is_empty(), "a short visit (<= 60 frames) is not reported");
	}
}
