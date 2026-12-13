//! [PC] [b126 L1] Weapon effects: the molten looks (game-neutral; a pack's rows pick them, R&C2: rac2/wfx_meteor.rs). The Pyrocitor's
//! idea for a lobbed lava shot and a lava stream, drawn with the kit's code layer (atlas.rs layer 0; the art atlases come in build 127):
//! - `shot` (a point per shot): a white-hot core, a churning molten body, a heat halo, a hot trail (+ an optional smoke trail), a light;
//!   at its birth a muzzle flash, sparks and a short light; at its death (the hit) a flash, a fireball, a shock ring, sparks, molten
//!   chunks, glowing embers on the ground, smoke, a short light (and an optional scorch decal).
//! - `puff_hot` / `puff_smoke` (the source's own retail puffs, born once a field along the flight, taken out): embers / a smoke puff
//!   each, so the trail's embers and smoke come at the game's own rate, not the display's.
//! - `hidden` (the shot's retail glows, taken out): nothing.
//! - `stream` (a point with its far end) + `stream_end` (a point at the far end): a flowing lava beam with a hot core, a glow and a
//!   light where it lands.
//! Every number is a `RAC_TUNE` knob (read once, when the looks are first built): `<part>_<what>` with the part names below and `what`
//! = on (0 drops the part), r0 g0 b0 a0 / r1 g1 b1 a1 (colour at birth / end), s0 s1 (size m), life (s), glow, add (1 additive / 0
//! over), cell / frames (code-layer cell, flipbook frames), fps, n (count at High), v0 v1 (speed m/s), cone (rad), grav (m/s^2, +
//! down), drag (1/s), str (stretch s), floor (m below the source; < 0 none), pts (trail points <= 8), scroll (cells/s), reach (m),
//! gain. Group knobs: `<group>_size`, `<group>_bright` (rgb), `<group>_glow` multiply every part of the group (groups `wfx_met`,
//! `wfx_metp`, `wfx_lava`). Example: `RAC_TUNE=wfx_met_core_s0=0.6,wfx_met_bright=1.2,wfx_met_hit_sparks_n=60`.

use super::atlas::{C_DOT, C_NOISE, C_PUFF, C_RING, C_STAR, C_STREAK, GRID};
use super::rows::{Cell, Class, Kind, Look, Part, When};
use std::sync::OnceLock;

/// The molten looks (built once from the defaults and the `RAC_TUNE` knobs).
pub struct MoltenLooks {
	pub shot: Look,
	pub puff_hot: Look,
	pub puff_smoke: Look,
	pub hidden: Look,
	pub stream: Look,
	pub stream_end: Look,
}

/// The looks with the knobs of `RAC_TUNE` applied.
pub fn looks() -> &'static MoltenLooks {
	static L: OnceLock<MoltenLooks> = OnceLock::new();
	L.get_or_init(|| build(&|name, v| crate::devtune::f32(name, v)))
}

const fn cell(first: u16, frames: u16) -> Cell {
	Cell { layer: 0, first, frames, grid: GRID as u8 }
}

#[allow(clippy::too_many_arguments)]
const fn p(when: When, kind: Kind, class: Class, cell: Cell, c0: [f32; 4], c1: [f32; 4], size: [f32; 2], life: f32, additive: bool, glow: f32) -> Part {
	Part { when, kind, class, cell, colour: [c0, c1], tinted: false, size, life, additive, glow }
}

const fn burst(count: u16, speed: [f32; 2], cone: f32, gravity: f32, drag: f32, stretch: f32, floor: f32) -> Kind {
	Kind::Burst { count, speed, cone, gravity, drag, stretch, floor }
}

const ROUND: f32 = std::f32::consts::PI;
const NONE: [f32; 4] = [0.0; 4];

/// The shot: on it while it flies (Live), at its birth (the muzzle), at its death (the hit).
const SHOT: &[(&str, Part)] = &[
	("core", p(When::Live, Kind::Sprite { fps: 0.0 }, Class::Sprite, cell(C_DOT, 1), [2.2, 1.8, 1.1, 1.0], NONE, [0.5, 0.5], 0.0, true, 1.0)),
	("body", p(When::Live, Kind::Sprite { fps: 10.0 }, Class::Sprite, cell(C_NOISE, 4), [1.8, 0.6, 0.12, 0.95], NONE, [1.0, 1.0], 0.0, true, 0.7)),
	("halo", p(When::Live, Kind::Sprite { fps: 0.0 }, Class::Sprite, cell(C_PUFF, 1), [1.0, 0.28, 0.05, 0.45], NONE, [2.6, 2.6], 0.0, true, 0.5)),
	("trail", p(When::Live, Kind::Trail { points: 8 }, Class::Trail, cell(C_STREAK, 1), [1.7, 0.55, 0.1, 0.85], NONE, [0.55, 0.55], 0.0, true, 0.6)),
	("trail_smoke", p(When::Live, Kind::Trail { points: 8 }, Class::Smoke, cell(C_PUFF, 1), [0.22, 0.16, 0.12, 0.5], NONE, [1.1, 1.1], 0.0, false, 0.0)),
	// [b133 WL] the molten shot lights the ground along its last places, flickering as fire.
	("light", p(When::Live, Kind::LineLight { reach: 6.0, gain: 1.4, flick: 0.25, back: 3, tail: 0.0 }, Class::Flash, cell(C_DOT, 1), [1.0, 0.5, 0.15, 1.0], NONE, [0.0, 0.0], 0.0, true, 0.0)),
	("muzzle", p(When::Birth, Kind::Flash, Class::Flash, cell(C_STAR, 1), [2.0, 1.4, 0.6, 1.0], [1.5, 0.4, 0.05, 0.0], [1.2, 0.6], 0.08, true, 1.0)),
	("muzzle_sparks", p(When::Birth, burst(10, [3.0, 7.0], 0.45, 6.0, 2.0, 0.03, -1.0), Class::Spark, cell(C_DOT, 1), [2.0, 1.3, 0.5, 1.0], [1.4, 0.3, 0.05, 0.0], [0.08, 0.03], 0.35, true, 0.8)),
	("muzzle_light", p(When::Birth, Kind::Light { reach: 5.0, gain: 2.0 }, Class::Flash, cell(C_DOT, 1), [1.0, 0.6, 0.2, 1.0], NONE, [0.0, 0.0], 0.12, true, 0.0)),
	("hit_flash", p(When::Death, Kind::Flash, Class::Flash, cell(C_STAR, 1), [2.5, 2.0, 1.2, 1.0], [1.6, 0.6, 0.1, 0.0], [3.5, 1.5], 0.12, true, 1.0)),
	("hit_ball", p(When::Death, Kind::Sprite { fps: 0.0 }, Class::Flash, cell(C_NOISE, 4), [2.2, 1.3, 0.4, 1.0], [0.9, 0.2, 0.03, 0.0], [0.8, 3.2], 0.45, true, 0.9)),
	("hit_ring", p(When::Death, Kind::Sprite { fps: 0.0 }, Class::Flash, cell(C_RING, 1), [1.8, 0.7, 0.2, 0.8], [0.8, 0.2, 0.05, 0.0], [0.5, 5.0], 0.28, true, 0.6)),
	("hit_sparks", p(When::Death, burst(36, [5.0, 13.0], 1.3, 9.8, 1.2, 0.035, 0.3), Class::Spark, cell(C_DOT, 1), [2.2, 1.6, 0.7, 1.0], [1.6, 0.35, 0.05, 0.0], [0.09, 0.03], 0.9, true, 0.8)),
	("hit_chunks", p(When::Death, burst(14, [2.5, 6.0], 1.1, 12.0, 0.6, 0.0, 0.4), Class::Debris, cell(C_NOISE, 4), [1.8, 0.7, 0.15, 1.0], [0.25, 0.05, 0.02, 0.0], [0.28, 0.12], 1.4, false, 0.5)),
	("hit_embers", p(When::Death, burst(8, [0.5, 2.0], 1.4, 9.8, 3.0, 0.0, 0.3), Class::Debris, cell(C_DOT, 1), [2.0, 0.9, 0.2, 1.0], [0.8, 0.15, 0.02, 0.0], [0.12, 0.06], 2.2, true, 0.6)),
	("hit_smoke", p(When::Death, burst(6, [0.6, 1.8], 0.9, -0.8, 1.5, 0.0, -1.0), Class::Smoke, cell(C_NOISE, 4), [0.25, 0.18, 0.14, 0.55], [0.12, 0.11, 0.1, 0.0], [1.0, 3.2], 1.8, false, 0.0)),
	// [b133 WL] a flash that drops to a flickering glow of the molten splash (was a straight 0.35 s fade).
	("hit_light", p(When::Death, Kind::LineLight { reach: 8.0, gain: 3.0, flick: 0.2, back: 0, tail: 0.35 }, Class::Flash, cell(C_DOT, 1), [1.0, 0.55, 0.2, 1.0], NONE, [0.0, 0.0], 0.9, true, 0.0)),
	("hit_scorch", p(When::Death, Kind::Decal, Class::Debris, cell(C_PUFF, 1), [0.05, 0.03, 0.02, 0.55], [0.05, 0.03, 0.02, 0.0], [2.2, 2.4], 5.0, false, 0.0)),
];

/// Parts off by default (their `_on` knob = 1 turns them on): the smoke trail (the puffs make the smoke), the scorch (a hit in the
/// air would leave it floating; the game draws its own burn marks).
const SHOT_OFF: &[&str] = &["trail_smoke", "hit_scorch"];

const PUFF_HOT: &[(&str, Part)] = &[(
	"hot_embers",
	p(When::Birth, burst(2, [0.5, 2.0], ROUND, 4.0, 2.5, 0.03, -1.0), Class::Spark, cell(C_DOT, 1), [2.0, 1.2, 0.4, 1.0], [1.2, 0.25, 0.03, 0.0], [0.07, 0.02], 0.6, true, 0.7),
)];

const PUFF_SMOKE: &[(&str, Part)] = &[(
	"smoke",
	p(When::Birth, burst(1, [0.2, 0.6], ROUND, -0.6, 1.0, 0.0, -1.0), Class::Smoke, cell(C_NOISE, 4), [0.3, 0.2, 0.15, 0.35], [0.14, 0.13, 0.12, 0.0], [0.5, 1.6], 0.9, false, 0.0),
)];

const STREAM: &[(&str, Part)] = &[
	("body", p(When::Live, Kind::Beam { scroll: 2.5 }, Class::Trail, cell(C_NOISE, 1), [1.6, 0.5, 0.1, 0.7], NONE, [0.7, 0.7], 0.0, true, 0.6)),
	("core", p(When::Live, Kind::Beam { scroll: 0.0 }, Class::Trail, cell(C_STREAK, 1), [2.2, 1.5, 0.6, 0.9], NONE, [0.25, 0.25], 0.0, true, 1.0)),
	// [b133 WL] the whole stream lights the world along its length (a segment light from the gun to the stream's end).
	("light", p(When::Live, Kind::LineLight { reach: 5.5, gain: 1.3, flick: 0.25, back: 0, tail: 0.0 }, Class::Flash, cell(C_DOT, 1), [1.0, 0.45, 0.12, 1.0], NONE, [0.0, 0.0], 0.0, true, 0.0)),
];

const STREAM_END: &[(&str, Part)] = &[
	("end_glow", p(When::Live, Kind::Sprite { fps: 0.0 }, Class::Sprite, cell(C_PUFF, 1), [1.4, 0.45, 0.08, 0.6], NONE, [1.8, 1.8], 0.0, true, 0.6)),
	("end_light", p(When::Live, Kind::LineLight { reach: 6.0, gain: 1.5, flick: 0.25, back: 0, tail: 0.0 }, Class::Flash, cell(C_DOT, 1), [1.0, 0.45, 0.12, 1.0], NONE, [0.0, 0.0], 0.0, true, 0.0)),
];

/// A knob source: (name, default) -> value.
type Knob<'a> = &'a dyn Fn(&str, f32) -> f32;

/// `part` with its knobs `<name>_<what>` and the group's multipliers applied; None when `<name>_on` is 0.
fn tuned(name: &str, on: bool, part: Part, group: &str, k: Knob<'_>) -> Option<Part> {
	let q = |s: &str, v: f32| k(&format!("{name}_{s}"), v);
	if q("on", on as u8 as f32) == 0.0 {
		return None;
	}
	let (size, bright, glow) = (k(&format!("{group}_size"), 1.0), k(&format!("{group}_bright"), 1.0), k(&format!("{group}_glow"), 1.0));
	let mut p = part;
	for e in 0..2 {
		for (c, ch) in ["r", "g", "b", "a"].iter().enumerate() {
			let v = q(&format!("{ch}{e}"), p.colour[e][c]);
			p.colour[e][c] = if c < 3 { v * bright } else { v };
		}
	}
	p.size = [q("s0", p.size[0]) * size, q("s1", p.size[1]) * size];
	p.life = q("life", p.life).max(0.0);
	p.glow = q("glow", p.glow) * glow;
	p.additive = q("add", p.additive as u8 as f32) != 0.0;
	p.cell.first = q("cell", p.cell.first as f32).round().clamp(0.0, (GRID * GRID - 1) as f32) as u16;
	p.cell.frames = q("frames", p.cell.frames as f32).round().clamp(1.0, (GRID * GRID) as f32) as u16;
	p.kind = match p.kind {
		Kind::Sprite { fps } => Kind::Sprite { fps: q("fps", fps) },
		Kind::Burst { count, speed, cone, gravity, drag, stretch, floor } => Kind::Burst {
			count: q("n", count as f32).round().clamp(0.0, 4096.0) as u16,
			speed: [q("v0", speed[0]), q("v1", speed[1])],
			cone: q("cone", cone),
			gravity: q("grav", gravity),
			drag: q("drag", drag).max(0.0),
			stretch: q("str", stretch).max(0.0),
			floor: q("floor", floor),
		},
		Kind::Trail { points } => Kind::Trail { points: q("pts", points as f32).round().clamp(1.0, 8.0) as u8 },
		Kind::Beam { scroll } => Kind::Beam { scroll: q("scroll", scroll) },
		Kind::Light { reach, gain } => Kind::Light { reach: q("reach", reach).max(0.0), gain: q("gain", gain) * bright },
		Kind::LineLight { reach, gain, flick, back, tail } => Kind::LineLight {
			reach: q("reach", reach).max(0.0),
			gain: q("gain", gain) * bright,
			flick: q("flick", flick).clamp(-1.0, 1.0),
			back: q("back", back as f32).round().clamp(0.0, 8.0) as u8,
			tail: q("tail", tail).clamp(0.0, 1.0),
		},
		other => other,
	};
	Some(p)
}

/// One look of a part table (`off` = parts off by default), its parts leaked once (the looks live for the process).
fn look(name: &'static str, group: &str, table: &[(&str, Part)], off: &[&str], k: Knob<'_>) -> Look {
	let parts: Vec<Part> = table.iter().filter_map(|(n, part)| tuned(&format!("{group}_{n}"), !off.contains(n), *part, group, k)).collect();
	Look { name, parts: Box::leak(parts.into_boxed_slice()) }
}

fn build(k: Knob<'_>) -> MoltenLooks {
	MoltenLooks {
		shot: look("molten shot", "wfx_met", SHOT, SHOT_OFF, k),
		puff_hot: look("molten shot: hot puff", "wfx_metp", PUFF_HOT, &[], k),
		puff_smoke: look("molten shot: smoke puff", "wfx_metp", PUFF_SMOKE, &[], k),
		hidden: Look { name: "molten shot: retail glow taken out", parts: &[] },
		stream: look("lava stream", "wfx_lava", STREAM, &[], k),
		stream_end: look("lava stream: landing", "wfx_lava", STREAM_END, &[], k),
	}
}

/// [b126 L1] The kit's lights into the frame's effect lights (`Gpu::pass_fx_lights`, before `shotlight::merge`): free slots first,
/// then over the weakest non-fire light when brighter. Marked as shot lights (no cube shadow map: a flying shot cannot hold a track).
/// Belongs to the kit (wfx/mod.rs) once build 127 merges the lights; here so the kit's B0 files stay untouched.
/// [b133 WL] A kit light's row weight (.w): > 0 = a weapon row, so the world surfaces light with it (flitlist.rs `with_shots`, flit.wgsl:
/// a point or SEGMENT light on each surface's normal, culled by the light grid) instead of post.rs's screen term; post still gives it
/// (x this) to the pixels the level pass does not light (water). 1 = the same strength post gave it before.
pub(in crate::viewer) const KIT_W: f32 = 1.0;

/// [b133 WL] The kit's lights (strongest first, wfx/lamp.rs) into the free slots, then over the weakest non-fire rows by rank
/// (brightness / (1 + distance from `eye` / 20 m), shotlight.rs `merged`'s rule; a segment by its distance to the segment).
pub(in crate::viewer) fn with_kit_lights(mut base: super::super::partfx::FxLights, kit: impl IntoIterator<Item = super::lamp::KitLight>, eye: [f32; 3]) -> super::super::partfx::FxLights {
	use super::super::partfx::FX_LIGHTS;
	let rank = |l: &[[f32; 4]; 2], seg: [f32; 3]| l[1][0].max(l[1][1]).max(l[1][2]) / (1.0 + super::lamp::dist([l[0][0], l[0][1], l[0][2]], seg, eye) / 20.0);
	for k in kit {
		let l = [[k.pos[0], k.pos[1], k.pos[2], k.reach], [k.rgb[0], k.rgb[1], k.rgb[2], KIT_W]];
		let i = if base.n < FX_LIGHTS {
			base.n += 1;
			base.n - 1
		} else {
			let weakest = (0..FX_LIGHTS).filter(|&i| base.fire & (1u8 << i) == 0).min_by(|&a, &b| rank(&base.l[a], base.seg[a]).total_cmp(&rank(&base.l[b], base.seg[b])));
			match weakest {
				Some(w) if rank(&base.l[w], base.seg[w]) < rank(&l, k.seg) => w,
				_ => continue,
			}
		};
		base.l[i] = l;
		base.seg[i] = k.seg;
		base.shot |= 1u8 << i;
	}
	base
}

#[cfg(test)]
mod tests {
	use super::*;

	fn defaults() -> MoltenLooks {
		build(&|_, v| v)
	}

	#[test]
	fn the_default_shot_has_live_birth_and_death_parts() {
		let l = defaults();
		let n = |w: When| l.shot.parts.iter().filter(|p| p.when == w).count();
		assert_eq!((n(When::Live), n(When::Birth), n(When::Death)), (5, 3, 8), "smoke trail and scorch are off by default");
		assert!(l.hidden.parts.is_empty());
		assert_eq!((l.puff_hot.parts.len(), l.puff_smoke.parts.len(), l.stream.parts.len(), l.stream_end.parts.len()), (1, 1, 3, 2));
		for p in l.shot.parts.iter().chain(l.puff_hot.parts).chain(l.puff_smoke.parts).chain(l.stream.parts).chain(l.stream_end.parts) {
			assert!(p.colour.iter().flatten().all(|c| c.is_finite() && *c >= 0.0));
			assert!((p.cell.first + p.cell.frames) as u32 <= GRID * GRID, "inside the code layer");
			if p.when != When::Live && !matches!(p.kind, Kind::Light { .. }) {
				assert!(p.life > 0.0, "a made part lives");
			}
		}
	}

	#[test]
	fn knobs_tune_drop_and_scale_parts() {
		let k = |name: &str, v: f32| match name {
			"wfx_met_core_on" => 0.0,
			"wfx_met_hit_scorch_on" => 1.0,
			"wfx_met_hit_sparks_n" => 60.0,
			"wfx_met_halo_s0" => 3.0,
			"wfx_met_size" => 2.0,
			"wfx_met_bright" => 0.5,
			"wfx_met_trail_pts" => 40.0,
			_ => v,
		};
		let l = build(&k);
		assert_eq!(l.shot.parts.len(), SHOT.len() - 2, "core dropped, scorch added, smoke trail still off");
		let sparks = l.shot.parts.iter().find(|p| p.when == When::Death && p.class == Class::Spark).unwrap();
		assert!(matches!(sparks.kind, Kind::Burst { count: 60, .. }));
		let halo = l.shot.parts.iter().find(|p| p.cell.first == C_PUFF && p.when == When::Live && p.additive).unwrap();
		assert_eq!(halo.size, [6.0, 5.2]);
		assert_eq!(halo.colour[0], [0.5, 0.14, 0.025, 0.45], "rgb scaled, alpha kept");
		assert!(l.shot.parts.iter().any(|p| p.kind == Kind::Trail { points: 8 }), "trail points capped at the kit's history");
		assert_eq!(l.stream.parts, defaults().stream.parts, "other groups untouched");
	}

	#[test]
	fn kit_lights_fill_free_slots_then_beat_the_weakest() {
		use super::super::super::partfx::{FxLights, FX_LIGHTS};
		let mut base = FxLights::default();
		base.l[0] = [[0.0; 4], [0.5, 0.5, 0.5, 0.0]];
		base.n = 1;
		let kl = |pos: [f32; 3], rgb: [f32; 3], reach: f32| super::super::lamp::KitLight { pos, rgb, reach, seg: [0.0; 3] };
		let out = with_kit_lights(base, [super::super::lamp::KitLight { seg: [0.0, 0.0, 2.0], ..kl([1.0, 2.0, 3.0], [2.0, 1.0, 0.2], 6.0) }], [0.0; 3]);
		assert_eq!(out.n, 2);
		assert_eq!(out.l[1], [[1.0, 2.0, 3.0, 6.0], [2.0, 1.0, 0.2, KIT_W]], "a weapon row: the surfaces light with it");
		assert_eq!((out.seg[1], out.seg[0]), ([0.0, 0.0, 2.0], [0.0; 3]), "the segment rides along");
		assert_eq!(out.shot, 0b10);
		let mut full = FxLights { n: FX_LIGHTS, ..Default::default() };
		for i in 0..FX_LIGHTS {
			full.l[i][1] = [1.0 + i as f32, 0.0, 0.0, 0.0];
		}
		full.fire = 1;
		let out = with_kit_lights(full, [kl([9.0; 3], [3.0, 0.0, 0.0], 4.0), kl([8.0; 3], [0.1, 0.0, 0.0], 4.0)], [9.0; 3]);
		assert_eq!(out.l[1][0][0], 9.0, "slot 0 is a fire light: the next weakest goes");
		assert_eq!(out.l[0][1][0], 1.0);
		assert_eq!(out.shot, 0b10, "the dim light took no slot");
	}
}
