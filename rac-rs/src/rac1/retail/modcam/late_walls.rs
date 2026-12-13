//! [PC] Walls for the late mouse look (build 129 C2; rac-rs#132 "camera clips into walls / textures", YouTube kingextrim7288, #87):
//! R&C2's answer to the same fault (rac-rs2#17, R&C2 `late_look.rs` `walls_of` / `orbit_len`, builds 75..77) copied onto R&C1.
//!
//! The fault: `late_look.rs` turns the drawn camera by the mouse counts the drawn blend does not hold yet, the eye orbiting the boom's
//! pivot at the newest boom. The follow hand's own wall test (`modcam.rs step`: `reach`) only runs once per field for the pose it
//! writes, so between fields a flick swung the drawn eye through whatever the hand had not tested: a flick up into the pitch stop
//! orbited the long boom under the floor, a flick sideways in a corridor through the side wall (one to three frames per flick, the
//! wall's back faces or the void behind it on screen), until the next field's wall test pulled the boom in.
//!
//! What this file does (display only: game RAM untouched; without mouse counts nothing runs and the picture is the same bit for bit):
//! right after the hand's wall test each field (`after_boom`) four more retail segment tests from the same pivot out to the boom
//! goal (`walls_of`): the eye at the up stop (`PITCH.0`) gives the floor, at the down stop (`PITCH.1`) the ceiling, `YAW_MAX` to
//! each side at the written pitch a side wall; the planes go with the late look's drive (`late_look::drive_now`), and `orbit_len`
//! shortens the late orbit in front of them with the hand's own margin (0.2 m short of the contact, at least Static's `MIN_LEN` or
//! Smooth's min(0.2, half the contact)). A drawn pivot already past a plane turns the view in place. The tests run only once a mouse
//! count reached a field this session (`SEEN`: a pad player pays nothing) and only while the hand drives a flat orbit frame; until
//! then the drive says the tests were skipped and the late look adds no turn (`skipped`), as R&C2 does. RAC_LATE_LOOK=0 runs none.
//! The segment tests are the Shoulder probes' (`stamps::seg_clean`: mask 0xb4, the mobys' query stamps put back, unlike the hand's
//! own `seg`, whose stamps stay unless RAC_BOOM_STAMP_FIX says so; build 129 used `seg` and so changed retail's next line query for
//! mouse players: RV129 B1), run with the machine clock held (`water_path::Clock`: not counted, no interrupt inside; RV129 m1).
//! [b131 C5] Reach in yaw: the side planes run parallel to the newest boom through the +-`YAW_MAX` hits, so a sharp edge between the
//! newest yaw and +-0.6 rad was not in them (Kerwan fg1\3_0044, feed 60-66:-60,0,0, the redraw of field 65 on field 64's drive: the
//! late turn added the counts in flight, 0.36 rad, and the eye stood 5.23 m out at yaw -1.19 where the hand found the pillar at 3.61).
//! Six more tests of the same kind at +-0.15 / 0.30 / 0.45 rad (`reach_of`; the +-0.6 ones reuse the side tests' hits, the middle is
//! the hand's own `safe`) give the boom the hand's rule allows every 0.15 rad; `reach_cap` interpolates it LINEARLY in yaw at the
//! late eye's direction. Not the min over the two samples around it: that cap jumps to the next sample's reach as soon as any count
//! is in flight and back when the field lands, so the boom would pump while turning slowly along a wall; the line through the samples
//! starts at the hand's own boom and follows the wall's distance continuously (between a free sample and a hit, near an edge, it
//! pulls in ahead of the edge by the share of the turn [I]).
//! [b132 L] (RV131 m1) Between a free sample and a hit the line is not conservative: the edge can lie anywhere in the 0.15 rad between
//! (Kerwan numbers: free 5.64, hit 3.61 holding 3.41, edge at +0.05, eye at +0.10: the line gave 4.15 m, 0.5 m inside the rock).
//! Such a bracket now caps at the smaller of its two samples (the hit's hold) for any eye past the newest yaw; the line stays where
//! both samples are hits (along a wall: no pumping) and both free. (Tour B F1: cost 36 -> 88 us per field) The reach samples run only
//! on the side and as far out as this field's mouse turn can carry the counts in flight (`want_of`: about three fields of this
//! field's turn, 0..3 samples; none while the mouse rests on x), so a resting mouse pays the four plane tests of build 130 only; a
//! field whose previous field is unknown tests all six. Samples not tested are skipped by `Reach::cap_at` (the line between the
//! tested ones around the eye, the first redraws of a flick from rest: [I] known limit, as build 130 between the side tests).
//! [b133 L2] (RV132 m1) "Both hit = line" assumed one wall: a back wall, ceiling or floor holding the hand's own boom next to a
//! pillar hit at the next sample put the eye ~0.4 m into the pillar. Two hits are joined by the line only when their holds differ
//! by <= 0.1 m or their contacts are in line with the nearest other tested hit (`Reach::one_wall`), else the smaller. (RV132 m2)
//! The smaller is ramped in over 1.5 mrad from each sample (`edge`): a late eye a float hair past the newest yaw no longer flips the
//! boom to the neighbour's hold. (RV132 nit 2) Past the last sample `cap_at` gives that sample, not infinity.

use super::*;
use rac_engine::camera_turn::late::{self, Reach, Turns, REACH_N, want_of};
pub(crate) use rac_engine::camera_turn::late::{WallFrame, Walls, reach_cap};
#[cfg(test)]
use rac_engine::camera_turn::late::{REACH_STEP, REACH_HALF};

// Preserve the original sign at exactly half a turn. R1 rounds the
// revolution count while the other games use a signed remainder.
pub(crate) fn turn_since(prev: Option<(u32, f32)>, field: u32, yaw: f32, moved: bool) -> Option<f32> {
	if !moved {
		return Some(0.0);
	}
	let (f, y) = prev?;
	if f.wrapping_add(1) != field {
		return None;
	}
	let tau = std::f32::consts::TAU;
	let d = yaw - y;
	Some(d - tau * (d / tau).round()).filter(|d| d.is_finite())
}

/// A mouse count reached a field of this session (the tests run from then on).
static SEEN: AtomicBool = AtomicBool::new(false);
/// The walls of the newest field the hand ran for: (field, planes, frame).
static LAST: Mutex<(u32, Walls, WallFrame)> = Mutex::new((u32::MAX, [[0.0; 4]; 4], WallFrame { piv: None, smooth: false, skipped: true, reach: None }));
/// [b132 L] The (field, yaw) `after_boom` last saw (`turn_since`).
static PREV: Mutex<Turns> = Mutex::new(Turns::new());

/// The walls of field `field` for the late look's drive; a field the hand did not record (another camera, a gate) = skipped.
pub(crate) fn of_field(field: u32) -> (Walls, WallFrame) {
	match LAST.lock() {
		Ok(g) if g.0 == field => (g.1, g.2),
		_ => ([[0.0; 4]; 4], WallFrame { skipped: true, ..WallFrame::default() }),
	}
}

fn record(field: u32, w: Walls, f: WallFrame) {
	if let Ok(mut g) = LAST.lock() {
		*g = (field, w, f);
	}
}

/// Game thread, `step` right after the boom's wall test: `at` = (pivot, written pitch, boom goal, Smooth). Records the planes of
/// this field (or that the tests were skipped).
pub(super) fn after_boom(c: &mut Cpu, st: &St, fr: &Frame, at: ([f32; 3], f32, f32, bool), seg: &mut dyn FnMut(&mut Cpu, [f32; 3], [f32; 3]) -> Option<[f32; 3]>) {
	if st.inp.look != [0, 0] {
		SEEN.store(true, Ordering::Relaxed);
	}
	// [b132 L] This field's mouse turn (the reach band), and this field as the next one's `prev`.
	let turn = PREV.lock().ok().and_then(|mut g| turn_since(g.see(st.field, st.yaw), st.field, st.yaw, st.inp.look[0] != 0));
	if !late_look::switch() || !fr.flat() || !classic::drives(st) {
		return record(st.field, [[0.0; 4]; 4], WallFrame { skipped: true, ..WallFrame::default() });
	}
	if !SEEN.load(Ordering::Relaxed) {
		return record(st.field, [[0.0; 4]; 4], WallFrame { skipped: true, ..WallFrame::default() });
	}
	let (piv, pitch, goal, smooth) = at;
	let t = std::time::Instant::now();
	// [b129 RV129 m1] Off the game's timeline: the tests' instructions are not counted and nothing due fires inside them.
	let clock = super::water_path::Clock::hold(c);
	let smooth = smooth && (tune().safe as u32) & 2 != 0;
	// [b131 C5] + the reach in yaw: six more tests, the middle sample = the hand's own `safe` (`st.tr[1]`, at the written pitch).
	// [b132 L] Only the samples this field's turn can reach (`want_of`).
	let want = want_of(turn);
	let (w, reach) = tests_in(&mut |a, b| seg(c, a, b), (piv, st.yaw, pitch, goal), st.tr[1], smooth, want);
	clock.release(c);
	if log_on() {
		let (len, tested) = reach.map_or(([0.0; REACH_N], 0), |r| (r.len, r.tested));
		eprintln!("retail: late walls field {} {:?} yaw {:.4} turn {:?} reach {:.3?} tested {tested:#05x} {:.1} us", st.field, w, st.yaw, turn, len, t.elapsed().as_secs_f32() * 1e6);
	}
	record(st.field, w, WallFrame { piv: Some(piv), smooth, skipped: false, reach });
}

/// RAC_LATE_LOG=1: one line per field with the planes and per redraw the late look turned (`late_look::Late::turn`).
pub(crate) fn log_on() -> bool {
	static S: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
	*S.get_or_init(|| std::env::var("RAC_LATE_LOG").is_ok_and(|v| v.trim() == "1"))
}

fn tests_in(seg: &mut late::Probe<'_>, at: late::Boom, safe: f32, smooth: bool, want: [usize; 2]) -> (Walls, Option<Reach>) {
	late::tests_in(seg, at, safe, smooth, want, PITCH)
}

#[cfg(test)]
fn walls_of(seg: &mut late::Probe<'_>, at: late::Boom) -> Walls {
	late::walls_of(seg, at, PITCH)
}

#[cfg(test)]
fn tests_of(seg: &mut late::Probe<'_>, at: late::Boom, safe: f32, smooth: bool) -> (Walls, Option<Reach>) {
	tests_in(seg, at, safe, smooth, want_of(None))
}

/// This pack supplies a unit forward vector directly from Euler angles.
pub(crate) fn orbit_len(piv: [f32; 3], f1: [f32; 3], len: f32, walls: &Walls, wf: WallFrame) -> Option<f32> {
	late::orbit_len(piv, f1, 1.0, len, walls, wf)
}

#[cfg(test)]
#[path = "late_walls_tests.rs"]
mod tests;
