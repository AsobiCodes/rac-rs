//! [PC] Snow & sand, build 109 S: what the knee-deep snow layer leaves uncovered. The layer (layer_mesh.rs, layer.wgsl) raises every
//! listed snow triangle by the thickness; the only place it came down was the listed area's own boundary. A surface that is NOT snow
//! but lies on or just over the listed snow ground (Siberius's blue ice plates and low ice blocks over the snow terrain, a low tie
//! platform, any unlisted patch over a snow plane) was buried under it: the listed snow runs on under it, so no boundary is there
//! ([C] b109\handoff_S.md; [C] b109\handoff_S2.md: Siberius's plates are SHRUBS, they vanish with RAC_DRAWSKIP=shrub).
//! `Keep::find` / `add` take the up-facing faces of the level's other geometry (unlisted near terrain, world meshes, ties at LOD 0,
//! shrubs) that lie between `BELOW` under and `reach` over the listed snow under them; `Keep::factor` is 0 over
//! their footprint (seen from above) and rises to 1 at `TAPER_M` outside it, only for a ground point the face is that close above.
//! The layer multiplies its edge factor by it: a pure function of the point, so the crack-free mesh still agrees across every edge.
//! [b109 S3] Shrubs and ties give only flat faces with a covering texture (`pick`), shrubs only when the whole shrub is a low plate:
//! S2's every-shrub rule dug a pit round each plant, frost twig and crystal ([C] b109\S2\sheet_sib0310.jpg).
//! [b110 K] (review b109\review\RV109.md): a face only sharing an edge with the listed snow is no keep face (`PULL_M`, m1); the
//! factor gates on the face's height at its point nearest p (`near_xy`, m2); a bottom face inside a closed piece is none
//! (`closed_under`, m4); faces are taken up to the deepest snow option and cleared only within the depth in force (`factor_at`), and
//! a tie the game moves or hides gives none while it does (`set_tie`, m5). R&C1's placed mobies never come here (mod.rs `collect`,
//! M1: they stand at their load pose; ground_src.rs clears the layer round the ones that stand still).
//! [b111 K2] (review b110\review\RV110.md): `closed_under` counts only covering faces welded to the face's own part of the piece
//! (`Welded`, m1: a separate roof sheet, decal or leaf layer is no lid); the height gate in `factor_at` is soft (`GATE_SOFT`, m3);
//! picked faces are tested by `keeps` once (`add_kept`, n1).
//! [b112 K3] (review b111\review\RV111.md): the weld doc says what the grid does (`WELD_M`, n1); the height gate's under side no
//! longer reaches past -`BELOW` (`UNDER_SOFT`, n2).
//! [b112 K3b] (RV111): `closed_under` drops a face only inside a CLOSED welded part (m2: a hut with a doorway keeps its floor);
//! the part grid and `SnowOcc` (pieces nowhere near the snow are skipped before their faces are read) cut the keep set's time (m3).
use super::surface::{up_facing, Surface};
use crate::ground_rows::GroundKind;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};

/// [b109 S2] The lookup grid's hasher: `factor` runs once per layer anchor (~100k per build), and the default SipHash lookup made
/// the layer worker ~65 % slower on Siberius (build 108 14 ms -> S 23 ms per build). Cell keys are small integers: a multiply mix.
#[derive(Default)]
struct CellHash(u64);

impl Hasher for CellHash {
	fn finish(&self) -> u64 {
		self.0
	}
	fn write(&mut self, b: &[u8]) {
		for &x in b {
			self.write_u64(x as u64);
		}
	}
	fn write_i32(&mut self, v: i32) {
		self.write_u64(v as u32 as u64);
	}
	fn write_u64(&mut self, v: u64) {
		self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
	}
}

/// A kept face this far (m) under the listed snow still counts (a patch in the ground's own plane).
pub const BELOW: f32 = 0.05;
/// Over the layer's thickness, a face this much higher (m) is still buried (puff noise 0.02 x 2 + rim 0.08, layer.rs `uniform`).
pub const OVER: f32 = 0.15;
/// The taper (m) from a kept face's outline to the full layer (the clear discs' `CLEAR_TAPER`).
pub const TAPER_M: f32 = 0.4;
/// Lookup cell side (m).
const CELL: f32 = 1.0;
/// The most cells one face may touch (a bigger face is kept out: none of the level's low faces is that large).
const MAX_CELLS: i64 = 4096;
/// [b110 K] m1: `keeps` tests each corner this far (m, seen from above) in toward the face's centre: a face lying over the listed
/// snow passes, a face only sharing an edge or a corner with it does not (build 109 kept the rock / ice faces along every snow
/// border, and their taper times the boundary's thinned the rim: 0.074 -> 0.012 at 0.1 m).
pub const PULL_M: f32 = 0.08;
/// [b110 K] m5: `Keep::set_tie` bits: the game moved the tie off its file place (`Gpu::move_tie`), the game hides it (`hide_tie`).
pub const TIE_MOVED: u8 = 1;
pub const TIE_HIDDEN: u8 = 2;
/// A kept face that is no tie's.
const NO_TIE: u32 = u32::MAX;
/// The `ties` bit of a tie that gave keep faces (only those switch the layer).
const TIE_HAS: u8 = 0x80;
/// [b110 K] m4: heights closer than this (m) are one crossing (a double-sided sheet, a face's own back twin).
const SAME_Z: f32 = 0.002;
/// [b111 K2] m1: the weld grid (m) of a piece's vertices (`Welded`). [b112 K3] n1: positions that ROUND to the same point of this
/// grid are one vertex (bitwise-equal duplicates, UV splits, always are); two positions closer than this can still lie across a
/// rounding boundary and stay apart (rare: a closed piece links through its other corners).
const WELD_M: f32 = 0.001;
/// [b111 K2] m3: the height gate's soft band (m): a kept face's clearing fades out over this much just under `reach`, so the snow
/// beside a sloped kept face has no step where the face's height crosses the gate.
pub const GATE_SOFT: f32 = 0.1;
/// [b112 K3] n2: the under side's band (m), INSIDE the gate: a face `BELOW` under the ground point clears nothing, from
/// -`BELOW` + this on fully (build 111 eased from -`BELOW` - `GATE_SOFT`, clearing ground up to 15 cm over a sunk face).
pub const UNDER_SOFT: f32 = 0.025;

/// [b109 S3] A shrub / tie face is a keep source only when it lies flat (unit normal |z| over this, ~26 degrees) ...
pub const FLAT_NZ: f32 = 0.9;
/// ... and its texture covers: under this share of its texels is clear (alpha under half the texture's highest alpha). Cut-out
/// leaves and frost twigs are mostly clear texels: snow lies between their leaves, so no pit is dug round a plant.
pub const CLEAR_SHARE: f32 = 0.3;
/// A shrub is a plate only when it is low: its height (m) at most this, or `PLATE_DZ_SHARE` of its width if that is more ...
pub const PLATE_DZ: f32 = 0.4;
pub const PLATE_DZ_SHARE: f32 = 0.25;
/// ... and its flat covering faces cover at least this much ground (m2, seen from above): a plate, not a pebble or a leaf.
pub const PLATE_AREA: f32 = 0.25;

/// [b109 S3] What one shrub (or tie) gives the keep: `Plate` = its flat covering faces; the rest give nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Pick {
	Plate,
	/// No covering texture among its flat faces (leaves, twigs).
	Cutout,
	/// No flat face at all.
	Tilted,
	/// Higher than a plate (ice crystals, plants, rocks).
	Tall,
	/// Flat and covering, but under `PLATE_AREA`.
	Small,
}

/// Unit normal's |z| of a face (0 for a degenerate one).
pub fn flat_nz(p: &[[f32; 3]; 3]) -> f32 {
	let (u, v) = ([0, 1, 2].map(|j| p[1][j] - p[0][j]), [0, 1, 2].map(|j| p[2][j] - p[0][j]));
	let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
	let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
	if len > 1e-12 && len.is_finite() { (n[2] / len).abs() } else { 0.0 }
}

/// A face's area seen from above (m2).
pub fn area_xy(p: &[[f32; 3]; 3]) -> f32 {
	0.5 * ((p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[1][1] - p[0][1]) * (p[2][0] - p[0][0])).abs()
}

/// The share of clear texels (alpha under half the highest alpha; 1 for an empty or all-clear texture).
pub fn clear_share(rgba: &[[u8; 4]]) -> f32 {
	let top = rgba.iter().map(|p| p[3]).max().unwrap_or(0);
	if top == 0 {
		return 1.0;
	}
	rgba.iter().filter(|p| (p[3] as u16) * 2 < top as u16).count() as f32 / rgba.len() as f32
}

/// [b110 K] m4: whether flat face `f` is a bottom face inside its closed piece (`piece`: all the piece's faces, `w`: their welded
/// parts, `Welded::build` on the same `piece`): straight up from its centre the piece is crossed an odd number of times (distinct
/// heights: a double-sided sheet counts once). A slab's or a pillar's floor face resting on the snow is no keep face, its top is; a
/// floor under a closed roof slab sees two crossings (kept). Either winding (retail pieces may be double-sided), so no normal test.
/// [b111 K2] m1: only covering faces (`.1`) of the face's own welded part count: a slab's top reaches its bottom through the side
/// walls, while a separate roof sheet, a decal / cut-out sheet a few mm over a plate or leaves over a base are no lid (build 110
/// counted every face of the piece and dropped those plates). A face that is no vertex set of `w` is never a bottom.
/// [b112 K3b] m2: only when the face's own part is CLOSED (`Welded::build`: every edge of its distinct faces used twice or more):
/// a welded hut with a doorway or a window keeps its floor under a welded roof (build 111 saw 1 crossing and dropped it), an open
/// shell never drops a plate. m3: the candidate faces come from the part grid's cell under the centre (only covering faces of
/// closed parts; the same answer as testing every face of the piece), heights in a reused buffer. `w` must be built on `piece`.
pub fn closed_under(f: &[[f32; 3]; 3], piece: &[([[f32; 3]; 3], bool)], w: &mut Welded) -> bool {
	let Some(own) = w.part(f) else { return false };
	if w.open.get(own as usize).is_none_or(|&o| o) {
		return false;
	}
	let c = [0, 1, 2].map(|j| (f[0][j] + f[1][j] + f[2][j]) / 3.0);
	let mut hs = std::mem::take(&mut w.hs);
	hs.clear();
	for &i in w.cell_faces([c[0], c[1]]) {
		if w.face_part[i as usize] != own {
			continue;
		}
		if let Some(z) = piece.get(i as usize).and_then(|g| z_at(&g.0, [c[0], c[1]])).filter(|&z| z > c[2] + SAME_Z) {
			hs.push(z);
		}
	}
	hs.sort_by(f32::total_cmp);
	hs.dedup_by(|a, b| *a - *b <= SAME_Z);
	let odd = hs.len() % 2 == 1;
	w.hs = hs;
	odd
}

/// [b112 K3b] m3: the most cells per axis of a piece's part grid (`Welded::build`).
const PART_GRID_MAX: usize = 64;

/// [b111 K2] m1: the welded parts of one piece: faces that share a vertex position (within `WELD_M`) are one part, through any
/// chain of faces. Buffers are kept between pieces (`build` clears them). [b112 K3b] m2: per part whether it is closed (`open`);
/// m3: per face its part (`face_part`) and a grid (CSR, `start` / `items`) of the covering faces of closed parts.
#[derive(Default)]
pub struct Welded {
	key: HashMap<(i32, i32, i32), u32, BuildHasherDefault<CellHash>>,
	root: Vec<u32>,
	/// Per face of the piece (same order): its corners' welded vertex ids.
	ids: Vec<[u32; 3]>,
	/// Per face of the piece: its part (the root of its corners).
	face_part: Vec<u32>,
	/// Per vertex id (read at a root): the part has an edge used by one distinct face only.
	open: Vec<bool>,
	/// Scratch: the distinct non-degenerate faces (sorted id triples) and their edges.
	uniq: Vec<[u32; 3]>,
	edges: Vec<(u32, u32)>,
	/// The part grid: origin, 1 / cell side, cells per axis, CSR offsets and face indices.
	g_lo: [f32; 2],
	g_inv: [f32; 2],
	g_n: [usize; 2],
	start: Vec<u32>,
	items: Vec<u32>,
	/// Scratch: `closed_under`'s heights.
	hs: Vec<f32>,
}

fn weld_key(v: [f32; 3]) -> (i32, i32, i32) {
	let q = |x: f32| (x / WELD_M).round() as i32;
	(q(v[0]), q(v[1]), q(v[2]))
}

/// A face's xy box.
fn box_xy(p: &[[f32; 3]; 3]) -> ([f32; 2], [f32; 2]) {
	let lo = [0, 1].map(|j| p[0][j].min(p[1][j]).min(p[2][j]));
	let hi = [0, 1].map(|j| p[0][j].max(p[1][j]).max(p[2][j]));
	(lo, hi)
}

impl Welded {
	/// The parts of `piece`'s faces, whether each part is closed, and the grid of the closed parts' covering faces.
	pub fn build(&mut self, piece: &[([[f32; 3]; 3], bool)]) {
		self.key.clear();
		self.root.clear();
		self.ids.clear();
		for g in piece {
			let ids = g.0.map(|v| self.id(v));
			self.union(ids[0], ids[1]);
			self.union(ids[0], ids[2]);
			self.ids.push(ids);
		}
		for i in 0..self.root.len() {
			self.root[i] = self.find(i as u32);
		}
		self.face_part.clear();
		let root = &self.root;
		self.face_part.extend(self.ids.iter().map(|t| root[t[0] as usize]));
		self.mark_open();
		self.build_grid(piece);
	}

	/// [b112 K3b] m2: `open` per part: the distinct faces (a back twin is the same face) with three distinct welded corners; an
	/// edge used by only one of them opens its part (a doorway, a window, a sheet's rim).
	fn mark_open(&mut self) {
		self.uniq.clear();
		for t in &self.ids {
			let mut s = *t;
			s.sort_unstable();
			if s[0] != s[1] && s[1] != s[2] {
				self.uniq.push(s);
			}
		}
		self.uniq.sort_unstable();
		self.uniq.dedup();
		self.edges.clear();
		for s in &self.uniq {
			self.edges.extend([(s[0], s[1]), (s[0], s[2]), (s[1], s[2])]);
		}
		self.edges.sort_unstable();
		self.open.clear();
		self.open.resize(self.root.len(), false);
		let mut i = 0;
		while i < self.edges.len() {
			let mut j = i + 1;
			while j < self.edges.len() && self.edges[j] == self.edges[i] {
				j += 1;
			}
			if j - i == 1 {
				let r = self.root[self.edges[i].0 as usize];
				self.open[r as usize] = true;
			}
			i = j;
		}
		// A part with no distinct face at all (only degenerate ones) has nothing above anything: open.
		let mut has = std::mem::take(&mut self.hs);
		has.clear();
		has.resize(self.root.len(), 0.0);
		for s in &self.uniq {
			has[self.root[s[0] as usize] as usize] = 1.0;
		}
		for (r, h) in has.iter().enumerate() {
			if *h == 0.0 {
				self.open[r] = true;
			}
		}
		self.hs = has;
	}

	/// [b112 K3b] m3: whether face `i` goes into the grid: covering, of a closed part.
	fn gridded(&self, piece: &[([[f32; 3]; 3], bool)], i: usize) -> bool {
		piece[i].1 && !self.open[self.face_part[i] as usize]
	}

	/// The cell range of an xy box (clamped to the grid).
	fn cells_of(&self, lo: [f32; 2], hi: [f32; 2]) -> ([usize; 2], [usize; 2]) {
		let c = |v: f32, j: usize| (((v - self.g_lo[j]) * self.g_inv[j]).floor().max(0.0) as usize).min(self.g_n[j] - 1);
		([c(lo[0], 0), c(lo[1], 1)], [c(hi[0], 0), c(hi[1], 1)])
	}

	/// [b112 K3b] m3: the grid (`g` = ceil(sqrt(m)) per axis, 1..`PART_GRID_MAX`) over the gridded faces' boxes, each padded by
	/// 1e-3 m + 1e-4 x the grid's extent: a point `z_at` finds inside a face (edge tolerance 1e-5) lies in that face's cells.
	fn build_grid(&mut self, piece: &[([[f32; 3]; 3], bool)]) {
		self.start.clear();
		self.items.clear();
		let (mut lo, mut hi, mut m) = ([f32::MAX; 2], [f32::MIN; 2], 0usize);
		for i in 0..piece.len() {
			if self.gridded(piece, i) {
				let (a, b) = box_xy(&piece[i].0);
				for j in 0..2 {
					(lo[j], hi[j]) = (lo[j].min(a[j]), hi[j].max(b[j]));
				}
				m += 1;
			}
		}
		if m == 0 || !lo.iter().chain(hi.iter()).all(|v| v.is_finite()) {
			self.g_n = [1, 1];
			self.g_lo = [0.0; 2];
			self.g_inv = [0.0; 2];
			self.start.extend([0, 0]);
			if m > 0 {
				// A non-finite corner: one cell holding every gridded face (the plain scan of build 111).
				for i in 0..piece.len() {
					if self.gridded(piece, i) {
						self.items.push(i as u32);
					}
				}
				self.start[1] = self.items.len() as u32;
			}
			return;
		}
		let pad = 1e-3 + 1e-4 * (hi[0] - lo[0]).max(hi[1] - lo[1]);
		let g = ((m as f32).sqrt().ceil() as usize).clamp(1, PART_GRID_MAX);
		self.g_n = [g, g];
		self.g_lo = [lo[0] - pad, lo[1] - pad];
		self.g_inv = [0, 1].map(|j| {
			let ext = hi[j] - lo[j] + 2.0 * pad;
			if ext > 0.0 { g as f32 / ext } else { 0.0 }
		});
		self.start.resize(g * g + 1, 0);
		for pass in 0..2 {
			for i in 0..piece.len() {
				if !self.gridded(piece, i) {
					continue;
				}
				let (a, b) = box_xy(&piece[i].0);
				let (c0, c1) = self.cells_of([a[0] - pad, a[1] - pad], [b[0] + pad, b[1] + pad]);
				for y in c0[1]..=c1[1] {
					for x in c0[0]..=c1[0] {
						let k = y * g + x;
						if pass == 0 {
							self.start[k + 1] += 1;
						} else {
							self.items[self.start[k] as usize] = i as u32;
							self.start[k] += 1;
						}
					}
				}
			}
			if pass == 0 {
				for k in 0..g * g {
					self.start[k + 1] += self.start[k];
				}
				self.items.resize(self.start[g * g] as usize, 0);
			}
		}
		// The fill pass moved each `start[k]` to its cell's end (= the next cell's start): shift the offsets one cell back.
		for k in (1..=g * g).rev() {
			self.start[k] = self.start[k - 1];
		}
		self.start[0] = 0;
	}

	/// [b112 K3b] m3: the gridded faces of the cell holding `p` (xy; a non-finite coordinate clamps to an edge cell).
	fn cell_faces(&self, p: [f32; 2]) -> &[u32] {
		if self.start.len() < 2 {
			return &[];
		}
		let (c, _) = self.cells_of(p, p);
		let k = c[1] * self.g_n[0] + c[0];
		&self.items[self.start[k] as usize..self.start[k + 1] as usize]
	}

	fn id(&mut self, v: [f32; 3]) -> u32 {
		let root = &mut self.root;
		*self.key.entry(weld_key(v)).or_insert_with(|| {
			root.push(root.len() as u32);
			(root.len() - 1) as u32
		})
	}

	fn find(&mut self, mut i: u32) -> u32 {
		while self.root[i as usize] != i {
			let up = self.root[self.root[i as usize] as usize];
			self.root[i as usize] = up;
			i = up;
		}
		i
	}

	fn union(&mut self, a: u32, b: u32) {
		let (a, b) = (self.find(a), self.find(b));
		if a != b {
			self.root[a.max(b) as usize] = a.min(b);
		}
	}

	/// The part face `f` belongs to (its first corner's; None when that position is no vertex of the built piece).
	pub fn part(&self, f: &[[f32; 3]; 3]) -> Option<u32> {
		self.key.get(&weld_key(f[0])).map(|&i| self.root[i as usize])
	}
}

/// The height of triangle `t`'s plane at (x, y) when that point lies in its outline seen from above (edges included); None outside
/// it or for a standing face.
fn z_at(t: &[[f32; 3]; 3], p: [f32; 2]) -> Option<f32> {
	let (e1, e2) = ([t[1][0] - t[0][0], t[1][1] - t[0][1]], [t[2][0] - t[0][0], t[2][1] - t[0][1]]);
	let d = e1[0] * e2[1] - e1[1] * e2[0];
	if d.abs() < 1e-8 || !d.is_finite() {
		return None;
	}
	let q = [p[0] - t[0][0], p[1] - t[0][1]];
	let w1 = (q[0] * e2[1] - q[1] * e2[0]) / d;
	let w2 = (e1[0] * q[1] - e1[1] * q[0]) / d;
	let w0 = 1.0 - w1 - w2;
	const E: f32 = -1e-5;
	(w0 >= E && w1 >= E && w2 >= E).then(|| w0 * t[0][2] + w1 * t[1][2] + w2 * t[2][2])
}

/// [b109 S3] The keep faces of one piece: `faces` with whether each one's texture covers (`clear_share` < `CLEAR_SHARE`). The
/// flat covering faces; for a shrub (`shrub`) only when the whole piece is a plate (low, `PLATE_AREA` of them). A tie gives its
/// flat covering faces whatever its shape (a low platform of a tall building). The faces go into `out` (cleared first).
pub fn pick(faces: &[([[f32; 3]; 3], bool)], shrub: bool, out: &mut Vec<[[f32; 3]; 3]>) -> Pick {
	out.clear();
	let flat = || faces.iter().filter(|f| flat_nz(&f.0) > FLAT_NZ);
	if flat().next().is_none() {
		return Pick::Tilted;
	}
	out.extend(flat().filter(|f| f.1).map(|f| f.0));
	if out.is_empty() {
		return Pick::Cutout;
	}
	if !shrub {
		return Pick::Plate;
	}
	let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
	for v in faces.iter().flat_map(|f| f.0.iter()) {
		for j in 0..3 {
			(lo[j], hi[j]) = (lo[j].min(v[j]), hi[j].max(v[j]));
		}
	}
	let wide = (hi[0] - lo[0]).max(hi[1] - lo[1]);
	let r = if hi[2] - lo[2] > PLATE_DZ.max(PLATE_DZ_SHARE * wide) {
		Pick::Tall
	} else if out.iter().map(area_xy).sum::<f32>() < PLATE_AREA {
		Pick::Small
	} else {
		return Pick::Plate;
	};
	out.clear();
	r
}

/// The kept faces and their lookup grid (each face in every cell its box grown by `TAPER_M` touches).
#[derive(Default)]
pub struct Keep {
	faces: Vec<Face>,
	cells: HashMap<(i32, i32), Vec<u32>, BuildHasherDefault<CellHash>>,
	/// A face this high (m) over the listed snow is taken (`find` / `add`). [b110 K] m5: the deepest snow option + `OVER`, so a
	/// deeper snow chosen later in the Options finds its faces; `factor_at` clears only within the depth in force.
	pub reach: f32,
	/// [b110 K] m5: the reach `factor` clears within (`snow_depth_m` + `OVER` at the scene build; the layer worker passes the
	/// depth in force to `factor_at`).
	live: f32,
	/// [b110 K] m5: per tie index `TIE_MOVED` / `TIE_HIDDEN` (`set_tie`); a tie with a bit set gives no keep face.
	ties: Vec<AtomicU8>,
	/// Bumped whenever a tie's keep faces come or go (the layer is built again).
	stamp: AtomicU32,
}

#[derive(Clone, Copy, Debug)]
struct Face {
	p: [[f32; 3]; 3],
	zlo: f32,
	zhi: f32,
	/// The tie index it came from (`NO_TIE`: terrain / world / shrub).
	tie: u32,
}

fn cell(x: f32, y: f32) -> (i32, i32) {
	((x / CELL).floor() as i32, (y / CELL).floor() as i32)
}

/// [b110 K] m2: horizontal distance from `p` to triangle `t` (0 inside, either winding) and the triangle's height at its point
/// nearest `p` (inside: its plane's height at p).
fn near_xy(t: &[[f32; 3]; 3], p: [f32; 2]) -> (f32, f32) {
	if let Some(z) = z_at(t, p) {
		return (0.0, z);
	}
	let mut best = (f32::MAX, t[0][2]);
	for e in 0..3 {
		let (a, b) = (t[e], t[(e + 1) % 3]);
		let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
		let l2 = dx * dx + dy * dy;
		let s = if l2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
		let d = (a[0] + dx * s - p[0]).hypot(a[1] + dy * s - p[1]);
		if d < best.0 {
			best = (d, a[2] + (b[2] - a[2]) * s);
		}
	}
	best
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
	let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
	t * t * (3.0 - 2.0 * t)
}

/// The `ties` index of tie `tie` (`NO_TIE`: none, or one past u32).
fn tie_id(tie: Option<usize>) -> u32 {
	tie.and_then(|t| u32::try_from(t).ok()).filter(|&t| t != NO_TIE).unwrap_or(NO_TIE)
}

/// [b111 K2] m3: how much a kept face `dz` (m) over a ground point clears it: 1 within -`BELOW` + `UNDER_SOFT`..`reach` -
/// `GATE_SOFT`, easing to 0 at -`BELOW` and at `reach` (the band is at most half of `reach`, none at `reach` <= 0: no division
/// by 0). [b112 K3] n2: the under side eases inside the gate (nothing under -`BELOW`).
fn height_weight(dz: f32, reach: f32) -> f32 {
	let under = smoothstep(-BELOW, -BELOW + UNDER_SOFT, dz);
	let soft = GATE_SOFT.min(0.5 * reach.max(0.0));
	let over = if dz > reach {
		0.0
	} else if dz <= reach - soft {
		1.0
	} else {
		1.0 - smoothstep(reach - soft, reach, dz)
	};
	under * over
}

impl Keep {
	/// The kept faces among `faces` over `surf`'s listed snow: up-facing, and one corner or the centre over listed snow by
	/// -`BELOW`..`reach` (`Surface::under_tri`: the highest listed triangle at most 0.6 m over the point, 1.5 m under it).
	pub fn find(surf: &Surface, reach: f32, faces: impl Iterator<Item = [[f32; 3]; 3]>) -> Keep {
		let mut k = Keep::new(reach, reach);
		k.add(surf, faces);
		k
	}

	/// [b110 K] m5: an empty Keep that takes faces up to `reach` over the snow and clears within `live` (at most `reach`).
	pub fn new(live: f32, reach: f32) -> Keep {
		Keep { reach: reach.max(live), live, ..Keep::default() }
	}

	/// [b109 S2] `find` for one more source: keeps the faces of `faces` that pass `keeps` (at this Keep's `reach`); how many.
	pub fn add(&mut self, surf: &Surface, faces: impl Iterator<Item = [[f32; 3]; 3]>) -> usize {
		if surf.is_empty() {
			return 0;
		}
		let reach = self.reach;
		self.push_all(faces.filter(|p| Keep::keeps(surf, reach, p)), NO_TIE)
	}

	/// [b111 K2] n1: keeps `faces` that already passed `keeps` at this Keep's `reach` (no second test; build 110's `add_tie` /
	/// `add` ran it again for every picked face); `tie`: their tie index ([b110 K] m5: `set_tie` switches them off and on), None
	/// for a shrub. How many.
	pub fn add_kept(&mut self, faces: impl Iterator<Item = [[f32; 3]; 3]>, tie: Option<usize>) -> usize {
		self.push_all(faces, tie_id(tie))
	}

	fn push_all(&mut self, faces: impl Iterator<Item = [[f32; 3]; 3]>, tie: u32) -> usize {
		let n = self.faces.len();
		for p in faces {
			self.push(p, tie);
		}
		self.faces.len() - n
	}

	/// `find`'s test of one face: up-facing, and its centre or one corner pulled `PULL_M` in toward it over listed snow by
	/// -`BELOW`..`reach` ([b110 K] m1: a face only sharing an edge or a corner with the snow is not over it).
	pub fn keeps(surf: &Surface, reach: f32, p: &[[f32; 3]; 3]) -> bool {
		if !p.iter().flatten().all(|v| v.is_finite()) || !up_facing(p) {
			return false;
		}
		let c = [0, 1, 2].map(|j| (p[0][j] + p[1][j] + p[2][j]) / 3.0);
		let pull = |v: [f32; 3]| {
			let d = (c[0] - v[0]).hypot(c[1] - v[1]);
			let s = if d > PULL_M { PULL_M / d } else { 1.0 };
			[0, 1, 2].map(|j| v[j] + (c[j] - v[j]) * s)
		};
		let over = |q: [f32; 3]| matches!(surf.under_tri(q), Some((t, z)) if t.kind == GroundKind::Snow && q[2] - z >= -BELOW && q[2] - z <= reach);
		[c].into_iter().chain(p.iter().map(|&v| pull(v))).any(over)
	}

	/// [b110 K] m5: tie `i`'s `bit` (`TIE_MOVED` / `TIE_HIDDEN`) on or off; true when its keep faces came or went (`stamp` bumped:
	/// the layer is built again). A tie with no keep face costs nothing.
	pub fn set_tie(&self, i: usize, bit: u8, on: bool) -> bool {
		let bit = bit & !TIE_HAS;
		let Some(a) = self.ties.get(i).filter(|a| a.load(Ordering::Relaxed) & TIE_HAS != 0) else { return false };
		let old = (if on { a.fetch_or(bit, Ordering::Relaxed) } else { a.fetch_and(!bit, Ordering::Relaxed) }) & !TIE_HAS;
		let new = if on { old | bit } else { old & !bit };
		if (old == 0) == (new == 0) {
			return false;
		}
		self.stamp.fetch_add(1, Ordering::Relaxed);
		true
	}

	/// How often a tie's keep faces came or went (`set_tie`).
	pub fn stamp(&self) -> u32 {
		self.stamp.load(Ordering::Relaxed)
	}

	/// The reach `factor` clears within (the snow depth at the scene build + `OVER`).
	pub fn live(&self) -> f32 {
		self.live
	}

	fn push(&mut self, p: [[f32; 3]; 3], tie: u32) {
		let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
		for v in &p {
			for j in 0..3 {
				(lo[j], hi[j]) = (lo[j].min(v[j]), hi[j].max(v[j]));
			}
		}
		let (c0, c1) = (cell(lo[0] - TAPER_M, lo[1] - TAPER_M), cell(hi[0] + TAPER_M, hi[1] + TAPER_M));
		if (c1.0 as i64 - c0.0 as i64 + 1) * (c1.1 as i64 - c0.1 as i64 + 1) > MAX_CELLS {
			return;
		}
		let id = self.faces.len() as u32;
		self.faces.push(Face { p, zlo: lo[2], zhi: hi[2], tie });
		if tie != NO_TIE && self.ties.len() <= tie as usize {
			self.ties.resize_with(tie as usize + 1, AtomicU8::default);
		}
		if let Some(a) = self.ties.get(tie as usize) {
			a.fetch_or(TIE_HAS, Ordering::Relaxed);
		}
		for y in c0.1..=c1.1 {
			for x in c0.0..=c1.0 {
				self.cells.entry((x, y)).or_default().push(id);
			}
		}
	}

	pub fn len(&self) -> usize {
		self.faces.len()
	}

	pub fn is_empty(&self) -> bool {
		self.faces.is_empty()
	}

	/// The layer's keep factor at ground point `p` for the reach at the scene build (`factor_at`).
	pub fn factor(&self, p: [f32; 3]) -> f32 {
		self.factor_at(p, self.live)
	}

	/// The layer's keep factor at ground point `p`: 0 under a kept face whose height at its point nearest p ([b110 K] m2; build
	/// 109 took its whole z range) lies -`BELOW`..`reach` (at most `self.reach`) over p, rising to 1 at `TAPER_M` outside its
	/// outline; 1 away from every kept face. A moved / hidden tie's faces are skipped (`set_tie`). [b111 K2] m3: the height gate is
	/// soft (`height_weight`): a face whose height near p lies in the `GATE_SOFT` band clears in part, so the taper beside a sloped
	/// face has no step where its height crosses the gate (build 110: 0 / smoothstep(d) -> 1 in one tessellation cell).
	pub fn factor_at(&self, p: [f32; 3], reach: f32) -> f32 {
		let reach = reach.min(self.reach);
		let mut f = 1.0f32;
		for &i in self.cells.get(&cell(p[0], p[1])).into_iter().flatten() {
			let t = &self.faces[i as usize];
			if t.zhi - p[2] < -BELOW || t.zlo - p[2] > reach {
				continue;
			}
			if t.tie != NO_TIE && self.ties.get(t.tie as usize).is_some_and(|a| a.load(Ordering::Relaxed) & !TIE_HAS != 0) {
				continue;
			}
			let (d, z) = near_xy(&t.p, [p[0], p[1]]);
			let w = height_weight(z - p[2], reach);
			if w <= 0.0 {
				continue;
			}
			f = f.min(1.0 - (1.0 - smoothstep(0.0, TAPER_M, d)) * w);
			if f <= 0.0 {
				break;
			}
		}
		f
	}

	/// The kept faces' centres within `r` m (x, y) of `at` (RAC_SNOW_LOG lines, tests).
	pub fn near(&self, at: [f32; 3], r: f32) -> usize {
		self.faces.iter().filter(|t| {
			let c = [0, 1].map(|j| (t.p[0][j] + t.p[1][j] + t.p[2][j]) / 3.0);
			(c[0] - at[0]).hypot(c[1] - at[1]) <= r
		}).count()
	}
}

/// [b112 K3b] m3: `SnowOcc`'s cell side (m) and the most cells per axis (a bigger level gets bigger cells).
const OCC_CELL: f32 = 8.0;
const OCC_MAX: usize = 512;

/// [b112 K3b] m3: where the listed snow is, per `OCC_CELL` cell (x, y): the z range of the snow triangles touching it (boxes
/// padded). `may` answers whether a piece's box can hold a face `Keep::keeps` takes; the tie / shrub pass skips the rest before
/// reading their faces (build 111 read and tested every face of every piece of the level). An exact superset of `keeps`: its
/// test points lie in the face's box, the snow triangle `Surface::under_tri` finds contains the point (edge tolerance 1e-4) and
/// its height there lies in the triangle's z range (+- 2e-4 of it), and the point lies -`BELOW`..`reach` over that height.
pub struct SnowOcc {
	o: [f32; 2],
	s: f32,
	n: [usize; 2],
	/// Per cell (row-major) the padded (low, high) snow z; low > high: no snow.
	z: Vec<(f32, f32)>,
}

impl SnowOcc {
	pub fn new(surf: &Surface) -> SnowOcc {
		let boxes = || {
			surf.tris.iter().filter(|t| t.kind == GroundKind::Snow && t.p.iter().flatten().all(|v| v.is_finite())).map(|t| {
				let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
				for v in &t.p {
					for j in 0..3 {
						(lo[j], hi[j]) = (lo[j].min(v[j]), hi[j].max(v[j]));
					}
				}
				let pxy = 0.01 + 1e-3 * (hi[0] - lo[0]).max(hi[1] - lo[1]);
				let pz = 0.05 + 1e-3 * (hi[2] - lo[2]);
				([lo[0] - pxy, lo[1] - pxy, lo[2] - pz], [hi[0] + pxy, hi[1] + pxy, hi[2] + pz])
			})
		};
		let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
		for (a, b) in boxes() {
			for j in 0..2 {
				(lo[j], hi[j]) = (lo[j].min(a[j]), hi[j].max(b[j]));
			}
		}
		if !(lo[0] <= hi[0] && lo[1] <= hi[1]) {
			return SnowOcc { o: [0.0; 2], s: OCC_CELL, n: [0, 0], z: Vec::new() };
		}
		let s = OCC_CELL.max((hi[0] - lo[0]).max(hi[1] - lo[1]) / OCC_MAX as f32);
		let n = [0, 1].map(|j| (((hi[j] - lo[j]) / s).floor() as usize + 1).min(OCC_MAX + 1));
		let mut occ = SnowOcc { o: lo, s, n, z: vec![(f32::MAX, f32::MIN); n[0] * n[1]] };
		for (a, b) in boxes() {
			let (c0, c1) = (occ.cell(a), occ.cell(b));
			for y in c0[1]..=c1[1] {
				for x in c0[0]..=c1[0] {
					let z = &mut occ.z[y * n[0] + x];
					(z.0, z.1) = (z.0.min(a[2]), z.1.max(b[2]));
				}
			}
		}
		occ
	}

	/// The cell holding xy of `p`, clamped to the grid.
	fn cell(&self, p: [f32; 3]) -> [usize; 2] {
		[0, 1].map(|j| (((p[j] - self.o[j]) / self.s).floor().max(0.0) as usize).min(self.n[j] - 1))
	}

	/// Whether a face within the box `lo`..`hi` can lie -`BELOW`..`reach` over listed snow under it (false: none can).
	pub fn may(&self, lo: [f32; 3], hi: [f32; 3], reach: f32) -> bool {
		if self.z.is_empty() || !(lo[0] <= hi[0] && lo[1] <= hi[1] && lo[2] <= hi[2]) {
			return false;
		}
		let end = [0, 1].map(|j| self.o[j] + self.s * self.n[j] as f32);
		if hi[0] < self.o[0] || hi[1] < self.o[1] || lo[0] > end[0] || lo[1] > end[1] {
			return false;
		}
		let (c0, c1) = (self.cell(lo), self.cell(hi));
		(c0[1]..=c1[1]).any(|y| {
			self.z[y * self.n[0] + c0[0]..=y * self.n[0] + c1[0]].iter().any(|&(zl, zh)| zl <= zh && zh >= lo[2] - reach && zl <= hi[2] + BELOW)
		})
	}

	/// `may` for the box of `points` (a piece's vertices; non-finite ones are left out of the box).
	pub fn may_points(&self, points: &[[f32; 3]], reach: f32) -> bool {
		let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
		for v in points.iter().filter(|v| v.iter().all(|x| x.is_finite())) {
			for j in 0..3 {
				(lo[j], hi[j]) = (lo[j].min(v[j]), hi[j].max(v[j]));
			}
		}
		self.may(lo, hi, reach)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use super::super::surface::Tri;

	/// A flat snow square 0..8 x 0..8 at z 10.
	fn snow() -> Surface {
		let mut s = Surface::default();
		let q = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| Tri::plain([[a[0], a[1], 10.0], [b[0], b[1], 10.0], [c[0], c[1], 10.0]], GroundKind::Snow, [1.0; 3]);
		s.push(q([0.0, 0.0], [8.0, 0.0], [8.0, 8.0]));
		s.push(q([0.0, 0.0], [8.0, 8.0], [0.0, 8.0]));
		s
	}

	/// A flat square face pair (x0..x1, y0..y1) at height z.
	fn plate(x0: f32, x1: f32, y0: f32, y1: f32, z: f32) -> Vec<[[f32; 3]; 3]> {
		vec![[[x0, y0, z], [x1, y0, z], [x1, y1, z]], [[x0, y0, z], [x1, y1, z], [x0, y1, z]]]
	}

	#[test]
	fn an_ice_plate_on_the_snow_is_kept_and_clears_the_layer_under_it() {
		let k = Keep::find(&snow(), 0.45, plate(2.0, 4.0, 2.0, 4.0, 10.08).into_iter());
		assert_eq!(k.len(), 2);
		assert_eq!(k.factor([3.0, 3.0, 10.0]), 0.0, "under the plate: no layer");
		assert_eq!(k.factor([4.0, 3.0, 10.0]), 0.0, "on its outline");
		let mid = k.factor([4.2, 3.0, 10.0]);
		assert!(mid > 0.0 && mid < 1.0, "the taper: {mid}");
		assert_eq!(k.factor([4.0 + TAPER_M, 3.0, 10.0]), 1.0, "full layer from the taper on");
		assert_eq!(k.factor([6.5, 6.5, 10.0]), 1.0, "far from it");
	}

	#[test]
	fn faces_high_over_the_snow_under_it_or_off_the_snow_are_not_kept() {
		let s = snow();
		let high = Keep::find(&s, 0.45, plate(2.0, 4.0, 2.0, 4.0, 10.6).into_iter());
		assert!(high.is_empty(), "a platform over the layer stays uncovered on its own");
		let under = Keep::find(&s, 0.45, plate(2.0, 4.0, 2.0, 4.0, 9.5).into_iter());
		assert!(under.is_empty(), "under the snow ground");
		let off = Keep::find(&s, 0.45, plate(20.0, 22.0, 2.0, 4.0, 10.0).into_iter());
		assert!(off.is_empty(), "not over listed snow");
		let wall = Keep::find(&s, 0.45, [[[2.0, 2.0, 10.0], [4.0, 2.0, 10.0], [3.0, 2.0, 10.4]]].into_iter());
		assert!(wall.is_empty(), "a standing face is not up-facing");
	}

	#[test]
	fn sand_ground_keeps_nothing() {
		let mut s = Surface::default();
		s.push(Tri::plain([[0.0, 0.0, 10.0], [8.0, 0.0, 10.0], [8.0, 8.0, 10.0]], GroundKind::Sand, [1.0; 3]));
		assert!(Keep::find(&s, 0.45, plate(5.0, 6.0, 1.0, 2.0, 10.05).into_iter()).is_empty(), "the layer is snow only");
	}

	#[test]
	fn a_kept_face_leaves_ground_far_under_or_over_it_alone() {
		let k = Keep::find(&snow(), 0.45, plate(2.0, 4.0, 2.0, 4.0, 10.08).into_iter());
		assert_eq!(k.factor([3.0, 3.0, 7.0]), 1.0, "a lower terrace under the plate keeps its layer");
		assert_eq!(k.factor([3.0, 3.0, 10.5]), 1.0, "ground over the plate keeps its layer");
		assert_eq!(k.factor([3.0, 3.0, 10.1]), 0.0, "ground the plate lies within BELOW under");
	}

	#[test]
	fn the_factor_is_continuous_and_a_pure_function_of_the_point() {
		let k = Keep::find(&snow(), 0.45, plate(2.0, 4.0, 2.0, 4.0, 10.08).into_iter());
		let mut last = k.factor([4.0, 3.0, 10.0]);
		for i in 1..=50 {
			let f = k.factor([4.0 + i as f32 * 0.01, 3.0, 10.0]);
			assert!(f >= last && f - last < 0.1, "monotonic and smooth at step {i}: {last} -> {f}");
			last = f;
		}
		assert_eq!(k.factor([4.123, 3.456, 10.0]).to_bits(), k.factor([4.123, 3.456, 10.0]).to_bits());
	}

	#[test]
	fn add_keeps_a_second_source_and_counts_it_b109_s2() {
		let s = snow();
		let mut k = Keep::find(&s, 0.45, plate(2.0, 3.0, 2.0, 3.0, 10.05).into_iter());
		assert_eq!(k.add(&s, plate(5.0, 7.0, 5.0, 7.0, 10.1).into_iter().chain(plate(5.0, 6.0, 1.0, 2.0, 11.0))), 2, "the shrub plate, not the high one");
		assert_eq!(k.len(), 4);
		assert_eq!(k.factor([6.0, 6.0, 10.0]), 0.0, "under the added plate");
		assert_eq!(k.factor([-3.0, -3.0, 10.0]), 1.0, "a negative cell far away");
		assert_eq!(Keep::default().add(&s, plate(5.0, 7.0, 5.0, 7.0, 10.1).into_iter()), 0, "a default Keep's reach is 0");
		assert_eq!(Keep::default().add(&s, plate(5.0, 7.0, 5.0, 7.0, 10.0).into_iter()), 2, "in the ground's plane");
	}

	/// Faces of `plate` with one cover flag.
	fn piece(f: Vec<[[f32; 3]; 3]>, covers: bool) -> Vec<([[f32; 3]; 3], bool)> {
		f.into_iter().map(|p| (p, covers)).collect()
	}

	#[test]
	fn a_flat_covering_shrub_plate_is_picked_b109_s3() {
		let mut out = Vec::new();
		assert_eq!(pick(&piece(plate(2.0, 3.5, 2.0, 3.0, 10.08), true), true, &mut out), Pick::Plate);
		assert_eq!(out.len(), 2);
		let k = Keep::find(&snow(), 0.45, out.iter().copied());
		assert_eq!(k.factor([3.0, 2.5, 10.0]), 0.0, "the picked plate clears the layer under it");
	}

	#[test]
	fn plants_twigs_crystals_and_pebbles_are_not_picked_b109_s3() {
		let mut out = vec![[[0.0; 3]; 3]];
		// A plant: cut-out leaves, flat ones too.
		assert_eq!(pick(&piece(plate(2.0, 3.5, 2.0, 3.0, 10.08), false), true, &mut out), Pick::Cutout);
		assert!(out.is_empty());
		// A covering plate on a 2 m crystal: the piece is tall.
		let mut crystal = piece(plate(2.0, 3.5, 2.0, 3.0, 10.08), true);
		crystal.push(([[2.0, 2.0, 10.0], [3.0, 2.0, 10.0], [2.5, 2.0, 12.0]], true));
		assert_eq!(pick(&crystal, true, &mut out), Pick::Tall);
		assert!(out.is_empty(), "nothing of a tall shrub");
		// A 0.3 m chip.
		assert_eq!(pick(&piece(plate(2.0, 2.3, 2.0, 2.3, 10.08), true), true, &mut out), Pick::Small);
		// Standing faces only.
		assert_eq!(pick(&[([[2.0, 2.0, 10.0], [3.0, 2.0, 10.0], [2.5, 2.0, 10.4]], true)], true, &mut out), Pick::Tilted);
		// A tie keeps its flat covering faces whatever its height.
		assert_eq!(pick(&crystal, false, &mut out), Pick::Plate);
		assert_eq!(out.len(), 2);
		// A wide low shrub may be a little taller than PLATE_DZ (a 4 m slab 0.8 m high).
		let mut slab = piece(plate(0.0, 4.0, 0.0, 4.0, 10.8), true);
		slab.push(([[0.0, 0.0, 10.0], [4.0, 0.0, 10.0], [4.0, 0.0, 10.8]], true));
		assert_eq!(pick(&slab, true, &mut out), Pick::Plate);
	}

	#[test]
	fn clear_share_counts_texels_under_half_the_top_alpha_b109_s3() {
		assert_eq!(clear_share(&[[0, 0, 0, 255]; 4]), 0.0);
		assert_eq!(clear_share(&[[0, 0, 0, 128], [0, 0, 0, 128], [0, 0, 0, 0], [0, 0, 0, 63]]), 0.5, "PS2 scale alpha too");
		assert_eq!(clear_share(&[[0, 0, 0, 0]; 3]), 1.0);
		assert_eq!(clear_share(&[]), 1.0);
		assert!(flat_nz(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]) > 0.99);
		assert_eq!(flat_nz(&[[0.0, 0.0, 0.0]; 3]), 0.0);
		assert_eq!(area_xy(&[[0.0, 0.0, 5.0], [2.0, 0.0, 0.0], [0.0, 1.0, 0.0]]), 1.0);
	}

	#[test]
	fn an_empty_surface_or_bad_faces_keep_nothing() {
		assert!(Keep::find(&Surface::default(), 0.45, plate(2.0, 4.0, 2.0, 4.0, 10.0).into_iter()).is_empty());
		let nan = [[f32::NAN, 0.0, 10.0], [1.0, 0.0, 10.0], [1.0, 1.0, 10.0]];
		assert!(Keep::find(&snow(), 0.45, [nan].into_iter()).is_empty());
		assert_eq!(Keep::default().factor([1.0, 1.0, 1.0]), 1.0);
	}

	#[test]
	fn a_face_only_sharing_an_edge_or_a_corner_with_the_snow_is_not_kept_b110_k() {
		let s = snow();
		// Rock beside the snow square (x 8..10) in the ground's plane: shares the x = 8 edge.
		let beside = plate(8.0, 10.0, 0.0, 8.0, 10.0);
		assert!(Keep::find(&s, 0.45, beside.into_iter()).is_empty(), "edge-sharing: the rim stays build 108's");
		// Touching only at the corner (8, 8).
		assert!(Keep::find(&s, 0.45, plate(8.0, 9.0, 8.0, 9.0, 10.0).into_iter()).is_empty(), "corner-sharing");
		// A face reaching 0.5 m over the snow is still over it.
		assert_eq!(Keep::find(&s, 0.45, plate(7.5, 9.0, 2.0, 4.0, 10.05).into_iter()).len(), 2, "overlapping the snow by 0.5 m");
		// A small plate (under 2 x PULL_M) on the snow: its centre is over it.
		assert_eq!(Keep::find(&s, 0.45, plate(3.0, 3.1, 3.0, 3.1, 10.05).into_iter()).len(), 2);
	}

	#[test]
	fn the_factor_gates_on_the_face_height_near_the_point_b110_k() {
		// A ramp from the snow (x 2, z 10.05) up to x 6 at z 13 (37 degrees), y 2..4.
		let ramp = vec![[[2.0, 2.0, 10.05], [6.0, 2.0, 13.0], [6.0, 4.0, 13.0]], [[2.0, 2.0, 10.05], [6.0, 4.0, 13.0], [2.0, 4.0, 10.05]]];
		let k = Keep::find(&snow(), 0.45, ramp.into_iter());
		assert_eq!(k.len(), 2, "kept through its low corners");
		assert_eq!(k.factor([2.2, 3.0, 10.0]), 0.0, "snow under the ramp's foot: cleared");
		assert_eq!(k.factor([5.5, 3.0, 10.0]), 1.0, "snow 2.6 m under the ramp's upper part keeps its layer (build 109 cleared it)");
		assert_eq!(k.factor([5.5, 3.0, 12.4]), 0.0, "a snow ledge the ramp lies just over");
		assert_eq!(k.factor([6.2, 3.0, 10.0]), 1.0, "beside the high end, low ground");
	}

	#[test]
	fn the_snow_beside_a_sloped_kept_face_has_no_step_b111_k2() {
		// RV110 m3's case: the test ramp, walked along y = 4.2 (0.2 m beside its side edge) where its height crosses the reach.
		let ramp = vec![[[2.0, 2.0, 10.05], [6.0, 2.0, 13.0], [6.0, 4.0, 13.0]], [[2.0, 2.0, 10.05], [6.0, 4.0, 13.0], [2.0, 4.0, 10.05]]];
		let k = Keep::find(&snow(), 0.45, ramp.into_iter());
		let mut last = k.factor([2.0, 4.2, 10.0]);
		assert!(last > 0.3 && last < 0.7, "the foot's taper: {last}");
		for i in 1..=100 {
			let f = k.factor([2.0 + i as f32 * 0.01, 4.2, 10.0]);
			assert!(f >= last - 1e-6 && f - last < 0.08, "no step at x {}: {last} -> {f}", 2.0 + i as f32 * 0.01);
			last = f;
		}
		assert_eq!(last, 1.0, "the full layer once the ramp is past the reach");
		// [b112 K3] n2: the under side eases INSIDE the gate (a face 0.025 .. 0.05 m under the ground point), 1 mm steps.
		let mut prev = height_weight(-BELOW + UNDER_SOFT, 0.45);
		assert_eq!(prev, 1.0);
		for i in 1..=25 {
			let w = height_weight(-BELOW + UNDER_SOFT - i as f32 * 0.001, 0.45);
			assert!(w <= prev && prev - w < 0.08, "step {i}: {prev} -> {w}");
			prev = w;
		}
		assert!(prev < 1e-4, "{prev}");
		assert_eq!(height_weight(-BELOW, 0.45), 0.0);
		assert_eq!(height_weight(-BELOW - 0.001, 0.45), 0.0, "not widened outward (build 111: 0.99)");
		assert_eq!(height_weight(-BELOW - 0.1, 0.45), 0.0);
		assert_eq!(height_weight(-0.02, 0.45), 1.0, "a face 2 cm under the ground point clears fully");
		assert_eq!(height_weight(0.0, 0.0), 1.0, "reach 0: a face in the ground's plane, no division by 0");
		assert_eq!(height_weight(0.01, 0.0), 0.0);
		assert_eq!(height_weight(0.3, 0.45), 1.0, "inside the gate: full");
	}

	#[test]
	fn add_kept_takes_prechecked_faces_once_b111_k2() {
		let s = snow();
		let mut k = Keep::new(0.45, 0.75);
		let faces: Vec<_> = plate(2.0, 3.0, 2.0, 3.0, 10.1).into_iter().filter(|p| Keep::keeps(&s, k.reach, p)).collect();
		assert_eq!(k.add_kept(faces.into_iter(), Some(3)), 2);
		assert_eq!(k.factor([2.5, 2.5, 10.0]), 0.0);
		assert!(k.set_tie(3, TIE_HIDDEN, true), "the tie index is kept");
		assert_eq!(k.factor([2.5, 2.5, 10.0]), 1.0);
		assert_eq!(k.add_kept(plate(5.0, 6.0, 5.0, 6.0, 10.1).into_iter(), None), 2, "a shrub's");
		assert_eq!(k.factor([5.5, 5.5, 10.0]), 0.0);
	}

	/// A closed box x0..x1, y0..y1, z0..z1 (12 faces, either winding as the source may have).
	fn boxed(x0: f32, x1: f32, y0: f32, y1: f32, z0: f32, z1: f32) -> Vec<([[f32; 3]; 3], bool)> {
		let mut f = plate(x0, x1, y0, y1, z0);
		f.extend(plate(x0, x1, y0, y1, z1));
		for (a, b) in [([x0, y0], [x1, y0]), ([x1, y0], [x1, y1]), ([x1, y1], [x0, y1]), ([x0, y1], [x0, y0])] {
			f.push([[a[0], a[1], z0], [b[0], b[1], z0], [b[0], b[1], z1]]);
			f.push([[a[0], a[1], z0], [b[0], b[1], z1], [a[0], a[1], z1]]);
		}
		piece(f, true)
	}

	/// `closed_under` with the piece's welded parts built as `Picker` does.
	fn bottom(f: &[[f32; 3]; 3], piece: &[([[f32; 3]; 3], bool)]) -> bool {
		let mut w = Welded::default();
		w.build(piece);
		closed_under(f, piece, &mut w)
	}

	#[test]
	fn a_closed_pieces_bottom_face_is_not_a_keep_face_b110_k() {
		let slab = boxed(2.0, 3.0, 2.0, 3.0, 10.0, 10.3);
		let (low, top) = (slab[0].0, slab[2].0);
		assert!(bottom(&low, &slab), "the bottom: inside the slab above it");
		assert!(!bottom(&top, &slab), "the top: nothing above");
		// A pillar 10 m high: its floor face is no keep face.
		let pillar = boxed(2.0, 3.0, 2.0, 3.0, 10.0, 20.0);
		assert!(bottom(&pillar[1].0, &pillar));
		// A double-sided top sheet counts once.
		let mut sheet = slab.clone();
		sheet.push(([top[0], top[2], top[1]], true));
		assert!(bottom(&low, &sheet));
		// A porch floor under a closed roof slab: two crossings, kept.
		let mut porch = piece(plate(2.0, 4.0, 2.0, 4.0, 10.05), true);
		porch.extend(boxed(1.5, 4.5, 1.5, 4.5, 13.0, 13.3));
		assert!(!bottom(&porch[0].0, &porch));
		// An open sheet: nothing above its faces.
		let open = piece(plate(2.0, 4.0, 2.0, 4.0, 10.05), true);
		assert!(!bottom(&open[0].0, &open));
		// A face whose corners are no vertex of the piece is never a bottom.
		assert!(!bottom(&plate(7.0, 8.0, 7.0, 8.0, 10.0)[0], &slab));
	}

	#[test]
	fn a_plate_under_a_separate_sheet_is_kept_and_a_closed_slab_bottom_is_not_b111_k2() {
		let floor = plate(2.0, 4.0, 2.0, 4.0, 10.05);
		// A hut floor under a roof modelled as one surface (a pitched sheet, not welded to the floor): build 110 saw 1 crossing.
		let mut hut = piece(floor.clone(), true);
		hut.push(([[1.5, 1.5, 12.5], [4.5, 1.5, 12.5], [4.5, 4.5, 13.5]], true));
		hut.push(([[1.5, 1.5, 12.5], [4.5, 4.5, 13.5], [1.5, 4.5, 13.5]], true));
		assert!(!bottom(&floor[0], &hut), "plate under a single roof sheet: kept");
		assert!(!bottom(&floor[1], &hut));
		// A cut-out cracks sheet 5 mm over the plate: not covering (and a separate part).
		let mut decal = piece(floor.clone(), true);
		decal.extend(piece(plate(2.2, 3.8, 2.2, 3.8, 10.055), false));
		assert!(!bottom(&floor[0], &decal), "plate with a cut-out sheet 5 mm over it: kept");
		// A covering overlay sheet 5 mm over it, not welded to it: no lid either.
		let mut overlay = piece(floor.clone(), true);
		overlay.extend(piece(plate(2.2, 3.8, 2.2, 3.8, 10.055), true));
		assert!(!bottom(&floor[0], &overlay), "a separate covering sheet over the plate: kept");
		// A base plate, a trunk welded to it and cut-out leaves welded to the trunk's top: the leaves are no lid.
		let mut tree = piece(floor.clone(), true);
		tree.push(([[2.0, 2.0, 10.05], [4.0, 2.0, 10.05], [3.0, 2.0, 12.0]], true));
		tree.extend(piece(vec![[[3.0, 2.0, 12.0], [4.5, 2.0, 12.0], [4.5, 4.5, 12.0]], [[3.0, 2.0, 12.0], [4.5, 4.5, 12.0], [1.5, 4.5, 12.0]]], false));
		assert!(!bottom(&floor[0], &tree), "a base under leaves: kept");
		// A closed slab with a decal sheet glued under its lid: its bottom is still dropped (the lid is its own welded part).
		let mut slab = boxed(5.0, 6.0, 5.0, 6.0, 10.0, 10.3);
		let low = slab[0].0;
		slab.extend(piece(plate(5.2, 5.8, 5.2, 5.8, 10.31), false));
		assert!(bottom(&low, &slab), "closed slab bottom: dropped");
		// Its side walls share the corners only within the weld tolerance (a 0.4 mm float drift): still one part.
		let mut drift = boxed(5.0, 6.0, 5.0, 6.0, 10.0, 10.3);
		for g in drift.iter_mut().skip(2).take(2) {
			for v in g.0.iter_mut() {
				v[2] += 0.0004 * (v[0] - 5.0);
			}
		}
		assert!(bottom(&drift[0].0, &drift), "welded within WELD_M");
	}

	/// A wall in the plane y = `y` from x `xa`..`xb`, z `za`..`zb` (two faces).
	fn wall_y(y: f32, xa: f32, xb: f32, za: f32, zb: f32) -> Vec<([[f32; 3]; 3], bool)> {
		piece(vec![[[xa, y, za], [xb, y, za], [xb, y, zb]], [[xa, y, za], [xb, y, zb], [xa, y, zb]]], true)
	}

	/// Every face of `p` and its back twin (a double-sided piece).
	fn two_sided(p: &[([[f32; 3]; 3], bool)]) -> Vec<([[f32; 3]; 3], bool)> {
		p.iter().flat_map(|g| [*g, ([g.0[0], g.0[2], g.0[1]], g.1)]).collect()
	}

	#[test]
	fn only_a_closed_welded_part_drops_its_floor_b112_k3b() {
		// RV111 m2: a hut (floor, 4 walls, flat roof sheet) welded into one closed part: its floor is a bottom.
		let hut = boxed(2.0, 4.0, 2.0, 4.0, 10.05, 12.5);
		let floor = [hut[0].0, hut[1].0];
		assert!(bottom(&floor[0], &hut) && bottom(&floor[1], &hut), "closed welded hut: floor dropped");
		// The y = 2 wall (faces 4, 5) gone: a doorway the side wide; the roof is still welded to the walls.
		let open: Vec<_> = hut.iter().enumerate().filter(|(i, _)| *i != 4 && *i != 5).map(|(_, g)| *g).collect();
		assert!(!bottom(&floor[0], &open) && !bottom(&floor[1], &open), "welded roof over a doorway: kept (build 111: 1 crossing, dropped)");
		// A door hole: the y = 2 wall as two strips and a lintel, welded to the floor and the roof at their corners.
		let mut door = open.clone();
		door.extend(wall_y(2.0, 2.0, 2.8, 10.05, 12.5));
		door.extend(wall_y(2.0, 3.2, 4.0, 10.05, 12.5));
		door.extend(wall_y(2.0, 2.8, 3.2, 11.5, 12.5));
		assert!(!bottom(&floor[0], &door) && !bottom(&floor[1], &door), "a hut with a door hole keeps its floor");
		// The same open hut double-sided: still open (a back twin is the same face).
		let both = two_sided(&door);
		assert!(!bottom(&floor[0], &both) && !bottom(&floor[1], &both), "double-sided open hut: kept");
		// Covering leaves welded to a trunk welded to the base plate: an open part, the base is kept (build 111 dropped it).
		let base = plate(2.0, 4.0, 2.0, 4.0, 10.05);
		let mut tree = piece(base.clone(), true);
		tree.push(([[2.0, 2.0, 10.05], [4.0, 2.0, 10.05], [3.0, 2.0, 12.0]], true));
		tree.extend(piece(vec![[[3.0, 2.0, 12.0], [4.5, 2.0, 12.0], [4.5, 4.5, 12.0]], [[3.0, 2.0, 12.0], [4.5, 4.5, 12.0], [1.5, 4.5, 12.0]]], true));
		assert!(!bottom(&base[0], &tree) && !bottom(&base[1], &tree), "base under welded covering leaves: kept");
		// A closed slab whose every face has a back twin: closed, the bottom dropped, the top kept.
		let slab = two_sided(&boxed(5.0, 6.0, 5.0, 6.0, 10.0, 10.3));
		assert!(bottom(&slab[0].0, &slab) && bottom(&slab[1].0, &slab), "twinned closed slab: bottom dropped");
		assert!(!bottom(&slab[4].0, &slab) && !bottom(&slab[5].0, &slab), "its top (and the top's twin) kept");
		// A part made only of faces with two welded corners in one point: no distinct face, open.
		let sliver = piece(vec![[[2.0, 2.0, 10.0], [2.0, 2.0, 10.0], [3.0, 3.0, 10.0]]], true);
		assert!(!bottom(&sliver[0].0, &sliver));
	}

	/// A closed box 2..5 x 2..4 x 10..10.4 whose six sides are each an `n` x `n` grid of quads (12 n^2 faces).
	fn tess_box(n: usize) -> Vec<([[f32; 3]; 3], bool)> {
		let (lo, hi) = ([2.0f32, 2.0, 10.0], [5.0f32, 4.0, 10.4]);
		let at = |j: usize, i: usize| lo[j] + (hi[j] - lo[j]) * i as f32 / n as f32;
		let mut f = Vec::new();
		for a in 0..3 {
			let (u, v) = ((a + 1) % 3, (a + 2) % 3);
			for end in [0, n] {
				for i in 0..n {
					for j in 0..n {
						let q = |di: usize, dj: usize| {
							let mut p = [0.0f32; 3];
							(p[a], p[u], p[v]) = (at(a, end), at(u, i + di), at(v, j + dj));
							p
						};
						f.push(([q(0, 0), q(1, 0), q(1, 1)], true));
						f.push(([q(0, 0), q(1, 1), q(0, 1)], true));
					}
				}
			}
		}
		f
	}

	#[test]
	fn the_part_grid_gives_the_full_scans_answer_b112_k3b() {
		// RV111 m3: 432 faces, a 21 x 21 grid; every bottom face dropped, every top face kept, as the scan of every face gives.
		let b = tess_box(6);
		assert_eq!(b.len(), 432);
		let mut w = Welded::default();
		w.build(&b);
		assert_eq!(w.g_n, [21, 21]);
		let (mut lows, mut tops) = (0, 0);
		for g in &b {
			if g.0.iter().all(|v| v[2] == 10.0) {
				assert!(closed_under(&g.0, &b, &mut w), "bottom {:?}", g.0);
				lows += 1;
			} else if g.0.iter().all(|v| v[2] == 10.4) {
				assert!(!closed_under(&g.0, &b, &mut w), "top {:?}", g.0);
				tops += 1;
			}
		}
		assert_eq!((lows, tops), (72, 72));
		// One more face beside the box, not welded to it: its own (open) part, and the box's answers do not change.
		let mut more = b.clone();
		more.extend(piece(plate(6.0, 7.0, 2.0, 3.0, 10.0), true));
		w.build(&more);
		assert!(b[288].0.iter().all(|v| v[2] == 10.0) && b[360].0.iter().all(|v| v[2] == 10.4), "the z sides' order");
		assert!(closed_under(&b[288].0, &more, &mut w), "a bottom face");
		assert!(!closed_under(&b[360].0, &more, &mut w), "a top face");
		assert!(!closed_under(&more[432].0, &more, &mut w));
	}

	#[test]
	fn snow_occ_says_yes_for_every_face_keeps_takes_b112_k3b() {
		// The test square, a sloped snow triangle beside it and a sand triangle over part of it.
		let mut s = snow();
		s.push(Tri::plain([[10.0, 0.0, 10.0], [30.0, 0.0, 20.0], [10.0, 20.0, 15.0]], GroundKind::Snow, [1.0; 3]));
		s.push(Tri::plain([[0.0, 10.0, 12.0], [8.0, 10.0, 12.0], [8.0, 18.0, 12.0]], GroundKind::Sand, [1.0; 3]));
		let occ = SnowOcc::new(&s);
		let mut r = 0x2545_f491_4f6c_dd1du64;
		let mut next = || {
			r = r.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
			(r >> 40) as f32 / (1u64 << 24) as f32
		};
		let (mut kept, mut said_no) = (0, 0);
		for i in 0..40_000 {
			let c = [-6.0 + 46.0 * next(), -6.0 + 34.0 * next(), 8.0 + 14.0 * next()];
			let (a, b) = (0.02 + 2.0 * next(), 0.02 + 2.0 * next());
			let dz = [0, 1, 2].map(|_| 0.3 * (next() - 0.5));
			let mut f = [[c[0] - a, c[1] - b, c[2] + dz[0]], [c[0] + a, c[1] - b, c[2] + dz[1]], [c[0], c[1] + b, c[2] + dz[2]]];
			if i % 2 == 1 {
				f.swap(1, 2);
			}
			let reach = [0.0, 0.45, 0.75][i % 3];
			let (lo, hi) = ([0, 1, 2].map(|j| f[0][j].min(f[1][j]).min(f[2][j])), [0, 1, 2].map(|j| f[0][j].max(f[1][j]).max(f[2][j])));
			let may = occ.may(lo, hi, reach);
			assert_eq!(may, occ.may_points(&f, reach));
			if Keep::keeps(&s, reach, &f) {
				kept += 1;
				assert!(may, "a kept face the prefilter would skip: {f:?} reach {reach}");
			}
			said_no += (!may) as usize;
		}
		assert!(kept > 100, "the test must reach kept faces: {kept}");
		assert!(said_no > 10_000, "and skip most of the far ones: {said_no}");
		// Far off, high over, deep under the snow; an empty box; a surface without snow.
		assert!(!occ.may([100.0, 100.0, 10.0], [101.0, 101.0, 10.0], 0.75));
		assert!(!occ.may([2.0, 2.0, 12.0], [3.0, 3.0, 12.5], 0.75));
		assert!(!occ.may([2.0, 2.0, 7.0], [3.0, 3.0, 9.0], 0.75));
		assert!(occ.may([2.0, 2.0, 10.1], [3.0, 3.0, 10.2], 0.75));
		assert!(!occ.may_points(&[], 0.75));
		assert!(!occ.may_points(&[[f32::NAN, 1.0, 10.0]], 0.75));
		let mut sand = Surface::default();
		sand.push(Tri::plain([[0.0, 0.0, 10.0], [8.0, 0.0, 10.0], [8.0, 8.0, 10.0]], GroundKind::Sand, [1.0; 3]));
		assert!(!SnowOcc::new(&sand).may([2.0, 2.0, 10.0], [3.0, 3.0, 10.1], 0.75));
		assert!(!SnowOcc::new(&Surface::default()).may([2.0, 2.0, 10.0], [3.0, 3.0, 10.1], 0.75));
	}

	#[test]
	fn moved_or_hidden_ties_give_no_keep_face_and_the_reach_follows_the_depth_b110_k() {
		let s = snow();
		let mut k = Keep::new(0.45, 0.75);
		let r = k.reach;
		assert_eq!(k.add_kept(plate(2.0, 3.0, 2.0, 3.0, 10.1).into_iter().filter(|p| Keep::keeps(&s, r, p)), Some(5)), 2);
		assert_eq!(k.add(&s, plate(5.0, 6.0, 5.0, 6.0, 10.6).into_iter()), 2, "taken up to the deepest option");
		assert_eq!(k.factor([2.5, 2.5, 10.0]), 0.0);
		assert_eq!(k.stamp(), 0);
		assert!(k.set_tie(5, TIE_MOVED, true));
		assert_eq!(k.factor([2.5, 2.5, 10.0]), 1.0, "moved: its load-time hole is gone");
		assert!(!k.set_tie(5, TIE_HIDDEN, true), "already off");
		assert!(!k.set_tie(5, TIE_MOVED, false), "still hidden");
		assert!(k.set_tie(5, TIE_HIDDEN, false));
		assert_eq!(k.factor([2.5, 2.5, 10.0]), 0.0, "home and shown again");
		assert_eq!(k.stamp(), 2);
		assert!(!k.set_tie(4, TIE_MOVED, true), "a tie without keep faces");
		assert!(!k.set_tie(99, TIE_MOVED, true));
		// The 0.6 m face: buried at the scene-build depth (30 cm), cleared at the deepest (60 cm), never past `reach`.
		assert_eq!(k.factor([5.5, 5.5, 10.0]), 1.0);
		assert_eq!(k.factor_at([5.5, 5.5, 10.0], 0.75), 0.0);
		assert_eq!(k.factor_at([5.5, 5.5, 10.0], 9.0), 0.0);
		assert_eq!(Keep::new(0.45, 0.75).factor_at([5.5, 5.5, 10.0], 9.0), 1.0);
		assert_eq!(Keep::new(0.45, 0.1).reach, 0.45, "reach is at least the live reach");
	}
}
