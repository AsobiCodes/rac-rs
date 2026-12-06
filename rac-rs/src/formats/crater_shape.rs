//! [PC] The ONE sand-crater shape of both games (snow & sand, build 88 design b88\D\DESIGN.md section 4; reshaped 2026-12-04 on the
//! user's "the craters on sand look bad ... It just creates a ring and that's it. They need to be deeper and less symmetrical" and
//! "it's shallow as hell"). The engine's `ground_crater` (the crater mesh, the source's walkers and prints) and the crater collision
//! (`coll_dent`, through the packs' `crater_coll.rs`) all read THIS code, so what Ratchet sees is what he stands on; it lives here
//! because formats may not know the engine.
//!
//! One crater = centre (x, y), radius R, depth D. Its shape is fixed by its centre alone (`Shape::of`: a hash of the f32 bits, so the
//! picture, the collision and a reload from RAM always agree): the bowl's edge comes in by up to `OUTLINE` R along four angular
//! waves, the bowl is deeper on one side (`TILT`), and the rim is lumpy (`LUMP`). With s = r / (R e(angle)):
//!   bowl = -D frac(s) (1 + TILT (offset . tilt) / R)                        for s < 1
//!   rim  = min(RIM_H, RIM_K R) lump(angle) 16 x^2 (1 - x)^2, x = (s - RIM_IN) / (RIM_OUT - RIM_IN)   for RIM_IN <= s < RIM_OUT
//! frac is a rounded cone (`bowl_frac`): a round floor, a straight steep wall, a rounded lip, as a blast leaves in sand (was the soft
//! dimple (1 - s^2)^2, at most 0.4 m deep). The rim starts inside the bowl wall with zero slope, so the wall runs up into the crest
//! with no crease line (the old shape's "ring"). No trig and no libm call anywhere: the same bits on every platform (the collision
//! writes game RAM).
//! Overlapping craters: the deepest bowl (never below -`MAX_DEPTH`) plus the highest rim faded out where a bowl is deeper than
//! `RIM_H` (one bowl eats another's rim; the sum stays continuous).

/// The deepest any bowl (or a pile of overlapping bowls) goes (m). [b103] R55 ("if i make a crater and throw a bomb in there it will
/// deepen the crater and so on"): 1.6 (was 1.0 = one blast's most, engine ground_crater `BLAST_DEPTH`); later blasts dig a crater on
/// to here, widened to R >= D / SLOPE_K (3.1 m), and never closer than 0.5 m to world z 0 (engine ground_src `deep_cap`: the
/// collision lattice's z row 0). Deeper bowls would need ever wider craters (more rebuilt collision cells per crater, the region
/// is 0x3F000 bytes for 16) and Ratchet (about 1 m tall) could no longer see out [I].
pub const MAX_DEPTH: f32 = 1.6;
/// D <= SLOPE_K R: with the outline, tilt and rim below, the steepest point of any crater stays at 45 degrees (test
/// `walls_stay_walkable`); the game takes ground as walkable up to 50 degrees (ground ray n.z >= 0.6428,
/// decomp\notes\collision_and_gameplay.md), so walkers walk out. The kinds (engine ground_crater.rs) go this deep.
pub const SLOPE_K: f32 = 0.52;
/// The bowl's slope rises over the floor (s < `FLOOR`) and eases off over the lip (s > 1 - `LIP`); between them the wall is straight.
/// Wider ramps = rounder, shallower bowls; narrower = deeper bowls whose bends the collision lattice (pitch R / 4) follows worse
/// (about 0.07 m off at the Big kind with these values; coll_dent_tests).
pub const FLOOR: f32 = 0.35;
pub const LIP: f32 = 0.35;
/// The rim rises from `RIM_IN` R (inside the bowl wall) to its crest at the bowl's edge and falls back to the ground at `RIM_OUT` R.
pub const RIM_IN: f32 = 0.7;
pub const RIM_OUT: f32 = 1.3;
/// The rim's crest height (m): `RIM_K` R, at most `RIM_H` (a higher, narrower rim falls between the collision lattice's points).
pub const RIM_H: f32 = 0.10;
pub const RIM_K: f32 = 0.06;
/// The bowl's edge comes in by up to this part of R.
pub const OUTLINE: f32 = 0.15;
/// One side of the bowl is up to this part deeper (the other as much shallower) at the edge.
pub const TILT: f32 = 0.18;
/// The rim's crest varies between (1 - LUMP) and 1 of its height around the crater.
pub const LUMP: f32 = 0.65;

/// Weights of the outline's waves 1..4 per turn and of the rim's waves 2..4 (each set sums to 1).
const EDGE_W: [f32; 4] = [0.2, 0.35, 0.25, 0.2];
const RIM_W: [f32; 3] = [0.45, 0.35, 0.2];

fn mix(mut h: u32) -> u32 {
	h ^= h >> 16;
	h = h.wrapping_mul(0x7feb_352d);
	h ^= h >> 15;
	h = h.wrapping_mul(0x846c_a68b);
	h ^ (h >> 16)
}

/// A unit direction from a hash, without trig: the rational point of the circle ((1 - t^2), 2t) / (1 + t^2) for t in [-1, 1]
/// (the right half), turned to the left half by bit 31.
fn unit(h: u32) -> [f32; 2] {
	let t = (h & 0xffff) as f32 / 32767.5 - 1.0;
	let k = 1.0 / (1.0 + t * t);
	let (c, s) = ((1.0 - t * t) * k, 2.0 * t * k);
	if h >> 31 == 1 {
		[-c, -s]
	} else {
		[c, s]
	}
}

/// The per-crater shape: the waves' (cos, sin) weights, already scaled by `EDGE_W` / `RIM_W`, and the tilt direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
	edge: [[f32; 2]; 4],
	rim: [[f32; 2]; 3],
	tilt: [f32; 2],
}

impl Shape {
	/// The shape of the crater centred at (x, y): from the bits of x and y only.
	pub fn of(x: f32, y: f32) -> Shape {
		let mut h = mix(x.to_bits() ^ mix(y.to_bits() ^ 0x9e37_79b9));
		let mut v = [[0.0f32; 2]; 8];
		for (i, o) in v.iter_mut().enumerate() {
			h = mix(h.wrapping_add(0x6d2b_79f5).wrapping_add(i as u32));
			*o = unit(h);
		}
		let edge = [0, 1, 2, 3].map(|k| [EDGE_W[k] * v[k][0], EDGE_W[k] * v[k][1]]);
		let rim = [0, 1, 2].map(|k| [RIM_W[k] * v[5 + k][0], RIM_W[k] * v[5 + k][1]]);
		Shape { edge, rim, tilt: v[4] }
	}
}

/// (cos k a, sin k a) for k = 1..4 from the unit direction (c, s) = (cos a, sin a).
fn waves(c: f32, s: f32) -> [[f32; 2]; 4] {
	let w2 = [c * c - s * s, 2.0 * c * s];
	let w3 = [w2[0] * c - w2[1] * s, w2[1] * c + w2[0] * s];
	let w4 = [w3[0] * c - w3[1] * s, w3[1] * c + w3[0] * s];
	[[c, s], w2, w3, w4]
}

/// The bowl's depth as a part of D at s = r / (R e) in [0, 1]: 1 at the centre, 0 at the edge, slope 0 at both. The slope rises by a
/// smoothstep over `FLOOR`, holds its steepest (K) over the wall and falls by a smoothstep over `LIP` (smooth light: no ring where
/// the wall begins or ends); K makes the drop exactly 1.
pub fn bowl_frac(s: f32) -> f32 {
	const K: f32 = 1.0 / (1.0 - 0.5 * (FLOOR + LIP));
	// The integral of smoothstep(0, 1, u) from 0 to u.
	let ramp = |u: f32| u * u * u - 0.5 * u * u * u * u;
	let drop = if s < FLOOR {
		K * FLOOR * ramp(s / FLOOR)
	} else if s < 1.0 - LIP {
		K * (s - 0.5 * FLOOR)
	} else {
		1.0 - K * LIP * ramp((1.0 - s) / LIP)
	};
	1.0 - drop
}

/// The rim's crest height of a crater of radius `r`.
pub fn rim_height(r: f32) -> f32 {
	RIM_H.min(RIM_K * r)
}

/// (bowl, rim) of ONE crater (centre `ax`, `ay`, radius `r`, depth `d`) at world (x, y): bowl <= 0, rim >= 0, both 0 from `RIM_OUT` R.
pub fn parts(ax: f32, ay: f32, r: f32, d: f32, x: f32, y: f32) -> (f32, f32) {
	let (dx, dy) = (x - ax, y - ay);
	let d2 = dx * dx + dy * dy;
	let reach = r * RIM_OUT;
	if !(d2 < reach * reach) {
		return (0.0, 0.0);
	}
	let dist = d2.sqrt();
	let (c, s) = if dist > 1e-6 { (dx / dist, dy / dist) } else { (1.0, 0.0) };
	let sh = Shape::of(ax, ay);
	let w = waves(c, s);
	let n: f32 = (0..4).map(|k| sh.edge[k][0] * w[k][0] + sh.edge[k][1] * w[k][1]).sum();
	let e = 1.0 - OUTLINE * 0.5 * (1.0 + n);
	let sr = dist / (r * e);
	let bowl = if sr < 1.0 { -d * bowl_frac(sr) * (1.0 + TILT * (dx * sh.tilt[0] + dy * sh.tilt[1]) / r) } else { 0.0 };
	let rim = if (RIM_IN..RIM_OUT).contains(&sr) {
		let nr: f32 = (0..3).map(|k| sh.rim[k][0] * w[k + 1][0] + sh.rim[k][1] * w[k + 1][1]).sum();
		let lump = 1.0 - LUMP * 0.5 * (1.0 + nr);
		let x = (sr - RIM_IN) / (RIM_OUT - RIM_IN);
		let b = x * (1.0 - x);
		rim_height(r) * lump * 16.0 * b * b
	} else {
		0.0
	};
	(bowl, rim)
}

/// The height change at world (x, y) under all craters of `list` (centre x, centre y, R, D): the deepest bowl (not below
/// -`MAX_DEPTH`), plus the highest rim faded out where a bowl is deeper than `RIM_H`.
pub fn dz(list: impl IntoIterator<Item = (f32, f32, f32, f32)>, x: f32, y: f32) -> f32 {
	let (mut bowl, mut rim) = (0.0f32, 0.0f32);
	for (ax, ay, r, d) in list {
		let (b, m) = parts(ax, ay, r, d, x, y);
		bowl = bowl.min(b);
		rim = rim.max(m);
	}
	bowl.max(-MAX_DEPTH) + rim * (1.0 + bowl / RIM_H).clamp(0.0, 1.0)
}

#[cfg(test)]
#[path = "crater_shape_tests.rs"]
mod tests;
