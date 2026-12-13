//! [b126 Q5c] Shots do not bend plants (rac-rs#132: Umbris turret bullets): a drawn moby that jumped more than `FAST_STEP` (m)
//! since the previous distinct field (no same-class moby that near before it) is a projectile or a spawn, not a walker, and its
//! touch is dropped. A walker moves ~0.1 m a field, a turret bullet 0.5 m or more.
use std::collections::HashMap;

/// Largest step (m) per field a walking moby makes (a 18 m/s run at 60 fields a second).
const FAST_STEP: f32 = 0.3;

type Obj = (u32, [f32; 3], f32);

#[derive(Default)]
pub(super) struct ShotFilter {
	/// The mobys of the previous distinct field and of this one (a redraw of the same field repeats it).
	prev: Vec<Obj>,
	cur: Vec<Obj>,
	/// `cur` flags: true = a shot, dropped.
	shot: Vec<bool>,
}

impl ShotFilter {
	/// Takes the field's mobys; returns those that are not shots.
	pub(super) fn filter(&mut self, mobys: impl Iterator<Item = Obj>) -> Vec<Obj> {
		let now: Vec<Obj> = mobys.collect();
		if now != self.cur {
			self.prev = std::mem::take(&mut self.cur);
			let mut by_class: HashMap<u32, Vec<[f32; 3]>> = HashMap::new();
			for o in &self.prev {
				by_class.entry(o.0).or_default().push(o.1);
			}
			self.shot = now
				.iter()
				.map(|o| match by_class.get(&o.0) {
					Some(ps) => !ps.iter().any(|p| (p[0] - o.1[0]).powi(2) + (p[1] - o.1[1]).powi(2) + (p[2] - o.1[2]).powi(2) <= FAST_STEP * FAST_STEP),
					None => true,
				})
				.collect();
			self.cur = now;
		}
		self.cur.iter().zip(&self.shot).filter(|(_, s)| !**s).map(|(o, _)| *o).collect()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn walker_stays_shot_dropped() {
		let mut f = ShotFilter::default();
		let walker = |x: f32| (5, [x, 0.0, 0.0], 1.0);
		let bullet = |x: f32| (9, [x, 3.0, 0.0], 1.0);
		// First sight of anything is a spawn: dropped.
		assert!(f.filter([walker(0.0), bullet(0.0)].into_iter()).is_empty());
		// Next field: the walker moved 0.1, the bullet 0.8.
		let r = f.filter([walker(0.1), bullet(0.8)].into_iter());
		assert_eq!(r, vec![walker(0.1)]);
		// A redraw of the same field repeats the answer (the bullet stays dropped).
		assert_eq!(f.filter([walker(0.1), bullet(0.8)].into_iter()), vec![walker(0.1)]);
	}
}
