//! [PC] Weapon effects (b126 B0): the parts of a look as GPU cards (`Card`, 128 bytes = the WGSL `Card`, one instanced draw). A card
//! carries everything the vertex shader needs to place it at any time of its life in closed form (wfx.wgsl `motion`): birth place and
//! time, start speed, gravity, drag, a floor, size and colour ramps, its atlas cells. The CPU writes a card once when it is made; `pos_at`
//! is the CPU twin of the shader's formula (sorting, the budget, the tests).

use super::rows::{Class, Kind, Part};

/// Card kinds (`Card::b[3]` = kind + 16 x class).
pub(crate) const K_SPRITE: u32 = 0;
pub(crate) const K_SPARK: u32 = 1;
pub(crate) const K_SEG: u32 = 2;
pub(crate) const K_FLASH: u32 = 3;
pub(crate) const K_DECAL: u32 = 4;
/// No floor (`Card::g[1]`).
pub(crate) const NO_FLOOR: f32 = -1.0e9;

/// One card. `p0`: birth place + birth time (kit seconds); `v0`: start speed (m/s) + life (s; 0 = drawn this frame only, no ramp);
/// `m`: gravity (m/s^2 down), drag (1/s), size at birth, size at the end (m); `c0` / `c1`: colour at birth / end (straight alpha);
/// `b`: segment end / decal normal + (kind + 16 x class); `f`: atlas layer, first cell, frames, fps (0 = over the life; a segment: scroll);
/// `g`: stretch (s), floor height, glow share, flags (1 = additive, + 2 x the atlas grid).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Card {
	pub p0: [f32; 4],
	pub v0: [f32; 4],
	pub m: [f32; 4],
	pub c0: [f32; 4],
	pub c1: [f32; 4],
	pub b: [f32; 4],
	pub f: [f32; 4],
	pub g: [f32; 4],
}

impl Card {
	pub(crate) fn kind(&self) -> u32 {
		self.b[3] as u32 % 16
	}

	pub(crate) fn class(&self) -> u32 {
		self.b[3] as u32 / 16
	}

	pub(crate) fn life(&self) -> f32 {
		self.v0[3]
	}

	/// Alive at kit time `t` (a one-frame card always).
	pub(crate) fn alive(&self, t: f32) -> bool {
		self.life() <= 0.0 || t < self.p0[3] + self.life()
	}

	/// The size at time `t` (the ramp over the life).
	pub(crate) fn size_at(&self, t: f32) -> f32 {
		let a = if self.life() > 0.0 { ((t - self.p0[3]) / self.life()).clamp(0.0, 1.0) } else { 0.0 };
		self.m[2] + (self.m[3] - self.m[2]) * a
	}
}

/// A short light a part made (`Kind::Light` / `Kind::LineLight`, lamp.rs `make`), in kit time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Light {
	/// The place (a segment light: its centre).
	pub pos: [f32; 3],
	/// [b133 WL] Half the segment (the light runs pos - seg ..= pos + seg); zero = a point light.
	pub seg: [f32; 3],
	pub rgb: [f32; 3],
	pub reach: f32,
	pub born: f32,
	/// 0 = this frame only.
	pub life: f32,
	/// [b133 WL] Flicker and flash shape (lamp.rs `strength`; default: steady, a straight fade).
	pub shape: super::lamp::Shape,
}

impl Light {
	/// The light's strength at `t` (a linear fade over the life), 0 when gone.
	pub(crate) fn fade(&self, t: f32) -> f32 {
		if self.life <= 0.0 {
			return 1.0;
		}
		(1.0 - (t - self.born) / self.life).clamp(0.0, 1.0)
	}
}

/// Where a part is made: the source's place, motion (m/s), its far end (beams), surface normal (decals), colour, and its last places.
pub(crate) struct At<'a> {
	pub pos: [f32; 3],
	pub vel: [f32; 3],
	pub to: Option<[f32; 3]>,
	pub normal: Option<[f32; 3]>,
	pub rgb: [f32; 4],
	/// Newest first, the newest being the last field's place (`track::Seen::hist`).
	pub hist: &'a [[f32; 3]],
}

/// A number in 0..1 from a seed and an index (stable: the same burst every run).
pub(crate) fn hash(seed: u32, i: u32) -> f32 {
	let mut x = seed.wrapping_mul(0x9e37_79b9) ^ i.wrapping_mul(0x85eb_ca6b).rotate_left(13);
	x ^= x >> 16;
	x = x.wrapping_mul(0x7feb_352d);
	x ^= x >> 15;
	x = x.wrapping_mul(0x846c_a68b);
	x ^= x >> 16;
	(x >> 8) as f32 / (1u32 << 24) as f32
}

/// The particle count of a burst at quality `q` (1 Low, 2 Medium, 3 High): x0.25 / x0.5 / x1, at least one.
pub(crate) fn count_at(count: u16, q: u8) -> usize {
	if count == 0 {
		return 0;
	}
	((count as f32 * super::budget::scale(q)).round() as usize).max(1)
}

fn norm(v: [f32; 3]) -> Option<[f32; 3]> {
	let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
	(l > 1e-5).then(|| [v[0] / l, v[1] / l, v[2] / l])
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
	[a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// A direction inside the cone of half-angle `cone` about unit `axis` (uniform over the cap), from two numbers in 0..1.
pub(crate) fn in_cone(axis: [f32; 3], cone: f32, r1: f32, r2: f32) -> [f32; 3] {
	let cz = 1.0 - r1 * (1.0 - cone.clamp(0.0, std::f32::consts::PI).cos());
	let sz = (1.0 - cz * cz).max(0.0).sqrt();
	let phi = r2 * std::f32::consts::TAU;
	let t1 = norm(cross(axis, if axis[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] })).unwrap_or([1.0, 0.0, 0.0]);
	let t2 = cross(axis, t1);
	std::array::from_fn(|k| axis[k] * cz + (t1[k] * phi.cos() + t2[k] * phi.sin()) * sz)
}

fn flags(part: &Part) -> f32 {
	(part.additive as u32 + 2 * part.cell.grid.max(1) as u32) as f32
}

/// The card of a part at `pos` with no motion (sprites, flashes, decals, segments); `kind` a `K_*`, `fps` its frame rate.
fn base(part: &Part, kind: u32, pos: [f32; 3], born: f32, rgb: [f32; 4], fps: f32) -> Card {
	let tint = |c: [f32; 4]| if part.tinted { [c[0] * rgb[0], c[1] * rgb[1], c[2] * rgb[2], c[3] * rgb[3]] } else { c };
	let life = if part.when == super::rows::When::Live { 0.0 } else { part.life.max(1e-3) };
	Card {
		p0: [pos[0], pos[1], pos[2], born],
		v0: [0.0, 0.0, 0.0, life],
		m: [0.0, 0.0, part.size[0], part.size[1]],
		c0: tint(part.colour[0]),
		c1: tint(part.colour[1]),
		b: [0.0, 0.0, 0.0, (kind + 16 * part.class as u32) as f32],
		f: [part.cell.layer as f32, part.cell.first as f32, part.cell.frames.max(1) as f32, fps],
		g: [0.0, NO_FLOOR, part.glow, flags(part)],
	}
}

/// A burst's particles: `count_at` cards with seeded speeds inside the cone about `dir` (none = up), into `out`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn burst(part: &Part, at: &At<'_>, dir: [f32; 3], seed: u32, q: u8, born: f32, out: &mut Vec<Card>) {
	let Kind::Burst { count, speed, cone, gravity, drag, stretch, floor } = part.kind else { return };
	let axis = norm(dir).unwrap_or([0.0, 0.0, 1.0]);
	let kind = if stretch > 0.0 { K_SPARK } else { K_SPRITE };
	for i in 0..count_at(count, q) as u32 {
		let (r1, r2, r3, r4) = (hash(seed, 4 * i), hash(seed, 4 * i + 1), hash(seed, 4 * i + 2), hash(seed, 4 * i + 3));
		let d = in_cone(axis, cone, r1, r2);
		let s = speed[0] + (speed[1] - speed[0]) * r3;
		let mut c = base(part, kind, at.pos, born, at.rgb, 0.0);
		c.v0 = [d[0] * s, d[1] * s, d[2] * s, part.life.max(1e-3) * (0.75 + 0.25 * r4)];
		c.m[0] = gravity;
		c.m[1] = drag;
		c.g[0] = stretch;
		c.g[1] = if floor >= 0.0 { at.pos[2] - floor } else { NO_FLOOR };
		out.push(c);
	}
}

/// A segment card from `a` to `b` (trails, beams), its colour scaled by `fade`.
fn segment(part: &Part, a: [f32; 3], b: [f32; 3], born: f32, rgb: [f32; 4], fps: f32, fade: f32) -> Card {
	let mut c = base(part, K_SEG, a, born, rgb, fps);
	c.b[0..3].copy_from_slice(&b);
	c.c0[3] *= fade;
	c.c1[3] *= fade;
	c
}

/// Makes one part of a look at `at`: cards into `out`, a light into `lights`. `born` = kit time, `q` = the particle quality, `seed`
/// = the source's (stable per source and field). Birth parts go forward along the motion, Death parts back off the hit.
pub(crate) fn emit(part: &Part, at: &At<'_>, born: f32, q: u8, seed: u32, out: &mut Vec<Card>, lights: &mut Vec<Light>) {
	match part.kind {
		Kind::Sprite { fps } => out.push(base(part, K_SPRITE, at.pos, born, at.rgb, fps)),
		Kind::Flash => out.push(base(part, K_FLASH, at.pos, born, at.rgb, 0.0)),
		Kind::Decal => {
			let mut c = base(part, K_DECAL, at.pos, born, at.rgb, 0.0);
			c.b[0..3].copy_from_slice(&norm(at.normal.unwrap_or([0.0, 0.0, 1.0])).unwrap_or([0.0, 0.0, 1.0]));
			out.push(c);
		}
		Kind::Burst { .. } => {
			let dir = if part.when == super::rows::When::Death { at.vel.map(|v| -v) } else { at.vel };
			burst(part, at, dir, seed, q, born, out);
		}
		Kind::Trail { points } => {
			let n = (points as usize).min(at.hist.len());
			let mut head = at.pos;
			for (k, &p) in at.hist.iter().take(n).enumerate() {
				let fade = 1.0 - k as f32 / n.max(1) as f32;
				if head != p {
					out.push(segment(part, head, p, born, at.rgb, 0.0, fade));
				}
				head = p;
			}
		}
		Kind::Beam { scroll } => {
			if let Some(to) = at.to {
				out.push(segment(part, at.pos, to, born, at.rgb, scroll, 1.0));
			}
		}
		// [b133 WL] a point, or a segment along a beam / trail (lamp.rs).
		Kind::Light { .. } | Kind::LineLight { .. } => lights.extend(super::lamp::make(part, at, born, seed)),
	}
}

/// The CPU twin of wfx.wgsl `motion`: the card's place at kit time `t` (None = not born yet or dead).
pub(crate) fn pos_at(c: &Card, t: f32) -> Option<[f32; 3]> {
	let age = t - c.p0[3];
	if c.life() > 0.0 && (age < 0.0 || age >= c.life()) {
		return None;
	}
	let age = age.max(0.0);
	let d = c.m[1];
	let k = if d > 1e-4 { (1.0 - (-d * age).exp()) / d } else { age };
	let mut p: [f32; 3] = std::array::from_fn(|i| c.p0[i] + c.v0[i] * k);
	p[2] -= 0.5 * c.m[0] * age * age;
	p[2] = p[2].max(c.g[1]);
	Some(p)
}

/// The budget class of a card (`Class` order).
#[allow(dead_code)] // build 127
pub(crate) fn class_of(c: &Card) -> Class {
	match c.class() {
		0 => Class::Debris,
		1 => Class::Smoke,
		2 => Class::Spark,
		3 => Class::Trail,
		4 => Class::Sprite,
		_ => Class::Flash,
	}
}

#[cfg(test)]
mod tests {
	use super::super::rows::{Cell, When};
	use super::*;

	pub(crate) fn sparks(count: u16, floor: f32) -> Part {
		Part {
			when: When::Death,
			kind: Kind::Burst { count, speed: [4.0, 8.0], cone: 0.5, gravity: 9.8, drag: 2.0, stretch: 0.02, floor },
			class: Class::Spark,
			cell: Cell { layer: 0, first: 1, frames: 1, grid: 4 },
			colour: [[1.0, 0.8, 0.4, 1.0], [1.0, 0.2, 0.0, 0.0]],
			tinted: false,
			size: [0.05, 0.02],
			life: 0.5,
			additive: true,
			glow: 0.5,
		}
	}

	fn at() -> At<'static> {
		At { pos: [1.0, 2.0, 3.0], vel: [10.0, 0.0, 0.0], to: None, normal: None, rgb: [1.0; 4], hist: &[] }
	}

	#[test]
	fn card_is_128_bytes() {
		assert_eq!(std::mem::size_of::<Card>(), 128);
	}

	#[test]
	fn burst_counts_follow_the_quality() {
		let p = sparks(40, -1.0);
		for (q, n) in [(1, 10), (2, 20), (3, 40)] {
			let mut out = Vec::new();
			emit(&p, &at(), 0.0, q, 7, &mut out, &mut Vec::new());
			assert_eq!(out.len(), n, "quality {q}");
		}
		assert_eq!(count_at(1, 1), 1, "never zero");
	}

	#[test]
	fn burst_directions_stay_in_the_cone() {
		let p = sparks(64, -1.0);
		let mut out = Vec::new();
		emit(&p, &at(), 0.0, 3, 99, &mut out, &mut Vec::new());
		for c in &out {
			let s = (c.v0[0].powi(2) + c.v0[1].powi(2) + c.v0[2].powi(2)).sqrt();
			assert!((4.0 - 1e-3..=8.0 + 1e-3).contains(&s), "speed {s}");
			// A death burst goes back off the hit: against +x.
			let cosang = -c.v0[0] / s;
			assert!(cosang >= 0.5f32.cos() - 1e-4, "outside the cone: {cosang}");
			assert_eq!(c.kind(), K_SPARK);
			assert_eq!(class_of(c), Class::Spark);
		}
	}

	#[test]
	fn pos_at_follows_the_shader_formula() {
		let mut c = Card { p0: [0.0, 0.0, 10.0, 1.0], v0: [2.0, 0.0, 0.0, 2.0], ..Default::default() };
		c.g[1] = NO_FLOOR;
		assert_eq!(pos_at(&c, 0.5), None, "not born");
		assert_eq!(pos_at(&c, 2.0), Some([2.0, 0.0, 10.0]), "no drag: v t");
		c.m[0] = 10.0;
		c.m[1] = 1.0;
		let p = pos_at(&c, 2.0).unwrap();
		assert!((p[0] - 2.0 * (1.0 - (-1.0f32).exp())).abs() < 1e-5);
		assert!((p[2] - 5.0).abs() < 1e-5, "gravity: 10 - 10 / 2");
		c.g[1] = 8.0;
		assert_eq!(pos_at(&c, 2.0).unwrap()[2], 8.0, "stops on the floor");
		assert_eq!(pos_at(&c, 3.0), None, "dead after its life");
		assert!(!c.alive(3.0) && c.alive(2.9));
	}

	#[test]
	fn trails_and_beams_make_segments_and_lights_fade() {
		let mut p = sparks(1, -1.0);
		p.kind = Kind::Trail { points: 3 };
		p.when = When::Live;
		let hist = [[0.0; 3], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [3.0, 0.0, 0.0]];
		let a = At { pos: [-1.0, 0.0, 0.0], hist: &hist, ..at() };
		let mut out = Vec::new();
		emit(&p, &a, 0.0, 3, 1, &mut out, &mut Vec::new());
		assert_eq!(out.len(), 3);
		assert!(out.iter().all(|c| c.kind() == K_SEG && c.life() == 0.0));
		assert!(out[0].c0[3] > out[2].c0[3], "fades to the tail");
		p.kind = Kind::Light { reach: 4.0, gain: 2.0 };
		p.when = When::Birth;
		let mut lights = Vec::new();
		emit(&p, &a, 1.0, 3, 1, &mut out, &mut lights);
		assert_eq!(lights[0].rgb, [2.0, 1.6, 0.8]);
		assert_eq!(lights[0].fade(1.25), 0.5);
		assert_eq!(lights[0].fade(2.0), 0.0);
	}
}
