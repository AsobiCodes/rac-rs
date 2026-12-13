//! Display-only mouse correction for drawn views that lag the simulation.
//! Each pack owns its input clock, picture labels and camera settings.
//! The ring accounts for turns already applied by a camera and the
//! unconsumed portion of the current blend. It never writes to the game.
use super::{Gains, turn};
use crate::modcam_pose::{Rows, V3, wrap};
use crate::fmath::Fm;

mod walls;
pub use walls::*;

#[cfg(test)]
mod tests;

/// The drawable part of a game view. Projection and game metadata stay in the pack.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
	pub eye: V3,
	pub basis: Rows,
}

/// The most yaw the late turn adds (rad, R&C1's): a fast flick shows the rest as before (blended in over the next fields).
pub const YAW_MAX: f32 = 0.6;
/// Fields of counts kept (`Ring`): more than the window ever trails the game.
pub const KEEP: usize = 16;
/// [b74 M n1] Pad fields after the last mouse count that the side restore stays asked for (`Ring::armed`, about 5 s): the game
/// thread then has the side-only mobies in the scenes the first late turn of a flick is drawn on (smoothing Off).
/// [b75 M 7c] Its cost, measured (b75\m\runs\cut, fg1 0357 Static, smoothing Off, lockstep, RAC2_CULL_TIME=1, non-PGO find-out exe):
/// the Cut of the about 746 mobies the game left out per field takes 21..26 us per field on average (max 107 us over 350 fields),
/// 0.15 % of a 16.7 ms field and under the 150 us bar the wall tests were held to; smoothing On (the default) pays it every field
/// anyway. Kept at 250: a shorter arm only drops the side-only mobies of a flick after a short rest.
pub const ARM: u32 = 250;

/// What the follow hand's newest field says about the mouse and the camera (`modcam_hand`, after each field).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drive {
	/// The Modern camera wrote its pose from the mouse in that field (live, no blend back, flat orbit frame).
	pub on: bool,
	/// The pad field it ran in (`modcam_ui::current().0`).
	pub field: u32,
	/// Boom length (m): the eye orbits the point this far ahead of it.
	pub len: f32,
	/// The hand's yaw (+ = left) per x count and its pitch (+ = down) per y count (rad), speed rows and Reversed options included.
	pub k: [f32; 2],
	/// Pitch room (rad, >= 0) up (toward `stops.0`) and down (toward `stops.1`) before the camera's own pitch stop.
	pub room: [f32; 2],
	/// [b75 M] The walls the late turn must not put the eye through (`walls_of`): planes [nx, ny, nz, c] (unit normal from the pivot
	/// toward the plane, c = n . a point on it); a zero normal = none.
	pub walls: [[f32; 4]; 4],
	/// [b76 M] How the late turn uses `walls` (`WallFrame`).
	pub frame: WallFrame,
	/// [b88 F, review b87 B M3] The Shoulder aim's sideways shift of the pivot (m, 0 = none): the pivot the hand orbits stands this far
	/// to the camera's right of Ratchet, and at the next field it stands there again for the NEW yaw, so the late turn swings it with
	/// the yaw instead of keeping it where the drawn view had it.
	pub shift: f32,
}

/// The drive of one follow step: `written` = the hand wrote a Modern pose this field; `live` / `blending` = the camera's state after
/// it; `flat` = the orbit frame is the world's (the hero's up is world z); `len` / `pitch` = the camera's boom and orbit pitch.
#[allow(clippy::too_many_arguments)]
pub fn drive_of(field: u32, written: bool, live: bool, blending: bool, flat: bool, len: f32, pitch: f32, g: &Gains, stops: (f32, f32)) -> Drive {
	let on = written && live && !blending && flat && len.is_finite() && len > 0.0 && pitch.is_finite();
	if !on {
		return Drive { field, ..Drive::default() };
	}
	// `turn` is linear in the counts with the stick at rest: one count each way is the gain.
	let (ky, kp) = (turn([1, 0], [0.0; 2], g).0, turn([0, 1], [0.0; 2], g).1);
	Drive { on, field, len, k: [ky, kp], room: [(pitch - stops.0).max(0.0), (stops.1 - pitch).max(0.0)], ..Drive::default() }
}

/// One pad field in the ring: its number, the counts it took, and once the hand ran for it the turn its written pose made with them
/// (yaw, pitch; 0 on an axis without counts) and its boom (m; 0 = no pose written / not run yet).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Entry {
	n: u32,
	look: [i16; 2],
	hand: Option<[f32; 2]>,
	/// [b75 M] The boom of the pose the hand wrote in this field (`Drive::len`; `Ring::drawn_len`).
	len: f32,
}

/// The mouse counts of the last `KEEP` pad fields handed to the game (`modcam_ui::take_ui`, Modern camera only), what the hand made
/// of them (`publish`) and its newest drive. One lock (`modcam_ui`) holds all of it, so a redraw sees one consistent state.
#[derive(Clone, Copy, Debug)]
pub struct Ring {
	buf: [Option<Entry>; KEEP],
	/// The newest pad field pushed.
	newest: Option<u32>,
	/// The newest pad field whose counts were not zero (`armed`).
	moved: Option<u32>,
	/// The hand's newest drive and the (field, yaw, pitch) of the pose it wrote then (None: no Modern pose, a drive off).
	drive: Drive,
	pose: Option<(u32, [f32; 2])>,
	/// [b75 M n1] The pose of the newest field before `pose`'s: a second publish in one field turns against it, not against the first.
	base: Option<(u32, [f32; 2])>,
}

impl Ring {
	/// The actual counts for this field, never those of a reused slot.
	pub fn counts(&self, n: u32) -> Option<[i16; 2]> {
		self.buf[n as usize % KEEP].filter(|e| e.n == n).map(|e| e.look)
	}


	pub const fn new() -> Ring {
		let drive = Drive { on: false, field: 0, len: 0.0, k: [0.0; 2], room: [0.0; 2], walls: [[0.0; 4]; 4], frame: WallFrame { piv: None, smooth: false, skipped: false, reach: None }, shift: 0.0 };
		Ring { buf: [None; KEEP], newest: None, moved: None, drive, pose: None, base: None }
	}

	/// Pad field `n` took `look` (`take_ui`, before the field runs).
	pub fn push(&mut self, n: u32, look: [i16; 2]) {
		self.buf[n as usize % KEEP] = Some(Entry { n, look, hand: None, len: 0.0 });
		self.newest = Some(n);
		if look != [0, 0] {
			self.moved = Some(n);
		}
	}

	/// The hand ran for pad field `d.field`: its drive, the (yaw, pitch) of the pose it wrote (None: none written / no drive), and
	/// whether the camera seeded in that field (the pose jumped: no turn of the mouse's in it). The field's entry keeps the change of
	/// the written pose from the field before, on the axes the field had counts for.
	pub fn publish(&mut self, d: Drive, pose: Option<[f32; 2]>, seeded: bool) {
		let pose = pose.filter(|q| d.on && q.iter().all(|x| x.is_finite()));
		// [b75 M n1] A second publish for the same field compares with the field before, as the first did.
		let prev = match self.pose {
			Some((pf, _)) if pf == d.field => self.base,
			p => p,
		};
		let turned = match (pose, prev) {
			(Some(q), Some((pf, p))) if !seeded && pf.wrapping_add(1) == d.field => [wrap(q[0] - p[0]), q[1] - p[1]],
			_ => [0.0; 2],
		};
		self.base = prev;
		self.pose = pose.map(|q| (d.field, q));
		self.drive = d;
		if let Some(e) = self.buf[d.field as usize % KEEP].as_mut().filter(|e| e.n == d.field) {
			e.hand = Some([0, 1].map(|i| if e.look[i] != 0 { turned[i] } else { 0.0 }));
			e.len = if pose.is_some() { d.len } else { 0.0 };
		}
	}

	/// The newest drive.
	pub fn drive(&self) -> Drive {
		self.drive
	}

	/// [b75 M] The boom of the drawn view of scene `scene` blended at `alpha`: the booms the hand wrote in pad fields `scene - 2`
	/// (alpha 0) and `scene - 1` (alpha >= 1: exactly that one), blended; None = either field has no written pose in the ring.
	pub fn drawn_len(&self, scene: u64, alpha: f32) -> Option<f32> {
		let s = u32::try_from(scene).ok()?;
		let at = |n: u32| self.buf[n as usize % KEEP].filter(|e| e.n == n).map(|e| e.len).filter(|l| *l > 0.0 && l.is_finite());
		let (a, b) = (at(s.checked_sub(2)?)?, at(s - 1)?);
		Some(if alpha >= 1.0 { b } else { a + (b - a) * alpha.max(0.0) })
	}

	/// The turn (hand yaw + = left, hand pitch + = down) the scene of field `scene` blended at `alpha` (0 = the scene before, 1 = this
	/// one) does not hold yet, with `window` = the window's counts not handed out: the turns the hand's poses made in the rest of pad
	/// field `scene - 1` and every pad field from `scene` to the drive's, plus the gains times the counts of the field the hand has not
	/// run yet and the window's, inside the pitch room of the drive's field (yaw not capped here). None = no drive, a stale one (the
	/// hand missed a pad field the game ran: retail stopped calling the follow update; or the drawn scene holds a field the hand did
	/// not drive), nothing to add. A field number past the newest is a session before: left out.
	pub fn late(&self, window: [f32; 2], scene: u64, alpha: f32) -> Option<[f32; 2]> {
		let (d, newest) = (self.drive, self.newest?);
		if !d.on || newest.wrapping_sub(d.field) > 1 || scene > d.field as u64 + 1 {
			return None;
		}
		// [b75 M n3] The ring no longer holds pad field `scene - 1`: its part of the turn is unknown, so none is added.
		if newest as u64 + 2 > scene + KEEP as u64 {
			return None;
		}
		let rest = 1.0 - alpha.clamp(0.0, 1.0);
		let (mut made, mut raw) = ([0.0f32; 2], window);
		for e in self.buf.iter().flatten() {
			let n = e.n as u64;
			if e.n > newest || n + 1 < scene {
				continue;
			}
			let w = if n + 1 == scene { rest } else { 1.0 };
			if e.n <= d.field {
				let h = e.hand.unwrap_or([0.0; 2]);
				made = [made[0] + h[0] * w, made[1] + h[1] * w];
			} else {
				raw = [raw[0] + e.look[0] as f32 * w, raw[1] + e.look[1] as f32 * w];
			}
		}
		let yaw = made[0] + raw[0] * d.k[0];
		let pitch = made[1] + (raw[1] * d.k[1]).clamp(-d.room[0], d.room[1]);
		(yaw.is_finite() && pitch.is_finite() && (yaw != 0.0 || pitch != 0.0)).then_some([yaw, pitch])
	}

	/// [b74 M n1] The side restore is wanted for the next field: a drive is on and the mouse moved within `ARM` pad fields (or the
	/// window holds counts not handed out yet). Never without mouse counts (the scenes stay as before).
	pub fn armed(&self, window: [f32; 2]) -> bool {
		let (d, Some(newest)) = (self.drive, self.newest) else { return false };
		let moved = window != [0.0, 0.0] || self.moved.is_some_and(|m| m <= newest && newest - m <= ARM);
		d.on && newest.wrapping_sub(d.field) <= 1 && moved
	}
}

impl Default for Ring {
	fn default() -> Ring {
		Ring::new()
	}
}

/// [b75 M] The late turn's [pivot, orbit] booms for scene `scene` at `alpha`: the pivot lies the DRAWN view's boom ahead of its eye
/// (`Ring::drawn_len`; the drive's when the ring lacks it), the eye then orbits it at the drive's (newest) boom. A boom that just
/// shortened (a wall, the floor at the up stop) otherwise put the pivot estimate metres behind the hero.
pub fn lens(ring: &Ring, scene: u64, alpha: f32) -> [f32; 2] {
	let d = ring.drive().len;
	[ring.drawn_len(scene, alpha).unwrap_or(d), d]
}

/// Pure: view `v` of scene `field` blended at `alpha` turned by what `ring` and the window's counts `window` say is missing; None =
/// nothing to turn.
pub fn late_of(ring: &Ring, window: [f32; 2], v: View, field: u64, alpha: f32, stops: (f32, f32)) -> Option<View> {
	let d = ring.drive();
	// [b76 M m1] The hand skipped its wall tests (no mouse count seen before that field): the first flick's redraws until the next
	// field show the drawn view as is (as RAC2_LATE_LOOK=0); a turn in place there lost the hero from the picture (b76\m sheet_stop).
	if d.frame.skipped {
		return None;
	}
	let t = ring.late(window, field, alpha)?;
	let (dyaw, dpitch) = clamp_turn(t, drawn_pitch(&v), stops)?;
	Some(turn_view_shifted(v, dyaw, dpitch, lens(ring, field, alpha), &d.walls, d.frame, d.shift))
}

/// Pure: the late turn `t` (yaw, pitch) capped (`YAW_MAX`) and with the shown pitch (`drawn` + late) inside `PITCH` (never further
/// out than the drawn view already is); None = nothing left.
pub fn clamp_turn(t: [f32; 2], drawn: f32, stops: (f32, f32)) -> Option<(f32, f32)> {
	let yaw = t[0].clamp(-YAW_MAX, YAW_MAX);
	let pitch = t[1].clamp((stops.0 - drawn).min(0.0), (stops.1 - drawn).max(0.0));
	(yaw.is_finite() && pitch.is_finite() && (yaw != 0.0 || pitch != 0.0)).then_some((yaw, pitch))
}

/// The hand pitch (+ = down) of a drawn view: its forward column's.
pub fn drawn_pitch(v: &View) -> f32 {
	let f = [v.basis[0][2], v.basis[1][2], v.basis[2][2]];
	(-f[2] / norm(f)).clamp(-1.0, 1.0).fasin()
}

/// Pitch about camera right, then yaw about world Z. For a pivot shifted `shift` m to the camera's right of the point the yaw turns about
/// (the Shoulder aim): that shift swings with `dyaw` (rotated about world z with the view), so the shown eye is where the next field's
/// pivot will be. Zero or non-finite shift keeps the pivot stationary.
pub fn turn_view_shifted(v: View, dyaw: f32, dpitch: f32, len: [f32; 2], walls: &[[f32; 4]], wf: WallFrame, shift: f32) -> View {
	let col = |j: usize| [v.basis[0][j], v.basis[1][j], v.basis[2][j]];
	let (r, d, f) = (col(0), col(1), col(2));
	let (sp, cp) = dpitch.fsin_cos();
	let f1: [f32; 3] = std::array::from_fn(|i| f[i] * cp + d[i] * sp);
	let d1: [f32; 3] = std::array::from_fn(|i| d[i] * cp - f[i] * sp);
	let (sy, cy) = dyaw.fsin_cos();
	let rz = |a: [f32; 3]| [a[0] * cy - a[1] * sy, a[0] * sy + a[1] * cy, a[2]];
	let cols = [rz(r), rz(d1), rz(f1)];
	let basis: [[f32; 3]; 3] = std::array::from_fn(|i| [cols[0][i], cols[1][i], cols[2][i]]);
	let eye = if len[0] > 0.0 && len[1] > 0.0 {
		let (fl0, fl1) = (norm(f), norm(cols[2]));
		let mut piv: [f32; 3] = std::array::from_fn(|i| v.eye[i] + f[i] / fl0 * len[0]);
		if shift != 0.0 && shift.is_finite() {
			// The camera's right on the ground (world x, y of the view's right column), the shift along it, turned with the yaw.
			let rn = (r[0] * r[0] + r[1] * r[1]).sqrt();
			if rn > 1e-6 {
				let s0 = [r[0] / rn * shift, r[1] / rn * shift];
				piv[0] += (s0[0] * cy - s0[1] * sy) - s0[0];
				piv[1] += (s0[0] * sy + s0[1] * cy) - s0[1];
			}
		}
		match orbit_len(piv, cols[2], fl1, len[1], walls, wf) {
			// [b131 C5] Never past the boom the hand's reach samples allow in the eye's yaw (the counts in flight swing it past the
			// newest tested yaw, where only the +-0.6 rad side planes capped it).
			Some(l) => {
				let l = l.min(reach_cap(cols[2], wf));
				std::array::from_fn(|i| piv[i] - cols[2][i] / fl1 * l)
			}
			None => v.eye,
		}
	} else {
		v.eye
	};
	View { eye, basis }
}

pub fn norm(a: [f32; 3]) -> f32 {
	(a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-9)
}

/// Count-driven Euler cameras use a positive-up pitch. The room remains
/// [toward the lower hand pitch, toward the higher hand pitch].
pub fn pending_turn(pending: [f32; 2], k: [f32; 2], room: [f32; 2]) -> Option<(f32, f32)> {
	let yaw = (pending[0] * k[0]).clamp(-YAW_MAX, YAW_MAX);
	let pitch = (pending[1] * k[1]).clamp(-room[1], room[0]);
	(yaw != 0.0 || pitch != 0.0).then_some((yaw, pitch))
}
