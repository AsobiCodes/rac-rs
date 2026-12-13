//! [PC] Weapon effects (b139 WP, R68): SIGNATURE layers for the weapons whose first Enhanced looks read as unchanged in a picture. Each
//! `*_sig` returns a look = the base look's parts + a strong, saturated extra layer (big alpha-over cards in the weapon's own hue, so it
//! shows on sand / snow / metal as well as in the dark, plus additive glints). Game-neutral: a pack hands a base look and a hue.
//! - `hover`: pulsing electric ring + twinkling field on the mine, a big cyan-white electric blast (stretched sparks, two rings).
//! - `spider`: a hot red sensor glow, a skittering spark trail behind the bot, a red blast with a long shock ring.
//! - `zodiac_charge` / `zodiac_pulse`: swirling star vortex while it charges, constellation lines + star glints in the burst wave.
//! - `synth`: a ribbon tether behind each unit, a violet twinkle halo, muzzle sparks at its birth.
//! - `sheep`: a pink morph vortex, wool puffs that float up, pink twinkles (one poof slot of ten: kept small).
//! - `ryno_launch`: a blue launch ring + burst and thick smoke streams per rocket.
//! - `blitz_fan`: a wide fan flash and a fan of long sparks at the muzzle.
//! Each number is a `RAC_TUNE` knob `<prefix>_sig` (size factor of the whole layer, 0 drops it).
//! Split view: these looks are parts of the weapon-effect kit, whose whole draw is gated by `splitview::fx` in `wfx/mod.rs` (`on`).
use super::atlas::{layer, C_DOT, C_PUFF, C_RING, C_STAR, C_STREAK};
use super::look_energy::{E_BURST, E_GLOW, E_PLASMA, E_PLASMA_FRAMES, E_RING, E_SPARK, E_STAR};
use super::look_wave::{SPARKLE, VORTEX};
use super::rows::{Cell, Class, Kind, Look, Part, When};

const PI: f32 = std::f32::consts::PI;

fn knob(prefix: &str, name: &str, d: f32) -> f32 {
	crate::devtune::f32(&format!("{prefix}_{name}"), d)
}

fn code(first: u16) -> Cell {
	Cell { layer: 0, first, frames: 1, grid: 4 }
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

/// The colour with its largest channel at 1 and the rest pushed down: a saturated alpha-over colour that survives bright ground.
fn deep(c: [f32; 3]) -> [f32; 3] {
	super::look_bolt::deep(c)
}

#[allow(clippy::too_many_arguments)]
fn p(when: When, kind: Kind, class: Class, cell: Cell, colour: [[f32; 4]; 2], size: [f32; 2], life: f32, additive: bool, glow: f32) -> Part {
	Part { when, kind, class, cell, colour, tinted: false, size, life, additive, glow }
}

/// A camera-facing card growing from `s0` to `s1` m over `life` s (a ring, a flash, a burst card).
fn card(when: When, cell: Cell, c: [f32; 3], k: f32, a: f32, s: [f32; 2], life: f32, additive: bool) -> Part {
	let (c0, c1) = if additive { (rgba(c, k, a), rgba(c, 0.6 * k, 0.0)) } else { (rgba(deep(c), 1.0, a), rgba(deep(c), 0.7, 0.0)) };
	p(when, Kind::Sprite { fps: 0.0 }, Class::Flash, cell, [c0, c1], s, life, additive, if additive { 0.9 } else { 0.0 })
}

/// A card that sits on the source for as long as it lives (a flipbook running at `fps`).
fn live(cell: Cell, fps: f32, c: [f32; 3], k: f32, a: f32, s: f32, additive: bool) -> Part {
	let col = if additive { rgba(c, k, a) } else { rgba(deep(c), 1.0, a) };
	p(When::Live, Kind::Sprite { fps }, Class::Sprite, cell, [col; 2], [s; 2], 0.0, additive, if additive { 0.8 } else { 0.0 })
}

#[allow(clippy::too_many_arguments)]
fn spray(when: When, n: f32, speed: [f32; 2], cone: f32, g: f32, drag: f32, stretch: f32, floor: f32, cell: Cell, c: [f32; 3], size: [f32; 2], life: f32, additive: bool) -> Part {
	let (c0, c1) = if additive { (rgba(c, 2.0, 1.0), rgba(c, 0.8, 0.0)) } else { (rgba(deep(c), 1.0, 0.9), rgba(deep(c), 0.6, 0.0)) };
	let n = n.round().clamp(0.0, 32.0) as u16;
	p(when, Kind::Burst { count: n, speed, cone, gravity: g, drag, stretch, floor }, Class::Spark, cell, [c0, c1], size, life, additive, if additive { 0.8 } else { 0.0 })
}

fn lamp(when: When, c: [f32; 3], reach: f32, gain: f32, flick: f32, tail: f32, life: f32) -> Part {
	p(when, Kind::LineLight { reach, gain, flick, back: 0, tail }, Class::Flash, code(C_DOT), [rgba(c, 1.0, 1.0); 2], [0.0; 2], life, true, 0.0)
}

fn extend(base: &'static Look, name: &'static str, extra: Vec<Part>) -> &'static Look {
	let mut v: Vec<Part> = base.parts.to_vec();
	v.extend(extra);
	Box::leak(Box::new(Look { name, parts: Box::leak(v.into_boxed_slice()) }))
}

/// A big blast: star flash, two shock rings, a burst card, long stretched sparks (additive + alpha-over), a light dropping to a glow.
fn blast(w: When, c: [f32; 3], hot: [f32; 3], s: f32, sparks: f32, out: &mut Vec<Part>) {
	out.push(card(w, energy(E_STAR, 1), hot, 2.4, 1.0, [3.0 * s, 1.0 * s], 0.14, true));
	// A big see-through colour wash (alpha-over: it tints even a white-hot retail fire).
	out.push(card(w, energy(E_GLOW, 1), c, 1.0, 0.5, [2.0 * s, 9.0 * s], 0.35, false));
	out.push(card(w, energy(E_BURST, 1), c, 1.8, 1.0, [1.5 * s, 4.5 * s], 0.2, true));
	out.push(card(w, energy(E_RING, 1), c, 1.6, 1.0, [0.5 * s, 7.0 * s], 0.42, true));
	out.push(card(w, energy(E_RING, 1), c, 1.0, 0.8, [0.3 * s, 5.0 * s], 0.5, false));
	out.push(card(w, energy(E_RING, 1), hot, 1.2, 0.8, [0.2 * s, 3.2 * s], 0.3, true));
	out.push(spray(w, sparks, [4.0, 14.0], PI, 9.8, 1.6, 0.05, 0.3, code(C_DOT), c, [0.09, 0.025], 0.6, true));
	out.push(spray(w, sparks * 0.5, [3.0, 10.0], PI, 9.8, 1.6, 0.04, 0.3, code(C_DOT), c, [0.08, 0.025], 0.6, false));
	out.push(lamp(w, c, 8.0 * s, 2.4, 0.2, 0.3, 0.55));
}

/// Hoverbomb Gun / Tetrabomb Gun mine: electric blue-white; the mine's own amber core stays.
pub fn hover(base: &'static Look, prefix: &str) -> &'static Look {
	let s = knob(prefix, "sig", 1.0);
	let (c, hot, amber) = ([0.25, 0.75, 1.0], [0.9, 1.0, 1.0], [1.0, 0.6, 0.12]);
	let mut v = vec![
		live(waves(SPARKLE, 4), 9.0, c, 1.6, 0.9, 2.4 * s, true),
		live(energy(E_PLASMA, E_PLASMA_FRAMES), 14.0, hot, 1.5, 0.7, 0.8 * s, true),
		live(energy(E_GLOW, 1), 0.0, amber, 1.3, 0.55, 1.6 * s, true),
		p(When::Live, Kind::Decal, Class::Trail, energy(E_RING, 1), [rgba(c, 1.4, 0.75); 2], [4.4 * s; 2], 0.0, true, 0.4),
		p(When::Live, Kind::Decal, Class::Trail, energy(E_RING, 1), [rgba(deep(c), 1.0, 0.55); 2], [3.0 * s; 2], 0.0, false, 0.0),
		lamp(When::Live, c, 3.5, 0.9, -0.5, 0.0, 0.0),
		card(When::Birth, energy(E_RING, 1), amber, 1.6, 1.0, [0.3, 3.0 * s], 0.3, true),
	];
	blast(When::Death, c, hot, 1.5 * s, 28.0, &mut v);
	extend(base, "hoverbomb signature", v)
}

/// Spiderbot Glove bot: a hot red sensor, a skittering spark trail, a red blast.
pub fn spider(base: &'static Look, prefix: &str) -> &'static Look {
	let s = knob(prefix, "sig", 1.0);
	let (c, hot) = ([1.0, 0.12, 0.06], [1.0, 0.85, 0.7]);
	let mut v = vec![
		live(energy(E_GLOW, 1), 0.0, c, 1.8, 0.8, 2.2 * s, true),
		live(energy(E_GLOW, 1), 0.0, c, 1.0, 0.55, 1.8 * s, false),
		live(energy(E_PLASMA, E_PLASMA_FRAMES), 20.0, hot, 1.4, 0.8, 0.5 * s, true),
		p(When::Live, Kind::Trail { points: 8 }, Class::Trail, code(C_STREAK), [rgba(c, 2.0, 0.9); 2], [0.5 * s; 2], 0.0, true, 0.7),
		p(When::Live, Kind::Trail { points: 8 }, Class::Trail, code(C_STREAK), [rgba(deep(c), 1.0, 0.7); 2], [0.35 * s; 2], 0.0, false, 0.0),
		lamp(When::Live, c, 4.0, 1.0, -0.6, 0.0, 0.0),
		card(When::Birth, energy(E_RING, 1), c, 1.6, 1.0, [0.3, 3.0 * s], 0.3, true),
	];
	blast(When::Death, c, hot, 1.4 * s, 28.0, &mut v);
	extend(base, "spiderbot signature", v)
}

/// Zodiac charge (a vortex of stars and a deep glow while the weapon charges).
pub fn zodiac_charge(base: &'static Look, prefix: &str) -> &'static Look {
	let s = knob(prefix, "sig", 1.0);
	let (c, star) = ([0.45, 0.35, 1.0], [1.0, 0.95, 0.6]);
	let v = vec![
		live(waves(VORTEX, 4), 16.0, c, 1.8, 0.9, 3.2 * s, true),
		live(waves(SPARKLE, 4), 12.0, star, 1.8, 0.9, 2.2 * s, true),
		live(energy(E_GLOW, 1), 0.0, c, 1.0, 0.6, 5.0 * s, false),
		lamp(When::Live, c, 6.0, 1.4, 0.3, 0.0, 0.0),
	];
	extend(base, "zodiac charge signature", v)
}

/// Zodiac pulse: a star-burst wave: huge rings, constellation lines (stretched streaks) and slow star glints.
pub fn zodiac_pulse(base: &'static Look, prefix: &str) -> &'static Look {
	let s = knob(prefix, "sig", 1.0);
	let (c, star) = ([0.45, 0.35, 1.0], [1.0, 0.95, 0.6]);
	let w = When::Birth;
	let v = vec![
		card(w, energy(E_RING, 1), c, 1.8, 1.0, [2.0, 34.0 * s], 0.8, true),
		card(w, energy(E_RING, 1), c, 1.0, 0.8, [1.0, 26.0 * s], 0.9, false),
		card(w, energy(E_RING, 1), star, 1.4, 0.8, [0.5, 14.0 * s], 0.6, true),
		card(w, energy(E_STAR, 1), star, 2.4, 1.0, [9.0 * s, 2.0], 0.25, true),
		card(w, waves(VORTEX, 1), c, 1.8, 0.9, [4.0 * s, 12.0 * s], 0.7, true),
		spray(w, 22.0, [8.0, 20.0], PI, 0.0, 0.6, 0.22, -1.0, code(C_STREAK), star, [0.14, 0.03], 0.9, true),
		spray(w, 16.0, [6.0, 18.0], PI, 0.0, 0.6, 0.18, -1.0, code(C_STREAK), c, [0.12, 0.03], 0.9, false),
		spray(w, 28.0, [2.0, 12.0], PI, -0.5, 1.2, 0.0, -1.0, waves(SPARKLE, 4), star, [0.6, 0.15], 1.3, true),
		lamp(w, c, 14.0 * s, 3.2, -0.2, 0.35, 0.9),
	];
	extend(base, "zodiac pulse signature", v)
}

/// Synthenoid unit: a tether ribbon behind it, a twinkle halo, muzzle sparks at its birth.
pub fn synth(base: &'static Look, prefix: &str) -> &'static Look {
	let s = knob(prefix, "sig", 1.0);
	let (c, hot) = ([0.9, 0.25, 1.0], [1.0, 0.85, 1.0]);
	let v = vec![
		live(waves(SPARKLE, 4), 10.0, c, 1.7, 0.9, 1.8 * s, true),
		live(energy(E_GLOW, 1), 0.0, c, 1.0, 0.55, 1.6 * s, false),
		p(When::Live, Kind::Trail { points: 7 }, Class::Trail, code(C_STREAK), [rgba(c, 2.0, 0.9); 2], [0.45 * s; 2], 0.0, true, 0.7),
		p(When::Live, Kind::Trail { points: 7 }, Class::Trail, code(C_STREAK), [rgba(deep(c), 1.0, 0.7); 2], [0.3 * s; 2], 0.0, false, 0.0),
		lamp(When::Live, c, 3.5, 0.9, -0.4, 0.0, 0.0),
		card(When::Birth, energy(E_STAR, 1), hot, 2.2, 1.0, [2.4 * s, 0.8 * s], 0.12, true),
		card(When::Birth, energy(E_RING, 1), c, 1.6, 1.0, [0.3, 3.5 * s], 0.3, true),
		spray(When::Birth, 14.0, [4.0, 11.0], 0.9, 2.0, 2.0, 0.05, -1.0, code(C_DOT), c, [0.08, 0.025], 0.4, true),
		spray(When::Birth, 8.0, [4.0, 11.0], 0.9, 2.0, 2.0, 0.04, -1.0, code(C_DOT), c, [0.07, 0.025], 0.4, false),
	];
	extend(base, "synthenoid signature", v)
}

/// Sheepinator poof (one of ten slots at once: small counts): a pink morph vortex, wool puffs floating up, twinkles.
pub fn sheep(base: &'static Look, prefix: &str) -> &'static Look {
	let s = knob(prefix, "sig", 1.0);
	let (c, wool) = ([1.0, 0.35, 0.75], [1.0, 0.95, 0.98]);
	let w = When::Birth;
	let v = vec![
		card(w, waves(VORTEX, 4), c, 1.8, 0.9, [1.5 * s, 4.2 * s], 0.7, true),
		card(w, energy(E_RING, 1), c, 1.4, 0.9, [0.4, 5.0 * s], 0.5, false),
		spray(w, 3.0, [0.6, 2.2], PI, -0.8, 1.0, 0.0, -1.0, code(C_PUFF), wool, [0.9 * s, 1.7 * s], 1.3, false),
		spray(w, 3.0, [0.6, 2.2], PI, -0.8, 1.0, 0.0, -1.0, code(C_PUFF), c, [0.6 * s, 1.2 * s], 1.0, false),
		spray(w, 4.0, [1.0, 4.5], PI, -0.6, 1.2, 0.0, -1.0, waves(SPARKLE, 4), c, [0.5, 0.12], 1.2, true),
		lamp(w, c, 5.0, 1.2, -0.2, 0.3, 0.5),
	];
	extend(base, "sheepinator signature", v)
}

/// R.Y.N.O. II rocket launch: a blue launch ring and burst, a hot white-blue spark spray, thick smoke streams behind each rocket.
pub fn ryno_launch(base: &'static Look, prefix: &str) -> &'static Look {
	let s = knob(prefix, "sig", 1.0);
	let (c, hot, smoke) = ([0.3, 0.55, 1.0], [0.9, 0.95, 1.0], [0.85, 0.85, 0.9]);
	let v = vec![
		card(When::Birth, energy(E_STAR, 1), hot, 2.4, 1.0, [3.5 * s, 1.2 * s], 0.14, true),
		card(When::Birth, energy(E_RING, 1), c, 1.8, 1.0, [0.4, 6.0 * s], 0.4, true),
		card(When::Birth, energy(E_RING, 1), c, 1.0, 0.8, [0.3, 4.0 * s], 0.45, false),
		card(When::Birth, energy(E_BURST, 1), c, 1.7, 1.0, [1.2 * s, 3.5 * s], 0.18, true),
		spray(When::Birth, 18.0, [3.0, 10.0], 0.8, 2.0, 2.0, 0.06, -1.0, code(C_DOT), c, [0.09, 0.025], 0.45, true),
		spray(When::Birth, 8.0, [0.8, 3.0], PI, -0.3, 1.2, 0.0, -1.0, code(C_PUFF), smoke, [0.7 * s, 1.9 * s], 1.6, false),
		p(When::Live, Kind::Trail { points: 8 }, Class::Smoke, code(C_PUFF), [rgba(deep(smoke), 0.8, 0.55); 2], [1.0 * s; 2], 0.0, false, 0.0),
		p(When::Live, Kind::Trail { points: 6 }, Class::Trail, code(C_STREAK), [rgba(c, 2.2, 0.9); 2], [0.5 * s; 2], 0.0, true, 0.8),
	];
	extend(base, "ryno launch signature", v)
}

/// Blitz Gun muzzle: a wide fan flash, long fan sparks and a short orange light.
pub fn blitz_fan(base: &'static Look, prefix: &str) -> &'static Look {
	let s = knob(prefix, "sig", 1.0);
	let (c, hot) = ([1.0, 0.5, 0.12], [1.0, 0.95, 0.8]);
	let w = When::Birth;
	let v = vec![
		card(w, energy(E_STAR, 1), hot, 2.4, 1.0, [3.8 * s, 1.0 * s], 0.09, true),
		card(w, energy(E_SPARK, 1), c, 2.0, 1.0, [1.0 * s, 4.0 * s], 0.11, true),
		card(w, energy(E_BURST, 1), c, 1.8, 0.9, [1.0 * s, 3.0 * s], 0.12, false),
		spray(w, 26.0, [8.0, 22.0], 0.75, 3.0, 2.0, 0.07, -1.0, code(C_DOT), c, [0.09, 0.025], 0.35, true),
		spray(w, 14.0, [6.0, 16.0], 0.75, 3.0, 2.0, 0.05, -1.0, code(C_DOT), c, [0.08, 0.025], 0.35, false),
		lamp(w, c, 6.0, 2.0, 0.0, 0.3, 0.14),
	];
	extend(base, "blitz gun fan signature", v)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn base() -> &'static Look {
		Box::leak(Box::new(Look { name: "base", parts: Box::leak(Vec::<Part>::new().into_boxed_slice()) }))
	}

	/// Every signature adds parts, in alpha-over as well as additive, with finite sizes and colours.
	#[test]
	fn signatures_add_strong_alpha_over_and_additive_parts() {
		let b = base();
		for look in [hover(b, "t"), spider(b, "t"), zodiac_charge(b, "t"), zodiac_pulse(b, "t"), synth(b, "t"), sheep(b, "t"), ryno_launch(b, "t"), blitz_fan(b, "t")] {
			assert!(look.parts.len() >= 4, "{}", look.name);
			assert!(look.parts.iter().any(|q| q.additive) && look.parts.iter().any(|q| !q.additive), "{}", look.name);
			for q in look.parts {
				assert!(q.size.iter().chain(q.colour.iter().flatten()).all(|v| v.is_finite()), "{}", look.name);
			}
		}
	}

	/// A card the blast makes is big (the point of the layer): more than 3 m at its end.
	#[test]
	fn the_hover_blast_is_big() {
		let l = hover(base(), "t");
		assert!(l.parts.iter().filter(|q| q.when == When::Death).any(|q| q.size[1] >= 6.0));
	}

	/// The ring of a Zodiac pulse is the widest card of any signature here.
	#[test]
	fn the_zodiac_wave_is_huge() {
		let l = zodiac_pulse(base(), "t");
		assert!(l.parts.iter().any(|q| q.size[1] >= 30.0));
	}

	#[test]
	fn c_ring_and_star_are_referenced() {
		assert_ne!(C_RING, C_STAR);
	}
}
