//! Session-only recording shortcut. The packs still own the regional health and ammo writes.
use std::sync::atomic::{AtomicBool, Ordering};
use winit::event::WindowEvent;

static SHIFT: AtomicBool = AtomicBool::new(false);
pub const GOD: u32 = 1;
pub const AMMO: u32 = 2;
pub const BOTH: u32 = 8; // 4 is R&C2's bolt command
pub const HELP: &str = "SHIFT F6  GOD MODE AND INFINITE AMMO / RESTORE";

/// Observe modifiers even when a menu or the free camera consumes the key.
pub fn modifiers(event: &WindowEvent) {
	match event {
		WindowEvent::ModifiersChanged(m) => SHIFT.store(m.state().shift_key(), Ordering::Relaxed),
		WindowEvent::Focused(false) => SHIFT.store(false, Ordering::Relaxed),
		_ => {}
	}
}

pub fn f6() -> u32 {
	if SHIFT.load(Ordering::Relaxed) { BOTH } else { AMMO }
}

/// Return the individual toggle edges. A manual change takes over from the preset.
/// Unrelated commands (e.g. +bolts) pass through without disturbing the snapshot.
pub fn edges(saved: &mut Option<u32>, god: bool, ammo: bool, keys: u32) -> u32 {
	let mask = GOD | AMMO;
	if keys & mask != 0 {
		*saved = None;
		return keys & !BOTH;
	}
	if keys & BOTH == 0 {
		return keys;
	}
	let before = u32::from(god) * GOD | u32::from(ammo) * AMMO;
	let next = saved.take().unwrap_or_else(|| {
		*saved = Some(before);
		mask
	});
	(keys & !BOTH) | (before ^ next)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn recording_round_trips_every_manual_combination() {
		for initial in 0..4 {
			let mut saved = None;
			let diff = edges(&mut saved, initial & GOD != 0, initial & AMMO != 0, BOTH);
			assert_eq!(initial ^ diff, GOD | AMMO);
			assert_eq!(edges(&mut saved, true, true, 4), 4);
			assert_eq!(saved, Some(initial));
			assert_eq!(edges(&mut saved, true, true, BOTH), diff);
			assert_eq!(saved, None);
		}
	}

	#[test]
	fn individual_key_takes_over() {
		let mut saved = Some(0);
		assert_eq!(edges(&mut saved, true, true, AMMO), AMMO);
		assert_eq!(saved, None);
		assert_eq!(edges(&mut saved, true, false, BOTH), AMMO);
		assert_eq!(saved, Some(GOD));
	}
}
