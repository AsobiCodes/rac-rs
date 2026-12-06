//! [b100 E1] Which look the modern screens take: Modern 1.0 (`V1`, the approved v0.5 mockup, today's prims pixel for pixel) or
//! Modern 2.0 (`V2`, the AM2016-style skin of build 100: chamfered boxes, gold / cyan, the skin art of `skin_art`). The GLOBAL
//! default is V1, so every existing test sees Modern 1.0; a pack's style init calls `set(Skin::V2)` unless the player's key says
//! `modern1`. `scoped` overrides the skin for the calling thread only (tests of any crate run in parallel without touching the
//! global). `cards` = the launcher knob `menugrid=cards` (the chamfered-card weapon grid instead of the honeycomb).
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Skin {
	/// Modern 1.0: today's look.
	#[default]
	V1,
	/// Modern 2.0: the AM2016 style.
	V2,
}

static GLOBAL: AtomicU8 = AtomicU8::new(0);
static CARDS: AtomicBool = AtomicBool::new(false);

thread_local! {
	static SKIN_OVERRIDE: Cell<Option<Skin>> = const { Cell::new(None) };
	static CARDS_OVERRIDE: Cell<Option<bool>> = const { Cell::new(None) };
}

fn from_u8(v: u8) -> Skin {
	if v == 1 { Skin::V2 } else { Skin::V1 }
}

/// The skin in force on this thread: the `scoped` override, else the global one.
pub fn get() -> Skin {
	SKIN_OVERRIDE.with(|o| o.get()).unwrap_or_else(|| from_u8(GLOBAL.load(Ordering::Relaxed)))
}

/// Modern 2.0 is in force.
pub fn v2() -> bool {
	get() == Skin::V2
}

/// Sets the global skin (the pack's style init, the in-game Menu style row). Modern 2.0 starts decoding the skin art on a
/// background thread, so the first menu that opens does not pay for it.
pub fn set(s: Skin) {
	GLOBAL.store(if s == Skin::V2 { 1 } else { 0 }, Ordering::Relaxed);
	if s == Skin::V2 {
		super::skin_art::prefetch();
	}
}

/// The weapon grid is the chamfered-card one (`menugrid=cards`) instead of the honeycomb.
pub fn cards() -> bool {
	CARDS_OVERRIDE.with(|o| o.get()).unwrap_or_else(|| CARDS.load(Ordering::Relaxed))
}

pub fn set_cards(on: bool) {
	CARDS.store(on, Ordering::Relaxed);
}

/// Restores a thread-local override when dropped (also when `f` panics, so a failing test does not leak its skin).
struct Restore<T: Copy + 'static> {
	key: &'static std::thread::LocalKey<Cell<Option<T>>>,
	old: Option<T>,
}

impl<T: Copy + 'static> Drop for Restore<T> {
	fn drop(&mut self) {
		let old = self.old;
		self.key.with(|o| o.set(old));
	}
}

/// Runs `f` with skin `s` in force on this thread only (nests; the previous override comes back afterwards).
pub fn scoped<R>(s: Skin, f: impl FnOnce() -> R) -> R {
	let old = SKIN_OVERRIDE.with(|o| o.replace(Some(s)));
	let _restore = Restore { key: &SKIN_OVERRIDE, old };
	f()
}

/// Runs `f` with `cards()` = `on` on this thread only (addition to the contract: the card-grid tests).
pub fn scoped_cards<R>(on: bool, f: impl FnOnce() -> R) -> R {
	let old = CARDS_OVERRIDE.with(|o| o.replace(Some(on)));
	let _restore = Restore { key: &CARDS_OVERRIDE, old };
	f()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn scoped_overrides_only_this_thread_and_restores_even_after_a_panic() {
		// The global itself is not asserted: another crate's test may set it; only this thread's override is ours.
		let global = || from_u8(GLOBAL.load(Ordering::Relaxed));
		scoped(Skin::V1, || {
			let inner = scoped(Skin::V2, || (v2(), std::thread::spawn(get).join().ok(), scoped(Skin::V1, get), get()));
			assert_eq!((inner.0, inner.2, inner.3), (true, Skin::V1, Skin::V2), "nested scopes");
			assert!(inner.1.is_some(), "the other thread ran");
			assert_eq!(get(), Skin::V1);
			let r = std::panic::catch_unwind(|| scoped(Skin::V2, || panic!("test")));
			assert!(r.is_err());
			assert_eq!(get(), Skin::V1, "a panic inside the scope restores the skin");
		});
		assert_eq!(get(), global(), "outside every scope the global is in force");
		assert!(scoped_cards(true, cards));
		assert!(!scoped_cards(false, cards));
	}
}
