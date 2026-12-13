//! [b129 T2] RAC_VEG_REMOVED=1 (tour tool, off by default, no effect on the picture): after each plant plan the world positions of
//! blade clumps the rules REMOVED are logged, so a tour can stand Ratchet on one and look at what the ground shows there
//! (build 127 tour item 13: the grass rule's removed clumps). One line per sample:
//! `veg-removed: tex T why W at X Y Z` (T = terrain texture index, or `tie N` for a grass block; W = not_grass, covered, no_ground,
//! ground_off, bad_surface, dirt_margin). At most `PER_KEY` evenly spread samples per (texture, reason) and the total count
//! (`veg-removed: tex T why W total N`). The clump list comes from `spots::spots` / `tie_spots` (every candidate the tests dropped).

use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};

/// Samples logged per (texture, reason).
pub(super) const PER_KEY: usize = 24;
/// Kept per key before sampling (the rest is only counted).
const KEEP: usize = 4096;

const WHY: [&str; 7] = ["kept", "not_grass", "covered", "no_ground", "ground_off", "bad_surface", "dirt_margin"];

pub(super) fn on() -> bool {
	static ON: OnceLock<bool> = OnceLock::new();
	*ON.get_or_init(|| std::env::var("RAC_VEG_REMOVED").is_ok_and(|v| v == "1"))
}

/// (texture key, reason) -> (count, kept positions). Tie spots use `0x1_0000 | tie index` like `Spot::tex`.
#[derive(Default)]
pub(super) struct Store(BTreeMap<(u32, u8), (usize, Vec<[f32; 3]>)>);

impl Store {
	pub(super) fn note(&mut self, why: u8, tex: u32, p: [f32; 3]) {
		let e = self.0.entry((tex, why)).or_default();
		e.0 += 1;
		// The KEEP smallest positions by (x, y, z), kept sorted: the kept set is the same whatever order the threads came in.
		let at = e.1.partition_point(|q| q.iter().zip(&p).map(|(a, b)| a.total_cmp(b)).find(|o| o.is_ne()).is_none_or(|o| o.is_lt()));
		if at < KEEP {
			e.1.insert(at, p);
			e.1.truncate(KEEP);
		}
	}

	/// The log lines, sorted by texture then reason; the samples are the kept positions sorted by (x, y, z) and taken evenly, so
	/// two runs of the same level print the same lines whatever the thread order was.
	pub(super) fn lines(&self) -> Vec<String> {
		let mut out = Vec::new();
		for (&(tex, why), (n, v)) in &self.0 {
			let name = if tex & 0x1_0000 != 0 { format!("tie {}", tex & 0xffff) } else { format!("tex {tex}") };
			let w = WHY.get(why as usize).copied().unwrap_or("?");
			out.push(format!("veg-removed: {name} why {w} total {n}"));
			let mut v = v.clone();
			v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
			let step = (v.len() / PER_KEY).max(1);
			for p in v.iter().step_by(step).take(PER_KEY) {
				out.push(format!("veg-removed: {name} why {w} at {:.2} {:.2} {:.2}", p[0], p[1], p[2]));
			}
		}
		out
	}
}

fn store() -> &'static Mutex<Store> {
	static S: OnceLock<Mutex<Store>> = OnceLock::new();
	S.get_or_init(Default::default)
}

/// A dropped clump (`why` 1..=6 as in `spots`). Called from the parallel candidate loops: a no-op unless the switch is on.
pub(super) fn note(why: usize, tex: u32, p: [f32; 3]) {
	if on() && why != 0 {
		if let Ok(mut s) = store().lock() {
			s.note(why as u8, tex, p);
		}
	}
}

/// Print and clear what `note` collected (end of `spots::spots`).
pub(super) fn flush() {
	if !on() {
		return;
	}
	let s = store().lock().map(|mut s| std::mem::take(&mut *s));
	if let Ok(s) = s {
		for l in s.lines() {
			eprintln!("{l}");
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The lines: a total per (texture, reason), at most PER_KEY samples, sorted, the same whatever order the clumps came in.
	#[test]
	fn lines_are_capped_sorted_and_order_free() {
		let pts: Vec<[f32; 3]> = (0..100).map(|i| [i as f32, (i * 7 % 13) as f32, 1.0]).collect();
		let (mut a, mut b) = (Store::default(), Store::default());
		for &p in &pts {
			a.note(1, 12, p);
		}
		for &p in pts.iter().rev() {
			b.note(1, 12, p);
		}
		a.note(6, 0x1_0003, [1.0, 2.0, 3.0]);
		let (la, lb) = (a.lines(), b.lines());
		assert_eq!(la[0], "veg-removed: tex 12 why not_grass total 100");
		assert_eq!(la[1..1 + PER_KEY].len(), PER_KEY);
		assert!(la[1].ends_with("at 0.00 0.00 1.00"));
		assert_eq!(la[..=PER_KEY], lb[..=PER_KEY]);
		assert!(la.contains(&"veg-removed: tie 3 why dirt_margin total 1".to_string()));
		assert!(la.contains(&"veg-removed: tie 3 why dirt_margin at 1.00 2.00 3.00".to_string()));
	}

	#[test]
	fn few_clumps_are_all_listed() {
		let mut s = Store::default();
		s.note(2, 5, [3.0, 0.0, 0.0]);
		s.note(2, 5, [1.0, 0.0, 0.0]);
		let l = s.lines();
		assert_eq!(l.len(), 3);
		assert!(l[1].contains("at 1.00") && l[2].contains("at 3.00"));
	}
}
