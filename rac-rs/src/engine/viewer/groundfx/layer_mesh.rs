//! [PC] Snow & sand, the knee-deep snow layer's mesh (b88\D\DESIGN.md section 3, layer.rs draws it): CPU-tessellated copies of the
//! listed SNOW triangles, grouped by centroid into `CHUNK_M` chunks whose level of detail follows the eye (finer than `NEAR[0]`,
//! `NEAR[1]`, coarse to the snow range, `HYST` metres of hysteresis). Crack-free: every edge has its own power-of-two segment count
//! from the finer of its two triangles' chunks, a triangle is cut into n x n (n >= every edge count), and a vertex on an edge carries
//! the two edge-grid anchors around it plus the lerp between them, so the shader displaces the same anchors from both sides (the
//! anchors are taken along the edge in one canonical direction, exact at the ends). Each anchor also carries its edge factor:
//! smoothstep(0, `EDGE_M`, horizontal distance to the listed area's boundary) (boundary = listed edges with no listed neighbour), a pure
//! function of the point, so both sides agree. The crater mesh (crater_mesh.rs) uses the same tessellator.
//! D2e: the mesh is only the smooth top of the snow (the trench is traced per pixel in layer.wgsl), it carries the ground's own
//! texture coordinates and vertex light, and it is built from its own copy of the listed triangles (layer_job.rs builds it on a
//! worker thread).
use super::keep_clear::Keep;
use super::surface::{Surface, Tri, NO_TEX};
use crate::ground_rows::GroundKind;
use std::collections::HashMap;

/// Chunk side (m).
pub const CHUNK_M: f32 = 8.0;
/// LOD ring radii (m): finer than the first, medium to the second, coarse to the snow range.
pub const NEAR: [f32; 2] = [12.0, 25.0];
/// LOD hysteresis (m).
pub const HYST: f32 = 2.0;
/// The most segments per triangle edge (D2d: 32 -> 64, so a 16 m edge still reaches the finest target).
pub const MAX_SEG: u32 = 64;
/// The taper (m) at the listed area's boundary.
pub const EDGE_M: f32 = 0.6;
/// The finest target edge (m), LOD 0 at High (D2e: 0.125 -> 0.25; the trench and the foot holes are traced per pixel, the mesh only
/// carries the smooth top: the puff noise, the 0.6 m taper, the clear map).
pub const FINE: f32 = 0.25;
const NONE: u32 = u32::MAX;

/// A layer vertex: (anchor A xyz, edge A), (anchor B xyz, edge B), (light rgb, t = the lerp A -> B; -1 = a crater-mesh vertex),
/// (texture u, v, 1 = textured (rgb = the vertex light) / 0 = rgb is the colour, 0).
pub type Vert = [[f32; 4]; 4];

/// A built mesh: vertices, indices and the runs per texture slot key (key, first index, index count), keys ascending.
#[derive(Default)]
pub struct Built {
	pub verts: Vec<Vert>,
	pub idx: Vec<u32>,
	pub runs: Vec<(u32, u32, u32)>,
}

/// A sub-vertex of a tessellated triangle: its two anchors on the edge grid (equal off the edges), the lerp between them and its
/// barycentric weights.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sub {
	pub a: [f32; 3],
	pub b: [f32; 3],
	pub t: f32,
	pub w: [f32; 3],
}

fn key(p: [f32; 3]) -> [u32; 3] {
	p.map(f32::to_bits)
}

fn lerp3(a: [f32; 3], b: [f32; 3], s: f32) -> [f32; 3] {
	[a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s, a[2] + (b[2] - a[2]) * s]
}

fn len3(a: [f32; 3], b: [f32; 3]) -> f32 {
	let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
	(d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// Point `k` of `m` on the canonical edge (a, b): exactly a and b at the ends.
fn anchor(a: [f32; 3], b: [f32; 3], k: u32, m: u32) -> [f32; 3] {
	if k == 0 {
		a
	} else if k >= m {
		b
	} else {
		lerp3(a, b, k as f32 / m as f32)
	}
}

/// Segments for an edge of `len` m at `target` m: a power of two, 1..=MAX_SEG.
pub fn segs(len: f32, target: f32) -> u32 {
	((len / target.max(1e-3)).ceil().max(1.0) as u32).next_power_of_two().min(MAX_SEG)
}

/// Tessellates `p` into n x n sub-triangles (n a power of two, every `m[e]` a power of two <= n; edge e runs p[e] -> p[(e+1) % 3]).
/// The sub-vertices go to `out` (row j, then i), the index triples (offset by `out`'s length before) to `idx`.
pub fn tessellate(p: &[[f32; 3]; 3], n: u32, m: [u32; 3], out: &mut Vec<Sub>, idx: &mut Vec<u32>) {
	let base = out.len() as u32;
	let nf = n as f32;
	for j in 0..=n {
		for i in 0..=(n - j) {
			let w = [(n - i - j) as f32 / nf, i as f32 / nf, j as f32 / nf];
			let pos = [0, 1, 2].map(|k| w[0] * p[0][k] + w[1] * p[1][k] + w[2] * p[2][k]);
			let corner = match (i, j) {
				(0, 0) => Some(p[0]),
				(i, 0) if i == n => Some(p[1]),
				(0, j) if j == n => Some(p[2]),
				_ => None,
			};
			// (edge, parameter from its start in 1/n)
			let on = if corner.is_some() {
				None
			} else if j == 0 {
				Some((0, i))
			} else if i + j == n {
				Some((1, j))
			} else if i == 0 {
				Some((2, n - j))
			} else {
				None
			};
			let s = match (corner, on) {
				(Some(c), _) => Sub { a: c, b: c, t: 0.0, w },
				(None, Some((e, c))) => {
					let (s0, s1) = (p[e], p[(e + 1) % 3]);
					let ((a, b), cc) = if key(s0) <= key(s1) { ((s0, s1), c) } else { ((s1, s0), n - c) };
					let me = m[e].clamp(1, n);
					let num = cc * me;
					let (k0, rem) = (num / n, num % n);
					let k1 = if rem > 0 { k0 + 1 } else { k0 };
					Sub { a: anchor(a, b, k0, me), b: anchor(a, b, k1, me), t: rem as f32 / nf, w }
				}
				_ => Sub { a: pos, b: pos, t: 0.0, w },
			};
			out.push(s);
		}
	}
	// Row offset: sum_{r<j} (n + 1 - r) = j (n + 1) - j (j - 1) / 2.
	let at = |i: u32, j: u32| base + j * (n + 1) - (j * j.saturating_sub(1)) / 2 + i;
	for j in 0..n {
		for i in 0..(n - j) {
			idx.extend([at(i, j), at(i + 1, j), at(i, j + 1)]);
			if i + 1 < n - j {
				idx.extend([at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]);
			}
		}
	}
}

/// Horizontal distance from `p` to segment (x0, y0, x1, y1).
fn seg_dist(p: [f32; 2], s: [f32; 4]) -> f32 {
	let (dx, dy) = (s[2] - s[0], s[3] - s[1]);
	let l2 = dx * dx + dy * dy;
	let t = if l2 > 0.0 { (((p[0] - s[0]) * dx + (p[1] - s[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
	let (qx, qy) = (s[0] + dx * t - p[0], s[1] + dy * t - p[1]);
	(qx * qx + qy * qy).sqrt()
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
	let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
	t * t * (3.0 - 2.0 * t)
}

/// The listed snow triangles of one surface, their adjacency, boundary and chunk LODs.
#[derive(Default)]
pub struct LayerMesh {
	/// The `Surface::id` it was made from.
	pub surface: u64,
	/// The listed triangles (a copy: the worker thread builds from it).
	tris: Vec<Tri>,
	/// Per local triangle the local neighbour across edge e (NONE = a boundary edge).
	nb: Vec<[u32; 3]>,
	chunk_of: Vec<(i32, i32)>,
	chunks: HashMap<(i32, i32), Vec<u32>>,
	lods: HashMap<(i32, i32), u8>,
	/// Boundary segments per 1 m cell (every cell their box touches).
	boundary: HashMap<(i32, i32), Vec<[f32; 4]>>,
	/// Welded vertex light (mean of the triangles' vertex light at that point).
	light: HashMap<[u32; 3], [f32; 3]>,
	/// [b109 S] The faces the layer leaves uncovered (keep_clear.rs): the edge factor is multiplied by their keep factor.
	keep: std::sync::Arc<Keep>,
	/// [b110 K] m5: the keep reach in force (snow depth + `keep_clear::OVER`, the worker sets it per build); None = the scene build's.
	keep_reach: Option<f32>,
}

impl LayerMesh {
	/// The layer of `surf`'s listed triangles of `kind`.
	pub fn new(surf: &Surface, kind: GroundKind) -> LayerMesh {
		let keep = if kind == GroundKind::Snow { surf.keep.clone() } else { Default::default() };
		LayerMesh::from_tris(surf.id, surf.tris.iter().filter(|t| t.kind == kind).copied().collect()).with_keep(keep)
	}

	/// [b109 S] The same layer leaving `keep`'s faces uncovered.
	pub fn with_keep(mut self, keep: std::sync::Arc<Keep>) -> LayerMesh {
		self.keep = keep;
		self
	}

	/// [b110 K] m5: the keep reach for the next builds (the snow depth in force + `keep_clear::OVER`).
	pub fn set_keep_reach(&mut self, reach: f32) {
		self.keep_reach = Some(reach);
	}

	/// The layer of `tris` (one kind) of surface `id`.
	pub fn from_tris(id: u64, tris: Vec<Tri>) -> LayerMesh {
		let mut l = LayerMesh { surface: id, ..LayerMesh::default() };
		let mut edges: HashMap<([u32; 3], [u32; 3]), (u32, usize)> = HashMap::new();
		let mut col: HashMap<[u32; 3], ([f32; 3], f32)> = HashMap::new();
		for t in &tris {
			let li = l.nb.len() as u32;
			l.nb.push([NONE; 3]);
			let c = [0, 1].map(|k| (t.p[0][k] + t.p[1][k] + t.p[2][k]) / 3.0);
			let ch = ((c[0] / CHUNK_M).floor() as i32, (c[1] / CHUNK_M).floor() as i32);
			l.chunk_of.push(ch);
			l.chunks.entry(ch).or_default().push(li);
			for e in 0..3 {
				let (a, b) = (key(t.p[e]), key(t.p[(e + 1) % 3]));
				let k = if a <= b { (a, b) } else { (b, a) };
				match edges.get(&k) {
					Some(&(o, oe)) if l.nb[o as usize][oe] == NONE => {
						l.nb[o as usize][oe] = li;
						l.nb[li as usize][e] = o;
					}
					Some(_) => {}
					None => {
						edges.insert(k, (li, e));
					}
				}
				let w = col.entry(key(t.p[e])).or_insert(([0.0; 3], 0.0));
				let c = t.lt[e];
				(w.0[0], w.0[1], w.0[2], w.1) = (w.0[0] + c[0], w.0[1] + c[1], w.0[2] + c[2], w.1 + 1.0);
			}
		}
		l.tris = tris;
		for (li, nb) in l.nb.iter().enumerate() {
			let t = &l.tris[li];
			for e in (0..3).filter(|&e| nb[e] == NONE) {
				let (a, b) = (t.p[e], t.p[(e + 1) % 3]);
				let s = [a[0], a[1], b[0], b[1]];
				let (x0, x1) = (a[0].min(b[0]).floor() as i32, a[0].max(b[0]).floor() as i32);
				let (y0, y1) = (a[1].min(b[1]).floor() as i32, a[1].max(b[1]).floor() as i32);
				if (x1 - x0 + 1) as i64 * (y1 - y0 + 1) as i64 > 4096 {
					continue; // (a boundary edge over 60 m: none in the listed ground)
				}
				for y in y0..=y1 {
					for x in x0..=x1 {
						l.boundary.entry((x, y)).or_default().push(s);
					}
				}
			}
		}
		l.light = col.into_iter().map(|(k, (c, n))| (k, [c[0] / n, c[1] / n, c[2] / n])).collect();
		l
	}

	pub fn is_empty(&self) -> bool {
		self.tris.is_empty()
	}

	/// The edge factor at `p`: 0 on the listed area's boundary, 1 from `EDGE_M` inside; [b109 S] times the keep factor (0 under a
	/// kept face, 1 from `keep_clear::TAPER_M` outside it).
	pub fn edge(&self, p: [f32; 3]) -> f32 {
		let k = self.keep.factor_at(p, self.keep_reach.unwrap_or_else(|| self.keep.live()));
		if k <= 0.0 {
			return 0.0;
		}
		k * self.boundary_edge(p)
	}

	fn boundary_edge(&self, p: [f32; 3]) -> f32 {
		let c = (p[0].floor() as i32, p[1].floor() as i32);
		let mut d = EDGE_M;
		for dy in -1..=1 {
			for dx in -1..=1 {
				for s in self.boundary.get(&(c.0 + dx, c.1 + dy)).into_iter().flatten() {
					d = d.min(seg_dist([p[0], p[1]], *s));
				}
			}
		}
		smoothstep(0.0, EDGE_M, d)
	}

	/// Moves the chunk LODs to the eye: 0 / 1 / 2 inside `NEAR` and `range`, 3 = not drawn. True = one changed (rebuild).
	pub fn update(&mut self, eye: [f32; 3], range: f32) -> bool {
		let raw = |d: f32| -> u8 {
			if d < NEAR[0] {
				0
			} else if d < NEAR[1] {
				1
			} else if d < range {
				2
			} else {
				3
			}
		};
		let mut changed = false;
		for c in self.chunks.keys() {
			let (x0, y0) = (c.0 as f32 * CHUNK_M, c.1 as f32 * CHUNK_M);
			let dx = (x0 - eye[0]).max(eye[0] - x0 - CHUNK_M).max(0.0);
			let dy = (y0 - eye[1]).max(eye[1] - y0 - CHUNK_M).max(0.0);
			let d = (dx * dx + dy * dy).sqrt();
			let old = self.lods.get(c).copied();
			let mut l = raw(d);
			if let Some(o) = old {
				if l > o {
					l = raw(d - HYST).max(o);
				} else if l < o {
					l = raw(d + HYST).min(o);
				}
			}
			if old != Some(l) {
				self.lods.insert(*c, l);
				changed = true;
			}
		}
		changed
	}

	fn lod(&self, local: u32) -> u8 {
		if local == NONE {
			return 3;
		}
		self.lods.get(&self.chunk_of[local as usize]).copied().unwrap_or(3)
	}

	/// The mesh at the current LODs (`coarse` extra halvings of the targets, Low = 1), at most `cap` triangles (the targets are halved
	/// up to 3 more times to fit), in runs per texture slot key.
	pub fn build(&self, coarse: u32, cap: usize) -> Built {
		let target = |lod: u8, bias: u32| FINE * (1u32 << (lod.min(3) as u32 + coarse + bias)) as f32;
		let mut bias = 0;
		let mut plan = loop {
			let mut plan = Vec::new();
			let mut total = 0usize;
			for (li, t) in self.tris.iter().enumerate() {
				let lod = self.lod(li as u32);
				if lod > 2 {
					continue;
				}
				let p = &t.p;
				let mut m = [1u32; 3];
				let mut longest = 0.0f32;
				for e in 0..3 {
					let len = len3(p[e], p[(e + 1) % 3]);
					longest = longest.max(len);
					m[e] = segs(len, target(lod.min(self.lod(self.nb[li][e])), bias));
				}
				let n = segs(longest, target(lod, bias)).max(m[0]).max(m[1]).max(m[2]);
				total += (n * n) as usize;
				plan.push((li, n, m));
			}
			if total <= cap || bias >= 3 {
				break plan;
			}
			bias += 1;
		};
		plan.sort_by_key(|e| self.tris[e.0].tex);
		let (mut out, mut subs, mut local) = (Built::default(), Vec::new(), Vec::new());
		for (li, n, m) in plan {
			let t = &self.tris[li];
			subs.clear();
			local.clear();
			let base = out.verts.len() as u32;
			tessellate(&t.p, n, m, &mut subs, &mut local);
			let textured = t.tex != NO_TEX;
			let lts = [0, 1, 2].map(|k| self.light.get(&key(t.p[k])).copied().unwrap_or(t.lt[k]));
			for s in &subs {
				let ea = self.edge(s.a);
				let eb = if s.a == s.b { ea } else { self.edge(s.b) };
				let c = if textured { [0, 1, 2].map(|k| s.w[0] * lts[0][k] + s.w[1] * lts[1][k] + s.w[2] * lts[2][k]) } else { t.col };
				let uv = [0, 1].map(|k| s.w[0] * t.uv[0][k] + s.w[1] * t.uv[1][k] + s.w[2] * t.uv[2][k]);
				out.verts.push([[s.a[0], s.a[1], s.a[2], ea], [s.b[0], s.b[1], s.b[2], eb], [c[0], c[1], c[2], s.t], [uv[0], uv[1], textured as u8 as f32, 0.0]]);
			}
			let first = out.idx.len() as u32;
			out.idx.extend(local.iter().map(|&i| i + base));
			match out.runs.last_mut() {
				Some(r) if r.0 == t.tex => r.2 += local.len() as u32,
				_ => out.runs.push((t.tex, first, local.len() as u32)),
			}
		}
		out
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::viewer::groundfx::surface::Tri;

	fn snow(p: [[f32; 3]; 3]) -> Tri {
		Tri::plain(p, GroundKind::Snow, [0.9; 3])
	}

	/// Two triangles over the square 0..4: the shared edge (0,0)-(4,4).
	fn square() -> Surface {
		let mut s = Surface::default();
		s.push(snow([[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 4.0, 0.0]]));
		s.push(snow([[0.0, 0.0, 0.0], [4.0, 4.0, 0.0], [0.0, 4.0, 0.0]]));
		s.id = 7;
		s
	}

	#[test]
	fn a_tessellation_has_n_squared_triangles_and_its_corners() {
		let p = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
		for n in [1u32, 2, 4, 8, 32] {
			let (mut v, mut i) = (Vec::new(), Vec::new());
			tessellate(&p, n, [n; 3], &mut v, &mut i);
			assert_eq!(v.len() as u32, (n + 1) * (n + 2) / 2);
			assert_eq!(i.len() as u32, 3 * n * n);
			assert!(i.iter().all(|&k| (k as usize) < v.len()));
			for c in p {
				assert!(v.iter().any(|s| s.a == c && s.b == c && s.t == 0.0));
			}
		}
	}

	/// The same edge cut 8 times on one side and 2 on the other: every anchor of the finer side is a vertex of the coarser side, so a
	/// displacement of the anchors gives one polyline from both sides (no crack).
	#[test]
	fn a_shared_edge_is_crack_free_between_levels() {
		let (a, b, c, d) = ([0.0f32, 0.0, 0.3], [3.7f32, 1.1, 0.9], [1.0f32, 3.0, 0.2], [3.0f32, -2.0, 0.1]);
		let (mut fine, mut fi) = (Vec::new(), Vec::new());
		tessellate(&[a, b, c], 8, [2, 8, 8], &mut fine, &mut fi);
		let (mut coarse, mut ci) = (Vec::new(), Vec::new());
		tessellate(&[b, a, d], 2, [2, 2, 2], &mut coarse, &mut ci);
		let on_coarse: Vec<[f32; 3]> = coarse.iter().filter(|s| s.t == 0.0 && s.a == s.b).map(|s| s.a).collect();
		let edge_fine: Vec<&Sub> = fine.iter().filter(|s| s.w[2] == 0.0).collect();
		assert_eq!(edge_fine.len(), 9);
		for s in edge_fine {
			assert!(on_coarse.contains(&s.a) && on_coarse.contains(&s.b), "anchor {:?} / {:?} not a coarse vertex", s.a, s.b);
			assert!((0.0..1.0).contains(&s.t));
		}
		// The coarse side's middle vertex is the midpoint anchor of the canonical edge, the same bits as the fine side's.
		let mid = coarse.iter().find(|s| s.w[2] == 0.0 && s.w[0] == 0.5).expect("middle");
		assert!(fine.iter().any(|s| s.a == mid.a && s.t == 0.0));
	}

	#[test]
	fn the_edge_factor_is_zero_on_the_boundary_and_one_inside() {
		let s = square();
		let l = LayerMesh::new(&s, GroundKind::Snow);
		assert_eq!(l.tris.len(), 2);
		assert!(l.nb[0].iter().filter(|&&n| n != NONE).count() == 1, "the diagonal is shared");
		assert_eq!(l.edge([2.0, 0.0, 0.0]), 0.0);
		assert_eq!(l.edge([2.0, 2.0, 0.0]), 1.0, "the shared diagonal is no boundary");
		let a = l.edge([2.0, 0.2, 0.0]);
		let b = l.edge([2.0, 0.4, 0.0]);
		assert!(0.0 < a && a < b && b < 1.0);
	}

	#[test]
	fn a_kept_plate_on_the_snow_takes_the_layer_down_b109() {
		let mut s = square();
		let plate = [[[1.0, 1.0, 0.08], [3.0, 1.0, 0.08], [3.0, 3.0, 0.08]], [[1.0, 1.0, 0.08], [3.0, 3.0, 0.08], [1.0, 3.0, 0.08]]];
		s.keep = std::sync::Arc::new(Keep::find(&s, 0.45, plate.into_iter()));
		let l = LayerMesh::new(&s, GroundKind::Snow);
		assert_eq!(l.edge([2.0, 2.0, 0.0]), 0.0, "under the plate");
		assert_eq!(l.edge([2.0, 3.6, 0.0]), l.boundary_edge([2.0, 3.6, 0.0]), "past the taper: the boundary factor alone");
		assert!(LayerMesh::new(&s, GroundKind::Sand).keep.is_empty(), "only the snow layer keeps");
		// [b110 K] m5: a plate 0.6 m over the snow, taken up to the deepest option: buried at 30 cm, cleared at 60 cm.
		let high = [[[1.0, 1.0, 0.6], [3.0, 1.0, 0.6], [3.0, 3.0, 0.6]], [[1.0, 1.0, 0.6], [3.0, 3.0, 0.6], [1.0, 3.0, 0.6]]];
		let mut k = Keep::new(0.45, 0.75);
		k.add(&s, high.into_iter());
		s.keep = std::sync::Arc::new(k);
		let mut l = LayerMesh::new(&s, GroundKind::Snow);
		assert_eq!(l.edge([2.0, 2.0, 0.0]), l.boundary_edge([2.0, 2.0, 0.0]), "the scene build's depth: buried");
		l.set_keep_reach(0.75);
		assert_eq!(l.edge([2.0, 2.0, 0.0]), 0.0, "the deeper snow chosen later: uncovered");
	}

	#[test]
	fn lods_follow_the_eye_with_hysteresis_and_the_cap_coarsens() {
		let s = square();
		let mut l = LayerMesh::new(&s, GroundKind::Snow);
		assert!(l.update([2.0, 2.0, 0.0], 40.0));
		assert!(!l.update([2.0, 2.0, 0.0], 40.0));
		let b = l.build(0, 1_000_000);
		assert!(!b.verts.is_empty() && b.idx.len() % 3 == 0);
		assert_eq!(b.idx.len() / 3, 2 * 32 * 32, "the longest edge decides: the 5.66 m diagonal at 25 cm = 23 -> 32 segments (power of two)");
		assert_eq!(b.runs, vec![(crate::viewer::groundfx::surface::NO_TEX, 0, b.idx.len() as u32)], "one run, untextured");
		assert!(b.verts.iter().all(|v| v[3][2] == 0.0 && v[2][..3] == [0.9; 3]), "untextured: the colour");
		let i2 = l.build(0, 300).idx;
		assert!(i2.len() / 3 <= 2 * 8 * 8);
		// 13 m from the chunk's edge (the square lies in chunk (0, 0), CHUNK_M wide): still LOD 0 inside the hysteresis, LOD 1 past it.
		assert!(!l.update([CHUNK_M + 13.0, 2.0, 0.0], 40.0));
		assert!(l.update([CHUNK_M + 14.5, 2.0, 0.0], 40.0));
		assert!(l.update([CHUNK_M + 50.0, 2.0, 0.0], 40.0));
		assert!(l.build(0, 1_000_000).verts.is_empty(), "beyond the range nothing is drawn");
	}
}
