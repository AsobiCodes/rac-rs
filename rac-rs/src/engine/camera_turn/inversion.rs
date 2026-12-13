//! Mouse axis options in pc_options.txt. The game decides which modes its
//! controls expose and supplies the underlying camera direction.
pub const KEYS: [&str; 2] = ["mouse_ud", "mouse_lr"];
pub const LIKE: u8 = 0;
pub const NORMAL: u8 = 1;
pub const INVERTED: u8 = 2;

pub fn mode_of(value: Option<&str>) -> u8 {
	match value.map(str::trim) {
		Some(v) if v.eq_ignore_ascii_case("normal") => NORMAL,
		Some(v) if v.eq_ignore_ascii_case("inverted") => INVERTED,
		_ => LIKE,
	}
}

/// An absent override follows the game's camera.
pub fn file_value(mode: u8) -> Option<String> {
	match mode {
		NORMAL => Some("normal".into()),
		INVERTED => Some("inverted".into()),
		_ => None,
	}
}

pub fn sign_for(mode: u8, camera: f32) -> f32 {
	match mode {
		NORMAL => 1.0,
		INVERTED => -1.0,
		_ => camera,
	}
}

/// Settings are ordered vertically then horizontally. The solver takes X then Y.
pub fn signs(mode: impl Fn(usize) -> u8, lr: f32, ud: f32) -> (f32, f32) {
	(sign_for(mode(1), lr), sign_for(mode(0), ud))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn mode_roundtrip_preserves_default_and_explicit_normal() {
		for m in [LIKE, NORMAL, INVERTED] {
			assert_eq!(mode_of(file_value(m).as_deref()), m);
		}
		assert_eq!(file_value(LIKE), None);
		assert_eq!(mode_of(Some(" INVERTED ")), INVERTED);
		assert_eq!(mode_of(Some("invalid")), LIKE);
	}

	#[test]
	fn vertical_override_leaves_horizontal_camera_sign_alone() {
		assert_eq!(signs(|a| [INVERTED, LIKE][a], -1., 1.), (-1., -1.));
		assert_eq!(signs(|a| [LIKE, NORMAL][a], -1., -1.), (1., -1.));
	}
}
