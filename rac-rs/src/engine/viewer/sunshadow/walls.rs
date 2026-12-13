//! [b138 SH] The world batch's WALL triangles for the sun shadow (`Src::WorldWalls`), chosen per TRIANGLE once per level.
//!
//! Build 137 rejected single vertices of a triangle whose smoothed normal was mostly vertical; a wall triangle that shares such a
//! vertex with a roof or floor then stretched toward the cascade centre in long slivers (Endako 0148). A triangle is a wall when
//! its own face normal (from its positions) has |n.z| <= `WALL_MAX_Z` of its length; its three vertices cast as they are.

use crate::mesh::Mesh;
use wgpu::util::DeviceExt;

/// A face whose normal leans more than this (|n.z| / |n|) toward vertical is a roof, ceiling or floor: it casts nothing.
pub(in crate::viewer) const WALL_MAX_Z: f32 = 0.7;

/// The wall triangles' indices into the world batch's vertex buffer (the vertices of `meshes` in order, as `SceneCtx::batch`
/// pushes them), and the buffer they live in.
pub(in crate::viewer) struct WallList {
	pub ibuf: wgpu::Buffer,
	pub count: u32,
}

/// Indices (three per triangle) of the wall faces of `meshes`, vertex indices offset by each mesh's start in the batch.
pub(in crate::viewer) fn indices(meshes: &[&Mesh]) -> Vec<u32> {
	let mut out = Vec::new();
	let mut base = 0u32;
	for m in meshes {
		for &(_, f) in &m.faces {
			let p = |k: usize| m.positions.get(f[k] as usize).copied();
			let (Some(a), Some(b), Some(c)) = (p(0), p(1), p(2)) else { continue };
			if is_wall(a, b, c) {
				out.extend(f.map(|i| i + base));
			}
		}
		base += m.positions.len() as u32;
	}
	out
}

/// A non-degenerate triangle whose face normal is not mostly vertical.
pub(in crate::viewer) fn is_wall(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> bool {
	let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
	let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
	let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
	l.is_finite() && l > 1e-9 && n[2].abs() <= WALL_MAX_Z * l
}

/// The list as a GPU buffer (None: no wall triangle, or no mesh).
pub(in crate::viewer) fn build(device: &wgpu::Device, meshes: &[&Mesh]) -> Option<WallList> {
	let idx = indices(meshes);
	crate::loadlog::say(|| format!("sun walls: {} wall triangles of {} ({} KiB index list)", idx.len() / 3, meshes.iter().map(|m| m.faces.len()).sum::<usize>(), idx.len() * 4 / 1024));
	(!idx.is_empty()).then(|| WallList { ibuf: device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("sun shadow walls"), contents: bytemuck::cast_slice(&idx), usage: wgpu::BufferUsages::INDEX }), count: idx.len() as u32 })
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_wall_casts_a_roof_and_a_floor_do_not() {
		assert!(is_wall([0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [0.0, 0.0, 3.0]), "vertical triangle");
		assert!(!is_wall([0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [0.0, 3.0, 0.0]), "flat triangle");
		assert!(!is_wall([0.0, 0.0, 0.0], [0.0, 3.0, 0.0], [4.0, 0.0, 0.0]), "flat the other way");
		assert!(!is_wall([0.0, 0.0, 0.0], [1.0, 1.0, 1.0], [2.0, 2.0, 2.0]), "degenerate");
	}

	#[test]
	fn a_wall_next_to_a_roof_keeps_its_own_verdict() {
		// A wall triangle that shares two vertices with a roof triangle: still a wall (per triangle, not per vertex).
		assert!(is_wall([0.0, 0.0, 3.0], [4.0, 0.0, 3.0], [0.0, 0.0, 0.0]));
		assert!(!is_wall([0.0, 0.0, 3.0], [4.0, 0.0, 3.0], [0.0, 4.0, 3.0]));
	}
}
