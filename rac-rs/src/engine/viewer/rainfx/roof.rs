//! [PC] b137 R: the level's roof map for the Enhanced rain: per CELL x CELL metre column, the highest level geometry (near terrain,
//! world meshes, ties; no mobies, no shrubs) over it. Built once per level from the scene's meshes (gpu/scene_build.rs). A drop
//! below its column's top is under a roof, a canopy, a bridge or in the ground: hidden (rain.wgsl `roof_top`); a splash lands on the
//! surface the camera sees in its column, below that top (rain.wgsl `vs_splash`).
//!
//! A small face (bounding box of up to 2 x 2 cells) raises every cell of its box to its highest corner; a bigger one each cell whose
//! centre lies on it (half a cell of margin) to its plane's height there plus half a cell of slope; a wall (no area from above) the
//! cells along its longest edge.
//! Split view: the roof map is read only by the rain draw, which hangs on `splitview::fx` (rainfx/mod.rs): the Classic half draws no Enhanced rain and (b138 RN) keeps the retail streaks, which `rainfx::hides` leaves in place while the split view is on.

/// Cell side (m) for a level up to `MAX_DIM` cells wide; a wider level gets coarser cells.
pub const CELL: f32 = 1.5;
pub const MAX_DIM: u32 = 1024;
/// "Nothing over this column".
pub const NONE: f32 = -1.0e9;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Roof {
	/// World x / y of cell (0, 0)'s corner.
	pub origin: [f32; 2],
	pub cell: f32,
	pub w: u32,
	pub h: u32,
	/// Row-major (y rows of w), the top z per cell or `NONE`.
	pub top: Vec<f32>,
}

impl Roof {
	/// The top over world (x, y); None outside the map or over an empty column.
	pub fn at(&self, x: f32, y: f32) -> Option<f32> {
		let (cx, cy) = (((x - self.origin[0]) / self.cell).floor(), ((y - self.origin[1]) / self.cell).floor());
		if cx < 0.0 || cy < 0.0 || cx >= self.w as f32 || cy >= self.h as f32 {
			return None;
		}
		Some(self.top[cy as usize * self.w as usize + cx as usize]).filter(|&t| t > NONE)
	}

	fn raise(&mut self, cx: i64, cy: i64, z: f32) {
		if cx >= 0 && cy >= 0 && (cx as u32) < self.w && (cy as u32) < self.h {
			let t = &mut self.top[cy as usize * self.w as usize + cx as usize];
			*t = t.max(z);
		}
	}

	fn add(&mut self, p: [[f32; 3]; 3]) {
		let c = self.cell;
		let lo = [p[0][0].min(p[1][0]).min(p[2][0]), p[0][1].min(p[1][1]).min(p[2][1])];
		let hi = [p[0][0].max(p[1][0]).max(p[2][0]), p[0][1].max(p[1][1]).max(p[2][1])];
		let zmax = p[0][2].max(p[1][2]).max(p[2][2]);
		let org = self.origin;
		let cell = |v: f32, k: usize| ((v - org[k]) / c).floor() as i64;
		let (x0, x1, y0, y1) = (cell(lo[0], 0), cell(hi[0], 0), cell(lo[1], 1), cell(hi[1], 1));
		if x1 < 0 || y1 < 0 || x0 >= self.w as i64 || y0 >= self.h as i64 {
			return; // [b138 RN] wholly outside the map (a stray far mesh the window left out)
		}
		if x1 - x0 <= 1 && y1 - y0 <= 1 {
			for cy in y0..=y1 {
				for cx in x0..=x1 {
					self.raise(cx, cy, zmax);
				}
			}
			return;
		}
		let (e1, e2) = ([p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]], [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]]);
		let det = e1[0] * e2[1] - e1[1] * e2[0];
		let span = (hi[0] - lo[0]).max(hi[1] - lo[1]);
		if det.abs() < 0.02 * span * span {
			// A wall: walk its longest edge in xy.
			let edges = [(p[0], p[1]), (p[1], p[2]), (p[2], p[0])];
			let (a, b) = edges.into_iter().max_by(|x, y| xy_len(x.0, x.1).total_cmp(&xy_len(y.0, y.1))).unwrap_or((p[0], p[1]));
			let steps = ((xy_len(a, b) / (c * 0.5)).ceil().max(1.0) as i64).min(8192);
			for s in 0..=steps {
				let t = s as f32 / steps as f32;
				self.raise(cell(a[0] + (b[0] - a[0]) * t, 0), cell(a[1] + (b[1] - a[1]) * t, 1), zmax);
			}
			return;
		}
		// The plane z = p0.z + u e1.z + v e2.z over (x, y); its slope gives the extra half cell.
		let gx = (e1[2] * e2[1] - e2[2] * e1[1]) / det;
		let gy = (e2[2] * e1[0] - e1[2] * e2[0]) / det;
		let lift = (gx.abs() + gy.abs()) * c * 0.5;
		let margin = c * 0.5;
		let lens = [xy_len(p[0], p[1]), xy_len(p[1], p[2]), xy_len(p[2], p[0])];
		for cy in y0.max(0)..=y1.min(self.h as i64 - 1) {
			for cx in x0.max(0)..=x1.min(self.w as i64 - 1) {
				let (x, y) = (self.origin[0] + (cx as f32 + 0.5) * c, self.origin[1] + (cy as f32 + 0.5) * c);
				let (dx, dy) = (x - p[0][0], y - p[0][1]);
				let u = (dx * e2[1] - dy * e2[0]) / det;
				let v = (e1[0] * dy - e1[1] * dx) / det;
				// Barycentric margin in metres: each coordinate scaled by its opposite edge's length.
				let (mu, mv, mw) = (margin / lens[2].max(1e-3), margin / lens[0].max(1e-3), margin / lens[1].max(1e-3));
				if u < -mu || v < -mv || u + v > 1.0 + mw {
					continue;
				}
				let z = p[0][2] + u.clamp(0.0, 1.0) * e1[2] + v.clamp(0.0, 1.0) * e2[2];
				self.raise(cx, cy, (z + lift).min(zmax));
			}
		}
	}
}

fn xy_len(a: [f32; 3], b: [f32; 3]) -> f32 {
	((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt()
}

/// [b138 RN] RV137 n5: the area the map covers, per axis (min, max): the 0.1 % .. 99.9 % range of a sample of the positions, widened by half
/// its span + 30 m. A single stray far mesh (a few hundred vertices among millions) falls outside it and no longer makes the cell
/// size of the whole map coarser. Fewer than 1000 sampled points: everything.
fn play_window(sets: &[(&[[f32; 3]], &[(u32, [u32; 3])])]) -> [(f32, f32); 2] {
	let total: usize = sets.iter().filter(|s| !s.1.is_empty()).map(|s| s.0.len()).sum();
	let stride = (total / 65536).max(1);
	let mut xs: [Vec<f32>; 2] = [Vec::new(), Vec::new()];
	for (pos, faces) in sets {
		if faces.is_empty() {
			continue;
		}
		for p in pos.iter().step_by(stride).filter(|p| p.iter().all(|x| x.is_finite() && x.abs() < 1.0e5)) {
			xs[0].push(p[0]);
			xs[1].push(p[1]);
		}
	}
	let mut win = [(f32::MIN, f32::MAX); 2];
	if xs[0].len() < 1000 {
		return win;
	}
	for k in 0..2 {
		let n = xs[k].len();
		let (i0, i1) = (n / 1000, n - 1 - n / 1000);
		xs[k].select_nth_unstable_by(i1, |a, b| a.total_cmp(b));
		let hi = xs[k][i1];
		xs[k].select_nth_unstable_by(i0, |a, b| a.total_cmp(b));
		let lo = xs[k][i0];
		let pad = (hi - lo) * 0.5 + 30.0;
		win[k] = (lo - pad, hi + pad);
	}
	win
}

/// [b138 RN] A cheap fingerprint of the meshes a map is built from (counts and a sample of the positions): a rebuilt scene with the
/// same meshes keeps its map (rainfx/mod.rs `roof_from_scene`).
pub fn fingerprint(sets: &[(&[[f32; 3]], &[(u32, [u32; 3])])]) -> u64 {
	let mut h: u64 = 0xcbf2_9ce4_8422_2325;
	let mut mix = |v: u64| {
		h ^= v;
		h = h.wrapping_mul(0x0000_0100_0000_01b3);
	};
	mix(sets.len() as u64);
	for (pos, faces) in sets {
		mix(pos.len() as u64);
		mix(faces.len() as u64);
		for p in pos.iter().step_by(97) {
			p.iter().for_each(|x| mix(x.to_bits() as u64));
		}
		for f in faces.iter().step_by(131) {
			f.1.iter().for_each(|&i| mix(i as u64));
		}
	}
	h
}

/// The roof map of the meshes `sets` (positions, faces); None without any face.
pub fn build(sets: &[(&[[f32; 3]], &[(u32, [u32; 3])])]) -> Option<Roof> {
	let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
	let win = play_window(sets);
	for (pos, faces) in sets {
		if faces.is_empty() {
			continue;
		}
		for p in pos.iter().filter(|p| p.iter().all(|x| x.is_finite() && x.abs() < 1.0e5) && (0..2).all(|k| p[k] >= win[k].0 && p[k] <= win[k].1)) {
			(lo[0], lo[1], hi[0], hi[1]) = (lo[0].min(p[0]), lo[1].min(p[1]), hi[0].max(p[0]), hi[1].max(p[1]));
		}
	}
	if lo[0] > hi[0] {
		return None;
	}
	let ext = (hi[0] - lo[0]).max(hi[1] - lo[1]) + 2.0;
	let cell = CELL.max(ext / MAX_DIM as f32);
	let (w, h) = ((((hi[0] - lo[0]) / cell).floor() as u32 + 2).min(MAX_DIM), (((hi[1] - lo[1]) / cell).floor() as u32 + 2).min(MAX_DIM));
	let mut r = Roof { origin: [lo[0] - cell * 0.5, lo[1] - cell * 0.5], cell, w, h, top: vec![NONE; (w * h) as usize] };
	for (pos, faces) in sets {
		for (_, f) in faces.iter() {
			let [Some(a), Some(b), Some(c)] = f.map(|i| pos.get(i as usize).copied()) else { continue };
			if [a, b, c].iter().flatten().all(|x| x.is_finite() && x.abs() < 1.0e5) {
				r.add([a, b, c]);
			}
		}
	}
	Some(r)
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A 30 m floor at z 0 with a 4 x 4 m roof at z 3 over x 10..14: open ground tops at the floor, under the roof at 3, a sloped
	/// big face follows its plane (not its highest corner), a wall raises only the cells along it.
	#[test]
	fn roof_map_follows_floor_roof_slope_and_wall() {
		let pos = vec![
			[0.0, 0.0, 0.0], [30.0, 0.0, 0.0], [30.0, 30.0, 0.0], [0.0, 30.0, 0.0],
			[10.0, 10.0, 3.0], [14.0, 10.0, 3.0], [14.0, 14.0, 3.0], [10.0, 14.0, 3.0],
			[40.0, 0.0, 0.0], [60.0, 0.0, 10.0], [60.0, 20.0, 10.0],
			[0.0, 40.0, 0.0], [20.0, 40.0, 0.0], [20.0, 40.0, 6.0],
		];
		let faces = vec![(0, [0, 1, 2]), (0, [0, 2, 3]), (0, [4, 5, 6]), (0, [4, 6, 7]), (0, [8, 9, 10]), (0, [11, 12, 13])];
		let r = build(&[(&pos, &faces)]).expect("map");
		assert!(r.at(5.0, 5.0).unwrap().abs() < 1e-3, "open floor");
		assert!((r.at(12.0, 12.0).unwrap() - 3.0).abs() < 1e-3, "under the roof");
		let s = r.at(50.0, 2.0).unwrap();
		assert!((4.0..6.5).contains(&s), "slope at x 50 is 5 m high, not its 10 m corner: {s}");
		assert!(r.at(10.0, 40.0).unwrap() > 5.0, "on the wall");
		assert!(r.at(10.0, 43.5).is_none(), "beside the wall");
		assert!(r.at(-50.0, 0.0).is_none() && r.at(0.0, 999.0).is_none());
		assert!(build(&[]).is_none());
	}

	/// [b138 RN] A stray far mesh does not coarsen the map and does not stall it; the fingerprint follows the meshes.
	#[test]
	fn a_stray_far_mesh_is_left_out_and_the_fingerprint_follows_the_meshes() {
		let mut pos: Vec<[f32; 3]> = Vec::new();
		let mut faces: Vec<(u32, [u32; 3])> = Vec::new();
		for i in 0..2000 {
			let (x, y) = ((i % 50) as f32 * 4.0, (i / 50) as f32 * 4.0);
			let b = pos.len() as u32;
			pos.extend([[x, y, 0.0], [x + 3.0, y, 0.0], [x, y + 3.0, 0.0]]);
			faces.push((0, [b, b + 1, b + 2]));
		}
		let plain = build(&[(&pos, &faces)]).expect("map");
		let b = pos.len() as u32;
		pos.extend([[90000.0, 90000.0, 5.0], [90500.0, 90000.0, 5.0], [90000.0, 90500.0, 5.0]]);
		faces.push((0, [b, b + 1, b + 2]));
		let with = build(&[(&pos, &faces)]).expect("map");
		assert_eq!((with.cell, with.w, with.h), (plain.cell, plain.w, plain.h), "the stray mesh left the cell size alone");
		assert!(with.at(8.5, 8.5).is_some());
		let (p2, f2) = (pos.clone(), faces[..faces.len() - 1].to_vec());
		assert_ne!(fingerprint(&[(&pos, &faces)]), fingerprint(&[(&p2, &f2)]));
		assert_eq!(fingerprint(&[(&pos, &faces)]), fingerprint(&[(&p2, &faces)]));
	}
}
