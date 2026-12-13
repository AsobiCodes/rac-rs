//! [PC] Snow & sand, build 88 (b88\D\DESIGN.md sections 2-3), the CPU side of the deformation field per game field: the walkers'
//! carve stamps (the hero's feet and body trench land at once, [b103] R44: the old 2-field delay left the legs in uncarved snow and the
//! flat layer top cut the feet off; the trench floor is now full depth over the feet; while the pack reports a wider body (the R&C2
//! Shield Charger bubble, `ground_feed::hero_r`) the trench is that wide with a pushed-up lip; the pack's walkers from `ground_feed`
//! Facts), the pack's one-shot stamps, the tile pool (tiles.rs) and the decay owed to the GPU. prepare.rs hands the result to tiles_gpu.rs once per frame.
use super::surface::Surface;
use super::tiles::{self, Pool};
use super::GroundFx;
use crate::ground_crater::Crater;
use crate::ground_feed::Stamp;
use crate::ground_rows::GroundKind;

/// Fields a hero mark waits before it lands ([b103] R44: 0, was 2 = the cut-off feet).
pub const DELAY: u8 = 0;
/// Foot ellipse half axes (m): along the heading, across.
pub const FOOT: [f32; 2] = [0.15, 0.09];
/// Body trench half width (m) = the capsule's radius, and the depth of the soft wall (m). [b103] R44: [0.36, 0.2] (was [0.3, 0.18]:
/// full carve only within 0.12 m of the path, the feet ~0.1-0.15 m off it stood half in the wall).
pub const BODY: [f32; 2] = [0.50, 0.34];
/// [b137] N: the packed floor of the hero's trench (share of the snow carved: a footstep dent goes to 1.0, 2 cm deeper) and the lip.
pub const PACK: f32 = 0.80;
/// [b103] R51: a wider body (the pack's `hero_r`, m) carves this much more than its radius at the ground, with a lip this wide.
pub const WIDE: [f32; 2] = [0.15, 0.3];
/// Above this height over the ground (m) the hero carves nothing (a jump).
pub const AIR: f32 = 0.35;

/// `RAC_GROUND_TEST_CRATER=x,y,z,R`: one visual crater for the find-out pictures (dev; read once).
pub fn test_crater() -> Option<Crater> {
	static C: std::sync::OnceLock<Option<Crater>> = std::sync::OnceLock::new();
	*C.get_or_init(|| {
		let v: Vec<f32> = std::env::var("RAC_GROUND_TEST_CRATER").ok()?.split(',').filter_map(|s| s.trim().parse().ok()).collect();
		let &[x, y, z, r] = v.as_slice() else { return None };
		Crater::sized([x, y, z], r, crate::ground_crater::SLOPE_K * r)
	})
}

/// The hero's body trench between `from` and `to` (xy), as a stamp at ground height `z`: a capsule from `from` to `to` of radius
/// BODY[0] (tiles.wgsl `fs_stamp`), so the field by field marks join into one smooth trench along the path (D2g: the old ellipses
/// left the carve 0.83 at their middles and 0.5 at their joins = the terrace bands and the rim teeth).
pub fn trench(from: [f32; 2], to: [f32; 2], z: f32) -> Stamp {
	trench_r(from, to, z, 0.0)
}

/// [b103] R51: `trench` for a body of radius `r` (m, 0 = the hero alone): wider than BODY[0] it carves `r + WIDE[0]` with a pushed-up
/// lip of WIDE[1] (A channel) beside it (the Shield Charger bubble ploughing the snow).
pub fn trench_r(from: [f32; 2], to: [f32; 2], z: f32, r: f32) -> Stamp {
	let wide = r.is_finite() && r + WIDE[0] > BODY[0];
	let (w, rim_w, lip) = if wide { ((r + WIDE[0]).min(3.0), WIDE[1], 0.9) } else { (BODY[0], 0.26, 1.0) };
	let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
	let mv = (dx * dx + dy * dy).sqrt().min(1.0);
	let heading = if mv > 1e-4 { dy.atan2(dx) } else { 0.0 };
	let at = [(from[0] + to[0]) * 0.5, (from[1] + to[1]) * 0.5, z];
	Stamp { at, half: [mv * 0.5 + w, w], heading, soft: BODY[1], rim_w, value: [PACK, 0.0, 1.0, lip], bowl: 0.0 }
}

/// One foot's carve at `at` (xy) facing `heading`.
pub fn foot(at: [f32; 2], heading: f32, z: f32) -> Stamp {
	Stamp { at: [at[0], at[1], z], half: FOOT, heading, soft: 0.04, rim_w: 0.1, value: [1.0, 0.0, 0.0, 0.6], bowl: 0.0 }
}

/// A pack walker's stride (enemies): a capsule over its move this field, its own radius wide (joins as `trench`). [b103] R44: full
/// carve over a floor at least BODY[0] wide (was 0.8 over 0.15 m: the same cut feet as the hero's).
pub fn walker(at: [f32; 3], vel: [f32; 3], r: f32) -> Stamp {
	let mv = (vel[0] * vel[0] + vel[1] * vel[1]).sqrt().min(1.0);
	let heading = if mv > 1e-4 { vel[1].atan2(vel[0]) } else { 0.0 };
	let w = (r * 0.6).clamp(0.30, 1.2);
	Stamp { at, half: [mv * 0.5 + w, w], heading, soft: 0.15, rim_w: 0.18, value: [PACK, 0.0, 1.0, 0.8], bowl: 0.0 }
}

impl GroundFx {
	/// One step of `dt` game seconds; `prints` = the hero's foot prints of this field (steps.rs). Off, prints-only depth or no snow:
	/// the pool stays as it is (Off resets the whole state in `fields`).
	pub(super) fn deform(&mut self, surf: &Surface, hero: Option<[f32; 3]>, dt: f32, prints: &[super::field::Print]) {
		let tune = crate::ground_tune::get();
		let mut stamps = std::mem::take(&mut self.feed_stamps);
		stamps.clear();
		let (facts, _) = crate::ground_feed::take(&mut stamps);
		self.facts = facts;
		if !self.has_snow || tune.snow_depth_m() <= 0.0 {
			self.hero = hero.or(self.hero);
			self.feed_stamps = stamps;
			return;
		}
		// The hero's marks: queued now, land DELAY fields later (0 = this field).
		for p in self.pending.iter_mut() {
			p.0 = p.0.saturating_sub(1);
		}
		if let Some(h) = hero {
			if let Some((GroundKind::Snow, z)) = surf.under(h) {
				if h[2] - z < AIR {
					for p in prints.iter().filter(|p| p.kind == GroundKind::Snow) {
						self.pending.push((DELAY, foot(p.at, p.heading, z)));
					}
					let from = self.hero.map_or([h[0], h[1]], |o| [o[0], o[1]]);
					self.pending.push((DELAY, trench_r(from, [h[0], h[1]], z, crate::ground_feed::hero_r())));
				}
			}
		}
		let due = self.pending.iter().filter(|p| p.0 == 0).count();
		stamps.extend(self.pending.iter().filter(|p| p.0 == 0).map(|p| p.1));
		if due > 0 {
			self.pending.retain(|p| p.0 > 0);
		}
		if tune.walkers {
			for w in &self.facts.walkers {
				if matches!(surf.under(w.at), Some((GroundKind::Snow, z)) if w.at[2] - z < AIR) {
					stamps.push(walker(w.at, w.vel, w.r));
				}
			}
		}
		let anchor = hero.or(self.hero).unwrap_or([0.0; 3]);
		let level = crate::snow_option::level();
		let pool = self.pool.get_or_insert_with(|| Pool::new(level));
		let mut out = Vec::new();
		for s in &stamps {
			out.clear();
			let before = pool.fresh.len();
			tiles::place(pool, s, [anchor[0], anchor[1]], &mut out);
			// A layer handed to a new cell: the marks queued for its old cell are void.
			for &slot in &pool.fresh[before..] {
				self.placed.retain(|q| q.0 != slot);
			}
			self.placed.extend(out.iter().copied());
		}
		if self.placed.len() > 4096 {
			let cut = self.placed.len() - 4096;
			self.placed.drain(..cut);
		}
		let melt = if tune.snow_melt { tune.melt_refill_s } else { tune.snow_refill_s } as f32;
		let refill = tune.snow_refill_s as f32;
		self.decay_acc += dt;
		while self.decay_acc >= tiles::DECAY_STEP {
			self.decay_acc -= tiles::DECAY_STEP;
			let u = self.decay.step(tiles::DECAY_STEP, [refill, melt, 2.0 * refill, refill]);
			let d = self.decay_due.get_or_insert([0; 4]);
			for k in 0..4 {
				d[k] = d[k].saturating_add(u[k]);
			}
		}
		self.hero = hero.or(self.hero);
		self.feed_stamps = stamps;
	}

	/// The craters to show this frame: the pack's (ground_src.rs publishes them), or the env test crater only while there are none
	/// (D2f: never both, so a published test crater is not drawn twice).
	pub(in crate::viewer) fn crater_list(&self) -> Vec<Crater> {
		let mut v = if self.facts.craters.is_empty() { test_crater().into_iter().collect() } else { self.facts.craters.clone() };
		v.truncate(crate::ground_crater::MAX_VISUAL);
		v
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_trench_runs_along_the_move_and_a_still_hero_makes_a_round_one() {
		let t = trench([0.0, 0.0], [0.0, 0.4], 1.0);
		assert!((t.heading - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
		assert!((t.half[0] - (0.2 + BODY[0])).abs() < 1e-5 && t.half[1] == BODY[0]);
		assert_eq!(t.at, [0.0, 0.2, 1.0]);
		let s = trench([1.0, 1.0], [1.0, 1.0], 0.0);
		assert_eq!(s.half, [BODY[0], BODY[0]]);
	}

	/// Two field marks laid end to end carve the same along the path: no scallops at the join (D2g's terrace bands / rim teeth).
	#[test]
	fn consecutive_trench_marks_join_without_scallops() {
		let mut p = super::super::tiles::Pool::new(3);
		let mut out = Vec::new();
		let (a, b, c) = ([2.0, 4.0], [2.13, 4.0], [2.26, 4.0]);
		for s in [trench(a, b, 0.0), trench(b, c, 0.0)] {
			super::super::tiles::place(&mut p, &s, [2.0, 4.0], &mut out);
		}
		let at = |x: f32, y: f32| out.iter().map(|(_, i)| super::super::tiles::mark(i, x, y)[0]).fold(0.0f32, f32::max);
		for off in [0.0, 0.15, 0.22, 0.27] {
			let v: Vec<f32> = (0..=13).map(|k| at(2.0 + 0.02 * k as f32, 4.0 + off)).collect();
			let (lo, hi) = v.iter().fold((f32::MAX, 0.0f32), |(l, h), &x| (l.min(x), h.max(x)));
			assert!(hi - lo < 1e-4, "at {off} m off the path the carve stays flat along it: {v:?}");
		}
	}

	#[test]
	fn the_hero_carves_at_once_and_only_on_snow() {
		let _lock = crate::ground_feed::test_lock();
		crate::ground_feed::clear();
		crate::snow_option::set(3);
		let rows = [crate::ground_rows::row(1, GroundKind::Snow)];
		let p = vec![[-10.0, -10.0, 0.0], [10.0, -10.0, 0.0], [10.0, 10.0, 0.0], [-10.0, 10.0, 0.0]];
		let mut s = Surface::build(&rows, &p, [(Some(1), [0, 1, 2]), (Some(1), [0, 2, 3])].into_iter());
		s.id = 9;
		let mut g = GroundFx { has_snow: true, ..GroundFx::default() };
		g.deform(&s, Some([0.0, 0.0, 0.0]), 1.0 / 60.0, &[]);
		assert!(!g.placed.is_empty() && g.pending.is_empty(), "R44: landed in the same field, nothing queued");
		let mut air = GroundFx { has_snow: true, ..GroundFx::default() };
		for _ in 0..4 {
			air.deform(&s, Some([0.0, 0.0, 2.0]), 1.0 / 60.0, &[]);
		}
		assert!(air.placed.is_empty(), "a jump carves nothing");
	}

	/// R44: the feet (about 0.1-0.15 m beside the path) stand on the full-depth floor; R51: a wider body carves its own width + a lip.
	#[test]
	fn the_trench_floor_holds_the_feet_and_a_bubble_ploughs_wide() {
		let t = trench([0.0, 0.0], [0.0, 0.1], 0.0);
		assert_eq!(t.value[0], PACK);
		assert!(t.half[1] - t.soft >= 0.15, "full carve 0.15 m off the path: {t:?}");
		assert_eq!(trench_r([0.0; 2], [0.0, 0.1], 0.0, 0.1), t, "a radius under the body's keeps the hero's trench");
		let b = trench_r([0.0; 2], [0.0, 0.1], 0.0, 1.2);
		assert!((b.half[1] - (1.2 + WIDE[0])).abs() < 1e-5 && b.rim_w == WIDE[1] && b.rim_w > t.rim_w && b.value[3] >= 0.9); // [b137 N] the hero lip is 1.0 now
		assert_eq!(trench_r([0.0; 2], [0.0; 2], 0.0, 50.0).half[1], 3.0, "capped");
		assert_eq!(trench_r([0.0; 2], [0.0; 2], 0.0, f32::NAN), trench([0.0; 2], [0.0; 2], 0.0));
		let w = walker([0.0; 3], [0.05, 0.0, 0.0], 0.2);
		assert!(w.value[0] == PACK && w.half[1] - w.soft >= 0.14, "an enemy's feet stand on the floor as the hero's: {w:?}");
	}
}
