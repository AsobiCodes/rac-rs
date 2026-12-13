//! [PC] speed, build 120 W (no retail counterpart): RAC_WORLDZ unset on a game whose `Pack::world_z` is on = AUTO. The world depth
//! pre-pass (worldz.rs) leaves the picture identical either way, but on some scenes its own passes cost more than they save in the
//! level pass (build 119 timing: Todano 0549, Siberius 0318), elsewhere it is the main gain. So the renderer measures both and keeps
//! the cheaper one. This file is the pure chooser (inputs: the cumulative GPU time of the "level" render pass, which holds the
//! pre-pass, from passtime.rs `level_reading`; output: pre-pass on / off for this frame); worldz.rs `early` feeds it.
//!
//! Readings (build 121 W2, RV120 m2): passtime.rs records the mode each frame was drawn with and sums the level pass per mode, so a
//! reading is never attributed by counting (no settle after a switch; frames that never stepped the chooser count for no mode).
//!
//! Probe: the frames alternate in chunks of `CHUNK` frames in the order on, off, off, on (ABBA repeated: a drift of the scene's
//! cost, also a step from turning the camera, falls out of the difference within a few frames). The per-mode sums are taken from
//! the `LEAD`-th probe frame on (readings of pre-probe frames arrive up to 8 frames late) until each mode has `PROBE_READS` new
//! readings. Decision with hysteresis: the side not kept now is taken only when it is at least `MIN_REL` (3 %) AND `MIN_MS`
//! (0.05 ms) cheaper. Then hold, and probe again after a level load (the scene key changes), every `REPROBE_S` seconds after the last
//! probe, or after a view change (RV120 M1: `DRIFT_RUN` hold windows of `HOLD_WINDOW` readings in a row each off the probe's value by
//! more than `DRIFT_REL` and `DRIFT_MS`, and at least `VIEW_MIN_S` after the last probe; both waits grow with a slow probe). A probe ends without a decision (the
//! current mode stays) when no new reading arrived for `STALL_S` seconds or more than `PROBE_MAX_READS` arrived (RV120 m3: counted in
//! readings, so a slow PC still decides).

/// Probe frames per chunk of one mode.
pub(super) const CHUNK: u64 = 4;
/// Probe frames drawn before the per-mode sums are taken (passtime.rs reads a frame `LAG` 4 .. `RING` 8 frames after encoding it).
pub(super) const LEAD: u64 = 8;
/// Readings per mode a probe needs.
pub(super) const PROBE_READS: u64 = 32;
/// More readings than this (both modes) since the sums were taken: the probe ends without a decision.
pub(super) const PROBE_MAX_READS: u64 = 8 * PROBE_READS;
/// No new reading for this many seconds: the probe ends without a decision.
pub(super) const STALL_S: f64 = 2.0;
/// Readings per hold window (the view-change watch; about 1.5 s at 100 level frames per second).
pub(super) const HOLD_WINDOW: u64 = 150;
/// Drifted hold windows in a row that call a view change.
pub(super) const DRIFT_RUN: u32 = 3;
/// Seconds after the last probe before a view change may probe again; at least `VIEW_MIN_X` times the last probe's length.
pub(super) const VIEW_MIN_S: f64 = 5.0;
pub(super) const VIEW_MIN_X: f64 = 5.0;
/// Seconds after the last probe before the next one while nothing else asks for one; at least `REPROBE_X` times the last probe's
/// length (a slow PC's probe takes longer: the share of probe frames stays the same).
pub(super) const REPROBE_S: f64 = 10.0;
pub(super) const REPROBE_X: f64 = 10.0;
/// Hysteresis: the other side must be cheaper by both.
pub(super) const MIN_REL: f64 = 0.03;
pub(super) const MIN_MS: f64 = 0.05;
/// View change: a hold window that differs from the probe's value of the kept mode by more than both.
pub(super) const DRIFT_REL: f64 = 0.25;
pub(super) const DRIFT_MS: f64 = 0.2;
/// A probe step counts at most this many seconds as active probe time (RV121 m1: a minimized window, a movie or a load inside a
/// probe must not stretch the next probe gap).
pub(super) const STEP_CAP_S: f64 = 0.25;
/// Readings per group of the robust mean (RV121 n1): each mode's highest group is dropped (one GPU preemption spike).
pub(super) const GROUP: u64 = 4;
/// The probe's chunk modes (true = pre-pass on), repeated.
const PLAN: [bool; 4] = [true, false, false, true];

/// passtime.rs `level_reading`: per mode (index 0 = pre-pass off, 1 = on) the level-pass frames read so far and their summed GPU
/// time (ms), both cumulative.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Reading {
	pub by: [(u64, f64); 2],
}

impl Reading {
	fn total(&self) -> u64 {
		self.by[0].0 + self.by[1].0
	}
}

/// Why a probe ran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Why {
	Start,
	Level,
	View,
	Timer,
}

/// One decision (logged under RAC_DIAG by worldz.rs).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Decision {
	/// The kept mode (true = pre-pass on).
	pub on: bool,
	/// Average level-pass ms per frame with / without the pre-pass; NaN = the probe timed out.
	pub on_ms: f64,
	pub off_ms: f64,
	pub why: Why,
}

impl Decision {
	pub(super) fn line(&self) -> String {
		let why = match self.why {
			Why::Start => "start",
			Why::Level => "level load",
			Why::View => "view change",
			Why::Timer => "timer",
		};
		if self.on_ms.is_nan() || self.off_ms.is_nan() {
			return format!("worldz auto: probe ({why}) timed out, keep {}", if self.on { "on" } else { "off" });
		}
		format!("worldz auto: {} (level pass with pre-pass {:.3} ms, without {:.3} ms; probe: {why})", if self.on { "on" } else { "off" }, self.on_ms, self.off_ms)
	}
}

/// The probe's sums per mode since the `LEAD`-th frame (RV121 n1): `last` = the cumulative reading last folded in, `all` = every
/// reading since, `grp` = the open group, `worst` = the group with the highest mean so far (dropped at the decision).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Acc {
	last: Reading,
	all: [(u64, f64); 2],
	grp: [(u64, f64); 2],
	worst: [(u64, f64); 2],
}

impl Acc {
	fn new(r: Reading) -> Acc {
		Acc { last: r, all: [(0, 0.0); 2], grp: [(0, 0.0); 2], worst: [(0, 0.0); 2] }
	}

	fn fold(&mut self, r: Reading) {
		for m in 0..2 {
			let (dn, ds) = (r.by[m].0 - self.last.by[m].0, r.by[m].1 - self.last.by[m].1);
			if dn == 0 {
				continue;
			}
			self.all[m].0 += dn;
			self.all[m].1 += ds;
			self.grp[m].0 += dn;
			self.grp[m].1 += ds;
			if self.grp[m].0 >= GROUP {
				let g = self.grp[m];
				if self.worst[m].0 == 0 || g.1 / g.0 as f64 > self.worst[m].1 / self.worst[m].0 as f64 {
					self.worst[m] = g;
				}
				self.grp[m] = (0, 0.0);
			}
		}
		self.last = r;
	}

	/// Mean ms of mode `m` without its worst group.
	fn mean(&self, m: usize) -> f64 {
		let (n, s) = (self.all[m].0 - self.worst[m].0, self.all[m].1 - self.worst[m].1);
		if n == 0 { self.all[m].1 / self.all[m].0.max(1) as f64 } else { s / n as f64 }
	}
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
	/// `drawn` probe frames so far; `acc` = the sums (started at the `LEAD`-th frame); `seen` = (the total readings at `last_new`,
	/// the time a new reading last arrived); `active` = active probe time (sum of capped step times), `last` = the time of the last
	/// step; `prev` = the (took, reference) of the hold this probe interrupted (kept when the probe ends without a decision).
	Probe { drawn: u64, acc: Option<Acc>, seen: (u64, f64), active: f64, last: f64, prev: (f64, f64), why: Why },
	/// The kept mode `cur` since the last probe ended at `since`; `took` = that probe's length (s); `start` = the hold window's first
	/// (frames, ms) of `cur`; `reference` = the probe's cost per frame of `cur`; `run` = drifted hold windows in a row.
	Hold { since: f64, took: f64, start: Option<(u64, f64)>, reference: f64, run: u32 },
}

/// The chooser's state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Auto {
	/// The kept mode (true = pre-pass on; today's default before the first decision).
	cur: bool,
	/// The scene key of the last call (None before the first).
	key: Option<u64>,
	phase: Phase,
}

impl Default for Auto {
	fn default() -> Self {
		Auto { cur: true, key: None, phase: Phase::Hold { since: 0.0, took: 0.0, start: None, reference: f64::NAN, run: 0 } }
	}
}

/// The cost cheaper by the hysteresis: whether `other` beats `cur`.
pub(super) fn beats(other: f64, cur: f64) -> bool {
	other.is_finite() && cur.is_finite() && cur - other >= (MIN_REL * cur).max(MIN_MS)
}

/// Whether a hold average `avg` left the probe's `reference` far enough to call it a new view.
pub(super) fn drifted(avg: f64, reference: f64) -> bool {
	reference.is_finite() && (avg - reference).abs() > (DRIFT_REL * reference).max(DRIFT_MS)
}

impl Auto {
	/// One call per drawn frame (worldz.rs `early`, once the pre-pass can draw): `now` seconds (any steady clock), `r` the latest
	/// reading, `key` the scene key (changes at a level load). Returns whether this frame draws the pre-pass, and a decision when one
	/// was made.
	pub(super) fn step(&mut self, now: f64, r: Reading, key: u64) -> (bool, Option<Decision>) {
		let mut out = None;
		if self.key != Some(key) {
			let why = if self.key.is_none() { Why::Start } else { Why::Level };
			self.key = Some(key);
			self.probe(now, r, why);
		}
		match self.phase {
			Phase::Probe { .. } => out = self.probe_step(now, r),
			Phase::Hold { since, took, .. } if now - since >= REPROBE_S.max(REPROBE_X * took) => self.probe(now, r, Why::Timer),
			Phase::Hold { .. } => self.hold_step(now, r),
		}
		// The mode of this frame; a probe counts it as drawn.
		let mode = match &mut self.phase {
			Phase::Probe { drawn, .. } => {
				let m = PLAN[((*drawn / CHUNK) % PLAN.len() as u64) as usize];
				*drawn += 1;
				m
			}
			Phase::Hold { .. } => self.cur,
		};
		(mode, out)
	}

	fn probe(&mut self, now: f64, r: Reading, why: Why) {
		let prev = match self.phase {
			Phase::Hold { took, reference, .. } if why != Why::Level => (took, reference),
			Phase::Hold { took, .. } => (took, f64::NAN),
			Phase::Probe { prev, .. } => (prev.0, if why == Why::Level { f64::NAN } else { prev.1 }),
		};
		self.phase = Phase::Probe { drawn: 0, acc: None, seen: (r.total(), now), active: 0.0, last: now, prev, why };
	}

	/// Ends the probe: `reference` = its cost per frame of the kept mode, or None when it ended without a decision (then the
	/// previous reference stays, RV121 m1). `took` is always the probe's own active time (capped steps, RV122 B1).
	fn hold(&mut self, now: f64, reference: Option<f64>) {
		let (took, prev_ref) = match self.phase {
			Phase::Probe { active, prev, .. } => (active, prev.1),
			Phase::Hold { .. } => (0.0, f64::NAN),
		};
		self.phase = Phase::Hold { since: now, took, start: None, reference: reference.unwrap_or(prev_ref), run: 0 };
	}

	fn probe_step(&mut self, now: f64, r: Reading) -> Option<Decision> {
		let Phase::Probe { drawn, mut acc, mut seen, mut active, last, prev, why } = self.phase else { return None };
		active += (now - last).clamp(0.0, STEP_CAP_S);
		if r.total() != seen.0 {
			seen = (r.total(), now);
		}
		let timeout = |me: &mut Self| {
			me.hold(now, None);
			Some(Decision { on: me.cur, on_ms: f64::NAN, off_ms: f64::NAN, why })
		};
		if now - seen.1 > STALL_S {
			return timeout(self);
		}
		if acc.is_none() && drawn >= LEAD {
			acc = Some(Acc::new(r));
		}
		if let Some(a) = acc.as_mut() {
			a.fold(r);
		}
		self.phase = Phase::Probe { drawn, acc, seen, active, last: now, prev, why };
		let Some(a) = acc else { return None };
		let (off, on) = (a.all[0], a.all[1]);
		if off.0 + on.0 > PROBE_MAX_READS {
			return timeout(self);
		}
		if off.0 < PROBE_READS || on.0 < PROBE_READS {
			return None;
		}
		let (on_ms, off_ms) = (a.mean(1), a.mean(0));
		let (cur_ms, other_ms) = if self.cur { (on_ms, off_ms) } else { (off_ms, on_ms) };
		if beats(other_ms, cur_ms) {
			self.cur = !self.cur;
		}
		self.hold(now, Some(if self.cur { on_ms } else { off_ms }));
		Some(Decision { on: self.cur, on_ms, off_ms, why })
	}

	fn hold_step(&mut self, now: f64, r: Reading) {
		let Phase::Hold { since, took, start, reference, mut run } = self.phase else { return };
		let c = r.by[self.cur as usize];
		let Some(s) = start else {
			self.phase = Phase::Hold { since, took, start: Some(c), reference, run };
			return;
		};
		let n = c.0 - s.0;
		if n >= HOLD_WINDOW {
			run = if drifted((c.1 - s.1) / n as f64, reference) { run.saturating_add(1) } else { 0 };
			self.phase = Phase::Hold { since, took, start: Some(c), reference, run };
		}
		if run >= DRIFT_RUN && now - since >= VIEW_MIN_S.max(VIEW_MIN_X * took) {
			self.probe(now, r, Why::View);
		}
	}
}

#[cfg(test)]
#[path = "worldz_auto_tests.rs"]
mod tests;
