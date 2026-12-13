//! C8: the smoke's screen boxes hold every grid texel the shader's hit test (`find_hits` / `ray_ell`, mirrored in f32) can hit, and
//! the apply areas are disjoint and hold every pixel whose taps reach a resolve area.

use super::*;
use bytemuck::Zeroable;

/// A tiny deterministic generator (xorshift).
struct Rng(u64);
impl Rng {
	fn f(&mut self) -> f32 {
		self.0 ^= self.0 << 13;
		self.0 ^= self.0 >> 7;
		self.0 ^= self.0 << 17;
		(self.0 >> 40) as f32 / (1u64 << 24) as f32
	}
	fn range(&mut self, a: f32, b: f32) -> f32 {
		a + (b - a) * self.f()
	}
}

fn norm(v: [f32; 3]) -> [f32; 3] {
	let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
	[v[0] / l, v[1] / l, v[2] / l]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
	[a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// `volfog::cam_rows` for an eye looking along `fwd` (z up).
fn cam(eye: [f32; 3], fwd: [f32; 3], tan_half: f32, aspect: f32) -> [[f32; 4]; 4] {
	let f = norm(fwd);
	let r = norm(cross(f, [0.0, 0.0, 1.0]));
	let u = cross(r, f);
	let (tx, ty) = (tan_half * aspect, tan_half);
	[[eye[0], eye[1], eye[2], 0.0], [f[0], f[1], f[2], 0.0], [r[0] * tx, r[1] * tx, r[2] * tx, 0.0], [u[0] * ty, u[1] * ty, u[2] * ty, 0.0]]
}

fn vol(c: [f32; 3], r: f32, tall: f32) -> Vol {
	let mut v = Vol::zeroed();
	v.c = [c[0], c[1], c[2], r];
	v.mo[3] = tall;
	v
}

/// The shader's hit test of grid texel (x, y) against `v` (view_dir + ray_ell + the t0 / t1 clamps), in f32 as the GPU does.
fn hits(cam: &[[f32; 4]; 4], grid: (u32, u32), cap: f32, v: &Vol, x: u32, y: u32) -> bool {
	let (sz, sw) = (1.0 / grid.0 as f32, 1.0 / grid.1 as f32);
	let n = [(x as f32 + 0.5) * sz * 2.0 - 1.0, 1.0 - (y as f32 + 0.5) * sw * 2.0];
	let d: [f32; 3] = std::array::from_fn(|i| cam[1][i] + cam[2][i] * n[0] + cam[3][i] * n[1]);
	let tall = v.mo[3].max(1.0);
	let sq = [1.0, 1.0, 1.0 / tall];
	let oc: [f32; 3] = std::array::from_fn(|i| (cam[0][i] - v.c[i]) * sq[i]);
	let ds: [f32; 3] = std::array::from_fn(|i| d[i] * sq[i]);
	let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
	let (a, b, r) = (dot(ds, ds), dot(oc, ds), v.c[3]);
	let disc = b * b - a * (dot(oc, oc) - r * r);
	if disc <= 0.0 {
		return false;
	}
	let s = disc.sqrt();
	let (t0, t1) = (((-b - s) / a).max(0.1), ((-b + s) / a).min(cap));
	t1 > t0
}

fn inside(r: &Rect, x: u32, y: u32) -> bool {
	x >= r[0] && x < r[2] && y >= r[1] && y < r[3]
}

#[test]
fn boxes_hold_every_hit() {
	let mut g = Rng(0x9e3779b97f4a7c15);
	let grid = (160u32, 90u32);
	let (mut checked, mut hit) = (0usize, 0usize);
	for case in 0..60 {
		let eye = [g.range(-50.0, 50.0), g.range(-50.0, 50.0), g.range(0.0, 30.0)];
		let cm = cam(eye, [g.range(-1.0, 1.0), g.range(-1.0, 1.0), g.range(-0.5, 0.5)], 0.6, 16.0 / 9.0);
		let f = [cm[1][0], cm[1][1], cm[1][2]];
		let mut vols = Vec::new();
		for _ in 0..6 {
			// Mostly in front, some behind or close to the eye, sizes from puffs to plumes.
			let dist = if case % 7 == 0 { g.range(-5.0, 3.0) } else { g.range(1.0, 160.0) };
			let side = [g.range(-1.0, 1.0) * dist, g.range(-1.0, 1.0) * dist, g.range(-0.5, 0.5) * dist];
			let c = [eye[0] + f[0] * dist + side[0] * 0.5, eye[1] + f[1] * dist + side[1] * 0.5, eye[2] + f[2] * dist + side[2] * 0.3];
			vols.push(vol(c, g.range(0.05, 12.0), g.range(0.5, 4.0)));
		}
		let cap = 150.0;
		let Some(boxes) = march_rects(&cm, grid, cap, &vols) else { continue };
		let areas = plan(boxes.clone(), grid, (grid.0 * 4, grid.1 * 4), 2);
		for y in 0..grid.1 {
			for x in 0..grid.0 {
				checked += 1;
				if vols.iter().any(|v| hits(&cm, grid, cap, v, x, y)) {
					hit += 1;
					assert!(boxes.iter().any(|r| inside(r, x, y)), "case {case}: hit texel ({x}, {y}) outside every box {boxes:?}");
					assert!(areas.march.iter().any(|r| inside(r, x, y)), "case {case}: hit texel ({x}, {y}) outside the merged areas");
				}
			}
		}
	}
	assert!(hit > 1000 && checked > hit, "the cases must hit some texels and miss others ({hit} of {checked})");
}

#[test]
fn near_plane_draws_everything() {
	let cm = cam([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 0.6, 1.5);
	// A plume round the eye.
	assert_eq!(march_rects(&cm, (64, 48), 150.0, &[vol([0.5, 0.0, 0.0], 3.0, 1.0)]), None);
	// Wholly behind: no box; wholly past the cap: no box.
	assert_eq!(march_rects(&cm, (64, 48), 150.0, &[vol([-20.0, 0.0, 0.0], 3.0, 1.0)]), Some(vec![]));
	assert_eq!(march_rects(&cm, (64, 48), 150.0, &[vol([400.0, 0.0, 0.0], 3.0, 1.0)]), Some(vec![]));
	// A NaN volume: everything.
	assert_eq!(march_rects(&cm, (64, 48), 150.0, &[vol([f32::NAN, 0.0, 0.0], 3.0, 1.0)]), None);
}

#[test]
fn apply_areas_disjoint_and_cover_the_taps() {
	let mut g = Rng(12345);
	let (grid, div) = ((41u32, 23u32), 2u32);
	let size = (grid.0 * 2 * div - 3, grid.1 * 2 * div - 1);
	for _ in 0..100 {
		let n = 1 + (g.f() * 20.0) as usize;
		let boxes: Vec<Rect> = (0..n)
			.map(|_| {
				let (x, y) = ((g.f() * grid.0 as f32) as u32, (g.f() * grid.1 as f32) as u32);
				[x, y, (x + 1 + (g.f() * 12.0) as u32).min(grid.0), (y + 1 + (g.f() * 8.0) as u32).min(grid.1)]
			})
			.collect();
		let a = plan(boxes.clone(), grid, size, div);
		assert!(a.march.len() <= MAX_AREAS && a.apply.len() == a.march.len());
		for i in 0..a.apply.len() {
			for j in i + 1..a.apply.len() {
				assert!(!overlap(a.apply[i], a.apply[j]), "apply areas overlap: {:?} {:?}", a.apply[i], a.apply[j]);
			}
		}
		for b in &boxes {
			assert!(a.march.iter().any(|m| m[0] <= b[0] && m[1] <= b[1] && m[2] >= b[2] && m[3] >= b[3]), "box {b:?} not in a march area");
		}
		// Every full-size pixel with a tap (fs_apply / smoke_taps) in a resolve area is in an apply area.
		for py in 0..size.1 {
			for px in 0..size.0 {
				let tap = |p: u32, m: u32| {
					let i0 = ((p as f32 + 0.5) * 0.5 / div as f32 - 0.5).floor() as i32;
					[i0.clamp(0, m as i32 - 1) as u32, (i0 + 1).clamp(0, m as i32 - 1) as u32]
				};
				let (tx, ty) = (tap(px, grid.0), tap(py, grid.1));
				let reached = a.resolve.iter().any(|r| tx.iter().any(|&x| ty.iter().any(|&y| inside(r, x, y))));
				if reached {
					assert!(a.apply.iter().any(|r| inside(r, px, py)), "pixel ({px}, {py}) reaches a resolve area but no apply area");
				}
			}
		}
	}
}

#[test]
fn resolve_grows_by_one() {
	let a = plan(vec![[0, 0, 4, 4], [10, 10, 12, 12]], (12, 12), (48, 48), 2);
	assert!(a.resolve.contains(&[0, 0, 5, 5]) && a.resolve.contains(&[9, 9, 12, 12]));
	assert!(apply_exact(wgpu::TextureFormat::Bgra8Unorm) && apply_exact(wgpu::TextureFormat::Rgba16Float) && !apply_exact(wgpu::TextureFormat::Rgba32Float));
}
