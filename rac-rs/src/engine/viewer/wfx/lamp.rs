//! [b133 WL] The weapon-effect kit's lights (user 2026-12-09: "also i want appropriate weapon effects to be sources of light too,
//! remember. whole beams or other shit"). A look's `Kind::Light` / `Kind::LineLight` part makes a `Light`: a POINT, or a SEGMENT
//! (capsule) light along a beam / arc (the source's far end `to`) or back along a trail (its last places). A segment is stored as its
//! centre + half axis (`seg`); the world shading takes the point of the segment nearest to each pixel (flit.wgsl `flit_light`, rows
//! `FLIT_SEG`), so the light falls off with the distance to the segment, not to one point. `Live` lights are made every frame on their
//! source (they light for as long as it lives and follow it); Birth / Death ones fade over the part's life. `rank` orders the frame's
//! lights by brightness x screen nearness (the kit keeps the strongest, mod.rs `lights`; partfx.rs `light_count` per Particles level),
//! then look_meteor.rs `with_kit_lights` ranks them in with the pool's and the retail weapon lights (shotlight.rs).

use super::parts::{hash, At, Light};
use super::rows::{Kind, Part, When};

/// The longest half segment (m): a beam longer than 2 x this lights its middle 2 x this (the grid holds it, flitlist.rs `grid`).
pub(crate) const HALF_MAX: f32 = 40.0;
/// Distance (m) at which a light ranks at half (the weapon lights' own rule, shotlight.rs `merged`).
const NEAR_M: f32 = 20.0;

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
	[a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
	a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Centre and half axis of the segment a..b (the half axis held to `HALF_MAX`, about the end `a`'s side kept whole when cut: the
/// source end is where the eye looks).
pub(crate) fn span(a: [f32; 3], b: [f32; 3]) -> ([f32; 3], [f32; 3]) {
	let mut h = sub(b, a).map(|v| 0.5 * v);
	let l = dot(h, h).sqrt();
	if l > HALF_MAX {
		h = h.map(|v| v * HALF_MAX / l);
	}
	([a[0] + h[0], a[1] + h[1], a[2] + h[2]], h)
}

/// The point of the segment `c` +- `h` nearest to `p` (a zero half axis: `c`, a point light). Twin of flit.wgsl `flit_light`.
pub(crate) fn nearest(c: [f32; 3], h: [f32; 3], p: [f32; 3]) -> [f32; 3] {
	let hh = dot(h, h);
	if hh <= 1e-12 {
		return c;
	}
	let t = (dot(sub(p, c), h) / hh).clamp(-1.0, 1.0);
	[c[0] + h[0] * t, c[1] + h[1] * t, c[2] + h[2] * t]
}

/// Distance from `p` to the segment `c` +- `h`.
pub(crate) fn dist(c: [f32; 3], h: [f32; 3], p: [f32; 3]) -> f32 {
	let d = sub(p, nearest(c, h, p));
	dot(d, d).sqrt()
}

/// The brightness share at kit time `t` of a light flickering by `flick` (0 none; > 0 smooth, a few Hz; < 0 a new value every
/// field from `seed`, which the kit changes every field), in 1 - |flick| ..= 1.
pub(crate) fn flicker(flick: f32, t: f32, seed: u32) -> f32 {
	let a = flick.abs().min(1.0);
	if a <= 0.0 {
		return 1.0;
	}
	let n = if flick > 0.0 {
		// Three unrelated sines (4.6, 7.5 and 11.9 Hz): no visible period.
		(0.5 + 0.22 * (t * 29.0).sin() + 0.16 * (t * 47.0 + 1.3).sin() + 0.12 * (t * 75.0 + 4.1).sin()).clamp(0.0, 1.0)
	} else {
		hash(seed, 1_140_852)
	};
	1.0 - a * (1.0 - n)
}

/// How a light's brightness moves (lamp.rs `strength`): `flick` (`flicker`), `tail` (`Kind::LineLight`: the glow share after the
/// flash; 0 = none) and the seed of the field it was made in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Shape {
	pub flick: f32,
	pub tail: f32,
	pub seed: u32,
	/// [b137 G] A piece of an arc (`pieces`): never chained into its neighbours by `join`.
	pub piece: bool,
}

/// Seconds a flash takes to drop by 1 / e towards its glow (`Shape::tail`).
const FLASH_S: f32 = 0.08;

/// A light's brightness share at kit time `t`: its fade over the life x its flash shape x its flicker (0 once gone).
pub(crate) fn strength(l: &Light, t: f32) -> f32 {
	let f = l.fade(t);
	if f <= 0.0 {
		return 0.0;
	}
	let tail = l.shape.tail;
	let flash = if tail > 0.0 && tail < 1.0 { tail + (1.0 - tail) * (-(t - l.born).max(0.0) / FLASH_S).exp() } else { 1.0 };
	f * flash * flicker(l.shape.flick, t, l.shape.seed)
}

/// The light of a light part (`Kind::Light` / `Kind::LineLight`) at `at` (None for other parts): a segment to the source's far end,
/// else (LineLight) back along `back` of its last places, else a point. `born` = kit time, `seed` = the source's this field.
pub(crate) fn make(part: &Part, at: &At<'_>, born: f32, seed: u32) -> Option<Light> {
	let (reach, gain, shape, back) = match part.kind {
		Kind::Light { reach, gain } => (reach, gain, Shape::default(), 0),
		Kind::LineLight { reach, gain, flick, back, tail } => (reach, gain, Shape { flick, tail, seed, piece: false }, back),
		_ => return None,
	};
	let far = at.to.or_else(|| (back > 0 && !at.hist.is_empty()).then(|| at.hist[(back as usize).min(at.hist.len()) - 1]));
	let (pos, seg) = match far {
		Some(b) if b != at.pos => span(at.pos, b),
		_ => (at.pos, [0.0; 3]),
	};
	let c = part.colour[0];
	let tint = if part.tinted { [at.rgb[0], at.rgb[1], at.rgb[2]] } else { [1.0; 3] };
	let life = if part.when == When::Live { 0.0 } else { part.life };
	Some(Light { pos, seg, rgb: [c[0] * tint[0] * gain, c[1] * tint[1] * gain, c[2] * tint[2] * gain], reach, born, life, shape })
}

/// A light's rank at kit time `t` for the eye at `eye`: brightness (its strongest channel x its fade, a segment counted up to 3x for
/// the ground it covers) x screen nearness (1 / (1 + distance to the segment / `NEAR_M`)).
pub(crate) fn rank(l: &Light, t: f32, eye: [f32; 3]) -> f32 {
	let peak = l.rgb[0].max(l.rgb[1]).max(l.rgb[2]) * strength(l, t);
	let len = 2.0 * dot(l.seg, l.seg).sqrt();
	let wide = 1.0 + (len / l.reach.max(0.5)).min(2.0);
	peak * wide / (1.0 + dist(l.pos, l.seg, eye) / NEAR_M)
}

/// A kit light as it leaves the kit: place (a segment's centre), colour x fade, reach, half axis (zero = a point).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::viewer) struct KitLight {
	pub pos: [f32; 3],
	pub rgb: [f32; 3],
	pub reach: f32,
	pub seg: [f32; 3],
}

/// The `most` strongest of `lights` at kit time `t` for `eye` (`rank`), strongest first; faded-out ones never.
#[cfg(test)]
pub(in crate::viewer) fn strongest(lights: &[Light], t: f32, eye: [f32; 3], most: usize) -> Vec<KitLight> {
	let mut out = Vec::new();
	strongest_into(lights, t, eye, most, &mut Scratch::default(), &mut out);
	out
}

/// [b134 F1] RV133 B n1: `strongest`'s working lists, kept between frames by the caller (no allocation per redraw).
#[derive(Default)]
pub(in crate::viewer) struct Scratch {
	joined: Vec<Light>,
	ranked: Vec<(f32, usize)>,
	/// [b137 G] `pieces`' output and the arcs it made.
	pieced: Vec<Light>,
	runs: Vec<Run>,
	/// [b138 LG] the lights kept by `strongest_into`'s budget split.
	picked: Vec<(f32, usize)>,
	keep: Vec<bool>,
}

/// `strongest` into `out` (cleared first), with the caller's `scratch`.
pub(in crate::viewer) fn strongest_into(lights: &[Light], t: f32, eye: [f32; 3], most: usize, scratch: &mut Scratch, out: &mut Vec<KitLight>) {
	out.clear();
	if most == 0 {
		return;
	}
	let Scratch { joined, ranked, pieced, runs, picked, keep } = scratch;
	joined.clear();
	joined.extend_from_slice(lights);
	let arcs = arc_slots(most);
	pieces(joined, pieced, runs, arcs);
	join(joined);
	ranked.clear();
	ranked.extend(joined.iter().enumerate().filter(|(_, l)| l.fade(t) > 0.0 && l.reach > 0.0).map(|(i, l)| (rank(l, t, eye), i)).filter(|x| x.0 > 0.0));
	ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
	split_budget(joined, ranked, picked, keep, most, arcs);
	out.extend(picked.iter().map(|&(_, i)| {
		let l = &joined[i];
		let f = strength(l, t);
		KitLight { pos: l.pos, rgb: l.rgb.map(|c| c * f), reach: l.reach, seg: l.seg }
	}));
}

/// [b138 LG] RV137 A-m4: an arc (its pieces) and the other lights (muzzle, blast, rocket) must not crowd each other out of the cap.
/// The arc has its own share of the slots: `most / 2` (Low 1, Medium 2, High 3 = `PIECES`), at least 1; at a small cap the arc is
/// laid out in that many pieces (Low: the whole arc is one segment with one flicker). The other lights get the rest. [b139 LT] RV138
/// n1: an arc is laid out in its pieces BEFORE the budget, so a lone arc never takes the others' unused slots (Medium: 2 pieces + 2 free
/// slots); only several arcs use what the others leave. n2: at a cap of 1 the arc has NO reserved slot (a muzzle / blast / rocket wins
/// it); it is still laid out as one piece and takes the slot only when nothing else is lit.
pub(crate) fn arc_slots(most: usize) -> usize {
	if most < 2 { 0 } else { (most / 2).clamp(1, PIECES) }
}

/// `ranked` (strongest first) into `picked` (rank order): at most `arcs` pieces and `most - (pieces taken)` other lights first, then
/// the strongest of the rest up to `most`.
fn split_budget(lights: &[Light], ranked: &[(f32, usize)], picked: &mut Vec<(f32, usize)>, keep: &mut Vec<bool>, most: usize, arcs: usize) {
	picked.clear();
	keep.clear();
	keep.resize(ranked.len(), false);
	let is_piece = |r: &(f32, usize)| lights[r.1].shape.piece;
	let pieces = ranked.iter().filter(|r| is_piece(r)).count().min(arcs);
	let others = most.saturating_sub(pieces);
	let (mut p, mut o) = (0, 0);
	for (k, r) in ranked.iter().enumerate() {
		if is_piece(r) && p < pieces {
			p += 1;
			keep[k] = true;
		} else if !is_piece(r) && o < others {
			o += 1;
			keep[k] = true;
		}
	}
	let mut left = most.saturating_sub(p + o);
	for (k, r) in ranked.iter().enumerate() {
		if !keep[k] && left > 0 {
			keep[k] = true;
			left -= 1;
		}
		if keep[k] {
			picked.push(*r);
		}
	}
}

/// [b137 G] R67 (user: "the zap claw ... has a single source of light, at the beginning where the whole electrical zap should be a
/// source of light"): an arc or a jagged beam the pack feeds as a chain of short spans (each with its `Live` segment light) lights as
/// `PIECES` segment lights at most, about `PIECE_M` m each, laid along its path: the light runs the whole arc, and each piece keeps the
/// flicker of its first span (a jitter new every field, its own seed), so the brightness crawls along the arc instead of the arc
/// flickering as one lamp. A second arc between the same two ends (the claw's twin strands) adds none.
const PIECE_M: f32 = 4.0;
const PIECES: usize = 3;

/// An arc `pieces` made: its start, end and first span.
pub(crate) type Run = ([f32; 3], [f32; 3], Light);

fn live_seg(l: &Light) -> bool {
	l.life <= 0.0 && l.seg != [0.0; 3]
}

fn seg_len(l: &Light) -> f32 {
	2.0 * dot(l.seg, l.seg).sqrt()
}

/// Replaces each run of consecutive `Live` segment lights that chain (each starts where the one before ends, `alike`) by its pieces
/// (see `PIECE_M`); `out` and `runs` are the caller's scratch. Lights that are no run stay as they are, in their order.
pub(crate) fn pieces(lights: &mut Vec<Light>, out: &mut Vec<Light>, runs: &mut Vec<Run>, max_pieces: usize) {
	if lights.len() < 2 || lights.len() > JOIN_MAX {
		return;
	}
	out.clear();
	runs.clear();
	let mut i = 0;
	while i < lights.len() {
		let mut j = i + 1;
		if live_seg(&lights[i]) {
			while j < lights.len() && live_seg(&lights[j]) && alike(&lights[i], &lights[j]) && near(ends(&lights[j - 1]).1, ends(&lights[j]).0, JOIN_M) {
				j += 1;
			}
		}
		if j - i < 2 {
			out.push(lights[i]);
			i += 1;
			continue;
		}
		let run = &lights[i..j];
		let (s, e) = (ends(&run[0]).0, ends(&run[run.len() - 1]).1);
		if !runs.iter().any(|r| near(r.0, s, 2.0 * JOIN_M) && near(r.1, e, 2.0 * JOIN_M) && alike(&r.2, &run[0])) {
			runs.push((s, e, run[0]));
			split_run(run, out, max_pieces);
		}
		i = j;
	}
	std::mem::swap(lights, out);
}

/// The pieces of one run into `out`: equal shares of its path length, at least one span each.
fn split_run(run: &[Light], out: &mut Vec<Light>, max_pieces: usize) {
	let total: f32 = run.iter().map(seg_len).sum();
	let n = ((total / PIECE_M).round() as usize).clamp(1, PIECES.min(max_pieces.max(1))).min(run.len());
	let rgb: [f32; 3] = std::array::from_fn(|c| run.iter().fold(0.0f32, |m, l| m.max(l.rgb[c])));
	let reach = run.iter().fold(0.0f32, |m, l| m.max(l.reach));
	let (mut k0, mut acc) = (0usize, 0.0f32);
	for p in 0..n {
		let goal = total * (p + 1) as f32 / n as f32;
		let last = run.len() - (n - p - 1); // spans left for the pieces after this one
		let mut k1 = k0;
		while k1 < last && (k1 == k0 || p + 1 == n || acc + 0.5 * seg_len(&run[k1]) < goal) {
			acc += seg_len(&run[k1]);
			k1 += 1;
		}
		let (pos, seg) = span(ends(&run[k0]).0, ends(&run[k1 - 1]).1);
		out.push(Light { pos, seg, rgb, reach, shape: Shape { piece: true, ..run[k0].shape }, ..run[k0] });
		k0 = k1;
	}
}

/// Ends of two lights closer than this (m) meet (`join`).
const JOIN_M: f32 = 0.3;
/// A joint may lie this share of the joined length (+ 0.15 m) off the straight joined segment.
const BEND: f32 = 0.25;
/// Most lights `join` looks at (more: left as they are).
const JOIN_MAX: usize = 256;

fn ends(l: &Light) -> ([f32; 3], [f32; 3]) {
	(sub(l.pos, l.seg), [l.pos[0] + l.seg[0], l.pos[1] + l.seg[1], l.pos[2] + l.seg[2]])
}

fn near(a: [f32; 3], b: [f32; 3], m: f32) -> bool {
	let d = sub(a, b);
	dot(d, d) < m * m
}

/// Same hue (each channel's share of the strongest within 0.3) and reach within 1.5x: one effect.
fn alike(a: &Light, b: &Light) -> bool {
	let (pa, pb) = (a.rgb[0].max(a.rgb[1]).max(a.rgb[2]), b.rgb[0].max(b.rgb[1]).max(b.rgb[2]));
	pa > 0.0 && pb > 0.0 && (0..3).all(|c| (a.rgb[c] / pa - b.rgb[c] / pb).abs() < 0.3) && a.reach.max(b.reach) <= 1.5 * a.reach.min(b.reach)
}

/// The two lights as one: a segment from `s` to `e`, the brighter colour and the longer reach of the two.
fn merged(a: &Light, b: &Light, s: [f32; 3], e: [f32; 3]) -> Light {
	let (pos, seg) = span(s, e);
	Light { pos, seg, rgb: std::array::from_fn(|c| a.rgb[c].max(b.rgb[c])), reach: a.reach.max(b.reach), ..*a }
}

/// Joins the frame's `Live` segment lights that make one line: a jagged arc or a smoothed ray drawn as many short spans (each with
/// its light) lights as one or a few long segments instead of taking a light slot per span. Two spans join when one's end meets the
/// other's start (within `JOIN_M`), they are `alike` and their joint lies near the straight joined segment (`BEND`: a chain bending
/// round a ball stays several lights); two that lie on each other (both ends meet, either way round: the second chain of a claw arc)
/// keep one. Birth / Death lights and points are left as they are.
pub(crate) fn join(lights: &mut Vec<Light>) {
	if lights.len() > JOIN_MAX {
		return;
	}
	let live = |l: &Light| l.life <= 0.0 && l.seg != [0.0; 3];
	let mut i = 0;
	while i < lights.len() {
		let mut grew = false;
		if live(&lights[i]) {
			let (si, ei) = ends(&lights[i]);
			for j in 0..lights.len() {
				if j == i || !live(&lights[j]) || !alike(&lights[i], &lights[j]) {
					continue;
				}
				let (sj, ej) = ends(&lights[j]);
				let new = if (near(si, sj, 2.0 * JOIN_M) && near(ei, ej, 2.0 * JOIN_M)) || (near(si, ej, 2.0 * JOIN_M) && near(ei, sj, 2.0 * JOIN_M)) {
					Some(merged(&lights[i], &lights[j], si, ei))
				} else if lights[i].shape.piece || lights[j].shape.piece {
					None // [b137 G] the pieces of an arc stay apart (`pieces`)
				} else {
					let pair = if near(ei, sj, JOIN_M) { Some((si, ei, ej)) } else if near(ej, si, JOIN_M) { Some((sj, si, ei)) } else { None };
					pair.and_then(|(s, joint, e)| {
						let len = dot(sub(e, s), sub(e, s)).sqrt();
						let (c, h) = span(s, e);
						(2.0 * dot(h, h).sqrt() >= len - 1e-3 && dist(c, h, joint) <= BEND * len + 0.15).then(|| merged(&lights[i], &lights[j], s, e))
					})
				};
				if let Some(m) = new {
					lights[i] = m;
					lights.swap_remove(j);
					if i == lights.len() {
						i = j; // (`i` was the last light: the swap moved it into slot j)
					}
					grew = true;
					break;
				}
			}
		}
		if !grew {
			i += 1;
		}
	}
}

#[cfg(test)]
mod tests {
	use super::super::rows::{Cell, Class};
	use super::*;

	fn at<'a>(to: Option<[f32; 3]>, hist: &'a [[f32; 3]]) -> At<'a> {
		At { pos: [0.0; 3], vel: [0.0; 3], to, normal: None, rgb: [1.0, 0.5, 0.25, 1.0], hist }
	}

	fn light(kind: Kind, when: When) -> Part {
		Part { kind, when, class: Class::Flash, cell: Cell { layer: 0, first: 1, frames: 1, grid: 4 }, colour: [[1.0; 4]; 2], tinted: true, size: [0.0; 2], life: 0.5, additive: true, glow: 0.0 }
	}

	fn sparks() -> Part {
		light(Kind::Burst { count: 3, speed: [1.0, 2.0], cone: 0.5, gravity: 0.0, drag: 0.0, stretch: 0.0, floor: -1.0 }, When::Death)
	}

	/// The falloff follows the distance to the SEGMENT: the same along its whole length, growing off it; past an end it is the
	/// distance to that end; a zero-length segment is a point.
	#[test]
	fn segment_distance_along_and_off_the_segment() {
		let (c, h) = span([0.0; 3], [10.0, 0.0, 0.0]);
		assert_eq!((c, h), ([5.0, 0.0, 0.0], [5.0, 0.0, 0.0]));
		for x in [0.0, 2.5, 5.0, 7.5, 10.0] {
			assert!((dist(c, h, [x, 3.0, 0.0]) - 3.0).abs() < 1e-5, "beside the beam at x {x}: 3 m off it");
		}
		assert!((dist(c, h, [13.0, 4.0, 0.0]) - 5.0).abs() < 1e-5, "past the far end: to the end");
		assert!((dist(c, h, [-3.0, 0.0, 4.0]) - 5.0).abs() < 1e-5, "behind the source end");
		assert_eq!(nearest(c, h, [4.0, 9.0, -2.0]), [4.0, 0.0, 0.0]);
		let p = [1.0, 2.0, 3.0];
		assert_eq!(nearest(p, [0.0; 3], [9.0, 9.0, 9.0]), p, "zero length = a point");
		assert!((dist(p, [0.0; 3], [1.0, 2.0, 7.0]) - 4.0).abs() < 1e-6);
		let (c, h) = span([0.0; 3], [1000.0, 0.0, 0.0]);
		assert_eq!((c[0], h[0]), (HALF_MAX, HALF_MAX), "a very long beam keeps its source end");
	}

	/// A light part on a source with a far end is a segment; a LineLight without one follows its trail; else a point.
	#[test]
	fn lights_make_segments_points_and_trails() {
		let p = light(Kind::Light { reach: 4.0, gain: 2.0 }, When::Live);
		let beam = make(&p, &at(Some([0.0, 0.0, 8.0]), &[]), 0.0, 1).unwrap();
		assert_eq!((beam.pos, beam.seg, beam.life), ([0.0, 0.0, 4.0], [0.0, 0.0, 4.0], 0.0));
		assert_eq!(beam.rgb, [2.0, 1.0, 0.5], "the source's colour x gain");
		let point = make(&p, &at(None, &[[1.0, 0.0, 0.0]]), 0.0, 1).unwrap();
		assert_eq!((point.pos, point.seg), ([0.0; 3], [0.0; 3]), "a plain light ignores the trail");
		let hist = [[-1.0, 0.0, 0.0], [-2.0, 0.0, 0.0], [-3.0, 0.0, 0.0]];
		let t = light(Kind::LineLight { reach: 3.0, gain: 1.0, flick: 0.0, back: 2, tail: 0.0 }, When::Death);
		let trail = make(&t, &at(None, &hist), 0.0, 1).unwrap();
		assert_eq!((trail.pos, trail.seg, trail.life), ([-1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], 0.5), "head to the 2nd last place");
		let short = make(&light(Kind::LineLight { reach: 3.0, gain: 1.0, flick: 0.0, back: 9, tail: 0.0 }, When::Live), &at(None, &hist[..1]), 0.0, 1).unwrap();
		assert_eq!(short.seg, [-0.5, 0.0, 0.0], "a short history: its oldest place");
		assert!(make(&sparks(), &at(None, &[]), 0.0, 1).is_none());
	}

	/// Flicker stays in 1 - |flick| ..= 1; a jitter changes with the field's seed, a smooth one with time only.
	#[test]
	fn flicker_stays_in_its_range() {
		assert_eq!(flicker(0.0, 3.0, 9), 1.0);
		let (mut lo, mut hi) = (1.0f32, 0.0f32);
		for i in 0..400 {
			for f in [0.4f32, -0.4] {
				let v = flicker(f, i as f32 * 0.013, i);
				assert!((0.6 - 1e-6..=1.0 + 1e-6).contains(&v), "{f} {v}");
				lo = lo.min(v);
				hi = hi.max(v);
			}
		}
		assert!(hi - lo > 0.2, "it does flicker: {lo}..{hi}");
		assert_eq!(flicker(0.5, 1.0, 1), flicker(0.5, 1.0, 2), "smooth: time only");
	}

	/// An explosion light (`tail` 0.3, life 1 s): a flash that drops to ~30 % within ~0.2 s, then that glow fades out with the life;
	/// a Live flickering light carries its shape, and its strength stays in the flicker's range.
	#[test]
	fn a_blast_light_flashes_then_glows() {
		let p = light(Kind::LineLight { reach: 6.0, gain: 3.0, flick: 0.0, back: 0, tail: 0.3 }, When::Death);
		let l = Light { life: 1.0, ..make(&p, &at(None, &[]), 2.0, 1).unwrap() };
		assert_eq!(l.shape, Shape { flick: 0.0, tail: 0.3, seed: 1, piece: false });
		assert!((strength(&l, 2.0) - 1.0).abs() < 1e-6, "full at the blast");
		let s = |dt: f32| strength(&l, 2.0 + dt);
		assert!(s(0.2) < 0.45 && s(0.2) > 0.3 * 0.8 - 1e-3, "{}", s(0.2));
		assert!(s(0.5) > 0.12 && s(0.5) < 0.2, "the glow fading: {}", s(0.5));
		assert_eq!(s(1.0), 0.0);
		let f = make(&light(Kind::LineLight { reach: 3.0, gain: 1.0, flick: -0.5, back: 0, tail: 0.0 }, When::Live), &at(None, &[]), 0.0, 77).unwrap();
		assert_eq!(f.rgb, [1.0, 0.5, 0.25], "flicker is applied when read, not baked in");
		let v = strength(&f, 0.0);
		assert!((0.5..=1.0).contains(&v) && v == flicker(-0.5, 0.0, 77));
	}

	/// A jagged chain of spans lights as one segment (in any order; a second chain on the same path adds none); a chain bending round
	/// a ball stays several lights; unlike colours and Birth / Death lights never join.
	#[test]
	fn chains_of_spans_join_into_one_light() {
		let sp = |a: [f32; 3], b: [f32; 3], rgb: [f32; 3], life: f32| {
			let (pos, seg) = span(a, b);
			Light { pos, seg, rgb, reach: 4.0, born: 0.0, life, ..Default::default() }
		};
		let w = [1.0, 1.0, 2.0];
		let p = [[0.0, 0.0, 0.0], [2.0, 0.3, 0.0], [4.0, -0.2, 0.0], [6.0, 0.0, 0.0]];
		let chain = [sp(p[0], p[1], w, 0.0), sp(p[1], p[2], w, 0.0), sp(p[2], p[3], w, 0.0)];
		for order in [[0, 1, 2], [2, 1, 0], [1, 2, 0]] {
			let mut v: Vec<Light> = order.iter().map(|&k| chain[k]).collect();
			v.push(sp([0.0, 0.0, 0.1], [6.0, 0.0, 0.1], w, 0.0));
			join(&mut v);
			assert_eq!(v.len(), 1, "{order:?}: {v:?}");
			let (s, e) = ends(&v[0]);
			assert!(near(s, p[0], 0.2) && near(e, p[3], 0.2), "{order:?}: {s:?} {e:?}");
		}
		let sq = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.0]];
		let mut v: Vec<Light> = (0..4).map(|k| sp(sq[k], sq[k + 1], w, 0.0)).collect();
		join(&mut v);
		assert_eq!(v.len(), 4, "a square round a ball keeps its sides");
		let mut v = vec![sp(p[0], p[1], w, 0.0), sp(p[1], p[2], [2.0, 0.0, 0.0], 0.0), sp(p[2], p[3], w, 0.3)];
		join(&mut v);
		assert_eq!(v.len(), 3, "another hue / a Birth light");
	}

	/// [b137 G] R67: a 12 m arc fed as 6 jagged spans lights as 3 pieces along it (each flickering with its own seed), a twin arc
	/// between the same ends adds none, a 3 m arc is one light, a lone beam stays as it is; `join` never chains the pieces back.
	#[test]
	fn arcs_light_in_pieces_along_their_path() {
		let sp = |a: [f32; 3], b: [f32; 3], seed: u32| {
			let (pos, seg) = span(a, b);
			Light { pos, seg, rgb: [0.4, 0.6, 1.0], reach: 5.0, shape: Shape { flick: -0.4, seed, ..Default::default() }, ..Default::default() }
		};
		let chain = |len: f32, n: usize, wob: f32, seed: u32| -> Vec<Light> {
			let p = |i: usize| [len * i as f32 / n as f32, if i == 0 || i == n { 0.0 } else { wob * (i % 2) as f32 }, 0.0];
			(0..n).map(|i| sp(p(i), p(i + 1), seed + i as u32)).collect()
		};
		let beam = Light { pos: [0.0, 9.0, 0.0], seg: [0.0, 0.0, 3.0], rgb: [1.0, 0.3, 0.0], reach: 5.0, ..Default::default() };
		let mut v = vec![beam];
		v.extend(chain(12.0, 6, 0.5, 100));
		v.extend(chain(12.0, 6, -0.6, 200));
		let (mut out, mut runs) = (Vec::new(), Vec::new());
		pieces(&mut v, &mut out, &mut runs, PIECES);
		assert_eq!(v.len(), 4, "the beam + 3 pieces of the first arc: {v:?}");
		assert_eq!(v[0], beam);
		let arc = &v[1..];
		assert!(arc.iter().all(|l| l.shape.piece && (seg_len(l) - 4.0).abs() < 0.3), "{arc:?}");
		assert!(near(ends(&arc[0]).0, [0.0; 3], 1e-4) && near(ends(&arc[2]).1, [12.0, 0.0, 0.0], 1e-4), "from end to end");
		assert!(near(ends(&arc[0]).1, ends(&arc[1]).0, 1e-4) && near(ends(&arc[1]).1, ends(&arc[2]).0, 1e-4), "joined pieces");
		let seeds: std::collections::HashSet<u32> = arc.iter().map(|l| l.shape.seed).collect();
		assert_eq!(seeds.len(), 3, "each piece flickers on its own");
		let before = v.clone();
		join(&mut v);
		assert_eq!(v, before, "join keeps the pieces apart");
		let mut short = chain(3.0, 4, 0.2, 7);
		pieces(&mut short, &mut out, &mut runs, PIECES);
		assert_eq!(short.len(), 1);
		assert!(near(ends(&short[0]).0, [0.0; 3], 1e-4) && near(ends(&short[0]).1, [3.0, 0.0, 0.0], 1e-4));
		let mut two = chain(40.0, 2, 1.0, 9);
		pieces(&mut two, &mut out, &mut runs, PIECES);
		assert_eq!(two.len(), 2, "no more pieces than spans");
	}

	/// [b137 G] Cost: `pieces` + `join` + the ranking on a busy frame (4 claw arcs of 12 spans, 40 other lights), per redraw.
	#[test]
	fn arc_pieces_cost_is_small() {
		let mut lights = Vec::new();
		for a in 0..4 {
			for i in 0..12 {
				let (pos, seg) = span([i as f32, a as f32 * 5.0, (i % 2) as f32 * 0.3], [i as f32 + 1.0, a as f32 * 5.0, ((i + 1) % 2) as f32 * 0.3]);
				lights.push(Light { pos, seg, rgb: [0.4, 0.6, 1.0], reach: 5.0, ..Default::default() });
			}
		}
		for k in 0..40 {
			lights.push(Light { pos: [k as f32 * 3.0, -9.0, 0.0], rgb: [1.0, 0.5, 0.2], reach: 4.0, life: 0.5, ..Default::default() });
		}
		let (mut scratch, mut out) = (Scratch::default(), Vec::new());
		let n = 2000;
		let t0 = std::time::Instant::now();
		for _ in 0..n {
			strongest_into(&lights, 0.1, [0.0; 3], 8, &mut scratch, &mut out);
		}
		let us = t0.elapsed().as_secs_f64() * 1e6 / n as f64;
		println!("wfx lights: pieces + join + rank of {} lights: {us:.1} us per redraw", lights.len());
		assert_eq!(out.len(), 8);
		assert!(us < 2000.0, "{us} us");
	}

	/// [b138 LG] RV137 A-m4: at every Particles cap an arc keeps its share (Low: one segment over the whole arc) AND a muzzle, a blast
	/// and a rocket light close to the zap are never crowded out.
	#[test]
	fn arc_and_other_lights_share_the_cap() {
		let spans: Vec<Light> = (0..6)
			.map(|i| {
				let p = |k: usize| [k as f32 * 2.0, if k == 0 || k == 6 { 0.0 } else { 0.3 * (k % 2) as f32 }, 0.0];
				let (pos, seg) = span(p(i), p(i + 1));
				Light { pos, seg, rgb: [0.4, 0.6, 1.0], reach: 5.0, shape: Shape { flick: -0.4, seed: i as u32, ..Default::default() }, ..Default::default() }
			})
			.collect();
		let others = [[1.0, 1.0, 0.0], [5.0, 1.0, 1.0], [9.0, 1.0, 0.0]].map(|p| Light { pos: p, rgb: [2.0, 1.0, 0.3], reach: 4.0, life: 0.5, ..Default::default() });
		let mut all = spans.clone();
		all.extend(others);
		for (cap, arc_min, other_min) in [(2usize, 1usize, 1usize), (4, 2, 2), (8, 3, 3)] {
			let got = strongest(&all, 0.1, [6.0, 3.0, 0.0], cap);
			let arcs = got.iter().filter(|l| l.seg != [0.0; 3]).count();
			let pts = got.len() - arcs;
			assert!(arcs >= arc_min && pts >= other_min, "cap {cap}: {arcs} arc lights + {pts} others of {got:?}");
			assert!(got.len() <= cap);
			if cap == 2 {
				let l = &got.iter().find(|l| l.seg != [0.0; 3]).unwrap();
				assert!((2.0 * l.seg[0] - 12.0).abs() < 0.5, "Low: one segment along the whole 12 m arc: {l:?}");
			}
		}
		assert_eq!(strongest(&spans, 0.1, [6.0, 3.0, 0.0], 4).len(), 2, "no others: the arc keeps its 2 pieces (Medium) and nothing invents lights");
	}

	/// [b139 LT] RV138 n2 + m2: at a cap of 1 (Low 2 minus the shield's light) a muzzle / blast wins the only slot over the arc, the arc
	/// takes it when nothing else is lit; at a cap of 3 (Medium 4 minus the shield) the arc and the others still both appear.
	#[test]
	fn a_cap_cut_by_the_shield_keeps_the_split() {
		let spans: Vec<Light> = (0..6)
			.map(|i| {
				let (pos, seg) = span([i as f32 * 2.0, 0.0, 0.0], [i as f32 * 2.0 + 2.0, 0.0, 0.0]);
				Light { pos, seg, rgb: [0.4, 0.6, 1.0], reach: 5.0, shape: Shape { flick: -0.4, seed: i as u32, ..Default::default() }, ..Default::default() }
			})
			.collect();
		let other = Light { pos: [1.0, 1.0, 0.0], rgb: [0.5, 0.3, 0.1], reach: 4.0, life: 0.5, ..Default::default() };
		let eye = [6.0, 3.0, 0.0];
		assert_eq!(arc_slots(1), 0);
		let mut all = spans.clone();
		all.push(other);
		let one = strongest(&all, 0.1, eye, 1);
		assert_eq!(one.len(), 1);
		assert_eq!(one[0].seg, [0.0; 3], "the muzzle keeps the only slot: {one:?}");
		let alone = strongest(&spans, 0.1, eye, 1);
		assert_eq!(alone.len(), 1, "an arc alone still lights");
		let three = strongest(&all, 0.1, eye, 3);
		assert_eq!((three.iter().filter(|l| l.seg != [0.0; 3]).count(), three.iter().filter(|l| l.seg == [0.0; 3]).count()), (1, 1));
	}

	/// The kit keeps its strongest lights for the eye: bright and near first, a dim far one dropped at the cap, a dead one never.
	#[test]
	fn strongest_ranks_by_brightness_and_nearness() {
		let l = |x: f32, b: f32, seg: [f32; 3], life: f32| Light { pos: [x, 0.0, 0.0], seg, rgb: [b, 0.0, 0.0], reach: 4.0, born: 0.0, life, ..Default::default() };
		let lights = [l(100.0, 1.0, [0.0; 3], 0.0), l(5.0, 1.0, [0.0; 3], 0.0), l(5.0, 3.0, [0.0; 3], 0.0), l(1.0, 9.0, [0.0; 3], 0.5), l(40.0, 1.0, [0.0, 4.0, 0.0], 0.0)];
		let got = strongest(&lights, 1.0, [0.0; 3], 3);
		assert_eq!(got.len(), 3);
		assert_eq!(got[0].rgb[0], 3.0, "bright and near first");
		assert_eq!((got[1].pos[0], got[1].rgb[0]), (40.0, 1.0), "a beam's width counts: an 8 m segment 40 m off beats the same point 5 m off");
		assert_eq!(got[2].pos[0], 5.0, "the far dim point is past the cap; the faded one never");
		assert!(rank(&lights[1], 0.0, [0.0; 3]) > rank(&lights[0], 0.0, [0.0; 3]));
		assert_eq!(strongest(&lights, 1.0, [0.0; 3], 0).len(), 0);
	}
}
