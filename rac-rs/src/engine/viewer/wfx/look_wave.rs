//! [PC] Weapon effects (b133 WD2): rings, tubes, twisted rays and swing ribbons, game-neutral, on the generated art layer "waves"
//! (rac-rs/tools/wfx_waves/gen.py; atlas.rs `ATLASES`). The pack builds the shapes out of SPANS (a fed point with `to`, one beam card
//! each) with the helpers below (`ring_loop`, `smooth`, `spans`) and feeds them every field; the frame smoothing pairs spans by id.
//! Every part is TINTED by the point's colour (`WfxPoint::rgb`): the pack passes the retail colour and / or a fade there, the look
//! gives the hue and the brightness. Looks a pack's rows name:
//! - `ring`: one span of a shock ring / tube ring: a soft rippled glow band under a thin bright front, scrolling round the ring.
//! - `swirl`: one span of a flow line (suction): comet streaks scrolling along the span (from `pos` towards `to`).
//! - `helix`: one span of a twisted ray: two strands winding round each other over a soft glow, scrolling along the ray.
//! - `swoosh`: one span of a swing ribbon: a sharp leading edge with speed lines over a glow band.
//! - `mote`: a pulled speck (a fed point that moves): a ragged hot mote with a short streak through its last places.
//! - `vortex`: a whirlpool glow on a point (a muzzle that sucks in): turning spiral arms, a soft core, a light.
//! - `sparkle`: a twinkle burst at each new id: a star flash and twinkling stars drifting out, a short light.
//! - `glow`: a soft glow + a small burst star and a light on a point while it lives (a charged glove, a muzzle).
//! - `impact`: at each new id and where the source dies: a burst star, sparks under gravity, an expanding ring, a light.
//! Every number is a `RAC_TUNE` knob `<prefix>_<name>` (read once).

use super::atlas;
use super::rows::{Cell, Class, Kind, Look, Part, When};

/// Cells of the "waves" layer (4 x 4 grid; gen.py lists them).
pub const BAND_CORE: u16 = 0;
pub const BAND_GLOW: u16 = 1;
pub const SWIRL: u16 = 2;
pub const HELIX: u16 = 3;
/// Four frames each.
pub const SPARKLE: u16 = 4;
pub const VORTEX: u16 = 8;
pub const SPECK: u16 = 12;
pub const SWOOSH: u16 = 13;
pub const BURST: u16 = 14;
pub const SOFT: u16 = 15;

/// A look's colours (linear, 1.0 = full): the hot core, the glow, the sparks. The point's colour multiplies them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaveTint {
	pub core: [f32; 3],
	pub glow: [f32; 3],
	pub spark: [f32; 3],
}

fn knob(prefix: &str, name: &str, d: f32) -> f32 {
	crate::devtune::f32(&format!("{prefix}_{name}"), d)
}

fn cell(first: u16, frames: u16) -> Cell {
	Cell { layer: atlas::layer("waves"), first, frames, grid: 4 }
}

fn rgba(c: [f32; 3], k: f32, a: f32) -> [f32; 4] {
	[c[0] * k, c[1] * k, c[2] * k, a]
}

fn leak(name: &'static str, parts: Vec<Part>) -> &'static Look {
	Box::leak(Box::new(Look { name, parts: Box::leak(parts.into_boxed_slice()) }))
}

/// A tinted additive part.
#[allow(clippy::too_many_arguments)]
fn part(when: When, kind: Kind, class: Class, cell: Cell, colour: [[f32; 4]; 2], size: [f32; 2], life: f32, glow: f32) -> Part {
	Part { when, kind, class, cell, colour, tinted: true, size, life, additive: true, glow }
}

fn tuned(prefix: &str, t: WaveTint) -> WaveTint {
	WaveTint { glow: [knob(prefix, "gr", t.glow[0]), knob(prefix, "gg", t.glow[1]), knob(prefix, "gb", t.glow[2])], ..t }
}

fn light(prefix: &str, when: When, t: WaveTint, reach: f32, gain: f32, life: f32) -> Part {
	let k = |n: &str, d: f32| knob(prefix, n, d);
	part(when, Kind::Light { reach: k("reach", reach), gain: k("light", gain) }, Class::Flash, cell(SOFT, 1), [rgba(t.glow, 1.0, 1.0); 2], [0.0; 2], life, 0.0)
}

/// Two beam parts of one span: a wide `under` band and a thin `top` band scrolling the other way.
#[allow(clippy::too_many_arguments)]
fn band(prefix: &str, t: WaveTint, under: u16, top: u16, widths: [f32; 2], scroll: f32, alphas: [f32; 2]) -> Vec<Part> {
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let glow = k("glow", 0.8);
	let sc = k("scroll", scroll);
	vec![
		part(When::Live, Kind::Beam { scroll: -0.45 * sc }, Class::Trail, cell(under, 1), [rgba(t.glow, k("glow_k", 1.0), k("glow_a", alphas[0])); 2], [k("glow_w", widths[0]); 2], 0.0, glow),
		part(When::Live, Kind::Beam { scroll: sc }, Class::Trail, cell(top, 1), [rgba(t.core, k("core_k", 1.4), k("core_a", alphas[1])); 2], [k("core_w", widths[1]); 2], 0.0, glow),
	]
}

/// One span of a ring (shock ring, tube ring); `widths` = (glow, front) in m.
pub fn ring(prefix: &str, name: &'static str, t: WaveTint, widths: [f32; 2]) -> &'static Look {
	let t = tuned(prefix, t);
	leak(name, band(prefix, t, BAND_GLOW, BAND_CORE, widths, 0.9, [0.55, 0.95]))
}

/// One span of a flow line (streaks run from `pos` towards `to`).
pub fn swirl(prefix: &str, name: &'static str, t: WaveTint, width: f32) -> &'static Look {
	let t = tuned(prefix, t);
	leak(name, band(prefix, t, BAND_GLOW, SWIRL, [width * 2.2, width], -2.2, [0.25, 0.95]))
}

/// One span of a twisted ray; [b133 WL] it lights the world along it (a ray's spans join into one or a few lights, lamp.rs `join`),
/// shimmering a little, in the ray's own colour and fade.
pub fn helix(prefix: &str, name: &'static str, t: WaveTint, width: f32) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let mut v = band(prefix, t, BAND_GLOW, HELIX, [width * 2.4, width], 1.6, [0.5, 1.0]);
	let lit = Kind::LineLight { reach: k("reach", 4.5), gain: k("light", 1.0), flick: -k("flick", 0.15), back: 0, tail: 0.0 }; // [b137 G] R67: the ray lights its path (was 3.5 m, 0.6)
	v.push(part(When::Live, lit, Class::Flash, cell(SOFT, 1), [rgba(t.glow, 1.0, 1.0); 2], [0.0; 2], 0.0, 0.0));
	leak(name, v)
}

/// One span of a swing ribbon.
pub fn swoosh(prefix: &str, name: &'static str, t: WaveTint, width: f32) -> &'static Look {
	let t = tuned(prefix, t);
	leak(name, band(prefix, t, BAND_GLOW, SWOOSH, [width * 1.6, width], 0.35, [0.45, 0.7]))
}

/// A pulled speck: a mote and a streak through its last places.
pub fn mote(prefix: &str, name: &'static str, t: WaveTint) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let glow = k("glow", 0.7);
	leak(
		name,
		vec![
			part(When::Live, Kind::Sprite { fps: 0.0 }, Class::Sprite, cell(SPECK, 1), [rgba(t.core, k("mote_k", 1.2), 1.0); 2], [k("mote", 0.16); 2], 0.0, glow),
			part(When::Live, Kind::Trail { points: k("trail_n", 4.0).clamp(1.0, 7.0) as u8 }, Class::Trail, cell(BAND_CORE, 1), [rgba(t.glow, 1.2, 0.8); 2], [k("trail_w", 0.09); 2], 0.0, glow),
		],
	)
}

/// A whirlpool glow on a point.
pub fn vortex(prefix: &str, name: &'static str, t: WaveTint, size: f32) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let glow = k("glow", 0.8);
	leak(
		name,
		vec![
			part(When::Live, Kind::Sprite { fps: k("vortex_fps", 20.0) }, Class::Sprite, cell(VORTEX, 4), [rgba(t.glow, 1.2, k("vortex_a", 0.8)); 2], [k("vortex", size); 2], 0.0, glow),
			part(When::Live, Kind::Sprite { fps: 0.0 }, Class::Sprite, cell(SOFT, 1), [rgba(t.core, 1.0, 0.6); 2], [k("core", size * 0.35); 2], 0.0, glow),
			light(prefix, When::Live, t, 3.0, 0.5, 0.0),
		],
	)
}

/// A twinkle burst at each new id.
pub fn sparkle(prefix: &str, name: &'static str, t: WaveTint) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let glow = k("glow", 0.9);
	let f = k("flash", 0.7);
	leak(
		name,
		vec![
			part(When::Birth, Kind::Flash, Class::Flash, cell(SPARKLE, 4), [rgba(t.core, 1.6, 1.0), rgba(t.glow, 1.0, 0.0)], [f, f * 0.5], k("flash_life", 0.22), glow),
			part(
				When::Birth,
				Kind::Burst { count: k("n", 6.0).max(0.0) as u16, speed: [k("v0", 0.6), k("v1", 2.2)], cone: std::f32::consts::PI, gravity: k("g", -0.4), drag: k("drag", 2.5), stretch: 0.0, floor: -1.0 },
				Class::Spark,
				cell(SPARKLE, 4),
				[rgba(t.spark, 1.6, 1.0), rgba(t.spark, 1.0, 0.0)],
				[k("star", 0.22), 0.05],
				k("life", 0.55),
				glow,
			),
			light(prefix, When::Birth, t, 2.5, 0.6, 0.15),
		],
	)
}

/// A glow on a point while it lives.
pub fn glow(prefix: &str, name: &'static str, t: WaveTint, size: f32) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let g = k("glow", 0.9);
	leak(
		name,
		vec![
			part(When::Live, Kind::Sprite { fps: 0.0 }, Class::Sprite, cell(SOFT, 1), [rgba(t.glow, 1.2, k("halo_a", 0.7)); 2], [k("halo", size); 2], 0.0, g),
			part(When::Live, Kind::Flash, Class::Flash, cell(BURST, 1), [rgba(t.core, 1.3, 0.9); 2], [k("star", size * 0.45); 2], 0.0, g),
			light(prefix, When::Live, t, 3.0, 0.7, 0.0),
		],
	)
}

/// A hit: on each new id and where the source dies.
pub fn impact(prefix: &str, name: &'static str, t: WaveTint) -> &'static Look {
	let t = tuned(prefix, t);
	let k = |n: &str, d: f32| knob(prefix, n, d);
	let g = k("glow", 0.9);
	let f = k("flash", 1.1);
	let mut v = Vec::new();
	for when in [When::Birth, When::Death] {
		v.push(part(when, Kind::Flash, Class::Flash, cell(BURST, 1), [rgba(t.core, 1.6, 1.0), rgba(t.glow, 1.0, 0.0)], [f * 0.5, f], k("flash_life", 0.12), g));
		v.push(part(
			when,
			Kind::Burst { count: k("spark_n", 10.0).max(0.0) as u16, speed: [k("spark_v0", 2.5), k("spark_v1", 8.0)], cone: k("spark_cone", 1.2), gravity: 9.8, drag: 2.0, stretch: k("stretch", 0.035), floor: 1.5 },
			Class::Spark,
			cell(SOFT, 1),
			[rgba(t.spark, 1.8, 1.0), rgba([t.spark[0], t.spark[1] * 0.6, t.spark[2] * 0.4], 1.0, 0.0)],
			[0.07, 0.03],
			k("spark_life", 0.4),
			g,
		));
		v.push(light(prefix, when, t, 3.5, 1.0, 0.14));
	}
	// The expanding ring (the "energy" layer's ring cell) only where the swing ends.
	let ring = Cell { layer: atlas::layer("energy"), first: super::look_energy::E_RING, frames: 1, grid: 4 };
	v.push(part(When::Death, Kind::Sprite { fps: 0.0 }, Class::Flash, ring, [rgba(t.glow, 1.4, 0.9), rgba(t.glow, 0.8, 0.0)], [0.2, k("ring", 1.6)], k("ring_life", 0.22), g));
	leak(name, v)
}

fn len(v: [f32; 3]) -> f32 {
	(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
	[a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// A closed loop of `n` spans (`n + 1` points, the last = the first) round `centre` at right angles to `axis`, radius `radius`
/// times (1 + `wobble` x a two-wave ripple turned by `phase` rad): a shock ring that shimmers when the pack turns the phase each field.
pub fn ring_loop(centre: [f32; 3], axis: [f32; 3], radius: f32, n: u32, wobble: f32, phase: f32) -> Vec<[f32; 3]> {
	let n = n.max(3);
	let l = len(axis);
	let d = if l > 1e-6 { axis.map(|x| x / l) } else { [0.0, 0.0, 1.0] };
	let up = if d[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
	let s1 = cross(d, up);
	let l1 = len(s1).max(1e-6);
	let s1 = s1.map(|x| x / l1);
	let s2 = cross(d, s1);
	(0..=n)
		.map(|i| {
			let a = (i % n) as f32 / n as f32 * std::f32::consts::TAU;
			let r = radius * (1.0 + wobble * (0.6 * (3.0 * a + phase).sin() + 0.4 * (5.0 * a - 1.7 * phase).sin()));
			std::array::from_fn(|k| centre[k] + (s1[k] * a.cos() + s2[k] * a.sin()) * r)
		})
		.collect()
}

/// A polyline made smooth: each span split into `per` spans along a Catmull-Rom curve through the points (the ends kept).
pub fn smooth(path: &[[f32; 3]], per: u32) -> Vec<[f32; 3]> {
	let per = per.max(1);
	if path.len() < 3 || per == 1 {
		return path.to_vec();
	}
	let n = path.len();
	let at = |i: isize| path[i.clamp(0, n as isize - 1) as usize];
	let mut out = Vec::with_capacity((n - 1) * per as usize + 1);
	for i in 0..n - 1 {
		let (p0, p1, p2, p3) = (at(i as isize - 1), at(i as isize), at(i as isize + 1), at(i as isize + 2));
		for s in 0..per {
			let t = s as f32 / per as f32;
			let (t2, t3) = (t * t, t * t * t);
			out.push(std::array::from_fn(|k| {
				0.5 * (2.0 * p1[k] + (p2[k] - p0[k]) * t + (2.0 * p0[k] - 5.0 * p1[k] + 4.0 * p2[k] - p3[k]) * t2 + (3.0 * p1[k] - p0[k] - 3.0 * p2[k] + p3[k]) * t3)
			}));
		}
	}
	out.push(path[n - 1]);
	out
}

/// The spans (from, to) of a polyline.
pub fn spans(path: &[[f32; 3]]) -> impl Iterator<Item = ([f32; 3], [f32; 3])> + '_ {
	path.windows(2).map(|w| (w[0], w[1]))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
		std::array::from_fn(|k| a[k] - b[k])
	}

	const T: WaveTint = WaveTint { core: [1.0; 3], glow: [0.6, 0.6, 1.0], spark: [0.8, 0.8, 1.0] };

	#[test]
	fn the_waves_layer_unpacks_and_every_cell_has_art() {
		let size = (atlas::LAYER * atlas::LAYER * 4) as usize;
		let a = atlas::ATLASES.iter().find(|a| a.name == "waves").expect("waves layer");
		let raw = crate::texpack::inflate::zlib(a.data, size).expect("unpacks");
		assert_eq!(raw.len(), size);
		assert!(atlas::layer("waves") > 0);
		let c = atlas::LAYER / atlas::GRID;
		let alpha_at = |cell: u16, x: u32, y: u32| {
			let (cx, cy) = ((cell as u32 % atlas::GRID) * c, (cell as u32 / atlas::GRID) * c);
			raw[(((cy + y) * atlas::LAYER + cx + x) * 4 + 3) as usize] as u32
		};
		for cell in 0..16 {
			let sum: u32 = (0..c).flat_map(|y| (0..c).map(move |x| (x, y))).map(|(x, y)| alpha_at(cell, x, y)).sum();
			assert!(sum > 1000, "cell {cell} has art");
		}
		// round cells have empty corners, band cells empty top and bottom rows (no hard card edges)
		for cell in [SPARKLE, VORTEX, SPECK, BURST, SOFT] {
			assert_eq!(alpha_at(cell, 0, 0), 0, "cell {cell} corner");
		}
		for cell in [BAND_CORE, BAND_GLOW, SWIRL, HELIX, SWOOSH] {
			assert!((0..c).all(|x| alpha_at(cell, x, 0) == 0 && alpha_at(cell, x, c - 1) == 0), "cell {cell} edge rows");
		}
	}

	#[test]
	fn ring_loop_closes_at_the_radius_and_square_to_the_axis() {
		let p = ring_loop([1.0, 2.0, 3.0], [0.0, 0.0, 2.0], 2.0, 12, 0.0, 0.0);
		assert_eq!(p.len(), 13);
		assert_eq!(p[0], p[12]);
		assert!(p.iter().all(|q| (len(sub(*q, [1.0, 2.0, 3.0])) - 2.0).abs() < 1e-4 && (q[2] - 3.0).abs() < 1e-5));
		let w = ring_loop([0.0; 3], [1.0, 0.0, 0.0], 1.0, 16, 0.1, 0.5);
		assert!(w.iter().any(|q| (len(*q) - 1.0).abs() > 0.02), "the wobble moves the radius");
		assert!(w.iter().all(|q| q[0].abs() < 1e-5 && len(*q) < 1.11));
	}

	#[test]
	fn smooth_keeps_the_points_and_ends() {
		let p = [[0.0, 0.0, 0.0], [1.0, 1.0, 0.0], [2.0, 0.0, 0.0], [3.0, 1.0, 0.0]];
		let s = smooth(&p, 3);
		assert_eq!(s.len(), 10);
		for (i, q) in p.iter().enumerate() {
			assert!(len(sub(s[3 * i], *q)) < 1e-5, "point {i} kept");
		}
		assert_eq!(smooth(&p[..2], 3), p[..2].to_vec());
		assert_eq!(spans(&s).count(), 9);
	}

	#[test]
	fn looks_are_tinted_additive_on_the_waves_layer() {
		let looks = [
			ring("t_wring", "r", T, [0.5, 0.1]),
			swirl("t_wsw", "s", T, 0.1),
			helix("t_whx", "h", T, 0.2),
			swoosh("t_wsh", "w", T, 0.3),
			mote("t_wmo", "m", T),
			vortex("t_wvx", "v", T, 0.8),
			sparkle("t_wsp", "p", T),
			glow("t_wgl", "g", T, 0.6),
			impact("t_wim", "i", T),
		];
		for l in looks {
			assert!(l.parts.iter().all(|p| p.additive && p.tinted), "{}", l.name);
			assert!(l.parts.iter().any(|p| p.cell.layer == atlas::layer("waves")), "{}", l.name);
		}
		let r = ring("t_wring2", "r", T, [0.5, 0.1]);
		assert!(r.parts.iter().all(|p| p.when == When::Live && matches!(p.kind, Kind::Beam { .. })));
		let i = impact("t_wim2", "i", T);
		assert!(i.parts.iter().any(|p| p.when == When::Death && matches!(p.kind, Kind::Burst { .. })));
		assert!(i.parts.iter().any(|p| p.when == When::Birth && matches!(p.kind, Kind::Burst { .. })));
	}
}
