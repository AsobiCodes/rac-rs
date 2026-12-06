//! [PC] Snow & sand: the footprint field. A ring-addressed square of `n` x `n` texels of `CELL` metres over the world: the world cell
//! (gx, gy) lives at texel (gx mod n, gy mod n) and the texel keeps its world cell as a tag, so a print stays until a print of another
//! world cell that maps to the same texel replaces it, and the shader never shows a print at the wrong place. A texel = (height, stamp
//! time, gx, gy): height < 0 pressed (-1 = a full print), > 0 the rim pushed up. The recovery is analytic (`recover`, the same formula in
//! ground.wgsl): snow stays crisp, then refills over about a minute; sand slides back within about 12 s. Only the stamped rectangle is
//! uploaded (`take_dirty`, `regions`).
use crate::ground_rows::GroundKind;

/// Metres per texel: a lombax boot is about 10 texels long.
pub const CELL: f32 = 0.02;

/// The texel side at a quality level (1 Low, 2 Medium, 3 High).
pub fn side(level: u8) -> usize {
	match level {
		0 | 1 => 512,
		2 => 768,
		_ => 1024,
	}
}

/// The share of a print still there `age` seconds after it was made (1 = fresh, 0 = gone). ground.wgsl `recover` is the same.
pub fn recover(kind: GroundKind, age: f32) -> f32 {
	let (hold, gone) = match kind {
		GroundKind::Snow => (20.0, 60.0),
		GroundKind::Sand | GroundKind::Dirt => (1.5, 12.0),
	};
	1.0 - smoothstep(hold, gone, age)
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
	let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
	t * t * (3.0 - 2.0 * t)
}

/// The longest a print of `kind` can be seen (s).
pub fn lifetime(kind: GroundKind) -> f32 {
	match kind {
		GroundKind::Snow => 60.0,
		GroundKind::Sand | GroundKind::Dirt => 12.0,
	}
}

/// One footprint: centre (world xy), heading (radians, the walking direction), kind, strength (1 = a step, more = a landing), which
/// foot (the shape is a left or right boot).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Print {
	pub at: [f32; 2],
	pub heading: f32,
	pub kind: GroundKind,
	pub strength: f32,
	pub left: bool,
}

/// The shape of a print: (reach from its centre, edge softness, rim width, rim height).
fn shape(kind: GroundKind) -> (f32, f32, f32, f32) {
	match kind {
		GroundKind::Snow => (0.19, 0.030, 0.040, 0.30),
		GroundKind::Sand | GroundKind::Dirt => (0.19, 0.045, 0.055, 0.16),
	}
}

/// Distance (m, negative inside) from local point (u along the heading, v across, left foot positive) to a boot sole: a ball ellipse
/// and a smaller heel ellipse joined by a narrow arch; the ball sits a little toward the inner side.
fn sole(u: f32, v: f32) -> f32 {
	let ell = |cu: f32, cv: f32, a: f32, b: f32| (((u - cu) / a).hypot((v - cv) / b) - 1.0) * a.min(b);
	let ball = ell(0.050, -0.010, 0.095, 0.062);
	let heel = ell(-0.100, 0.006, 0.055, 0.042);
	let arch = ell(-0.025, 0.0, 0.065, 0.032);
	let smin = |x: f32, y: f32, k: f32| {
		let h = (0.5 + 0.5 * (y - x) / k).clamp(0.0, 1.0);
		y + (x - y) * h - k * h * (1.0 - h)
	};
	smin(smin(heel, arch, 0.03), ball, 0.03)
}

/// The height a print leaves at local point (u along the heading, v across): -1 inside, a low rim just outside, 0 far away.
pub fn profile(kind: GroundKind, u: f32, v: f32, strength: f32, left: bool) -> f32 {
	let (_, soft, rim_w, rim_h) = shape(kind);
	let d = sole(u, if left { v } else { -v });
	let s = strength.clamp(0.0, 2.0);
	if d < 0.0 {
		-smoothstep(0.0, soft, -d) * s.min(1.5)
	} else if d < rim_w {
		let x = d / rim_w;
		rim_h * s.min(1.2) * (std::f32::consts::PI * x).sin() * (1.0 - x)
	} else {
		0.0
	}
}

/// The field (CPU copy of the GPU texture).
pub struct Field {
	pub n: usize,
	texels: Vec<[f32; 4]>,
	/// The world-cell rectangle stamped since the last upload: (x0, y0, x1, y1) inclusive.
	dirty: Option<[i32; 4]>,
}

/// A tag no world cell has (fresh texels).
const NO_TAG: f32 = -1.0e9;

impl Field {
	pub fn new(n: usize) -> Field {
		Field { n, texels: vec![[0.0, -1.0e9, NO_TAG, NO_TAG]; n * n], dirty: None }
	}

	/// The texel index of world cell (gx, gy).
	pub fn index(&self, gx: i32, gy: i32) -> usize {
		let n = self.n as i32;
		(gy.rem_euclid(n) * n + gx.rem_euclid(n)) as usize
	}

	/// The height of world cell (gx, gy) at time `now` (0 when the texel holds another cell).
	pub fn value(&self, gx: i32, gy: i32, kind: GroundKind, now: f32) -> f32 {
		let t = self.texels[self.index(gx, gy)];
		if t[2] != gx as f32 || t[3] != gy as f32 {
			return 0.0;
		}
		t[0] * recover(kind, now - t[1])
	}

	/// The raw texel of world cell (gx, gy) (tests, upload).
	pub fn texel(&self, gx: i32, gy: i32) -> [f32; 4] {
		self.texels[self.index(gx, gy)]
	}

	/// Presses print `p` into the field at time `now`: deeper presses win over what is left of older ones, a rim never fills a print.
	pub fn stamp(&mut self, p: &Print, now: f32) {
		let (hl, _, rim_w, _) = shape(p.kind);
		let reach = hl + rim_w + CELL;
		let (s, c) = p.heading.sin_cos();
		let (x0, y0) = (((p.at[0] - reach) / CELL).floor() as i32, ((p.at[1] - reach) / CELL).floor() as i32);
		let (x1, y1) = (((p.at[0] + reach) / CELL).ceil() as i32, ((p.at[1] + reach) / CELL).ceil() as i32);
		let mut touched = false;
		for gy in y0..=y1 {
			for gx in x0..=x1 {
				let (wx, wy) = ((gx as f32 + 0.5) * CELL - p.at[0], (gy as f32 + 0.5) * CELL - p.at[1]);
				let (u, v) = (wx * c + wy * s, -wx * s + wy * c);
				let new = profile(p.kind, u, v, p.strength, p.left);
				if new == 0.0 {
					continue;
				}
				let cur = self.value(gx, gy, p.kind, now);
				let out = if new < 0.0 { cur.min(new) } else if cur < 0.0 { cur } else { cur.max(new) };
				let i = self.index(gx, gy);
				self.texels[i] = [out, now, gx as f32, gy as f32];
				touched = true;
			}
		}
		if touched {
			let r = [x0, y0, x1, y1];
			self.dirty = Some(match self.dirty {
				Some(d) => [d[0].min(r[0]), d[1].min(r[1]), d[2].max(r[2]), d[3].max(r[3])],
				None => r,
			});
		}
	}

	/// The stamped world-cell rectangle since the last call (None = nothing to upload). A rectangle wider than the field is cut to it.
	pub fn take_dirty(&mut self) -> Option<[i32; 4]> {
		let n = self.n as i32;
		self.dirty.take().map(|d| [d[0], d[1], d[2].min(d[0] + n - 1), d[3].min(d[1] + n - 1)])
	}

	/// Forget every print (a new level).
	pub fn clear(&mut self) {
		self.texels.iter_mut().for_each(|t| *t = [0.0, -1.0e9, NO_TAG, NO_TAG]);
		self.dirty = Some([0, 0, self.n as i32 - 1, self.n as i32 - 1]);
	}

	/// The texture regions of world-cell rectangle `r` (at most 4 after the ring wrap): (texel x, texel y, width, height, world x0, y0).
	pub fn regions(&self, r: [i32; 4]) -> Vec<[i32; 6]> {
		let n = self.n as i32;
		let split = |a: i32, b: i32| -> Vec<(i32, i32, i32)> {
			let s = a.rem_euclid(n);
			let len = b - a + 1;
			if s + len <= n {
				vec![(s, len, a)]
			} else {
				vec![(s, n - s, a), (0, len - (n - s), a + (n - s))]
			}
		};
		let mut out = Vec::new();
		for (ty, h, wy) in split(r[1], r[3]) {
			for &(tx, w, wx) in &split(r[0], r[2]) {
				out.push([tx, ty, w, h, wx, wy]);
			}
		}
		out
	}

	/// The texels of region `g` (from `regions`), row by row (the bytes `write_texture` takes).
	pub fn region_data(&self, g: [i32; 6]) -> Vec<[f32; 4]> {
		let mut v = Vec::with_capacity((g[2] * g[3]) as usize);
		for y in 0..g[3] {
			let row = ((g[1] + y) * self.n as i32 + g[0]) as usize;
			v.extend_from_slice(&self.texels[row..row + g[2] as usize]);
		}
		v
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn cell(x: f32) -> i32 {
		(x / CELL).floor() as i32
	}

	#[test]
	fn a_print_presses_its_middle_and_raises_a_rim() {
		let mut f = Field::new(256);
		f.stamp(&Print { at: [1.0, 2.0], heading: 0.0, kind: GroundKind::Snow, strength: 1.0, left: true }, 5.0);
		assert!(f.value(cell(1.0), cell(2.0), GroundKind::Snow, 5.0) < -0.9, "the middle is pressed");
		// Across the heading at the ball, just past the sole's edge (v = 0.052): the rim.
		let rim = f.value(cell(1.05), cell(2.0 + 0.072), GroundKind::Snow, 5.0);
		assert!(rim > 0.05, "a rim: {rim}");
		assert_eq!(f.value(cell(1.0), cell(2.5), GroundKind::Snow, 5.0), 0.0, "far away nothing");
		// The print is longer along its heading than across.
		assert!(f.value(cell(1.10), cell(2.0), GroundKind::Snow, 5.0) < -0.5);
		assert!(f.value(cell(1.05), cell(2.12), GroundKind::Snow, 5.0) >= 0.0);
	}

	#[test]
	fn the_heading_turns_the_print() {
		let mut f = Field::new(256);
		f.stamp(&Print { at: [0.0, 0.0], heading: std::f32::consts::FRAC_PI_2, kind: GroundKind::Snow, strength: 1.0, left: true }, 0.0);
		assert!(f.value(cell(0.0), cell(0.10), GroundKind::Snow, 0.0) < -0.5, "along +y now");
		assert!(f.value(cell(0.12), cell(0.05), GroundKind::Snow, 0.0) >= 0.0);
	}

	#[test]
	fn snow_holds_long_sand_slides_back_fast() {
		assert_eq!(recover(GroundKind::Snow, 0.0), 1.0);
		assert_eq!(recover(GroundKind::Snow, 15.0), 1.0, "snow is crisp for a while");
		assert!(recover(GroundKind::Snow, 40.0) > 0.2 && recover(GroundKind::Snow, 40.0) < 0.8);
		assert_eq!(recover(GroundKind::Snow, 61.0), 0.0);
		assert!(recover(GroundKind::Sand, 6.0) < 0.7);
		assert_eq!(recover(GroundKind::Sand, 12.5), 0.0);
		let mut f = Field::new(128);
		f.stamp(&Print { at: [0.5, 0.5], heading: 0.0, kind: GroundKind::Sand, strength: 1.0, left: true }, 0.0);
		assert!(f.value(cell(0.5), cell(0.5), GroundKind::Sand, 0.0) < -0.5);
		assert_eq!(f.value(cell(0.5), cell(0.5), GroundKind::Sand, 13.0), 0.0, "sand is smooth again");
	}

	#[test]
	fn sand_edges_are_softer_than_snow() {
		// Just inside the sole's edge: snow is already full depth, sand still on its way down.
		let (u, v) = (0.05, 0.042);
		assert!(profile(GroundKind::Snow, u, v, 1.0, true) < profile(GroundKind::Sand, u, v, 1.0, true));
		assert!(shape(GroundKind::Snow).3 > shape(GroundKind::Sand).3, "snow rims are higher");
	}

	#[test]
	fn a_deeper_press_wins_and_a_rim_never_fills_a_print() {
		let mut f = Field::new(256);
		let p = Print { at: [0.0, 0.0], heading: 0.0, kind: GroundKind::Snow, strength: 1.0, left: true };
		f.stamp(&p, 0.0);
		let mid = f.value(0, 0, GroundKind::Snow, 0.0);
		// A second print placed so that its rim lands on the first print's middle cell.
		let y2 = (0..80).map(|k| k as f32 * 0.005).find(|y| profile(GroundKind::Snow, 0.01, 0.01 - y, 1.0, true) > 0.05).expect("a rim position");
		f.stamp(&Print { at: [0.0, y2], ..p }, 1.0);
		assert!(f.value(0, 0, GroundKind::Snow, 1.0) <= mid + 1e-6, "the rim did not fill the print");
		f.stamp(&Print { strength: 1.5, ..p }, 2.0);
		assert!(f.value(0, 0, GroundKind::Snow, 2.0) < mid, "a landing presses deeper");
	}

	#[test]
	fn the_ring_tags_cells_so_a_far_print_does_not_show_here() {
		let mut f = Field::new(64);
		f.stamp(&Print { at: [0.3, 0.3], heading: 0.0, kind: GroundKind::Snow, strength: 1.0, left: true }, 0.0);
		let (gx, gy) = (cell(0.3), cell(0.3));
		assert!(f.value(gx, gy, GroundKind::Snow, 0.0) < 0.0);
		assert_eq!(f.index(gx, gy), f.index(gx + 64, gy - 128), "the same texel");
		assert_eq!(f.value(gx + 64, gy - 128, GroundKind::Snow, 0.0), 0.0, "but another world cell: nothing there");
		// A print there replaces the old one in the texel.
		f.stamp(&Print { at: [0.3 + 64.0 * CELL, 0.3 - 128.0 * CELL], heading: 0.0, kind: GroundKind::Snow, strength: 1.0, left: true }, 1.0);
		assert_eq!(f.value(gx, gy, GroundKind::Snow, 1.0), 0.0);
	}

	#[test]
	fn only_the_stamped_rectangle_is_uploaded_split_at_the_wrap() {
		let mut f = Field::new(64);
		assert_eq!(f.take_dirty(), None);
		f.stamp(&Print { at: [62.5 * CELL, 30.0 * CELL], heading: 0.0, kind: GroundKind::Snow, strength: 1.0, left: true }, 0.0);
		let r = f.take_dirty().expect("stamped");
		assert_eq!(f.take_dirty(), None, "taken");
		assert!(r[2] - r[0] < 30 && r[3] - r[1] < 30, "a small rectangle: {r:?}");
		let g = f.regions(r);
		assert_eq!(g.len(), 2, "it crosses x = 64: two regions {g:?}");
		let texels: i32 = g.iter().map(|g| g[2] * g[3]).sum();
		assert_eq!(texels, (r[2] - r[0] + 1) * (r[3] - r[1] + 1));
		for gg in &g {
			assert!(gg[0] >= 0 && gg[0] + gg[2] <= 64 && gg[1] >= 0 && gg[1] + gg[3] <= 64);
			let d = f.region_data(*gg);
			assert_eq!(d.len(), (gg[2] * gg[3]) as usize);
			// The data of each region is the texel of its world cells.
			assert_eq!(d[0], f.texel(gg[4], gg[5]));
		}
		assert_eq!(f.regions([-3, -3, 2, 2]).len(), 4, "both wraps: four regions");
	}
}

#[cfg(test)]
mod foot_tests {
	use super::*;

	#[test]
	fn left_and_right_boots_are_mirrors_and_have_a_ball_and_a_heel() {
		for k in 0..40 {
			let (u, v) = (-0.2 + 0.01 * k as f32, 0.03);
			let (l, r) = (profile(GroundKind::Snow, u, v, 1.0, true), profile(GroundKind::Sand, u, v, 1.0, false));
			assert_eq!(profile(GroundKind::Snow, u, -v, 1.0, false), l);
			let _ = r;
		}
		// Ball, heel and the arch between them are pressed, past the toes and heel nothing.
		assert!(profile(GroundKind::Snow, 0.05, 0.0, 1.0, true) < -0.9);
		assert!(profile(GroundKind::Snow, -0.10, 0.0, 1.0, true) < -0.5);
		assert!(profile(GroundKind::Snow, 0.30, 0.0, 1.0, true) == 0.0 && profile(GroundKind::Snow, -0.30, 0.0, 1.0, true) == 0.0);
		// The boot is about 0.3 m long and 0.13 m wide.
		let len = (-30..30).filter(|k| profile(GroundKind::Snow, *k as f32 * 0.01, 0.0, 1.0, true) < -0.3).count();
		assert!((25..=33).contains(&len), "length {len} cm");
	}
}
