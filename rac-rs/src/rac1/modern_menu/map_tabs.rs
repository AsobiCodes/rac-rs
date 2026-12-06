//! The modern planet map's pad / key scheme (GitHub #104): on the map L1 / R1 switch the pause TABS like on every other modern page
//! (so the Map tab is no dead end for a controller), and the planets move to L2 / R2. Retail's map pages know L1 / R1 as "previous /
//! next map"; the worker's pad filter (`filter`, called from `title_host::filter` once per field) hands the game L2 / R2 as those two
//! presses and keeps the physical L1 / R1 away from it; the main thread (`map_host::begin`) turns each new L1 / R1 press into the tab
//! step (`take_step`, `target`). Mouse clicks on the key rows press the game's L1 / R1 directly (they bypass the filter) and are unchanged.
use super::map_host;
use crate::retail::menu_model::text::{Btn, RichText, Span};
use std::sync::atomic::{AtomicI8, AtomicU16, Ordering};

const L2: u16 = 1;
const R2: u16 = 2;
const L1: u16 = 4;
const R1: u16 = 8;
const SHOULDERS: u16 = L1 | R1 | L2 | R2;

/// The previous field's held bits while the map is up; all bits set while it is not, so a shoulder button still held from the press
/// that opened the Map tab is no new press on the map's first field (v0.5.2 review).
static PREV: AtomicU16 = AtomicU16::new(u16::MAX);
static STEP: AtomicI8 = AtomicI8::new(0);

/// The game's bits for the held bits `b` (L2 / R2 become L1 / R1, the physical L1 / R1 are dropped) and the tab step of a NEW L1 / R1
/// press against the previous field's bits `prev` (-1 L1, +1 R1, 0 none; both at once cancel).
pub fn remap(b: u16, prev: u16) -> (u16, i8) {
	let game = (b & !SHOULDERS) | if b & L2 != 0 { L1 } else { 0 } | if b & R2 != 0 { R1 } else { 0 };
	let fresh = b & !prev;
	let step = (fresh & R1 != 0) as i8 - (fresh & L1 != 0) as i8;
	(game, step)
}

/// Worker, once per field: while the modern map page is up the game's pad is `remap`ped; the tab step waits for the main thread.
pub fn filter(b: &mut u16) {
	if !map_host::up() {
		PREV.store(u16::MAX, Ordering::Relaxed);
		return;
	}
	let (game, step) = remap(*b, PREV.swap(*b, Ordering::Relaxed));
	*b = game;
	if step != 0 {
		STEP.store(step, Ordering::Relaxed);
	}
}

/// Main thread: the pending tab step (taken).
pub fn take_step() -> i8 {
	STEP.swap(0, Ordering::Relaxed)
}

/// The tab `step` away from `cur` among `n` tabs, wrapping; None without tabs.
pub fn target(cur: usize, n: usize, step: i8) -> Option<usize> {
	(n > 0).then(|| (cur as isize + step as isize).rem_euclid(n as isize) as usize)
}

/// A key row's text with L1 / R1 shown as L2 / R2 (the planet rows: the keys that now switch the planets).
pub fn planet_keys(r: &RichText) -> RichText {
	RichText(
		r.0.iter()
			.map(|s| match s {
				Span::Button(Btn::L1) => Span::Button(Btn::L2),
				Span::Button(Btn::R1) => Span::Button(Btn::R2),
				o => o.clone(),
			})
			.collect(),
	)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn l2_r2_are_the_games_planet_keys_and_l1_r1_never_reach_it() {
		assert_eq!(remap(L2, 0), (L1, 0));
		assert_eq!(remap(R2 | 0x40, 0), (R1 | 0x40, 0));
		assert_eq!(remap(L1, 0).0, 0);
		assert_eq!(remap(R1 | 0x10, 0).0, 0x10);
	}

	#[test]
	fn a_new_shoulder_press_is_one_tab_step() {
		assert_eq!(remap(L1, 0).1, -1);
		assert_eq!(remap(R1, 0).1, 1);
		assert_eq!(remap(R1, R1).1, 0, "held: no repeat");
		assert_eq!(remap(L1 | R1, 0).1, 0);
		assert_eq!(remap(L2, 0).1, 0, "L2 only moves the planet");
		assert_eq!(remap(R1, u16::MAX), (0, 0), "held from before the map came up: no step on its first field");
	}

	#[test]
	fn tabs_wrap() {
		assert_eq!(target(0, 6, -1), Some(5));
		assert_eq!(target(5, 6, 1), Some(0));
		assert_eq!(target(2, 6, 1), Some(3));
		assert_eq!(target(0, 0, 1), None);
	}

	#[test]
	fn the_planet_rows_name_l2_r2() {
		let r = RichText(vec![Span::Button(Btn::L1), Span::Text("Previous".into()), Span::Button(Btn::R1), Span::Button(Btn::Cross)]);
		let o = planet_keys(&r);
		assert_eq!(o.0[0], Span::Button(Btn::L2));
		assert_eq!(o.0[2], Span::Button(Btn::R2));
		assert_eq!(o.0[3], Span::Button(Btn::Cross));
	}
}
