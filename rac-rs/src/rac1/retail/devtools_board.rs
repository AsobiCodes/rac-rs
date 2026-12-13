//! [PC] TEST ONLY: ship boarding from the dev tools' test feed (RAC_DEVTOOLS_FEED `FIELD:b`, devtools.rs `feed_field`).
//! Inert unless RAC_DEV_TOOLS=1 (environment only: the player's Debug mode never arms it) and the feed asks for it.
//!
//! A Triangle press at the landed ship's anchor makes the ship's interaction callback (Novalis FUN_002a1570, Aridia
//! FUN_0028d220) raise the enter-ship word 0x15f610 = 1 (`sw` at PAL 0x2a1808 / 0x2a190c on level 1); the main gameplay
//! loop consumes it (clears it and, with the ship actor registered at 0x1415f8, calls the ship-travel entry FUN_0028dd78 /
//! FUN_002a20f8: mode 6, the Galactic Map). decomp/notes/level_transition.md, kerwan_environment.md OV:108909 [C].
//! This raises the same word, so retail takes its own boarding path from the next gameplay field (no anchor walk needed).
//! Japan: the word is 0x15f710 (JP twin of FUN_002a1570 = 0x2a3c10, its stores at 0x2a3ea8 / 0x2a3fac; the same +0x100 on
//! levels 0, 1, 3, 4, 10, 18 by rc1/tools/memrefs.py over the JP images) = `va(0x15f610)` through disc_map_jp.rs.

use std::sync::atomic::{AtomicBool, Ordering};

/// PAL enter-ship word (every level: the overlay's shared data part).
pub const BOARD_PAL: u32 = 0x15_f610;

static ASKED: AtomicBool = AtomicBool::new(false);

/// RAC_DEV_TOOLS=1 in the environment (the menu's Debug mode does not count: test only).
fn env_on() -> bool {
	static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
	*ON.get_or_init(|| std::env::var("RAC_DEV_TOOLS").is_ok_and(|v| v == "1"))
}

/// Window thread (the feed): ask for one boarding.
pub fn ask() {
	if env_on() {
		ASKED.store(true, Ordering::Relaxed);
	}
}

/// Worker, before the field runs (field_run.rs `field_begin`): the address to write 1 to, once per request, outside the front
/// end and the title boot. None almost always (one relaxed load).
pub fn take(front: bool, booting: bool) -> Option<u32> {
	if !ASKED.load(Ordering::Relaxed) || front || booting {
		return None;
	}
	ASKED.store(false, Ordering::Relaxed);
	let a = super::disc::va(BOARD_PAL);
	eprintln!("retail: devtools: board: enter-ship word {a:#x} = 1");
	Some(a)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::retail::disc::map_in;

	/// The JP map puts the enter-ship word where the JP ship callback stores it (0x15f710), on every level scope, and
	/// PAL keeps 0x15f610 (no map on PAL).
	#[test]
	fn board_word_maps_to_the_jp_twin_store_on_every_level() {
		for sc in 0..19u8 {
			let segs: &[crate::retail::disc_map::Seg] = crate::retail::disc_map_jp::LEVELS[sc as usize];
			assert_eq!(map_in(segs, BOARD_PAL).0, 0x15_f710, "JP level scope {sc}");
		}
	}

	#[test]
	fn nothing_without_a_request() {
		assert_eq!(take(false, false), None);
	}
}
