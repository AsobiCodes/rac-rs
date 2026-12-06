//! [b107 E3, RVX3-F2] The oceans' meshes and water shapes kept across display frames while their input is the same bit for bit.
//!
//! Built anew every display frame were the level ocean's vertex / index Vecs (`pass_oceans`, from the strips `Gpu::set_ocean` gets every
//! redraw) and, for every ocean draw the water pass records, its shape (`WaterDraw::new`: the bounds and `mirror::plane_of`, a HashMap
//! insert per vertex). The inputs hold still between redraws: the level ocean's strips are fixed grid patches (R&C1 `ocean.rs strip`:
//! positions on the descriptor's grid at its height, the descriptor's colours, the fixed strip uvs), so they change only when the camera
//! crosses a patch radius (`patch_near`) or the fog light changes; the RAM oceans' strips are the same kind of grid (`ram_strips`). The
//! waves are the texture (rewritten per game frame), not the vertices. Here the mesh and the shape are kept while the input is the same
//! bit for bit (f32 `to_bits`): the same bytes and the same shape as a rebuild, so `framebuf::kept_upload` and the water pass see
//! exactly what they saw before. A change runs the old code (the mesh Vecs keep their capacity; the shape keeps one copy of the
//! positions). Thread-local: the level pass runs on the render thread. Nothing GPU is kept here (the buffers stay `kept_upload`'s).
//! The effect quads (`pass_world_quads`) are not kept: their mesh depends on the quads, the texture table, the replaced quads, the fog
//! bits and the camera (sea shading), a wide key for a path whose inputs are not known to hold between redraws.

use super::*;
use crate::prims::WorldStrip;
use crate::viewer::waterfx::WaterDraw;
use std::cell::RefCell;

/// The same f32 values bit for bit (so -0.0 and 0.0 differ, and a NaN equals itself): equal inputs give equal bytes.
fn bits_eq<const N: usize>(a: &[f32; N], b: &[f32; N]) -> bool {
	a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
}

/// The level ocean's triangles as built from the strips: kept with the strip lengths and the light they were built with.
#[derive(Default)]
struct OceanMesh {
	verts: Vec<Vertex>,
	idx: Vec<u32>,
	/// The vertex count of each strip used (the strips with 3 or more points), in order.
	lens: Vec<usize>,
	light: [u32; 4],
	/// Builds made (the tests).
	builds: u64,
}

impl OceanMesh {
	/// `draws` / `light` are the ones the mesh was built from, bit for bit.
	fn same(&self, draws: &[WorldStrip], light: [f32; 4]) -> bool {
		if self.builds == 0 || self.light != light.map(f32::to_bits) {
			return false;
		}
		let mut strips = draws.iter().filter(|s| s.pos.len() >= 3);
		let mut at = 0;
		for &n in &self.lens {
			let Some(s) = strips.next() else { return false };
			if s.pos.len() != n {
				return false;
			}
			for (j, v) in self.verts[at..at + n].iter().enumerate() {
				if !bits_eq(&v.pos, &s.pos[j]) || !bits_eq(&v.uv, &s.uv[j]) || !bits_eq(&v.colour, &s.colour[j]) {
					return false;
				}
			}
			at += n;
		}
		strips.next().is_none()
	}

	/// The build `pass_oceans` made every frame before (ARI-49b: every patch strip as triangles (i, i+1, i+2)).
	fn build(&mut self, draws: &[WorldStrip], light: [f32; 4]) {
		self.verts.clear();
		self.idx.clear();
		self.lens.clear();
		for s in draws.iter().filter(|s| s.pos.len() >= 3) {
			let base = self.verts.len() as u32;
			self.verts.extend((0..s.pos.len()).map(|j| Vertex { pos: s.pos[j], uv: s.uv[j], normal: [0.0; 3], colour: s.colour[j], light }));
			self.idx.extend((0..s.pos.len() as u32 - 2).flat_map(|t| [base + t, base + t + 1, base + t + 2]));
			self.lens.push(s.pos.len());
		}
		self.light = light.map(f32::to_bits);
		self.builds += 1;
	}
}

/// One water draw's shape (`WaterDraw::new`'s position-made fields) and the positions it was made from.
struct Shape {
	site: (&'static str, u32),
	pos: Vec<[f32; 3]>,
	plane: Option<[f32; 5]>,
	bounds: Option<[f32; 6]>,
}

thread_local! {
	static LEVEL_OCEAN: RefCell<OceanMesh> = RefCell::default();
	static SHAPES: RefCell<Vec<Shape>> = const { RefCell::new(Vec::new()) };
}

/// The level ocean's vertices and indices for `draws` lit by `light`, given to `f`: built again only when they differ bit for bit from
/// the last ones.
pub(super) fn level_ocean<R>(draws: &[WorldStrip], light: [f32; 4], f: impl FnOnce(&[Vertex], &[u32]) -> R) -> R {
	LEVEL_OCEAN.with(|m| {
		let mut m = m.borrow_mut();
		if !m.same(draws, light) {
			m.build(draws, light);
		}
		f(&m.verts, &m.idx)
	})
}

/// The shape of the draw at `site` for `verts`: kept while the positions are the same bit for bit, else `make()` and kept.
fn shape_of(site: (&'static str, u32), verts: &[Vertex], make: impl FnOnce() -> (Option<[f32; 5]>, Option<[f32; 6]>)) -> (Option<[f32; 5]>, Option<[f32; 6]>) {
	SHAPES.with(|s| {
		let mut s = s.borrow_mut();
		let i = s.iter().position(|e| e.site == site).unwrap_or_else(|| {
			s.push(Shape { site, pos: Vec::new(), plane: None, bounds: None });
			s.len() - 1
		});
		let e = &mut s[i];
		let same = !e.pos.is_empty() && e.pos.len() == verts.len() && e.pos.iter().zip(verts).all(|(p, v)| bits_eq(p, &v.pos));
		if !same {
			(e.plane, e.bounds) = make();
			e.pos.clear();
			e.pos.extend(verts.iter().map(|v| v.pos));
		}
		(e.plane, e.bounds)
	})
}

/// `WaterDraw::new(vb, ib, n, the positions of verts)`, its shape (plane, bounds) kept per `site` while the positions hold.
pub(super) fn water_draw(site: (&'static str, u32), vb: wgpu::Buffer, ib: wgpu::Buffer, n: u32, verts: &[Vertex]) -> WaterDraw {
	let mut fresh = None;
	let (plane, bounds) = shape_of(site, verts, || {
		let d = WaterDraw::new(vb.clone(), ib.clone(), n, verts.iter().map(|v| v.pos));
		let shape = (d.plane, d.bounds);
		fresh = Some(d);
		shape
	});
	if let Some(d) = fresh {
		return d;
	}
	// Kept shape: `new`'s other fields from `new` itself (no positions: nothing to hash), then the kept position-made ones.
	let mut d = WaterDraw::new(vb, ib, n, std::iter::empty());
	d.plane = plane;
	d.bounds = bounds;
	d
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::cell::Cell;

	fn strip(z: f32, n: usize) -> WorldStrip {
		WorldStrip {
			pos: (0..n).map(|i| [i as f32, (i % 2) as f32, z]).collect(),
			uv: (0..n).map(|i| [i as f32 * 0.25, 0.5]).collect(),
			colour: (0..n).map(|i| [0.5, 0.25, i as f32 / 8.0, 0.0]).collect(),
			tex: 0,
			fix: 0x80,
			add: false,
		}
	}

	/// The old per-frame build of `pass_oceans`, for comparison.
	fn plain(draws: &[WorldStrip], light: [f32; 4]) -> (Vec<u8>, Vec<u32>) {
		let mut m = OceanMesh::default();
		m.build(draws, light);
		(bytemuck::cast_slice(&m.verts).to_vec(), m.idx)
	}

	fn kept(draws: &[WorldStrip], light: [f32; 4]) -> (Vec<u8>, Vec<u32>, u64) {
		let (v, i) = level_ocean(draws, light, |v, i| (bytemuck::cast_slice(v).to_vec(), i.to_vec()));
		(v, i, LEVEL_OCEAN.with(|m| m.borrow().builds))
	}

	/// The kept mesh is the plain build's bytes; the same strips build nothing, any changed bit, strip length, strip count or light
	/// builds again; a strip under 3 points is skipped as before.
	#[test]
	fn the_level_ocean_is_built_again_only_when_a_bit_of_its_input_changes() {
		let light = [0.25, 0.5, 0.75, 0.0];
		let mut draws = vec![strip(1.0, 5), strip(1.0, 2), strip(1.0, 4)];
		let (v, i, b0) = kept(&draws, light);
		assert_eq!((v, i), plain(&draws, light));
		let (_, _, b1) = kept(&draws, light);
		assert_eq!(b1, b0, "same strips: no build");
		let check = |draws: &[WorldStrip], light: [f32; 4], what: &str| {
			let before = LEVEL_OCEAN.with(|m| m.borrow().builds);
			let (v, i, b) = kept(draws, light);
			assert_eq!(b, before + 1, "{what}: built again");
			assert_eq!((v, i), plain(draws, light), "{what}: the plain build's bytes");
		};
		draws[2].colour[3][2] += 1.0 / 128.0;
		check(&draws, light, "colour");
		draws[0].uv[1][0] = 0.375;
		check(&draws, light, "uv");
		draws[0].pos[0][0] = -0.0; // 0.0 before: equal as f32, other bytes
		check(&draws, light, "-0.0");
		draws.push(strip(2.0, 3));
		check(&draws, light, "one more strip");
		draws[3] = strip(2.0, 4);
		check(&draws, light, "a longer strip");
		draws[1] = strip(1.0, 3); // the skipped 2-point strip now has 3 points
		check(&draws, light, "a skipped strip used");
		check(&draws, [0.25, 0.5, 0.75, 1.0], "light");
		draws.clear();
		check(&draws, [0.25, 0.5, 0.75, 1.0], "no strips");
	}

	fn verts(pos: &[[f32; 3]]) -> Vec<Vertex> {
		pos.iter().map(|&p| Vertex { pos: p, uv: [0.0; 2], normal: [0.0; 3], colour: [0.0; 4], light: [0.0; 4] }).collect()
	}

	/// The shape is made again only when a position bit changes; uv / colour do not count; sites are apart.
	#[test]
	fn a_water_shape_is_kept_while_its_positions_hold() {
		let made = Cell::new(0);
		let make = |h: f32| {
			made.set(made.get() + 1);
			(Some([h, 0.0, 0.0, 1.0, 1.0]), Some([0.0, 0.0, h, 1.0, 1.0, h]))
		};
		let a = verts(&[[0.0, 0.0, 5.0], [1.0, 0.0, 5.0], [1.0, 1.0, 5.0]]);
		let site = ("memo test", 1);
		assert_eq!(shape_of(site, &a, || make(5.0)).0.unwrap()[0], 5.0);
		assert_eq!(shape_of(site, &a, || panic!("kept")).0.unwrap()[0], 5.0);
		let mut b = a.clone();
		b[0].colour = [1.0; 4];
		b[0].uv = [0.5; 2];
		assert_eq!(shape_of(site, &b, || panic!("only positions count")).0.unwrap()[0], 5.0);
		b[2].pos[2] = 6.0;
		assert_eq!(shape_of(site, &b, || make(6.0)).0.unwrap()[0], 6.0);
		assert_eq!(shape_of(site, &b[..2], || make(7.0)).0.unwrap()[0], 7.0, "fewer points");
		assert_eq!(shape_of(("memo test", 2), &b[..2], || make(8.0)).0.unwrap()[0], 8.0, "another site");
		assert_eq!(shape_of(site, &b[..2], || panic!("kept")).0.unwrap()[0], 7.0);
		assert_eq!(made.get(), 4);
		// No points: never kept (made each time, as `new` would).
		assert_eq!(shape_of(("memo test", 3), &[], || make(9.0)).0.unwrap()[0], 9.0);
		assert_eq!(shape_of(("memo test", 3), &[], || make(9.0)).0.unwrap()[0], 9.0);
		assert_eq!(made.get(), 6);
	}

	/// The kept shape is the one `WaterDraw::new` makes from the same positions (bounds and `mirror::plane_of`).
	#[test]
	fn the_kept_shape_is_the_shape_new_makes() {
		let pos = [[0.0, 0.0, 5.0], [10.0, 0.0, 5.0], [10.0, 8.0, 5.0], [0.0, 8.0, 5.1], [3.0, 3.0, 20.0]];
		let v = verts(&pos);
		let plane = crate::viewer::mirror::plane_of(pos.iter().copied());
		let shape = shape_of(("memo test", 4), &v, || (plane, Some([0.0, 0.0, 5.0, 10.0, 8.0, 20.0])));
		assert_eq!(shape_of(("memo test", 4), &v, || panic!("kept")), shape);
		assert_eq!(shape.0, plane);
	}
}
