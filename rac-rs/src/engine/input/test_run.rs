//! [b126 Q8] Agent test runs never react to the person at the PC. A hidden test run (RAC_TEST_WINDOW=hidden, or the smoke check's
//! RAC_RETAIL_SMOKE: the same rule as `pad::real_pads_off`, which already keeps real controllers out) had the keyboard focus in the
//! scratch_jp b25 gate (`oaranos2`: "cursor hold field 0 ... focused true", "cursor: visible (frame 0, mouse)" while the user used the
//! PC), so the real mouse reached the game and the PC legend records in game RAM differed from the same run unfocused.
//!
//! Two parts, both only in a test run (a player's window is untouched):
//! - `no_activate`: the off-screen window gets WS_EX_NOACTIVATE right after it is created (winit already shows it with
//!   SW_SHOWNOACTIVATE): a click or the system cannot make it the foreground window afterwards. winit rewrites the extended style when
//!   its own window flags change (fullscreen, minimise, decorations, visibility); a test window changes none of them.
//! - `drop_window_event` / `drop_device_event` at the winit entry: real keyboard, mouse, wheel, touch, IME and focus events are dropped,
//!   so the window counts as never focused (`focus`) and never holds the cursor (the packs grab only while focused). The test feeds
//!   (RAC2_INPUT_FEED, racpads, RAC_RETAIL_PAD, the R&C2 `ui` / `ptr` / `click` / `wheel` entries) do not come through winit's
//!   callbacks and keep working.

use winit::event::{DeviceEvent, WindowEvent};

/// A hidden agent test run.
pub fn test_run() -> bool {
	super::pad::real_pads_off()
}

/// A window event a real keyboard / mouse / touch device or the window's focus produced. Close, resize, move, scale, redraw, theme
/// and occlusion events are not input and stay.
pub fn real_input(e: &WindowEvent) -> bool {
	matches!(
		e,
		WindowEvent::KeyboardInput { .. }
			| WindowEvent::ModifiersChanged(_)
			| WindowEvent::Ime(_)
			| WindowEvent::CursorMoved { .. }
			| WindowEvent::CursorEntered { .. }
			| WindowEvent::CursorLeft { .. }
			| WindowEvent::MouseWheel { .. }
			| WindowEvent::MouseInput { .. }
			| WindowEvent::Focused(_)
			| WindowEvent::Touch(_)
			| WindowEvent::TouchpadPressure { .. }
			| WindowEvent::PinchGesture { .. }
			| WindowEvent::PanGesture { .. }
			| WindowEvent::RotationGesture { .. }
			| WindowEvent::DoubleTapGesture { .. }
			| WindowEvent::AxisMotion { .. }
			| WindowEvent::DroppedFile(_)
			| WindowEvent::HoveredFile(_)
			| WindowEvent::HoveredFileCancelled
	)
}

/// The pack's winit `window_event` drops this event (a test run, real input). Synthetic feed events must not pass through here.
pub fn drop_window_event(e: &WindowEvent) -> bool {
	real_input(e) && test_run()
}

/// The pack's winit `device_event` drops this event: raw mouse motion, buttons and keys of the real devices, in a test run.
pub fn drop_device_event(_: &DeviceEvent) -> bool {
	test_run()
}

/// The focus the game sees: the window's real focus, never in a test run.
pub fn focus(real: bool) -> bool {
	gate_focus(real, test_run())
}

fn gate_focus(real: bool, test: bool) -> bool {
	real && !test
}

/// A test run's window can never be activated (WS_EX_NOACTIVATE, Windows). Call once right after `create_window`. Nothing elsewhere.
pub fn no_activate(window: &winit::window::Window) {
	if test_run() {
		#[cfg(all(windows, target_pointer_width = "64"))]
		win::no_activate(window);
	}
	let _ = window;
}

#[cfg(all(windows, target_pointer_width = "64"))]
mod win {
	use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

	const GWL_EXSTYLE: i32 = -20;
	const WS_EX_NOACTIVATE: isize = 0x0800_0000;

	#[link(name = "user32")]
	unsafe extern "system" {
		fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
		fn SetWindowLongPtrW(hwnd: isize, index: i32, value: isize) -> isize;
	}

	pub(super) fn no_activate(window: &winit::window::Window) {
		let Ok(h) = window.window_handle() else { return };
		let RawWindowHandle::Win32(h) = h.as_raw() else { return };
		let hwnd = h.hwnd.get();
		// SAFETY: `hwnd` is this process's live window (winit owns it for the window's lifetime); GWL_EXSTYLE is a plain style word.
		unsafe {
			let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
			if ex & WS_EX_NOACTIVATE == 0 {
				SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_NOACTIVATE);
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use winit::dpi::{PhysicalPosition, PhysicalSize};
	use winit::event::{DeviceId, ElementState, MouseButton, MouseScrollDelta, TouchPhase};

	#[test]
	fn real_input_is_keyboard_mouse_and_focus_only() {
		let d = DeviceId::dummy();
		for e in [
			WindowEvent::Focused(true),
			WindowEvent::Focused(false),
			WindowEvent::CursorMoved { device_id: d, position: PhysicalPosition::new(10.0, 20.0) },
			WindowEvent::CursorEntered { device_id: d },
			WindowEvent::CursorLeft { device_id: d },
			WindowEvent::MouseInput { device_id: d, state: ElementState::Pressed, button: MouseButton::Left },
			WindowEvent::MouseWheel { device_id: d, delta: MouseScrollDelta::LineDelta(0.0, 1.0), phase: TouchPhase::Moved },
			WindowEvent::ModifiersChanged(Default::default()),
		] {
			assert!(real_input(&e), "{e:?} is real input");
		}
		for e in [WindowEvent::CloseRequested, WindowEvent::RedrawRequested, WindowEvent::Resized(PhysicalSize::new(1280, 720)), WindowEvent::Moved(PhysicalPosition::new(0, 0)), WindowEvent::Occluded(true), WindowEvent::Destroyed] {
			assert!(!real_input(&e), "{e:?} is not input: a test run keeps it");
		}
	}

	#[test]
	fn a_test_run_never_counts_as_focused() {
		assert!(!gate_focus(true, true));
		assert!(!gate_focus(false, true));
		assert!(gate_focus(true, false), "a player's window keeps its real focus");
		assert!(!gate_focus(false, false));
	}
}
