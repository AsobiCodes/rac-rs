//! R&C1's route to its modern page hosts (v0.5 modern menu), MAIN THREAD only. The Options page itself (its `Ui`, the eaten closing
//! button, the neutral pad while it is up, the display-frame step) is the engine's `ui::menu_host` (moved there in wave 2 of lane
//! rc2_par so R&C2 can host the same page); this file keeps what is R&C1's: the open request of `retail::modern_swallow`, the other
//! page hosts (title, map, pause, shop, Galactic Map) that take keys and mouse first, the scripted mouse, the watchdog and the focus
//! loss that also clears the menu model's pulses. The window handler feeds it keys, mouse and focus loss as they come; the frame step
//! (`host/handler/frame_ui.rs`) feeds the pad and takes the draw list.
use crate::retail::modern_swallow::Open;
use rac_engine::ui::{menu_host, MouseEvent, PadSample};
use winit::keyboard::KeyCode;

pub use rac_engine::ui::menu_host::{close, from_title, hides_retail, hides_title_menu, map_key, pad_filter, pad_sample, shift, step};

/// Opens the page (main thread). `pad`: the pad now, so a button still down from the press that opened it does not act.
/// False = the pack has no modern menu (nothing opened).
pub fn open(o: Open, pad: Option<PadSample>) -> bool {
	menu_host::open(o.front, o.tab.id(), pad)
}

/// One winit key. True = the press is the page's (the game must not see it); a release always goes on to the game so no key sticks.
/// OS key repeats are dropped (the page has its own repeat, and a repeat of the Enter that opened it must not act).
pub fn key(code: KeyCode, pressed: bool, repeat: bool) -> bool {
	menu_host::note_shift(code, pressed);
	if super::title_host::up() {
		return super::title_host::key(code, pressed, repeat); // [PC] the modern title page owns the keys
	}
	if super::map_host::up() {
		return super::map_host::key(code, pressed, repeat); // [PC] the modern planet map only notes the keyboard (keys stay the game's); before the pause page, which is still closing while the Map tab opens the map
	}
	if super::pause_host::up() {
		return super::pause_host::key(code, pressed, repeat); // [PC] so does the modern pause page
	}
	if super::vendor_host::up() {
		return super::vendor_host::key(code, pressed, repeat); // [PC] the modern shop only notes the keyboard (keys stay the game's)
	}
	if super::ship_host::up() {
		return super::ship_host::key(code, pressed, repeat); // [PC] so does the modern Galactic Map
	}
	menu_host::page_key(code, pressed, repeat)
}

/// A mouse event in window pixels. True = taken (the retail menu behind must not move or click).
pub fn mouse(ev: MouseEvent) -> bool {
	if super::title_host::up() {
		return super::title_host::mouse(ev);
	}
	if super::map_host::up() {
		return super::map_host::mouse(ev); // before the pause page (see `key`)
	}
	if super::pause_host::up() {
		return super::pause_host::mouse(ev);
	}
	if super::vendor_host::up() {
		return super::vendor_host::mouse(ev);
	}
	if super::ship_host::up() {
		return super::ship_host::mouse(ev);
	}
	menu_host::page_mouse(ev)
}

/// The scripted mouse (RAC_RETAIL_MOUSE, `retail/mouse_script.rs`) for the five page hosts: the pointer at (fx, fy), fractions of the
/// window, then the left click, the right click and the release asked for. False = no page host is up (or none has drawn a frame
/// yet): the classic mouse model takes the entry.
pub fn scripted_mouse(fx: f32, fy: f32, click: bool, back: bool, up: bool) -> bool {
	let win = if super::title_host::up() {
		super::title_host::win()
	} else if super::map_host::up() {
		super::map_host::win()
	} else if super::pause_host::up() {
		super::pause_host::win()
	} else if super::vendor_host::up() {
		super::vendor_host::win()
	} else if super::ship_host::up() {
		super::ship_host::win()
	} else {
		return false;
	};
	if win.0 == 0 || win.1 == 0 {
		return false;
	}
	let (x, y) = (fx * win.0 as f32, fy * win.1 as f32);
	mouse(MouseEvent::Move { x, y });
	if click {
		mouse(MouseEvent::Down { button: rac_engine::ui::input::MouseButton::Left, x, y });
	}
	if back {
		mouse(MouseEvent::Down { button: rac_engine::ui::input::MouseButton::Right, x, y });
	}
	if up {
		mouse(MouseEvent::Up { button: rac_engine::ui::input::MouseButton::Left });
	}
	true
}

/// [PC] The watchdog (`watchdog.rs`), once per display frame (`frame_ui`, before the page steps): a page host that is up, finished no
/// page for 1.5 s and has an empty last draw list gives the screen back to the classic menu and mouse. Returns how many it gave up.
pub fn watchdog() -> usize {
	let mut n = 0;
	if super::title_host::silent() {
		super::title_host::trip();
		n += 1;
	}
	if super::pause_host::silent() {
		super::pause_host::trip();
		n += 1;
	}
	if super::vendor_host::silent() {
		super::vendor_host::trip();
		n += 1;
	}
	if super::ship_host::silent() {
		super::ship_host::trip();
		n += 1;
	}
	if super::map_host::silent() {
		super::map_host::trip();
		n += 1;
	}
	if n > 0 {
		eprintln!("modern menu: watchdog: {n} page host(s) up with nothing drawn for 1.5 s: given up (classic screen and mouse back)");
	}
	n
}

/// The window lost the focus: forget held keys, buttons and a slider drag.
pub fn lose_focus() {
	super::title_host::lose_focus();
	super::pause_host::lose_focus();
	super::vendor_host::lose_focus();
	super::ship_host::lose_focus();
	super::map_host::lose_focus();
	crate::retail::menu_model::cmd::clear_pulses(); // no half-finished press survives into a page nobody is watching
	menu_host::lose_focus();
}

/// A modern screen page (pause, title, Galactic Map) is up and steers the game's menu itself, through queued pulses and requests:
/// `retail/input.rs` keeps the pad's buttons away from the classic mouse state then (`mouse_menu::kbd_bits`). The shop keeps the
/// pad as in Classic.
pub fn pad_owned() -> bool {
	super::pause_host::up() || super::title_host::up() || super::ship_host::up()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn menu_keys_map() {
		assert_eq!(map_key(KeyCode::NumpadEnter), Some(rac_engine::ui::UiKey::Enter));
		assert_eq!(map_key(KeyCode::F11), None);
		assert!(!hides_retail() || rac_engine::ui::is_open());
	}
}
