//! `exit::upper_step` (strafe/exit.rs): the upper body eases back to retail's facing when the strafe aim ends (#109 exit).

use super::exit::{upper_step, FREE_STATES};
use super::*;

const HALF: f32 = std::f32::consts::FRAC_PI_2;
const PI: f32 = std::f32::consts::PI;

/// Steps the offset with the aim off until it is 0; returns the fields taken, checking each step is monotone toward 0, never past
/// it, and at most `BLEND_RATE`.
fn ease(mut u: f32) -> usize {
	let mut n = 0;
	while u != 0.0 {
		let v = upper_step(u, 0.0, false, false, false);
		assert!(v.abs() < u.abs() && v * u >= 0.0, "monotone, no overshoot: {u} -> {v}");
		assert!((u - v).abs() <= BLEND_RATE + 1e-6, "rate: {u} -> {v}");
		u = v;
		n += 1;
		assert!(n < 100);
	}
	n
}

/// The measured exit (runs\H\s2_a field 191): the drawn yaw jumps +90 degrees; the offset takes it back, so the torso (drawn +
/// offset) keeps its world heading, then eases to 0 in 9 fields (0.15 s at 60 fields). Both signs.
#[test]
fn exit_from_90_eases_to_zero() {
	for dd in [HALF, -HALF] {
		let u = upper_step(0.0, dd, false, true, false);
		assert!((u + dd).abs() <= BLEND_RATE + 1e-6 && u * dd < 0.0, "takes the jump back: {u}");
		let n = 1 + ease(u);
		assert_eq!(n, (HALF / BLEND_RATE).ceil() as usize, "dd {dd}");
	}
}

/// A backpedal ends with a jump near 180 degrees: the offset stays within +-180 and eases the short way; a re-entry whose jump
/// passes 180 wraps instead of turning the long way round.
#[test]
fn wraps_at_180() {
	let u = upper_step(0.0, PI - 0.05, false, true, false);
	assert!(u.abs() <= PI && u < 0.0);
	assert!(ease(u) <= (PI / BLEND_RATE).ceil() as usize);
	let u = upper_step(2.5, -1.5, true, false, false);
	assert!(u.abs() <= PI, "{u}");
	assert!((u - (4.0 - std::f32::consts::TAU + BLEND_RATE)).abs() < 1e-5, "{u}");
}

/// The hard cuts (cutscene, level switch, teleport / respawn, another body, a state retail owns) drop the offset at once, from
/// any value and on any field.
#[test]
fn cuts_stay_hard() {
	for (u, dd, aim, was) in [(1.2f32, 0.0f32, false, false), (-3.0, 0.4, false, true), (0.5, -1.0, true, false), (0.0, HALF, false, true)] {
		assert_eq!(upper_step(u, dd, aim, was, true), 0.0);
	}
	// The aim's own states and the measured exit states ease; the list is short so that any other state cuts.
	for st in [0, 2, 0x73, 6] {
		assert!(FREE_STATES.contains(&st));
	}
	assert!(AIR_STATES.iter().all(|s| FREE_STATES.contains(s)));
}

/// A re-entry mid-exit continues from the drawn torso: the drawn yaw jumps back to the aim and the offset takes that jump too
/// (torso world heading continuous), then keeps easing to 0.
#[test]
fn reentry_continues_from_the_drawn_torso() {
	let (aim_yaw, path_yaw) = (-2.186f32, -0.616f32);
	let mut u = upper_step(0.0, wrap(path_yaw - aim_yaw), false, true, false);
	for _ in 0..3 {
		u = upper_step(u, 0.0, false, false, false);
	}
	let torso = path_yaw + u;
	let v = upper_step(u, wrap(aim_yaw - path_yaw), true, false, false);
	assert!((wrap(aim_yaw + v - torso)).abs() <= BLEND_RATE + 1e-4, "torso continuous: {} vs {torso}", aim_yaw + v);
	assert!(v.abs() < u.abs(), "{u} -> {v}");
	ease(v);
}

/// No lag on the aim: a fresh entry (no exit easing) turns the torso to the aim at once, and camera turns while aiming are not
/// taken back.
#[test]
fn aim_itself_has_no_lag() {
	assert_eq!(upper_step(0.0, 1.49, true, false, false), 0.0);
	assert_eq!(upper_step(0.0, -0.3, true, true, false), 0.0);
	assert_eq!(upper_step(0.0, 0.2, false, false, false), 0.0, "retail's own turns after the exit");
}

/// The joints share the turn: legs and pelvis the twist only, chest / arms / head the offset only, the spine hands one to the other.
#[test]
fn joints_share_twist_and_offset() {
	let (t, u) = (0.7f32, -1.1f32);
	assert_eq!(joint_turn(1, t, u), t);
	assert_eq!(joint_turn(95, t, u), t);
	assert_eq!(joint_turn(6, t, u), u);
	assert_eq!(joint_turn(40, t, u), u);
	assert!((joint_turn(3, t, u) - (t + u) * 0.5).abs() < 1e-6);
	assert_eq!(joint_turn(6, t, 0.0), 0.0, "no offset: the stage 1 twist exactly");
}
