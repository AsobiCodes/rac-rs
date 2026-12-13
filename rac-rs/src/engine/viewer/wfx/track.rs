//! [PC] Weapon effects (b126 B0): births and deaths of the sources the rows follow (pool sprites by slot, pack points by tag and id).
//! Decided only when the field counter moves (`PoolFx::frames` / the feed's counter), so the frame smoothing's in-between frames never
//! spawn a muzzle flash or an impact twice. A counter that goes back more than `MAX_BACK` or forward more than `MAX_FORWARD` is a swapped
//! world (respawn, savestate load): everything is forgotten and no event is made (as firefx_gametime.rs).

use std::collections::HashMap;

const MAX_BACK: u32 = 8;
const MAX_FORWARD: u32 = 90;
/// Places kept per source (one per field, newest first): the trails' points.
pub(crate) const HIST: usize = 8;

/// A source as seen this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Obs {
	pub key: u64,
	pub row: u16,
	pub pos: [f32; 3],
	pub rgb: [f32; 4],
	pub to: Option<[f32; 3]>,
	pub normal: Option<[f32; 3]>,
}

/// What the tracker keeps of a source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Seen {
	pub last: Obs,
	/// m/s, from the last two fields.
	pub vel: [f32; 3],
	/// The source's places of the last fields, newest first (`n` valid).
	pub hist: [[f32; 3]; HIST],
	pub n: u8,
}

impl Seen {
	pub(crate) fn hist(&self) -> &[[f32; 3]] {
		&self.hist[..self.n as usize]
	}
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Event {
	/// Appeared this field.
	Birth(Seen),
	/// Gone this field: its last place and motion.
	Death(Seen),
}

#[derive(Default)]
pub(crate) struct Tracker {
	seen: HashMap<u64, Seen>,
	frames: Option<u32>,
	/// Scratch: the keys seen this field.
	now: Vec<u64>,
}

impl Tracker {
	pub(crate) fn forget(&mut self) {
		self.seen.clear();
		self.frames = None;
	}

	pub(crate) fn get(&self, key: u64) -> Option<&Seen> {
		self.seen.get(&key)
	}

	/// This frame's sources at field counter `frames` (`dt` = one field's seconds). Events go to `out` only on a new field.
	pub(crate) fn field(&mut self, frames: u32, obs: &[Obs], dt: f32, out: &mut Vec<Event>) {
		let steps = match self.frames {
			Some(f) if f == frames => return,
			Some(f) if frames < f && f - frames <= MAX_BACK => return,
			Some(f) if frames > f && frames - f <= MAX_FORWARD => frames - f,
			_ => {
				// First field, or a swapped world: start over with no events.
				self.seen.clear();
				self.frames = Some(frames);
				for o in obs {
					self.seen.insert(o.key, fresh(*o));
				}
				return;
			}
		};
		self.frames = Some(frames);
		let span = (steps as f32 * dt).max(1e-4);
		self.now.clear();
		for o in obs {
			self.now.push(o.key);
			match self.seen.get_mut(&o.key) {
				Some(s) if s.last.row == o.row => {
					s.vel = std::array::from_fn(|k| (o.pos[k] - s.last.pos[k]) / span);
					s.hist.copy_within(0..HIST - 1, 1);
					s.hist[0] = o.pos;
					s.n = (s.n + 1).min(HIST as u8);
					s.last = *o;
				}
				Some(s) => {
					// The slot went to another source within one field: the old one died, a new one was born.
					out.push(Event::Death(*s));
					*s = fresh(*o);
					out.push(Event::Birth(*s));
				}
				None => {
					let s = fresh(*o);
					self.seen.insert(o.key, s);
					out.push(Event::Birth(s));
				}
			}
		}
		self.now.sort_unstable();
		let now = &self.now;
		self.seen.retain(|k, s| {
			let keep = now.binary_search(k).is_ok();
			if !keep {
				out.push(Event::Death(*s));
			}
			keep
		});
	}
}

fn fresh(o: Obs) -> Seen {
	let mut hist = [[0.0; 3]; HIST];
	hist[0] = o.pos;
	Seen { last: o, vel: [0.0; 3], hist, n: 1 }
}

#[cfg(test)]
mod tests {
	use super::*;

	fn o(key: u64, x: f32) -> Obs {
		Obs { key, row: 0, pos: [x, 0.0, 0.0], rgb: [1.0; 4], to: None, normal: None }
	}

	fn births(ev: &[Event]) -> usize {
		ev.iter().filter(|e| matches!(e, Event::Birth(_))).count()
	}

	#[test]
	fn a_birth_is_made_once() {
		let (mut t, mut ev) = (Tracker::default(), Vec::new());
		t.field(10, &[], 0.02, &mut ev);
		t.field(11, &[o(1, 0.0)], 0.02, &mut ev);
		assert_eq!(births(&ev), 1);
		ev.clear();
		t.field(12, &[o(1, 1.0)], 0.02, &mut ev);
		assert!(ev.is_empty());
	}

	#[test]
	fn a_death_is_at_the_last_place_with_the_last_speed() {
		let (mut t, mut ev) = (Tracker::default(), Vec::new());
		t.field(10, &[o(1, 0.0)], 0.02, &mut ev);
		t.field(11, &[o(1, 1.0)], 0.02, &mut ev);
		t.field(12, &[], 0.02, &mut ev);
		let Some(Event::Death(s)) = ev.last() else { panic!("no death: {ev:?}") };
		assert_eq!(s.last.pos[0], 1.0);
		assert!((s.vel[0] - 50.0).abs() < 1e-3);
		assert_eq!(s.hist(), &[[1.0, 0.0, 0.0], [0.0, 0.0, 0.0]]);
	}

	#[test]
	fn smoothing_frames_and_swapped_worlds_make_no_events() {
		let (mut t, mut ev) = (Tracker::default(), Vec::new());
		t.field(10, &[o(1, 0.0)], 0.02, &mut ev);
		t.field(10, &[], 0.02, &mut ev);
		t.field(9, &[o(2, 0.0)], 0.02, &mut ev);
		assert!(ev.is_empty(), "the same field again or the interpolated older one: {ev:?}");
		t.field(500, &[o(3, 0.0)], 0.02, &mut ev);
		assert!(ev.is_empty(), "a jump forward is a swapped world");
		t.field(2, &[o(4, 0.0)], 0.02, &mut ev);
		assert!(ev.is_empty(), "a respawn (counter back) too");
		assert!(t.get(4).is_some() && t.get(3).is_none());
	}

	#[test]
	fn a_reused_slot_dies_and_is_born() {
		let (mut t, mut ev) = (Tracker::default(), Vec::new());
		t.field(10, &[o(1, 0.0)], 0.02, &mut ev);
		t.field(11, &[Obs { row: 3, ..o(1, 5.0) }], 0.02, &mut ev);
		assert!(matches!(ev[..], [Event::Death(_), Event::Birth(_)]));
	}
}
