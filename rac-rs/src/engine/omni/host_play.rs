//! [b84 C] ABI 1.7 `play_status` and `bolts` (OpenRAC SDK 1.8 / 1.9 semantics), derived from what `omni::game::Game` already holds.
//!
//! Phase, once per logic tick (`tick`, called from omni::tick on the worker thread) from the events snapshot (events.rs):
//! - the front end (title screen and its menus)                          -> FRONT_END 1
//! - the level loop is ending (`exit`) or no level word                  -> LOADING 2   (the flights between planets, loads)
//! - `Game::modes` name "gameplay"                                       -> PLAYING 3
//! - names "movie", "cutscene", "ship" (landing / take-off), "screen"    -> SCENE 4
//! - names "pause", "dialog", "vendor"                                   -> MENU 5
//! - any other mode (R&C2's boot / title-menu "unknown")                 -> LOADING 2
//! Both packs use these same names for their `modes` tables, so the mapping is game-neutral. `level` = the level word when it is a level of the
//! game (`0..Game::levels`), else -1; `levels` = `Game::levels`.
//!
//! `loads` counts level loads: +1 when a level starts after the front end / a load, when the level word changes, and when the level loop ended
//! (`exit` seen) and the same level runs again (the in-place remake after a death, a travel to the same level, a reload of a save).
//!
//! `bolts` reads / adds the binding's field "bolts" (an i32 in RAM), clamped to 0..=i32::MAX.

use super::cabi::{Host, OmniPlay};
use super::binding::Binding;
use std::ffi::c_void;
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};

pub const PLAY_NONE: i32 = 0;
pub const PLAY_FRONT_END: i32 = 1;
pub const PLAY_LOADING: i32 = 2;
pub const PLAY_PLAYING: i32 = 3;
pub const PLAY_SCENE: i32 = 4;
pub const PLAY_MENU: i32 = 5;

/// The phase of one snapshot: `mode_name` is the `omni.mode()` name (events.rs `mode_name` before its title / loading shortcuts apply).
pub fn phase_of(front: bool, exit: bool, level_word_ok: bool, mode_name: &str) -> i32 {
	if front {
		return PLAY_FRONT_END;
	}
	if exit || !level_word_ok {
		return PLAY_LOADING;
	}
	match mode_name {
		"gameplay" => PLAY_PLAYING,
		"movie" | "cutscene" | "ship" | "screen" => PLAY_SCENE,
		"pause" | "dialog" | "vendor" => PLAY_MENU,
		_ => PLAY_LOADING,
	}
}

/// The load counter's state machine (see the module doc).
#[derive(Default, Debug)]
pub struct Loads {
	prev: i32,
	saw_exit: bool,
	pub count: u32,
}

impl Loads {
	pub fn new() -> Loads {
		Loads { prev: -1, saw_exit: false, count: 0 }
	}

	/// One tick: `level` = the level of the game or -1, `exit` = the level loop is ending, `front` = the front end runs. True when `count` moved.
	pub fn step(&mut self, level: i32, exit: bool, front: bool) -> bool {
		if front {
			self.prev = -1;
			self.saw_exit = false;
			return false;
		}
		if exit {
			self.saw_exit = true;
			return false;
		}
		if level < 0 {
			self.prev = -1;
			return false;
		}
		if level != self.prev || self.saw_exit {
			self.count += 1;
			self.prev = level;
			self.saw_exit = false;
			return true;
		}
		false
	}
}

static PHASE: AtomicI32 = AtomicI32::new(PLAY_LOADING);
static LEVEL: AtomicI32 = AtomicI32::new(-1);
static LOADS: AtomicU32 = AtomicU32::new(0);
static TRACK: std::sync::Mutex<Option<Loads>> = std::sync::Mutex::new(None);

/// The phase of the last tick (before the first tick: LOADING).
pub fn phase() -> i32 {
	PHASE.load(Ordering::Relaxed)
}

/// Once per logic tick on the worker thread, after the field ran: updates what `play_status` answers, drops the HUD lines at a level change
/// and hands the lines to the draw slot while the phase is PLAYING.
pub fn tick(ram: &[u8]) {
	let s = super::events::snapshot(ram, super::events::FRONT.load(Ordering::Relaxed));
	let g = super::game::get();
	let level = super::native_host::loaded_level_of(s.level_word);
	let mode = g.modes.iter().find(|m| m.0 == s.mode).map_or("unknown", |m| m.1);
	let phase = phase_of(s.front, s.exit, level >= 0, mode);
	let moved = {
		let mut t = TRACK.lock().unwrap_or_else(|e| e.into_inner());
		let t = t.get_or_insert_with(Loads::new);
		let moved = t.step(level, s.exit, s.front);
		LOADS.store(t.count, Ordering::Relaxed);
		moved
	};
	PHASE.store(phase, Ordering::Relaxed);
	LEVEL.store(if phase == PLAY_FRONT_END { -1 } else { level }, Ordering::Relaxed);
	if moved {
		super::hud_text::clear_all();
	}
	super::hud_text::refresh(phase == PLAY_PLAYING);
}

/// What `play_status` answers now.
pub fn status() -> OmniPlay {
	OmniPlay { size: std::mem::size_of::<OmniPlay>() as u32, phase: phase(), level: LEVEL.load(Ordering::Relaxed), levels: super::game::get().levels, loads: LOADS.load(Ordering::Relaxed) }
}

unsafe extern "C" fn play_status_cb(_user: *mut c_void, out: *mut OmniPlay) -> i32 {
	if out.is_null() {
		return -1;
	}
	let st = status();
	// SAFETY: `out` is one OmniPlay the loader gave; only the fields up to its own `size` are written (20 bytes today).
	unsafe {
		let want = (*out).size;
		if want != 0 && (want as usize) < std::mem::size_of::<OmniPlay>() {
			return -1;
		}
		*out = st;
	}
	0
}

/// The address of the binding's field "bolts" (ntsc column: both discs have that data layout, see layout.rs): a `base + offset` or an absolute
/// address.
pub fn bolts_addr(b: &Binding) -> Option<u32> {
	let f = b.fields.iter().find(|f| f.name == "bolts")?;
	match &f.base {
		Some(base) => b.base(base, true).map(|a| a.wrapping_add(f.offset)),
		None => Some(f.ntsc).filter(|&a| a != 0),
	}
}

/// Adds `add` to the i32 at `addr` of `ram` (clamped to 0..=i32::MAX) and returns it; None when the word is outside the image.
pub fn add_bolts(ram: &mut [u8], addr: u32, add: i32) -> Option<i32> {
	let a = addr as usize;
	let w = ram.get_mut(a..a.checked_add(4)?)?;
	let cur = i32::from_le_bytes([w[0], w[1], w[2], w[3]]);
	let new = if add == 0 { cur } else { cur.saturating_add(add).max(0) };
	if add != 0 {
		w.copy_from_slice(&new.to_le_bytes());
	}
	Some(new)
}

unsafe extern "C" fn bolts_cb(user: *mut c_void, add: i32, total: *mut i32) -> i32 {
	let Some(c) = super::host::cpu() else { return -1 };
	let Some(addr) = bolts_addr(&super::host::state(user).binding) else { return -1 };
	let Some(addr) = super::host::real_addr(user, c, addr, 4) else { return -1 };
	match add_bolts(&mut c.mem.ram, addr, add) {
		Some(n) => {
			if !total.is_null() {
				// SAFETY: `total` is one i32 the loader gave.
				unsafe { *total = n };
			}
			0
		}
		None => -1,
	}
}

/// Sets the ABI 1.7 `play_status` and `bolts` entries (`bolts` only when the binding has the field).
pub fn fill(h: &mut Host, b: &Binding) {
	h.play_status = Some(play_status_cb);
	if bolts_addr(b).is_some() {
		h.bolts = Some(bolts_cb);
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_phase_follows_the_mode_names_of_both_packs() {
		assert_eq!(phase_of(true, false, false, "gameplay"), PLAY_FRONT_END);
		assert_eq!(phase_of(false, true, true, "gameplay"), PLAY_LOADING);
		assert_eq!(phase_of(false, false, false, "gameplay"), PLAY_LOADING);
		assert_eq!(phase_of(false, false, true, "gameplay"), PLAY_PLAYING);
		for m in ["movie", "cutscene", "ship", "screen"] {
			assert_eq!(phase_of(false, false, true, m), PLAY_SCENE, "{m}");
		}
		for m in ["pause", "dialog", "vendor"] {
			assert_eq!(phase_of(false, false, true, m), PLAY_MENU, "{m}");
		}
		assert_eq!(phase_of(false, false, true, "unknown"), PLAY_LOADING);
	}

	#[test]
	fn loads_count_levels_and_in_place_remakes() {
		let mut l = Loads::new();
		assert!(!l.step(-1, false, true), "the title");
		assert!(l.step(3, false, false), "a level starts");
		assert!(!l.step(3, false, false), "still there");
		assert!(!l.step(3, true, false), "the loop ends");
		assert!(l.step(3, false, false), "the same level again (a death)");
		assert_eq!(l.count, 2);
		assert!(l.step(4, false, false), "another level without an exit tick");
		assert!(!l.step(-1, false, false), "no level word");
		assert!(l.step(4, false, false), "back in level 4 after a gap");
		assert!(!l.step(-1, false, true));
		assert!(l.step(4, false, false), "title, then the same level");
		assert_eq!(l.count, 5);
	}

	#[test]
	fn bolts_read_add_and_clamp() {
		let mut ram = vec![0u8; 32];
		ram[8..12].copy_from_slice(&100i32.to_le_bytes());
		assert_eq!(add_bolts(&mut ram, 8, 0), Some(100));
		assert_eq!(add_bolts(&mut ram, 8, 50), Some(150));
		assert_eq!(i32::from_le_bytes(ram[8..12].try_into().unwrap()), 150);
		assert_eq!(add_bolts(&mut ram, 8, -1000), Some(0));
		ram[8..12].copy_from_slice(&i32::MAX.to_le_bytes());
		assert_eq!(add_bolts(&mut ram, 8, 5), Some(i32::MAX));
		assert_eq!(add_bolts(&mut ram, 30, 1), None, "outside the image");
		assert_eq!(add_bolts(&mut ram, u32::MAX, 1), None);
	}

	#[test]
	fn the_wire_struct_sizes_match_the_contract() {
		assert_eq!(std::mem::size_of::<OmniPlay>(), 20);
		assert_eq!(std::mem::size_of::<super::super::cabi::OmniHudText>(), 84);
		assert_eq!(std::mem::size_of::<Host>(), super::super::cabi::HOST_SIZE_V1_8);
	}
}
