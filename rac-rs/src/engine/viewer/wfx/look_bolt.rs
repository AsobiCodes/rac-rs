//! [PC] Weapon effects (b126 L2): the energy-bolt look, game-neutral (any pack's bolt weapon: R&C2's Lancer / Heavy Lancer first).
//! Three looks a pack's rows name:
//! - `bolt`: a fed point (head = the bolt, `to` = the tail the pack computes): a bright core streak + a wide soft glow streak (both
//!   `Beam` cards from head to tail), a hot dot on the head, a light that rides it; at its birth a star flash and a few sparks.
//! - `impact`: on a hit-flash sprite (draws OVER it): sparks thrown up and out under gravity, a star flash, a short light.
//! - `muzzle`: on a retail muzzle-glow sprite (the row hides it): a crisp star flash in its place.
//! Every number is a `RAC_TUNE` knob `<prefix>_<name>` (read once, no rebuild; list in b126\handoff_L2.md). Art: the code layer's
//! streak; [b133 WB] the flashes and the bolt head on the "energy" layer's star / spark (tools/wfx_energy/gen.py).

use super::atlas::{C_DOT, C_STAR, C_STREAK};
use super::rows::{Cell, Class, Kind, Look, Part, When};

/// A bolt's colours (linear, 1.0 = full): the white-hot core, the coloured glow, the sparks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoltTint {
	pub core: [f32; 3],
	pub glow: [f32; 3],
	pub spark: [f32; 3],
}

fn knob(prefix: &str, name: &str, d: f32) -> f32 {
	crate::devtune::f32(&format!("{prefix}_{name}"), d)
}

const fn cell(first: u16) -> Cell {
	Cell { layer: 0, first, frames: 1, grid: 4 }
}

/// [b133 WB] A cell of the "energy" art layer (look_energy.rs `E_*`).
fn ecell(first: u16) -> Cell {
	Cell { layer: super::atlas::layer("energy"), first, frames: 1, grid: 4 }
}

fn rgba(c: [f32; 3], k: f32, a: f32) -> [f32; 4] {
	[c[0] * k, c[1] * k, c[2] * k, a]
}

/// The tint with the knobs `<prefix>_gr / _gg / _gb` (glow colour) applied.
pub fn tuned(prefix: &str, t: BoltTint) -> BoltTint {
	BoltTint { glow: [knob(prefix, "gr", t.glow[0]), knob(prefix, "gg", t.glow[1]), knob(prefix, "gb", t.glow[2])], ..t }
}

/// [b137 V] A deeper, more saturated copy of a glow colour: an ADDITIVE light vanishes on snow and sand, so a bolt also carries an
/// alpha-over layer of this colour (visible on any ground) and its sparks an alpha-over twin.
pub fn deep(c: [f32; 3]) -> [f32; 3] {
	let m = c[0].max(c[1]).max(c[2]).max(1e-3);
	std::array::from_fn(|k| (c[k] / m).powf(2.2))
}

/// [b137 V] The scorch dot a bolt leaves where it ends (look_scorch.rs: the shader lays it onto the ground under the hit (upward faces only: MARK_UP / MARK_DOWN) and
/// fades it out over `life` s); `r` = its radius (m).
pub fn scorch_dot(glow: [f32; 3], r: f32, life: f32, alpha: f32) -> Part {
	let scorch = super::look_blast::scorch::R[0];
	super::look_blast::scorch::part(cell(super::atlas::C_PUFF), glow, r / scorch, life, alpha, 1.0)
}

/// [b137 V] An alpha-over spark burst of the deep colour (the additive sparks vanish on a bright ground).
pub fn deep_sparks(when: When, count: u16, speed: [f32; 2], cone: f32, gravity: f32, stretch: f32, floor: f32, life: f32, c: [f32; 3], a: f32) -> Part {
	Part {
		additive: false,
		..part(when, Kind::Burst { count, speed, cone, gravity, drag: 2.0, stretch, floor }, Class::Spark, C_DOT, [rgba(c, 1.0, a), rgba(c, 0.6, 0.0)], [0.055, 0.02], life, 0.0)
	}
}

fn leak(name: &'static str, parts: Vec<Part>) -> &'static Look {
	Box::leak(Box::new(Look { name, parts: Box::leak(parts.into_boxed_slice()) }))
}

fn part(when: When, kind: Kind, class: Class, first: u16, colour: [[f32; 4]; 2], size: [f32; 2], life: f32, glow: f32) -> Part {
	// [b133 WB] The star and the dot of a flash / head come from the energy art (the sparks keep the code dot: stretched streaks).
	let c = match (first, kind) {
		(C_STAR, _) => ecell(super::look_energy::E_STAR),
		(C_DOT, Kind::Flash) => ecell(super::look_energy::E_SPARK),
		_ => cell(first),
	};
	Part { when, kind, class, cell: c, colour, tinted: false, size, life, additive: true, glow }
}

/// The bolt in flight (a `Src::Point` row; the pack feeds head = `pos`, tail = `to`).
pub fn bolt(prefix: &str, name: &'static str, t: BoltTint) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let (bright, glow) = (k("core_k", 1.2), k("glow", 0.8));
	let core = rgba(t.core, bright, 1.0);
	let halo = rgba(t.glow, k("glow_k", 1.0), k("glow_a", 0.15));
	let (cw, gw, head) = (k("core_w", 0.09), k("glow_w", 0.42), k("head", 0.34));
	let (muz, muz_life, n) = (k("muz", 0.75), k("muz_life", 0.07), k("muz_n", 6.0).max(0.0) as u16);
	let spark = rgba(t.spark, 1.5, 1.0);
	let fade = rgba(t.spark, 0.8, 0.0);
	let dp = deep(t.glow);
	leak(
		name,
		vec![
			// [b137 V] R68: an alpha-over saturated streak under the additive ones (they wash out to nothing on snow / sand), alpha-over
			// sparks at the muzzle and where it ends, and a small scorch dot on whatever it hits.
			Part { additive: false, ..part(When::Live, Kind::Beam { scroll: 0.0 }, Class::Trail, C_STREAK, [rgba(dp, 1.0, k("deep_a", 1.0)); 2], [k("deep_w", 0.7); 2], 0.0, 0.0) },
			deep_sparks(When::Birth, 4, [2.5, 7.0], std::f32::consts::PI, 6.0, k("stretch", 0.035), -1.0, 0.2, dp, 0.9),
			deep_sparks(When::Death, k("end_n", 8.0).max(0.0) as u16, [2.0, 7.0], 1.6, 9.8, k("stretch", 0.035), k("hit_floor", 1.5), 0.45, dp, 0.9),
			scorch_dot(t.glow, k("scorch_r", 0.3), k("scorch_life", 6.0), k("scorch_a", 0.7)),
			part(When::Live, Kind::Beam { scroll: 0.0 }, Class::Trail, C_STREAK, [halo; 2], [gw; 2], 0.0, glow),
			part(When::Live, Kind::Beam { scroll: 0.0 }, Class::Trail, C_STREAK, [core; 2], [cw; 2], 0.0, glow),
			part(When::Live, Kind::Flash, Class::Flash, C_DOT, [core; 2], [head; 2], 0.0, glow),
			// [b133 WL] the bolt lights the ground along its streak (its last field's travel), not from one point.
			part(When::Live, Kind::LineLight { reach: k("reach", 3.0), gain: k("light", 0.8), flick: 0.0, back: 1, tail: 0.0 }, Class::Flash, C_DOT, [rgba(t.glow, 1.0, 1.0); 2], [0.0; 2], 0.0, 0.0),
			part(When::Birth, Kind::Flash, Class::Flash, C_STAR, [core, rgba(t.glow, 1.0, 0.0)], [muz, muz * 0.4], muz_life, glow),
			// [b137 G] R67: the muzzle flash lights the gun and the ground round it for a moment.
			part(When::Birth, Kind::LineLight { reach: k("muz_reach", 3.0), gain: k("muz_light", 1.4), flick: 0.0, back: 0, tail: 0.0 }, Class::Flash, C_DOT, [rgba(t.glow, 1.0, 1.0); 2], [0.0; 2], k("muz_light_life", 0.08), 0.0),
			part(
				When::Birth,
				Kind::Burst { count: n, speed: [k("muz_v0", 2.5), k("muz_v1", 7.0)], cone: std::f32::consts::PI, gravity: 6.0, drag: 4.0, stretch: k("stretch", 0.035), floor: -1.0 },
				Class::Spark,
				C_DOT,
				[spark, fade],
				[0.05, 0.02],
				k("muz_life_s", 0.16),
				glow,
			),
			part(When::Death, Kind::Flash, Class::Flash, C_DOT, [core, rgba(t.glow, 1.0, 0.0)], [head, head * 0.3], 0.06, glow),
		],
	)
}

/// The hit (a `Src::Sprite` row on the weapon's hit flash, `hide` false: drawn over it).
pub fn impact(prefix: &str, name: &'static str, t: BoltTint) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let glow = k("glow", 0.8);
	let spark = rgba(t.spark, 1.6, 1.0);
	let fade = rgba([t.spark[0], t.spark[1] * 0.5, t.spark[2] * 0.2], 0.9, 0.0);
	let flash = k("hit_flash", 1.1);
	leak(
		name,
		vec![
			part(
				When::Birth,
				Kind::Burst {
					count: k("hit_n", 10.0).max(0.0) as u16,
					speed: [k("hit_v0", 2.0), k("hit_v1", 8.0)],
					cone: k("hit_cone", 1.4),
					gravity: k("hit_g", 9.8),
					drag: k("hit_drag", 1.5),
					stretch: k("stretch", 0.035),
					floor: k("hit_floor", 1.5),
				},
				Class::Spark,
				C_DOT,
				[spark, fade],
				[0.06, 0.025],
				k("hit_life", 0.45),
				glow,
			),
			part(When::Birth, Kind::Flash, Class::Flash, C_STAR, [rgba(t.core, 1.5, 1.0), rgba(t.glow, 1.0, 0.0)], [flash, flash * 0.35], k("hit_flash_life", 0.1), glow),
			part(When::Birth, Kind::Light { reach: k("hit_reach", 4.0), gain: k("hit_light", 1.5) }, Class::Flash, C_DOT, [rgba(t.glow, 1.0, 1.0); 2], [0.0; 2], k("hit_light_life", 0.15), 0.0),
		],
	)
}

/// The muzzle glow (a `Src::Sprite` row on the retail glow, `hide` true: this flash is drawn in its place while it lives).
pub fn muzzle(prefix: &str, name: &'static str, t: BoltTint) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let s = k("muz_glow", 0.6);
	leak(name, vec![part(When::Live, Kind::Flash, Class::Flash, C_STAR, [rgba(t.core, k("core_k", 1.6), 1.0); 2], [s; 2], 0.0, k("glow", 0.8))])
}

#[cfg(test)]
mod tests {
	use super::*;

	const T: BoltTint = BoltTint { core: [1.0, 0.95, 0.7], glow: [1.0, 0.78, 0.2], spark: [1.0, 0.7, 0.25] };

	/// The bolt draws two streaks and a head every frame, a flash and sparks at its birth; the hit only makes Birth parts.
	#[test]
	fn bolt_and_impact_parts() {
		let b = bolt("lbtest", "bolt", T);
		assert_eq!(b.parts.iter().filter(|p| p.when == When::Live && matches!(p.kind, Kind::Beam { .. })).count(), 3);
		assert!(b.parts.iter().any(|p| p.when == When::Birth && matches!(p.kind, Kind::Burst { .. })));
		assert!(b.parts.iter().all(|p| p.cell.layer == 0 || p.cell.layer == super::super::atlas::layer("energy")));
			assert!(b.parts.iter().filter(|p| !p.additive).count() == 4, "[b137 V] deep streak, 2 deep spark bursts, the scorch dot");
			assert!(b.parts.iter().any(|p| p.glow < 0.0 && p.when == When::Death), "a scorch dot at the end");
		assert!(b.parts.iter().any(|p| p.when == When::Birth && p.cell.first == super::super::look_energy::E_STAR && p.cell.layer > 0), "[b133 WB] the muzzle star is the energy art");
		let i = impact("lbtest", "hit", T);
		assert!(i.parts.iter().all(|p| p.when == When::Birth));
		assert!(i.parts.iter().any(|p| matches!(p.kind, Kind::Light { .. })));
		assert_eq!(muzzle("lbtest", "muz", T).parts.len(), 1);
	}
}
