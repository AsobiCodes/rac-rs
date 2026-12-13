//! [PC] [b133 WA] Weapon effects: the explosive looks, game-neutral (a pack's point rows pick them; R&C2: rac2/wfx_shells.rs and the
//! `wfx_<weapon>.rs` row files). Drawn with the kit's code layer (atlas.rs layer 0: puff, streak, ring, dot, star, noise flipbook).
//! - `bomb`: a lobbed bomb (a fed point): a hot core, a soft halo, a faint hot trail, an optional small light; its death = `blast`.
//! - `rocket`: a rocket / missile: a flickering flame core, a hot exhaust streak, an optional thin smoke ribbon; a launch flash and
//!   sparks at its birth; its death = `blast` (no light of its own: a pack that already lights its rockets keeps that light).
//! - `mine`: a hovering mine: a pulsing core, a halo, a flat proximity ring round it, a small light; its death = `blast`.
//! - `bounce`: a one-field point where a bomb bounces: a spray of sparks and a small flash.
//! The blast (Death parts): a star flash, a camera-facing shock ring, an optional flat ground ring, a short white-hot dome, an optional
//! fireball flipbook (only for shots that get no simulated fire burst from the pack's Fire rows: never two fireballs), sparks, debris,
//! embers, smoke, a short light. Every size scales with the blast radius `Blast::r`.
//! [b133 WA2] The fireball and the smoke are the explosion books (book.rs, made by tools/wfxbook/gen_blastbook.py: a 3D simulation, 64
//! frames of 256 x 256, temperature + opacity): the fireball in the fire ramp (orange; a cold tint = the blue ramp of the same book),
//! then the cloud it leaves (the smoke book) on the same path, fading in under the fire's last frames and living on; smoke puffs are
//! thrown out round it. Both cards drift back off the hit and up a little (`drift`).
//! Every number is a `RAC_TUNE` knob `<prefix>_<name>` (read once, when the rows are first built): r (blast radius m), size (all sizes),
//! bright (all colours), sparks / debris / embers / smoke (count factors), ring_on / ground_on / dome_on / ball_on (0 drops the part),
//! core (core size m), halo, trail_w (trail width m), light (light gain), life (blast life factor), [b133 WA2] ball_bright (fireball
//! gain), drift (the fireball / cloud path factor), cloud_on (0 drops the cloud). Example:
//! `RAC_TUNE=gbomb_r=8,gbomb_sparks=2,rocket_trail_w=0.5`.
//! [b134 SC] Every blast leaves a scorch on the ground under it (look_scorch.rs; knobs scorch_on / scorch_r / scorch_life /
//! scorch_a); the smoke lives by the blast's size (`smoke_life`, default `smoke_life_of`); the debris takes the tint's smoke colour;
//! a small fireball's rim is softer (wfx.wgsl `rim_of`).

use super::atlas::{C_DOT, C_NOISE, C_PUFF, C_RING, C_STAR, C_STREAK, GRID};
use super::book;
use super::rows::{Cell, Class, Kind, Look, Part, When};

#[path = "look_scorch.rs"]
pub(crate) mod scorch;

/// An explosive's colours (linear, 1.0 = full): the white-hot core, the coloured glow (rings, light), the sparks, the smoke.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tint {
	pub core: [f32; 3],
	pub glow: [f32; 3],
	pub spark: [f32; 3],
	pub smoke: [f32; 3],
}

/// The orange of fire explosives.
pub const FIRE: Tint = Tint { core: [1.0, 0.85, 0.6], glow: [1.0, 0.5, 0.15], spark: [1.0, 0.65, 0.25], smoke: [0.22, 0.2, 0.18] };

/// A blast: radius (m), whether it draws its own fireball, whether a flat ring runs over the ground, smoke amount (0..1+).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blast {
	pub r: f32,
	pub fireball: bool,
	pub ground: bool,
	pub smoke: f32,
}

/// The knobs of one prefix.
struct K<'a> {
	prefix: &'a str,
	src: &'a dyn Fn(&str, f32) -> f32,
}

impl K<'_> {
	fn get(&self, name: &str, d: f32) -> f32 {
		(self.src)(&format!("{}_{name}", self.prefix), d)
	}
}

fn real(name: &str, d: f32) -> f32 {
	crate::devtune::f32(name, d)
}

const fn cell(first: u16, frames: u16) -> Cell {
	Cell { layer: 0, first, frames, grid: GRID as u8 }
}

/// Cells of the still layer "blast_still" (2 x 2; Codex image generation, tools/wfxbook/pack_still.py).
const S_RING: u16 = 0;
const S_STAR: u16 = 1;
const S_SPARK: u16 = 2;
const S_SCORCH: u16 = 3;

/// A still piece of "blast_still" (its colours are baked warm: only for warm tints); the code layer's `fallback` for a cold tint or
/// without the layer.
fn still(idx: u16, warm: bool, fallback: Cell) -> Cell {
	match super::atlas::layer("blast_still") {
		l if l > 0 && warm => Cell { layer: l, first: idx, frames: 1, grid: 2 },
		_ => fallback,
	}
}

fn warm(t: &Tint) -> bool {
	t.glow[0] >= t.glow[2]
}

/// [b133 WA2] An explosion book's cell in palette `pal` (book.rs); the code layer's `fallback` without the book.
fn book_cell(name: &str, pal: u8, fallback: Cell) -> Cell {
	book::cell(name, pal).unwrap_or(fallback)
}

/// [b133 WA2] The fireball card's width over the blast radius (the book's frame holds the ball at about 0.7 of its width at its
/// largest: a ball of about 0.8 x the radius).
const BALL_W: f32 = 2.2;

/// [b134 WA3] The fireball's life (s, x the `life` knob).
const BALL_LIFE: f32 = 0.85;

/// [b134 WA3] The smoke cloud card's width over the blast radius, at birth and at its end (the book's puff fills ~0.75 of the frame:
/// a cloud of ~1.2 .. 2.1 x the radius). Build 133's 3.0 .. 3.5 x r cloud filled the picture: a dark wall that hid the enemies.
const CLOUD_W: [f32; 2] = [1.6, 2.8];

/// [b134 WA3] The cloud's opacity at birth and at its end: it thickens while the fire dies (the fire under it stays visible: the kit
/// draws after the scene's own fire) and the book thins it out over its last frames.
const CLOUD_A: [f32; 2] = [0.05, 0.8];

/// [b134 WA3] The smoke's shade gain over the tint (build 133: 1.5, a near-black block on snow).
const SMOKE_G: f32 = 2.2;

/// [b134 SC] The smoke's life factor for a blast of radius `r` (m): a 6 m Gravity Bomb keeps the cloud's 4 s, smaller blasts less
/// (sqrt of the radius ratio, at least half: a 1.2 m mine 0.5), the biggest a little more (at most 1.15). WC2 (rac1/wfx_reshape.rs)
/// shortens its rows' smoke on top of this.
fn smoke_life_of(r: f32) -> f32 {
	(r / 6.0).sqrt().clamp(0.5, 1.15)
}

/// [b134 SC] The debris colour from the tint's smoke (WC2's ask: a cold blast's debris was always brown): the fire tint's smoke
/// (0.22, 0.2, 0.18) gives build 133's brown (0.25, 0.2, 0.16) back.
fn debris_rgb(t: &Tint) -> [f32; 3] {
	[t.smoke[0] * 1.15, t.smoke[1], t.smoke[2] * 0.9]
}

fn rgba(c: [f32; 3], k: f32, a: f32) -> [f32; 4] {
	[c[0] * k, c[1] * k, c[2] * k, a]
}

#[allow(clippy::too_many_arguments)]
fn part(when: When, kind: Kind, class: Class, cell: Cell, colour: [[f32; 4]; 2], size: [f32; 2], life: f32, additive: bool, glow: f32) -> Part {
	Part { when, kind, class, cell, colour, tinted: false, size, life, additive, glow }
}

fn burst(count: f32, speed: [f32; 2], cone: f32, gravity: f32, drag: f32, stretch: f32, floor: f32) -> Kind {
	Kind::Burst { count: count.round().clamp(0.0, 4096.0) as u16, speed, cone, gravity, drag, stretch, floor }
}

const ROUND: f32 = std::f32::consts::PI;

/// The knob-scaled tint (`bright` on every colour).
fn bright(k: &K<'_>, t: Tint) -> Tint {
	let b = k.get("bright", 1.0);
	let m = |c: [f32; 3]| c.map(|v| v * b);
	Tint { core: m(t.core), glow: m(t.glow), spark: m(t.spark), smoke: t.smoke }
}

/// The Death parts of a blast (see the file head).
fn blast_parts(k: &K<'_>, t: Tint, b: Blast, out: &mut Vec<Part>) {
	let r = k.get("r", b.r).max(0.1) * k.get("size", 1.0);
	let life = k.get("life", 1.0).max(0.1);
	let grow = (r / 6.0).sqrt(); // speeds of a 6 m blast scaled to this one
	let d = When::Death;
	let w = warm(&t);
	out.push(part(d, Kind::Flash, Class::Flash, still(S_STAR, w, cell(C_STAR, 1)), [rgba(t.core, 2.4, 1.0), rgba(t.glow, 1.2, 0.0)], [0.9 * r, 0.35 * r], 0.12 * life, true, 1.0));
	if k.get("ring_on", 1.0) != 0.0 {
		out.push(part(d, Kind::Sprite { fps: 0.0 }, Class::Flash, still(S_RING, w, cell(C_RING, 1)), [rgba(t.core, 1.6, 0.75), rgba(t.glow, 0.6, 0.0)], [0.3 * r, 2.2 * r], 0.32 * life, true, 0.7));
	}
	// [b134 WA3] The flat ground ring read as a pink disc on snow (an additive warm ring over a bright ground): off by default,
	// `<prefix>_ground_on=1` brings it back.
	if b.ground && k.get("ground_on", 0.0) != 0.0 {
		out.push(part(d, Kind::Decal, Class::Flash, still(S_RING, w, cell(C_RING, 1)), [rgba(t.glow, 1.5, 0.8), rgba(t.glow, 0.5, 0.0)], [0.5 * r, 2.4 * r], 0.5 * life, true, 0.5));
	}
	if k.get("dome_on", 1.0) != 0.0 {
		out.push(part(d, Kind::Sprite { fps: 0.0 }, Class::Flash, cell(C_PUFF, 1), [rgba(t.core, 1.6, 0.7), rgba(t.glow, 0.8, 0.0)], [0.4 * r, 1.8 * r], 0.3 * life, true, 0.9));
	}
	// [b133 WA2] The fireball and its cloud ride one path (a one-card burst: the same seed gives both the same motion): back off the
	// hit, slowing, and up a little. [b134 WA3] Start speed 0.5 -> 0.8 x r: the ball lifts out of the ground (half of it was under
	// the ground, a flat cut edge) by ~0.5 x r.
	let dr = k.get("drift", 1.0) * r;
	let path = burst(1.0, [0.8 * dr, 0.8 * dr], 0.0, -0.08 * dr, 1.5, 0.0, -1.0);
	if b.fireball && k.get("ball_on", 1.0) != 0.0 {
		// The simulated fireball (gen_blastbook.py: ignition -> white-hot core -> rolling orange billows -> red, fading), coloured by
		// the shader from its temperature: warm tints the fire ramp, cold ones the blue ramp.
		let ball = book_cell("fire", if w { book::PAL_WARM } else { book::PAL_COLD }, cell(C_NOISE, 4));
		let g = k.get("ball_bright", 1.5);
		let size = [BALL_W * r, 1.1 * BALL_W * r];
		// [b134 WA3] 0.85 s (was 1.1): the retail fireball burns ~0.5 .. 0.8 s; the book's hot frames run faster.
		out.push(part(d, path, Class::Sprite, ball, [[g, g, g, 1.0]; 2], size, BALL_LIFE * life, false, 0.6));
		// [b134 WA3] The same frames ADDED on top (the retail fireball is additive and burns white): the hot core blooms, fading as
		// the ball cools (`ball_add`, 0 = off).
		let add = k.get("ball_add", 0.7);
		if add > 0.0 {
			out.push(part(d, path, Class::Flash, ball, [[add, add, add, 1.0], [0.0, 0.0, 0.0, 1.0]], size.map(|v| 0.9 * v), BALL_LIFE * life, true, 0.8));
		}
	}
	let sparks = k.get("sparks", 1.0) * 40.0 * grow;
	out.push(part(d, burst(sparks, [6.0 * grow, 16.0 * grow], ROUND, 9.8, 1.2, 0.035, 0.5), Class::Spark, still(S_SPARK, w, cell(C_DOT, 1)), [rgba(t.spark, 2.0, 1.0), rgba(t.spark, 0.9, 0.0)], [0.1, 0.03], 0.9 * life, true, 0.8));
	let debris = k.get("debris", 1.0) * 14.0;
	let dc = debris_rgb(&t);
	out.push(part(d, burst(debris, [3.0 * grow, 8.0 * grow], ROUND, 12.0, 0.6, 0.0, 0.3), Class::Debris, cell(C_NOISE, 4), [rgba(dc, 1.0, 1.0), rgba(dc, 0.4, 0.0)], [0.2, 0.1], 1.4 * life, false, 0.0));
	let embers = k.get("embers", 1.0) * 12.0;
	out.push(part(d, burst(embers, [1.0, 4.0 * grow], ROUND, 6.0, 2.0, 0.0, 0.3), Class::Debris, still(S_SPARK, w, cell(C_DOT, 1)), [rgba(t.spark, 1.8, 1.0), [0.8, 0.15, 0.02, 0.0]], [0.12, 0.05], 1.8 * life, true, 0.6));
	let smoke = k.get("smoke", 1.0) * 8.0 * b.smoke;
	let sl = k.get("smoke_life", smoke_life_of(r)).max(0.05);
	if smoke >= 0.5 {
		// [b133 WA2] The smoke book (the same explosion's soot, lit from above: R = light, shaded by the shader; the tint is the
		// smoke's grey): the cloud the blast leaves on the fireball's path (fades in under the fire's last frames, lives on), and
		// puffs thrown out round it.
		let puff = book_cell("smoke", book::PAL_SMOKE, cell(C_NOISE, 4));
		let g = if puff.layer == 0 { 1.0 } else { k.get("smoke_g", SMOKE_G) };
		if k.get("cloud_on", 1.0) != 0.0 {
			// [b134 WA3] The cloud starts on the fireball's path (same start speed and drag) but rises faster (hot smoke), is smaller
			// (`CLOUD_W`) and thickens late (`CLOUD_A`).
			let rise = burst(1.0, [0.8 * dr, 0.8 * dr], 0.0, -k.get("cloud_rise", 0.18) * dr, 1.5, 0.0, -1.0);
			let c = [rgba(t.smoke, g, CLOUD_A[0]), rgba(t.smoke, g, CLOUD_A[1])];
			out.push(part(d, rise, Class::Smoke, puff, c, CLOUD_W.map(|v| v * r), 4.0 * life * sl, false, 0.0));
		}
		// [b134 WA3] Puffs thin at birth (they start in the fire) and thicken a little as they rise (was 0.8 -> 0.7).
		out.push(part(d, burst(0.75 * smoke, [0.6 * grow, 2.0 * grow], ROUND, -0.8, 1.5, 0.0, -1.0), Class::Smoke, puff, [rgba(t.smoke, g, 0.3), rgba(t.smoke, 0.8 * g, 0.6)], [0.3 * r, 0.8 * r], 2.4 * life * sl, false, 0.0));
	}
	// [b134 SC] The scorch on the ground under the blast (look_scorch.rs: laid by the shader onto the scene's ground within reach, so
	// an air burst leaves none; build 133's flat decal was off by default because it floated). The piece's opacity is the shape (any
	// tint: the shader draws soot), the blast's glow colour its hot centre.
	if k.get("scorch_on", 1.0) != 0.0 {
		let cell = still(S_SCORCH, true, cell(C_PUFF, 1));
		out.push(scorch::part(cell, t.glow, r, k.get("scorch_life", scorch::LIFE).max(0.1), k.get("scorch_a", scorch::ALPHA).clamp(0.0, 1.0), k.get("scorch_r", 1.0)));
	}
	let light = k.get("light", 3.0);
	// [b133 WL] a bright flash that drops within ~0.1 s to a flickering glow (`light_tail` of it) fading out over `light_life` x the
	// blast's life (was a straight 0.35 s fade).
	let glow = Kind::LineLight { reach: 1.6 * r, gain: light, flick: k.get("light_flick", 0.15), back: 0, tail: k.get("light_tail", 0.3) };
	out.push(part(d, glow, Class::Flash, cell(C_DOT, 1), [rgba(t.glow, 1.0, 1.0); 2], [0.0; 2], k.get("light_life", 1.0).max(0.1) * life, true, 0.0)); // [b134 F1] RV133 B n4: a light lives at least a tenth of the blast
}

fn leak(name: &'static str, parts: Vec<Part>) -> &'static Look {
	Box::leak(Box::new(Look { name, parts: Box::leak(parts.into_boxed_slice()) }))
}

/// A lobbed bomb in flight + its blast (`light`: a small light rides the bomb).
pub fn bomb(prefix: &str, name: &'static str, t: Tint, b: Blast, light: bool) -> &'static Look {
	leak(name, bomb_parts(&K { prefix, src: &real }, t, b, light))
}

fn bomb_parts(k: &K<'_>, t: Tint, b: Blast, light: bool) -> Vec<Part> {
	let t = bright(k, t);
	let s = k.get("size", 1.0);
	// [b134 WA3] A lobbed bomb read as nearly nothing in flight (tour 133: Bomb Glove): core 0.35 -> 0.45 m, halo 0.45 -> 0.65,
	// trail 0.18 -> 0.24 m and brighter.
	let (core, halo, tw) = (k.get("core", 0.45) * s, k.get("halo", 1.4) * s, k.get("trail_w", 0.24) * s);
	let l = When::Live;
	let mut v = vec![
		part(l, Kind::Sprite { fps: 0.0 }, Class::Sprite, cell(C_DOT, 1), [rgba(t.core, 2.0, 1.0); 2], [core; 2], 0.0, true, 1.0),
		part(l, Kind::Sprite { fps: 0.0 }, Class::Sprite, cell(C_PUFF, 1), [rgba(t.glow, 1.2, 0.65); 2], [halo; 2], 0.0, true, 0.6),
		part(l, Kind::Trail { points: 6 }, Class::Trail, cell(C_STREAK, 1), [rgba(t.glow, 1.7, 0.6); 2], [tw; 2], 0.0, true, 0.5),
	];
	if light {
		v.push(part(l, Kind::Light { reach: 3.0, gain: k.get("light_live", 0.6) }, Class::Flash, cell(C_DOT, 1), [rgba(t.glow, 1.0, 1.0); 2], [0.0; 2], 0.0, true, 0.0));
	}
	blast_parts(k, t, b, &mut v);
	v
}

/// A rocket / missile in flight + its blast (`smoke`: a thin smoke ribbon behind the flame, for rockets the game leaves no smoke of
/// its own behind).
pub fn rocket(prefix: &str, name: &'static str, t: Tint, b: Blast, smoke: bool) -> &'static Look {
	leak(name, rocket_parts(&K { prefix, src: &real }, t, b, smoke))
}

fn rocket_parts(k: &K<'_>, t: Tint, b: Blast, smoke: bool) -> Vec<Part> {
	let t = bright(k, t);
	let w = warm(&t);
	let s = k.get("size", 1.0);
	let (core, tw) = (k.get("core", 0.7) * s, k.get("trail_w", 0.32) * s);
	let l = When::Live;
	let mut v = vec![
		part(l, Kind::Sprite { fps: 18.0 }, Class::Sprite, cell(C_NOISE, 4), [rgba(t.glow, 2.2, 0.95); 2], [core; 2], 0.0, true, 0.8),
		part(l, Kind::Sprite { fps: 0.0 }, Class::Sprite, cell(C_DOT, 1), [rgba(t.core, 2.4, 1.0); 2], [0.45 * core; 2], 0.0, true, 1.0),
		part(l, Kind::Trail { points: 6 }, Class::Trail, cell(C_STREAK, 1), [rgba(t.glow, 1.8, 0.8); 2], [tw; 2], 0.0, true, 0.6),
	];
	if smoke && k.get("smoke_trail_on", 1.0) != 0.0 {
		// [b138 LG] R68: an alpha-over saturated streak under the additive trail (it washes out on snow / sand); only where the kit draws the smoke (the Minirocket keeps the game's own).
		v.push(part(l, Kind::Trail { points: 6 }, Class::Trail, cell(C_STREAK, 1), [rgba(super::look_bolt::deep(t.glow), 1.0, k.get("deep_a", 0.55)); 2], [0.7 * tw; 2], 0.0, false, 0.0));
		v.push(part(l, Kind::Trail { points: 8 }, Class::Smoke, cell(C_PUFF, 1), [rgba(t.smoke, 1.3, 0.35); 2], [2.2 * tw; 2], 0.0, false, 0.0));
	}
	// [b137 G] R67: the exhaust lights the ground along the rocket's last two fields of flight. Where the pack also feeds the rocket as
	// a weapon light (shotlight.rs: R&C1 Devastator / R.Y.N.O., R&C2 Minirocket / Seeker / RYNO II) that light wins (`merged` dims a
	// kit light within 2 m of a shot light), so it is lit once; the others (R&C1 Visibomb missile) light only through this one.
	v.push(part(l, Kind::LineLight { reach: k.get("light_reach", 4.5), gain: k.get("light_live", 1.0), flick: 0.12, back: 2, tail: 0.0 }, Class::Flash, cell(C_DOT, 1), [rgba(t.glow, 1.0, 1.0); 2], [0.0; 2], 0.0, true, 0.0));
	let n = k.get("launch_n", 8.0);
	v.push(part(When::Birth, Kind::Flash, Class::Flash, still(S_STAR, w, cell(C_STAR, 1)), [rgba(t.core, 2.0, 1.0), rgba(t.glow, 1.0, 0.0)], [0.9 * s, 0.35 * s], 0.07, true, 1.0));
	v.push(part(When::Birth, burst(n, [2.0, 6.0], ROUND, 6.0, 3.0, 0.03, -1.0), Class::Spark, still(S_SPARK, w, cell(C_DOT, 1)), [rgba(t.spark, 1.8, 1.0), rgba(t.spark, 0.8, 0.0)], [0.06, 0.02], 0.25, true, 0.8));
	v.push(Part { additive: false, ..part(When::Birth, burst(k.get("deep_n", 6.0), [2.0, 6.0], ROUND, 6.0, 3.0, 0.03, -1.0), Class::Spark, cell(C_DOT, 1), [rgba(super::look_bolt::deep(t.glow), 1.0, 0.9), rgba(super::look_bolt::deep(t.glow), 0.6, 0.0)], [0.055, 0.02], 0.25, false, 0.0) }); // [b138 LG] R68: alpha-over launch sparks
	blast_parts(k, t, b, &mut v);
	v
}

/// A hovering mine (`core`: its own colour; `ring`: the proximity ring's radius, m) + its blast.
pub fn mine(prefix: &str, name: &'static str, core: [f32; 3], t: Tint, b: Blast, ring: f32) -> &'static Look {
	leak(name, mine_parts(&K { prefix, src: &real }, core, t, b, ring))
}

fn mine_parts(k: &K<'_>, core: [f32; 3], t: Tint, b: Blast, ring: f32) -> Vec<Part> {
	let t = bright(k, t);
	let w = warm(&t);
	let s = k.get("size", 1.0);
	let c = core.map(|v| v * k.get("bright", 1.0));
	let (dot, halo, ring) = (k.get("core", 0.5) * s, k.get("halo", 1.3) * s, k.get("ring", ring).max(0.0));
	let l = When::Live;
	let mut v = vec![
		part(l, Kind::Sprite { fps: 6.0 }, Class::Sprite, cell(C_NOISE, 4), [rgba(c, 2.0, 0.9); 2], [dot; 2], 0.0, true, 0.9),
		part(l, Kind::Sprite { fps: 0.0 }, Class::Sprite, cell(C_DOT, 1), [rgba([1.0, 0.9, 0.85], 2.2, 1.0); 2], [0.45 * dot; 2], 0.0, true, 1.0),
		part(l, Kind::Sprite { fps: 0.0 }, Class::Sprite, cell(C_PUFF, 1), [rgba(c, 0.9, 0.4); 2], [halo; 2], 0.0, true, 0.5),
		part(l, Kind::Light { reach: 2.5, gain: k.get("light_live", 0.5) }, Class::Flash, cell(C_DOT, 1), [rgba(c, 1.0, 1.0); 2], [0.0; 2], 0.0, true, 0.0),
		part(When::Birth, Kind::Flash, Class::Flash, still(S_STAR, w, cell(C_STAR, 1)), [rgba(c, 2.0, 1.0), rgba(c, 1.0, 0.0)], [0.8 * s, 0.3 * s], 0.08, true, 1.0),
	];
	if ring > 0.0 {
		v.push(part(l, Kind::Decal, Class::Trail, cell(C_RING, 1), [rgba(c, 0.6, 0.35); 2], [2.0 * ring; 2], 0.0, true, 0.2));
	}
	blast_parts(k, t, b, &mut v);
	v
}

/// A bounce (a one-field point): sparks up off the ground and a small flash.
pub fn bounce(prefix: &str, name: &'static str, t: Tint) -> &'static Look {
	leak(name, bounce_parts(&K { prefix, src: &real }, t))
}

fn bounce_parts(k: &K<'_>, t: Tint) -> Vec<Part> {
	let t = bright(k, t);
	let w = warm(&t);
	let b = When::Birth;
	vec![
		part(b, burst(k.get("bounce_n", 12.0), [2.0, 6.0], 1.1, 9.8, 1.5, 0.03, 0.2), Class::Spark, still(S_SPARK, w, cell(C_DOT, 1)), [rgba(t.spark, 1.8, 1.0), rgba(t.spark, 0.8, 0.0)], [0.06, 0.02], 0.4, true, 0.8),
		part(b, Kind::Flash, Class::Flash, still(S_STAR, w, cell(C_STAR, 1)), [rgba(t.core, 1.8, 1.0), rgba(t.glow, 1.0, 0.0)], [0.6, 0.25], 0.06, true, 1.0),
	]
}

#[cfg(test)]
mod tests {
	use super::super::budget::{px_cost, scale};
	use super::*;

	fn k() -> K<'static> {
		K { prefix: "t", src: &|_, v| v }
	}

	const B: Blast = Blast { r: 6.0, fireball: false, ground: true, smoke: 1.0 };

	/// Pixels a look's made parts cover at their largest, `dist` m away, at High (`px_per_m` = pixels of 1 m at 1 m).
	fn peak_px(parts: &[Part], dist: f32, px_per_m: f32) -> f32 {
		parts.iter().map(|p| {
			let n = match p.kind {
				Kind::Burst { count, .. } => (count as f32 * scale(3)).max(1.0),
				Kind::Light { .. } | Kind::Trail { .. } => 0.0,
				_ => 1.0,
			};
			n * px_cost(p.size[0].max(p.size[1]), dist, px_per_m)
		}).sum()
	}

	fn check(parts: &[Part]) {
		for p in parts {
			assert!(p.colour.iter().flatten().all(|c| c.is_finite() && *c >= 0.0));
			let bk = book::is_book(p.cell.layer);
			let cap = if bk { book::FRAMES as u32 } else { GRID * GRID };
			assert!((p.cell.first + p.cell.frames) as u32 <= cap, "inside the layer / book");
			assert!(bk || (p.cell.layer as u32) < super::super::atlas::layers());
			if p.when != When::Live && !matches!(p.kind, Kind::Light { .. }) {
				assert!(p.life > 0.0, "a made part lives");
			}
		}
	}

	/// [b133 WA] Every explosive look: live parts on the shot, a blast at its death, numbers sane, the code layer only.
	#[test]
	fn explosive_looks_have_live_parts_and_a_blast() {
		let n = |v: &[Part], w: When| v.iter().filter(|p| p.when == w).count();
		let bomb = bomb_parts(&k(), FIRE, B, true);
		assert_eq!((n(&bomb, When::Live), n(&bomb, When::Birth)), (4, 0));
		assert!(n(&bomb, When::Death) >= 8);
		let rocket = rocket_parts(&k(), FIRE, Blast { ground: false, ..B }, true);
		assert_eq!((n(&rocket, When::Live), n(&rocket, When::Birth)), (6, 3), "[b138 LG] + the deep streak and the launch sparks");
		assert!(rocket.iter().any(|p| p.when == When::Live && matches!(p.kind, Kind::LineLight { back: 2, .. })), "[b137 G] the exhaust light along the flight");
		assert!(!rocket.iter().any(|p| p.kind == Kind::Decal), "no ground ring for a rocket hitting a wall");
		let mine = mine_parts(&k(), [1.0, 0.2, 0.1], FIRE, B, 3.0);
		assert!(mine.iter().any(|p| p.when == When::Live && p.kind == Kind::Decal && p.size[0] == 6.0), "proximity ring 3 m");
		let bounce = bounce_parts(&k(), FIRE);
		assert!(bounce.iter().all(|p| p.when == When::Birth));
		for v in [&bomb, &rocket, &mine, &bounce] {
			check(v);
		}
	}

	/// [b133 WA] Only a blast with `fireball` draws its own fireball (the pack's fire burst is never doubled); smoke 0 = no smoke.
	/// [b133 WA2] The fireball is the fire book (64 frames, warm palette), the cloud the smoke book on the fireball's own path, puffs
	/// round it.
	#[test]
	fn fireball_and_smoke_follow_the_blast() {
		let is_ball = |p: &&Part| p.class == Class::Sprite && p.when == When::Death && !p.additive;
		let mut v = Vec::new();
		blast_parts(&k(), FIRE, B, &mut v);
		assert!(!v.iter().any(|p| is_ball(&p)));
		let smoke: Vec<_> = v.iter().filter(|p| p.class == Class::Smoke).collect();
		assert_eq!(smoke.len(), 2, "the cloud and the puffs");
		assert!(smoke.iter().all(|p| p.cell == book::cell("smoke", book::PAL_SMOKE).unwrap()));
		v.clear();
		blast_parts(&k(), FIRE, Blast { fireball: true, smoke: 0.0, ..B }, &mut v);
		assert!(!v.iter().any(|p| p.class == Class::Smoke));
		let fire = v.iter().find(is_ball).expect("a fireball");
		assert_eq!(fire.cell, book::cell("fire", book::PAL_WARM).unwrap(), "the fire book");
		assert_eq!(fire.cell.frames, 64);
		v.clear();
		blast_parts(&k(), FIRE, Blast { fireball: true, ..B }, &mut v);
		let fire = *v.iter().find(is_ball).unwrap();
		let cloud = v.iter().find(|p| p.class == Class::Smoke && matches!(p.kind, Kind::Burst { count: 1, .. })).expect("the cloud");
		// [b134 WA3] The cloud leaves on the fireball's path (same start speed, cone and drag) and rises faster.
		let (Kind::Burst { speed: fs, cone: fc, gravity: fg, drag: fd, .. }, Kind::Burst { speed: cs, cone: cc, gravity: cg, drag: cd, .. }) = (fire.kind, cloud.kind) else { panic!() };
		assert!(fs == cs && fc == cc && fd == cd && cg < fg, "the cloud starts on the fire's path and rises faster");
		assert!(cloud.life > 2.0 * fire.life && cloud.size[1] > fire.size[1], "the cloud outlives and outgrows the fire");
		// [b134 WA3] An additive copy of the fire book on the same path blooms the hot core and fades as it cools.
		let add = v.iter().find(|p| p.additive && p.cell == fire.cell).expect("the fireball's additive bloom");
		assert!(add.kind == fire.kind && add.colour[0][0] > 0.0 && add.colour[1][0] == 0.0);
	}

	/// [b134 WA3] Tour 133 A (`b133/tour/A/hv_pair.jpg`): the cloud was a dark wall (3.0 .. 3.5 x r, opacity 0.9 from birth, shade
	/// x1.5) that covered the fire and the enemies, the ground ring a pink disc. Now: the cloud is at most 2.8 x r, starts nearly clear
	/// (the fire under it shows) and thickens late, its shade lighter; the ground ring is off unless asked for.
	#[test]
	fn the_cloud_is_no_wall_and_the_ground_ring_is_off() {
		let mut v = Vec::new();
		blast_parts(&k(), FIRE, B, &mut v);
		assert!(!v.iter().any(|p| p.kind == Kind::Decal), "no ground ring by default");
		let cloud = v.iter().find(|p| p.class == Class::Smoke && matches!(p.kind, Kind::Burst { count: 1, .. })).unwrap();
		assert!(cloud.size[1] <= 2.8 * B.r + 1e-4, "cloud {:?}", cloud.size);
		assert!(cloud.colour[0][3] <= 0.1 && cloud.colour[1][3] >= 0.5, "thickens late");
		assert!(cloud.colour[0][0] >= 0.22 * 2.0, "a lit grey, not black");
		let on = K { prefix: "t", src: &|n, v| if n == "t_ground_on" { 1.0 } else { v } };
		v.clear();
		blast_parts(&on, FIRE, B, &mut v);
		assert!(v.iter().any(|p| p.kind == Kind::Decal), "the knob brings the ring back");
	}

	/// [b133 WA2] Gold (R&C1's gold bomb / mine: bigger radii, a warm tint) and blue blasts use the same books: the fire book in the warm
	/// or the cold palette, sizes scaled by the radius.
	#[test]
	fn gold_and_blue_blasts_use_the_same_books() {
		let gold = Tint { core: [1.0, 0.95, 0.7], glow: [1.0, 0.8, 0.25], spark: [1.0, 0.85, 0.4], smoke: [0.25, 0.22, 0.18] };
		let blue = Tint { glow: [0.25, 0.5, 1.0], ..FIRE };
		let ball = |t: Tint, r: f32| {
			let mut v = Vec::new();
			blast_parts(&k(), t, Blast { r, fireball: true, ground: true, smoke: 1.2 }, &mut v);
			check(&v);
			*v.iter().find(|p| p.class == Class::Sprite && p.when == When::Death && !p.additive).unwrap()
		};
		let (g, n, b) = (ball(gold, 5.5), ball(FIRE, 2.5), ball(blue, 3.0));
		assert_eq!(g.cell, book::cell("fire", book::PAL_WARM).unwrap());
		assert_eq!(g.cell, n.cell);
		assert_eq!(b.cell, book::cell("fire", book::PAL_COLD).unwrap());
		assert_eq!(b.cell.layer % 8, g.cell.layer % 8, "the same book, another palette");
		assert!((g.size[0] / n.size[0] - 5.5 / 2.5).abs() < 1e-4, "scaled by the radius");
	}

	/// [b133 WA] Warm blasts use the Codex still pieces (ring, star, spark), a blue one the code layer (the art's colours are baked).
	#[test]
	fn still_pieces_for_warm_tints_only() {
		let l = super::super::atlas::layer("blast_still");
		assert!(l > 0);
		let ring = |t: Tint| {
			let mut v = Vec::new();
			blast_parts(&k(), t, B, &mut v);
			v.iter().find(|p| matches!(p.kind, Kind::Sprite { .. }) && p.size[1] > 2.0 * p.size[0] * 3.0).map(|p| p.cell).unwrap()
		};
		assert_eq!(ring(FIRE), Cell { layer: l, first: S_RING, frames: 1, grid: 2 });
		let blue = Tint { glow: [0.25, 0.5, 1.0], ..FIRE };
		assert_eq!(ring(blue).layer, 0);
	}

	/// [b133 WA] Knobs: the radius scales the blast, `_on` drops parts, counts scale.
	#[test]
	fn knobs_scale_and_drop() {
		let src = |n: &str, v: f32| match n {
			"t_r" => 12.0,
			"t_ring_on" | "t_dome_on" => 0.0,
			"t_sparks" => 2.0,
			_ => v,
		};
		let mut v = Vec::new();
		blast_parts(&K { prefix: "t", src: &src }, FIRE, B, &mut v);
		assert!(!v.iter().any(|p| p.cell.first == C_RING && matches!(p.kind, Kind::Sprite { .. })));
		assert!(!v.iter().any(|p| p.cell.first == C_PUFF && p.class == Class::Flash));
		let flash = v.iter().find(|p| p.kind == Kind::Flash).unwrap();
		assert_eq!(flash.size[0], 0.9 * 12.0);
		let sparks = v.iter().find(|p| p.class == Class::Spark).unwrap();
		assert!(matches!(sparks.kind, Kind::Burst { count: 113, .. }), "{:?}", sparks.kind); // 2 x 40 x sqrt(2)
	}

	/// [b133 WA] GPU budget (the kit's ~0.015 ms per Mpx): the biggest blast (a 9 m Mini-Nuke with ground ring, smoke and a fireball),
	/// every part at its largest at once, on a 2560 x 1440 picture (70 degree fov). [b133 WA2] Two cases, each card's pixels capped at
	/// the picture (a card never draws more than the screen): (1) the fireball filling a third of the picture's height (~37 m away):
	/// 2.3 Mpx (<= 3 Mpx asserted = 0.05 ms); (2) inside the blast, 10 m away: 21.5 Mpx (was <= 20 Mpx without the cap and without the
	/// smoke cloud; <= 22 Mpx asserted = 0.33 ms; the kit's `budget::fit` caps a frame at 16 Mpx at High anyway).
	#[test]
	fn the_biggest_blast_fits_the_budget_at_1440p() {
		let ppm = 1440.0 / (2.0 * (35.0f32).to_radians().tan());
		let screen = 2560.0 * 1440.0;
		let capped = |parts: &[Part], dist: f32| -> f32 {
			parts.iter().map(|p| {
				let n = match p.kind {
					Kind::Burst { count, .. } => (count as f32 * scale(3)).max(1.0),
					Kind::Light { .. } | Kind::Trail { .. } => 0.0,
					_ => 1.0,
				};
				n * px_cost(p.size[0].max(p.size[1]), dist, ppm).min(screen)
			}).sum()
		};
		let mut v = Vec::new();
		blast_parts(&k(), FIRE, Blast { r: 9.0, fireball: true, ground: true, smoke: 1.0 }, &mut v);
		let ball = v.iter().find(|p| p.class == Class::Sprite && p.when == When::Death && !p.additive).unwrap();
		let third = 0.8 * ball.size[1] * ppm / 480.0; // the ball (~0.8 of its card at its largest) 480 rows high
		let far = capped(&v, third);
		assert!(far <= 3.0e6, "{far} px at {third} m");
		let near = capped(&v, 10.0);
		// [b134 SC] + the scorch's card (~0.9 Mpx at 10 m: the kit's budget never counts it, it sorts far away; its real fill is the
		// mark's disc on screen).
		assert!(near <= 23.0e6, "{near} px");
		let rocket = rocket_parts(&k(), FIRE, Blast { r: 4.0, fireball: false, ground: false, smoke: 0.6 }, true);
		assert!(peak_px(&rocket, 10.0, ppm) <= 20.0e6);
	}

	/// [b134 SC] Every blast leaves a scorch mark (look_scorch.rs): one Death part, alpha-over, Debris class (WC2's `no_debris`
	/// drops it with the dark debris), the warm Codex piece, the blast's glow as its hot centre, sized by the blast; `scorch_on` 0
	/// drops it. A small blast's smoke lives shorter than a big one's; the debris takes the tint's smoke colour.
	#[test]
	fn a_blast_leaves_a_scorch_and_small_smoke_is_short() {
		let mut v = Vec::new();
		blast_parts(&k(), FIRE, Blast { ground: false, ..B }, &mut v);
		let marks: Vec<_> = v.iter().filter(|p| scorch::is_mark(p)).collect();
		assert_eq!(marks.len(), 1, "also for a blast with no ground ring: the shader finds the ground or draws nothing");
		let m = marks[0];
		assert!(m.when == When::Death && m.class == Class::Debris && !m.additive && m.life == scorch::LIFE);
		assert_eq!(m.cell, still(S_SCORCH, true, cell(C_PUFF, 1)));
		assert_eq!(&m.colour[0][..3], &FIRE.glow[..]);
		assert!((m.size[1] - 2.0 * scorch::R[1] * B.r).abs() < 1e-4);
		assert!(!v.iter().any(|p| p.glow < 0.0 && !scorch::is_mark(p)));
		let off = K { prefix: "t", src: &|n, v| if n == "t_scorch_on" { 0.0 } else { v } };
		v.clear();
		blast_parts(&off, FIRE, B, &mut v);
		assert!(!v.iter().any(scorch::is_mark));
		let cloud = |r: f32| {
			let mut v = Vec::new();
			blast_parts(&k(), FIRE, Blast { r, ..B }, &mut v);
			v.iter().find(|p| p.class == Class::Smoke && matches!(p.kind, Kind::Burst { count: 1, .. })).unwrap().life
		};
		assert_eq!(cloud(6.0), 4.0, "a Gravity Bomb keeps build 134 WA3's 4 s");
		assert!(cloud(1.2) <= 0.5 * cloud(6.0) + 1e-4 && cloud(2.0) < cloud(4.0) && cloud(20.0) <= 1.15 * 4.0 + 1e-4);
		let debris = |t: Tint| {
			let mut v = Vec::new();
			blast_parts(&k(), t, B, &mut v);
			v.iter().find(|p| p.class == Class::Debris && !p.additive && !scorch::is_mark(p)).unwrap().colour[0]
		};
		let brown = debris(FIRE);
		assert!((brown[0] - 0.253).abs() < 1e-3 && (brown[1] - 0.2).abs() < 1e-3 && (brown[2] - 0.162).abs() < 1e-3, "{brown:?}");
		let violet = debris(Tint { smoke: [0.2, 0.1, 0.3], ..FIRE });
		assert!(violet[2] > violet[0] && violet[2] > violet[1], "a violet blast's debris is violet {violet:?}");
	}

	/// [b134 F1] RV133 B M1: a Gravity Bomb (r 6) and a Mini-Nuke (r 9) blast 2 m from the eye keep the fireball and the smoke cloud
	/// through the frame budget (budget.rs `fit`) at every Particles quality, on a 2560 x 1440 and a 3840 x 2160 picture (70 degree
	/// view), from birth to late in the fireball's life (the cards grow: build 133 dropped them whole, also mid-life).
	#[test]
	fn a_blast_two_metres_away_keeps_its_fireball_and_cloud() {
		use super::super::budget::fit;
		use super::super::parts::{emit, At};
		for r in [6.0f32, 9.0] {
			let mut parts = Vec::new();
			blast_parts(&k(), FIRE, Blast { r, fireball: true, ground: true, smoke: 1.0 }, &mut parts);
			let (ball, cloud) = (BALL_W * r, CLOUD_W[0] * r);
			for (w, h) in [(2560u32, 1440u32), (3840, 2160)] {
				let ppm = h as f32 / (2.0 * 35f32.to_radians().tan());
				for q in 1..=3u8 {
					let at = At { pos: [0.0, 2.0, 0.0], vel: [0.0, -10.0, 0.0], to: None, normal: Some([0.0, 0.0, 1.0]), rgb: [1.0; 4], hist: &[] };
					let (mut cards, mut lights) = (Vec::new(), Vec::new());
					for p in parts.iter().filter(|p| p.when == When::Death) {
						emit(p, &at, 0.0, q, 7, &mut cards, &mut lights);
					}
					for t in [0.02f32, 0.4, 0.75] {
						let mut kept = cards.clone();
						fit(&mut kept, &mut Vec::new(), [0.0; 3], t, ppm, (w * h) as f32, q);
						let has = |class: Class, size: f32| kept.iter().any(|c| c.class() == class as u32 && c.m[2] == size);
						assert!(has(Class::Sprite, ball), "r {r} {w}x{h} q {q} t {t}: the fireball");
						assert!(has(Class::Smoke, cloud), "r {r} {w}x{h} q {q} t {t}: the cloud");
					}
				}
			}
		}
		// RV133 B n4: a zero light life knob still gives a light that lives.
		let zero = K { prefix: "t", src: &|n, v| if n == "t_light_life" { 0.0 } else { v } };
		let mut v = Vec::new();
		blast_parts(&zero, FIRE, B, &mut v);
		assert!(v.iter().any(|p| matches!(p.kind, Kind::LineLight { .. }) && p.life > 0.0));
	}
}
