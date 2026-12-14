//! [PC] Snow & sand craters (build 88, b88\D\DESIGN.md section 4) of both games. The SHAPE itself is rac-formats `crater_shape.rs`
//! (2026-12-04, the user's "the craters on sand look bad ... It just creates a ring and that's it. They need to be deeper and less
//! symmetrical", then "it's shallow as hell": an uneven, lopsided rounded cone up to 1 m deep with walls up to 45 degrees and a lumpy
//! rim that rises out of the wall; was a round dimple -D (1 - s^2)^2 at most 0.4 m deep with a thin ring 1 <= s < 1.3). The visual sand bowl (viewer\groundfx\crater_mesh.rs, the terrain
//! discard) and the crater collision (formats `coll_dent` through the rac1 / rac2 `crater_coll.rs`) all read THAT code, so what
//! Ratchet sees is what he stands on. This module sizes craters (`CraterKind`, `limits`), sums lists (`dz`, `slope`) and decides
//! which crater the picture can show (`fit`, `accept`). Game-neutral: the packs say where and which kind; nothing here reads game RAM.

use rac_formats::crater_shape;
/// The profile's constants (crater_shape.rs): the deepest bowl `MAX_DEPTH`, D <= `SLOPE_K` R (walls at most 45 degrees, walkable to
/// 50), the rim from `RIM_IN` R to `RIM_OUT` R, at most `RIM_H` m and `RIM_K` R high.
pub use rac_formats::crater_shape::{MAX_DEPTH, RIM_H, RIM_IN, RIM_K, RIM_OUT, SLOPE_K};
/// The crater mesh darkens with the depth (layer.wgsl `fs_crater`): fully (30 % at Snow & sand High) from this depth (m) down.
pub const SHADE_DEPTH: f32 = 0.6;
/// Under this radius (m) no crater is made (a scratch; the source makes a stamp only).
pub const MIN_RADIUS: f32 = 0.25;
/// [b103] R55: the deepest ONE blast digs (m; the build 102 `MAX_DEPTH`). Later blasts in the same crater dig on to `MAX_DEPTH`
/// (engine ground_src.rs `dig`).
pub const BLAST_DEPTH: f32 = 1.0;
/// The most craters the renderer takes per frame (the shaders' list).
pub const MAX_VISUAL: usize = 32;
/// GPU rows of the crater list (viewer\groundfx\crater_mesh.rs `rows`): row 0 = (count, MAX_DEPTH, 0, 0), then per crater (x, y, z,
/// R) and (D, hole radius, gx, gy).
pub const GPU_ROWS: usize = 1 + 2 * MAX_VISUAL;

/// What made the crater: the size class of the blast (DESIGN.md section 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CraterKind {
	/// Rockets, minirockets: R 0.8 m, D 0.416 m (was 0.22 until 2026-12-04).
	Small,
	/// Bombs, mines, Gravity Bomb: R 1.2 m, D 0.624 m (was 0.32).
	Medium,
	/// R.Y.N.O., Mini-Nuke, Tetrabomb: R 1.6 m, D 0.832 m (was 0.40).
	Big,
}

impl CraterKind {
	/// (R, D) at 100 %: each as deep as the slope limit lets it (D = SLOPE_K R).
	pub fn base(self) -> (f32, f32) {
		match self {
			CraterKind::Small => (0.8, 0.416),
			CraterKind::Medium => (1.2, 0.624),
			CraterKind::Big => (1.6, 0.832),
		}
	}
}

/// One bowl: centre on the original ground (world metres, z up), radius R, depth D (both after `limits`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crater {
	pub at: [f32; 3],
	pub r: f32,
	pub d: f32,
}

/// The limits of DESIGN.md section 4: D <= MAX_DEPTH, D <= SLOPE_K R. None when R is under `MIN_RADIUS` (or not a number).
pub fn limits(r: f32, d: f32) -> Option<(f32, f32)> {
	if !(r >= MIN_RADIUS) || !r.is_finite() || !d.is_finite() {
		return None;
	}
	Some((r, d.clamp(0.0, MAX_DEPTH.min(SLOPE_K * r))))
}

/// The rim's crest height of a crater of radius `r` (crater_shape.rs; the crest varies around the crater below it).
pub fn rim_height(r: f32) -> f32 {
	crater_shape::rim_height(r)
}

impl Crater {
	/// A crater of `kind` at `at`, sized by the player's `cratersize` (percent, clamped 50..200), limited.
	pub fn new(kind: CraterKind, at: [f32; 3], size_pct: f32) -> Option<Crater> {
		let k = size_pct.clamp(50.0, 200.0) / 100.0;
		let (r, d) = kind.base();
		Crater::sized(at, r * k, (d * k).min(BLAST_DEPTH))
	}

	/// A crater of radius `r` and depth `d` at `at` (limited; None under `MIN_RADIUS`).
	pub fn sized(at: [f32; 3], r: f32, d: f32) -> Option<Crater> {
		let (r, d) = limits(r, d)?;
		Some(Crater { at, r, d })
	}

	/// The bowl alone at world (x, y): <= 0, 0 outside the bowl's (uneven) edge.
	pub fn bowl(&self, x: f32, y: f32) -> f32 {
		crater_shape::parts(self.at[0], self.at[1], self.r, self.d, x, y).0
	}

	/// The rim alone at world (x, y): >= 0, only between RIM_IN and RIM_OUT of the edge.
	pub fn rim(&self, x: f32, y: f32) -> f32 {
		crater_shape::parts(self.at[0], self.at[1], self.r, self.d, x, y).1
	}

	/// The height change of this crater alone (the list `dz` of this one crater).
	pub fn dz(&self, x: f32, y: f32) -> f32 {
		dz(std::slice::from_ref(self), x, y)
	}

	/// The square (x0, y0, x1, y1) outside which the crater changes nothing.
	pub fn reach(&self) -> [f32; 4] {
		let e = self.r * RIM_OUT;
		[self.at[0] - e, self.at[1] - e, self.at[0] + e, self.at[1] + e]
	}
}

/// The height change at world (x, y) under all of `list`: the deepest bowl (not below -MAX_DEPTH), plus the highest rim faded out
/// where a bowl is deeper than `RIM_H` (so one bowl eats another's rim, and the sum stays continuous). crater_shape.rs `dz`, the
/// collision's own function.
pub fn dz(list: &[Crater], x: f32, y: f32) -> f32 {
	crater_shape::dz(list.iter().map(|c| (c.at[0], c.at[1], c.r, c.d)), x, y)
}

/// The slope (dz/dx, dz/dy) of `dz` at (x, y) by central differences of `h` metres (the tilted normal of the collision and mesh).
pub fn slope(list: &[Crater], x: f32, y: f32, h: f32) -> [f32; 2] {
	[(dz(list, x + h, y) - dz(list, x - h, y)) / (2.0 * h), (dz(list, x, y + h) - dz(list, x, y - h)) / (2.0 * h)]
}

// ---- [b90] K1 (review 89 A-M1): which crater the picture can show, decided ONCE. The source (ground_src.rs `field`) makes a sand
// crater only through `accept`, so the collision stage (`take_new`) dents only craters the crater mesh (viewer\groundfx\crater_mesh.rs,
// which runs the same `fit` over the same listed ground) draws with the terrain cut over their whole radius.

/// The terrain hole's height band around the crater's ground plane (m): viewer.rs `crater_hole` (the WGSL literal there).
pub const BAND: f32 = 0.15;
/// A coverage sample counts as sand when its height is within this part of `BAND` of the plane.
const BAND_USE: f32 = 0.8;
/// Ring spacing of the ground samples (m); also the step of the first plane's slope.
const STEP: f32 = 0.1;
/// How far (m) a crater's centre may lie from the listed sand under it (the source puts it on the ground; a stale list may not).
const NEAR_Z: f32 = 0.5;
/// Under this part of R the hole would show the bowl's floor only: no crater.
pub const MIN_HOLE: f32 = 0.5;
/// The listed-ground probe's reach above the probe point (viewer\groundfx\surface.rs `Surface::under`: the highest listed triangle
/// at most 0.6 m above p.z and at most 1.5 m below it; crater_mesh.rs tests pin it).
pub const UNDER_UP: f32 = 0.6;
/// [b91] K m1: the probe's reach below the probe point (`Surface::under`'s 1.5 m; crater_mesh.rs tests pin it).
pub const UNDER_DOWN: f32 = 1.5;
/// Tries of `accept` (each shrinks the crater to the hole the last fit found).
const ACCEPT_TRIES: usize = 4;

/// The listed ground under a point with `Surface::under` semantics: (kind, height). ground_src.rs gets it from the pack
/// (`Gpu::ground_under`), the crater worker from its copy of the surface's listed ground ([b91] K m2: all of it, the same order).
pub type Under<'a> = &'a dyn Fn([f32; 3]) -> Option<(crate::ground_rows::GroundKind, f32)>;

/// The ground under one crater: the plane z + gx dx + gy dy through its centre, the radius the terrain is cut to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hole {
	pub z: f32,
	pub gx: f32,
	pub gy: f32,
	pub r: f32,
}

impl Hole {
	pub fn plane(&self, c: &Crater, x: f32, y: f32) -> f32 {
		self.z + self.gx * (x - c.at[0]) + self.gy * (y - c.at[1])
	}
}

/// [b103] R43 ("the snow craters should be more like sand ones. irregular and deeper"): the listed ground a crater may dig. Sand, and
/// snow (the ground under the knee-deep layer: the bowl wears the snow ground's own texture, the layer is cleared over the hole by
/// ground_src.rs). Was sand only: the crater sources, `accept`, the crater mesh's `plan` and its worker's surface all ask this.
/// [b103] R56: and dirt (`GroundKind::diggable`, the one list).
pub fn diggable(k: crate::ground_rows::GroundKind) -> bool {
	k.diggable()
}

/// The diggable ground's height at (x, y) within `tol` of `near`: the highest listed ground at most `tol` above `near` must be
/// `diggable` and at most `tol` below it (`tol` <= 1 m: the probe window is 2.1 m tall). (Named for sand, its first ground.)
fn sand_near(under: Under, x: f32, y: f32, near: f32, tol: f32) -> Option<f32> {
	match under([x, y, near + tol - UNDER_UP]) {
		Some((k, z)) if diggable(k) && z >= near - tol => Some(z),
		_ => None,
	}
}

/// The sample points of a crater's disc ring by ring: (s in m, points); ring 0 = the centre. [b91] K m1: the reference only (`fit`
/// takes the same rings through `ring_s` / `ring_pts`, the same floats).
#[cfg(test)]
fn rings(c: &Crater) -> Vec<(f32, Vec<[f32; 2]>)> {
	let k = (c.r / STEP).ceil().max(1.0) as u32;
	(0..=k)
		.map(|i| {
			let s = (i as f32 * STEP).min(c.r);
			let n = if i == 0 { 1 } else { ((std::f32::consts::TAU * s / STEP).ceil() as u32).max(8) };
			let pts = (0..n).map(|j| {
				let a = std::f32::consts::TAU * j as f32 / n as f32;
				[c.at[0] + s * a.cos(), c.at[1] + s * a.sin()]
			});
			(s, pts.collect())
		})
		.collect()
}

/// Solves the 3 x 3 system m x = v (None: singular).
fn solve3(m: [[f64; 3]; 3], v: [f64; 3]) -> Option<[f64; 3]> {
	let det = |m: &[[f64; 3]; 3]| m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
	let d = det(&m);
	if d.abs() < 1e-12 {
		return None;
	}
	let col = |k: usize| {
		let mut c = m;
		for r in 0..3 {
			c[r][k] = v[r];
		}
		det(&c) / d
	};
	Some([col(0), col(1), col(2)])
}

/// The radius of ring `i` of a crater of radius `r` (ring 0 = the centre, s = 0).
fn ring_s(i: u32, r: f32) -> f32 {
	(i as f32 * STEP).min(r)
}

/// The sample points of the ring of radius `s` around `at` (s = 0: the centre alone). The same floats as the reference `rings`.
fn ring_pts(at: [f32; 3], s: f32) -> Vec<[f32; 2]> {
	let n = if s == 0.0 { 1 } else { ((std::f32::consts::TAU * s / STEP).ceil() as u32).max(8) };
	(0..n)
		.map(|j| {
			let a = std::f32::consts::TAU * j as f32 / n as f32;
			[at[0] + s * a.cos(), at[1] + s * a.sin()]
		})
		.collect()
}

/// [b91] K m1 (review 90 A-m1): one ring point's first probe (the least-squares window's): the probe height and the answer.
#[derive(Clone, Copy)]
struct Seen {
	pz: f32,
	a: Option<(crate::ground_rows::GroundKind, f32)>,
}

/// [b91] K m1 (review 90 A-m1: `accept` ran up to 4 full fits per blast on the render thread, ~2 probes per sample each): the probes
/// of ONE crater centre, kept over `accept`'s tries. A shrunk crater's rings are the first rings of the larger one (the same s, so the
/// same points); each point keeps its first probe, and a later window of that point (the hole test, a try's least squares) is answered
/// from it when the `Surface::under` window rules allow (`sand`): the answers are exactly the ones a fresh probe would give, so `fit`
/// and `accept` return what the reference (`fit_reference`, `accept_reference`; tests compare them) returns, with about one probe per
/// sample per blast.
struct Probes<'a> {
	under: Under<'a>,
	at: [f32; 3],
	/// The centre's sand and the first plane (r 0); None = no sand at the centre (computed once, on the first `fit`).
	first: Option<Option<Hole>>,
	/// The rings asked for so far: (s, points, each point's first probe).
	rings: Vec<(f32, Vec<[f32; 2]>, Vec<Option<Seen>>)>,
	/// Probes that went to `under` (the RAC_SNOW_LOG line, tests).
	calls: u32,
}

impl<'a> Probes<'a> {
	fn new(under: Under<'a>, at: [f32; 3]) -> Probes<'a> {
		Probes { under, at, first: None, rings: Vec::new(), calls: 0 }
	}

	fn probe(&mut self, p: [f32; 3]) -> Option<(crate::ground_rows::GroundKind, f32)> {
		self.calls += 1;
		(self.under)(p)
	}

	/// The index of the ring of radius `s` (made on first use).
	fn ring(&mut self, s: f32) -> usize {
		if let Some(o) = self.rings.iter().position(|r| r.0.to_bits() == s.to_bits()) {
			return o;
		}
		let pts = ring_pts(self.at, s);
		let seen = vec![None; pts.len()];
		self.rings.push((s, pts, seen));
		self.rings.len() - 1
	}

	/// `sand_near` at point `j` of ring `o`. The probe window of `under` is [pz - UNDER_DOWN, pz + UNDER_UP] (the highest listed
	/// triangle in it). A window whose probe height is not above the kept one's (pz <= kept pz): when the kept answer lies in it, it is
	/// also the highest there (nothing above it up to the kept window's top); when the kept window was empty, anything in the new one
	/// lies under the kept window's bottom, so it fails `z >= near - tol` once that bottom is not above near - tol. The same f32
	/// expressions as `Surface::under` and `sand_near`, so the answer is bit for bit a fresh probe's; else a fresh probe.
	fn sand(&mut self, o: usize, j: usize, near: f32, tol: f32) -> Option<f32> {
		let [x, y] = self.rings[o].1[j];
		let pz = near + tol - UNDER_UP;
		let seen = self.rings[o].2[j];
		let a = match seen {
			None => {
				let a = self.probe([x, y, pz]);
				self.rings[o].2[j] = Some(Seen { pz, a });
				a
			}
			Some(s) if s.pz.to_bits() == pz.to_bits() => s.a,
			Some(s) if pz <= s.pz => match s.a {
				Some((k, z)) if z <= pz + UNDER_UP => Some((k, z)),
				None if near - tol >= s.pz - UNDER_DOWN => None,
				_ => self.probe([x, y, pz]),
			},
			Some(_) => self.probe([x, y, pz]),
		};
		match a {
			Some((k, z)) if diggable(k) && z >= near - tol => Some(z),
			_ => None,
		}
	}

	/// The centre's sand and the first plane: the centre's slope by differences over STEP (one side when the other has no sand; flat
	/// when neither has). The same probes as the reference.
	fn first(&mut self) -> Option<Hole> {
		if let Some(f) = self.first {
			return f;
		}
		let at = self.at;
		let mut sand = |x: f32, y: f32, near: f32| {
			self.calls += 1;
			sand_near(self.under, x, y, near, NEAR_Z)
		};
		let f = sand(at[0], at[1], at[2]).map(|z0| {
			let mut side = |dx: f32, dy: f32| sand(at[0] + dx, at[1] + dy, z0);
			let diff = |p: Option<f32>, m: Option<f32>| match (p, m) {
				(Some(p), Some(m)) => (p - m) / (2.0 * STEP),
				(Some(p), None) => (p - z0) / STEP,
				(None, Some(m)) => (z0 - m) / STEP,
				(None, None) => 0.0,
			};
			let (xp, xm) = (side(STEP, 0.0), side(-STEP, 0.0));
			let (yp, ym) = (side(0.0, STEP), side(0.0, -STEP));
			Hole { z: z0, gx: diff(xp, xm), gy: diff(yp, ym), r: 0.0 }
		});
		self.first = Some(f);
		f
	}

	/// `fit` of crater `c` (centred on `self.at`): the reference's steps and arithmetic in the same order, the probes through `sand`.
	fn fit(&mut self, c: &Crater) -> Option<Hole> {
		let first = self.first()?;
		let mut h = first;
		let k = (c.r / STEP).ceil().max(1.0) as u32;
		let idx: Vec<usize> = (0..=k).map(|i| self.ring(ring_s(i, c.r))).collect();
		// The plane by least squares over every sample with sand near the first plane (a dune's mean slope, not one triangle's).
		let (mut m, mut b) = ([[0.0f64; 3]; 3], [0.0f64; 3]);
		for &o in &idx {
			for j in 0..self.rings[o].1.len() {
				let p = self.rings[o].1[j];
				if let Some(z) = self.sand(o, j, first.plane(c, p[0], p[1]), 2.0 * BAND) {
					let row = [1.0, (p[0] - c.at[0]) as f64, (p[1] - c.at[1]) as f64];
					for r in 0..3 {
						for k in 0..3 {
							m[r][k] += row[r] * row[k];
						}
						b[r] += row[r] * z as f64;
					}
				}
			}
		}
		if let Some(x) = solve3(m, b) {
			let fitted = Hole { z: x[0] as f32, gx: x[1] as f32, gy: x[2] as f32, r: 0.0 };
			if fitted.z.is_finite() && fitted.gx.is_finite() && fitted.gy.is_finite() && (fitted.z - first.z).abs() < BAND {
				h = fitted;
			}
		}
		// The hole: out to the last ring whose every sample is sand within the band.
		'rings: for &o in &idx {
			for j in 0..self.rings[o].1.len() {
				let p = self.rings[o].1[j];
				if self.sand(o, j, h.plane(c, p[0], p[1]), BAND * BAND_USE).is_none() {
					break 'rings;
				}
			}
			h.r = self.rings[o].0;
		}
		if h.r >= c.r - 1e-4 {
			h.r = c.r;
		}
		(h.r >= MIN_HOLE * c.r).then_some(h)
	}
}

/// The ground under crater `c` (None: no listed sand at its centre, or the sand covers less than `MIN_HOLE` of R): the plane of the
/// sand around the centre (least squares over rings of samples) and the radius out to which every sample has sand within `BAND` of
/// that plane (the radius the terrain may be cut to; review 88 A-M1: never a hole where no sand bowl fills it). [b91] K m1: through
/// `Probes` (one probe per sample instead of two; the reference's answers bit for bit).
pub fn fit(under: Under, c: &Crater) -> Option<Hole> {
	Probes::new(under, c.at).fit(c)
}

/// [b91] K m1: the build 90 `fit` (two probes per sample), kept as the reference the tests compare `fit` with.
#[cfg(test)]
pub(crate) fn fit_reference(under: Under, c: &Crater) -> Option<Hole> {
	let z0 = sand_near(under, c.at[0], c.at[1], c.at[2], NEAR_Z)?;
	// The first plane: the centre's slope by differences over STEP (one side when the other has no sand; flat when neither has).
	let side = |dx: f32, dy: f32| sand_near(under, c.at[0] + dx, c.at[1] + dy, z0, NEAR_Z);
	let diff = |p: Option<f32>, m: Option<f32>| match (p, m) {
		(Some(p), Some(m)) => (p - m) / (2.0 * STEP),
		(Some(p), None) => (p - z0) / STEP,
		(None, Some(m)) => (z0 - m) / STEP,
		(None, None) => 0.0,
	};
	let mut h = Hole { z: z0, gx: diff(side(STEP, 0.0), side(-STEP, 0.0)), gy: diff(side(0.0, STEP), side(0.0, -STEP)), r: 0.0 };
	let rings = rings(c);
	// The plane by least squares over every sample with sand near the first plane (a dune's mean slope, not one triangle's).
	let (mut m, mut b) = ([[0.0f64; 3]; 3], [0.0f64; 3]);
	for (_, pts) in &rings {
		for p in pts {
			if let Some(z) = sand_near(under, p[0], p[1], h.plane(c, p[0], p[1]), 2.0 * BAND) {
				let row = [1.0, (p[0] - c.at[0]) as f64, (p[1] - c.at[1]) as f64];
				for r in 0..3 {
					for k in 0..3 {
						m[r][k] += row[r] * row[k];
					}
					b[r] += row[r] * z as f64;
				}
			}
		}
	}
	if let Some(x) = solve3(m, b) {
		let fitted = Hole { z: x[0] as f32, gx: x[1] as f32, gy: x[2] as f32, r: 0.0 };
		if fitted.z.is_finite() && fitted.gx.is_finite() && fitted.gy.is_finite() && (fitted.z - z0).abs() < BAND {
			h = fitted;
		}
	}
	// The hole: out to the last ring whose every sample is sand within the band.
	for (s, pts) in &rings {
		if !pts.iter().all(|p| sand_near(under, p[0], p[1], h.plane(c, p[0], p[1]), BAND * BAND_USE).is_some()) {
			break;
		}
		h.r = *s;
	}
	if h.r >= c.r - 1e-4 {
		h.r = c.r;
	}
	(h.r >= MIN_HOLE * c.r).then_some(h)
}

/// The crater the picture shows over its whole radius, or None (the source then makes none: no dent the picture does not cut). A
/// crater whose sand ends before R (a blast beside a path or a rock) is shrunk to its hole (R and D by the same factor, so the same
/// shape) and fitted again; it is kept only when a fit covers the whole (shrunk) radius, which is exactly what the crater mesh's own
/// `fit` of that crater then finds.
pub fn accept(under: Under, c: Crater) -> Option<Crater> {
	accept_probes(under, c).0
}

/// `accept` and the number of probes it sent to `under` ([b91] K m1: one `Probes` over all tries).
pub fn accept_probes(under: Under, c: Crater) -> (Option<Crater>, u32) {
	let mut pr = Probes::new(under, c.at);
	let mut c = c;
	for _ in 0..ACCEPT_TRIES {
		let Some(h) = pr.fit(&c) else { return (None, pr.calls) };
		if h.r >= c.r {
			return (Some(c), pr.calls);
		}
		match Crater::sized(c.at, h.r, c.d * h.r / c.r) {
			Some(s) => c = s,
			None => return (None, pr.calls),
		}
	}
	(None, pr.calls)
}

/// [b91] K m1: the build 90 `accept` (a fresh `fit_reference` per try), the reference the tests compare `accept` with.
#[cfg(test)]
pub(crate) fn accept_reference(under: Under, c: Crater) -> Option<Crater> {
	let mut c = c;
	for _ in 0..ACCEPT_TRIES {
		let h = fit_reference(under, &c)?;
		if h.r >= c.r {
			return Some(c);
		}
		c = Crater::sized(c.at, h.r, c.d * h.r / c.r)?;
	}
	None
}

/// [b157 A] A crater keeps its floor this far (m) above a liquid ocean plane under it (a sand crater whose floor sank below Gaspar's
/// lava ocean showed the ocean in the pit, from above fully: the owner's build 156 picture). The margin covers the rim-less bowl's
/// uneven floor and the planes' wave amplitude.
pub const LIQUID_MARGIN: f32 = 0.3;
/// [b157 A] A crater shallower than this (m) after the liquid clamp is not dug at all.
pub const LIQUID_MIN_DEPTH: f32 = 0.08;

/// [b157 A] The liquid ocean boxes of the level in view (x0, y0, z0, x1, y1, z1; the renderer hands them over each frame:
/// `Gpu::lava_oceans`; any pack's liquid ocean may be set the same way).
static LIQUID: std::sync::Mutex<Vec<[f32; 6]>> = std::sync::Mutex::new(Vec::new());

/// [b157 A] Publish this frame's liquid ocean boxes (empty = none). Cheap when nothing changed.
pub fn set_liquid(boxes: &[[f32; 6]]) {
	if let Ok(mut l) = LIQUID.lock() {
		if l.as_slice() != boxes {
			*l = boxes.to_vec();
		}
	}
}

/// [b157 A] The deepest a crater centred at `at` (z = the ground there) may be dug so its floor stays `LIQUID_MARGIN` over the highest
/// liquid plane under it among `boxes`; None = no liquid under `at`.
pub fn liquid_cap_in(boxes: &[[f32; 6]], at: [f32; 3]) -> Option<f32> {
	boxes.iter().filter(|b| at[0] >= b[0] && at[0] <= b[3] && at[1] >= b[1] && at[1] <= b[4] && at[2] > b[5]).map(|b| at[2] - (b[5] + LIQUID_MARGIN)).reduce(f32::min)
}

/// [b157 A] `c` with its depth kept above the liquid under it (`boxes`); None when what is left is under `LIQUID_MIN_DEPTH` (no dent).
pub fn limit_to_liquid_in(boxes: &[[f32; 6]], c: Crater) -> Option<Crater> {
	let Some(cap) = liquid_cap_in(boxes, c.at) else { return Some(c) };
	if c.d <= cap {
		return Some(c);
	}
	(cap >= LIQUID_MIN_DEPTH).then(|| Crater::sized(c.at, c.r, cap)).flatten()
}

/// [b157] The bowl points the liquid clamp probes: rings at these parts of R, `LIQUID_SPOKES` points each (the tour of build 157 still
/// showed the lava in craters on the slope down to Gaspar's shore: the centre's ground was high enough, the bowl's lower side was not).
const LIQUID_RINGS: [f32; 4] = [0.3, 0.55, 0.75, 0.92];
const LIQUID_SPOKES: usize = 16;

/// [b157] `liquid_cap_in` over the whole bowl: the deepest the crater may be dug so that no bowl point whose ground (`ground(x, y)`)
/// lies over the liquid plane sinks below plane + `LIQUID_MARGIN` (a point already within the margin is not lowered at all; ground
/// already under the plane is hidden by the liquid either way). The bowl is linear in the depth (crater_shape.rs `parts`), so each
/// point gives its own limit. None = no liquid under the centre.
pub fn liquid_cap_bowl_in(boxes: &[[f32; 6]], c: &Crater, ground: &dyn Fn(f32, f32) -> Option<f32>) -> Option<f32> {
	let at = c.at;
	let top = boxes.iter().filter(|b| at[0] >= b[0] && at[0] <= b[3] && at[1] >= b[1] && at[1] <= b[4] && at[2] > b[5]).map(|b| b[5]).reduce(f32::max)?;
	let floor = top + LIQUID_MARGIN;
	let mut cap = at[2] - floor;
	for (i, ring) in LIQUID_RINGS.iter().enumerate() {
		for k in 0..LIQUID_SPOKES {
			let a = (k as f32 + 0.5 * i as f32) * std::f32::consts::TAU / LIQUID_SPOKES as f32;
			let (x, y) = (at[0] + ring * c.r * a.cos(), at[1] + ring * c.r * a.sin());
			let f = crater_shape::parts(at[0], at[1], c.r, 1.0, x, y).0;
			if f >= -1e-4 {
				continue;
			}
			let Some(z) = ground(x, y).filter(|z| z.is_finite() && *z >= top) else { continue };
			cap = cap.min((z - floor).max(0.0) / -f);
		}
	}
	Some(cap)
}

/// [b157] `limit_to_liquid_in` with the bowl probed (`liquid_cap_bowl_in`).
pub fn limit_to_liquid_bowl_in(boxes: &[[f32; 6]], c: Crater, ground: &dyn Fn(f32, f32) -> Option<f32>) -> Option<Crater> {
	let Some(cap) = liquid_cap_bowl_in(boxes, &c, ground) else { return Some(c) };
	if c.d <= cap {
		return Some(c);
	}
	(cap >= LIQUID_MIN_DEPTH).then(|| Crater::sized(c.at, c.r, cap)).flatten()
}

/// [b157 A] The crater clamp over the published boxes, the bowl probed on the listed ground (`ground`). Decided once where a crater is
/// made or deepened (`ground_src::dig_at`), so the picture (crater mesh) and the crater collision, which both follow that crater, agree.
pub fn limit_to_liquid(c: Crater, ground: &dyn Fn(f32, f32) -> Option<f32>) -> Option<Crater> {
	let l = LIQUID.lock().ok()?.clone();
	limit_to_liquid_bowl_in(&l, c, ground)
}

/// The profile's constants the shaders read (`CRATER_MAX_DEPTH`, `CRATER_RIM_OUT`, `CRATER_SHADE_DEPTH`): ground.wgsl `crater_alpha`
/// and layer.wgsl `fs_crater` ([b90] K7, review 89 A-n2: no shader carries the profile itself; the crater mesh's vertices are already
/// moved by `dz`).
pub fn wgsl_consts() -> String {
	format!(
		"// [PC] ground_crater.rs constants (generated; tests pin them)
const CRATER_MAX_DEPTH: f32 = {md:?};
const CRATER_RIM_OUT: f32 = {ro:?};
const CRATER_SHADE_DEPTH: f32 = {sd:?};
",
		md = MAX_DEPTH,
		ro = RIM_OUT,
		sd = SHADE_DEPTH
	)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn c(x: f32, y: f32, k: CraterKind) -> Crater {
		Crater::new(k, [x, y, 0.0], 100.0).expect("big enough")
	}

	#[test]
	fn the_three_kinds_keep_their_sizes_and_the_limits() {
		for k in [CraterKind::Small, CraterKind::Medium, CraterKind::Big] {
			let (r, d) = k.base();
			let cr = c(0.0, 0.0, k);
			assert_eq!(cr.r, r);
			assert!(cr.d <= d && cr.d <= MAX_DEPTH && cr.d <= SLOPE_K * cr.r + 1e-6, "{k:?} {cr:?}");
			assert!(cr.d >= SLOPE_K * cr.r - 1e-5, "{k:?}: as deep as the slope limit lets it: {cr:?}");
		}
		// 2026-12-04 "deeper", "shallow as hell": every kind at least 1.85 times its old depth (0.22 / 0.32 / 0.40 m).
		for (k, old) in [(CraterKind::Small, 0.22f32), (CraterKind::Medium, 0.32), (CraterKind::Big, 0.40)] {
			assert!(c(0.0, 0.0, k).d >= 1.85 * old, "{k:?}");
		}
		// 200 %: R doubles, D stops at BLAST_DEPTH (one blast; [b103] R55: later blasts dig on to MAX_DEPTH); 50 %: D follows R down
		// to the slope limit.
		let big = Crater::new(CraterKind::Big, [0.0; 3], 400.0).unwrap();
		assert_eq!((big.r, big.d), (3.2, BLAST_DEPTH), "cratersize clamps at 200 %, one blast's depth at BLAST_DEPTH");
		assert!(BLAST_DEPTH < MAX_DEPTH);
		let small = Crater::new(CraterKind::Small, [0.0; 3], 50.0).unwrap();
		assert!((small.r - 0.4).abs() < 1e-6 && (small.d - 0.208).abs() < 1e-5, "{small:?}");
		assert!(Crater::sized([0.0; 3], 0.2, 0.1).is_none(), "under MIN_RADIUS: no crater");
		assert!(Crater::sized([0.0; 3], f32::NAN, 0.1).is_none());
		assert_eq!(Crater::sized([0.0; 3], 0.5, 1.0).unwrap().d, SLOPE_K * 0.5, "slope limit");
	}

	#[test]
	fn the_profile_is_the_shared_crater_shape() {
		// The picture's profile IS the collision's (formats crater_shape.rs): bit for bit, one crater and several.
		let one = Crater::sized([1.0, 2.0, 5.0], 1.0, 0.45).unwrap();
		assert_eq!(one.dz(1.0, 2.0), -0.45, "centre = -D");
		let list = [one, c(1.9, 2.4, CraterKind::Small), c(-0.5, 1.0, CraterKind::Big)];
		for i in 0..50 {
			for j in 0..50 {
				let (x, y) = (-2.6 + 0.11 * i as f32, -0.5 + 0.1 * j as f32);
				let want = crater_shape::dz(list.iter().map(|c| (c.at[0], c.at[1], c.r, c.d)), x, y);
				assert_eq!(dz(&list, x, y).to_bits(), want.to_bits(), "({x}, {y})");
				let (b, r) = crater_shape::parts(1.0, 2.0, 1.0, 0.45, x, y);
				assert_eq!((one.bowl(x, y), one.rim(x, y)), (b, r));
			}
		}
		for ti in 0..32 {
			let a = ti as f32 * (std::f32::consts::TAU / 32.0);
			assert_eq!(one.dz(1.0 + RIM_OUT * a.cos(), 2.0 + RIM_OUT * a.sin()), 0.0, "beyond the rim: untouched");
		}
	}

	#[test]
	fn the_steepest_slope_stays_walkable() {
		// The game walks ground up to 50 degrees; the craters stay under 45.5 (crater_shape.rs SLOPE_K) at every size the player can set.
		let lim = 45.5f32.to_radians().tan();
		for k in [CraterKind::Small, CraterKind::Medium, CraterKind::Big] {
			for pct in [50.0, 100.0, 150.0, 200.0] {
				let cr = Crater::new(k, [3.7, -11.2, 0.0], pct).unwrap();
				let mut worst = 0.0f32;
				for ti in 0..48 {
					let a = ti as f32 * (std::f32::consts::TAU / 48.0);
					for i in 0..400 {
						let t = cr.r * RIM_OUT * i as f32 / 400.0;
						let s = slope(&[cr], cr.at[0] + t * a.cos(), cr.at[1] + t * a.sin(), 1e-3);
						worst = worst.max((s[0] * s[0] + s[1] * s[1]).sqrt());
					}
				}
				assert!(worst <= lim, "{k:?} {pct}%: slope {:.1} degrees", worst.atan().to_degrees());
			}
		}
	}

	#[test]
	fn overlapping_bowls_take_the_deepest_and_never_pass_the_limit() {
		let a = c(0.0, 0.0, CraterKind::Big);
		let b = c(0.3, 0.0, CraterKind::Big);
		let both = [a, b];
		for i in 0..100 {
			let x = -2.5 + 0.06 * i as f32;
			let z = dz(&both, x, 0.1);
			assert!(z >= -MAX_DEPTH - 1e-6, "never deeper than MAX_DEPTH");
			assert!(z <= a.dz(x, 0.1).max(b.dz(x, 0.1)) + 1e-6);
			let bowl = a.bowl(x, 0.1).min(b.bowl(x, 0.1));
			if bowl < -RIM_H {
				assert!((z - bowl.max(-MAX_DEPTH)).abs() < 1e-6, "inside a deep bowl: the deepest bowl, no rim");
			}
		}
		assert_eq!(dz(&[], 1.0, 1.0), 0.0);
		assert_eq!(dz(&[a], 0.7, 0.2), a.dz(0.7, 0.2), "one crater alone = its profile");
	}

	#[test]
	fn the_sum_is_continuous_where_a_rim_meets_another_bowl() {
		let a = c(0.0, 0.0, CraterKind::Medium);
		let b = c(1.3, 0.0, CraterKind::Small);
		let list = [a, b];
		let mut prev = dz(&list, -2.0, 0.0);
		for i in 1..4000 {
			let x = -2.0 + 4.5 * i as f32 / 4000.0;
			let z = dz(&list, x, 0.0);
			assert!((z - prev).abs() < 0.004, "a jump at x {x}: {prev} -> {z}");
			prev = z;
		}
	}

	#[test]
	fn the_shader_constants_are_the_profiles() {
		let w = wgsl_consts();
		for (name, v) in [("CRATER_MAX_DEPTH", MAX_DEPTH), ("CRATER_RIM_OUT", RIM_OUT), ("CRATER_SHADE_DEPTH", SHADE_DEPTH)] {
			assert!(w.contains(&format!("const {name}: f32 = {v:?};")), "{name}");
		}
		let m = naga::front::wgsl::parse_str(&w).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&w)));
		naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).expect("validates");
	}
}

#[cfg(test)]
mod liquid_tests {
	use super::*;

	/// Gaspar's measured numbers (b156 handoff L): ground 26.02, ocean top 25.
	const OCEAN: [[f32; 6]; 1] = [[-500.0, -500.0, 24.0, 500.0, 500.0, 25.0]];

	#[test]
	fn a_crater_keeps_its_floor_over_the_ocean() {
		let c = Crater::sized([10.0, 10.0, 25.7], 1.2, 0.6).unwrap();
		let k = limit_to_liquid_in(&OCEAN, c).unwrap();
		assert!((k.d - 0.4).abs() < 1e-4 && k.r == c.r, "25.7 - 25.3 = 0.4 allowed, was {k:?}");
		let shallow = Crater::sized([10.0, 10.0, 26.02], 1.2, 0.6).unwrap();
		assert_eq!(limit_to_liquid_in(&OCEAN, shallow), Some(shallow), "0.72 allowed: untouched");
	}

	#[test]
	fn a_deep_enough_cap_only_shortens() {
		let c = Crater::sized([10.0, 10.0, 25.55], 1.6, 0.8).unwrap();
		let k = limit_to_liquid_in(&OCEAN, c).unwrap();
		assert!(k.d <= 0.25 + 1e-4 && k.d >= LIQUID_MIN_DEPTH, "floor {} stays over 25.3", 25.55 - k.d);
	}

	#[test]
	fn too_shallow_is_no_crater_and_outside_the_box_nothing_changes() {
		let c = Crater::sized([10.0, 10.0, 25.35], 1.2, 0.6).unwrap();
		assert_eq!(limit_to_liquid_in(&OCEAN, c), None);
		let out = Crater::sized([900.0, 10.0, 25.35], 1.2, 0.6).unwrap();
		assert_eq!(limit_to_liquid_in(&OCEAN, out), Some(out));
		assert_eq!(limit_to_liquid_in(&[], c), Some(c));
		let below = Crater::sized([10.0, 10.0, 24.5], 1.2, 0.6).unwrap();
		assert_eq!(limit_to_liquid_in(&OCEAN, below), Some(below), "ground under the plane is not dug by this rule");
	}

	/// [b157] The tour's case: the centre is high enough, the ground falls toward the shore (-x), so the bowl's low side would sink
	/// under the plane. After the bowl clamp no bowl point over the plane goes below plane + margin.
	#[test]
	fn a_crater_on_a_slope_to_the_shore_keeps_its_low_side_over_the_ocean() {
		let slope = |x: f32, _y: f32| Some(26.02 + 0.4 * (x - 10.0));
		let c = Crater::sized([10.0, 10.0, 26.02], 1.6, 0.7).unwrap();
		assert_eq!(limit_to_liquid_in(&OCEAN, c), Some(c), "the centre alone allows 0.72");
		let k = limit_to_liquid_bowl_in(&OCEAN, c, &slope).unwrap();
		assert!(k.d < c.d && k.r == c.r, "the low side limits the depth: {k:?}");
		for i in 0..64 {
			for j in 0..64 {
				let (x, y) = (8.0 + 4.0 * i as f32 / 63.0, 8.0 + 4.0 * j as f32 / 63.0);
				let g = slope(x, y).unwrap();
				let z = g + k.bowl(x, y);
				assert!(g < 25.0 + LIQUID_MARGIN || z >= 25.0 + LIQUID_MARGIN - 0.06, "({x}, {y}): ground {g} dug to {z}");
			}
		}
		let flat = |_x: f32, _y: f32| Some(26.02);
		assert_eq!(limit_to_liquid_bowl_in(&OCEAN, c, &flat), Some(c), "flat ground: the centre rule");
		assert_eq!(limit_to_liquid_bowl_in(&[], c, &slope), Some(c), "no liquid: untouched");
		let shore = |x: f32, _y: f32| Some(if x < 9.5 { 25.1 } else { 26.02 });
		assert_eq!(limit_to_liquid_bowl_in(&OCEAN, c, &shore), None, "bowl over the margin band: no crater");
		let sunk = |x: f32, _y: f32| Some(if x < 9.5 { 24.0 } else { 26.02 });
		assert_eq!(limit_to_liquid_bowl_in(&OCEAN, c, &sunk), Some(c), "ground under the plane is hidden either way");
	}
}
