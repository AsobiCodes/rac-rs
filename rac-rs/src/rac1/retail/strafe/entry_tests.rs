//! `entry_twist` (strafe.rs): the legs keep their world heading when the strafe button goes down during a walk.

use super::*;

/// Walking left of the camera heading: the drawn yaw jumps 85.6 degrees to the aim, the twist takes the jump back, so the legs
/// (drawn yaw + twist) stay where they were; the jump past the legs' limit is clamped.
#[test]
fn legs_keep_their_world_heading() {
	let dd = -1.494f32;
	let t = entry_twist(0.0, dd);
	assert!((t + dd).abs() < 1e-6, "{t}");
	assert_eq!(entry_twist(0.0, -3.0), LIMIT);
	assert_eq!(entry_twist(0.0, 3.0), -LIMIT);
	assert_eq!(entry_twist(0.3, 0.0), 0.3);
}

/// Only a walk or run carries the legs; a standing press turns the whole body.
#[test]
fn only_walk_states_carry() {
	assert!(walking(2) && walking(0x73));
	assert!(!walking(0) && !walking(3) && !walking(0xb));
}

/// The blend takes 9 or more fields for a 90 degree swing, `RATE` alone 3.
#[test]
fn blend_is_slower_than_the_snap() {
	assert!(LIMIT / BLEND_RATE >= 8.0 && LIMIT / RATE < 3.0);
}
