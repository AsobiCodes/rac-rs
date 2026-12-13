//! The Modern camera's turn from one field's input (lane cam, 2026-10-23; player report: "to have a normal right stick view you
//! have to set the camera to inverted, with the mouse inverted really is inverted"). `modcam.rs` `step` calls `stick_axes` and
//! `turn`; the worker calls `camera_sticks` before the game reads the pad (v0.4.1 lane cam, 2026-10-27).
//!
//! The view convention (modcam `rows`): yaw grows to the LEFT, pitch grows DOWN. The mouse turns the view the way it moves
//! (right = look right = yaw down, up = look up = pitch down; `look` is x right, y down). Retail's own follow camera turns the
//! other way for the stick (it orbits the hero: stick right moves the camera right, the view looks left; stick up looks down),
//! and retail's free look (L1 + L2) is inverted on the vertical axis only. With the Modern camera, Normal means the same for the
//! physical right stick and the mouse (right = look right, up = look up) in EVERY phase, also the ones retail's own camera runs
//! (cutscene hand-back, slide, free look, the blend after them): `camera_sticks` flips the controller's share of the
//! stick before the game reads it, so retail's camera and modcam see the same bytes. Reversed flips both, per axis (retail's two
//! option bytes: modcam's `lr` / `ud`, retail's follow camera reads them itself). The keyboard camera keys (Q/E turn, Z/X tilt: they
//! feed the same right-stick bytes, binds.rs) keep EXACTLY their old direction at both settings: the keys' share of the stick
//! travels in `Input::keys` and `camera_sticks` leaves an axis they drive alone. With the Classic camera nothing is flipped (the
//! strafe aim that borrows modcam then turns as retail's follow camera does).

pub use rac_engine::camera_turn::{camera_sticks, stick_axes, turn, Gains};

/// Whether retail's camera runs in this game mode (0x15f5a4), i.e. whether anything reads the right stick pad words 0x13ca40 / 0x13ca44
/// as a camera input. Every such reader is camera code (follow rig, free look, class handlers, the swing bias test) or the idle
/// counter FUN_002840e8 (zero test only), plus the pause map's zoom (boot FUN_00204f10 and the level overlays' copies: mode 3). The
/// camera main FUN_001e6910 is called from the mode 0 controller tail FUN_002841f0 (OV:108941) and from the mode 6 handler
/// FUN_0027c808 (OV:103557) only; modes 1 (load), 2 (scene), 3 (pause / map), 4 (dialog) and 5 (vendor) never reach it. So the
/// flip is for modes 0 and 6; the pause map keeps the raw stick, like the camera-less v0.4.0 game.
pub fn camera_reads_stick(game_mode: u32) -> bool {
	matches!(game_mode, 0 | 6)
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn only_the_modes_that_run_the_camera_main_flip_the_stick() {
		// Mode 0 (gameplay) and 6 (takeoff / landing) run camera main; 3 (pause, the map zooms on the right stick Y) never does.
		assert!(camera_reads_stick(0) && camera_reads_stick(6));
		for mode in [1, 2, 3, 4, 5, 7] {
			assert!(!camera_reads_stick(mode), "mode {mode}");
		}
	}

}
