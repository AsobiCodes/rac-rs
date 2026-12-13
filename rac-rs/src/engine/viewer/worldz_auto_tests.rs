//! Tests of worldz_auto.rs (build 120 W, build 121 W2): the chooser keeps the cheaper side, holds with hysteresis, probes again
//! after a level load / view change / the timer, stays on the better side under a cost that moves with the view (RV120 M1), and
//! decides on a slow PC (RV120 m3).

use super::*;

/// A fake GPU: each frame drawn costs `cost(frame, mode)` ms and is read `LAG` frames later, counted for the mode it was drawn
/// with (as passtime.rs does).
struct Sim {
	auto: Auto,
	/// Per drawn frame: the cumulative per-mode reading after it.
	cum: Vec<Reading>,
	frame: u64,
	/// Seconds per frame.
	dt: f64,
	decisions: Vec<Decision>,
	/// Seconds added to the clock (a gap: minimized window, movie, loading).
	off: f64,
}

const LAG: usize = 6;
/// 100 frames per second.
const DT: f64 = 0.01;

impl Sim {
	fn new() -> Sim {
		Sim::with_dt(DT)
	}

	fn with_dt(dt: f64) -> Sim {
		Sim { auto: Auto::default(), cum: Vec::new(), frame: 0, dt, decisions: Vec::new(), off: 0.0 }
	}

	fn reading(&self) -> Reading {
		let n = self.cum.len().saturating_sub(LAG);
		if n == 0 { Reading { by: [(0, 0.0); 2] } } else { self.cum[n - 1] }
	}

	/// Runs `n` frames on scene `key` with `cost(frame, mode)`; returns the modes drawn.
	fn run_f(&mut self, n: usize, key: u64, cost: impl Fn(u64, bool) -> f64) -> Vec<bool> {
		let mut modes = Vec::new();
		for _ in 0..n {
			let (m, d) = self.auto.step(self.frame as f64 * self.dt + self.off, self.reading(), key);
			if let Some(d) = d {
				self.decisions.push(d);
			}
			let mut r = self.cum.last().copied().unwrap_or(Reading { by: [(0, 0.0); 2] });
			r.by[m as usize].0 += 1;
			r.by[m as usize].1 += cost(self.frame, m);
			self.cum.push(r);
			modes.push(m);
			self.frame += 1;
		}
		modes
	}

	fn run(&mut self, n: usize, key: u64, cost: impl Fn(bool) -> f64) -> Vec<bool> {
		self.run_f(n, key, |_, m| cost(m))
	}
}

fn costs(on: f64, off: f64) -> impl Fn(bool) -> f64 {
	move |m| if m { on } else { off }
}

#[test]
fn keeps_the_prepass_where_it_pays() {
	let mut s = Sim::new();
	let modes = s.run(400, 1, costs(4.2, 5.5));
	assert_eq!(s.decisions.len(), 1);
	let d = s.decisions[0];
	assert!(d.on && d.why == Why::Start && (d.on_ms - 4.2).abs() < 1e-9 && (d.off_ms - 5.5).abs() < 1e-9, "{d:?}");
	assert!(modes[300..].iter().all(|&m| m));
}

#[test]
fn drops_the_prepass_where_it_costs() {
	let mut s = Sim::new();
	let modes = s.run(400, 1, costs(3.0, 2.7));
	let d = s.decisions[0];
	assert!(!d.on, "{d:?}");
	assert!(modes[300..].iter().all(|&m| !m));
	assert!(d.line().contains("off") && d.line().contains("start"));
}

#[test]
fn hysteresis_needs_three_percent_and_fifty_microseconds() {
	// 0.04 ms cheaper (> 3 % of 1.0) but under 0.05 ms: stay on.
	let mut s = Sim::new();
	s.run(400, 1, costs(1.0, 0.96));
	assert!(s.decisions[0].on);
	// 0.1 ms cheaper but under 3 % of 5.0: stay on.
	let mut s = Sim::new();
	s.run(400, 1, costs(5.0, 4.9));
	assert!(s.decisions[0].on);
	// 0.2 ms and 4 %: off.
	let mut s = Sim::new();
	s.run(400, 1, costs(5.0, 4.8));
	assert!(!s.decisions[0].on);
	assert!(beats(4.8, 5.0) && !beats(4.9, 5.0) && !beats(0.96, 1.0) && !beats(f64::NAN, 1.0));
}

#[test]
fn readings_count_only_for_their_own_mode() {
	// The readings are attributed per mode (passtime.rs), so the averages are the pure costs whatever the lag.
	let mut s = Sim::new();
	s.run(400, 1, costs(1.0, 9.0));
	let d = s.decisions[0];
	assert!((d.on_ms - 1.0).abs() < 1e-9 && (d.off_ms - 9.0).abs() < 1e-9, "{d:?}");
}

#[test]
fn abba_cancels_a_linear_drift() {
	// Both modes cost the same plus a cost rising 0.002 ms per frame: no switch.
	let mut s = Sim::new();
	s.run_f(400, 1, |f, _| 2.0 + 0.002 * f as f64);
	assert!(s.decisions[0].on, "{:?}", s.decisions[0]);
}

#[test]
fn a_level_load_probes_again() {
	let mut s = Sim::new();
	s.run(400, 1, costs(4.0, 5.0));
	assert!(s.decisions[0].on);
	let modes = s.run(400, 2, costs(3.0, 2.0));
	assert_eq!(s.decisions.len(), 2);
	assert!(!s.decisions[1].on && s.decisions[1].why == Why::Level);
	assert!(modes[300..].iter().all(|&m| !m));
}

#[test]
fn a_view_change_probes_again_but_not_at_once() {
	let mut s = Sim::new();
	s.run(400, 1, costs(4.0, 5.0));
	// The same level, a new view: the kept mode's cost moves a lot and the other side is now cheaper. It takes `DRIFT_RUN` hold
	// windows in a row and `VIEW_MIN_S` after the last probe (frame ~80 here), so the probe comes after about 5 s, before the timer.
	let modes = s.run(900, 1, costs(8.0, 6.0));
	let d = *s.decisions.last().unwrap();
	assert!(!d.on && d.why == Why::View, "{:?}", s.decisions);
	assert!(modes[..350].iter().all(|&m| m), "no view probe within the first windows");
	// A small move is not a view change.
	let mut s = Sim::new();
	s.run(400, 1, costs(4.0, 5.0));
	s.run(500, 1, costs(4.1, 5.0));
	assert_eq!(s.decisions.len(), 1);
	assert!(drifted(6.0, 4.0) && !drifted(4.1, 4.0) && !drifted(0.25, 0.1) && !drifted(1.0, f64::NAN));
}

#[test]
fn the_timer_probes_again_after_ten_seconds() {
	let mut s = Sim::new();
	s.run(400, 1, costs(4.0, 5.0));
	s.run(1100, 1, costs(4.0, 5.0));
	assert!(s.decisions.len() >= 2 && s.decisions[1].why == Why::Timer && s.decisions[1].on, "{:?}", s.decisions);
}

/// A pseudo-random number in [0, 1) from `x` (a fixed mix, so the test is the same every run).
fn rnd(x: u64) -> f64 {
	let mut z = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
	z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
	z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
	(z ^ (z >> 31)) as f64 / u64::MAX as f64
}

/// RV120 M1: the camera turns all the time: the scene's base cost jumps to a new value every 0.5 s (2.5 .. 8.5 ms) and every frame
/// has +-15 % noise; the pre-pass saves `gain` of it. AUTO must keep the better side, and frames of the worse side (probes) stay
/// under 10 % of the run.
fn moving_view(gain: f64) -> (Vec<bool>, Vec<Decision>) {
	let mut s = Sim::new();
	let cost = move |f: u64, m: bool| {
		let base = 2.5 + 6.0 * rnd(f / 50);
		let noise = 1.0 + 0.3 * (rnd(f ^ 0x5555_0000) - 0.5);
		base * noise * if m { 1.0 - gain } else { 1.0 }
	};
	let modes = s.run_f(6000, 1, cost);
	(modes, s.decisions)
}

#[test]
fn a_moving_view_keeps_the_better_side() {
	for (gain, better) in [(0.2, true), (-0.2, false)] {
		let (modes, ds) = moving_view(gain);
		let worse = modes.iter().filter(|&&m| m != better).count();
		let probes = ds.len();
		assert!(worse * 10 < modes.len(), "gain {gain}: {worse} of {} frames on the worse side, {probes} probes", modes.len());
		let right = ds.iter().filter(|d| d.on == better).count();
		assert!(right * 10 >= ds.len() * 9, "gain {gain}: {right} of {probes} decisions right: {ds:?}");
		// Rate limit: at most one probe per `VIEW_MIN_S` (+ the probe) after the first.
		assert!(probes <= 1 + (60.0 / VIEW_MIN_S) as usize, "gain {gain}: {probes} probes in 60 s");
	}
}

#[test]
fn a_slow_pc_still_decides() {
	// 10 level frames per second (a probe needs ~ 9 s of frames): no wall-clock limit cuts it.
	let mut s = Sim::with_dt(0.1);
	let modes = s.run(400, 1, costs(3.0, 2.0));
	let d = s.decisions[0];
	assert!(!d.on && !d.on_ms.is_nan(), "{d:?}");
	assert!(modes[300..].iter().all(|&m| !m));
}

#[test]
fn a_probe_without_readings_times_out_and_keeps_the_mode() {
	let mut a = Auto::default();
	let r = Reading { by: [(0, 0.0); 2] };
	let mut last = None;
	for i in 0..1000 {
		let (_, d) = a.step(i as f64 * DT, r, 7);
		if d.is_some() {
			last = d;
		}
	}
	let d = last.expect("a decision after the timeout");
	assert!(d.on && d.on_ms.is_nan() && d.line().contains("timed out"));
	// Held on afterwards.
	assert!(a.step(9.0, r, 7).0);
}

#[test]
fn the_first_frames_draw_today_s_default() {
	let mut a = Auto::default();
	assert!(a.step(0.0, Reading { by: [(0, 0.0); 2] }, 1).0);
}

/// RV121 n1: one GPU preemption spike on one probe frame must not flip a decision that a plain mean would flip.
#[test]
fn one_spike_does_not_flip_the_decision() {
	let mut s = Sim::new();
	// Both modes cost the same; frame 17 (a pre-pass-on probe frame) takes 6 ms more: a plain mean makes "on" 0.19 ms dearer.
	s.run_f(400, 1, |f, _m| 4.0 + if f == 17 { 6.0 } else { 0.0 });
	let d = s.decisions[0];
	assert!(d.on, "{d:?}");
	assert!((d.on_ms - 4.0).abs() < 1e-9 && (d.off_ms - 4.0).abs() < 1e-9, "{d:?}");
}

/// Runs a fresh Sim to the first timer probe and 12 frames into it.
fn into_timer_probe() -> Sim {
	let mut s = Sim::new();
	s.run(400, 1, costs(4.2, 5.5));
	assert_eq!(s.decisions.len(), 1);
	let mut n = 0;
	while !matches!(s.auto.phase, Phase::Probe { drawn, .. } if drawn >= 12) {
		s.run(1, 1, costs(4.2, 5.5));
		n += 1;
		assert!(n < 3000);
	}
	s
}

/// RV121 m1, readings keep arriving after a 10-minute gap inside a probe (frames drawn before the gap are read back after it):
/// the probe goes on and decides, and the gap counts only `STEP_CAP_S` of probe time.
#[test]
fn a_gap_inside_a_probe_counts_only_a_capped_step() {
	let mut s = into_timer_probe();
	s.off += 600.0;
	s.run(400, 1, costs(4.2, 5.5));
	assert_eq!(s.decisions.len(), 2);
	assert!(s.decisions[1].on && s.decisions[1].on_ms.is_finite(), "{:?}", s.decisions[1]);
	let Phase::Hold { took, reference, .. } = s.auto.phase else { panic!("{:?}", s.auto.phase) };
	assert!(took < 2.0, "took {took}");
	assert!(reference.is_finite(), "reference {reference}");
}

/// RV121 m1, no reading arrives across a 10-minute gap inside a probe (minimized window, movie: no level pass): the probe ends by
/// the stall, keeps the previous took and the previous finite reference, the next timer probe comes at the normal gap and view
/// probes still work.
#[test]
fn a_gap_inside_a_probe_keeps_the_timer_and_the_view_watch() {
	let mut s = into_timer_probe();
	let Phase::Probe { prev, .. } = s.auto.phase else { panic!("{:?}", s.auto.phase) };
	assert!(prev.1.is_finite(), "prev {prev:?}");
	// A step without a drawn frame takes the last reading; after the gap the same reading comes again = no new reading.
	let r = s.reading();
	let t = s.frame as f64 * s.dt + s.off;
	let _ = s.auto.step(t, r, 1);
	s.off += 600.0;
	let (_, d) = s.auto.step(t + 600.0, r, 1);
	let d = d.expect("the stall ends the probe");
	assert!(d.on_ms.is_nan(), "{d:?}");
	s.decisions.push(d);
	let Phase::Hold { took, reference, since, .. } = s.auto.phase else { panic!("{:?}", s.auto.phase) };
	// RV122 B1: a probe that ends without a decision takes its own active time (the gap counted only as one capped step).
	assert!(took > 0.0 && took < 2.0, "took {took}");
	assert_eq!(reference, prev.1);
	// The next probe comes at the normal gap, not 10 x the gap.
	let mut m = 0;
	while !matches!(s.auto.phase, Phase::Probe { .. }) {
		s.run(1, 1, costs(4.2, 5.5));
		m += 1;
		assert!(m < 2000);
	}
	assert!(s.frame as f64 * s.dt + s.off - since < 12.0);
	// View probes still work: the cost jumps by +50 % for a long time and a probe follows (the probe above already ended it).
	s.run(400, 1, costs(4.2, 5.5));
	let before = s.decisions.len();
	s.run(2000, 1, |m| 1.5 * if m { 4.2 } else { 5.5 });
	assert!(s.decisions[before..].iter().any(|d| d.why == Why::View), "{:?}", &s.decisions[before..]);
}
