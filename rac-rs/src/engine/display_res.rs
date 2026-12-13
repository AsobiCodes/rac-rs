//! Monitor selection and physical window sizing shared by all PC hosts.
use crate::viewer::resolution;
use std::cell::Cell;
use winit::{event::WindowEvent, event_loop::ActiveEventLoop, window::Window};

/// A monitor: size, position, work area size, work area position.
type Mon = ((u32, u32), (i32, i32), (u32, u32), (i32, i32));

thread_local! {
	/// Window thread only: the window may be on another monitor.
	static DIRTY: Cell<bool> = const { Cell::new(true) };
	/// Window thread only: frames since the monitor was looked at.
	static TICK: Cell<u32> = const { Cell::new(0) };
	/// Window thread only: the window's monitor as last seen.
	static MONITOR: Cell<Option<Mon>> = const { Cell::new(None) };
	/// Window thread only: the windowed size last applied (None = nothing applied since start-up or since fullscreen).
	static APPLIED: Cell<Option<Option<(u32, u32)>>> = const { Cell::new(None) };
	/// Window thread only: the size in force the window was last centred for (centred only when the size in force changes, never
	/// when a drag makes the size fit again).
	static CENTRED: Cell<Option<Option<(u32, u32)>>> = const { Cell::new(None) };
	/// Window thread only: frames waited after leaving fullscreen for the window to get its frame back (0 = not waiting).
	static LEAVING: Cell<u32> = const { Cell::new(0) };
}

/// At most this many frames wait for the window frame after leaving fullscreen (a frameless window never gets one).
const LEAVE_MAX: u32 = 30;

/// handler.rs: a window event that can mean another monitor.
pub fn dirty() {
	DIRTY.set(true);
}

/// handler.rs: the window moved to a monitor of another scale (DPI): a windowed size in force keeps its physical client size
/// (winit would keep the logical one: 1920x1080 at 100 % became 2880x1620 at 150 %). Desktop: as before.
pub fn scale_changed(event: &mut WindowEvent) {
	if let WindowEvent::ScaleFactorChanged { inner_size_writer, .. } = event {
		if let Some(Some((w, h))) = APPLIED.get() {
			let _ = inner_size_writer.request_inner_size(winit::dpi::PhysicalSize::new(w, h));
		}
	}
}


/// Hosts with a polling fallback also react immediately to a monitor change.
pub fn window_event(event: &mut WindowEvent) {
	if matches!(event, WindowEvent::Moved(_) | WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }) {
		dirty();
		scale_changed(event);
	}
}

/// The window's monitor; the primary one when the system names none.
fn monitor(w: &Window) -> Option<winit::monitor::MonitorHandle> {
	w.current_monitor().or_else(|| w.primary_monitor())
}

/// The window position that centres an outer size `outer` on an area at `pos` of size `area` (never above or left of it).
fn centred(pos: (i32, i32), area: (u32, u32), outer: (u32, u32)) -> (i32, i32) {
	let off = |m: u32, o: u32| (m.saturating_sub(o) / 2) as i32;
	(pos.0 + off(area.0, outer.0), pos.1 + off(area.1, outer.1))
}

/// The work area (size, position) of monitor `m`: the screen minus the task bar (Windows `GetMonitorInfoW`); elsewhere the screen.
#[cfg(windows)]
pub fn work_area(m: &winit::monitor::MonitorHandle) -> ((u32, u32), (i32, i32)) {
	use winit::platform::windows::MonitorHandleExtWindows;
	#[repr(C)]
	struct MonitorInfo {
		size: u32,
		monitor: [i32; 4],
		work: [i32; 4],
		flags: u32,
	}
	#[link(name = "user32")]
	unsafe extern "system" {
		fn GetMonitorInfoW(monitor: isize, info: *mut MonitorInfo) -> i32;
	}
	let mut mi = MonitorInfo { size: std::mem::size_of::<MonitorInfo>() as u32, monitor: [0; 4], work: [0; 4], flags: 0 };
	// SAFETY: a valid HMONITOR from winit and a MONITORINFO with its size set.
	if unsafe { GetMonitorInfoW(m.hmonitor() as isize, &mut mi) } != 0 {
		let [l, t, r, b] = mi.work;
		if r > l && b > t {
			return (((r - l) as u32, (b - t) as u32), (l, t));
		}
	}
	((m.size().width, m.size().height), (m.position().x, m.position().y))
}

#[cfg(not(windows))]
pub fn work_area(m: &winit::monitor::MonitorHandle) -> ((u32, u32), (i32, i32)) {
	((m.size().width, m.size().height), (m.position().x, m.position().y))
}

/// `resumed`: the saved windowed size for the new window (no second resize at the first frame), when it fits the primary
/// monitor's work area with room for a window frame.
pub fn start_size(el: &ActiveEventLoop, options: &crate::pcopts::PcOptions) -> Option<winit::dpi::PhysicalSize<u32>> {
	let (w, h) = options.extra_get(resolution::KEY).and_then(resolution::parse)?;
	let (work, _) = work_area(&el.primary_monitor()?);
	fits_work((w, h), work).then(|| winit::dpi::PhysicalSize::new(w, h))
}

/// A client size fits a work area with room (64 px) for the window frame.
fn fits_work((w, h): (u32, u32), work: (u32, u32)) -> bool {
	w + 64 <= work.0 && h + 64 <= work.1
}

/// Optional periodic refresh for hosts that also poll their monitor.
pub fn poll_monitor() {
	TICK.set(TICK.get().wrapping_add(1));
	if TICK.get() % 30 == 1 {
		DIRTY.set(true);
	}
}

pub fn frame(w: &Window, fullscreen: bool, test: bool) {
	resolution::settle();
	if DIRTY.replace(false) {
		match monitor(w) {
			Some(m) => {
				let (work, wpos) = work_area(&m);
				let key = ((m.size().width, m.size().height), (m.position().x, m.position().y), work, wpos);
				if MONITOR.get() != Some(key) {
					MONITOR.set(Some(key));
					resolution::set_monitor(key.0, work);
				}
			}
			// No monitor at all: the row offers Desktop only.
			None => {
				MONITOR.set(None);
				resolution::set_no_monitor();
			}
		}
	}
	if resolution::needs_modes() {
		if let Some(m) = monitor(w) {
			let modes: Vec<(u32, u32)> = m.video_modes().map(|v| (v.size().width, v.size().height)).collect();
			resolution::set_modes(&modes, (m.size().width, m.size().height));
		}
	}
	if fullscreen {
		resolution::set_fullscreen(true);
		APPLIED.set(None);
		CENTRED.set(None);
		LEAVING.set(0);
		return;
	}
	// Leaving fullscreen: the size waits until the window has its title bar and borders again (applied once, with the real frame).
	if resolution::fullscreen() {
		resolution::set_fullscreen(false);
		LEAVING.set(1);
	}
	let (inner, outer) = (w.inner_size(), w.outer_size());
	if LEAVING.get() > 0 {
		if inner == outer && LEAVING.get() < LEAVE_MAX {
			LEAVING.set(LEAVING.get() + 1);
			return;
		}
		LEAVING.set(0);
	}
	let fr = (outer.width.saturating_sub(inner.width), outer.height.saturating_sub(inner.height));
	let want = resolution::window_size(fr);
	if APPLIED.get() == Some(want) {
		return;
	}
	APPLIED.set(Some(want));
	let Some((ww, wh)) = want else { return };
	if (inner.width, inner.height) != (ww, wh) {
		let _ = w.request_inner_size(winit::dpi::PhysicalSize::new(ww, wh));
	}
	eprintln!("resolution: window {ww}x{wh}{}", if test { " (test window: resized only)" } else { "" });
	let recentre = CENTRED.replace(Some(resolution::current())) != Some(resolution::current());
	if let (false, true, Some((_, _, work, wpos))) = (test, recentre, MONITOR.get()) {
		let (x, y) = centred(wpos, work, (ww + fr.0, wh + fr.1));
		w.set_outer_position(winit::dpi::PhysicalPosition::new(x, y));
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn monitor_changes_do_not_wait_for_the_polling_interval() {
		DIRTY.set(false);
		window_event(&mut WindowEvent::Focused(true));
		assert!(!DIRTY.get());
		window_event(&mut WindowEvent::Moved(winit::dpi::PhysicalPosition::new(-100, 50)));
		assert!(DIRTY.replace(false));
		window_event(&mut WindowEvent::Resized(winit::dpi::PhysicalSize::new(1920, 1080)));
		assert!(DIRTY.get());
	}

	#[test]
	fn the_window_is_centred_on_its_monitor() {
		assert_eq!(centred((0, 0), (2560, 1440), (1296, 759)), (632, 340));
		assert_eq!(centred((-1920, 0), (1920, 1080), (1296, 759)), (-1608, 160), "a monitor left of the main one");
		assert_eq!(centred((0, 0), (1280, 720), (1296, 759)), (0, 0), "bigger than the monitor: its corner");
	}

	#[test]
	fn a_saved_size_needs_room_for_the_frame() {
		assert!(fits_work((1920, 1080), (2560, 1400)));
		assert!(!fits_work((2560, 1440), (2560, 1400)));
		assert!(!fits_work((1900, 1080), (1960, 1400)), "64 px for the frame");
	}
}
