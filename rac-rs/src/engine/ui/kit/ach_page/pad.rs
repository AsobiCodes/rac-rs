//! Held input for a native achievement list. The pack supplies its disc's
//! Back buttons and latches the closing press until release.
use std::sync::atomic::{AtomicU16, AtomicU8, Ordering};
use crate::achievements as a;

static LAST: AtomicU16 = AtomicU16::new(0);
static HOLD: AtomicU8 = AtomicU8::new(0);
const P_L1: u16 = 0x04;
const P_R1: u16 = 0x08;
const P_LEFT: u16 = 0x8000;
const P_RIGHT: u16 = 0x2000;
const P_UP: u16 = 0x1000;
const P_DOWN: u16 = 0x4000;

/// -1 up, 1 down, 0 none: the d-pad or the left stick (`s` = [rx, ry, lx, ly]; |byte - 0x7f| > 0x2f).
pub fn vert(b: u16, s: [u8; 4]) -> i32 {
	let ly = i32::from(s[3]) - 0x7f;
	if b & P_UP != 0 || ly < -0x2f {
		-1
	} else if b & P_DOWN != 0 || ly > 0x2f {
		1
	} else {
		0
	}
}

fn delta(b: u16, s: [u8; 4], new: u16, page: usize) -> isize {
	let dir = vert(b, s);
	let hold = if dir != 0 { HOLD.load(Ordering::Relaxed).saturating_add(1) } else { 0 };
	// Preserve the repeat phase beyond 255 fields.
	HOLD.store(if hold == 252 { 24 } else { hold }, Ordering::Relaxed);
	if dir != 0 && (hold == 1 || (hold > 20 && hold % 4 == 0)) {
		dir as isize
	} else if new & (P_LEFT | P_L1) != 0 {
		-(page as isize)
	} else if new & (P_RIGHT | P_R1) != 0 {
		page as isize
	} else {
		0
	}
}

/// Some(mask) consumes this field, even when no buttons need latching.
pub fn field(host: bool, b: u16, s: [u8; 4], close_mask: u16) -> Option<u16> {
	if !host || !a::is_open() {
		LAST.store(0, Ordering::Relaxed);
		HOLD.store(0, Ordering::Relaxed);
		return None;
	}
	let new = b & !LAST.swap(b, Ordering::Relaxed);
	if new & close_mask != 0 {
		a::close();
		return Some(b & close_mask);
	}
	let page = super::CARDS - usize::from(a::cheated());
	let d = delta(b, s, new, page);
	if d != 0 {
		if let Some(view) = a::list_view() {
			a::move_focus(d, page, view.rows.len());
		}
	}
	Some(0)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn page_buttons_move_by_the_actual_number_of_cards_and_long_holds_repeat() {
		let s = [0x80; 4];
		assert_eq!(delta(0, s, P_LEFT, 4), -4);
		assert_eq!(delta(0, s, P_R1, 5), 5);
		for n in 1..=512 {
			assert_eq!(delta(P_DOWN, s, 0, 5), isize::from(n == 1 || (n > 20 && n % 4 == 0)), "{n}");
		}
		assert_eq!(delta(0, s, 0, 5), 0);
	}
}
