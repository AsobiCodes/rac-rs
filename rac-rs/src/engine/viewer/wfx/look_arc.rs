//! [PC] Weapon effects (b133 WD): electric arcs and plasma bolts, game-neutral, on the generated art layer "arcs"
//! (rac-rs/tools/wfx_arcs/gen.py; atlas.rs `ATLASES`). Looks a pack's rows name:
//! - `arc` / `fork`: a fed point with `to` = one span of a jagged arc. Two thin CORE strands scrolling in opposite directions over a
//!   soft GLOW strand (three fractal textures sliding past each other = a crawling, flickering bolt), a light on the main arc.
//!   The pack makes the jagged spans from its retail polyline with `jag` / `forks` (re-jittered each field, so the arc jumps like
//!   electricity; the frame smoothing pairs the spans by id and slides them between two fields).
//! - `arc_hit`: where an arc touches (a fed point): a churning plasma contact glow (4-frame flipbook), a flare and a short light on
//!   each new contact (the pack gives the point a new id a few times a second: each new id = a fresh crackle of sparks).
//! - `plasma_bolt`: a fed point (head = the bolt, `to` = the tail): a tapering plasma streak with a wide glow, a churning plasma head
//!   and a light that rides it; a muzzle flare + glints at its birth; at its death an impact flare, sparks under gravity, a plasma puff
//!   and a light.
//! Every number is a `RAC_TUNE` knob `<prefix>_<name>` (read once). Colours come from the look's tint (the art is white-hot).

use super::atlas;
use super::rows::{Cell, Class, Kind, Look, Part, When};

/// Cells of the "arcs" layer (4 x 4 grid; gen.py lists them).
pub const ARC_CORE: u16 = 0;
pub const ARC_GLOW: u16 = 4;
pub const BOLT_CORE: u16 = 8;
pub const BOLT_GLOW: u16 = 9;
/// Four frames.
pub const PLASMA: u16 = 10;
pub const FLARE: u16 = 14;
pub const GLINT: u16 = 15;

/// The colours of an arc or bolt (linear, 1.0 = full): the white-hot core, the coloured glow, the sparks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArcTint {
	pub core: [f32; 3],
	pub glow: [f32; 3],
	pub spark: [f32; 3],
}

fn knob(prefix: &str, name: &str, d: f32) -> f32 {
	crate::devtune::f32(&format!("{prefix}_{name}"), d)
}

fn cell(first: u16, frames: u16) -> Cell {
	Cell { layer: atlas::layer("arcs"), first, frames, grid: 4 }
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

/// The tint with the knobs `<prefix>_gr / _gg / _gb` (glow colour) applied.
pub fn tuned(prefix: &str, t: ArcTint) -> ArcTint {
	ArcTint { glow: [knob(prefix, "gr", t.glow[0]), knob(prefix, "gg", t.glow[1]), knob(prefix, "gb", t.glow[2])], ..t }
}

fn arc_parts(prefix: &str, t: ArcTint, scale: f32, light: bool) -> Vec<Part> {
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let glow = k("glow", 0.9);
	let core = rgba(t.core, k("core_k", 1.5), 1.0);
	let halo = rgba(t.glow, k("glow_k", 1.0), k("glow_a", 0.7));
	let (cw, gw) = (k("core_w", 0.26) * scale, k("glow_w", 0.9) * scale);
	let sc = k("scroll", 2.6);
	let mut v = vec![
		part(When::Live, Kind::Beam { scroll: 0.6 * sc }, Class::Trail, cell(ARC_GLOW, 1), [halo; 2], [gw; 2], 0.0, glow),
		part(When::Live, Kind::Beam { scroll: sc }, Class::Trail, cell(ARC_CORE, 1), [core; 2], [cw; 2], 0.0, glow),
		part(When::Live, Kind::Beam { scroll: -0.8 * sc }, Class::Trail, cell(ARC_CORE + 2, 1), [rgba(t.core, 1.0, 0.8); 2], [cw * 0.8; 2], 0.0, glow),
	];
	if light {
		// [b133 WL] a segment light along the span with an electric jitter; [b137 G] R67: as bright as the contact glow, a strand's spans
		// make up to 3 pieces along the beam, each jittering on its own (lamp.rs `pieces`).
		v.push(part(When::Live, Kind::LineLight { reach: k("reach", 5.0), gain: k("light", 1.5), flick: -k("flick", 0.5), back: 0, tail: 0.0 }, Class::Flash, cell(GLINT, 1), [rgba(t.glow, 1.0, 1.0); 2], [0.0; 2], 0.0, 0.0));
	}
	v
}

/// One span of the main arc (a `Src::Point` row; the pack feeds `pos` and `to`).
pub fn arc(prefix: &str, name: &'static str, t: ArcTint) -> &'static Look {
	let t = tuned(prefix, t);
	leak(name, arc_parts(prefix, t, 1.0, true))
}

/// Animated strands supplied by the scene. The source controls colour and fade.
/// Keep a pale core and reserve line lights for full-sized strands.
pub fn strand(prefix: &str, name: &'static str, main: bool) -> &'static Look {
	let t = ArcTint { core: [1.0; 3], glow: [1.0; 3], spark: [1.0; 3] };
	let mut parts = arc_parts(prefix, t, if main { 0.94 } else { 0.48 }, main);
	for part in &mut parts {
		part.tinted = true;
	}
	leak(name, parts)
}

/// One span of a fork (thinner, no light).
pub fn fork(prefix: &str, name: &'static str, t: ArcTint) -> &'static Look {
	let t = tuned(prefix, t);
	leak(name, arc_parts(prefix, t, knob(prefix, "fork_w", 0.55), false))
}

fn sparks(prefix: &str, t: ArcTint, n: f32, cone: f32, life: f32) -> Part {
	let k = |name: &str, d: f32| knob(prefix, name, d);
	part(
		When::Birth,
		Kind::Burst {
			count: k("spark_n", n).max(0.0) as u16,
			speed: [k("spark_v0", 2.0), k("spark_v1", 7.5)],
			cone: k("spark_cone", cone),
			gravity: k("spark_g", 9.8),
			drag: k("spark_drag", 1.8),
			stretch: k("stretch", 0.03),
			floor: k("spark_floor", 1.5),
		},
		Class::Spark,
		cell(GLINT, 1),
		[rgba(t.spark, 1.8, 1.0), rgba([t.spark[0], t.spark[1] * 0.6, t.spark[2] * 0.4], 1.0, 0.0)],
		[0.08, 0.03],
		k("spark_life", life),
		k("glow", 0.9),
	)
}

/// Where an arc touches (a `Src::Point` row; a new id = a new crackle).
pub fn arc_hit(prefix: &str, name: &'static str, t: ArcTint) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let glow = k("glow", 0.9);
	let f = k("hit_flare", 0.9);
	leak(
		name,
		vec![
			part(When::Live, Kind::Sprite { fps: k("hit_fps", 18.0) }, Class::Sprite, cell(PLASMA, 4), [rgba(t.glow, 1.3, 0.9); 2], [k("hit_glow", 0.55); 2], 0.0, glow),
			part(When::Live, Kind::Flash, Class::Flash, cell(GLINT, 1), [rgba(t.core, 1.4, 1.0); 2], [k("hit_core", 0.3); 2], 0.0, glow),
			part(When::Birth, Kind::Flash, Class::Flash, cell(FLARE, 1), [rgba(t.core, 1.6, 1.0), rgba(t.glow, 1.0, 0.0)], [f, f * 0.4], k("hit_flare_life", 0.09), glow),
			sparks(prefix, t, 7.0, 1.6, 0.4),
			part(When::Birth, Kind::Light { reach: k("hit_reach", 4.0), gain: k("hit_light", 1.4) }, Class::Flash, cell(GLINT, 1), [rgba(t.glow, 1.0, 1.0); 2], [0.0; 2], k("hit_light_life", 0.12), 0.0),
		],
	)
}

/// A plasma bolt in flight (a `Src::Point` row; head = `pos`, tail = `to`).
pub fn plasma_bolt(prefix: &str, name: &'static str, t: ArcTint) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let glow = k("glow", 0.9);
	let core = rgba(t.core, k("core_k", 1.5), 1.0);
	let halo = rgba(t.glow, k("glow_k", 1.1), k("glow_a", 0.75));
	let (muz, imp) = (k("muz", 0.8), k("imp", 1.1));
	let dp = super::look_bolt::deep(t.glow);
	leak(
		name,
		vec![
			// [b137 V] R68: an alpha-over saturated streak under the additive ones (they wash out on snow / sand), alpha-over sparks at
			// the muzzle and the end, a scorch dot where the bolt ends (look_bolt.rs deep / deep_sparks / scorch_dot).
			Part { additive: false, ..part(When::Live, Kind::Beam { scroll: 0.0 }, Class::Trail, cell(BOLT_GLOW, 1), [rgba(dp, 1.0, k("deep_a", 1.0)); 2], [k("deep_w", 0.8); 2], 0.0, 0.0) },
			super::look_bolt::deep_sparks(When::Birth, 4, [2.0, 6.0], 0.6, 4.0, k("stretch", 0.03), -1.0, 0.2, dp, 0.9),
			super::look_bolt::deep_sparks(When::Death, k("end_n", 8.0).max(0.0) as u16, [2.0, 7.0], 1.6, 9.8, k("stretch", 0.03), 1.5, 0.45, dp, 0.9),
			super::look_bolt::scorch_dot(t.glow, k("scorch_r", 0.3), k("scorch_life", 6.0), k("scorch_a", 0.7)),
			part(When::Live, Kind::Beam { scroll: 0.0 }, Class::Trail, cell(BOLT_GLOW, 1), [halo; 2], [k("glow_w", 0.6); 2], 0.0, glow),
			part(When::Live, Kind::Beam { scroll: 0.0 }, Class::Trail, cell(BOLT_CORE, 1), [core; 2], [k("core_w", 0.24); 2], 0.0, glow),
			part(When::Live, Kind::Sprite { fps: k("head_fps", 24.0) }, Class::Sprite, cell(PLASMA, 4), [rgba(t.glow, 1.4, 1.0); 2], [k("head", 0.42); 2], 0.0, glow),
			// [b133 WL] the bolt lights the ground along its streak (its last field's travel), a little restless.
			part(When::Live, Kind::LineLight { reach: k("reach", 3.5), gain: k("light", 0.8), flick: k("flick", 0.15), back: 1, tail: 0.0 }, Class::Flash, cell(GLINT, 1), [rgba(t.glow, 1.0, 1.0); 2], [0.0; 2], 0.0, 0.0),
			part(When::Birth, Kind::Flash, Class::Flash, cell(FLARE, 1), [core, rgba(t.glow, 1.0, 0.0)], [muz, muz * 0.35], k("muz_life", 0.07), glow),
			// [b137 G] R67: the muzzle flash lights the gun and the ground round it for a moment.
			part(When::Birth, Kind::LineLight { reach: k("muz_reach", 3.0), gain: k("muz_light", 1.4), flick: 0.0, back: 0, tail: 0.0 }, Class::Flash, cell(GLINT, 1), [rgba(t.glow, 1.0, 1.0); 2], [0.0; 2], k("muz_light_life", 0.08), 0.0),
			part(
				When::Birth,
				Kind::Burst { count: k("muz_n", 5.0).max(0.0) as u16, speed: [2.0, 6.0], cone: 0.6, gravity: 4.0, drag: 4.0, stretch: k("stretch", 0.03), floor: -1.0 },
				Class::Spark,
				cell(GLINT, 1),
				[rgba(t.spark, 1.6, 1.0), rgba(t.spark, 0.8, 0.0)],
				[0.06, 0.02],
				0.18,
				glow,
			),
			part(When::Death, Kind::Flash, Class::Flash, cell(FLARE, 1), [rgba(t.core, 1.6, 1.0), rgba(t.glow, 1.0, 0.0)], [imp, imp * 0.4], k("imp_life", 0.1), glow),
			part(When::Death, Kind::Sprite { fps: 0.0 }, Class::Smoke, cell(PLASMA, 4), [rgba(t.glow, 1.2, 0.9), rgba(t.glow, 0.6, 0.0)], [0.5, k("puff", 1.1)], k("puff_life", 0.22), glow),
			Part { when: When::Death, ..sparks(prefix, t, 12.0, 1.3, 0.45) },
			part(When::Death, Kind::LineLight { reach: k("imp_reach", 4.0), gain: k("imp_light", 1.3), flick: 0.0, back: 0, tail: k("imp_tail", 0.3) }, Class::Flash, cell(GLINT, 1), [rgba(t.glow, 1.0, 1.0); 2], [0.0; 2], k("imp_light_life", 0.3), 0.0),
		],
	)
}

fn hash(seed: u32, i: u32) -> f32 {
	super::parts::hash(seed, i) * 2.0 - 1.0
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
	std::array::from_fn(|k| a[k] - b[k])
}

fn len(v: [f32; 3]) -> f32 {
	(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// Two unit vectors at right angles to `d` (any when `d` is zero).
fn sides(d: [f32; 3]) -> ([f32; 3], [f32; 3]) {
	let l = len(d);
	let d = if l > 1e-6 { d.map(|x| x / l) } else { [1.0, 0.0, 0.0] };
	let up = if d[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
	let c = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
	let s1 = c(d, up);
	let l1 = len(s1).max(1e-6);
	let s1 = s1.map(|x| x / l1);
	(s1, c(d, s1))
}

/// A jagged line from `a` to `b` in `segs` spans (`segs + 1` points, the ends fixed): every inner point pushed sideways by up to
/// `sway` x the length, most in the middle (a sine profile), seeded by `seed` (the pack passes the field: a new shape each field).
pub fn jag(a: [f32; 3], b: [f32; 3], segs: u32, sway: f32, seed: u32) -> Vec<[f32; 3]> {
	let segs = segs.max(1);
	let d = sub(b, a);
	let (s1, s2) = sides(d);
	let amp = sway * len(d);
	(0..=segs)
		.map(|i| {
			let f = i as f32 / segs as f32;
			let w = (f * std::f32::consts::PI).sin() * amp;
			let (x, y) = if i == 0 || i == segs { (0.0, 0.0) } else { (hash(seed, 2 * i) * w, hash(seed, 2 * i + 1) * w) };
			std::array::from_fn(|k| a[k] + d[k] * f + s1[k] * x + s2[k] * y)
		})
		.collect()
}

/// A retail polyline made jagged: each of its spans split into `per` jittered spans (`sway` of the span length). Pairs (from, to).
pub fn jag_path(path: &[[f32; 3]], per: u32, sway: f32, seed: u32, out: &mut Vec<([f32; 3], [f32; 3])>) {
	for (i, w) in path.windows(2).enumerate() {
		let p = jag(w[0], w[1], per, sway, seed.wrapping_add(0x9e37 * i as u32));
		out.extend(p.windows(2).map(|s| (s[0], s[1])));
	}
}

/// Up to `n` forks off the jagged `spans` (each 2 spans long, `reach` m, leaving sideways and forward), seeded by `seed`.
pub fn forks(spans: &[([f32; 3], [f32; 3])], n: u32, reach: f32, seed: u32, out: &mut Vec<([f32; 3], [f32; 3])>) {
	if spans.is_empty() {
		return;
	}
	for f in 0..n {
		let r = (hash(seed ^ 0x51ed, f) * 0.5 + 0.5).min(0.999);
		let (a, b) = spans[(r * spans.len() as f32) as usize];
		let d = sub(b, a);
		let (s1, s2) = sides(d);
		let l = len(d).max(1e-6);
		let dir: [f32; 3] = std::array::from_fn(|k| d[k] / l * 0.6 + s1[k] * hash(seed, 40 + 3 * f) + s2[k] * hash(seed, 41 + 3 * f));
		let dl = len(dir).max(1e-6);
		let end: [f32; 3] = std::array::from_fn(|k| a[k] + dir[k] / dl * reach * (0.5 + 0.5 * hash(seed, 42 + 3 * f).abs()));
		let p = jag(a, end, 2, 0.3, seed.wrapping_add(f * 77));
		out.extend(p.windows(2).map(|s| (s[0], s[1])));
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_arcs_layer_unpacks_and_has_its_cells() {
		let size = (atlas::LAYER * atlas::LAYER * 4) as usize;
		let a = atlas::ATLASES.iter().find(|a| a.name == "arcs").expect("arcs layer");
		let raw = crate::texpack::inflate::zlib(a.data, size).expect("unpacks");
		assert_eq!(raw.len(), size);
		assert_eq!(atlas::layer("arcs"), 1 + atlas::ATLASES.iter().position(|a| a.name == "arcs").unwrap() as u8);
		assert_eq!(atlas::layer("no such layer"), 0);
		let c = atlas::LAYER / atlas::GRID;
		let alpha_sum = |cell: u16| -> u32 {
			let (cx, cy) = ((cell as u32 % atlas::GRID) * c, (cell as u32 / atlas::GRID) * c);
			(0..c).flat_map(|y| (0..c).map(move |x| (x, y))).map(|(x, y)| raw[(((cy + y) * atlas::LAYER + cx + x) * 4 + 3) as usize] as u32).sum()
		};
		for cell in 0..16 {
			assert!(alpha_sum(cell) > 1000, "cell {cell} has art");
		}
		// a corner of the flare cell is empty (soft edges, no square halo)
		let (fx, fy) = ((FLARE as u32 % atlas::GRID) * c, (FLARE as u32 / atlas::GRID) * c);
		assert_eq!(raw[((fy * atlas::LAYER + fx) * 4 + 3) as usize], 0);
	}

	#[test]
	fn jag_keeps_the_ends_and_stays_near_the_line() {
		let p = jag([0.0; 3], [10.0, 0.0, 0.0], 6, 0.1, 7);
		assert_eq!((p.len(), p[0], p[6]), (7, [0.0; 3], [10.0, 0.0, 0.0]));
		assert!(p.iter().all(|q| q[1].abs() <= 1.0 + 1e-4 && q[2].abs() <= 1.0 + 1e-4));
		assert!(p[1..6].iter().any(|q| q[1] != 0.0 || q[2] != 0.0), "jagged");
		assert_ne!(jag([0.0; 3], [10.0, 0.0, 0.0], 6, 0.1, 8), p, "a new seed = a new shape");
		assert_eq!(jag([0.0; 3], [10.0, 0.0, 0.0], 6, 0.1, 7), p, "deterministic");
	}

	#[test]
	fn jag_path_and_forks_join_up() {
		let mut s = Vec::new();
		jag_path(&[[0.0; 3], [4.0, 0.0, 0.0], [4.0, 4.0, 0.0]], 3, 0.15, 1, &mut s);
		assert_eq!(s.len(), 6);
		assert!(s.windows(2).all(|w| w[0].1 == w[1].0), "a joined line");
		assert_eq!(s.last().unwrap().1, [4.0, 4.0, 0.0]);
		let mut f = Vec::new();
		forks(&s, 3, 1.0, 9, &mut f);
		assert_eq!(f.len(), 6, "two spans per fork");
		assert!(f.iter().all(|(a, b)| len(sub(*b, *a)) < 1.5));
	}

	#[test]
	fn looks_use_the_arcs_layer_and_stay_additive() {
		let t = ArcTint { core: [1.0; 3], glow: [0.4, 0.5, 1.0], spark: [0.7, 0.8, 1.0] };
		for l in [arc("t_arc", "a", t), fork("t_fork", "f", t), arc_hit("t_hit", "h", t), plasma_bolt("t_bolt", "b", t)] {
			// [b137 V] the plasma bolt also carries the alpha-over deep layers (visible on snow); everything else stays additive.
			assert!(l.parts.iter().all(|p| p.additive || l.name == "b"));
			assert!(l.parts.iter().any(|p| p.cell.layer == atlas::layer("arcs") && p.cell.layer > 0));
		}
		let b = plasma_bolt("t_bolt2", "b", t);
		assert!(b.parts.iter().any(|p| p.when == When::Death && matches!(p.kind, Kind::Burst { .. })), "impact sparks");
		assert!(!fork("t_fork2", "f", t).parts.iter().any(|p| matches!(p.kind, Kind::Light { .. })), "forks add no light");
	}
}
