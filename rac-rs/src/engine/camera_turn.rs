//! Shared turn inputs for the follow camera. Each game selects the active modes.

pub mod first_person;
pub mod inversion;
pub mod late;

/// Right stick: pitch step and yaw rate per field at full deflection (rad), mouse count -> rad.
pub const TILT_STEP: f32 = 0.0305;
pub const ROTATE_RATE: f32 = 0.022_689_3;
pub const MOUSE: f32 = 0.003;

/// Flips one stick byte around the centre 0x80 (0x01 <-> 0xff; 0x00 -> 0xff, the PS2 range has no 0x100).
fn flip(b: u8) -> u8 {
	(256 - b as i32).clamp(1, 255) as u8
}

/// The right stick bytes [rx, ry] the game gets with the Modern camera on, so that the controller's stick has the mouse's sign
/// (retail's follow camera reads it the other way round): `merged` = keyboard and controller merged by the larger deflection,
/// `keys` = the keys' share (offset from 0x80, 0 = no key held), `class4` = retail runs its free look, `lr_reversed` = the
/// Left/Right option is Reversed. An axis the keys drive is not touched (the keys keep their old direction).
pub fn camera_sticks(merged: [u8; 2], keys: [i8; 2], class4: bool, lr_reversed: bool) -> [u8; 2] {
	let from_keys = |i: usize| keys[i] != 0 && merged[i] as i16 - 128 == keys[i] as i16;
	let rx = if from_keys(0) || (class4 && !lr_reversed) { merged[0] } else { flip(merged[0]) };
	let ry = if from_keys(1) { merged[1] } else { flip(merged[1]) };
	[rx, ry]
}

/// Apply the same right-stick correction before writing a four-axis pad.
/// The left stick remains byte-for-byte identical, including its centre.
pub fn pad_sticks(sticks: [u8; 4], keys: [i8; 2], free_look: bool, lr_reversed: bool) -> [u8; 4] {
	let [rx, ry] = camera_sticks([sticks[0], sticks[1]], keys, free_look, lr_reversed);
	[rx, ry, sticks[2], sticks[3]]
}

/// The right stick as the turn maths takes it, in `[-1, 1]` (PS2 bytes: right and down are high), with the game's own dead zone
/// (`d = |byte - 0x7f|`, 0 up to 47, else `(d - 48) / 76` up to 1); the keys' bytes 0x01 / 0xff give exactly -1 / 1.
pub fn stick_axes(merged: [u8; 2]) -> [f32; 2] {
	merged.map(|b| {
		let d = (b as i32 - 0x7f).abs();
		let v = if d <= 0x2f { 0.0 } else { ((d - 0x30) as f32 / 0x4c as f32).min(1.0) };
		if b < 0x7f { -v } else { v }
	})
}

/// The per-field gains of the turn: the mouse (counts -> radians, `sens`, the Mouse speed row's factor), the stick (yaw rate, pitch
/// step, the Camera speed row's factor) and the Reversed options (-1.0 Reversed, 1.0 Normal) per axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gains {
	pub mouse: f32,
	pub sens: f32,
	pub mouse_k: f32,
	pub rot: f32,
	pub tilt: f32,
	pub stick_k: f32,
	pub lr: f32,
	pub ud: f32,
	/// The mouse's own signs (`modcam_mouseinv::signs`, R&C1's `mouse_lr` / `mouse_ud`); equal to `lr` / `ud` = Like camera.
	pub mouse_lr: f32,
	pub mouse_ud: f32,
}

impl Gains {
	/// The standard gains: `mouse_k` / `stick_k` = Mouse speed / Camera speed percent / 50 (`scale`), `lr_rev` / `ud_rev` = Reversed.
	/// The mouse follows the Reversed options (Like camera); `with_mouse_signs` sets its own.
	pub fn new(mouse_k: f32, stick_k: f32, lr_rev: bool, ud_rev: bool) -> Gains {
		let (lr, ud) = (if lr_rev { -1.0 } else { 1.0 }, if ud_rev { -1.0 } else { 1.0 });
		Gains { mouse: MOUSE, sens: 1.0, mouse_k, rot: ROTATE_RATE, tilt: TILT_STEP, stick_k, lr, ud, mouse_lr: lr, mouse_ud: ud }
	}

	/// The mouse's own (left/right, up/down) signs (+-1.0).
	pub fn with_mouse_signs(self, (mouse_lr, mouse_ud): (f32, f32)) -> Gains {
		Gains { mouse_lr, mouse_ud, ..self }
	}
}

/// A speed row in percent (10..200, 50 = the default feel) as a factor.
pub fn scale(percent: Option<u8>) -> f32 {
	percent.unwrap_or(50) as f32 / 50.0
}

/// The field's turn (yaw, pitch) in radians from the mouse counts `look` and the stick `s` (`stick_axes`, after the deadzone and the
/// Smooth ramp).
pub fn turn(look: [i16; 2], s: [f32; 2], g: &Gains) -> (f32, f32) {
	// The mouse's share is flipped by `mouse * retail` (both +-1, R&C1 modcam_turn.rs): exactly 1.0 for Like camera.
	let (flip_x, flip_y) = (g.mouse_lr * g.lr, g.mouse_ud * g.ud);
	let dyaw = (-(look[0] as f32) * g.mouse * g.sens * g.mouse_k * flip_x + s[0] * g.rot * g.stick_k) * g.lr;
	let dpitch = (look[1] as f32 * g.mouse * g.sens * g.mouse_k * flip_y - s[1] * g.tilt * g.stick_k) * g.ud;
	(dyaw, dpitch)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn all_packs_keep_the_standard_rates_and_independent_mouse_signs() {
		let g = Gains::new(scale(None), scale(Some(50)), false, false);
		assert_eq!(turn([1, 1], [0.0; 2], &g), (-0.003, 0.003));
		assert_eq!(turn([0, 0], [1.0; 2], &g), (0.022_689_3, -0.0305));
		let mouse = g.with_mouse_signs((-1.0, -1.0));
		assert_eq!(turn([1, 1], [0.0; 2], &mouse), (0.003, -0.003));
		assert_eq!(turn([0, 0], [1.0; 2], &mouse), turn([0, 0], [1.0; 2], &g));
	}

	fn gains(mouse_k: f32, stick_k: f32, lr: f32, ud: f32) -> Gains {
		Gains { mouse: 0.003, sens: 1.0, mouse_k, rot: 0.03, tilt: 0.02, stick_k, lr, ud, mouse_lr: lr, mouse_ud: ud }
	}

	/// The formula before the change (one factor `k` for mouse and stick), for the keys' exact numbers.
	fn old_turn(look: [i16; 2], s: [f32; 2], g: &Gains, k: f32) -> (f32, f32) {
		let dyaw = (-(look[0] as f32) * g.mouse * g.sens * k + s[0] * g.rot * k) * g.lr;
		let dpitch = (look[1] as f32 * g.mouse * g.sens * k - s[1] * g.tilt * k) * g.ud;
		(dyaw, dpitch)
	}

	/// What the turn maths gets for a controller stick (no keys) in a follow-type class with the Modern camera on.
	fn pad_axes(merged: [u8; 2]) -> [f32; 2] {
		stick_axes(camera_sticks(merged, [0, 0], false, false))
	}

	#[test]
	fn physical_stick_has_the_mouses_sign_on_both_axes() {
		let g = gains(1.0, 1.0, 1.0, 1.0);
		// Mouse right (x +) and up (y -) at Normal: yaw down = look right, pitch down = look up.
		let (my, mp) = turn([10, -10], [0.0, 0.0], &g);
		assert!(my < 0.0 && mp < 0.0);
		// The controller's right stick pushed right (rx high) and up (ry low): the same signs.
		let (sy, sp) = turn([0, 0], pad_axes([0xff, 0x01]), &g);
		assert!(sy < 0.0 && sp < 0.0, "{sy} {sp}");
		// Left and down: the opposite signs, like the mouse moved left and down.
		let (my2, mp2) = turn([-10, 10], [0.0, 0.0], &g);
		let (sy2, sp2) = turn([0, 0], pad_axes([0x01, 0xff]), &g);
		assert!(my2 > 0.0 && mp2 > 0.0 && sy2 > 0.0 && sp2 > 0.0);
	}

	#[test]
	fn the_game_gets_the_flipped_bytes_with_the_modern_camera_only_on_the_controller_axes() {
		// Follow-type class: both axes flip (stick up 0x00 -> 0xff, right 0xff -> 0x01).
		assert_eq!(camera_sticks([0xff, 0x00], [0, 0], false, false), [0x01, 0xff]);
		assert_eq!(camera_sticks([0x20, 0xe0], [0, 0], false, false), [0xe0, 0x20]);
		assert_eq!(camera_sticks([0x80, 0x80], [0, 0], false, false), [0x80, 0x80], "centre stays");
		// The left/right option does not matter for the follow-type classes (retail's follow camera reads it itself).
		assert_eq!(camera_sticks([0xff, 0x00], [0, 0], false, true), [0x01, 0xff]);
		// The PS2 range has no 0x100: full travel left / up maps to 0xff, and the flip is its own inverse otherwise.
		assert_eq!(flip(0x00), 0xff);
		assert_eq!(flip(0x80), 0x80);
		for b in 1..=255u8 {
			assert_eq!(flip(flip(b)), b);
		}
	}

	#[test]
	fn free_look_is_flipped_vertically_and_horizontally_only_when_reversed() {
		// Class 4 at Normal: retail's free look turns right on stick right already, so rx stays; ry flips (retail is inverted).
		assert_eq!(camera_sticks([0xff, 0x00], [0, 0], true, false), [0xff, 0xff]);
		// Class 4 with Left/Right Reversed: retail's free look ignores the option, so rx flips to honour it.
		assert_eq!(camera_sticks([0xff, 0x00], [0, 0], true, true), [0x01, 0xff]);
	}

	#[test]
	fn reversed_flips_stick_and_mouse_per_axis() {
		for (lr, ud) in [(-1.0f32, 1.0f32), (1.0, -1.0), (-1.0, -1.0)] {
			let (n, r) = (gains(1.0, 1.0, 1.0, 1.0), gains(1.0, 1.0, lr, ud));
			for (look, merged) in [([10, -10], [0xff, 0x01]), ([-7, 4], [0x20, 0xc0])] {
				let s = pad_axes(merged);
				let (a, b) = (turn(look, [0.0; 2], &n), turn(look, [0.0; 2], &r));
				assert_eq!((b.0, b.1), (a.0 * lr, a.1 * ud), "mouse");
				let (a, b) = (turn([0, 0], s, &n), turn([0, 0], s, &r));
				assert_eq!((b.0, b.1), (a.0 * lr, a.1 * ud), "stick");
			}
		}
	}

	#[test]
	fn keys_keep_exactly_the_old_numbers_at_normal_and_reversed() {
		// Q (rx 0xff) turns the view left (yaw up), E right; Z (ry 0xff) tilts up (pitch down), X down: as before.
		for (lr, ud) in [(1.0f32, 1.0f32), (-1.0, -1.0), (-1.0, 1.0)] {
			for k in [1.0f32, 0.2, 2.0, 4.0] {
				let g = gains(k, k, lr, ud);
				for (merged, keys) in [([0xff, 0x80], [127i8, 0]), ([0x01, 0x80], [-127, 0]), ([0x80, 0xff], [0, 127]), ([0x80, 0x01], [0, -127]), ([0xff, 0x01], [127, -127])] {
					for (class4, lr_rev) in [(false, false), (true, false), (true, true), (false, true)] {
						let bytes = camera_sticks(merged, keys, class4, lr_rev);
						assert_eq!(bytes, merged, "a key axis is not touched");
						let s = stick_axes(bytes);
						let v = [(merged[0] as f32 - 128.0) / 127.0, (merged[1] as f32 - 128.0) / 127.0];
						assert_eq!(s, v, "a key axis is the old value");
						let look = [3, -5];
						assert_eq!(turn(look, s, &g), old_turn(look, v, &g, k), "keys {keys:?} k {k}");
					}
				}
			}
		}
		let g = gains(1.0, 1.0, 1.0, 1.0);
		assert!(turn([0, 0], stick_axes(camera_sticks([0xff, 0x80], [127, 0], false, false)), &g).0 > 0.0, "Q: yaw up = the view turns left");
		assert!(turn([0, 0], stick_axes(camera_sticks([0x80, 0xff], [0, 127], false, false)), &g).1 < 0.0, "Z: pitch down = the view tilts up");
	}

	#[test]
	fn the_larger_deflection_decides_between_keys_and_controller() {
		// The controller pushed harder than the key: the merged byte is the controller's, so it is flipped.
		assert_eq!(camera_sticks([0xc0, 0x80], [10, 0], false, false)[0], 0x40);
		// The key at full travel wins over a half pushed controller: its byte, untouched.
		assert_eq!(camera_sticks([0xff, 0x80], [127, 0], false, false)[0], 0xff);
		// One axis by keys, the other by the controller.
		assert_eq!(camera_sticks([0xff, 0x20], [127, 0], false, false), [0xff, 0xe0]);
		// No keys, centred: zero.
		assert_eq!(pad_axes([0x80, 0x80]), [0.0, 0.0]);
	}

	/// v0.4.0 read the bytes straight and cut below 0.2: with the rescaled pad bytes the view turned only from about 41 % of the
	/// throw, with a jump. Now: nothing inside the game's dead zone, a small turn just past it, full from 124.
	#[test]
	fn the_controller_turns_the_view_from_the_games_own_dead_zone_on() {
		assert_eq!(stick_axes([0x7f + 47, 0x7f - 47]), [0.0, 0.0]);
		let s = stick_axes([0x7f + 49, 0x7f - 49]);
		assert!(s[0] > 0.0 && s[0] < 0.03 && s[1] < 0.0 && s[1] > -0.03, "{s:?}");
		assert_eq!(stick_axes([0x7f + 124, 0x7f - 124]), [1.0, -1.0]);
		assert_eq!(stick_axes([0x80, 0x7f]), [0.0, 0.0]);
	}

	#[test]
	fn mouse_uses_the_mouse_factor_and_stick_the_camera_speed_factor() {
		let s = pad_axes([0xff, 0x01]);
		let base = turn([10, 10], s, &gains(1.0, 1.0, 1.0, 1.0));
		let m_only = turn([10, 10], [0.0; 2], &gains(2.0, 1.0, 1.0, 1.0));
		let m_base = turn([10, 10], [0.0; 2], &gains(1.0, 1.0, 1.0, 1.0));
		assert_eq!(m_only, (m_base.0 * 2.0, m_base.1 * 2.0), "mouse factor doubles the mouse");
		let st = turn([0, 0], s, &gains(1.0, 1.0, 1.0, 1.0));
		assert_eq!(turn([0, 0], s, &gains(5.0, 1.0, 1.0, 1.0)), st, "mouse factor leaves the stick alone");
		assert_eq!(turn([0, 0], s, &gains(1.0, 2.0, 1.0, 1.0)), (st.0 * 2.0, st.1 * 2.0), "stick factor doubles the stick");
		assert_eq!(turn([10, 10], [0.0; 2], &gains(1.0, 7.0, 1.0, 1.0)), turn([10, 10], [0.0; 2], &gains(1.0, 1.0, 1.0, 1.0)), "stick factor leaves the mouse alone");
		assert!((base.0 - (m_base.0 + st.0)).abs() < 1e-9 && (base.1 - (m_base.1 + st.1)).abs() < 1e-9, "the two add");
	}
}
