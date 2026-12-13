//! [PC] Weapon effects (b134 W3): looks for the weapons that leave the hand as a UNIT (a deployed drone, a decoy, a guided drone, a
//! thrown blade), a field-wide pulse, a shield bubble, a muzzle flash and a molten stream's extras. Game-neutral (R&C2's Spiderbot,
//! Miniturret, Synthenoid, Decoy, Visibomb, Chopper, Zodiac, Shield Charger and the Lava Gun first: rac2/wfx_units.rs, wfx_lavapol.rs).
//! - `drone`: a fed point on a unit: a small eye glow, a hot dot and a flickering light while it lives; a deploy flash, a ring and
//!   twinkles at its birth; a flash, a burst, a ring, sparks and a light that drops to a glow at its death.
//! - `thruster`: a fed point on a guided drone / missile: a small flame core, a streak, a light along its last places; a launch
//!   flash; a blast event where it goes.
//! - `hologram`: a fed point on a decoy's body: a faint twinkling shimmer and a soft light while it lives; at its birth a shimmer
//!   ring, rising twinkles and a flash; at its death a pop of twinkles and a ring.
//! - `blade`: a fed point on a thrown spinning blade: the turning arms flipbook, a hot centre, a streak through its last places and a
//!   light; a throw flash at its birth; a spark spray and a flash where it goes.
//! - `pulse`: a fed point made once (new id per pulse): a wide expanding ring, a second slower ring, a flat ring over the ground, a
//!   star, a burst, twinkles and a big light that drops to a glow. `reach` = the ring's end size (m).
//! - `charge`: a fed point while a weapon charges: a churning ball, a halo and a rising light.
//! - `bubble`: a fed point on the hero while a shield holds: a camera-facing rim (reads as the sphere's outline), a faint fill, slow
//!   twinkles and a soft light; a flash ring at its birth, a pop at its death. `r` = the bubble's radius (m).
//! - `muzzle`: a fed point made once (new id per shot): a star, a burst card, forward sparks and a short light.
//! - `tracer`: a fed point with `to` (a pellet from the gun to its hit, fed a few fields): a thin glow and a hot core streak.
//! - `flow`: a fed point with `to` (a molten stream from the gun to its end): a scrolling hot ribbon over the stream.
//! - `drip`: a fed point made once (new id per drop): embers falling off the stream.
//! - `splash`: a fed point made once (new id per splash): sparks up off the stream's end, a flame puff and a smoke wisp.
//! Every number is a `RAC_TUNE` knob `<prefix>_<name>` (read once, when the rows are built). Art: the "energy" layer (ring, star,
//! glow, spark, burst, plasma loop, beam), the "waves" layer (twinkle flipbook, vortex flipbook, soft glow) and the code layer.

use super::atlas::{layer, C_DOT, C_NOISE, C_PUFF, C_RING, C_STREAK};
use super::look_energy::{EnergyTint, E_BEAM, E_BURST, E_GLOW, E_PLASMA, E_PLASMA_FRAMES, E_RING, E_SPARK, E_STAR};
use super::look_wave::{SOFT, SPARKLE, VORTEX};
use super::rows::{Cell, Class, Kind, Look, Part, When};

fn knob(prefix: &str, name: &str, d: f32) -> f32 {
	crate::devtune::f32(&format!("{prefix}_{name}"), d)
}

const fn code(first: u16, frames: u16) -> Cell {
	Cell { layer: 0, first, frames, grid: 4 }
}

fn energy(first: u16, frames: u16) -> Cell {
	Cell { layer: layer("energy"), first, frames, grid: 4 }
}

fn waves(first: u16, frames: u16) -> Cell {
	Cell { layer: layer("waves"), first, frames, grid: 4 }
}

fn rgba(c: [f32; 3], k: f32, a: f32) -> [f32; 4] {
	[c[0] * k, c[1] * k, c[2] * k, a]
}

fn leak(name: &'static str, parts: Vec<Part>) -> &'static Look {
	Box::leak(Box::new(Look { name, parts: Box::leak(parts.into_boxed_slice()) }))
}

#[allow(clippy::too_many_arguments)]
fn part(when: When, kind: Kind, class: Class, cell: Cell, colour: [[f32; 4]; 2], size: [f32; 2], life: f32, glow: f32) -> Part {
	Part { when, kind, class, cell, colour, tinted: false, size, life, additive: true, glow }
}

#[allow(clippy::too_many_arguments)]
fn burst(count: f32, speed: [f32; 2], cone: f32, gravity: f32, drag: f32, stretch: f32, floor: f32) -> Kind {
	Kind::Burst { count: count.round().clamp(0.0, 32.0) as u16, speed, cone, gravity, drag, stretch, floor }
}

fn line(reach: f32, gain: f32, flick: f32, tail: f32) -> Kind {
	Kind::LineLight { reach, gain, flick, back: 0, tail }
}

const ROUND: f32 = std::f32::consts::PI;

/// The tint with the knobs `<prefix>_gr / _gg / _gb` (glow colour) applied.
fn tuned(prefix: &str, t: EnergyTint) -> EnergyTint {
	EnergyTint { glow: [knob(prefix, "gr", t.glow[0]), knob(prefix, "gg", t.glow[1]), knob(prefix, "gb", t.glow[2])], ..t }
}

/// A light part (no card).
fn lamp(when: When, kind: Kind, t: EnergyTint, life: f32) -> Part {
	part(when, kind, Class::Flash, code(C_DOT, 1), [rgba(t.glow, 1.0, 1.0); 2], [0.0; 2], life, 0.0)
}

/// Flash + burst card + ring + sparks + a light dropping to a glow: one event (a unit's death, a pop).
fn event(prefix: &str, when: When, t: EnergyTint, s: f32, out: &mut Vec<Part>) {
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let g = k("glow", 0.85);
	let core = rgba(t.core, 1.7, 1.0);
	out.push(part(when, Kind::Flash, Class::Flash, energy(E_STAR, 1), [core, rgba(t.glow, 1.0, 0.0)], [1.4 * s, 0.5 * s], k("die_flash_life", 0.12), g));
	out.push(part(when, Kind::Sprite { fps: 0.0 }, Class::Flash, energy(E_BURST, 1), [rgba(t.glow, 1.6, 1.0), rgba(t.glow, 0.9, 0.0)], [1.2 * s, 1.9 * s], k("die_burst_life", 0.14), g));
	out.push(part(when, Kind::Sprite { fps: 0.0 }, Class::Flash, energy(E_RING, 1), [rgba(t.glow, 1.4, 0.9), rgba(t.glow, 0.8, 0.0)], [0.3 * s, k("die_ring", 2.6) * s], k("die_ring_life", 0.28), g));
	out.push(part(
		when,
		burst(k("die_n", 16.0), [k("die_v0", 2.5), k("die_v1", 8.0)], ROUND, k("die_g", 6.0), 2.2, k("stretch", 0.035), k("die_floor", 0.4)),
		Class::Spark,
		code(C_DOT, 1),
		[rgba(t.spark, 1.8, 1.0), rgba(t.spark, 0.7, 0.0)],
		[0.06, 0.02],
		k("die_life", 0.5),
		g,
	));
	out.push(lamp(when, line(k("die_reach", 5.0) * s, k("die_light", 1.8), 0.15, k("die_tail", 0.3)), t, k("die_light_life", 0.45)));
}

/// A deployed unit (`size` = its scale; 1 = a small drone).
pub fn drone(prefix: &str, name: &'static str, t: EnergyTint, size: f32) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let s = k("size", size);
	let g = k("glow", 0.85);
	let mut v = vec![
		part(When::Live, Kind::Sprite { fps: 0.0 }, Class::Sprite, energy(E_GLOW, 1), [rgba(t.glow, 1.1, k("halo_a", 0.45)); 2], [k("halo", 0.9) * s; 2], 0.0, g),
		part(When::Live, Kind::Sprite { fps: 0.0 }, Class::Sprite, code(C_DOT, 1), [rgba(t.core, 2.0, 1.0); 2], [k("eye", 0.14) * s; 2], 0.0, 1.0),
		lamp(When::Live, line(k("reach", 2.6) * s, k("light", 0.4), k("flick", 0.2), 0.0), t, 0.0),
		part(When::Birth, Kind::Flash, Class::Flash, energy(E_STAR, 1), [rgba(t.core, 1.6, 1.0), rgba(t.glow, 1.0, 0.0)], [1.0 * s, 0.35 * s], 0.1, g),
		part(When::Birth, Kind::Sprite { fps: 0.0 }, Class::Flash, energy(E_RING, 1), [rgba(t.glow, 1.3, 0.85), rgba(t.glow, 0.7, 0.0)], [0.2 * s, k("ring", 1.6) * s], 0.25, g),
		part(
			When::Birth,
			burst(k("n", 8.0), [0.6, 2.2], ROUND, -0.5, 2.5, 0.0, -1.0),
			Class::Spark,
			waves(SPARKLE, 4),
			[rgba(t.spark, 1.6, 1.0), rgba(t.spark, 0.9, 0.0)],
			[0.18 * s, 0.05 * s],
			0.5,
			g,
		),
	];
	event(prefix, When::Death, t, s * k("die_size", 1.0), &mut v);
	leak(name, v)
}

/// A small guided drone / missile: a flickering flame core, a hot dot, a streak and a light along its last places; a launch flash;
/// a blast event (`blast` = its size) where it goes. Kept small: a first-person view may ride the drone (cards at the eye clip).
pub fn thruster(prefix: &str, name: &'static str, t: EnergyTint, blast: f32) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let g = k("glow", 0.85);
	let s = k("size", 1.0);
	let mut v = vec![
		part(When::Live, Kind::Sprite { fps: k("fps", 18.0) }, Class::Sprite, code(C_NOISE, 4), [rgba(t.glow, 2.0, k("core_a", 0.85)); 2], [k("core", 0.35) * s; 2], 0.0, g),
		part(When::Live, Kind::Sprite { fps: 0.0 }, Class::Sprite, code(C_DOT, 1), [rgba(t.core, 2.2, 1.0); 2], [0.15 * s; 2], 0.0, 1.0),
		part(When::Live, Kind::Trail { points: k("trail_n", 5.0).clamp(1.0, 7.0) as u8 }, Class::Trail, code(C_STREAK, 1), [rgba(t.glow, 1.6, 0.7); 2], [k("trail_w", 0.18) * s; 2], 0.0, g * 0.6),
		lamp(When::Live, Kind::LineLight { reach: k("reach", 3.0), gain: k("light", 0.5), flick: 0.25, back: 2, tail: 0.0 }, t, 0.0),
		part(When::Birth, Kind::Flash, Class::Flash, energy(E_STAR, 1), [rgba(t.core, 1.8, 1.0), rgba(t.glow, 1.0, 0.0)], [0.6 * s, 0.25 * s], 0.07, g),
	];
	event(prefix, When::Death, t, k("blast", blast), &mut v);
	leak(name, v)
}

/// A decoy's shimmer (the pack feeds the body's middle).
pub fn hologram(prefix: &str, name: &'static str, t: EnergyTint) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let g = k("glow", 0.8);
	let h = k("height", 1.6);
	let mut v = vec![
		part(When::Live, Kind::Sprite { fps: k("fps", 7.0) }, Class::Sprite, waves(SPARKLE, 4), [rgba(t.glow, 1.0, k("shimmer_a", 0.22)); 2], [h; 2], 0.0, g * 0.5),
		part(When::Live, Kind::Sprite { fps: 0.0 }, Class::Sprite, waves(SOFT, 1), [rgba(t.glow, 1.0, k("halo_a", 0.16)); 2], [1.3 * h; 2], 0.0, g * 0.4),
		lamp(When::Live, line(k("reach", 2.5), k("light", 0.3), -k("flick", 0.25), 0.0), t, 0.0),
		part(When::Birth, Kind::Sprite { fps: 0.0 }, Class::Flash, energy(E_RING, 1), [rgba(t.glow, 1.4, 0.9), rgba(t.glow, 0.8, 0.0)], [0.3, k("ring", 2.4)], k("ring_life", 0.35), g),
		part(When::Birth, Kind::Flash, Class::Flash, energy(E_STAR, 1), [rgba(t.core, 1.5, 1.0), rgba(t.glow, 1.0, 0.0)], [1.2, 0.4], 0.12, g),
		part(
			When::Birth,
			burst(k("n", 14.0), [0.4, 1.6], ROUND, -1.2, 1.5, 0.0, -1.0),
			Class::Spark,
			waves(SPARKLE, 4),
			[rgba(t.spark, 1.6, 1.0), rgba(t.spark, 1.0, 0.0)],
			[0.2, 0.05],
			k("life", 0.9),
			g,
		),
		lamp(When::Birth, line(k("pop_reach", 3.5), k("pop_light", 1.0), -0.2, 0.3), t, 0.35),
	];
	v.push(part(When::Death, Kind::Sprite { fps: 0.0 }, Class::Flash, energy(E_RING, 1), [rgba(t.glow, 1.3, 0.8), rgba(t.glow, 0.7, 0.0)], [0.4, 1.8], 0.25, g));
	v.push(part(When::Death, burst(k("pop_n", 12.0), [1.0, 3.0], ROUND, -0.6, 2.0, 0.0, -1.0), Class::Spark, waves(SPARKLE, 4), [rgba(t.spark, 1.6, 1.0), rgba(t.spark, 0.9, 0.0)], [0.2, 0.05], 0.5, g));
	leak(name, v)
}

/// A thrown spinning blade.
pub fn blade(prefix: &str, name: &'static str, t: EnergyTint) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let g = k("glow", 0.85);
	let s = k("size", 1.0);
	let v = vec![
		part(When::Live, Kind::Sprite { fps: k("spin_fps", 28.0) }, Class::Sprite, waves(VORTEX, 4), [rgba(t.glow, 1.3, k("spin_a", 0.75)); 2], [k("spin", 1.0) * s; 2], 0.0, g),
		part(When::Live, Kind::Sprite { fps: 0.0 }, Class::Sprite, code(C_DOT, 1), [rgba(t.core, 2.0, 1.0); 2], [0.2 * s; 2], 0.0, 1.0),
		part(When::Live, Kind::Trail { points: k("trail_n", 5.0).clamp(1.0, 7.0) as u8 }, Class::Trail, code(C_STREAK, 1), [rgba(t.glow, 1.4, 0.55); 2], [k("trail_w", 0.35) * s; 2], 0.0, g * 0.6),
		lamp(When::Live, Kind::LineLight { reach: k("reach", 3.0), gain: k("light", 0.45), flick: 0.1, back: 1, tail: 0.0 }, t, 0.0),
		part(When::Birth, Kind::Flash, Class::Flash, energy(E_STAR, 1), [rgba(t.core, 1.5, 1.0), rgba(t.glow, 1.0, 0.0)], [0.8 * s, 0.3 * s], 0.08, g),
		part(When::Death, Kind::Flash, Class::Flash, energy(E_SPARK, 1), [rgba(t.core, 1.6, 1.0), rgba(t.glow, 1.0, 0.0)], [0.7 * s, 0.2 * s], 0.1, g),
		part(When::Death, burst(k("n", 10.0), [2.0, 6.5], ROUND, 9.8, 1.5, 0.03, 0.4), Class::Spark, code(C_DOT, 1), [rgba(t.spark, 1.8, 1.0), rgba(t.spark, 0.6, 0.0)], [0.05, 0.02], 0.4, g),
	];
	leak(name, v)
}

/// A field-wide pulse (made once; `reach` = the fast ring's end size, m). [b135 W1] RV134 B m1: no flat ground ring (Kind::Decal): the
/// packs feed a raised point (Zodiac 1 m up, the Shield Charger's hand, the Walloper's fist), so the ring was a flat sheet of light at
/// waist height cutting bodies and walls; the two camera-facing rings carry the pulse.
pub fn pulse(prefix: &str, name: &'static str, t: EnergyTint, reach: f32) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let g = k("glow", 0.9);
	let r = k("reach", reach);
	let life = k("life", 0.7);
	let v = vec![
		part(When::Birth, Kind::Sprite { fps: 0.0 }, Class::Flash, energy(E_RING, 1), [rgba(t.glow, 1.6, 1.0), rgba(t.glow, 0.8, 0.0)], [1.0, r], life, g),
		part(When::Birth, Kind::Sprite { fps: 0.0 }, Class::Flash, energy(E_RING, 1), [rgba(t.core, 1.3, 0.8), rgba(t.glow, 0.6, 0.0)], [0.5, 0.45 * r], 1.4 * life, g),
		part(When::Birth, Kind::Flash, Class::Flash, energy(E_STAR, 1), [rgba(t.core, 2.0, 1.0), rgba(t.glow, 1.0, 0.0)], [k("flash", 4.0), 1.0], 0.18, g),
		part(When::Birth, Kind::Sprite { fps: 0.0 }, Class::Flash, energy(E_BURST, 1), [rgba(t.glow, 1.7, 1.0), rgba(t.glow, 0.9, 0.0)], [2.0, 5.0], 0.22, g),
		part(When::Birth, burst(k("n", 24.0), [3.0, 12.0], ROUND, 0.0, 1.5, 0.0, -1.0), Class::Spark, waves(SPARKLE, 4), [rgba(t.spark, 1.8, 1.0), rgba(t.spark, 0.9, 0.0)], [0.35, 0.08], 0.8, g),
		lamp(When::Birth, line(k("light_reach", 0.6 * r), k("light", 3.0), -0.15, k("tail", 0.35)), t, k("light_life", 0.9)),
	];
	leak(name, v)
}

/// A weapon charging (a point while it charges).
pub fn charge(prefix: &str, name: &'static str, t: EnergyTint) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let g = k("glow", 0.9);
	let s = k("size", 0.7);
	let v = vec![
		part(When::Live, Kind::Sprite { fps: k("fps", 14.0) }, Class::Sprite, energy(E_PLASMA, E_PLASMA_FRAMES), [rgba(t.glow, 1.4, 0.85); 2], [s; 2], 0.0, g),
		part(When::Live, Kind::Sprite { fps: 0.0 }, Class::Sprite, code(C_DOT, 1), [rgba(t.core, 2.0, 1.0); 2], [0.35 * s; 2], 0.0, 1.0),
		part(When::Live, Kind::Sprite { fps: 0.0 }, Class::Sprite, energy(E_GLOW, 1), [rgba(t.glow, 1.0, 0.4); 2], [2.2 * s; 2], 0.0, g * 0.6),
		lamp(When::Live, line(k("reach", 3.5), k("light", 0.8), 0.3, 0.0), t, 0.0),
	];
	leak(name, v)
}

/// A shield bubble round the fed point (`r` = radius, m).
pub fn bubble(prefix: &str, name: &'static str, t: EnergyTint, r: f32) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let g = k("glow", 0.7);
	let d = 2.0 * k("r", r);
	let v = vec![
		part(When::Live, Kind::Sprite { fps: 0.0 }, Class::Sprite, energy(E_RING, 1), [rgba(t.glow, 1.2, k("rim_a", 0.4)); 2], [d * 1.05; 2], 0.0, g),
		part(When::Live, Kind::Sprite { fps: 0.0 }, Class::Sprite, energy(E_GLOW, 1), [rgba(t.glow, 1.0, k("fill_a", 0.08)); 2], [d; 2], 0.0, g * 0.4),
		part(When::Live, Kind::Sprite { fps: k("fps", 5.0) }, Class::Sprite, waves(SPARKLE, 4), [rgba(t.spark, 1.0, k("twinkle_a", 0.25)); 2], [0.8 * d; 2], 0.0, g * 0.5),
		lamp(When::Live, line(k("reach", 1.5 * d), k("light", 0.35), 0.15, 0.0), t, 0.0),
		part(When::Birth, Kind::Sprite { fps: 0.0 }, Class::Flash, energy(E_RING, 1), [rgba(t.core, 1.5, 1.0), rgba(t.glow, 0.8, 0.0)], [0.3 * d, 1.3 * d], 0.25, g),
		part(When::Birth, burst(k("n", 12.0), [0.8, 2.5], ROUND, 0.0, 2.0, 0.0, -1.0), Class::Spark, waves(SPARKLE, 4), [rgba(t.spark, 1.6, 1.0), rgba(t.spark, 0.9, 0.0)], [0.2, 0.05], 0.5, g),
		part(When::Death, Kind::Sprite { fps: 0.0 }, Class::Flash, energy(E_RING, 1), [rgba(t.glow, 1.4, 0.9), rgba(t.glow, 0.7, 0.0)], [d, 1.5 * d], 0.22, g),
		part(When::Death, burst(k("pop_n", 14.0), [1.5, 4.0], ROUND, 0.0, 2.0, 0.0, -1.0), Class::Spark, waves(SPARKLE, 4), [rgba(t.spark, 1.6, 1.0), rgba(t.spark, 0.9, 0.0)], [0.2, 0.05], 0.45, g),
	];
	leak(name, v)
}

/// A muzzle flash (made once per shot; Birth sparks go along the point's motion, else round).
pub fn muzzle(prefix: &str, name: &'static str, t: EnergyTint) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let g = k("glow", 0.9);
	let f = k("flash", 0.9);
	let v = vec![
		part(When::Birth, Kind::Flash, Class::Flash, energy(E_STAR, 1), [rgba(t.core, 1.8, 1.0), rgba(t.glow, 1.0, 0.0)], [f, 0.35 * f], k("flash_life", 0.07), g),
		part(When::Birth, Kind::Sprite { fps: 0.0 }, Class::Flash, energy(E_BURST, 1), [rgba(t.glow, 1.5, 0.9), rgba(t.glow, 0.8, 0.0)], [0.6 * f, 1.1 * f], 0.08, g),
		part(When::Birth, burst(k("n", 6.0), [3.0, 8.0], k("cone", ROUND), 4.0, 2.5, 0.03, -1.0), Class::Spark, code(C_DOT, 1), [rgba(t.spark, 1.8, 1.0), rgba(t.spark, 0.7, 0.0)], [0.05, 0.02], 0.22, g),
		lamp(When::Birth, line(k("reach", 3.5), k("light", 1.2), 0.0, 0.0), t, k("light_life", 0.09)),
	];
	leak(name, v)
}

/// A pellet tracer (a fed point with `to`, fed for a few fields): a thin scrolling glow and a hot core streak; no light of its own
/// (the volley's muzzle lights).
pub fn tracer(prefix: &str, name: &'static str, t: EnergyTint) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let g = k("glow", 0.8);
	let v = vec![
		part(When::Live, Kind::Beam { scroll: k("scroll", 6.0) }, Class::Trail, energy(E_BEAM, 1), [rgba(t.glow, 1.3, k("glow_a", 0.5)); 2], [k("glow_w", 0.14); 2], 0.0, g),
		part(When::Live, Kind::Beam { scroll: 0.0 }, Class::Trail, code(C_STREAK, 1), [rgba(t.core, 1.8, 0.9); 2], [k("core_w", 0.045); 2], 0.0, g),
		// [b138 LG] R68: an alpha-over saturated thread (the additive tracer vanishes on snow / sand).
		Part { additive: false, ..part(When::Live, Kind::Beam { scroll: 0.0 }, Class::Trail, code(C_STREAK, 1), [rgba(super::look_bolt::deep(t.glow), 1.0, k("deep_a", 0.8)); 2], [k("deep_w", 0.09); 2], 0.0, 0.0) },
		part(When::Death, Kind::Flash, Class::Flash, energy(E_SPARK, 1), [rgba(t.core, 1.5, 1.0), rgba(t.glow, 1.0, 0.0)], [0.35, 0.1], 0.08, g),
		super::look_bolt::deep_sparks(When::Death, k("end_n", 5.0).max(0.0) as u16, [2.0, 6.0], 1.6, 9.8, 0.035, 1.5, 0.35, super::look_bolt::deep(t.glow), 0.9),
		super::look_bolt::scorch_dot(t.glow, k("scorch_r", 0.25), k("scorch_life", 5.0), k("scorch_a", 0.6)),
	];
	leak(name, v)
}

/// A molten stream's hot ribbon (a fed point with `to`).
pub fn flow(prefix: &str, name: &'static str, t: EnergyTint) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let g = k("glow", 0.8);
	let v = vec![
		part(When::Live, Kind::Beam { scroll: k("scroll", 4.0) }, Class::Trail, energy(E_BEAM, 1), [rgba(t.glow, k("glow_k", 1.3), k("glow_a", 0.55)); 2], [k("w", 0.55); 2], 0.0, g),
		part(When::Live, Kind::Beam { scroll: -k("scroll2", 1.5) }, Class::Trail, code(C_NOISE, 1), [rgba(t.core, k("core_k", 1.2), k("core_a", 0.45)); 2], [k("core_w", 0.3); 2], 0.0, g),
	];
	leak(name, v)
}

/// Embers dropping off a stream (made once per drop).
pub fn drip(prefix: &str, name: &'static str, t: EnergyTint) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let g = k("glow", 0.8);
	let v = vec![
		part(When::Birth, burst(k("n", 3.0), [0.3, 1.5], ROUND, 9.8, 0.6, 0.02, k("floor", 3.0)), Class::Debris, code(C_DOT, 1), [rgba(t.spark, 2.0, 1.0), rgba(t.spark, 0.6, 0.0)], [0.08, 0.03], k("life", 0.8), g),
		part(When::Birth, Kind::Sprite { fps: 0.0 }, Class::Sprite, energy(E_GLOW, 1), [rgba(t.glow, 1.2, 0.5), rgba(t.glow, 0.8, 0.0)], [0.5, 0.2], 0.25, g),
	];
	leak(name, v)
}

/// A splash at a stream's end (made once per splash).
pub fn splash(prefix: &str, name: &'static str, t: EnergyTint) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let g = k("glow", 0.85);
	let mut smoke = part(When::Birth, burst(k("smoke_n", 1.0), [0.3, 0.9], 0.6, -0.8, 1.0, 0.0, -1.0), Class::Smoke, code(C_NOISE, 4), [[0.22, 0.17, 0.14, 0.4], [0.12, 0.11, 0.1, 0.0]], [0.6, 1.8], 1.2, 0.0);
	smoke.additive = false;
	let v = vec![
		part(When::Birth, burst(k("n", 8.0), [2.0, 5.5], k("cone", 0.9), 9.8, 1.2, 0.03, k("floor", 0.3)), Class::Spark, code(C_DOT, 1), [rgba(t.spark, 2.0, 1.0), rgba(t.spark, 0.6, 0.0)], [0.07, 0.025], k("life", 0.6), g),
		part(When::Birth, Kind::Sprite { fps: 0.0 }, Class::Sprite, code(C_NOISE, 4), [rgba(t.glow, 1.8, 0.9), rgba(t.glow, 0.8, 0.0)], [0.5, k("puff", 1.4)], 0.35, g),
		part(When::Birth, Kind::Sprite { fps: 0.0 }, Class::Sprite, code(C_PUFF, 1), [rgba(t.core, 1.4, 0.6), rgba(t.glow, 0.6, 0.0)], [0.4, 1.0], 0.18, g),
		smoke,
	];
	leak(name, v)
}

/// A flat ring card on the ground (code layer) for a pack that wants a marker under a unit. [b135 W1] The pack feeds the GROUND point
/// under the unit (a Decal is drawn flat at the fed point, with no soft fade: a raised point floats, RV134 B m1).
pub fn ground_ring(prefix: &str, name: &'static str, t: EnergyTint, r: f32) -> &'static Look {
	let t = tuned(prefix, t);
	let d = 2.0 * knob(prefix, "r", r);
	leak(name, vec![part(When::Live, Kind::Decal, Class::Trail, code(C_RING, 1), [rgba(t.glow, 0.7, knob(prefix, "a", 0.3)); 2], [d; 2], 0.0, 0.2)])
}

#[cfg(test)]
mod tests {
	use super::super::atlas::GRID;
	use super::*;

	const T: EnergyTint = EnergyTint { core: [1.0, 0.95, 0.9], glow: [0.3, 0.8, 1.0], spark: [0.6, 0.9, 1.0] };

	fn all() -> Vec<&'static Look> {
		vec![
			drone("lutest", "d", T, 1.0),
			thruster("lutest", "t", T, 2.0),
			hologram("lutest", "h", T),
			blade("lutest", "b", T),
			pulse("lutest", "p", T, 30.0),
			charge("lutest", "c", T),
			bubble("lutest", "s", T, 1.2),
			muzzle("lutest", "m", T),
			tracer("lutest", "tr", T),
			flow("lutest", "f", T),
			drip("lutest", "r", T),
			splash("lutest", "x", T),
			ground_ring("lutest", "g", T, 3.0),
		]
	}

	/// Every part is drawable: finite colours, cells inside their layer, made parts live, bursts small and never Live, cells on the
	/// code / energy / waves layers only.
	#[test]
	fn unit_looks_are_well_formed() {
		let ok_layers = [0, layer("energy"), layer("waves")];
		assert!(layer("energy") > 0 && layer("waves") > 0, "the art layers are shipped");
		for l in all() {
			assert!(!l.parts.is_empty(), "{}", l.name);
			for p in l.parts {
				assert!(p.colour.iter().flatten().all(|c| c.is_finite() && *c >= 0.0), "{}", l.name);
				assert!((p.cell.first + p.cell.frames) as u32 <= GRID * GRID, "{}", l.name);
				assert!(ok_layers.contains(&p.cell.layer), "{}", l.name);
				if p.when != When::Live && !matches!(p.kind, Kind::Light { .. } | Kind::LineLight { .. }) {
					assert!(p.life > 0.0, "{}: a made part lives", l.name);
				}
				if let Kind::Burst { count, .. } = p.kind {
					assert!(count <= 32 && p.when != When::Live, "{}: bursts only at birth / death, small", l.name);
				}
			}
		}
	}

	/// The units, the decoy, the blade, the pulse, the charge, the bubble and the muzzle light the world; the stream's ribbon is two
	/// beams; the pulse and the muzzle are made once; the drone has a death event and a birth.
	#[test]
	fn unit_looks_have_their_parts() {
		let lit = |l: &Look| l.parts.iter().any(|p| matches!(p.kind, Kind::Light { .. } | Kind::LineLight { .. }));
		for l in [drone("lutest", "d", T, 1.0), thruster("lutest", "t", T, 2.0), hologram("lutest", "h", T), blade("lutest", "b", T), pulse("lutest", "p", T, 30.0), charge("lutest", "c", T), bubble("lutest", "s", T, 1.2), muzzle("lutest", "m", T)] {
			assert!(lit(l), "{} lights", l.name);
		}
		let f = flow("lutest", "f", T);
		assert_eq!(f.parts.iter().filter(|p| p.when == When::Live && matches!(p.kind, Kind::Beam { .. })).count(), 2);
		assert!(pulse("lutest", "p", T, 30.0).parts.iter().all(|p| p.when == When::Birth));
		assert!(muzzle("lutest", "m", T).parts.iter().all(|p| p.when == When::Birth));
		let d = drone("lutest", "d", T, 1.0);
		assert!(d.parts.iter().any(|p| p.when == When::Death && matches!(p.kind, Kind::Burst { .. })));
		assert!(d.parts.iter().any(|p| p.when == When::Birth));
		let p = pulse("lutest", "p", T, 30.0);
		assert!(p.parts.iter().any(|q| q.size[1] >= 29.0), "the pulse ring reaches its size");
		assert!(p.parts.iter().all(|q| q.kind != Kind::Decal), "[b135 W1] no flat ring at the raised fed point");
		let s = bubble("lutest", "s", T, 1.2);
		assert!(s.parts.iter().any(|q| q.when == When::Live && q.cell.first == E_RING && (q.size[0] - 2.52).abs() < 1e-3), "the rim is the bubble's outline");
		assert!(splash("lutest", "x", T).parts.iter().any(|q| !q.additive && q.class == Class::Smoke), "the splash's smoke is alpha-over");
	}

	/// The biggest look (the pulse at 30 m) costs at most a few screens of pixels at 1440p when seen from its middle (the budget caps a
	/// card at the screen, budget.rs); the live looks are small (a drone, a bubble, a blade at 5 m: under 1 Mpx each).
	#[test]
	fn unit_looks_are_cheap_where_they_live() {
		let px_per_m = 1440.0 / (2.0 * (35.0f32).to_radians().tan());
		let cost = |l: &Look, d: f32| -> f32 {
			l.parts.iter().filter(|p| p.when == When::Live && !matches!(p.kind, Kind::Light { .. } | Kind::LineLight { .. } | Kind::Trail { .. } | Kind::Beam { .. })).map(|p| (p.size[0] * px_per_m / d).powi(2)).sum()
		};
		for l in [drone("lutest", "d", T, 1.0), blade("lutest", "b", T), bubble("lutest", "s", T, 1.2), hologram("lutest", "h", T)] {
			assert!(cost(l, 5.0) < 1.0e6, "{}: {} px", l.name, cost(l, 5.0));
		}
	}
}
