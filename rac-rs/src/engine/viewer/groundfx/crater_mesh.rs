//! [PC] Snow & sand, build 88 / 89 (b88\D\DESIGN.md section 4; build 89 R35 "these sand craters look really weird"): the crater mesh.
//! Built on the crater worker (layer_job.rs `CraterJob`, review 88 A-M2), never on the render thread.
//! Per crater first the ground under it (`fit`, over ALL the listed ground the worker holds: [b91] K m2, the probe's highest triangle
//! must be sand): the plane of the listed sand around the centre (least squares over rings of samples)
//! and the radius out to which every sample has listed sand within `BAND` of that plane = the radius the terrain may be cut to
//! (viewer.rs `crater_hole`; review 88 A-M1: never a hole where no sand bowl fills it; a crater without sand at its centre is not
//! drawn at all, so no lone rim). Then the mesh: the listed sand triangles near the craters, clipped to the craters' reach boxes,
//! tessellated at `TARGET` (crack-free: shared edges are cut and split the same way on both sides, edge points lerp the displaced
//! anchors), each point moved by `ground_crater::dz` and carrying its source triangle's texture coordinates, vertex light and texture
//! slot key (runs per key, as the snow layer): the bowl, its walls and its rim are the ground's own sand. Per vertex the slope of the
//! crater profile alone (layer.wgsl `fs_crater`: lit relative to the ground, so untouched sand looks like the terrain; the outer rim
//! fades into it).
use super::layer_mesh::{tessellate, Built, Sub, Vert};
use super::surface::{self, Surface, Tri, NO_TEX};
use crate::ground_crater::{self, Crater, GPU_ROWS, MAX_DEPTH, MAX_VISUAL};
use crate::ground_rows::GroundKind;

/// The level uniform's crater rows (viewer.rs `Uniforms::crater`, WGSL `crater: array<vec4<f32>, 65>`; the terrain's
/// `crater_hole`): `rows`, zero = no crater. A wrapper because bytemuck has no Pod for a 65-long array.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct CraterU(pub [[f32; 4]; ground_crater::GPU_ROWS]);
// SAFETY: a transparent wrapper over plain f32 rows: no padding, every bit pattern valid, all zero valid.
unsafe impl bytemuck::Zeroable for CraterU {}
unsafe impl bytemuck::Pod for CraterU {}

impl CraterU {
	pub const ZERO: CraterU = CraterU([[0.0; 4]; ground_crater::GPU_ROWS]);
}

/// Target edge (m).
pub const TARGET: f32 = 0.10;
/// The most segments per edge of one clipped piece (a power of two).
pub const MAX_N: u32 = 128;
/// The most triangles of the whole crater mesh (`build`: coarser first, then the oldest craters are left out to fit).
pub const CAP: usize = 200_000;
/// The ground plane and hole radius of one crater, the terrain hole's height band ([b90] K1: shared with the source, ground_crater.rs).
pub use crate::ground_crater::{Hole, BAND};

/// A finished crater mesh: the mesh (runs per texture slot key), the uniform rows of the craters it shows, how many it shows.
pub struct CraterMesh {
	pub built: Built,
	pub rows: CraterU,
	pub shown: usize,
	/// [b106 FPS1b] The index stamp: meshes with the same stamp have the same indices byte for byte (layer_job.rs `LayerBufs`
	/// then copies only the vertices into a back buffer that holds them).
	pub geom: u64,
}

/// The barycentric weights of (x, y) in `p` seen from above (None: degenerate).
fn bary(p: &[[f32; 3]; 3], x: f32, y: f32) -> Option<[f32; 3]> {
	let (ax, ay, bx, by, cx, cy) = (p[0][0], p[0][1], p[1][0], p[1][1], p[2][0], p[2][1]);
	let d = (by - cy) * (ax - cx) + (cx - bx) * (ay - cy);
	if d.abs() < 1e-12 {
		return None;
	}
	let l0 = ((by - cy) * (x - cx) + (cx - bx) * (y - cy)) / d;
	let l1 = ((cy - ay) * (x - cx) + (ax - cx) * (y - cy)) / d;
	Some([l0, l1, 1.0 - l0 - l1])
}

/// The ground under crater `c` over `surf`'s listed ground ([b91] K m2: all of it, as the source's; [b90] K1: the ONE rule of
/// ground_crater.rs `fit`, which the source also runs before it makes a crater, so the collision dents only what this mesh shows).
pub fn fit(surf: &Surface, c: &Crater) -> Option<Hole> {
	ground_crater::fit(&|p| surf.under_open(p), c)
}

/// The uniform rows of `list`: row 0 = (count, MAX_DEPTH, 0, 0), per crater (x, y, plane z, R) and (D, hole radius, gx, gy).
pub fn rows(list: &[(Crater, Hole)]) -> CraterU {
	let mut r = [[0.0f32; 4]; GPU_ROWS];
	let n = list.len().min(MAX_VISUAL);
	r[0] = [n as f32, MAX_DEPTH, 0.0, 0.0];
	for (i, (c, h)) in list.iter().take(n).enumerate() {
		r[1 + 2 * i] = [c.at[0], c.at[1], h.z, c.r];
		r[2 + 2 * i] = [c.d, h.r, h.gx, h.gy];
	}
	CraterU(r)
}

/// [b116 R] (review RV116 m2) The craters behind `rows`: per crater its centre (x, y, the ground plane z), R and D. What a drawn crater
/// mesh shows (layer.rs `shown_craters`), never more: none for `CraterU::ZERO`.
pub fn craters_of(u: &CraterU) -> Vec<Crater> {
	let r = &u.0;
	let n = if r[0][0] > 0.0 { (r[0][0] as usize).min(MAX_VISUAL) } else { 0 };
	(0..n)
		.map(|i| {
			let (a, b) = (r[1 + 2 * i], r[2 + 2 * i]);
			Crater { at: [a[0], a[1], a[2]], r: a[3], d: b[0] }
		})
		.collect()
}

/// [b103] S4a: the level uniform's copy of `rows` with row 0 z = 2 B, where the drawn terrain starts to leave the listed near LOD
/// (formats terrain.rs `lod_distances`; viewer.rs `crater_lod_band` widens the hole's band from there). 0 (no allowance) without a
/// crater or a usable B. The layer's own copy (ground.wgsl) keeps z = 0.
pub fn with_lod(mut rows: CraterU, tfrag_b: f32) -> CraterU {
	rows.0[0][2] = if rows.0[0][0] > 0.0 && tfrag_b.is_finite() && tfrag_b > 0.0 { 2.0 * tfrag_b } else { 0.0 };
	rows
}

fn key(p: [f32; 3]) -> [u32; 3] {
	p.map(f32::to_bits)
}

/// The point of segment (p, q) on the line `axis` = `c`, computed from the canonical order of the ends (both triangles of a shared
/// edge get the same bits).
fn cut(p: [f32; 3], q: [f32; 3], axis: usize, c: f32) -> [f32; 3] {
	let (a, b) = if key(p) <= key(q) { (p, q) } else { (q, p) };
	let t = (c - a[axis]) / (b[axis] - a[axis]);
	let mut r = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
	r[axis] = c;
	r
}

/// The part of convex polygon `poly` on the `ge` (>= c) or <= c side of the line `axis` = `c` (Sutherland-Hodgman).
fn clip(poly: &[[f32; 3]], axis: usize, c: f32, ge: bool) -> Vec<[f32; 3]> {
	let inside = |v: &[f32; 3]| if ge { v[axis] >= c } else { v[axis] <= c };
	let mut out = Vec::with_capacity(poly.len() + 2);
	for i in 0..poly.len() {
		let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
		match (inside(&p), inside(&q)) {
			(true, true) => out.push(q),
			(true, false) => out.push(cut(p, q, axis, c)),
			(false, true) => {
				out.push(cut(p, q, axis, c));
				out.push(q);
			}
			(false, false) => {}
		}
	}
	out
}

/// Triangle `p` cut to box (x0, y0, x1, y1): a convex polygon (empty when they do not meet).
fn clip_box(p: &[[f32; 3]; 3], b: [f32; 4]) -> Vec<[f32; 3]> {
	let mut v = p.to_vec();
	for (axis, c, ge) in [(0, b[0], true), (0, b[2], false), (1, b[1], true), (1, b[3], false)] {
		if v.len() < 3 {
			return Vec::new();
		}
		v = clip(&v, axis, c, ge);
	}
	if v.len() < 3 {
		Vec::new()
	} else {
		v
	}
}

fn len3(a: [f32; 3], b: [f32; 3]) -> f32 {
	((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Segments for an edge of `len` m at edge length `target`: a power of two, 1..=MAX_N.
fn segs(len: f32, target: f32) -> u32 {
	((len / target).ceil().max(1.0) as u32).next_power_of_two().min(MAX_N)
}

fn overlaps(p: &[[f32; 3]; 3], r: [f32; 4]) -> bool {
	let (x0, x1) = (p[0][0].min(p[1][0]).min(p[2][0]), p[0][0].max(p[1][0]).max(p[2][0]));
	let (y0, y1) = (p[0][1].min(p[1][1]).min(p[2][1]), p[0][1].max(p[1][1]).max(p[2][1]));
	x1 >= r[0] && x0 <= r[2] && y1 >= r[1] && y0 <= r[3]
}

/// The craters' reach boxes, merged where they meet (disjoint boxes: no triangle is drawn twice), each with the height range the
/// ground of its craters can take and ([b91] K n2) the index in `list` of its newest crater (the list grows at its end).
fn clusters(list: &[(Crater, Hole)]) -> Vec<([f32; 4], [f32; 2], usize)> {
	let mut b: Vec<([f32; 4], [f32; 2], usize)> = list
		.iter()
		.enumerate()
		.map(|(i, (c, h))| {
			let e = c.r * ground_crater::RIM_OUT;
			let rise = (h.gx.abs() + h.gy.abs()) * e + 2.0 * BAND + ground_crater::MAX_DEPTH;
			(c.reach(), [h.z - rise, h.z + rise], i)
		})
		.collect();
	loop {
		let mut merged = false;
		'outer: for i in 0..b.len() {
			for j in i + 1..b.len() {
				let (p, q) = (b[i].0, b[j].0);
				if p[0] <= q[2] && q[0] <= p[2] && p[1] <= q[3] && q[1] <= p[3] {
					let z = [b[i].1[0].min(b[j].1[0]), b[i].1[1].max(b[j].1[1])];
					b[i] = ([p[0].min(q[0]), p[1].min(q[1]), p[2].max(q[2]), p[3].max(q[3])], z, b[i].2.max(b[j].2));
					b.swap_remove(j);
					merged = true;
					break 'outer;
				}
			}
		}
		if !merged {
			return b;
		}
	}
}

/// The pieces of a crater mesh before tessellation ([b90] K1 / K4: made once per build, counted at each edge length).
struct Plan {
	/// The merged reach boxes with their height ranges and newest crater (`clusters`).
	boxes: Vec<([f32; 4], [f32; 2], usize)>,
	/// (texture key, triangle, box): sorted by key so the runs per texture slot are contiguous.
	work: Vec<(u32, u32, usize)>,
}

/// The listed diggable (sand, [b103] R43 snow) triangles near the craters in `list`, per merged reach box.
fn plan(surf: &Surface, list: &[(Crater, Hole)]) -> Plan {
	let boxes = clusters(list);
	let mut work = Vec::new();
	for (bi, (b, zr, _)) in boxes.iter().enumerate() {
		let (lo, hi) = (surface::tile(b[0], b[1]), surface::tile(b[2], b[3]));
		for ty in lo.1..=hi.1 {
			for tx in lo.0..=hi.0 {
				for &i in surf.tris_in((tx, ty)) {
					let t = &surf.tris[i as usize];
					let (z0, z1) = (t.p[0][2].min(t.p[1][2]).min(t.p[2][2]), t.p[0][2].max(t.p[1][2]).max(t.p[2][2]));
					if crate::ground_crater::diggable(t.kind) && overlaps(&t.p, *b) && z1 >= zr[0] && z0 <= zr[1] {
						work.push((t.tex, i, bi));
					}
				}
			}
		}
	}
	work.sort_unstable();
	work.dedup();
	Plan { boxes, work }
}

/// Every fan piece of `plan` (each work triangle clipped to its box) with its segment counts at its box's edge length `targets[box]`:
/// (box, triangle, piece, n, per-edge m). Shared edges get the same counts on both sides (same length, same target): crack-free at
/// any target; [b91] K n2: the boxes are disjoint, so pieces of boxes at different targets share no edge.
fn pieces(surf: &Surface, plan: &Plan, targets: &[f32], mut f: impl FnMut(usize, &Tri, &[[f32; 3]; 3], u32, [u32; 3])) {
	for &(_, i, bi) in &plan.work {
		let t = &surf.tris[i as usize];
		let poly = clip_box(&t.p, plan.boxes[bi].0);
		for k in 1..poly.len().saturating_sub(1) {
			let p = [poly[0], poly[k], poly[k + 1]];
			let m = [0, 1, 2].map(|e| segs(len3(p[e], p[(e + 1) % 3]), targets[bi]));
			f(bi, t, &p, m[0].max(m[1]).max(m[2]), m);
		}
	}
}

/// The triangles `mesh` makes per box of `plan` at edge length `target` (layer_mesh.rs `tessellate` emits exactly n x n per piece),
/// without building a vertex.
fn count_boxes(surf: &Surface, plan: &Plan, target: f32) -> Vec<usize> {
	let mut n = vec![0usize; plan.boxes.len()];
	pieces(surf, plan, &vec![target; plan.boxes.len()], |bi, _, _, k, _| n[bi] += (k * k) as usize);
	n
}

/// All of `count_boxes`.
#[cfg(test)]
fn count(surf: &Surface, plan: &Plan, target: f32) -> usize {
	count_boxes(surf, plan, target).iter().sum()
}

/// The mesh of the craters in `list` over `surf`'s sand (see the module doc) from its `plan`, box `b` at edge length `targets[b]`.
/// [b106 FPS1b] `keep` = (the vertices of the last mesh of this very plan and targets, the reach boxes of the craters whose depth
/// changed since): a vertex `clear_of` those boxes is that mesh's vertex at the same index (its `vertex` gives the same bits, see
/// `clear_of`); the rest, and every vertex without `keep`, is built. Indices and runs never depend on a depth.
fn mesh(surf: &Surface, list: &[(Crater, Hole)], plan: &Plan, targets: &[f32], keep: Option<(&[Vert], &[[f32; 4]])>) -> Built {
	let craters: Vec<Crater> = list.iter().map(|x| x.0).collect();
	let mut out = Built::default();
	let (mut subs, mut local): (Vec<Sub>, Vec<u32>) = (Vec::new(), Vec::new());
	pieces(surf, plan, targets, |_, t, p, n, m| {
		let first = out.idx.len() as u32;
		subs.clear();
		local.clear();
		tessellate(p, n, m, &mut subs, &mut local);
		let base = out.verts.len() as u32;
		for s in &subs {
			let k = out.verts.len();
			let kept = keep.filter(|(_, moved)| clear_of(s, moved)).and_then(|(prev, _)| prev.get(k).copied());
			out.verts.push(kept.unwrap_or_else(|| vertex(t, &craters, s)));
		}
		out.idx.extend(local.iter().map(|&k| k + base));
		let count = out.idx.len() as u32 - first;
		match out.runs.last_mut() {
			Some(r) if r.0 == t.tex => r.2 += count,
			_ if count > 0 => out.runs.push((t.tex, first, count)),
			_ => {}
		}
	});
	out
}

/// The mesh's opacity at (x, y): 1 inside 1.08 R of the nearest crater, falling to 0 at `RIM_OUT` R. MUST match layer.wgsl `fs_crater`
/// (`alpha = 1 - smoothstep(1.08, CRATER_RIM_OUT, s)`, s = the nearest crater's distance in R). [b97] Test twin only: the ground shader
/// computes it per pixel from the same rows (ground.wgsl `crater_alpha`; a test in gpu.rs compares the two sources), no vertex carries it.
#[cfg(test)]
pub fn rim_alpha(craters: &[Crater], x: f32, y: f32) -> f32 {
	let s = craters.iter().take(MAX_VISUAL).map(|c| (x - c.at[0]).hypot(y - c.at[1]) / c.r.max(0.01)).fold(1e9f32, f32::min);
	let t = ((s - 1.08) / (ground_crater::RIM_OUT - 1.08)).clamp(0.0, 1.0);
	1.0 - t * t * (3.0 - 2.0 * t)
}

/// One crater-mesh vertex: (x, y, z moved, dz), (profile slope dz/dx, dz/dy, LOD dz mid, LOD dz far), (light rgb or colour, -1),
/// (u, v, textured, far only). [b104 KN2] The LOD pair and flag are the terrain face's (`Tri::lod`, groundfx mod.rs `lod_dz`)
/// at this point: layer.wgsl `vs_crater` moves the vertex with the drawn terrain beyond 2 B.
fn vertex(t: &Tri, craters: &[Crater], s: &Sub) -> Vert {
	let za = s.a[2] + ground_crater::dz(craters, s.a[0], s.a[1]);
	let zb = if s.a == s.b { za } else { s.b[2] + ground_crater::dz(craters, s.b[0], s.b[1]) };
	let (x, y) = (s.a[0] + (s.b[0] - s.a[0]) * s.t, s.a[1] + (s.b[1] - s.a[1]) * s.t);
	// Edge points lerp the moved anchors (the other side of a shared edge may be split coarser: no crack).
	let z = za + (zb - za) * s.t;
	let dz = z - (s.a[2] + (s.b[2] - s.a[2]) * s.t);
	let sl = ground_crater::slope(craters, x, y, 0.02);
	let w = bary(&t.p, x, y).map_or([1.0 / 3.0; 3], |w| {
		let w = w.map(|v| v.max(0.0));
		let sum = (w[0] + w[1] + w[2]).max(1e-6);
		w.map(|v| v / sum)
	});
	let textured = t.tex != NO_TEX;
	let c = if textured { [0, 1, 2].map(|k| w[0] * t.lt[0][k] + w[1] * t.lt[1][k] + w[2] * t.lt[2][k]) } else { t.col };
	let uv = [0, 1].map(|k| w[0] * t.uv[0][k] + w[1] * t.uv[1][k] + w[2] * t.uv[2][k]);
	let lod = [0, 1].map(|k| w[0] * t.lod.0[0][k] + w[1] * t.lod.0[1][k] + w[2] * t.lod.0[2][k]);
	[[x, y, z, dz], [sl[0], sl[1], lod[0], lod[1]], [c[0], c[1], c[2], -1.0], [uv[0], uv[1], textured as u8 as f32, t.lod.1 as u8 as f32]]
}

/// [b106 FPS1b] The margin (m) of `clear_of`: more than `vertex`'s slope step (0.02 m) plus any f32 rounding of world coordinates.
const CLEAR: f32 = 0.1;

/// [b106 FPS1b] True when both anchors of `s` lie more than `CLEAR` outside each box of `moved` on one same side (x below / above,
/// y below / above). `vertex` reads the craters only through `dz` at the anchors and `slope` at the point between them (on the
/// segment a..b) +- 0.02 m: every such sample then lies outside the crater's reach square, so outside its reach circle, where
/// crater_shape.rs `parts` returns (0, 0) before it reads D. So the vertex is bit for bit the same for any depth of the craters
/// whose reach squares (`Crater::reach`) are `moved`. NaN anywhere: false (the vertex is built again).
fn clear_of(s: &Sub, moved: &[[f32; 4]]) -> bool {
	let (a, b) = (s.a, s.b);
	moved.iter().all(|r| {
		(a[0] + CLEAR < r[0] && b[0] + CLEAR < r[0])
			|| (a[0] - CLEAR > r[2] && b[0] - CLEAR > r[2])
			|| (a[1] + CLEAR < r[1] && b[1] + CLEAR < r[1])
			|| (a[1] - CLEAR > r[3] && b[1] - CLEAR > r[3])
	})
}

/// How often `build` doubles the edge length before it leaves a crater out (TARGET x 8 at most).
const COARSER: u32 = 3;

/// [b91] K n2 (review 90 A-n2: build 90 coarsened every bowl at once, the newest too): the edge length per box of `plan` within
/// `cap` triangles. While over the cap, the box whose newest crater is the OLDEST gets the next coarser level (up to `COARSER`
/// doublings), then the next box: only older bowls coarsen, the newest keeps `TARGET` as long as it can. Each level is counted once
/// (per box) before any vertex is built. None: over the cap with every box at the coarsest.
fn fit_cap(surf: &Surface, plan: &Plan, cap: usize) -> Option<Vec<f32>> {
	let nb = plan.boxes.len();
	// The edge length of level l: TARGET doubled l times (exact in f32, as build 90's `target *= 2.0`).
	let at = |l: usize| TARGET * (1u32 << l) as f32;
	let mut counts = vec![count_boxes(surf, plan, TARGET)];
	let mut lvl = vec![0usize; nb];
	let mut order: Vec<usize> = (0..nb).collect();
	order.sort_by_key(|&b| plan.boxes[b].2);
	loop {
		if (0..nb).map(|b| counts[lvl[b]][b]).sum::<usize>() <= cap {
			return Some(lvl.iter().map(|&l| at(l)).collect());
		}
		let &b = order.iter().find(|&&b| lvl[b] < COARSER as usize)?;
		lvl[b] += 1;
		if counts.len() <= lvl[b] {
			counts.push(count_boxes(surf, plan, at(lvl[b])));
		}
	}
}

/// The crater mesh of `craters` (the NEWEST `MAX_VISUAL`: the source list grows at its end) over `surf`'s sand, at most `cap`
/// triangles. [b90] K1 / K4 (review 89 A-M1, A-m3): over the cap the mesh first gets coarser (`fit_cap`; [b91] K n2: the oldest
/// bowls first, up to `COARSER` doublings each: every accepted crater stays shown and cut); only then the OLDEST crater is left out
/// (with its hole rows). The triangles are counted per edge length before any vertex is built: one mesh per call, never one per
/// dropped crater. [b91] K n1 (build note): that last resort drops the oldest crater's bowl and hole while the collision still dents
/// it; practically unreachable (a Big 200 % crater at 0.8 m edges is about 1k triangles, the cap 200k).
/// [b106 FPS1b] Built from scratch (the crater worker calls `build_reusing`).
#[cfg(test)]
pub fn build(surf: &Surface, craters: &[Crater], cap: usize) -> CraterMesh {
	build_fresh(surf, craters, cap).0
}

/// [b106 FPS1b] The index stamps of the crater meshes (`CraterMesh::geom`): one per mesh built from scratch, unique in the process.
static GEOM: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// [b106 FPS1b] (review RV2-F2: every 2 cm settle step of any crater rebuilt the whole mesh: every `fit`, the plan, the counts at
/// each edge length, every vertex) What the crater worker's last `build_reusing` made, for the next list.
pub struct Last {
	/// The list it was built for and its cap.
	input: Vec<Crater>,
	cap: usize,
	/// Per shown crater (oldest first): its index in `input` and its hole.
	kept: Vec<(usize, Hole)>,
	plan: Plan,
	targets: Vec<f32>,
	/// The shown craters' depths and the vertices of the last mesh, its index stamp.
	depths: Vec<f32>,
	verts: Vec<Vert>,
	geom: u64,
	/// The last call: the plan was kept; the vertices it built (from scratch) or that changed (plan kept) (RAC_SNOW_LOG, tests).
	pub kept_plan: bool,
	pub built_verts: usize,
}

impl Last {
	/// `craters` differs from the last list at most in depths. Nothing of `build` but the vertices and the rows reads a depth:
	/// ground_crater.rs `fit` (`Probes::fit`: the centre, R and the rings of R), `clusters` (R, `reach`, the hole), `plan`,
	/// `pieces`, `count_boxes`, `fit_cap` and the cap's drop loop; so the shown craters, their holes, the plan and the targets of
	/// `craters` are the last ones, bit for bit.
	fn same_ground(&self, craters: &[Crater], cap: usize) -> bool {
		self.cap == cap
			&& self.input.len() == craters.len()
			&& self.input.iter().zip(craters).all(|(a, b)| a.at.map(f32::to_bits) == b.at.map(f32::to_bits) && a.r.to_bits() == b.r.to_bits())
	}
}

/// `build` from scratch, and what it made for `build_reusing`.
fn build_fresh(surf: &Surface, craters: &[Crater], cap: usize) -> (CraterMesh, Last) {
	let from = craters.len().saturating_sub(MAX_VISUAL);
	let mut kept: Vec<(usize, Hole)> = (from..craters.len()).filter_map(|i| fit(surf, &craters[i]).map(|h| (i, h))).collect();
	loop {
		let list: Vec<(Crater, Hole)> = kept.iter().map(|&(i, h)| (craters[i], h)).collect();
		let plan = plan(surf, &list);
		if let Some(targets) = fit_cap(surf, &plan, cap) {
			let built = mesh(surf, &list, &plan, &targets, None);
			let geom = GEOM.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
			let depths = list.iter().map(|x| x.0.d).collect();
			let built_verts = built.verts.len();
			let last = Last { input: craters.to_vec(), cap, kept, plan, targets, depths, verts: built.verts.clone(), geom, kept_plan: false, built_verts };
			return (CraterMesh { built, rows: rows(&list), shown: list.len(), geom }, last);
		}
		// Not reached with an empty list (no box: 0 triangles).
		kept.remove(0);
	}
}

/// [b106 FPS1b] `build` with the worker's `last`: when `craters` differs from the last list only in depths (a settle step,
/// ground_src.rs `settled_depth`) the plan and targets are kept (`Last::same_ground`) and only the vertices near a crater whose depth
/// changed are built again (`mesh` `keep`, `clear_of`); the mesh is `build`'s byte for byte (vertices, indices, runs, rows) and keeps
/// the last index stamp (the indices are the same). Else from scratch. `last` then holds this call's.
pub fn build_reusing(surf: &Surface, craters: &[Crater], cap: usize, last: &mut Option<Last>) -> CraterMesh {
	let Some(l) = last.as_mut().filter(|l| l.same_ground(craters, cap)) else {
		let (m, l) = build_fresh(surf, craters, cap);
		*last = Some(l);
		return m;
	};
	let list: Vec<(Crater, Hole)> = l.kept.iter().map(|&(i, h)| (craters[i], h)).collect();
	let moved: Vec<[f32; 4]> = list.iter().zip(&l.depths).filter(|((c, _), d)| c.d.to_bits() != d.to_bits()).map(|((c, _), _)| c.reach()).collect();
	let built = mesh(surf, &list, &l.plan, &l.targets, Some((&l.verts[..], &moved[..])));
	l.built_verts = built.verts.iter().zip(&l.verts).filter(|(a, b)| bytemuck::bytes_of(*a) != bytemuck::bytes_of(*b)).count();
	l.kept_plan = true;
	l.input.clear();
	l.input.extend_from_slice(craters);
	l.depths = list.iter().map(|x| x.0.d).collect();
	l.verts.clone_from(&built.verts);
	CraterMesh { built, rows: rows(&list), shown: list.len(), geom: l.geom }
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::ground_rows::row;

	/// A sand plane (slope `gx` along x) of 2 m squares over -8..8 m, every triangle textured with key 5 (uv = world xy / 4).
	fn sand(gx: f32) -> Surface {
		let mut s = Surface::default();
		s.id = 1;
		for j in -4..4 {
			for i in -4..4 {
				let (x, y) = (i as f32 * 2.0, j as f32 * 2.0);
				let p = |x: f32, y: f32| [x, y, gx * x];
				for q in [[p(x, y), p(x + 2.0, y), p(x + 2.0, y + 2.0)], [p(x, y), p(x + 2.0, y + 2.0), p(x, y + 2.0)]] {
					let mut t = Tri::plain(q, GroundKind::Sand, [0.6; 3]);
					t.tex = 5;
					t.uv = q.map(|v| [v[0] / 4.0, v[1] / 4.0]);
					t.lt = [[1.2; 3]; 3];
					s.push(t);
				}
			}
		}
		s
	}

	/// [b116 R] The fire's list is read back from the shown rows: centre on the hole's plane, R and D as listed; none from ZERO.
	#[test]
	fn the_craters_behind_the_rows_come_back() {
		let a = Crater::sized([1.0, 2.0, 0.3], 1.6, 0.4).unwrap();
		let b = Crater::sized([-4.0, 5.0, 1.0], 0.9, 0.2).unwrap();
		let h = |z: f32| Hole { z, gx: 0.1, gy: -0.2, r: 2.0 };
		let back = craters_of(&rows(&[(a, h(0.25)), (b, h(0.9))]));
		assert_eq!(back, vec![Crater { at: [1.0, 2.0, 0.25], ..a }, Crater { at: [-4.0, 5.0, 0.9], ..b }]);
		assert!(craters_of(&CraterU::ZERO).is_empty());
	}

	#[test]
	fn the_rim_alpha_is_one_inside_falls_and_is_zero_at_the_outer_rim() {
		let c = Crater::sized([1.0, 2.0, 0.0], 1.6, 0.4).unwrap();
		let at = |s: f32| rim_alpha(&[c], 1.0 + s * 1.6, 2.0);
		assert_eq!(at(0.0), 1.0);
		assert_eq!(at(1.08), 1.0);
		assert_eq!(at(ground_crater::RIM_OUT), 0.0);
		assert_eq!(at(2.0), 0.0);
		let mid = at(0.5 * (1.08 + ground_crater::RIM_OUT));
		assert!((mid - 0.5).abs() < 1e-4, "{mid}");
		assert!(at(1.12) > at(1.2) && at(1.2) > at(1.28));
		assert_eq!(rim_alpha(&[], 0.0, 0.0), 0.0, "no crater, no mesh");
	}

	#[test]
	fn the_mesh_covers_only_sand_under_the_crater_and_follows_the_profile() {
		let rows_ = [row(1, GroundKind::Sand), row(2, GroundKind::Snow)];
		let p = vec![[-4.0, -4.0, 0.0], [4.0, -4.0, 0.0], [4.0, 4.0, 0.0], [-4.0, 4.0, 0.0], [20.0, 20.0, 0.0], [24.0, 20.0, 0.0], [24.0, 24.0, 0.0]];
		// [b103] S4a: the far triangle is UNLISTED ground (no row): snow is diggable since R43, so it no longer stands for "no crater".
		let s = Surface::build(&rows_, &p, [(Some(1), [0, 1, 2]), (Some(1), [0, 2, 3]), (None, [4, 5, 6])].into_iter());
		let c = Crater::sized([0.0, 0.0, 0.0], 1.2, 0.32).expect("crater");
		let m = build(&s, &[c], CAP);
		let v = &m.built.verts;
		assert!(!v.is_empty() && m.built.idx.len() % 3 == 0 && m.shown == 1);
		let deepest = v.iter().map(|x| x[0][2]).fold(0.0f32, f32::min);
		assert!((deepest + 0.32).abs() < 0.02, "the bowl reaches D at the centre: {deepest}");
		let e = 1.2 * ground_crater::RIM_OUT + 1e-3;
		assert!(v.iter().all(|x| x[2][3] == -1.0 && x[0][0].abs() <= e && x[0][1].abs() <= e), "clipped to the crater's reach");
		assert_eq!(m.rows.0[2][1], 1.2, "all sand: the hole is the whole bowl");
		let far = Crater::sized([22.0, 21.0, 0.0], 1.0, 0.3).expect("crater");
		let m = build(&s, &[far], CAP);
		assert!(m.built.verts.is_empty() && m.shown == 0 && m.rows.0[0][0] == 0.0, "no crater mesh and no hole off the listed ground");
		// [b103] R43: listed snow is diggable: the same crater on it gets its mesh and its whole hole.
		let snow = Surface::build(&rows_, &p, [(Some(2), [0, 1, 2]), (Some(2), [0, 2, 3])].into_iter());
		let m = build(&snow, &[c], CAP);
		assert!(!m.built.verts.is_empty() && m.shown == 1, "snow gets a crater mesh");
		assert_eq!(m.rows.0[2][1], 1.2, "all snow: the hole is the whole bowl");
	}

	#[test]
	fn the_bowl_wears_the_ground_texture_and_light() {
		let s = sand(0.0);
		let c = Crater::sized([0.3, 0.1, 0.0], 1.6, 0.4).unwrap();
		let m = build(&s, &[c], CAP);
		assert_eq!(m.built.runs.len(), 1);
		assert_eq!(m.built.runs[0].0, 5, "the run is the ground's texture slot");
		for v in &m.built.verts {
			assert_eq!(v[3][2], 1.0, "textured");
			assert!((v[3][0] - v[0][0] / 4.0).abs() < 1e-4 && (v[3][1] - v[0][1] / 4.0).abs() < 1e-4, "uv follows the ground's mapping");
			assert!((v[2][0] - 1.2).abs() < 1e-5, "the ground's vertex light");
			let sl = ground_crater::slope(&[c], v[0][0], v[0][1], 0.02);
			assert!((v[1][0] - sl[0]).abs() < 1e-6 && (v[1][1] - sl[1]).abs() < 1e-6, "smooth slope per vertex");
		}
	}

	#[test]
	fn the_mesh_is_watertight_over_the_source_triangle_edges() {
		// Every edge used by exactly one triangle lies on the boundary of the reach box (inside, pieces meet without T-junctions
		// that open: edge points are the lerp of the anchors both sides share).
		let s = sand(0.1);
		let c = Crater::sized([0.7, -0.4, 0.07], 1.2, 0.32).unwrap();
		let m = build(&s, &[c], CAP);
		let b = c.reach();
		let k = |v: &Vert| [v[0][0].to_bits(), v[0][1].to_bits(), v[0][2].to_bits()];
		let mut edges = std::collections::HashMap::new();
		for tri in m.built.idx.chunks(3) {
			for e in 0..3 {
				let (p, q) = (k(&m.built.verts[tri[e] as usize]), k(&m.built.verts[tri[(e + 1) % 3] as usize]));
				*edges.entry(if p < q { (p, q) } else { (q, p) }).or_insert(0) += 1;
			}
		}
		let on_box = |p: [u32; 3]| {
			let (x, y) = (f32::from_bits(p[0]), f32::from_bits(p[1]));
			(x - b[0]).abs() < 1e-4 || (x - b[2]).abs() < 1e-4 || (y - b[1]).abs() < 1e-4 || (y - b[3]).abs() < 1e-4
		};
		// A T-junction leaves an open edge inside; with the lerp, the long edge's point coincides with the short side's vertex, so
		// count open edges whose ends are both inside the rim (s < RIM_OUT - 0.05) and not on the box.
		let inner = |p: [u32; 3]| {
			let (x, y) = (f32::from_bits(p[0]) - c.at[0], f32::from_bits(p[1]) - c.at[1]);
			(x * x + y * y).sqrt() < c.r * (ground_crater::RIM_OUT - 0.05)
		};
		let open: Vec<_> = edges.iter().filter(|(e, n)| **n == 1 && !on_box(e.0) && !on_box(e.1) && inner(e.0) && inner(e.1)).collect();
		// A T-junction is closed only when the finer side's points lie ON the coarser edge in 3D (z included: the lerp of the shared
		// anchors): every open inner edge is a piece of another open edge, or has a mesh vertex strictly inside it.
		let f = |p: [u32; 3]| p.map(f32::from_bits);
		let on = |v: [f32; 3], p: [f32; 3], q: [f32; 3]| {
			let d = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
			let l2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
			let t = ((v[0] - p[0]) * d[0] + (v[1] - p[1]) * d[1] + (v[2] - p[2]) * d[2]) / l2.max(1e-12);
			let e = [p[0] + d[0] * t - v[0], p[1] + d[1] * t - v[1], p[2] + d[2] * t - v[2]];
			(-1e-4..=1.0 + 1e-4).contains(&t) && e[0] * e[0] + e[1] * e[1] + e[2] * e[2] < 1e-8
		};
		let inside = |v: [f32; 3], p: [f32; 3], q: [f32; 3]| on(v, p, q) && v != p && v != q;
		for ((p, q), _) in &open {
			let (p, q) = (f(*p), f(*q));
			// The longer edge may itself end outside `inner` (its far end past the rim limit), so the search runs over every open edge.
			let piece = edges.iter().any(|((a, b), n)| *n == 1 && (f(*a), f(*b)) != (p, q) && on(p, f(*a), f(*b)) && on(q, f(*a), f(*b)));
			let split = m.built.verts.iter().any(|v| inside([v[0][0], v[0][1], v[0][2]], p, q));
			assert!(piece || split, "an open edge inside the crater: {p:?} - {q:?}");
		}
		assert!(m.shown == 1 && !m.built.idx.is_empty());
	}

	#[test]
	fn a_slope_gets_its_plane_and_the_whole_hole() {
		let s = sand(0.3);
		let c = Crater::sized([1.0, 1.0, 0.3], 1.6, 0.4).unwrap();
		let h = fit(&s, &c).expect("sand");
		assert!((h.gx - 0.3).abs() < 1e-3 && h.gy.abs() < 1e-3 && (h.z - 0.3).abs() < 1e-3, "{h:?}");
		assert_eq!(h.r, 1.6, "a 17 degree slope is cut over the whole bowl (the band follows the plane)");
	}

	#[test]
	fn the_hole_stops_where_the_sand_ends_and_a_crater_off_the_sand_is_not_drawn() {
		let s = sand(0.0);
		// Sand ends at x = 8: a crater at x = 7.2 has sand out to 0.8 m.
		let c = Crater::sized([7.2, 0.0, 0.0], 1.6, 0.4).unwrap();
		let h = fit(&s, &c).expect("sand at the centre");
		assert!(h.r <= 0.8 + 1e-4 && h.r >= 0.8 - 0.1 - 1e-4, "{h:?}");
		let edge = Crater::sized([7.9, 0.0, 0.0], 1.6, 0.4).unwrap();
		assert!(fit(&s, &edge).is_none(), "under half of the bowl on sand: not drawn (no lone rim)");
		assert!(fit(&s, &Crater::sized([0.0, 0.0, 1.0], 1.6, 0.4).unwrap()).is_none(), "1 m over the sand: not on it");
	}

	#[test]
	fn the_cap_coarsens_first_then_leaves_the_oldest_crater_out_with_its_hole() {
		let s = sand(0.0);
		let list = [Crater::sized([-4.0, 0.0, 0.0], 1.6, 0.4).unwrap(), Crater::sized([4.0, 0.0, 0.0], 1.6, 0.4).unwrap()];
		let one = build(&s, &list[..1], CAP).built.idx.len() / 3;
		let fine = |l: &[Crater], target: f32| {
			let hl: Vec<(Crater, Hole)> = l.iter().map(|c| (*c, fit(&s, c).unwrap())).collect();
			count(&s, &plan(&s, &hl), target)
		};
		assert_eq!(fine(&list[..1], TARGET), one, "the count is exactly what the mesh emits");
		// The cap of one crater at full detail: both stay shown (coarser), within the cap.
		let m = build(&s, &list, one);
		assert_eq!(m.shown, 2, "every accepted crater stays shown while a coarser mesh fits");
		assert_eq!(m.rows.0[0][0], 2.0);
		assert!(m.built.idx.len() / 3 <= one && !m.built.idx.is_empty());
		// The cap of the newest crater alone at the coarsest step: only it is left (the newer one, x = 4), with its hole rows.
		let last = fine(&list[1..], TARGET * 8.0);
		assert!(fine(&list, TARGET * 8.0) > last);
		let m = build(&s, &list, last);
		assert_eq!(m.shown, 1);
		assert_eq!(m.rows.0[0][0], 1.0, "the hole rows hold only the drawn crater");
		assert_eq!(m.rows.0[1][0], 4.0, "the oldest crater is the one left out");
		assert!(m.built.idx.len() / 3 <= last);
	}

	#[test]
	fn over_the_cap_only_the_older_bowl_coarsens() {
		// [b91] K n2 (review 90 A-n2): two disjoint craters, a cap between "both at TARGET" and "both coarser".
		let s = sand(0.0);
		let list = [Crater::sized([-4.0, 0.0, 0.0], 1.6, 0.4).unwrap(), Crater::sized([4.0, 0.0, 0.0], 1.6, 0.4).unwrap()];
		let alone = |c: &Crater, target: f32| count(&s, &plan(&s, &[(*c, fit(&s, c).unwrap())]), target);
		let (new_fine, old_fine, old_coarse) = (alone(&list[1], TARGET), alone(&list[0], TARGET), alone(&list[0], TARGET * 2.0));
		assert!(old_coarse < old_fine);
		let m = build(&s, &list, new_fine + old_coarse);
		assert_eq!(m.shown, 2);
		// The boxes are disjoint (x < -1.9 and x > 1.9): a triangle's first vertex names its box.
		let newer = m.built.idx.chunks(3).filter(|t| m.built.verts[t[0] as usize][0][0] > 0.0).count();
		assert_eq!(newer, new_fine, "the newest bowl keeps TARGET detail");
		assert_eq!(m.built.idx.len() / 3 - newer, old_coarse, "the older one is one step coarser");
	}

	#[test]
	fn only_the_newest_max_visual_craters_are_drawn() {
		let s = sand(0.0);
		let list: Vec<Crater> = (0..MAX_VISUAL + 3).map(|i| Crater::sized([-6.0 + 0.3 * i as f32, 0.0, 0.0], 0.5, 0.1).unwrap()).collect();
		let m = build(&s, &list, CAP);
		assert_eq!(m.shown, MAX_VISUAL);
		assert_eq!(m.rows.0[1][0], list[3].at[0], "the first row is the oldest kept crater");
	}

	#[test]
	fn the_probe_reach_above_is_under_up() {
		let s = sand(0.0);
		assert_eq!(s.under([0.5, 0.5, -ground_crater::UNDER_UP]).map(|g| g.1), Some(0.0), "0.6 m below the sand finds it");
		assert!(s.under([0.5, 0.5, -ground_crater::UNDER_UP - 0.01]).is_none(), "0.61 m below does not");
		// [b91] K m1: the reach below (ground_crater.rs `Probes::sand` answers from a kept probe by both bounds).
		assert_eq!(s.under([0.5, 0.5, ground_crater::UNDER_DOWN]).map(|g| g.1), Some(0.0), "1.5 m above the sand finds it");
		assert!(s.under([0.5, 0.5, ground_crater::UNDER_DOWN + 0.01]).is_none(), "1.51 m above does not");
	}

	/// [b91] K m1: a hash of (i, j) for the real-size test ground.
	fn hash(i: i32, j: i32) -> u32 {
		let mut v = (i as u32).wrapping_mul(0x9e37_79b1) ^ (j as u32).wrapping_mul(0x85eb_ca77);
		v ^= v >> 15;
		v = v.wrapping_mul(0x2c1b_3c6d);
		v ^= v >> 12;
		v.wrapping_mul(0x297a_2d39) ^ (v >> 15)
	}

	fn dune(x: f32, y: f32) -> f32 {
		0.6 * (x / 9.3).sin() + 0.5 * (y / 7.1).cos() + 0.05 * ((x + y) / 3.7).sin()
	}

	/// Grid vertex (i, j), jittered by +-0.3 m (shared by every square that uses it: watertight), on the dunes.
	fn vert(i: i32, j: i32) -> [f32; 3] {
		let h = hash(i, j);
		let jit = |v: u32| ((v & 0xffff) as f32 / 65535.0 - 0.5) * 0.6;
		let (x, y) = (1.5 * i as f32 + jit(h), 1.5 * j as f32 + jit(h >> 16));
		[x, y, dune(x, y)]
	}

	/// About one square in 23 has no listed triangle (a rock).
	fn rock(i: i32, j: i32) -> bool {
		hash(i + 7919, j) % 23 == 0
	}

	/// [b91] K m1: a real-size listed ground like the b89 / b90 logs' (39197 triangles): ~210 x 210 m of jittered 1.5 m squares over
	/// dunes, a snow strip at the sand's height (x 20..23), a raised snow ledge 0.2 m over the sand (x 40..46, y 60..120: a second
	/// floor) and rocks.
	fn dunes() -> Surface {
		let mut s = Surface::default();
		s.id = 2;
		for j in 0..140 {
			for i in 0..140 {
				if rock(i, j) {
					continue;
				}
				let q = [vert(i, j), vert(i + 1, j), vert(i + 1, j + 1), vert(i, j + 1)];
				let (cx, cy) = (1.5 * (i as f32 + 0.5), 1.5 * (j as f32 + 0.5));
				let kind = if (20.0..23.0).contains(&cx) { GroundKind::Snow } else { GroundKind::Sand };
				let ledge = (40.0..46.0).contains(&cx) && (60.0..120.0).contains(&cy);
				for (k, dz) in std::iter::once((kind, 0.0)).chain(ledge.then_some((GroundKind::Snow, 0.2))) {
					for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
						s.push(Tri::plain(t.map(|v| [v[0], v[1], v[2] + dz]), k, [0.6; 3]));
					}
				}
			}
		}
		s
	}

	/// Crater centres on `dunes`: open sand, around the snow strip, on and around the ledge, beside rocks. Two in three sit on the
	/// listed ground under them (as the source puts them), the rest on the dune formula +-0.3 m.
	fn dune_spots(s: &Surface) -> Vec<[f32; 3]> {
		let r = |k: i32, lo: f32, hi: f32| lo + (hash(k, 77) & 0xffff) as f32 / 65535.0 * (hi - lo);
		let mut v: Vec<[f32; 2]> = Vec::new();
		v.extend((0..160).map(|k| [r(k, 5.0, 205.0), r(k + 5000, 5.0, 205.0)]));
		v.extend((0..100).map(|k| [r(k + 10000, 17.0, 26.0), r(k + 15000, 5.0, 205.0)]));
		v.extend((0..100).map(|k| [r(k + 20000, 37.0, 49.0), r(k + 25000, 56.0, 124.0)]));
		for j in (0..140).step_by(3) {
			for i in 0..140 {
				if rock(i, j) && v.len() < 480 {
					v.push([1.5 * i as f32 + 0.75 + r(i * 140 + j, -1.6, 1.6), 1.5 * j as f32 + 0.75 + r(i * 140 + j + 30000, -1.6, 1.6)]);
				}
			}
		}
		v.into_iter()
			.enumerate()
			.map(|(k, [x, y])| {
				let g = dune(x, y);
				let z = if k % 3 == 2 { g + r(k as i32 + 40000, -0.3, 0.3) } else { s.under([x, y, g + 0.3]).map_or(g, |u| u.1) };
				[x, y, z]
			})
			.collect()
	}

	#[test]
	fn fit_and_accept_equal_the_reference_on_many_spots() {
		use ground_crater::CraterKind;
		let s = dunes();
		assert!(s.tris.len() > 37_000, "{}", s.tris.len());
		let under = |p: [f32; 3]| s.under(p);
		let spots = dune_spots(&s);
		assert!(spots.len() >= 400, "{}", spots.len());
		let hb = |h: Option<Hole>| h.map(|h| [h.z, h.gx, h.gy, h.r].map(f32::to_bits));
		let cb = |c: Option<Crater>| c.map(|c| [c.at[0], c.at[1], c.at[2], c.r, c.d].map(f32::to_bits));
		let (mut n, mut kept, mut shrunk) = (0, 0, 0);
		for at in &spots {
			for kind in [CraterKind::Small, CraterKind::Medium, CraterKind::Big] {
				for pct in [50.0, 100.0, 200.0] {
					let c = Crater::new(kind, *at, pct).unwrap();
					assert_eq!(hb(ground_crater::fit(&under, &c)), hb(ground_crater::fit_reference(&under, &c)), "fit {at:?} {kind:?} {pct}");
					let a = ground_crater::accept(&under, c);
					assert_eq!(cb(a), cb(ground_crater::accept_reference(&under, c)), "accept {at:?} {kind:?} {pct}");
					match a {
						Some(a) if a.r < c.r => shrunk += 1,
						Some(_) => kept += 1,
						None => {}
					}
					n += 1;
				}
			}
		}
		eprintln!("crater m1 equality: {n} craters, {kept} kept, {shrunk} shrunk, {} refused", n - kept - shrunk);
		assert!(kept > 100 && shrunk > 50 && n - kept - shrunk > 50, "the spots reach open sand and the edges");
	}

	#[test]
	fn accept_measures_big_200_on_a_real_size_surface() {
		use ground_crater::CraterKind;
		let s = dunes();
		let calls = std::cell::Cell::new(0u32);
		let counted = |p: [f32; 3]| {
			calls.set(calls.get() + 1);
			s.under(p)
		};
		let under = |p: [f32; 3]| s.under(p);
		// Per class (0 open sand = kept whole, 1 edge = shrunk or refused): blasts, old ms sum / max, new ms sum / max, old / new probes.
		let mut st = [[0f64; 7]; 2];
		for at in dune_spots(&s) {
			let c = Crater::new(CraterKind::Big, at, 200.0).unwrap();
			calls.set(0);
			let t = std::time::Instant::now();
			let old = ground_crater::accept_reference(&counted, c);
			let old_ms = t.elapsed().as_secs_f64() * 1e3;
			let t = std::time::Instant::now();
			let (new, new_n) = ground_crater::accept_probes(&under, c);
			let new_ms = t.elapsed().as_secs_f64() * 1e3;
			assert_eq!(old.map(|c| c.r.to_bits()), new.map(|c| c.r.to_bits()));
			assert!(new_n <= calls.get(), "never more probes than the reference");
			let e = &mut st[usize::from(old != Some(c))];
			e[0] += 1.0;
			e[1] += old_ms;
			e[2] = e[2].max(old_ms);
			e[3] += new_ms;
			e[4] = e[4].max(new_ms);
			e[5] += calls.get() as f64;
			e[6] += new_n as f64;
		}
		for (name, e) in ["open sand", "edge"].iter().zip(&st) {
			let b = e[0].max(1.0);
			eprintln!(
				"crater m1 Big 200 % {name}: {} blasts; old {:.3} ms mean {:.3} max {:.0} probes; new {:.3} ms mean {:.3} max {:.0} probes",
				e[0], e[1] / b, e[2], e[5] / b, e[3] / b, e[4], e[6] / b
			);
		}
		assert!(st.iter().map(|e| e[6]).sum::<f64>() < st.iter().map(|e| e[5]).sum::<f64>());
	}

	#[test]
	fn accept_keeps_open_sand_shrinks_at_the_edge_and_refuses_off_it() {
		let s = sand(0.0);
		let under = |p: [f32; 3]| s.under(p);
		let open = Crater::sized([0.0, 0.0, 0.0], 1.6, 0.4).unwrap();
		let a = ground_crater::accept(&under, open).expect("open sand");
		assert_eq!((a.at, a.r, a.d), (open.at, open.r, open.d), "unchanged on open sand");
		// Sand ends at x = 8: a crater at x = 7.2 is shrunk to its hole, the same shape (D / R kept), and its fit covers the whole R.
		let edge = Crater::sized([7.2, 0.0, 0.0], 1.6, 0.4).unwrap();
		let a = ground_crater::accept(&under, edge).expect("shrunk");
		assert!(a.r <= 0.8 + 1e-4 && a.r >= 0.6, "{a:?}");
		assert!((a.d / a.r - 0.4 / 1.6).abs() < 1e-4, "the same shape: {a:?}");
		assert_eq!(fit(&s, &a).expect("fits").r, a.r, "the mesh cuts the whole accepted radius");
		assert!(ground_crater::accept(&under, Crater::sized([7.9, 0.0, 0.0], 1.6, 0.4).unwrap()).is_none(), "off the sand: no crater");
	}

	/// [b132 K] A path decal 2 cm over the sand (PFD find a: a crater accepted at full size showed the ground below the decal): the
	/// accept through `under_open` refuses a crater centred on it, shrinks one beside it, keeps one clear of it; the mesh's `fit` agrees.
	#[test]
	fn accept_refuses_and_shrinks_at_a_decal_over_the_sand_and_keeps_open_sand() {
		let mut s = sand(0.0);
		let z = 0.02;
		// A decal strip x -1..1 over the whole y range of the sand.
		let n = s.mark_over([[[-1.0, -8.0, z], [1.0, -8.0, z], [1.0, 8.0, z]], [[-1.0, -8.0, z], [1.0, 8.0, z], [-1.0, 8.0, z]]].into_iter());
		assert_eq!(n, 2);
		let under = |p: [f32; 3]| s.under_open(p);
		assert!(ground_crater::accept(&under, Crater::sized([0.0, 0.0, 0.0], 1.6, 0.4).unwrap()).is_none(), "centred on the decal: refused");
		let beside = Crater::sized([2.2, 0.0, 0.0], 1.6, 0.4).unwrap();
		let a = ground_crater::accept(&under, beside).expect("shrunk beside the decal");
		assert!(a.r < beside.r - 0.1, "{a:?}");
		assert_eq!(fit(&s, &a).expect("fits").r, a.r, "the mesh cuts the whole accepted radius");
		let clear = Crater::sized([5.0, 0.0, 0.0], 1.6, 0.4).unwrap();
		let a = ground_crater::accept(&under, clear).expect("open sand");
		assert_eq!((a.at, a.r, a.d), (clear.at, clear.r, clear.d), "unchanged away from the decal");
	}

	#[test]
	fn the_worker_copy_of_every_listed_triangle_fits_as_the_source() {
		// [b91] K m2 (review 90 A-m2): a snow floor over the sand inside the crater (a ledge: within the probe windows). [b103] S4a: 0.2 m
		// (was 0.1): snow is diggable since R43, so the floor cuts the hole short only above the coverage tolerance BAND x 0.8 = 0.12 m.
		let mut s = sand(0.0);
		let p = |x: f32, y: f32| [x, y, 0.2];
		s.push(Tri::plain([p(1.2, -1.0), p(2.0, -1.0), p(2.0, 1.0)], GroundKind::Snow, [0.6; 3]));
		s.push(Tri::plain([p(1.2, -1.0), p(2.0, 1.0), p(1.2, 1.0)], GroundKind::Snow, [0.6; 3]));
		// The worker's surface: the triangles layer_job.rs `CraterJob::tick` sends, pushed again in their order.
		let copy = |keep: &dyn Fn(&Tri) -> bool| {
			let mut w = Surface::default();
			for t in s.tris.iter().filter(|t| keep(t)) {
				w.push(*t);
			}
			w
		};
		let (all, sand_only) = (copy(&|_| true), copy(&|t| t.kind == GroundKind::Sand));
		let hb = |h: Option<Hole>| h.map(|h| [h.z, h.gx, h.gy, h.r].map(f32::to_bits));
		let under = |q: [f32; 3]| s.under(q);
		let c = Crater::sized([0.0, 0.0, 0.0], 1.6, 0.4).unwrap();
		// [b103] coordinator: snow is diggable since R43, so the ledge no longer cuts the hole short (the sand under it is found near
		// the plane); it still tilts the least-squares plane (samples within 2 x BAND), so a copy without it fits another plane.
		let src = ground_crater::fit(&under, &c);
		let flat = fit(&sand_only, &c);
		assert!(src.is_some() && flat.is_some(), "both fit: {src:?} {flat:?}");
		assert_eq!(hb(fit(&all, &c)), hb(src), "the worker's copy of every listed triangle fits as the source");
		assert_eq!(ground_crater::accept(&|q| all.under(q), c), ground_crater::accept(&under, c));
		assert_ne!(hb(flat), hb(src), "a sand-only copy (build 89 / 90) misses the snow ledge: another plane {flat:?} vs {src:?}");
	}

	/// [b106 FPS1b] A settle step (depths only) through `build_reusing` gives `build`'s mesh byte for byte, keeps the plan and the
	/// index stamp, and builds again only the vertices near the settled crater; a moved / resized crater builds from scratch.
	#[test]
	fn a_settle_step_reuses_the_plan_and_gives_the_scratch_bytes() {
		let s = sand(0.1);
		let c = |x: f32, y: f32, r: f32, d: f32| Crater::sized([x, y, 0.1 * x], r, d).unwrap();
		// Two overlapping (one merged box), one alone, one off the sand (refused by `fit`).
		let base = vec![c(-3.0, -2.0, 1.2, 0.32), c(-1.6, -1.5, 0.8, 0.22), c(3.5, 3.0, 1.6, 0.4), c(30.0, 0.0, 1.0, 0.3)];
		let same = |a: &CraterMesh, b: &CraterMesh| {
			bytemuck::cast_slice::<Vert, u8>(&a.built.verts) == bytemuck::cast_slice::<Vert, u8>(&b.built.verts)
				&& a.built.idx == b.built.idx
				&& a.built.runs == b.built.runs
				&& bytemuck::bytes_of(&a.rows) == bytemuck::bytes_of(&b.rows)
				&& a.shown == b.shown
		};
		for cap in [CAP, 4000] {
			let mut list = base.clone();
			let mut last = None;
			let first = build_reusing(&s, &list, cap, &mut last);
			assert!(same(&first, &build(&s, &list, cap)) && (first.shown == 3 || cap != CAP) && !first.built.idx.is_empty());
			let total = first.built.verts.len();
			// One crater settles at a time, then two, then one to 0, then none (the same list again), then the refused one.
			for (step, who) in [vec![1], vec![2], vec![0, 2], vec![1], vec![], vec![3]].into_iter().enumerate() {
				for &i in &who {
					list[i].d = if step == 3 { 0.0 } else { list[i].d - 0.02 };
				}
				let m = build_reusing(&s, &list, cap, &mut last);
				let l = last.as_ref().unwrap();
				assert!(l.kept_plan && m.geom == first.geom, "cap {cap} step {step}: plan and stamp kept");
				assert!(same(&m, &build(&s, &list, cap)), "cap {cap} step {step}: byte for byte the scratch mesh");
				if who == [2] {
					assert!(l.built_verts > 0 && l.built_verts < total, "cap {cap}: only crater 2's vertices change: {} of {total}", l.built_verts);
				}
				if who.is_empty() || who == [3] {
					assert_eq!(l.built_verts, 0, "nothing shown settled");
				}
			}
			// A crater moved: from scratch, a new stamp, still the scratch bytes.
			list[2].at[0] += 0.25;
			let m = build_reusing(&s, &list, cap, &mut last);
			assert!(!last.as_ref().unwrap().kept_plan && m.geom != first.geom && same(&m, &build(&s, &list, cap)));
		}
	}

	#[test]
	fn the_rows_carry_the_hole_and_the_plane() {
		let c = Crater::sized([1.0, 2.0, 3.0], 1.2, 0.3).unwrap();
		let h = Hole { z: 3.1, gx: 0.2, gy: -0.1, r: 0.9 };
		let r = rows(&[(c, h)]).0;
		assert_eq!(r[0], [1.0, MAX_DEPTH, 0.0, 0.0]);
		assert_eq!(r[1], [1.0, 2.0, 3.1, 1.2]);
		assert_eq!(r[2], [0.3, 0.9, 0.2, -0.1]);
	}

	#[test]
	fn only_terrain_takes_the_lod_band() {
		// [b103 K] review A-m3: the far LOD allowance (`crater_lod_band`) only for terrain (fs_tfrag*); `fs` (ties, shrubs, world
		// meshes) keeps the 15 cm band, so a crate / rock top in a far crater is not cut.
		let s = crate::viewer::SHADER;
		assert!(s.contains("let band = 0.15 + select(0.0, crater_lod_band(w), lod);"));
		assert_eq!(s.matches("crater_hole(i.w, gn, true)").count(), 2, "fs_tfrag + fs_tfrag_lt96");
		assert_eq!(s.matches("crater_hole(i.w, gn, false)").count(), 1, "fs");
	}

	/// [b104 KN2] Every vertex carries its terrain face's LOD heights (b.zw) and forced-far flag (d.w); layer.wgsl adds them by depth.
	#[test]
	fn the_vertices_carry_the_faces_lod_heights() {
		let mut s = sand(0.0);
		for t in s.tris.iter_mut() {
			t.lod = ([[-0.5, -1.25]; 3], false);
		}
		let c = Crater::sized([0.3, 0.1, 0.0], 1.6, 0.4).unwrap();
		let v = build(&s, &[c], CAP).built.verts;
		assert!(!v.is_empty());
		assert!(v.iter().all(|x| (x[1][2] + 0.5).abs() < 1e-5 && (x[1][3] + 1.25).abs() < 1e-5 && x[3][3] == 0.0), "mid / far dz, not forced");
		for t in s.tris.iter_mut() {
			t.lod.1 = true;
		}
		assert!(build(&s, &[c], CAP).built.verts.iter().all(|x| x[3][3] == 1.0), "forced far");
		let w = include_str!("layer.wgsl");
		assert!(w.contains("return b.z * clamp((z - s) / s, 0.0, 1.0) + (b.w - b.z) * clamp((z - 2.0 * s) / s, 0.0, 1.0);"));
		assert!(w.contains("let p = vec3<f32>(a.xy, a.z + crater_lod_dz(a, b, d));"));
		// [b105 M, review A-m1] the print decal (ground.wgsl) moves by the very same function text
		let gw = include_str!("ground.wgsl");
		let body = &w[w.find("fn crater_lod_dz(").unwrap()..];
		let body = &body[..body.find("
}
").unwrap()];
		assert!(gw.contains(body), "ground.wgsl crater_lod_dz is layer.wgsl's");
		assert!(gw.contains("let m = vec3<f32>(v.xy, v.z + crater_lod_dz(v, b, d));"));
	}
}
