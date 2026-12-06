//! [PC] Snow & sand: footsteps and puffs from the hero's position, once per game field. Grounded = listed ground under the hero within
//! `FEET` of his position. Walking: a print every stride (longer when he runs), left and right of his path in turn; a landing after
//! `AIR_FIELDS` or more fields in the air: two prints side by side, pressed deeper, and a big puff. A jump of more than `TELEPORT` metres
//! in one field (respawn, a cut, a savestate) starts over. Puffs: CPU particles (ballistic with drag), drawn as soft billboards.
use crate::ground_rows::GroundKind;

use super::field::Print;

/// The hero's position may be this far above (or 0.2 m below) the ground and still stand on it (m).
const FEET: f32 = 0.25;
/// Fields in the air before touching down counts as a landing.
const AIR_FIELDS: u32 = 8;
/// Larger moves in one field are a jump in place (m).
const TELEPORT: f32 = 3.0;
/// Half the distance between the feet (m).
const SIDE: f32 = 0.09;
/// What a field of walking left behind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
	Print(Print),
	/// Kick-up: where (world, on the ground), kind, how many puffs, how hard (m/s).
	Puff { at: [f32; 3], kind: GroundKind, count: u32, speed: f32, heading: f32 },
}

#[derive(Default)]
pub struct Steps {
	last: Option<[f32; 3]>,
	dist: f32,
	left: bool,
	air: u32,
	fell: bool,
	heading: f32,
}

/// The stride (m) at `speed` (m/s): a walk about 0.45 m, a run up to 0.95 m.
pub fn stride(speed: f32) -> f32 {
	(0.30 + 0.07 * speed).clamp(0.42, 0.95)
}

impl Steps {
	pub fn reset(&mut self) {
		*self = Steps::default();
	}

	/// One game field: the hero is at `hero`; `dt` = the field's seconds; `ground` = the listed ground under a point (kind, height).
	pub fn field(&mut self, hero: [f32; 3], dt: f32, ground: impl Fn([f32; 3]) -> Option<(GroundKind, f32)>, out: &mut Vec<Event>) {
		self.field_on(hero, dt, ground, crate::ground_src::dent_dz, &[], out);
	}

	/// `field` with the craters the picture shows (`Deform::crater_list`). [b96] D: a print inside one is stamped like any other: the
	/// decal is drawn again over the crater mesh, on its floor (gpu.rs `crater_decal`); the list no longer hides prints.
	pub fn field_craters(&mut self, hero: [f32; 3], dt: f32, ground: impl Fn([f32; 3]) -> Option<(GroundKind, f32)>, shown: &[crate::ground_crater::Crater], out: &mut Vec<Event>) {
		self.field_on(hero, dt, ground, crate::ground_src::dent_dz, shown, out);
	}

	/// `field` over dented ground: [b91] K m3 (review 90 A-m3: in a crater the collision dents, the hero stands up to D below the
	/// listed height, past the -0.2 m of `FEET`, so he left no print there): `dent(x, y)` = the crater dents' height change (ground_src.rs
	/// `dent_dz`), added to the listed height in the grounded test and the puffs. [b96] D: `craters` (the shown list) is kept for the
	/// callers; it no longer hides prints (they are drawn on the crater floor, gpu.rs `crater_decal`).
	pub fn field_on(&mut self, hero: [f32; 3], dt: f32, ground: impl Fn([f32; 3]) -> Option<(GroundKind, f32)>, dent: impl Fn(f32, f32) -> f32, _craters: &[crate::ground_crater::Crater], out: &mut Vec<Event>) {
		let ground = |p: [f32; 3]| ground(p).map(|(k, z)| (k, z + dent(p[0], p[1])));
		let Some(last) = self.last.replace(hero) else { return };
		let d = [hero[0] - last[0], hero[1] - last[1], hero[2] - last[2]];
		let horiz = (d[0] * d[0] + d[1] * d[1]).sqrt();
		if horiz > TELEPORT || d[2].abs() > TELEPORT {
			*self = Steps { last: Some(hero), ..Steps::default() };
			return;
		}
		if horiz > 0.01 {
			self.heading = d[1].atan2(d[0]);
		}
		let under = ground(hero).filter(|&(_, z)| hero[2] - z <= FEET && hero[2] - z >= -0.2);
		let Some((kind, gz)) = under else {
			self.air += 1;
			self.fell = d[2] < -0.01;
			return;
		};
		if !kind.prints() {
			// [b103] R56: firm ground (dirt) leaves no print and kicks no puff; standing on it ends a fall like any ground.
			(self.air, self.fell, self.dist) = (0, false, 0.0);
			return;
		}
		let (air, fell) = (std::mem::take(&mut self.air), std::mem::take(&mut self.fell));
		let (s, c) = self.heading.sin_cos();
		let foot = |side: f32| [hero[0] - s * side, hero[1] + c * side];
		if air >= AIR_FIELDS && fell {
			for side in [SIDE, -SIDE] {
				out.push(Event::Print(Print { at: foot(side), heading: self.heading, kind, strength: 1.15, left: side > 0.0 }));
			}
			out.push(Event::Puff { at: [hero[0], hero[1], gz], kind, count: 6, speed: 0.9, heading: self.heading });
			self.dist = 0.0;
			return;
		}
		let speed = horiz / dt.max(1e-3);
		let st = stride(speed);
		self.dist += horiz;
		if self.dist < st {
			return;
		}
		self.dist = if self.dist > 2.0 * st { 0.0 } else { self.dist - st };
		self.left = !self.left;
		let at = foot(if self.left { SIDE } else { -SIDE });
		out.push(Event::Print(Print { at, heading: self.heading, kind, strength: 1.0, left: self.left }));
		let count = (1.0 + speed * 0.25).min(3.0) as u32;
		out.push(Event::Puff { at: [at[0], at[1], gz], kind, count, speed: 0.25 + 0.04 * speed, heading: self.heading });
	}
}

/// The most opaque a puff gets: a light veil of dust, never a solid blob.
pub const MAX_ALPHA: f32 = 0.35;

/// One kicked-up puff.
#[derive(Clone, Copy, Debug)]
pub struct Puff {
	pub pos: [f32; 3],
	vel: [f32; 3],
	pub age: f32,
	life: f32,
	pub size: f32,
	pub kind: GroundKind,
	/// The ground's own lit colour (0..1).
	pub col: [f32; 3],
}

impl Puff {
	/// Opacity now (0 .. `MAX_ALPHA`): quick in, slow out.
	pub fn alpha(&self) -> f32 {
		let t = (self.age / self.life).clamp(0.0, 1.0);
		MAX_ALPHA * (t * 12.0).min(1.0) * (1.0 - t) * (1.0 - t)
	}
}

/// The puffs in the air.
#[derive(Default)]
pub struct Puffs {
	pub list: Vec<Puff>,
	seed: u32,
}

impl Puffs {
	fn rnd(&mut self) -> f32 {
		self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
		(self.seed >> 8) as f32 / (1u32 << 24) as f32
	}

	/// Adds the puffs of event `e` (a print adds none); at most `cap` puffs live.
	pub fn spawn(&mut self, e: &Event, cap: usize, col: [f32; 3]) {
		let Event::Puff { at, kind, count, speed, heading } = *e else { return };
		for _ in 0..count {
			if self.list.len() >= cap {
				self.list.remove(0);
			}
			let a = heading + std::f32::consts::PI + (self.rnd() - 0.5) * 2.6;
			let (sp, up) = (speed * (0.4 + 0.6 * self.rnd()), speed * (0.15 + 0.35 * self.rnd()));
			let (size, life) = match kind {
				GroundKind::Snow => (0.025 + 0.025 * self.rnd(), 0.5 + 0.4 * self.rnd()),
				GroundKind::Sand | GroundKind::Dirt => (0.020 + 0.020 * self.rnd(), 0.35 + 0.3 * self.rnd()),
			};
			let pos = [at[0] + (self.rnd() - 0.5) * 0.10, at[1] + (self.rnd() - 0.5) * 0.10, at[2] + 0.02];
			self.list.push(Puff { pos, vel: [a.cos() * sp, a.sin() * sp, up], age: 0.0, life, size, kind, col });
		}
	}

	/// Moves the puffs on by `dt` seconds: light gravity, strong drag (powder), growing; old ones go.
	pub fn step(&mut self, dt: f32) {
		let drag = (-3.5 * dt).exp();
		for p in &mut self.list {
			let g = if p.kind == GroundKind::Snow { 4.0 } else { 6.0 };
			p.vel = [p.vel[0] * drag, p.vel[1] * drag, p.vel[2] * drag - g * dt];
			p.pos = [p.pos[0] + p.vel[0] * dt, p.pos[1] + p.vel[1] * dt, p.pos[2] + p.vel[2] * dt];
			p.age += dt;
			p.size += dt * 0.06;
		}
		self.list.retain(|p| p.age < p.life);
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn flat(p: [f32; 3]) -> Option<(GroundKind, f32)> {
		(p[0] >= 0.0).then_some((GroundKind::Snow, 0.0))
	}

	fn flat_sand(p: [f32; 3]) -> Option<(GroundKind, f32)> {
		(p[0] >= 0.0).then_some((GroundKind::Sand, 0.0))
	}

	fn walk(s: &mut Steps, from: f32, to: f32, step: f32, z: f32) -> Vec<Event> {
		let mut out = Vec::new();
		let mut x = from;
		while x <= to {
			s.field([x, 0.0, z], 0.02, flat, &mut out);
			x += step;
		}
		out
	}

	fn prints(e: &[Event]) -> Vec<Print> {
		e.iter().filter_map(|e| if let Event::Print(p) = e { Some(*p) } else { None }).collect()
	}

	#[test]
	fn walking_leaves_alternating_prints_one_stride_apart() {
		let mut s = Steps::default();
		// 0.05 m a field = 2.5 m/s.
		let ev = walk(&mut s, 0.0, 10.0, 0.05, 0.0);
		let p = prints(&ev);
		let st = stride(2.5);
		assert!(p.len() >= (10.0 / st) as usize - 2 && p.len() <= (10.0 / st) as usize + 1, "{} prints for stride {st}", p.len());
		for w in p.windows(2) {
			assert!((w[1].at[0] - w[0].at[0] - st).abs() < 0.06, "one stride apart: {:?}", w);
			assert!(w[0].at[1] * w[1].at[1] < 0.0, "left, right, left");
			assert!(w[0].heading.abs() < 1e-3, "heading along +x");
		}
		assert!(ev.iter().any(|e| matches!(e, Event::Puff { .. })), "steps kick up puffs");
	}

	#[test]
	fn dirt_leaves_no_prints_and_no_puffs() {
		// [b103] R56: walking, running and landing on dirt make no event; stepping from dirt onto snow prints again.
		let dirt = |p: [f32; 3]| (p[0] < 5.0).then_some((GroundKind::Dirt, 0.0)).or(Some((GroundKind::Snow, 0.0)));
		let mut s = Steps::default();
		let mut out = Vec::new();
		s.field([0.0, 0.0, 1.0], 0.02, dirt, &mut out);
		for i in 0..5 {
			s.field([0.0, 0.0, 1.0 - 0.25 * i as f32], 0.02, dirt, &mut out);
		}
		let mut x = 0.0;
		while x < 5.0 {
			s.field([x, 0.0, 0.0], 0.02, dirt, &mut out);
			x += 0.1;
		}
		assert!(out.is_empty(), "nothing on dirt: {out:?}");
		while x < 10.0 {
			s.field([x, 0.0, 0.0], 0.02, dirt, &mut out);
			x += 0.1;
		}
		assert!(!prints(&out).is_empty(), "the snow beyond still prints");
	}

	#[test]
	fn running_has_a_longer_stride() {
		assert!(stride(8.0) > stride(2.0));
		assert_eq!(stride(0.0), 0.42);
		assert_eq!(stride(100.0), 0.95);
	}

	fn puffs(e: &[Event]) -> usize {
		e.iter().filter(|e| matches!(e, Event::Puff { .. })).count()
	}

	#[test]
	fn a_hero_in_a_dented_crater_is_grounded_and_leaves_prints_on_its_floor() {
		// [b91] K m3: the collision's crater (D 0.4 m) around x = 2.5; the hero walks through it 0.35 m under the listed height:
		// grounded. [b96] D: the prints are made inside the bowl too (drawn on the crater mesh's floor, not hidden).
		let c = crate::ground_crater::Crater::sized([2.5, 0.0, 0.0], 1.6, 0.4).unwrap();
		let dent = |x: f32, y: f32| crate::ground_crater::dz(&[c], x, y);
		let go = |dent: &dyn Fn(f32, f32) -> f32, shown: &[crate::ground_crater::Crater], z: &dyn Fn(f32) -> f32, from: f32, to: f32| {
			let mut s = Steps::default();
			let mut out = Vec::new();
			let mut x = from;
			while x <= to {
				s.field_on([x, 0.0, z(x)], 0.02, flat_sand, dent, shown, &mut out);
				x += 0.05;
			}
			out
		};
		let deep = go(&dent, &[c], &|_| -0.35, 1.8, 3.2);
		assert!(puffs(&deep) > 0 && !prints(&deep).is_empty(), "on the dented bowl: grounded, puffs and prints: {deep:?}");
		let none = go(&|_, _| 0.0, &[], &|_| -0.35, 1.8, 3.2);
		assert!(none.is_empty(), "without the dent 0.35 m under the listed height is not grounded");
		// Across the whole crater: prints before, inside and after the bowl, the same with and without the shown list.
		let across = go(&dent, &[c], &|x| dent(x, 0.0), 0.0, 5.0);
		let p = prints(&across);
		assert!(p.iter().any(|p| p.at[0] < 0.9) && p.iter().any(|p| p.at[0] > 4.1), "prints outside the crater: {p:?}");
		assert!(p.iter().any(|p| ((p.at[0] - 2.5).powi(2) + p.at[1].powi(2)).sqrt() < 1.6), "prints inside the crater: {p:?}");
		let blind = go(&dent, &[], &|x| dent(x, 0.0), 0.0, 5.0);
		assert_eq!(prints(&blind), p, "the shown list does not change the prints");
	}

	#[test]
	fn off_the_listed_ground_or_in_the_air_no_prints() {
		let mut s = Steps::default();
		assert!(prints(&walk(&mut s, -10.0, -0.1, 0.05, 0.0)).is_empty(), "not listed ground");
		let mut s = Steps::default();
		assert!(prints(&walk(&mut s, 0.0, 5.0, 0.05, 2.0)).is_empty(), "2 m above the ground");
	}

	#[test]
	fn a_landing_leaves_two_deep_prints_and_a_big_puff() {
		let mut s = Steps::default();
		let mut out = Vec::new();
		// Up for 10 fields, then down.
		for k in 0..=10 {
			s.field([1.0, 0.0, 0.2 * k as f32], 0.02, flat, &mut out);
		}
		out.clear();
		for k in (0..10).rev() {
			s.field([1.0, 0.0, 0.2 * k as f32], 0.02, flat, &mut out);
		}
		let p = prints(&out);
		assert_eq!(p.len(), 2, "{out:?}");
		assert!(p.iter().all(|p| p.strength > 1.0));
		assert!(out.iter().any(|e| matches!(e, Event::Puff { count, .. } if *count >= 6)));
	}

	#[test]
	fn a_teleport_starts_over() {
		let mut s = Steps::default();
		let mut out = Vec::new();
		s.field([0.0, 0.0, 0.0], 0.02, flat, &mut out);
		s.field([0.4, 0.0, 0.0], 0.02, flat, &mut out);
		s.field([50.0, 0.0, 0.0], 0.02, flat, &mut out);
		s.field([50.3, 0.0, 0.0], 0.02, flat, &mut out);
		assert!(prints(&out).is_empty(), "0.4 + 0.3 m is less than a stride once the jump reset the count: {out:?}");
	}

	#[test]
	fn puffs_rise_fall_fade_and_are_capped() {
		let mut p = Puffs::default();
		p.spawn(&Event::Puff { at: [0.0, 0.0, 0.0], kind: GroundKind::Snow, count: 20, speed: 1.0, heading: 0.0 }, 8, [1.0; 3]);
		assert_eq!(p.list.len(), 8, "capped");
		p.step(0.02);
		assert!(p.list.iter().all(|q| q.pos[2] > 0.0 && q.alpha() > 0.0), "up first");
		for _ in 0..40 {
			p.step(0.05);
		}
		assert!(p.list.is_empty(), "gone after their life");
		p.spawn(&Event::Print(Print { at: [0.0; 2], heading: 0.0, kind: GroundKind::Sand, strength: 1.0, left: true }), 8, [1.0; 3]);
		assert!(p.list.is_empty(), "a print adds no puff");
	}
}
