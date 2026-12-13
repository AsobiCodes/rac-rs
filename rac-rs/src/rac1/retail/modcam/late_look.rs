//! [PC] Late mouse look (GitHub #63 "input lag mouse", lane nfeat1, 2026-11-02): the shown camera turns by the mouse counts the
//! shown picture does not hold yet, so a mouse turn reaches the screen in the frame it was made instead of two fields later.
//!
//! Why the delay was there (measured in lane nfeat1, HANDOFF.md): the mouse counts of a field go to the worker at a tick
//! (`Retail::tick`), the worker runs that field while the frame draws, the next tick takes it, and frame smoothing then blends the
//! previous field's camera into it over one more field. A count moved at the start of a field interval needed about 2 fields
//! (40 ms PAL) plus the time to the next tick before it was fully on screen; with every display frame captured (3 per field) the
//! first moving frame came 4 frames after the field's input was handed out (first and third person, Vulkan and DirectX 12).
//!
//! What this file does (display only: the game, its RAM and its timing are untouched, so a run without mouse counts draws exactly
//! what it drew before): the main thread keeps the counts of the fields handed out and not shown yet (`sent` / `taken` from
//! `Retail::tick`) plus the counts not handed out yet (`ui_look`); `Retail::camera` turns the blended camera by those counts
//! with the gains of the worker's newest field (`post_field`: the Modern camera's follow hand or the first-person mouse drove it;
//! its gains, Reversed options and the pitch room left before the camera's own pitch stop). Third person orbits the eye round
//! the boom's pivot (the Modern camera's eye = pivot - forward x boom length), first person turns in place. When the fields land,
//! the blend has the same turn and the offset has shrunk by it, so the picture does not jump. RAC_LATE_LOOK=0: off.
//! [b129 C2] Walls (rac-rs#132, R&C2's build 75..77 fix copied): the third-person orbit stays in front of the floor, ceiling and side
//! walls the hand found right after its own wall test that field (`late_walls.rs`), so a flick no longer swings the drawn eye
//! through them for the frames before the next field pulls the boom in.

use super::*;
use std::collections::VecDeque;
use std::sync::Mutex;
use super::late_walls::{WallFrame, Walls};

#[cfg(test)]
/// The most yaw the late turn adds (rad): a fast flick shows the rest as before (blended in over the next fields).
pub(crate) const YAW_MAX: f32 = rac_engine::camera_turn::late::YAW_MAX;
/// The shown pitch stays inside +-this (rad; the free look stops at 84 deg).
const PITCH_LIMIT: f32 = 1.5;

/// What the worker's newest field says about the mouse and the camera (`post_field`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Drive {
	/// The mouse turned the camera in that field (Modern camera follow hand, or first person).
	pub on: bool,
	/// Boom length (m) from the eye to the pivot the eye orbits; 0 = turn in place (first person).
	pub len: f32,
	/// Shown yaw (+ = left) and shown pitch (+ = up) in rad per mouse count, Reversed options and speed rows included.
	pub k: [f32; 2],
	/// Pitch room (rad, >= 0) up and down before the camera's own pitch stop.
	pub room: [f32; 2],
	/// [b129 C2] The walls the third-person orbit must not put the eye through (`late_walls::walls_of`) and how to use them.
	pub walls: Walls,
	pub frame: WallFrame,
}

/// [b129 C2] One redraw's late turn: shown yaw, shown pitch, boom length (as `turn_of`) and the drive's walls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Late {
	pub yaw: f32,
	pub pitch: f32,
	pub len: f32,
	walls: Walls,
	frame: WallFrame,
}

impl Late {
	/// Camera `c` turned by this late turn, the orbit kept in front of the walls (`turn_cam_in`).
	pub(crate) fn turn(&self, c: crate::retail::Cam) -> crate::retail::Cam {
		let t = turn_cam_in(c, self.yaw, self.pitch, self.len, &self.walls, self.frame);
		if super::late_walls::log_on() && self.len > 0.0 {
			eprintln!("retail: late look yaw {:.4} pitch {:.4} len {:.3} eye {:.3?} -> {:.3?} (unwalled {:.3?})", self.yaw, self.pitch, self.len, c.0, t.0, turn_cam(c, self.yaw, self.pitch, self.len).0);
		}
		t
	}
}

/// The counts of the fields handed to the worker and not taken yet (oldest first) and the counts of the newest field taken.
#[derive(Debug, Default)]
pub(crate) struct Queue {
	pub sent: VecDeque<[i16; 2]>,
	pub cur: [i16; 2],
}

impl Queue {
	/// Keeps one entry per field in flight (`inflight` = the tick's count; heals a queue that lost step: zeros in front).
	fn fit(&mut self, inflight: u32) {
		let n = inflight as usize;
		while self.sent.len() > n {
			self.sent.pop_front();
		}
		while self.sent.len() < n {
			self.sent.push_front([0, 0]);
		}
	}

	/// A field with `look` handed out while `inflight` fields were out before it.
	pub fn sent(&mut self, look: [i16; 2], inflight: u32) {
		self.fit(inflight);
		self.sent.push_back(look);
	}

	/// The oldest field in flight was taken (`inflight` counts it).
	pub fn taken(&mut self, inflight: u32) {
		self.fit(inflight);
		self.cur = self.sent.pop_front().unwrap_or([0, 0]);
	}

	/// Counts not in the camera blended at `alpha` (0 = previous field, 1 = newest taken): the rest of the newest field's, every
	/// field in flight, and `ui` (not handed out yet).
	pub fn pending(&self, alpha: f32, ui: [f32; 2]) -> [f32; 2] {
		let rest = 1.0 - alpha.clamp(0.0, 1.0);
		let mut p = [self.cur[0] as f32 * rest + ui[0], self.cur[1] as f32 * rest + ui[1]];
		for s in &self.sent {
			p[0] += s[0] as f32;
			p[1] += s[1] as f32;
		}
		p
	}
}

static DRIVE: Mutex<Drive> = Mutex::new(Drive { on: false, len: 0.0, k: [0.0; 2], room: [0.0; 2], walls: [[0.0; 4]; 4], frame: WallFrame { piv: None, smooth: false, skipped: false, reach: None } });
static QUEUE: Mutex<Queue> = Mutex::new(Queue { sent: VecDeque::new(), cur: [0, 0] });

/// RAC_LATE_LOOK=0 turns the late mouse look off (read once).
pub fn switch() -> bool {
	static S: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
	*S.get_or_init(|| std::env::var("RAC_LATE_LOOK").map_or(true, |v| v.trim() != "0"))
}

/// Main thread (`Retail::tick`): a field handed to the worker with these mouse counts.
pub fn sent(look: [i16; 2], inflight: u32) {
	if let Ok(mut q) = QUEUE.lock() {
		q.sent(look, inflight);
	}
}

/// Main thread (`Retail::tick`): the worker's oldest field in flight was taken.
pub fn taken(inflight: u32) {
	if let Ok(mut q) = QUEUE.lock() {
		q.taken(inflight);
	}
}

/// Worker, after each field (`field_gs.rs`, after `fp_look::post_field`): what the mouse did to the camera in that field.
pub fn post_field(m: &ee_oracle::Machine) {
	let d = if switch() { drive_now(m) } else { Drive::default() };
	if let Ok(mut g) = DRIVE.lock() {
		*g = d;
	}
}

fn drive_now(m: &ee_oracle::Machine) -> Drive {
	let (lr, ud) = (if m.rd8(crate::retail::disc::va(OPT_LR)) == 0 { -1.0 } else { 1.0 }, if m.rd8(crate::retail::disc::va(OPT_UD)) == 0 { -1.0 } else { 1.0 });
	let (lr, ud) = crate::retail::pcmouseinv::signs(lr, ud);
	let k = MOUSE * sens() * crate::retail::pcext::mousespeed_scale();
	if let Some((up, down, gated)) = fp_look::pitch_room(m) {
		return Drive { on: true, len: 0.0, k: [-k * lr, if gated { 0.0 } else { -k * ud }], room: [up, down], ..Drive::default() };
	}
	let Ok(st) = ST.lock() else { return Drive::default() };
	if !(enabled() && st.live && st.ran == st.field && classic::drives(&st) && st.len.is_finite() && st.len > 0.0) {
		return Drive::default();
	}
	// The follow pitch is + = looking down (`rows`): looking up runs toward PITCH.0.
	let (walls, frame) = super::late_walls::of_field(st.field);
	Drive { on: true, len: st.len, k: [-k * lr, -k * ud], room: [(st.pitch - PITCH.0).max(0.0), (PITCH.1 - st.pitch).max(0.0)], walls, frame }
}

/// The mouse counts the window gave since the last field was handed out (none under a replay: its counts are in the file).
fn ui_look(live: bool) -> [f32; 2] {
	if !live {
		return [0.0; 2];
	}
	UI.lock().map_or([0.0; 2], |u| u.look)
}

/// The late turn (shown yaw, shown pitch, boom length, the drive's walls) for a camera blended at `alpha`; None = nothing to add.
pub(crate) fn offset(alpha: f32, live: bool) -> Option<Late> {
	if !switch() {
		return None;
	}
	let d = *DRIVE.lock().ok()?;
	let p = QUEUE.lock().ok()?.pending(alpha, ui_look(live));
	late_of(&d, p)
}

/// Pure: `turn_of` with the drive's walls; [b129 C2] a third-person drive whose wall tests were skipped (no mouse count reached a
/// field yet this session, or the hand did not run in that field) adds no turn: no orbit through an unknown wall (R&C2 b76 m1).
pub(crate) fn late_of(d: &Drive, pending: [f32; 2]) -> Option<Late> {
	if d.len > 0.0 && d.frame.skipped {
		return None;
	}
	turn_of(d, pending).map(|(yaw, pitch, len)| Late { yaw, pitch, len, walls: d.walls, frame: d.frame })
}

/// Pure: the turn of `pending` counts under `d` (yaw capped at YAW_MAX, pitch inside the room).
pub(crate) fn turn_of(d: &Drive, pending: [f32; 2]) -> Option<(f32, f32, f32)> {
	if !d.on || pending == [0.0, 0.0] {
		return None;
	}
	let (yaw, pitch) = rac_engine::camera_turn::late::pending_turn(pending, d.k, d.room)?;
	Some((yaw, pitch, d.len))
}

/// Pure: camera `c` (eye, yaw, pitch + = up, tan) turned by `dyaw` / `dpitch`; with `len` > 0 the eye orbits the point `len` ahead
/// of it (the pivot stays where it is on screen), else it turns in place.
pub(crate) fn turn_cam(c: crate::retail::Cam, dyaw: f32, dpitch: f32, len: f32) -> crate::retail::Cam {
	turn_cam_in(c, dyaw, dpitch, len, &[[0.0; 4]; 4], WallFrame::default())
}

/// [b129 C2] `turn_cam` with the orbit kept in front of the wall planes `walls` (`late_walls::orbit_len`: the boom shortens as the
/// hand's wall test would; a pivot already past a plane turns the view in place). [b131 C4] With the newest pivot known (`wf.piv`) the
/// orbit runs about the drawn view's pivot (`drawn_len`) at the shorter of the drawn boom and the newest field's boom `len`. Only the
/// `WallFrame::default()` path (no pivot, no plane) is `turn_cam` bit for bit; no plane in the way and `wf.piv` known differs from
/// `turn_cam` whenever the drawn boom != `len` (RV130 A2 n3). [b131 C5] The arm is also capped by the hand's reach in the eye's yaw
/// (`wf.reach`, `late_walls::reach_cap`).
pub(crate) fn turn_cam_in(c: crate::retail::Cam, dyaw: f32, dpitch: f32, len: f32, walls: &Walls, wf: WallFrame) -> crate::retail::Cam {
	let fwd = |y: f32, p: f32| {
		let ((sy, cy), (sp, cp)) = (y.fsin_cos(), p.fsin_cos());
		[cy * cp, sy * cp, sp]
	};
	let (lo, hi) = ((-PITCH_LIMIT).min(c.2), PITCH_LIMIT.max(c.2));
	let (y1, p1) = (c.1 + dyaw, (c.2 + dpitch).clamp(lo, hi));
	if len <= 0.0 {
		return (c.0, y1, p1, c.3);
	}
	let (f0, f1) = (fwd(c.1, c.2), fwd(y1, p1));
	let d = drawn_len(c.0, f0, len, wf);
	let piv = [c.0[0] + f0[0] * d, c.0[1] + f0[1] * d, c.0[2] + f0[2] * d];
	// [b131 C4] The arm is never longer than the newest field's boom: the drawn view plus the pending counts reaches the newest
	// field's direction (and beyond by the counts in flight), where the hand's own wall test pulled the boom in to `len`. Build 130
	// orbited at the drawn boom `d` (the old, longer one) and the side planes run parallel to the newest boom, so nothing capped an
	// eye swung onto the newest direction: Kerwan's pillar, 5.64 m out where the hand allowed 3.57 (rac-rs#132, tour 130 B item 6).
	let len = d.min(len);
	match super::late_walls::orbit_len(piv, f1, len, walls, wf) {
		// [b131 C5] And never past the boom the hand's reach samples allow in the eye's yaw (`late_walls::reach_cap`): the counts in
		// flight swing the eye past the newest tested yaw, where only the +-0.6 rad side planes capped it (a pillar edge between).
		Some(l) => {
			let l = l.min(super::late_walls::reach_cap(f1, wf));
			([piv[0] - f1[0] * l, piv[1] - f1[1] * l, piv[2] - f1[2] * l], y1, p1, c.3)
		}
		None => (c.0, y1, p1, c.3),
	}
}

/// [b130 C3] The boom the DRAWN eye really has: the blend between the previous and the newest field's camera is longer than the
/// newest field's boom `len` while the hand pulls the boom in (a wall behind the new direction), so `eye + forward x len` is a pivot
/// 1..2 m before the real one: the orbit then ran about a wrong point with a long arm, its wall caps compared the wrong gaps and a
/// flick swung the eye into the rock (rac-rs#132, Kerwan pillar, build 129 tour item 7). With the newest pivot known (`wf.piv`) the
/// pivot stays on the drawn view's axis at the distance the eye has from it; unknown or implausible (behind the eye, a hero that
/// jumped) = `len`. This places the pivot only: the arm is capped at `len` by the caller ([b131 C4]).
pub(crate) fn drawn_len(eye: [f32; 3], f0: [f32; 3], len: f32, wf: WallFrame) -> f32 {
	let Some(p) = wf.piv else { return len };
	let d = (0..3).map(|i| (p[i] - eye[i]) * f0[i]).sum::<f32>();
	if d.is_finite() && d > 0.2 && d < len * 3.0 + 1.0 { d } else { len }
}

#[cfg(test)]
#[path = "late_look_tests.rs"]
mod tests;
