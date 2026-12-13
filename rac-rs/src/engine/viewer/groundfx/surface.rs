//! [PC] Snow & sand: the level's listed ground (`Pack::ground`) as triangles in a 2D grid of `TILE` metre tiles, built once at level load
//! from the near-LOD terrain (tfrag) faces whose texture identity is listed. `under` finds the ground below a point (the hero's feet), and
//! `tris_in` gives the triangles of a tile (the decal mesh is made of the tiles that hold prints, mod.rs).
use crate::ground_rows::{kind_of, GroundKind, GroundRow};
use std::collections::HashMap;

/// Tile side (m).
pub const TILE: f32 = 2.0;

/// A listed ground triangle (world positions) and its kind.
#[derive(Clone, Copy, Debug)]
pub struct Tri {
	pub p: [[f32; 3]; 3],
	pub kind: GroundKind,
	/// The lit colour of the ground there (texture mean times the vertex light, 0..1): what a puff kicked up from it looks like.
	pub col: [f32; 3],
	/// [PC] D2e (the snow layer copies the ground's look): per vertex the texture coordinates and the light (1 = the texture as
	/// is, up to 2 as the level shader), and the scene's texture slot key (`NO_TEX` = none: the layer draws `col`).
	pub uv: [[f32; 2]; 3],
	pub lt: [[f32; 3]; 3],
	pub tex: u32,
	/// [b104 KN2] Terrain LOD: per corner the drawn height change (m) at the full mid / far shape against `p` (formats terrain.rs
	/// `pose` at weight 1), and whether the fragment always draws its far mesh (`force_far`). Zero / false off the terrain.
	pub lod: ([[f32; 2]; 3], bool),
}

/// `Tri::tex` of a triangle without a texture slot.
pub const NO_TEX: u32 = u32::MAX;

impl Tri {
	/// A triangle without texture data (tests, `Surface::build`).
	pub fn plain(p: [[f32; 3]; 3], kind: GroundKind, col: [f32; 3]) -> Tri {
		Tri { p, kind, col, uv: [[0.0; 2]; 3], lt: [[1.0; 3]; 3], tex: NO_TEX, lod: ([[0.0; 2]; 3], false) }
	}
}

#[derive(Default)]
pub struct Surface {
	pub tris: Vec<Tri>,
	grid: HashMap<(i32, i32), Vec<u32>>,
	/// The mean colour (0..1) of the listed textures of each kind (the kicked-up puffs), indexed by `GroundKind as usize`: [snow, sand,
	/// dirt]. [b103 K] B1: was [_; 2], so a dirt burst indexed past it (renderer panic on every blast on dirt).
	pub colour: [[f32; 3]; 3],
	/// Which scene build made it (`collect`; 0 = none): a new id starts the prints over.
	pub id: u64,
	/// [b109 S] The unlisted faces lying on / just over the listed snow that the snow layer leaves uncovered (keep_clear.rs).
	pub keep: std::sync::Arc<super::keep_clear::Keep>,
	/// [b132 K] The unlisted up-facing faces (a path decal, a worn patch) lying `OVER_DOWN`..`OVER_UP` m over listed ground (`mark_over`):
	/// the crater accept treats the ground under one as no diggable ground (`under_open`), so a crater shrinks or is refused at a decal
	/// instead of showing the ground below it in its bowl.
	pub over: Vec<[[f32; 3]; 3]>,
	over_grid: HashMap<(i32, i32), Vec<u32>>,
}

/// [b132 K] An unlisted face counts as lying over the ground when it is at most this high above it (m) ...
pub const OVER_UP: f32 = 0.15;
/// ... and at most this far below it.
pub const OVER_DOWN: f32 = 0.02;

/// The tile of world point (x, y).
pub fn tile(x: f32, y: f32) -> (i32, i32) {
	((x / TILE).floor() as i32, (y / TILE).floor() as i32)
}

/// [b104] RV2-B1: tile span `hi - lo` in i64 (no wrap at the saturated ends).
fn span(lo: i32, hi: i32) -> i64 {
	hi as i64 - lo as i64
}

/// The light on a face (per channel, `cap` at most): the mean of its three vertex colours (1 = the texture as is); 1 when a
/// vertex has none.
pub(crate) fn vertex_light(c: &[Option<[f32; 4]>; 3], cap: f32) -> [f32; 3] {
	let [Some(a), Some(b), Some(d)] = *c else { return [1.0; 3] };
	let m = |k: usize| ((a[k] + b[k] + d[k]) / 3.0).clamp(0.0, cap);
	[m(0), m(1), m(2)]
}

pub(crate) fn up_facing(p: &[[f32; 3]; 3]) -> bool {
	let (u, v) = (sub(p[1], p[0]), sub(p[2], p[0]));
	let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
	let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
	// Walkable: within ~55 degrees of flat (either winding).
	len > 1e-9 && (n[2] / len).abs() > 0.55
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
	[a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

impl Surface {
	/// The listed triangles of `faces` (texture identity per face via `tex_of`; None = not a texture) over `positions`.
	pub fn build(rows: &[GroundRow], positions: &[[f32; 3]], faces: impl Iterator<Item = (Option<u64>, [u32; 3])>) -> Surface {
		let mut s = Surface::default();
		for (tex, f) in faces {
			let Some(kind) = tex.and_then(|t| kind_of(rows, t)) else { continue };
			let Some(p) = f.iter().map(|&i| positions.get(i as usize).copied()).collect::<Option<Vec<_>>>() else { continue };
			let p = [p[0], p[1], p[2]];
			if up_facing(&p) {
				s.push(Tri::plain(p, kind, [0.6; 3]));
			}
		}
		s
	}

	/// Adds one triangle to every tile its bounding box touches.
	pub fn push(&mut self, t: Tri) {
		let id = self.tris.len() as u32;
		// [b104] RV2-B1: a non-finite vertex (corrupt / swapped mesh data) is dropped; spans in i64 (the i32 tile cast saturates,
		// so `hi - lo` could wrap past the guard and loop ~4e9^2 tiles).
		if !t.p.iter().flatten().all(|v| v.is_finite()) {
			return;
		}
		let lo = tile(t.p.iter().map(|v| v[0]).fold(f32::MAX, f32::min), t.p.iter().map(|v| v[1]).fold(f32::MAX, f32::min));
		let hi = tile(t.p.iter().map(|v| v[0]).fold(f32::MIN, f32::max), t.p.iter().map(|v| v[1]).fold(f32::MIN, f32::max));
		if span(lo.0, hi.0) > 64 || span(lo.1, hi.1) > 64 {
			return; // (a huge sliver: not ground anyone walks on in one step)
		}
		self.tris.push(t);
		for ty in lo.1..=hi.1 {
			for tx in lo.0..=hi.0 {
				self.grid.entry((tx, ty)).or_default().push(id);
			}
		}
	}

	pub fn is_empty(&self) -> bool {
		self.tris.is_empty()
	}

	/// [b132 K] Takes the faces of `faces` (up-facing, unlisted; the caller's list) that lie over listed sand / dirt: the centre or a
	/// corner pulled in toward the centre is over it by `-OVER_DOWN`..`OVER_UP`. How many were taken.
	pub fn mark_over(&mut self, faces: impl Iterator<Item = [[f32; 3]; 3]>) -> usize {
		let n = self.over.len();
		for p in faces {
			if !p.iter().flatten().all(|v| v.is_finite()) {
				continue;
			}
			let c = [0, 1, 2].map(|j| (p[0][j] + p[1][j] + p[2][j]) / 3.0);
			let pulled = |v: [f32; 3]| [0, 1, 2].map(|j| v[j] + (c[j] - v[j]) * 0.3);
			if ![c].into_iter().chain(p.iter().map(|&v| pulled(v))).any(|q| self.over_ground(q)) {
				continue;
			}
			let id = self.over.len() as u32;
			let lo = tile(p.iter().map(|v| v[0]).fold(f32::MAX, f32::min), p.iter().map(|v| v[1]).fold(f32::MAX, f32::min));
			let hi = tile(p.iter().map(|v| v[0]).fold(f32::MIN, f32::max), p.iter().map(|v| v[1]).fold(f32::MIN, f32::max));
			if span(lo.0, hi.0) > 64 || span(lo.1, hi.1) > 64 {
				continue;
			}
			self.over.push(p);
			for ty in lo.1..=hi.1 {
				for tx in lo.0..=hi.0 {
					self.over_grid.entry((tx, ty)).or_default().push(id);
				}
			}
		}
		self.over.len() - n
	}

	/// Whether test point `q` of an unlisted face lies over listed non-snow ground by `-OVER_DOWN`..`OVER_UP`.
	fn over_ground(&self, q: [f32; 3]) -> bool {
		matches!(self.under_tri(q), Some((t, z)) if t.kind != GroundKind::Snow && q[2] - z >= -OVER_DOWN && q[2] - z <= OVER_UP)
	}

	/// Whether an overlay face covers the ground at (x, y, z): its height at (x, y) within `-OVER_DOWN`..`OVER_UP` of `z`.
	pub fn covered(&self, x: f32, y: f32, z: f32) -> bool {
		self.over_grid.get(&tile(x, y)).is_some_and(|v| {
			v.iter().any(|&i| height_at(&self.over[i as usize], x, y).is_some_and(|h| h - z >= -OVER_DOWN && h - z <= OVER_UP))
		})
	}

	/// [b132 K] `under` for the crater accept / fit: the same answer, except that listed sand or dirt under an overlay face
	/// (`covered`) answers None (a bowl there would show the ground below the decal). Snow is left to `keep`.
	pub fn under_open(&self, p: [f32; 3]) -> Option<(GroundKind, f32)> {
		let (k, z) = self.under(p)?;
		(k == GroundKind::Snow || self.over.is_empty() || !self.covered(p[0], p[1], z)).then_some((k, z))
	}

	/// The triangles touching tile `t`.
	pub fn tris_in(&self, t: (i32, i32)) -> &[u32] {
		self.grid.get(&t).map_or(&[], |v| &v[..])
	}

	/// The listed ground under point `p`: the highest triangle whose height at p.xy is at most 0.6 m above p.z and at most 1.5 m below
	/// it. (kind, ground height).
	pub fn under(&self, p: [f32; 3]) -> Option<(GroundKind, f32)> {
		self.under_tri(p).map(|(t, z)| (t.kind, z))
	}

	/// `under`, with the triangle itself.
	pub fn under_tri(&self, p: [f32; 3]) -> Option<(&Tri, f32)> {
		let mut best: Option<(&Tri, f32)> = None;
		for &i in self.tris_in(tile(p[0], p[1])) {
			let t = &self.tris[i as usize];
			let Some(z) = height_at(&t.p, p[0], p[1]) else { continue };
			if z <= p[2] + 0.6 && z >= p[2] - 1.5 && best.is_none_or(|b| z > b.1) {
				best = Some((t, z));
			}
		}
		best
	}

	/// [b92] The drawn colour of the ground of kind `kind` around `at`: the area-weighted mean over the listed triangles whose
	/// centroid is within `radius` m (x, y) and whose height is within 0.5 m of the top under `at`, of the face's drawn colour
	/// (`ground_colour`: `col` x the vertex light up to 2, the layer's scale), clamped at 1. None when no triangle qualifies.
	pub fn area_colour(&self, at: [f32; 3], kind: GroundKind, radius: f32) -> Option<[f32; 3]> {
		let top = self.under_tri([at[0], at[1], at[2] + 0.1]).map_or(at[2], |(_, z)| z);
		if !at.iter().all(|v| v.is_finite()) || !radius.is_finite() {
			return None; // [b104] RV2-B1
		}
		let (lo, hi) = (tile(at[0] - radius, at[1] - radius), tile(at[0] + radius, at[1] + radius));
		if span(lo.0, hi.0) > 32 || span(lo.1, hi.1) > 32 {
			return None;
		}
		let mut ids: Vec<u32> = Vec::new();
		for ty in lo.1..=hi.1 {
			for tx in lo.0..=hi.0 {
				ids.extend_from_slice(self.tris_in((tx, ty)));
			}
		}
		ids.sort_unstable();
		ids.dedup();
		let (mut lit, mut w) = ([0.0f32; 3], 0.0f32);
		for i in ids {
			let t = &self.tris[i as usize];
			if t.kind != kind {
				continue;
			}
			let c = [(t.p[0][0] + t.p[1][0] + t.p[2][0]) / 3.0, (t.p[0][1] + t.p[1][1] + t.p[2][1]) / 3.0, (t.p[0][2] + t.p[1][2] + t.p[2][2]) / 3.0];
			if (c[0] - at[0]).hypot(c[1] - at[1]) > radius || (c[2] - top).abs() > 0.5 {
				continue;
			}
			let (u, v) = (sub(t.p[1], t.p[0]), sub(t.p[2], t.p[0]));
			let area = (u[0] * v[1] - u[1] * v[0]).abs() * 0.5;
			if area <= 1e-6 {
				continue;
			}
			for k in 0..3 {
				// [b95] per face col x max(light, 1) = build 90's `ground_colour` of one face on both paths (mesh col = tex, tfrag col = tex x min(light, 1)):
				// a shadow / lit mix is never whiter than its brightest face.
				let m = (t.lt[0][k] + t.lt[1][k] + t.lt[2][k]) / 3.0;
				lit[k] += area * (t.col[k] * m.max(1.0)).min(1.0);
			}
			w += area;
		}
		(w > 0.0).then(|| std::array::from_fn(|k| (lit[k] / w).clamp(0.0, 1.0)))
	}
}

/// The height of triangle `p` at (x, y), None when (x, y) is outside it (seen from above).
pub fn height_at(p: &[[f32; 3]; 3], x: f32, y: f32) -> Option<f32> {
	let (ax, ay, bx, by, cx, cy) = (p[0][0], p[0][1], p[1][0], p[1][1], p[2][0], p[2][1]);
	let d = (by - cy) * (ax - cx) + (cx - bx) * (ay - cy);
	if d.abs() < 1e-12 {
		return None;
	}
	let l0 = ((by - cy) * (x - cx) + (cx - bx) * (y - cy)) / d;
	let l1 = ((cy - ay) * (x - cx) + (ax - cx) * (y - cy)) / d;
	let l2 = 1.0 - l0 - l1;
	const E: f32 = -1e-4;
	(l0 >= E && l1 >= E && l2 >= E).then(|| l0 * p[0][2] + l1 * p[1][2] + l2 * p[2][2])
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::ground_rows::row;

	fn quad(z: f32, kind_tex: u64) -> (Vec<[f32; 3]>, Vec<(Option<u64>, [u32; 3])>) {
		let p = vec![[0.0, 0.0, z], [10.0, 0.0, z], [10.0, 10.0, z], [0.0, 10.0, z]];
		(p, vec![(Some(kind_tex), [0, 1, 2]), (Some(kind_tex), [0, 2, 3])])
	}

	#[test]
	fn only_listed_up_facing_faces_are_kept() {
		let rows = [row(7, GroundKind::Snow)];
		let (p, f) = quad(1.0, 7);
		let s = Surface::build(&rows, &p, f.into_iter());
		assert_eq!(s.tris.len(), 2);
		let (p, f) = quad(1.0, 8);
		assert!(Surface::build(&rows, &p, f.into_iter()).is_empty(), "not listed");
		let wall = vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 0.0, 5.0]];
		assert!(Surface::build(&rows, &wall, [(Some(7), [0, 1, 2])].into_iter()).is_empty(), "a wall is no ground");
		assert!(Surface::build(&rows, &wall, [(Some(7), [0, 1, 9])].into_iter()).is_empty(), "a bad index is skipped");
	}

	#[test]
	fn under_finds_the_ground_at_the_feet_and_the_highest_of_two_floors() {
		let rows = [row(1, GroundKind::Snow), row(2, GroundKind::Sand)];
		let (mut p, mut f) = quad(0.0, 1);
		let (p2, f2) = quad(3.0, 2);
		let base = p.len() as u32;
		p.extend(p2);
		f.extend(f2.into_iter().map(|(k, t)| (k, t.map(|i| i + base))));
		let s = Surface::build(&rows, &p, f.into_iter());
		assert_eq!(s.under([5.0, 5.0, 0.1]), Some((GroundKind::Snow, 0.0)), "standing on the low floor");
		assert_eq!(s.under([5.0, 5.0, 3.2]), Some((GroundKind::Sand, 3.0)), "the upper floor");
		assert_eq!(s.under([5.0, 5.0, 2.0]), None, "in the air between: 2 m above the low floor, 1 m under the upper one");
		assert_eq!(s.under([5.0, 5.0, 1.2]), Some((GroundKind::Snow, 0.0)), "a jump 1.2 m up still has the floor below");
	}

	#[test]
	fn under_is_none_off_the_ground_or_far_above() {
		let rows = [row(1, GroundKind::Snow)];
		let (p, f) = quad(0.0, 1);
		let s = Surface::build(&rows, &p, f.into_iter());
		assert_eq!(s.under([20.0, 5.0, 0.0]), None, "beside the snow");
		assert_eq!(s.under([5.0, 5.0, 5.0]), None, "far above");
		assert_eq!(s.under([5.0, 5.0, -1.0]), None, "below it");
		assert!(!s.tris_in(tile(5.0, 5.0)).is_empty() && s.tris_in(tile(50.0, 5.0)).is_empty());
	}

	/// A tfrag face: `col` = tex x min(light, 1) (`collect` caps the vertex light at 1).
	fn tfrag_tri(x: f32, lt: f32, tex: [f32; 3]) -> Tri {
		let mut t = Tri::plain([[x, 0.0, 0.0], [x + 2.0, 0.0, 0.0], [x, 2.0, 0.0]], GroundKind::Snow, tex.map(|v| v * lt.min(1.0)));
		t.lt = [[lt; 3]; 3];
		t
	}

	/// A mesh face: `col` = tex (the raw-byte light is 1 there), `lt` = the bytes / 128.
	fn mesh_tri(x: f32, lt: f32, tex: [f32; 3]) -> Tri {
		let mut t = Tri::plain([[x, 0.0, 0.0], [x + 2.0, 0.0, 0.0], [x, 2.0, 0.0]], GroundKind::Snow, tex);
		t.lt = [[lt; 3]; 3];
		t
	}

	#[test]
	fn non_finite_or_huge_triangles_are_dropped_without_a_hang() {
		// [b104] RV2-B1: inf / huge vertices used to wrap the i32 span past the guard (a ~4e9^2 tile loop).
		let mut s = Surface::default();
		s.push(Tri::plain([[f32::INFINITY, 0.0, 0.0], [f32::NEG_INFINITY, 1.0, 0.0], [0.0, 2.0, 0.0]], GroundKind::Sand, [0.6; 3]));
		s.push(Tri::plain([[3.0e38, -3.0e38, 0.0], [-3.0e38, 3.0e38, 0.0], [0.0, 2.0, 0.0]], GroundKind::Sand, [0.6; 3]));
		s.push(Tri::plain([[f32::NAN, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], GroundKind::Sand, [0.6; 3]));
		assert!(s.is_empty() && s.grid.is_empty());
		s.push(mesh_tri(0.0, 1.0, [0.8; 3]));
		assert!(!s.is_empty());
		assert!(s.area_colour([0.5, 0.5, 0.0], GroundKind::Snow, f32::INFINITY).is_none());
		assert!(s.area_colour([0.5, 0.5, 0.0], GroundKind::Snow, 3.0e38).is_none());
		assert!(s.area_colour([f32::INFINITY, 0.5, 0.0], GroundKind::Snow, 5.0).is_none());
	}

	#[test]
	fn area_colour_averages_the_throw_area() {
		let mut s = Surface::default();
		s.push(mesh_tri(0.0, 0.25, [0.8; 3])); // dim under the centre
		for x in [2.0, 4.0, -2.0, -4.0] {
			s.push(mesh_tri(x, 1.5, [0.8; 3]));
		}
		let c = s.area_colour([0.5, 0.5, 0.0], GroundKind::Snow, 5.0).unwrap();
		// texture 0.8; per face 0.8 (a light under 1 counts as 1) and 1.2 -> 1.0 clamped: (0.8 + 4) / 5
		assert!((c[0] - 0.96).abs() < 1e-4, "the bright mean, not the dim centre: {c:?}");
		let mut one = Surface::default();
		one.push(mesh_tri(0.0, 0.5, [0.8; 3]));
		let c = one.area_colour([0.5, 0.5, 0.0], GroundKind::Snow, 5.0).unwrap();
		assert!((c[0] - 0.8).abs() < 1e-4, "one mesh triangle gives that triangle: {c:?}");
		assert!(one.area_colour([0.5, 0.5, 0.0], GroundKind::Sand, 5.0).is_none());
	}

	#[test]
	fn an_even_mesh_area_gives_build_90s_colour() {
		// ground_colour of one mesh face = tex x max(light, 1), clamped at 1.
		for lt in [0.1f32, 0.7, 1.0, 1.4, 1.99] {
			let mut s = Surface::default();
			for x in [0.0, 2.0, -2.0] {
				s.push(mesh_tri(x, lt, [0.5, 0.3, 0.9]));
			}
			let c = s.area_colour([0.5, 0.5, 0.0], GroundKind::Snow, 5.0).unwrap();
			for (k, tex) in [0.5f32, 0.3, 0.9].into_iter().enumerate() {
				let want = (tex * lt.max(1.0)).min(1.0);
				assert!((c[k] - want).abs() < 1e-5, "lt {lt} channel {k}: {} vs {want}", c[k]);
			}
		}
	}

	#[test]
	fn a_shaded_tfrag_face_gives_tex_times_light() {
		// [b95] M1: a tfrag face in shade (light 0.13..0.26) stays dark, = ground_colour of that face; an overbright one is restored.
		let tex = [0.57f32, 0.52, 0.32];
		for lt in [0.0f32, 0.13, 0.26, 0.9, 1.0, 1.5] {
			let mut s = Surface::default();
			for x in [0.0, 2.0, -2.0] {
				s.push(tfrag_tri(x, lt, tex));
			}
			let c = s.area_colour([0.5, 0.5, 0.0], GroundKind::Snow, 5.0).unwrap();
			let t = tfrag_tri(0.0, lt, tex);
			let want = super::super::burst::ground_colour(&t.col, &t.lt);
			for k in 0..3 {
				assert!((c[k] - want[k]).abs() < 1e-5, "lt {lt} channel {k}: {} vs {}", c[k], want[k]);
				if lt <= 1.0 {
					assert!((c[k] - tex[k] * lt).abs() < 1e-5, "lt {lt} channel {k}: tex x light");
				}
			}
		}
	}

	#[test]
	fn a_shadow_and_lit_mix_is_never_whiter_than_its_brightest_face() {
		let tex = [0.4f32, 0.45, 0.5];
		let mixes = [(0.0, 0.08f32), (2.0, 0.15), (4.0, 1.0), (-2.0, 1.2), (-4.0, 0.1)];
		let mut mesh = Surface::default();
		let mut tfrag = Surface::default();
		for (x, lt) in mixes {
			mesh.push(mesh_tri(x, lt, tex));
			tfrag.push(tfrag_tri(x, lt, tex));
		}
		for (s, name) in [(&mesh, "mesh"), (&tfrag, "tfrag")] {
			let c = s.area_colour([0.5, 0.5, 0.0], GroundKind::Snow, 6.0).unwrap();
			for k in 0..3 {
				assert!(c[k] <= tex[k] * 1.2 + 1e-5, "{name} channel {k}: {} (brightest {})", c[k], tex[k] * 1.2);
			}
		}
	}

	#[test]
	fn height_on_a_slope() {
		let t = [[0.0, 0.0, 0.0], [2.0, 0.0, 2.0], [0.0, 2.0, 0.0]];
		assert!((height_at(&t, 1.0, 0.5).unwrap() - 1.0).abs() < 1e-5);
		assert_eq!(height_at(&t, 2.0, 2.0), None);
	}

	/// [b132 K] A decal 2 cm over sand: `under` still answers the sand, `under_open` answers None under it and the sand elsewhere.
	#[test]
	fn under_open_refuses_ground_under_a_decal_and_keeps_open_ground() {
		let mut s = Surface::default();
		s.push(Tri::plain([[0.0, 0.0, 1.0], [8.0, 0.0, 1.0], [8.0, 8.0, 1.0]], GroundKind::Sand, [0.6; 3]));
		s.push(Tri::plain([[0.0, 0.0, 1.0], [8.0, 8.0, 1.0], [0.0, 8.0, 1.0]], GroundKind::Sand, [0.6; 3]));
		let decal = [[[1.0, 1.0, 1.02], [3.0, 1.0, 1.02], [3.0, 3.0, 1.02]], [[1.0, 1.0, 1.02], [3.0, 3.0, 1.02], [1.0, 3.0, 1.02]]];
		let high = [[4.0, 5.0, 2.0], [5.0, 5.0, 2.0], [5.0, 6.0, 2.0]]; // 1 m up: a ceiling, not a decal
		let n = s.mark_over(decal.iter().copied().chain([high]));
		assert_eq!(n, 2, "the two decal faces; the high face is no decal");
		assert_eq!(s.under([2.0, 1.5, 1.0]).map(|g| g.1), Some(1.0));
		assert!(s.under_open([2.0, 1.5, 1.0]).is_none(), "under the decal: no diggable ground");
		assert_eq!(s.under_open([5.0, 2.0, 1.0]).map(|g| g.1), Some(1.0), "open sand beside it");
		assert_eq!(s.under_open([4.5, 5.2, 1.0]).map(|g| g.1), Some(1.0), "under the high face: not covered");
		let mut e = Surface::default();
		e.push(Tri::plain([[0.0, 0.0, 1.0], [8.0, 0.0, 1.0], [8.0, 8.0, 1.0]], GroundKind::Sand, [0.6; 3]));
		assert_eq!(e.under_open([5.0, 2.0, 1.0]), e.under([5.0, 2.0, 1.0]), "no overlay: the same answer");
	}
}
