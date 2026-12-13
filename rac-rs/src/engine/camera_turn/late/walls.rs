//! How far the late eye may orbit. The pack provides the actual segment
//! query and pitch limits. Sampling order matters for game-side probes.
use super::YAW_MAX;
use crate::modcam_pose::{V3, dot3, eye, len3, scale3, sub, wrap};
use crate::fmath::Fm;

/// Floor, ceiling and two side planes. A zero normal means no contact.
pub type Walls = [[f32; 4]; 4];
pub type Boom = (V3, f32, f32, f32);
pub type Probe<'a> = dyn FnMut(V3, V3) -> Option<V3> + 'a;

/// [b131 C5] Reach samples each side of the newest boom's yaw (the outermost = `YAW_MAX`), their spacing (rad) and count.
pub const REACH_HALF: usize = 4;
pub const REACH_STEP: f32 = YAW_MAX / REACH_HALF as f32;
pub const REACH_N: usize = 2 * REACH_HALF + 1;
/// [b132 L] `want_of`: the counts in flight are at most about this many fields of this field's turn, plus this pad (rad).
const BAND_FIELDS: f32 = 3.0;
const BAND_PAD: f32 = 0.05;

/// [b131 C5] The boom the hand's wall test allows (m, `modcam_pose::reach`'s rule; no hit = the boom goal) at
/// `yaw + (k - REACH_HALF) x REACH_STEP`, the written pitch, from the newest pivot (`reach_of`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reach {
	pub yaw: f32,
	pub len: [f32; REACH_N],
	/// [b132 L] Bit k: sample k was tested (the ends and the middle always are; an untested `len` is 0).
	pub tested: u16,
	/// [b132 L] Bit k: sample k met a wall (its `len` is a contact's hold, not the goal).
	pub hit: u16,
}

impl Reach {
	pub fn has(&self, k: usize) -> bool {
		self.tested >> k & 1 != 0
	}

	pub fn hits(&self, k: usize) -> bool {
		self.hit >> k & 1 != 0
	}

	/// [b132 L] The cap at sample coordinate `t` (0..=REACH_N - 1, `REACH_HALF` = the newest yaw): a tested sample exactly = its own;
	/// between two adjacent tested samples LINEAR when neither met a wall or both met ONE wall (`one_wall`, b133 L2 / RV132 m1),
	/// else (one free and one hit, or two hits on different surfaces: an edge somewhere between, RV131 m1) the smaller, reached by a
	/// ramp over `EDGE_RAMP` at each end (`edge`, b133 L2 / RV132 m2); across untested samples the line between the tested ones around
	/// it. Outside 0..=REACH_N - 1, or past the last tested sample, = the end sample (b133 L2, RV132 nit 2); nothing tested or NaN =
	/// infinity.
	pub fn cap_at(&self, t: f32) -> f32 {
		if t.is_nan() {
			return f32::INFINITY;
		}
		let t = t.clamp(0.0, (REACH_N - 1) as f32);
		let lo = (t as usize).min(REACH_N - 1);
		if t == lo as f32 && self.has(lo) {
			return self.len[lo];
		}
		let (i, j) = match ((0..=lo).rev().find(|&k| self.has(k)), (lo + 1..REACH_N).find(|&k| self.has(k))) {
			(Some(i), Some(j)) => (i, j),
			(Some(k), None) | (None, Some(k)) => return self.len[k],
			(None, None) => return f32::INFINITY,
		};
		let (a, b) = (self.len[i], self.len[j]);
		let u = (t - i as f32) / (j - i) as f32;
		if j == i + 1 && (self.hits(i) != self.hits(j) || self.hits(i) && !self.one_wall(i, j)) {
			return edge(a, b, u);
		}
		a + (b - a) * u
	}

	/// [b133 L2] Sample k's contact in plan view (m, the samples' yaw = +x): its hold + the hand's 0.2 along its yaw. The pitch is the
	/// same for every sample, so a vertical wall's contacts stay on one line (scaled by 1 / cos pitch).
	fn contact(&self, k: usize) -> [f32; 2] {
		let (s, c) = ((k as f32 - REACH_HALF as f32) * REACH_STEP).fsin_cos();
		let r = self.len[k] + HOLD_MARGIN;
		[r * c, r * s]
	}

	/// [b133 L2] RV132 m1: two adjacent hits `i`, `j` = `i + 1` lie on one wall when their holds differ by at most `ONE_WALL_GAP` (the
	/// line then never runs past the nearer contact) or when their contacts are in line (within `ONE_WALL_TOL`) with the nearest
	/// other tested sample on either side, that sample a hit too. A back wall / ceiling / floor holding the hand's own boom next to a
	/// pillar is neither: the line between them would put the eye inside the pillar (RV132 m1: 0.4 m), so the smaller is taken.
	pub fn one_wall(&self, i: usize, j: usize) -> bool {
		if (self.len[i] - self.len[j]).abs() <= ONE_WALL_GAP {
			return true;
		}
		let (pi, pj) = (self.contact(i), self.contact(j));
		let third = |k: Option<usize>| k.filter(|&k| self.hits(k)).map(|k| self.contact(k));
		let below = third((0..i).rev().find(|&k| self.has(k))).map(|p| off_line(p, pi, pj));
		let above = third((j + 1..REACH_N).find(|&k| self.has(k))).map(|q| off_line(pi, pj, q));
		below.into_iter().chain(above).any(|d| d <= ONE_WALL_TOL)
	}
}

/// [b133 L2] The hand's margin in front of a contact (`reach_of`'s rule: hold = contact - 0.2).
const HOLD_MARGIN: f32 = 0.2;
/// [b133 L2] `Reach::one_wall`: holds this close are joined by the line whatever they hit (m; half the hand's margin), and a third
/// contact this far (m) from the line through the other two is still in line.
const ONE_WALL_GAP: f32 = 0.1;
const ONE_WALL_TOL: f32 = 0.1;
/// [b133 L2] RV132 m2: the min bracket is reached by a ramp this wide (sample units: 0.01 = 1.5 mrad) from each end's own sample, so
/// a late eye a float ulp past the newest yaw (the drawn blend's yaw is not exactly the samples') gets the newest yaw's own boom,
/// not the neighbour's hold (the boom alternated 5.64 / 3.41 m within one field at the end of a turn).
const EDGE_RAMP: f32 = 0.01;

/// [b133 L2] The cap at `u` (0..1) between two samples `a`, `b` with an edge between: the smaller, ramped in from each end.
fn edge(a: f32, b: f32, u: f32) -> f32 {
	let m = a.min(b);
	if u < EDGE_RAMP {
		a + (m - a) * (u / EDGE_RAMP)
	} else if u > 1.0 - EDGE_RAMP {
		b + (m - b) * ((1.0 - u) / EDGE_RAMP)
	} else {
		m
	}
}

/// [b133 L2] Distance (m) of `m` from the line through `p` and `q` (plan view); `p` = `q`: the distance to `p`.
fn off_line(p: [f32; 2], m: [f32; 2], q: [f32; 2]) -> f32 {
	let (d, e) = ([q[0] - p[0], q[1] - p[1]], [m[0] - p[0], m[1] - p[1]]);
	let l = d[0].hypot(d[1]);
	if l > 1e-6 { (d[0] * e[1] - d[1] * e[0]).abs() / l } else { e[0].hypot(e[1]) }
}

/// [b132 L] Pure: how many reach samples each side of the newest yaw this field tests ([+ side, - side], each 0..=REACH_HALF - 1),
/// from `turn` = this field's yaw change (rad, + = left) while the mouse moved it (Some(0) = the mouse rested on x; None = not
/// known: all of them). The counts in flight carry the late eye to the side of the turn by about `BAND_FIELDS` of it.
pub fn want_of(turn: Option<f32>) -> [usize; 2] {
	let Some(d) = turn else { return [REACH_HALF - 1; 2] };
	if !(d.abs() >= 1e-4) {
		return [0; 2];
	}
	let n = (((BAND_FIELDS * d.abs() + BAND_PAD) / REACH_STEP).ceil() as usize).min(REACH_HALF - 1);
	if d > 0.0 { [n, 0] } else { [0, n] }
}

/// [b132 L] The (field, yaw) of the last two fields the hand tested in (older, newest): a second step in one field turns against
/// the field before.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Turns([Option<(u32, f32)>; 2]);

impl Turns {
	pub const fn new() -> Self {
		Self([None; 2])
	}


	/// Field `field` at `yaw`: the (field, yaw) to measure its turn from (`turn_since`).
	pub fn see(&mut self, field: u32, yaw: f32) -> Option<(u32, f32)> {
		if self.0[1].is_some_and(|(f, _)| f == field) {
			self.0[1] = Some((field, yaw));
		} else {
			self.0 = [self.0[1], Some((field, yaw))];
		}
		self.0[0]
	}
}

/// [b132 L] Pure: this field's yaw change for `want_of` from the (field, yaw) before it: `moved` false (no x count) = Some(0); the
/// field before not known (a gap, the same field again) = None.
pub fn turn_since(prev: Option<(u32, f32)>, field: u32, yaw: f32, moved: bool) -> Option<f32> {
	if !moved {
		return Some(0.0);
	}
	let (f, y) = prev?;
	if f.wrapping_add(1) != field {
		return None;
	}
	Some(wrap(yaw - y)).filter(|d| d.is_finite())
}

/// [b76 M] The facts the late turn needs besides the planes: the pivot the hand's tests ran from, the active mode's own boom floor,
/// and whether the tests were skipped (review b75 A M-n1 / M-n2 / M-m1).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WallFrame {
	/// The pivot `walls_of` tested from (the newest field's; None = not known: no rise allowance).
	pub piv: Option<[f32; 3]>,
	/// Smooth's boom floor min(0.2, half the contact) (`modcam_pose::reach`); false = Static's `MIN_LEN` 0.2.
	pub smooth: bool,
	/// The hand skipped its four wall tests (no mouse count seen yet this session, `modcam_ui::mouse_seen`): the redraws of the
	/// first flick before the next field ran them add no late turn (`late_of`; no orbit through an unknown wall).
	pub skipped: bool,
	/// [b131 C5] The reach in yaw (`reach_cap`); None = no cap from it.
	pub reach: Option<Reach>,
}

/// [b76 M, review b75 A M-n2] How far (m) the drawn view's pivot may lie past the newest field's plane on the side the newest pivot
/// left it (a hero rising onto a ledge or a lift: the planes are taken at the newest field, the drawn view shows a field or two
/// before): about two fields of a fast rise. Past that the pivot estimate is wrong and the view turns in place. [b77 K1] It only
/// decides orbit or in place (`orbit_len`); the boom cap uses the true gap.
const RISE: f32 = 0.5;

/// [b75 M] Game thread, right after the hand's own wall test (`modcam_hand::walled_run`, flat orbit frame only): the walls a late turn
/// must not put the eye through, from four segment tests of the hand's probe from `at` = (pivot, yaw, written pitch, boom goal) out to
/// the boom goal: the eye at the up stop (`stops.0`) gives the floor, at the down stop (`stops.1`) the ceiling (both horizontal
/// through the hit), the yaw `YAW_MAX` to each side at the written pitch a side wall (vertical and parallel to the boom through the
/// hit). Exact for flat floors, ceilings and corridors; a back wall needs none (a turn away from it only adds room, and the boom is
/// never lengthened). The order of `Drive::walls`: floor, ceiling, left, right; no hit = none.
pub fn walls_of(p: &mut Probe<'_>, at: Boom, stops: (f32, f32)) -> Walls {
	walls_in(p, at, &mut [None; 2], stops)
}

/// `walls_of` that also hands back the side tests' hits (`ends`: yaw + `YAW_MAX`, yaw - `YAW_MAX`) for `reach_of`.
fn walls_in(p: &mut Probe<'_>, at: Boom, ends: &mut [Option<V3>; 2], stops: (f32, f32)) -> Walls {
	let (piv, yaw, pitch, goal) = at;
	let mut w = [[0.0f32; 4]; 4];
	if !(goal > 0.0 && goal.is_finite() && yaw.is_finite() && pitch.is_finite() && piv.iter().all(|x| x.is_finite())) {
		return w;
	}
	let plane = |n: V3, h: V3| [n[0], n[1], n[2], dot3(n, h)];
	if let Some(h) = p(piv, eye(piv, yaw, stops.0, goal)) {
		w[0] = plane([0.0, 0.0, -1.0], h);
	}
	if let Some(h) = p(piv, eye(piv, yaw, stops.1, goal)) {
		w[1] = plane([0.0, 0.0, 1.0], h);
	}
	// The horizontal unit across the boom (the camera's left row at this yaw), signed toward the hit.
	let (sy, cy) = yaw.fsin_cos();
	let across = [-sy, cy, 0.0];
	for (k, s) in [(2, 1.0f32), (3, -1.0)] {
		if let Some(h) = p(piv, eye(piv, yaw + s * YAW_MAX, pitch, goal)) {
			ends[k - 2] = Some(h);
			let side = dot3(across, sub(h, piv));
			if side.abs() >= 1e-3 {
				w[k] = plane(scale3(across, side.signum()), h);
			}
		}
	}
	w
}

/// [b132 L] `tests_of` testing only the reach samples `want` (`want_of`).
pub fn tests_in(p: &mut Probe<'_>, at: Boom, safe: f32, smooth: bool, want: [usize; 2], stops: (f32, f32)) -> (Walls, Option<Reach>) {
	let mut ends = [None; 2];
	let w = walls_in(p, at, &mut ends, stops);
	(w, reach_of(p, at, ends, safe, smooth, want))
}

/// [b131 C5] Pure: the reach samples about `at` = (pivot, yaw, written pitch, boom goal): `modcam_pose::reach`'s rule on a test to the
/// goal eye every `REACH_STEP`; the outermost two are the side tests' hits `ends` (+, -), the middle is `safe`. None = bad inputs.
/// [b132 L] Of the six between, only the `want` = [+ side, - side] nearest the middle are tested (`want_of`).
pub fn reach_of(p: &mut Probe<'_>, at: Boom, ends: [Option<V3>; 2], safe: f32, smooth: bool, want: [usize; 2]) -> Option<Reach> {
	let (piv, yaw, pitch, goal) = at;
	if !(goal > 0.0 && goal.is_finite() && safe > 0.0 && safe.is_finite() && yaw.is_finite() && pitch.is_finite() && piv.iter().all(|x| x.is_finite())) {
		return None;
	}
	// `modcam_pose::reach` (MIN_LEN 0.2) on a hit, the goal without one.
	let rule = |h: Option<V3>| match h {
		Some(h) => {
			let l = len3(sub(h, piv));
			(l - 0.2).max(if smooth { 0.2f32.min(0.5 * l) } else { 0.2 })
		}
		None => goal,
	};
	let mut r = Reach { yaw, len: [0.0; REACH_N], tested: 0, hit: 0 };
	for k in 0..REACH_N {
		let h = match k {
			0 => ends[1],
			REACH_HALF => {
				// The hand's own: a wall when it holds the boom short of the goal.
				r.len[k] = safe;
				r.tested |= 1 << k;
				r.hit |= u16::from(safe < goal) << k;
				continue;
			}
			k if k == REACH_N - 1 => ends[0],
			k if k > REACH_HALF && k - REACH_HALF > want[0] => continue,
			k if k < REACH_HALF && REACH_HALF - k > want[1] => continue,
			k => p(piv, eye(piv, yaw + (k as f32 - REACH_HALF as f32) * REACH_STEP, pitch, goal)),
		};
		r.len[k] = rule(h);
		r.tested |= 1 << k;
		r.hit |= u16::from(h.is_some()) << k;
	}
	Some(r)
}

/// [b131 C5] Pure: the boom the reach samples allow for an eye at `piv - f1 x L` (`f1` the shown forward; its yaw against the samples'):
/// `Reach::cap_at` the eye's sample coordinate (`reach_at`), the outermost beyond `YAW_MAX`; no samples (or a view straight up /
/// down) = infinity (no cap).
pub fn reach_cap(f1: [f32; 3], wf: WallFrame) -> f32 {
	let Some(r) = wf.reach else { return f32::INFINITY };
	reach_at(f1, &r).map_or(f32::INFINITY, |t| r.cap_at(t))
}

/// The sample coordinate (0..=REACH_N - 1, `REACH_HALF` = the samples' yaw) of the shown forward `f1`; None = straight up / down.
pub fn reach_at(f1: [f32; 3], r: &Reach) -> Option<f32> {
	if !((f1[0] * f1[0] + f1[1] * f1[1]) > 1e-6) {
		return None;
	}
	let (sy, cy) = r.yaw.fsin_cos();
	let o = (cy * f1[1] - sy * f1[0]).fatan2(cy * f1[0] + sy * f1[1]);
	Some((o / REACH_STEP + REACH_HALF as f32).clamp(0.0, (REACH_N - 1) as f32)).filter(|t| t.is_finite())
}

/// [b75 M] The boom length (<= `len`) at which the eye `piv - f1 / fl1 x L` stays in front of every wall plane it moves toward, with
/// the active mode's margin (`modcam_pose::reach`: 0.2 m short of the contact, at least Static's `MIN_LEN` 0.2 or Smooth's
/// min(0.2, half of it); [b76 M n1]); None = `piv` is already past a plane (turn in place). Without planes in its way: `len` itself
/// (bit for bit). [b76 M, review b75 A M-m2] The past-the-plane test runs for EVERY plane, also one the eye moves away from or along
/// (a pivot under the floor while the view pitches down), before the planes the eye does not move toward are skipped. [b76 M n2] A
/// pivot past a plane on the side the newest pivot (`wf.piv`) left it by up to `RISE` still orbits while the eye moves away from or
/// along that plane (a rising hero's older drawn pivot under the newest floor); [b77 K1, review b76 A M1] toward it, it turns in
/// place, and the cap always uses the true gap (the rise never moves the eye's stop past the plane). Tests skipped (`wf.skipped`):
/// None (`late_of` never gets here).
pub fn orbit_len(piv: [f32; 3], f1: [f32; 3], fl1: f32, len: f32, walls: &[[f32; 4]], wf: WallFrame) -> Option<f32> {
	if wf.skipped {
		return None;
	}
	let mut out = len;
	for w in walls {
		let n = [w[0], w[1], w[2]];
		if n == [0.0; 3] {
			continue;
		}
		// How far the drawn pivot lies toward the plane from the newest one (>= 0, at most RISE): the hero moved since.
		let rise = wf.piv.map_or(0.0, |p| dot3(n, sub(piv, p)).max(0.0).min(RISE));
		// [b77 K1, review b76 A M1] The TRUE gap caps the boom; the rise only decides orbit or in place (it never widens the cap,
		// so it hides no pivot-estimate error there either).
		let gap = w[3] - dot3(n, piv);
		if !(gap + rise > 0.0) {
			return None;
		}
		// The eye runs from the pivot along -f1: its speed toward the plane.
		let toward = -dot3(n, f1) / fl1;
		if !(toward > 1e-4) {
			continue;
		}
		// Past the plane (within RISE) and the eye moving toward it: no boom keeps the eye in front, turn in place.
		if !(gap > 0.0) {
			return None;
		}
		let l = gap / toward;
		let floor = if wf.smooth { 0.2f32.min(0.5 * l) } else { 0.2 };
		out = out.min((l - 0.2).max(floor));
	}
	Some(out)
}

