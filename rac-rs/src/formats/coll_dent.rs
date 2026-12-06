//! [PC] Crater collision, the pure builder (build 88 D4; design `b88\handoff_D4.md` "STAGE D4b"): from the game's ORIGINAL collision
//! tree in RAM (`coll_cells.rs`, never modified) and a list of crater holes it builds a whole new tree for address `t_new`: the
//! canonical index, the unchanged cells pointing back into the original tree, and the rebuilt cells in a pool after the index. Per
//! hole the reach square (half side R x `RIM_OUT`) is snapped out to a grid of `pitch(R)` lattice units; overlapping squares merge.
//! The up-facing faces of the hole's ground kind are cut along the squares' lines and grid, every vertex not pinned (open edges, a
//! vertex shared with a face that is not cut) moves by the profile `dz` (the engine's `ground_crater::dz`, passed in: formats does
//! not know the engine), T-junctions on the cut lines are closed, and the pieces are ear-clipped. Game-neutral; no RAM writes.

use crate::coll_cells::{self as cc, Cell, CFace, Idx, CELL_XY, CELL_Z};
use crate::coll_ram::rebase;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The profile's outer reach in radii (the crater shape's own, `crater_shape.rs`; `coll_dent_tests` pins the profile numbers).
pub use crate::crater_shape::RIM_OUT;
/// The largest rebuilt cell (qwords; the game takes 255, the rest is headroom) and its vertex count.
pub const MAX_CELL_QWC: usize = 240;
pub const MAX_CELL_VERTS: usize = 255;

/// One crater hole: centre on the original ground (world units) and bowl radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hole {
	pub at: [f32; 3],
	pub r: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DentErr {
	/// Hole `i` has no up-facing ground under its centre (drop it: the crater stays a picture only).
	NoGround(usize),
	/// A cell or the region would not fit.
	Full(String),
	/// The tree does not read or does not fit the format.
	Bad(String),
}

/// What `build` made: the bytes for `t_new` (index then pool), the ground kind per hole, and counts for the log.
#[derive(Clone, Debug, Default)]
pub struct Built {
	pub region: Vec<u8>,
	pub index_len: usize,
	pub kinds: Vec<u8>,
	pub rebuilt: usize,
	/// The new (cut and moved) triangles in world lattice units, counter-clockwise from above, with their surface byte.
	pub tris: Vec<(Tri, u8)>,
	/// Splits or ear clips that fell back (a piece left uncut, an ear taken without the containment test); 0 on clean input.
	pub odd: usize,
	/// Pitch widening the cell limits needed (0 = none).
	pub widen: i64,
}

pub type Tri = [[i64; 3]; 3];

/// The grid pitch of a hole of radius `r` (lattice units of 1/16): about R / 4, 3..16.
pub fn pitch(r: f32) -> i64 {
	((r * 16.0 / 4.0).round() as i64).clamp(3, 16)
}

#[derive(Clone, Debug)]
struct Group {
	b: [i64; 4],
	p: i64,
	holes: Vec<usize>,
}

fn snap(b: [f64; 4], p: i64) -> [i64; 4] {
	let p_ = p as f64;
	[(b[0] / p_).floor() as i64 * p, (b[1] / p_).floor() as i64 * p, (b[2] / p_).ceil() as i64 * p, (b[3] / p_).ceil() as i64 * p]
}

fn meets(a: [i64; 4], b: [i64; 4]) -> bool {
	a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

/// The holes' squares, merged until no two meet (union box, the larger pitch, snapped out again).
fn groups(holes: &[Hole], widen: i64) -> Vec<Group> {
	let mut g: Vec<Group> = holes
		.iter()
		.enumerate()
		.map(|(i, h)| {
			let (x, y, e) = (h.at[0] as f64 * 16.0, h.at[1] as f64 * 16.0, (h.r * RIM_OUT) as f64 * 16.0);
			let p = pitch(h.r) + widen;
			Group { b: snap([x - e, y - e, x + e, y + e], p), p, holes: vec![i] }
		})
		.collect();
	'again: loop {
		for i in 0..g.len() {
			for j in i + 1..g.len() {
				if meets(g[i].b, g[j].b) {
					let o = g.remove(j);
					let p = g[i].p.max(o.p);
					let u = [g[i].b[0].min(o.b[0]), g[i].b[1].min(o.b[1]), g[i].b[2].max(o.b[2]), g[i].b[3].max(o.b[3])];
					g[i].b = snap(u.map(|c| c as f64), p);
					g[i].p = p;
					g[i].holes.extend(o.holes);
					continue 'again;
				}
			}
		}
		return g;
	}
}

/// The rotation-normalised key of a triangle (smallest vertex first, order kept) with its surface byte.
fn key(t: &Tri, kind: u8) -> (Tri, u8) {
	let m = (0..3).min_by_key(|&i| t[i]).unwrap_or(0);
	([t[m], t[(m + 1) % 3], t[(m + 2) % 3]], kind)
}

fn world(p: [i64; 3]) -> [f64; 3] {
	[p[0] as f64 / 16.0, p[1] as f64 / 16.0, p[2] as f64 / 64.0]
}

/// The unit normal's z of a triangle in world units (> 0.5 = up-facing ground).
fn nz(t: &Tri) -> f64 {
	let (a, b, c) = (world(t[0]), world(t[1]), world(t[2]));
	let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
	let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
	let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
	if l > 0.0 { n[2] / l } else { 0.0 }
}

/// z = plane of a triangle at lattice (x, y), in z lattice units (1/64); None for a triangle seen edge-on from above.
#[derive(Clone, Copy)]
struct Plane {
	o: [f64; 3],
	a: f64,
	b: f64,
}

impl Plane {
	fn of(t: &Tri) -> Option<Plane> {
		let [p0, p1, p2] = t.map(|p| p.map(|c| c as f64));
		let d = (p1[0] - p0[0]) * (p2[1] - p0[1]) - (p2[0] - p0[0]) * (p1[1] - p0[1]);
		if d == 0.0 {
			return None;
		}
		let a = ((p1[2] - p0[2]) * (p2[1] - p0[1]) - (p2[2] - p0[2]) * (p1[1] - p0[1])) / d;
		let b = ((p1[0] - p0[0]) * (p2[2] - p0[2]) - (p2[0] - p0[0]) * (p1[2] - p0[2])) / d;
		Some(Plane { o: p0, a, b })
	}
	fn z(&self, x: f64, y: f64) -> f64 {
		self.o[2] + self.a * (x - self.o[0]) + self.b * (y - self.o[1])
	}
}

fn orient(a: [i64; 2], b: [i64; 2], c: [i64; 2]) -> i64 {
	(b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Point (lattice x, y as f64) inside or on a counter-clockwise triangle, seen from above.
fn inside_f(t: &Tri, x: f64, y: f64) -> bool {
	let o = |a: [i64; 3], b: [i64; 3]| (b[0] - a[0]) as f64 * (y - a[1] as f64) - (b[1] - a[1]) as f64 * (x - a[0] as f64);
	o(t[0], t[1]) >= 0.0 && o(t[1], t[2]) >= 0.0 && o(t[2], t[0]) >= 0.0
}

fn bbox(t: &Tri) -> ([i64; 3], [i64; 3]) {
	let lo = [0, 1, 2].map(|k| t.iter().map(|p| p[k]).min().unwrap_or(0));
	let hi = [0, 1, 2].map(|k| t.iter().map(|p| p[k]).max().unwrap_or(0));
	(lo, hi)
}

/// The cell box in lattice units (closed).
fn cell_box(i: Idx) -> ([i64; 3], [i64; 3]) {
	let lo = [i[0] as i64 * CELL_XY, i[1] as i64 * CELL_XY, i[2] as i64 * CELL_Z];
	(lo, [lo[0] + CELL_XY, lo[1] + CELL_XY, lo[2] + CELL_Z])
}

fn box_meets(a: ([i64; 3], [i64; 3]), b: ([i64; 3], [i64; 3])) -> bool {
	(0..3).all(|k| a.0[k] <= b.1[k] && b.0[k] <= a.1[k])
}

/// The cells a lattice box touches (closed).
fn cells_of(lo: [i64; 3], hi: [i64; 3]) -> impl Iterator<Item = Idx> {
	let (a, b) = (cc::cell_of(lo), cc::cell_of(hi));
	let (a, b) = ([a[0] - (lo[0] % CELL_XY == 0) as i32, a[1] - (lo[1] % CELL_XY == 0) as i32, a[2] - (lo[2] % CELL_Z == 0) as i32], b);
	(a[2]..=b[2]).flat_map(move |z| (a[1]..=b[1]).flat_map(move |y| (a[0]..=b[0]).map(move |x| [x, y, z])))
}

// ---- cutting -------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Cut {
	X(i64),
	Y(i64),
}

impl Cut {
	fn side(self, x: i64, y: i64) -> i64 {
		match self {
			Cut::X(c) => (x - c).signum(),
			Cut::Y(c) => (y - c).signum(),
		}
	}
}

/// A working vertex: lattice x / y, z in z lattice units before the dent, pinned (no dent).
#[derive(Clone, Copy, Debug)]
struct PV {
	x: i64,
	y: i64,
	z: f64,
	pin: bool,
}

/// What an edge of a piece lies on: an original edge (its endpoints and whether it is open) or a cut line.
#[derive(Clone, Copy, Debug)]
enum Sup {
	Orig([i64; 3], [i64; 3], bool),
	Line(Cut),
}

#[derive(Clone, Debug)]
struct Poly {
	v: Vec<PV>,
	e: Vec<Sup>,
}

/// Where `cut` crosses the original edge (a, b): computed from the canonically ordered endpoints, so both faces of the edge get the
/// same point; x / y on the lattice, z exact on the edge.
fn cross_orig(a: [i64; 3], b: [i64; 3], cut: Cut) -> (i64, i64, f64) {
	let (p, q) = if a <= b { (a, b) } else { (b, a) };
	let lerp = |k: usize, t: f64| p[k] as f64 + t * (q[k] - p[k]) as f64;
	match cut {
		Cut::X(c) => {
			let t = (c - p[0]) as f64 / (q[0] - p[0]) as f64;
			(c, lerp(1, t).round() as i64, lerp(2, t))
		}
		Cut::Y(c) => {
			let t = (c - p[1]) as f64 / (q[1] - p[1]) as f64;
			(lerp(0, t).round() as i64, c, lerp(2, t))
		}
	}
}

/// `p` cut by `cut` into its two sides (or `p` itself when the line misses it).
fn split(p: Poly, cut: Cut, pl: &Plane, odd: &mut usize) -> Vec<Poly> {
	let n = p.v.len();
	let s: Vec<i64> = p.v.iter().map(|v| cut.side(v.x, v.y)).collect();
	if !s.contains(&-1) || !s.contains(&1) {
		return vec![p];
	}
	let (mut v, mut e, mut side) = (Vec::with_capacity(n + 2), Vec::with_capacity(n + 2), Vec::with_capacity(n + 2));
	for i in 0..n {
		let j = (i + 1) % n;
		v.push(p.v[i]);
		e.push(p.e[i]);
		side.push(s[i]);
		if s[i] * s[j] < 0 {
			let c = match (p.e[i], cut) {
				(Sup::Orig(a, b, open), _) => {
					let (x, y, z) = cross_orig(a, b, cut);
					PV { x, y, z, pin: open }
				}
				(Sup::Line(Cut::X(x)), Cut::Y(y)) | (Sup::Line(Cut::Y(y)), Cut::X(x)) => PV { x, y, z: pl.z(x as f64, y as f64), pin: false },
				_ => {
					*odd += 1;
					return vec![p];
				}
			};
			v.push(c);
			e.push(p.e[i]);
			side.push(0);
		}
	}
	let m = v.len();
	let near = |k: usize, step: usize| (1..m).map(|d| side[(k + step * d) % m]).find(|&q| q != 0).unwrap_or(0);
	let t: Vec<usize> = (0..m).filter(|&k| side[k] == 0 && near(k, m - 1) != near(k, 1)).collect();
	if t.len() != 2 {
		*odd += 1;
		return vec![p];
	}
	let ring = |from: usize, to: usize| {
		let mut q = Poly { v: Vec::new(), e: Vec::new() };
		let mut k = from;
		loop {
			q.v.push(v[k]);
			if k == to {
				q.e.push(Sup::Line(cut));
				break;
			}
			q.e.push(e[k]);
			k = (k + 1) % m;
		}
		q
	};
	[ring(t[0], t[1]), ring(t[1], t[0])].into_iter().filter(|q| q.v.len() >= 3).collect()
}

/// Ear clipping of a counter-clockwise ring (lattice points): skips ears of zero area and ears whose closed triangle holds another
/// vertex of the ring.
fn ears(mut r: Vec<[i64; 3]>, out: &mut Vec<Tri>, odd: &mut usize) {
	r.dedup_by(|a, b| a[0] == b[0] && a[1] == b[1]);
	while r.len() > 1 && r[0][..2] == r[r.len() - 1][..2] {
		r.pop();
	}
	let xy = |p: [i64; 3]| [p[0], p[1]];
	while r.len() >= 3 {
		let n = r.len();
		let (mut pick, mut spare) = (None, None);
		for i in 0..n {
			let (a, b, c) = (xy(r[(i + n - 1) % n]), xy(r[i]), xy(r[(i + 1) % n]));
			if orient(a, b, c) <= 0 {
				continue;
			}
			spare.get_or_insert(i);
			let blocked = (0..n).any(|k| {
				k != i && k != (i + n - 1) % n && k != (i + 1) % n && {
					let p = xy(r[k]);
					orient(a, b, p) >= 0 && orient(b, c, p) >= 0 && orient(c, a, p) >= 0
				}
			});
			if !blocked {
				pick = Some(i);
				break;
			}
		}
		let i = match (pick, spare) {
			(Some(i), _) => i,
			(None, Some(i)) => {
				*odd += 1;
				i
			}
			(None, None) => break,
		};
		out.push([r[(i + n - 1) % n], r[i], r[(i + 1) % n]]);
		r.remove(i);
	}
}

// ---- the build ------------------------------------------------------------------------------------------------------------------

struct Src<'a> {
	tree: &'a [u8],
	idx: BTreeMap<Idx, u32>,
	cells: HashMap<Idx, Cell>,
}

impl Src<'_> {
	fn cell(&mut self, i: Idx) -> Result<Option<&Cell>, DentErr> {
		let Some(&w) = self.idx.get(&i) else { return Ok(None) };
		if !self.cells.contains_key(&i) {
			let (off, q) = ((w >> 8) as usize, (w & 0xff) as usize);
			let b = self.tree.get(off..off + q * 16).ok_or_else(|| DentErr::Bad(format!("cell {i:?} past the RAM")))?;
			self.cells.insert(i, Cell::decode(b).map_err(DentErr::Bad)?);
		}
		Ok(self.cells.get(&i))
	}
}

/// The new tree for address `t_new` (16-aligned, below `tree`) from the original tree at `tree` (`mem[0]` = address `base`), with
/// the holes cut by profile `dz(x, y)` (world units, metres down negative). At most `cap` bytes.
pub fn build(mem: &[u8], base: u32, tree: u32, t_new: u32, cap: usize, holes: &[Hole], dz: &dyn Fn(f32, f32) -> f32) -> Result<Built, DentErr> {
	let mut last = DentErr::Bad("no holes".into());
	for widen in [0, 2, 4, 8] {
		match build_at(mem, base, tree, t_new, cap, holes, dz, widen) {
			Err(DentErr::Full(m)) if m.starts_with("cell") => last = DentErr::Full(m),
			r => return r,
		}
	}
	Err(last)
}

#[allow(clippy::too_many_arguments)]
fn build_at(mem: &[u8], base: u32, tree: u32, t_new: u32, cap: usize, holes: &[Hole], dz: &dyn Fn(f32, f32) -> f32, widen: i64) -> Result<Built, DentErr> {
	if holes.is_empty() {
		return Err(DentErr::Bad("no holes".into()));
	}
	if t_new % 16 != 0 || t_new >= tree || tree < base {
		return Err(DentErr::Bad(format!("tree {tree:#x} / new {t_new:#x} / base {base:#x}")));
	}
	let tmem = mem.get((tree - base) as usize..).ok_or_else(|| DentErr::Bad("tree past the RAM".into()))?;
	let mut src = Src { tree: tmem, idx: cc::read_index(tmem).map_err(DentErr::Bad)?, cells: HashMap::new() };
	let gs = groups(holes, widen);
	let gof: Vec<usize> = (0..holes.len()).map(|h| gs.iter().position(|g| g.holes.contains(&h)).unwrap_or(0)).collect();
	// Candidates: every triangle of the cells over each square (+1 lattice) within 2.5 m of its holes.
	let mut scan = BTreeSet::new();
	for (h, hole) in holes.iter().enumerate() {
		let b = gs[gof[h]].b;
		let zc = (hole.at[2] as f64 * 64.0).round() as i64;
		scan.extend(cells_of([b[0] - 1, b[1] - 1, zc - 160], [b[2] + 1, b[3] + 1, zc + 160]));
	}
	let mut cand: BTreeMap<(Tri, u8), Tri> = BTreeMap::new();
	for &i in &scan {
		if let Some(c) = src.cell(i)? {
			for (t, k, _) in c.triangles(i) {
				cand.entry(key(&t, k)).or_insert(t);
			}
		}
	}
	let kinds = ground_kinds(&cand, holes)?;
	let sel: BTreeSet<(Tri, u8)> = cand
		.iter()
		.filter(|((_, k), t)| {
			let (lo, hi) = bbox(t);
			nz(t) > 0.5
				&& holes.iter().enumerate().any(|(h, hole)| {
					let (z0, z1) = (((hole.at[2] - 1.5) * 64.0).floor() as i64, ((hole.at[2] + 1.0) * 64.0).ceil() as i64);
					kinds[h] == *k && meets([lo[0], lo[1], hi[0], hi[1]], gs[gof[h]].b) && lo[2] <= z1 && hi[2] >= z0
				})
		})
		.map(|(k, _)| *k)
		.collect();
	let mut odd = 0;
	let tris = cut_all(&cand, &sel, &gs, dz, &mut odd);
	let cells = rebuild_cells(&mut src, &sel, &tris)?;
	let (region, index_len) = layout(src.tree, &src.idx, &cells, tree, t_new, cap)?;
	Ok(Built { region, index_len, kinds, rebuilt: cells.len(), tris, odd, widen })
}

/// The surface byte under each hole's centre: the highest up-facing candidate containing it with its plane within 1 m below to
/// 0.6 m above the hole.
fn ground_kinds(cand: &BTreeMap<(Tri, u8), Tri>, holes: &[Hole]) -> Result<Vec<u8>, DentErr> {
	let mut out = Vec::with_capacity(holes.len());
	for (h, hole) in holes.iter().enumerate() {
		let (x, y, z) = (hole.at[0] as f64 * 16.0, hole.at[1] as f64 * 16.0, hole.at[2] as f64);
		let best = cand
			.iter()
			.filter(|(_, t)| nz(t) > 0.5 && inside_f(t, x, y))
			.filter_map(|((_, k), t)| Some((Plane::of(t)?.z(x, y) / 64.0, *k)))
			.filter(|(pz, _)| *pz >= z - 1.0 && *pz <= z + 0.6)
			.max_by(|a, b| a.0.total_cmp(&b.0));
		out.push(best.ok_or(DentErr::NoGround(h))?.1);
	}
	Ok(out)
}

/// Every selected triangle cut along all squares' lines, the pieces in a square along its grid, moved by `dz`, T-junctions on the
/// cut lines closed, ear-clipped. The new triangles, deduplicated.
fn cut_all(cand: &BTreeMap<(Tri, u8), Tri>, sel: &BTreeSet<(Tri, u8)>, gs: &[Group], dz: &dyn Fn(f32, f32) -> f32, odd: &mut usize) -> Vec<(Tri, u8)> {
	let mut edges: HashMap<([i64; 3], [i64; 3]), (u32, u32)> = HashMap::new();
	for (k, t) in cand {
		let s = sel.contains(k);
		for j in 0..3 {
			let (a, b) = (t[j], t[(j + 1) % 3]);
			let e = edges.entry(if a <= b { (a, b) } else { (b, a) }).or_default();
			if s { e.0 += 1 } else { e.1 += 1 }
		}
	}
	let open = |a: [i64; 3], b: [i64; 3]| edges.get(&if a <= b { (a, b) } else { (b, a) }).is_none_or(|&(s, u)| s != 2 || u != 0);
	let mut pinned: BTreeSet<[i64; 3]> = cand.iter().filter(|(k, _)| !sel.contains(k)).flat_map(|(_, t)| t.iter().copied()).collect();
	for k in sel {
		let t = cand[k];
		for j in 0..3 {
			if open(t[j], t[(j + 1) % 3]) {
				pinned.extend([t[j], t[(j + 1) % 3]]);
			}
		}
	}
	let bounds: Vec<Cut> = gs.iter().flat_map(|g| [Cut::X(g.b[0]), Cut::X(g.b[2]), Cut::Y(g.b[1]), Cut::Y(g.b[3])]).collect();
	let mut pieces: Vec<(Vec<[i64; 3]>, u8)> = Vec::new();
	for k in sel {
		let t = cand[k];
		let Some(pl) = Plane::of(&t) else { continue };
		let first = Poly {
			v: t.iter().map(|p| PV { x: p[0], y: p[1], z: p[2] as f64, pin: pinned.contains(p) }).collect(),
			e: (0..3).map(|j| Sup::Orig(t[j], t[(j + 1) % 3], open(t[j], t[(j + 1) % 3]))).collect(),
		};
		let mut ps = vec![first];
		for &c in &bounds {
			ps = ps.into_iter().flat_map(|p| split(p, c, &pl, odd)).collect();
		}
		for p in ps {
			let n = p.v.len() as f64;
			let (cx, cy) = (p.v.iter().map(|v| v.x as f64).sum::<f64>() / n, p.v.iter().map(|v| v.y as f64).sum::<f64>() / n);
			let mut sub = vec![p];
			if let Some(g) = gs.iter().find(|g| cx > g.b[0] as f64 && cx < g.b[2] as f64 && cy > g.b[1] as f64 && cy < g.b[3] as f64) {
				let lines = (1..(g.b[2] - g.b[0]) / g.p).map(|i| Cut::X(g.b[0] + i * g.p)).chain((1..(g.b[3] - g.b[1]) / g.p).map(|i| Cut::Y(g.b[1] + i * g.p)));
				for c in lines {
					sub = sub.into_iter().flat_map(|p| split(p, c, &pl, odd)).collect();
				}
			}
			for p in sub {
				let ring = p.v.iter().map(|v| {
					let d = if v.pin { 0.0 } else { 64.0 * dz(v.x as f32 / 16.0, v.y as f32 / 16.0) as f64 };
					[v.x, v.y, (v.z + d).round() as i64]
				});
				pieces.push((ring.collect(), k.1));
			}
		}
	}
	close_t_junctions(&mut pieces, gs);
	let mut out = Vec::new();
	let mut seen = BTreeSet::new();
	for (ring, kind) in pieces {
		let mut ts = Vec::new();
		ears(ring, &mut ts, odd);
		for t in ts {
			if seen.insert(key(&t, kind)) {
				out.push((t, kind));
			}
		}
	}
	out
}

/// Inserts into every axis-aligned piece edge that lies on a cut line each final vertex strictly inside it (z within 1/16 m of the
/// edge), so a piece beside a finer grid shares its vertices.
fn close_t_junctions(pieces: &mut [(Vec<[i64; 3]>, u8)], gs: &[Group]) {
	let mut xs: BTreeSet<i64> = BTreeSet::new();
	let mut ys: BTreeSet<i64> = BTreeSet::new();
	for g in gs {
		xs.extend((0..=(g.b[2] - g.b[0]) / g.p).map(|i| g.b[0] + i * g.p));
		ys.extend((0..=(g.b[3] - g.b[1]) / g.p).map(|i| g.b[1] + i * g.p));
	}
	let (mut on_x, mut on_y): (HashMap<i64, BTreeSet<[i64; 3]>>, HashMap<i64, BTreeSet<[i64; 3]>>) = (HashMap::new(), HashMap::new());
	for (r, _) in pieces.iter() {
		for p in r {
			if xs.contains(&p[0]) {
				on_x.entry(p[0]).or_default().insert(*p);
			}
			if ys.contains(&p[1]) {
				on_y.entry(p[1]).or_default().insert(*p);
			}
		}
	}
	for (r, _) in pieces.iter_mut() {
		let n = r.len();
		let mut out = Vec::with_capacity(n + 4);
		for i in 0..n {
			let (u, v) = (r[i], r[(i + 1) % n]);
			out.push(u);
			let (k, line) = if u[0] == v[0] { (1, on_x.get(&u[0])) } else if u[1] == v[1] { (0, on_y.get(&u[1])) } else { (0, None) };
			let Some(line) = line else { continue };
			let (a, b) = (u[k].min(v[k]), u[k].max(v[k]));
			let mut mid: Vec<[i64; 3]> = line
				.iter()
				.filter(|w| w[k] > a && w[k] < b)
				.filter(|w| {
					let t = (w[k] - u[k]) as f64 / (v[k] - u[k]) as f64;
					((u[2] as f64 + t * (v[2] - u[2]) as f64) - w[2] as f64).abs() <= 4.0
				})
				.copied()
				.collect();
			mid.sort_by_key(|w| if v[k] > u[k] { w[k] } else { -w[k] });
			mid.dedup_by(|a, b| a[k] == b[k]);
			out.extend(mid);
		}
		*r = out;
	}
}

/// The faces of every cell that held a selected triangle or that a new triangle touches: the original faces minus the selected
/// halves, plus the new triangles. Encoded cells by index (an empty cell drops out of the index).
fn rebuild_cells(src: &mut Src, sel: &BTreeSet<(Tri, u8)>, tris: &[(Tri, u8)]) -> Result<BTreeMap<Idx, Vec<u8>>, DentErr> {
	let mut todo: BTreeSet<Idx> = BTreeSet::new();
	for (t, _) in sel {
		let (lo, hi) = bbox(t);
		for i in cells_of(lo, hi) {
			if let Some(c) = src.cell(i)? {
				if c.triangles(i).iter().any(|(t, k, _)| sel.contains(&key(t, *k))) {
					todo.insert(i);
				}
			}
		}
	}
	for (t, _) in tris {
		let (lo, hi) = bbox(t);
		// A cell index below 0 (a piece only touching the tree's low border) is one the game's unsigned lookup never reaches.
		todo.extend(cells_of(lo, hi).filter(|i| i.iter().all(|&c| (0..=0x7fff).contains(&c))));
	}
	let mut out = BTreeMap::new();
	for i in todo {
		let (mut quads, mut faces): (Vec<([u32; 4], u8)>, Vec<([u32; 3], u8)>) = (Vec::new(), Vec::new());
		if let Some(c) = src.cell(i)? {
			let w = |v: u8| c.verts[v as usize];
			let gone: BTreeSet<(usize, u8)> = c.triangles(i).into_iter().filter(|(t, k, _)| sel.contains(&key(t, *k))).map(|(_, _, h)| h).collect();
			for (n, f) in c.faces.iter().enumerate() {
				let (h0, h1) = (gone.contains(&(n, 0)), gone.contains(&(n, 1)));
				match (f.quad, h0, h1) {
					(Some(q), false, false) => quads.push(([w(f.v[0]), w(f.v[1]), w(f.v[2]), w(q)], f.kind)),
					(Some(q), true, false) => faces.push(([w(f.v[0]), w(f.v[2]), w(q)], f.kind)),
					(Some(_), false, true) | (None, false, _) => faces.push(([w(f.v[0]), w(f.v[1]), w(f.v[2])], f.kind)),
					_ => {}
				}
			}
		}
		let bx = cell_box(i);
		let c = cc::centre(i);
		for (t, kind) in tris {
			if !box_meets(bbox(t), bx) {
				continue;
			}
			let word = |p: [i64; 3]| cc::vert_word([p[0] - c[0], p[1] - c[1], p[2] - c[2]]).ok_or_else(|| DentErr::Full(format!("cell {i:?}: a vertex out of reach")));
			faces.push(([word(t[2])?, word(t[1])?, word(t[0])?], *kind));
		}
		if quads.is_empty() && faces.is_empty() {
			out.insert(i, Vec::new());
			continue;
		}
		let (more, faces) = pair(faces);
		quads.extend(more);
		if quads.len() + faces.len() > cc::MAX_FACES {
			return Err(DentErr::Full(format!("cell {i:?}: {} faces > {}", quads.len() + faces.len(), cc::MAX_FACES)));
		}
		let mut verts: Vec<u32> = Vec::new();
		let mut at: HashMap<u32, u8> = HashMap::new();
		let mut num = |w: u32, verts: &mut Vec<u32>| -> Result<u8, DentErr> {
			if let Some(&n) = at.get(&w) {
				return Ok(n);
			}
			if verts.len() >= MAX_CELL_VERTS {
				return Err(DentErr::Full(format!("cell {i:?}: more than {MAX_CELL_VERTS} vertices")));
			}
			verts.push(w);
			at.insert(w, (verts.len() - 1) as u8);
			Ok((verts.len() - 1) as u8)
		};
		let mut cf = Vec::with_capacity(quads.len() + faces.len());
		for (q, kind) in &quads {
			cf.push(CFace { v: [num(q[0], &mut verts)?, num(q[1], &mut verts)?, num(q[2], &mut verts)?], kind: *kind, quad: Some(num(q[3], &mut verts)?) });
		}
		for (f, kind) in &faces {
			cf.push(CFace { v: [num(f[0], &mut verts)?, num(f[1], &mut verts)?, num(f[2], &mut verts)?], kind: *kind, quad: None });
		}
		let cell = Cell { verts, faces: cf };
		if cell.qwc() > MAX_CELL_QWC {
			return Err(DentErr::Full(format!("cell {i:?}: {} qwords > {MAX_CELL_QWC}", cell.qwc())));
		}
		out.insert(i, cell.encode().map_err(DentErr::Bad)?);
	}
	Ok(out)
}

/// Packs triangles (stored order: vertex words, clockwise from above) that share an edge into quad records, so a cell keeps under
/// the game's face limit (`cc::MAX_FACES`). The game tests a record's halves (v0, v1, v2) and (v0, v2, q) as two independent
/// triangles [C R&C1 Aridia: the quad pass rewrites v1 := v2, v2 := q in the scratch copy, 0x201134..0x20115c (segment), the same
/// at 0x202154 (sphere) and 0x202f94], so a triangle (a, m, b) and one of the same surface byte holding the edge a -> b, (a, b, q)
/// rotated, make the record (a, m, b, q). Pairs in face order; returns the quads and the triangles left single.
fn pair(faces: Vec<([u32; 3], u8)>) -> (Vec<([u32; 4], u8)>, Vec<([u32; 3], u8)>) {
	let mut by_edge: HashMap<(u32, u32, u8), Vec<usize>> = HashMap::new();
	for (n, (f, k)) in faces.iter().enumerate() {
		for e in 0..3 {
			by_edge.entry((f[e], f[(e + 1) % 3], *k)).or_default().push(n);
		}
	}
	let mut used = vec![false; faces.len()];
	let (mut quads, mut single) = (Vec::new(), Vec::new());
	for n in 0..faces.len() {
		if used[n] {
			continue;
		}
		used[n] = true;
		let (f, k) = faces[n];
		let mate = (0..3).find_map(|r| {
			let (a, m, b) = (f[r], f[(r + 1) % 3], f[(r + 2) % 3]);
			let o = by_edge.get(&(a, b, k))?.iter().copied().find(|&o| !used[o])?;
			let g = faces[o].0;
			let j = (0..3).find(|&j| g[j] == a && g[(j + 1) % 3] == b)?;
			Some((o, [a, m, b, g[(j + 2) % 3]]))
		});
		match mate {
			Some((o, q)) => {
				used[o] = true;
				quads.push((q, k));
			}
			None => single.push((f, k)),
		}
	}
	(quads, single)
}

/// A word of a rewritten x-table: an original word (live ones rebased to `t_new`) or a rebuilt cell (its pool place comes later).
#[derive(Clone, Copy)]
enum XW {
	Word(u32),
	Cell(Idx),
}

/// One y-table entry of the new region: None = 0, `Orig(e)` = the original x-table at tree offset `e`, `New(x0, words)`.
enum Row {
	Orig(u32),
	New(i32, Vec<XW>),
}

/// The original tree's rows as the game reads them (ranges unsigned): z0 and per z (y0, x-table offsets) or None (empty z).
#[allow(clippy::type_complexity)]
fn rows_of(t: &[u8]) -> Option<(i32, Vec<Option<(i32, Vec<u32>)>>)> {
	let r16 = |o: usize| t.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize);
	let r32 = |o: usize| t.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
	let (z0, zn) = (r16(0)? as i32, r16(2)?);
	let mut zs = Vec::with_capacity(zn);
	for zi in 0..zn {
		let zo = r16(4 + 2 * zi)? * 4;
		if zo == 0 {
			zs.push(None);
			continue;
		}
		let (y0, yn) = (r16(zo)? as i32, r16(zo + 2)?);
		zs.push(Some((y0, (0..yn).map(|yi| r32(zo + 4 + 4 * yi)).collect::<Option<Vec<u32>>>()?)));
	}
	Some((z0, zs))
}

/// The x-table of changed row (`e` = its original x-table offset, 0 = none; `xs` = the row's rebuilt / removed cells).
fn new_row(tmem: &[u8], e: u32, xs: &[(i32, XW)], delta: u32) -> Result<Option<Row>, DentErr> {
	let r16 = |o: usize| tmem.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as i32);
	let r32 = |o: usize| tmem.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
	let mut x0 = 0;
	let mut ws: Vec<XW> = Vec::new();
	if e != 0 {
		let bad = || DentErr::Bad(format!("x-table {e:#x} does not read"));
		let (ox0, oxn) = (r16(e as usize).ok_or_else(bad)?, r16(e as usize + 2).ok_or_else(bad)? as usize);
		x0 = ox0;
		for xi in 0..oxn {
			ws.push(XW::Word(rebase::shifted(r32(e as usize + 4 + 4 * xi).ok_or_else(bad)?, delta)));
		}
	}
	for &(x, w) in xs {
		let inside = !ws.is_empty() && x >= x0 && x < x0 + ws.len() as i32;
		if !inside && !matches!(w, XW::Cell(_)) {
			continue;
		}
		if ws.is_empty() {
			x0 = x;
		}
		if x < x0 {
			let mut v = vec![XW::Word(0); (x0 - x) as usize];
			v.append(&mut ws);
			(ws, x0) = (v, x);
		}
		if x >= x0 + ws.len() as i32 {
			ws.resize((x - x0 + 1) as usize, XW::Word(0));
		}
		ws[(x - x0) as usize] = w;
	}
	Ok((!ws.is_empty()).then_some(Row::New(x0, ws)))
}

/// u16 range start and count as the game reads them.
fn range(v: i32, n: usize) -> Result<[u8; 4], DentErr> {
	if !(0..=0xffff).contains(&v) || n > 0xffff {
		return Err(DentErr::Bad(format!("tree index: range {v} + {n} out of the format")));
	}
	let (a, b) = ((v as u16).to_le_bytes(), (n as u16).to_le_bytes());
	Ok([a[0], a[1], b[0], b[1]])
}

/// Per z of the new head: its y0 and per y the entry (None = 0).
type Plan = Vec<Option<(i32, Vec<Option<Row>>)>>;

/// The rows of the new tree: the original ranges kept, widened where a rebuilt cell lies outside them.
fn plan_rows(tmem: &[u8], cells: &BTreeMap<Idx, Vec<u8>>, delta: u32) -> Result<(i32, Plan), DentErr> {
	let (oz0, ozs) = rows_of(tmem).ok_or_else(|| DentErr::Bad("tree rows do not read".into()))?;
	let mut changed: BTreeMap<(i32, i32), Vec<(i32, XW)>> = BTreeMap::new();
	for (i, b) in cells {
		changed.entry((i[2], i[1])).or_default().push((i[0], if b.is_empty() { XW::Word(0) } else { XW::Cell(*i) }));
	}
	let has_new = |xs: &Vec<(i32, XW)>| xs.iter().any(|(_, w)| matches!(w, XW::Cell(_)));
	let zs = ozs.len() as i32;
	let init = if zs > 0 { (oz0, oz0 + zs - 1) } else { (i32::MAX, i32::MIN) };
	let (z_lo, z_hi) = changed.iter().filter(|(_, xs)| has_new(xs)).fold(init, |(a, b), ((z, _), _)| (a.min(*z), b.max(*z)));
	if z_lo > z_hi {
		return Err(DentErr::Bad("empty tree".into()));
	}
	let mut plan: Plan = Vec::with_capacity((z_hi - z_lo + 1) as usize);
	for z in z_lo..=z_hi {
		let o = (z >= oz0 && z < oz0 + zs).then(|| ozs[(z - oz0) as usize].as_ref()).flatten();
		let init = o.map_or((i32::MAX, i32::MIN), |(y0, es)| (*y0, y0 + es.len() as i32 - 1));
		let ys = changed.iter().filter(|((cz, _), xs)| *cz == z && has_new(xs)).map(|((_, y), _)| *y);
		let (y_lo, y_hi) = ys.fold(init, |(a, b), y| (a.min(y), b.max(y)));
		if y_lo > y_hi {
			plan.push(None);
			continue;
		}
		let mut rows = Vec::with_capacity((y_hi - y_lo + 1) as usize);
		for y in y_lo..=y_hi {
			let e = o.and_then(|(y0, es)| (y >= *y0 && y < y0 + es.len() as i32).then(|| es[(y - y0) as usize])).unwrap_or(0);
			rows.push(match changed.get(&(z, y)) {
				Some(xs) => new_row(tmem, e, xs, delta)?,
				None => (e != 0).then_some(Row::Orig(e)),
			});
		}
		plan.push(Some((y_lo, rows)));
	}
	Ok((z_lo, plan))
}

/// The region for `t_new` (build 89 C, in-place rebase, `coll_rebase.rs`): the head and every y-table, the x-tables of the rows that
/// hold a rebuilt (or removed) cell, then the rebuilt cells. Every other y-table entry points at the ORIGINAL x-table (`tree + e`),
/// whose live words the RAM side shifts by `tree - t_new` (`coll_rebase::shift`). The original rows keep their ranges, so the
/// game's lookup answers as before for every cell not rebuilt. `tmem[0]` = the original tree (pristine).
fn layout(tmem: &[u8], idx: &BTreeMap<Idx, u32>, cells: &BTreeMap<Idx, Vec<u8>>, tree: u32, t_new: u32, cap: usize) -> Result<(Vec<u8>, usize), DentErr> {
	let delta = tree - t_new;
	let max_off = idx.values().map(|w| w >> 8).max().unwrap_or(0);
	if (delta as usize) <= cap || !rebase::fits(max_off, delta) {
		return Err(DentErr::Bad(format!("tree {tree:#x}: cells up to {max_off:#x} do not fit a base {delta:#x} lower")));
	}
	let (z_lo, plan) = plan_rows(tmem, cells, delta)?;
	let zn = plan.len();
	let mut index_len = (4 + 2 * zn).next_multiple_of(4);
	for (_, rows) in plan.iter().flatten() {
		index_len += 4 + 4 * rows.len();
		for r in rows.iter().flatten() {
			if let Row::New(_, ws) = r {
				index_len += 4 + 4 * ws.len();
			}
		}
	}
	let mut pool = index_len.next_multiple_of(16);
	let mut at: BTreeMap<Idx, u32> = BTreeMap::new();
	for (i, b) in cells.iter().filter(|(_, b)| !b.is_empty()) {
		at.insert(*i, (pool as u32) << 8 | (b.len() / 16) as u32);
		pool += b.len();
	}
	if pool > cap {
		return Err(DentErr::Full(format!("region {pool} bytes > {cap}")));
	}
	let mut b: Vec<u8> = Vec::with_capacity(pool);
	b.extend_from_slice(&range(z_lo, zn)?);
	b.resize((4 + 2 * zn).next_multiple_of(4), 0);
	let mut ytabs = Vec::new();
	for (k, p) in plan.iter().enumerate() {
		let Some((y_lo, rows)) = p else { continue };
		let zo = b.len();
		if zo / 4 > 0xffff {
			return Err(DentErr::Full(format!("region: a y-table at {zo:#x} past the z-table's reach")));
		}
		b[4 + 2 * k..][..2].copy_from_slice(&((zo / 4) as u16).to_le_bytes());
		b.extend_from_slice(&range(*y_lo, rows.len())?);
		b.resize(b.len() + 4 * rows.len(), 0);
		ytabs.push((zo, rows));
	}
	for (zo, rows) in ytabs {
		for (yi, r) in rows.iter().enumerate() {
			let e = match r {
				None => 0,
				Some(Row::Orig(e)) => e + delta,
				Some(Row::New(x0, ws)) => {
					let yo = b.len() as u32;
					b.extend_from_slice(&range(*x0, ws.len())?);
					for w in ws {
						let v = match w {
							XW::Word(v) => *v,
							XW::Cell(i) => at[i],
						};
						b.extend_from_slice(&v.to_le_bytes());
					}
					yo
				}
			};
			b[zo + 4 + 4 * yi..][..4].copy_from_slice(&e.to_le_bytes());
		}
	}
	debug_assert_eq!(b.len(), index_len);
	b.resize(index_len.next_multiple_of(16), 0);
	for c in cells.values() {
		b.extend_from_slice(c);
	}
	Ok((b, index_len))
}

/// The highest collision surface under world (x, y) between `z_top` and `z_bot` in the tree at `tree` (`mem[0]` = address `base`),
/// read the way the game reads it (lookup per cell of the column): (z, surface byte). Test and proof helper.
pub fn probe_down(mem: &[u8], base: u32, tree: u32, x: f32, y: f32, z_top: f32, z_bot: f32) -> Option<(f32, u8)> {
	let t = mem.get(tree.checked_sub(base)? as usize..)?;
	let (lx, ly) = (x as f64 * 16.0, y as f64 * 16.0);
	let c0 = cc::cell_of([lx.floor() as i64, ly.floor() as i64, (z_top as f64 * 64.0).floor() as i64]);
	let k1 = cc::cell_of([0, 0, (z_bot as f64 * 64.0).floor() as i64])[2];
	let mut best: Option<(f32, u8)> = None;
	for k in (k1..=c0[2]).rev() {
		let i = [c0[0], c0[1], k];
		let w = cc::lookup(t, i);
		if w >> 8 == 0 {
			continue;
		}
		let Ok(c) = Cell::decode(t.get((w >> 8) as usize..)?) else { continue };
		for (tri, kind, _) in c.triangles(i) {
			if nz(&tri) <= 0.0 || !inside_f(&tri, lx, ly) {
				continue;
			}
			let Some(pl) = Plane::of(&tri) else { continue };
			let z = (pl.z(lx, ly) / 64.0) as f32;
			if z <= z_top && z >= z_bot && best.is_none_or(|b| z > b.0) {
				best = Some((z, kind));
			}
		}
	}
	best
}

#[cfg(test)]
#[path = "coll_dent_tests.rs"]
pub(crate) mod tests;
