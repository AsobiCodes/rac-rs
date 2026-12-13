//! [PC] Weapon effects (b133 WB): the energy-weapon looks, game-neutral (any pack's beam / arc / plasma / shock weapon; R&C2's Pulse
//! Rifle, Plasma Coil, Tesla Claw, Blitz Cannon and Sheepinator first, rac2/wfx_guns.rs). Looks a pack's rows name:
//! - `beam`: a fed point (`pos` = the muzzle, `to` = the hit): a wide scrolling noise glow ribbon + a thin hot core streak from the
//!   muzzle to the hit, a hot dot and a light on the muzzle; at its birth a star flash.
//! - `hit`: a fed point or a sprite at a hit: a soft halo and a light while it lives; at its birth a star flash, a shock ring and sparks.
//! - `arc`: a fed point with `to`: one segment of an electric arc (a glow streak + a thin white core). The pack chains several
//!   segments with jagged middle points and moves them every field, so the arcs crackle.
//! - `orb`: a fed point (a plasma ball): a white core, a churning body flipbook, a wide halo, a light; a flash at its birth; at its
//!   death a star flash, a ring and sparks.
//! - `crackle`: a sprite row TINTED by the sprite's own colour (any energy sparkle): a few tiny stretched sparks at its birth and a
//!   soft halo while it lives.
//! - `shock`: a sprite row, made once at the sprite's birth: an expanding ring, a star flash, round sparkles, a short light.
//! - `halo`: a sprite row tinted by the sprite's own colour: a soft glow while it lives.
//! Every number is a `RAC_TUNE` knob `<prefix>_<name>` (read once, when the rows are built; no rebuild). Art: the "energy" layer
//! (tools/wfx_energy/gen.py: an 8-frame plasma loop, two tileable arcs, a tileable beam helix, ring, star, glow, spark, burst) + the
//! code layer's dot / streak.

use super::atlas::{C_DOT, C_STREAK};
use super::rows::{Cell, Class, Kind, Look, Part, When};

/// An energy weapon's colours (linear, 1.0 = full): the white-hot core, the coloured glow, the sparks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnergyTint {
	pub core: [f32; 3],
	pub glow: [f32; 3],
	pub spark: [f32; 3],
}

fn knob(prefix: &str, name: &str, d: f32) -> f32 {
	crate::devtune::f32(&format!("{prefix}_{name}"), d)
}

const fn cell(first: u16, frames: u16) -> Cell {
	Cell { layer: 0, first, frames, grid: 4 }
}

/// Cells of the "energy" art layer (tools/wfx_energy/gen.py).
pub const E_PLASMA: u16 = 0;
pub const E_PLASMA_FRAMES: u16 = 8;
pub const E_ARC_A: u16 = 8;
pub const E_ARC_B: u16 = 9;
pub const E_BEAM: u16 = 10;
pub const E_RING: u16 = 11;
pub const E_STAR: u16 = 12;
pub const E_GLOW: u16 = 13;
pub const E_SPARK: u16 = 14;
pub const E_BURST: u16 = 15;

/// A cell of the "energy" layer (found by name: the layer order is free).
fn ecell(first: u16, frames: u16) -> Cell {
	Cell { layer: super::atlas::layer("energy"), first, frames, grid: 4 }
}

fn rgba(c: [f32; 3], k: f32, a: f32) -> [f32; 4] {
	[c[0] * k, c[1] * k, c[2] * k, a]
}

/// The tint with the knobs `<prefix>_gr / _gg / _gb` (glow colour) applied.
fn tuned(prefix: &str, t: EnergyTint) -> EnergyTint {
	EnergyTint { glow: [knob(prefix, "gr", t.glow[0]), knob(prefix, "gg", t.glow[1]), knob(prefix, "gb", t.glow[2])], ..t }
}

fn leak(name: &'static str, parts: Vec<Part>) -> &'static Look {
	Box::leak(Box::new(Look { name, parts: Box::leak(parts.into_boxed_slice()) }))
}

#[allow(clippy::too_many_arguments)]
fn part(when: When, kind: Kind, class: Class, cell: Cell, colour: [[f32; 4]; 2], size: [f32; 2], life: f32, glow: f32) -> Part {
	Part { when, kind, class, cell, colour, tinted: false, size, life, additive: true, glow }
}

fn burst(count: f32, speed: [f32; 2], cone: f32, gravity: f32, drag: f32, stretch: f32) -> Kind {
	Kind::Burst { count: count.round().clamp(0.0, 512.0) as u16, speed, cone, gravity, drag, stretch, floor: -1.0 }
}

const ROUND: f32 = std::f32::consts::PI;

/// The beam (a `Src::Point` row; the pack feeds `pos` = muzzle, `to` = hit).
/// [b134 WS] brighter and thicker (the Pulse Rifle's beam read as the retail one alone): a wide soft sleeve round the helix glow, a
/// hotter / wider core, a bigger muzzle star and head, the line light along the beam twice as strong.
pub fn beam(prefix: &str, name: &'static str, t: EnergyTint) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let glow = k("glow", 1.0);
	let core = rgba(t.core, k("core_k", 2.6), 1.0);
	let halo = rgba(t.glow, k("glow_k", 1.8), k("glow_a", 0.85));
	let sleeve = rgba(t.glow, k("sleeve_k", 1.2), k("sleeve_a", 0.45));
	let muz = k("muz", 1.2);
	leak(
		name,
		vec![
			part(When::Live, Kind::Beam { scroll: 0.0 }, Class::Trail, cell(C_STREAK, 1), [sleeve; 2], [k("sleeve_w", 1.1); 2], 0.0, glow),
			part(When::Live, Kind::Beam { scroll: k("scroll", 2.5) }, Class::Trail, ecell(E_BEAM, 1), [halo; 2], [k("glow_w", 0.55); 2], 0.0, glow),
			part(When::Live, Kind::Beam { scroll: 0.0 }, Class::Trail, cell(C_STREAK, 1), [core; 2], [k("core_w", 0.16); 2], 0.0, glow),
			// [b138 LG] R68: an alpha-over saturated sleeve under the additive beam.
			Part { additive: false, ..part(When::Live, Kind::Beam { scroll: 0.0 }, Class::Trail, cell(C_STREAK, 1), [rgba(super::look_bolt::deep(t.glow), 1.0, k("deep_a", 0.6)); 2], [k("deep_w", 0.4); 2], 0.0, 0.0) },
			part(When::Live, Kind::Flash, Class::Flash, ecell(E_SPARK, 1), [core; 2], [k("head", 0.6); 2], 0.0, glow),
			part(When::Live, Kind::Light { reach: k("reach", 5.0), gain: k("light", 1.8) }, Class::Flash, cell(C_DOT, 1), [rgba(t.glow, 1.0, 1.0); 2], [0.0; 2], 0.0, 0.0),
			part(When::Birth, Kind::Flash, Class::Flash, ecell(E_STAR, 1), [core, rgba(t.glow, 1.0, 0.0)], [muz, muz * 0.4], k("muz_life", 0.1), glow),
		],
	)
}

/// A hit (a `Src::Point` row at the hit, or a `Src::Sprite` row, drawn over it).
/// [b134 WS] a hot core dot and a bigger halo while it lives, a stronger light, a bigger star / burst / ring and more sparks at birth.
pub fn hit(prefix: &str, name: &'static str, t: EnergyTint) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let glow = k("glow", 1.0);
	let flash = k("hit_flash", 2.4);
	let spark = rgba(t.spark, 1.8, 1.0);
	let fade = rgba(t.spark, 0.7, 0.0);
	let ring = k("hit_ring", 3.0);
	leak(
		name,
		vec![
			part(When::Live, Kind::Sprite { fps: 0.0 }, Class::Sprite, cell(C_DOT, 1), [rgba(t.core, k("hit_core_k", 2.0), 1.0); 2], [k("hit_core", 0.45); 2], 0.0, glow),
			part(When::Live, Kind::Sprite { fps: 0.0 }, Class::Sprite, ecell(E_GLOW, 1), [rgba(t.glow, 1.3, k("hit_halo_a", 0.7)); 2], [k("hit_halo", 1.8); 2], 0.0, glow),
			part(When::Live, Kind::Light { reach: k("hit_reach", 5.0), gain: k("hit_light", 2.0) }, Class::Flash, cell(C_DOT, 1), [rgba(t.glow, 1.0, 1.0); 2], [0.0; 2], 0.0, 0.0),
			// [b138 LG] R68: alpha-over sparks and a scorch dot at the hit (visible on snow / sand where the additive ones vanish).
			super::look_bolt::deep_sparks(When::Birth, k("deep_n", 8.0).max(0.0) as u16, [2.0, 7.0], ROUND, 9.8, k("stretch", 0.035), 1.5, 0.4, super::look_bolt::deep(t.glow), 0.9),
			super::look_bolt::scorch_dot(t.glow, k("scorch_r", 0.45), k("scorch_life", 6.0), k("scorch_a", 0.6)),
			part(When::Birth, Kind::Flash, Class::Flash, ecell(E_STAR, 1), [rgba(t.core, 2.0, 1.0), rgba(t.glow, 1.0, 0.0)], [flash, flash * 0.35], k("hit_flash_life", 0.15), glow),
			part(When::Birth, Kind::Sprite { fps: 0.0 }, Class::Flash, ecell(E_BURST, 1), [rgba(t.glow, 1.8, 1.0), rgba(t.glow, 1.0, 0.0)], [k("hit_burst", 2.0); 2], k("hit_burst_life", 0.12), glow),
			part(When::Birth, Kind::Sprite { fps: 0.0 }, Class::Flash, ecell(E_RING, 1), [rgba(t.glow, 1.6, 0.95), rgba(t.glow, 0.8, 0.0)], [0.3, ring], k("hit_ring_life", 0.28), glow),
			part(
				When::Birth,
				burst(k("hit_n", 20.0), [k("hit_v0", 2.0), k("hit_v1", 8.0)], ROUND, k("hit_g", 3.0), k("hit_drag", 3.0), k("stretch", 0.035)),
				Class::Spark,
				cell(C_DOT, 1),
				[spark, fade],
				[0.07, 0.025],
				k("hit_life", 0.4),
				glow,
			),
		],
	)
}

/// One arc segment (a `Src::Point` row with `to`; the pack makes the jagged chain).
pub fn arc(prefix: &str, name: &'static str, t: EnergyTint) -> &'static Look {
	arc_lit(prefix, name, t, 3.5, 0.5)
}

/// [b137 G] R67: `arc` whose segment light has reach `reach` (m) and brightness `gain` by default (knobs `arc_reach` / `arc_light`):
/// a claw's arc lights the world along its whole length as brightly as its target glow (the spans make pieces, lamp.rs `pieces`),
/// a coil's small arcs round its ball stay faint (`arc`).
pub fn arc_lit(prefix: &str, name: &'static str, t: EnergyTint, reach: f32, gain: f32) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let glow = k("glow", 0.9);
	let core = rgba(t.core, k("core_k", 1.8), 1.0);
	let halo = rgba(t.glow, k("glow_k", 1.2), k("glow_a", 0.55));
	leak(
		name,
		vec![
			part(When::Live, Kind::Beam { scroll: k("arc_scroll", 5.0) }, Class::Trail, ecell(E_ARC_A, 1), [halo; 2], [k("arc_glow_w", 0.22); 2], 0.0, glow),
			part(When::Live, Kind::Beam { scroll: -k("arc_scroll2", 3.0) }, Class::Trail, ecell(E_ARC_B, 1), [core; 2], [k("arc_core_w", 0.12); 2], 0.0, glow),
			// [b138 LG] R68: an alpha-over saturated thread under the additive arc (additive light washes out on snow / sand).
			Part { additive: false, ..part(When::Live, Kind::Beam { scroll: 0.0 }, Class::Trail, cell(C_STREAK, 1), [rgba(super::look_bolt::deep(t.glow), 1.0, k("deep_a", 0.7)); 2], [k("deep_w", 0.14); 2], 0.0, 0.0) },
			// [b133 WL] the segment lights the world along it with an electric jitter; [b137 G] the spans of one arc make up to 3 pieces,
			// each jittering on its own (lamp.rs `pieces`).
			part(When::Live, Kind::LineLight { reach: k("arc_reach", reach), gain: k("arc_light", gain), flick: -k("arc_flick", 0.5), back: 0, tail: 0.0 }, Class::Flash, cell(C_DOT, 1), [rgba(t.glow, 1.0, 1.0); 2], [0.0; 2], 0.0, 0.0),
		],
	)
}

/// A plasma ball (a `Src::Point` row on the ball).
pub fn orb(prefix: &str, name: &'static str, t: EnergyTint) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let glow = k("glow", 0.9);
	let core = rgba(t.core, k("core_k", 1.8), 1.0);
	let body = rgba(t.glow, k("body_k", 1.4), k("body_a", 0.85));
	let spark = rgba(t.spark, 1.6, 1.0);
	let fade = rgba(t.spark, 0.7, 0.0);
	let s = k("size", 1.0);
	leak(
		name,
		vec![
			part(When::Live, Kind::Sprite { fps: 0.0 }, Class::Sprite, cell(C_DOT, 1), [core; 2], [0.4 * s; 2], 0.0, glow),
			part(When::Live, Kind::Sprite { fps: k("fps", 12.0) }, Class::Sprite, ecell(E_PLASMA, E_PLASMA_FRAMES), [body; 2], [1.1 * s; 2], 0.0, glow),
			part(When::Live, Kind::Sprite { fps: 0.0 }, Class::Sprite, ecell(E_GLOW, 1), [rgba(t.glow, 1.0, k("halo_a", 0.4)); 2], [2.2 * s; 2], 0.0, glow * 0.6),
			// [b133 WL] the plasma ball's light shimmers (smooth flicker) for as long as it flies.
			part(When::Live, Kind::LineLight { reach: k("reach", 5.0), gain: k("light", 1.2), flick: k("flick", 0.3), back: 0, tail: 0.0 }, Class::Flash, cell(C_DOT, 1), [rgba(t.glow, 1.0, 1.0); 2], [0.0; 2], 0.0, 0.0),
			part(When::Birth, Kind::Flash, Class::Flash, ecell(E_STAR, 1), [core, rgba(t.glow, 1.0, 0.0)], [0.9 * s, 0.3 * s], 0.08, glow),
			part(When::Death, Kind::Flash, Class::Flash, ecell(E_STAR, 1), [core, rgba(t.glow, 1.0, 0.0)], [1.8 * s, 0.6 * s], 0.12, glow),
			part(When::Death, Kind::Sprite { fps: 0.0 }, Class::Flash, ecell(E_BURST, 1), [rgba(t.glow, 1.6, 1.0), rgba(t.glow, 1.0, 0.0)], [1.6 * s, 2.0 * s], 0.12, glow),
			part(When::Death, Kind::Sprite { fps: 0.0 }, Class::Flash, ecell(E_RING, 1), [rgba(t.glow, 1.4, 0.9), rgba(t.glow, 0.8, 0.0)], [0.3 * s, 3.0 * s], 0.28, glow),
			part(When::Death, burst(k("die_n", 18.0), [2.5, 8.0], ROUND, 2.0, 2.5, k("stretch", 0.035)), Class::Spark, cell(C_DOT, 1), [spark, fade], [0.05, 0.02], 0.4, glow),
			// [b133 WL] a flash that drops to a fading glow (was a straight 0.25 s fade).
			part(When::Death, Kind::LineLight { reach: k("die_reach", 6.0), gain: k("die_light", 2.0), flick: 0.0, back: 0, tail: k("die_tail", 0.3) }, Class::Flash, cell(C_DOT, 1), [rgba(t.glow, 1.0, 1.0); 2], [0.0; 2], k("die_light_life", 0.5), 0.0),
		],
	)
}

/// The sparkle crackle (a `Src::Sprite` row, drawn over the sprite, tinted by the sprite's own colour).
pub fn crackle(prefix: &str, name: &'static str) -> &'static Look {
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let glow = k("glow", 0.7);
	let mut sparks = part(
		When::Birth,
		burst(k("n", 3.0), [k("v0", 1.5), k("v1", 4.5)], ROUND, 0.0, k("drag", 6.0), k("stretch", 0.05)),
		Class::Spark,
		cell(C_DOT, 1),
		[[1.3, 1.3, 1.4, 1.0], [0.8, 0.8, 1.0, 0.0]],
		[0.04, 0.015],
		k("life", 0.16),
		glow,
	);
	sparks.tinted = true;
	let mut halo = part(When::Live, Kind::Sprite { fps: 0.0 }, Class::Sprite, ecell(E_GLOW, 1), [[1.0, 1.0, 1.0, k("halo_a", 0.3)]; 2], [k("halo", 0.6); 2], 0.0, glow);
	halo.tinted = true;
	leak(name, vec![sparks, halo])
}

/// The shock (a `Src::Sprite` row: made once, at the sprite's birth).
pub fn shock(prefix: &str, name: &'static str, t: EnergyTint) -> &'static Look {
	shock_sized(prefix, name, t, 3.0, 16.0)
}

/// `shock` with its default ring size (m) and sparkle count (for sources born many at once, as a ring of poof sprites).
pub fn shock_sized(prefix: &str, name: &'static str, t: EnergyTint, ring: f32, sparkles: f32) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let glow = k("glow", 0.8);
	let ring = k("ring", ring);
	let flash = k("flash", 1.4);
	leak(
		name,
		vec![
			part(When::Birth, Kind::Sprite { fps: 0.0 }, Class::Flash, ecell(E_RING, 1), [rgba(t.glow, 1.5, 0.95), rgba(t.glow, 0.8, 0.0)], [0.2, ring], k("ring_life", 0.3), glow),
			part(When::Birth, Kind::Flash, Class::Flash, ecell(E_STAR, 1), [rgba(t.core, 1.6, 1.0), rgba(t.glow, 1.0, 0.0)], [flash, flash * 0.3], k("flash_life", 0.1), glow),
			part(
				When::Birth,
				burst(k("n", sparkles), [k("v0", 2.0), k("v1", 6.0)], ROUND, k("g", 1.5), k("drag", 2.5), 0.0),
				Class::Spark,
				ecell(E_SPARK, 1),
				[rgba(t.spark, 1.6, 1.0), rgba(t.spark, 0.8, 0.0)],
				[0.12, 0.04],
				k("life", 0.6),
				glow,
			),
			// [b133 WL] flash -> short glow (was a straight 0.2 s fade).
			part(When::Birth, Kind::LineLight { reach: k("reach", 5.0), gain: k("light", 1.5), flick: -k("flick", 0.2), back: 0, tail: k("tail", 0.3) }, Class::Flash, cell(C_DOT, 1), [rgba(t.glow, 1.0, 1.0); 2], [0.0; 2], k("light_life", 0.4), 0.0),
		],
	)
}

/// A soft glow on a sprite (a `Src::Sprite` row, tinted by the sprite's own colour).
pub fn halo(prefix: &str, name: &'static str) -> &'static Look {
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let mut p = part(When::Live, Kind::Sprite { fps: 0.0 }, Class::Sprite, ecell(E_GLOW, 1), [[1.0, 1.0, 1.0, k("a", 0.35)]; 2], [k("size", 0.9); 2], 0.0, k("glow", 0.6));
	p.tinted = true;
	leak(name, vec![p])
}

#[cfg(test)]
mod tests {
	use super::super::atlas::GRID;
	use super::*;

	const T: EnergyTint = EnergyTint { core: [0.9, 1.0, 1.0], glow: [0.2, 0.9, 1.0], spark: [0.5, 1.0, 1.0] };

	fn all() -> Vec<&'static Look> {
		vec![beam("letest", "b", T), hit("letest", "h", T), arc("letest", "a", T), orb("letest", "o", T), crackle("letest", "c"), shock("letest", "s", T), halo("letest", "g")]
	}

	/// Every part is drawable: finite colours, cells inside the code layer, made parts live, bursts are small (the budget's 0.3 ms).
	#[test]
	fn energy_looks_are_well_formed() {
		for l in all() {
			assert!(!l.parts.is_empty(), "{}", l.name);
			for p in l.parts {
				assert!(p.colour.iter().flatten().all(|c| c.is_finite() && *c >= 0.0), "{}", l.name);
				assert!((p.cell.first + p.cell.frames) as u32 <= GRID * GRID, "{}", l.name);
				assert!(p.cell.layer == 0 || p.cell.layer == super::super::atlas::layer("energy"), "{}", l.name);
				if p.when != When::Live && !matches!(p.kind, Kind::Light { .. } | Kind::LineLight { .. }) {
					assert!(p.life > 0.0, "{}: a made part lives", l.name);
				}
				if let Kind::Burst { count, .. } = p.kind {
					assert!(count <= 32 && p.when != When::Live, "{}: bursts only at birth / death, small", l.name);
				}
			}
		}
	}

	/// The beam and the arc draw segments every frame; the crackle and the halo follow the sprite's own colour; the shock is birth-only.
	/// [b134 WS] The Pulse Rifle's beam and hit read over the retail beam: a wide soft sleeve, a hot core at least 0.15 m wide and 2.5x
	/// bright, a light along the beam of gain >= 1.5; the hit has a hot core dot, a halo >= 1.5 m and a light of gain >= 2.
	#[test]
	fn the_beam_and_the_hit_are_bright_and_thick() {
		let b = beam("letest_ws", "b", T);
		let widths: Vec<f32> = b.parts.iter().filter(|p| matches!(p.kind, Kind::Beam { .. })).map(|p| p.size[0]).collect();
		assert!(widths.iter().any(|&w| w >= 1.0), "a wide sleeve: {widths:?}");
		let core = b.parts.iter().find(|p| matches!(p.kind, Kind::Beam { scroll } if scroll == 0.0) && p.cell.first == C_STREAK && p.size[0] < 0.3).unwrap();
		assert!(core.size[0] >= 0.15 && core.colour[0][1] >= 2.5 * T.core[1] - 1e-4, "hot core");
		assert!(b.parts.iter().any(|p| matches!(p.kind, Kind::Light { gain, .. } if gain >= 1.5)));
		let h = hit("letest_ws", "h", T);
		assert!(h.parts.iter().any(|p| p.when == When::Live && p.cell.first == C_DOT && p.cell.layer == 0 && matches!(p.kind, Kind::Sprite { .. })), "hot core dot");
		assert!(h.parts.iter().any(|p| p.when == When::Live && p.cell.first == E_GLOW && p.size[0] >= 1.5), "halo");
		assert!(h.parts.iter().any(|p| matches!(p.kind, Kind::Light { gain, .. } if gain >= 2.0)));
	}

	#[test]
	fn energy_looks_have_their_parts() {
		let beams = |l: &Look| l.parts.iter().filter(|p| p.when == When::Live && matches!(p.kind, Kind::Beam { .. })).count();
		assert_eq!((beams(beam("letest", "b", T)), beams(arc("letest", "a", T))), (4, 3), "[b134 WS] the beam: sleeve, helix glow, core; [b138 LG] + the deep layer on both");
		assert!(crackle("letest", "c").parts.iter().all(|p| p.tinted) && halo("letest", "g").parts.iter().all(|p| p.tinted));
		assert!(shock("letest", "s", T).parts.iter().all(|p| p.when == When::Birth));
		let o = orb("letest", "o", T);
		assert!(o.parts.iter().any(|p| p.when == When::Death && matches!(p.kind, Kind::Burst { .. })));
		assert!(o.parts.iter().any(|p| p.when == When::Live && matches!(p.kind, Kind::Light { .. } | Kind::LineLight { .. })));
		// [b133 WL] every energy look but the crackle / halo glows (sprite rows over a retail sprite) lights the world.
		let lit = |l: &Look| l.parts.iter().any(|p| matches!(p.kind, Kind::Light { .. } | Kind::LineLight { .. }));
		assert!([beam("letest", "b", T), hit("letest", "h", T), arc("letest", "a", T), orb("letest", "o", T), shock("letest", "s", T)].into_iter().all(lit));
		assert!(hit("letest", "h", T).parts.iter().any(|p| p.when == When::Birth && p.cell.first == E_RING));
		assert!(super::super::atlas::layer("energy") > 0, "the energy art layer is shipped");
		let size = (super::super::atlas::LAYER * super::super::atlas::LAYER * 4) as usize;
		let def = super::super::atlas::ATLASES.iter().find(|a| a.name == "energy").unwrap();
		let raw = crate::texpack::inflate::zlib(def.data, size).expect("the energy layer unpacks");
		assert_eq!(raw.len(), size);
		let cell_alpha = |c: usize| (0..128 * 128).map(|i| raw[(((c / 4) * 128 + i / 128) * 512 + (c % 4) * 128 + i % 128) * 4 + 3] as u32).max().unwrap();
		assert!((0..16).all(|c| cell_alpha(c) > 200), "every cell draws something");
		assert!(o.parts.iter().any(|p| p.cell.first == E_PLASMA && p.cell.frames == E_PLASMA_FRAMES), "the plasma loop plays");
	}
}
