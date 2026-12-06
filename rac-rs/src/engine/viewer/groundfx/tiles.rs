//! [PC] Snow & sand, the deformation field's tile pool (build 88, b88\D\DESIGN.md section 2), CPU half: world-space tiles of `TILE_M`
//! metres, each a layer of one Rgba8 2D-array texture (tiles_gpu.rs). Channels: R carve (share of the raised snow layer removed), G melt,
//! B compaction (a packed trough), A rim (a pushed-up lip). A tile gets a layer at its first mark; when all are taken, the one farthest
//! from the hero goes (an evicted tile = fully refilled snow). Marks keep the larger value per channel (blend Max on the GPU); every
//! `DECAY_STEP` game seconds every resident layer loses a whole number of 1/255 steps per channel (`Decay`), so a trench refills in
//! `snowrefill` seconds. The shaders find a world cell's layer through a 16 x 16 ring table (`ring_rows`).
use crate::ground_feed::Stamp;
use std::collections::HashMap;

/// Tile side (m).
pub const TILE_M: f32 = 8.0;
/// The shaders' lookup ring side (cells): 16 x 8 m = 128 m, twice the farthest layer range.
pub const RING: i32 = 16;
/// Game seconds between two decay steps.
pub const DECAY_STEP: f32 = 0.5;

/// The world cell of point (x, y).
pub fn cell(x: f32, y: f32) -> (i32, i32) {
	((x / TILE_M).floor() as i32, (y / TILE_M).floor() as i32)
}

/// (texels per side, layers) at a quality level: High 512^2 x 32 (1.56 cm, 32 MB), Medium 256^2 x 24, Low 256^2 x 16.
pub fn config(level: u8) -> (u32, usize) {
	match level {
		0 | 1 => (256, 16),
		2 => (256, 24),
		_ => (512, 32),
	}
}

pub struct Pool {
	pub side: u32,
	pub slots: usize,
	owner: Vec<Option<(i32, i32)>>,
	table: HashMap<(i32, i32), usize>,
	/// Layers handed to a new cell since the last GPU prepare: cleared before their first mark.
	pub fresh: Vec<usize>,
	/// The ring table changed since the last upload.
	pub changed: bool,
}

impl Pool {
	pub fn new(level: u8) -> Pool {
		let (side, slots) = config(level);
		Pool { side, slots, owner: vec![None; slots], table: HashMap::new(), fresh: Vec::new(), changed: true }
	}

	/// The layer of `cell`, if it has one.
	pub fn slot(&self, cell: (i32, i32)) -> Option<usize> {
		self.table.get(&cell).copied()
	}

	/// The resident (layer, cell) pairs.
	pub fn resident(&self) -> impl Iterator<Item = (usize, (i32, i32))> + '_ {
		self.owner.iter().enumerate().filter_map(|(i, o)| o.map(|c| (i, c)))
	}

	fn ring_of(c: (i32, i32)) -> (i32, i32) {
		(c.0.rem_euclid(RING), c.1.rem_euclid(RING))
	}

	fn evict(&mut self, slot: usize) {
		if let Some(c) = self.owner[slot].take() {
			self.table.remove(&c);
			self.changed = true;
		}
	}

	/// The layer of `cell`, handing it one when it has none: a free layer, else the farthest from `hero` (xy). A resident cell on the
	/// same ring entry (128 m away) is dropped first: the shaders see one cell per entry.
	pub fn assign(&mut self, cell: (i32, i32), hero: [f32; 2]) -> usize {
		if let Some(s) = self.slot(cell) {
			return s;
		}
		let ring = Self::ring_of(cell);
		let conflict = self.resident().find(|&(_, c)| Self::ring_of(c) == ring).map(|(s, _)| s);
		if let Some(s) = conflict {
			self.evict(s);
		}
		let free = self.owner.iter().position(Option::is_none);
		let slot = match free {
			Some(s) => s,
			None => {
				let d = |c: (i32, i32)| {
					let (x, y) = ((c.0 as f32 + 0.5) * TILE_M - hero[0], (c.1 as f32 + 0.5) * TILE_M - hero[1]);
					x * x + y * y
				};
				let far = self.resident().max_by(|a, b| d(a.1).total_cmp(&d(b.1))).map_or(0, |(s, _)| s);
				self.evict(far);
				far
			}
		};
		self.owner[slot] = Some(cell);
		self.table.insert(cell, slot);
		self.fresh.push(slot);
		self.changed = true;
		slot
	}

	/// The shaders' ring table: RING x RING entries (index y * RING + x of the cell's ring entry) of (cell x, cell y, layer, 1), or
	/// (0, 0, -1, 0) for an empty entry.
	pub fn ring_rows(&self) -> Vec<[i32; 4]> {
		let mut r = vec![[0, 0, -1, 0]; (RING * RING) as usize];
		for (s, c) in self.resident() {
			let (x, y) = Self::ring_of(c);
			r[(y * RING + x) as usize] = [c.0, c.1, s as i32, 1];
		}
		r
	}
}

/// The per-channel decay: each step every channel of every resident texel loses a whole number of 1/255 units, the fractions carried
/// to the next step (so a channel of full time `secs` empties in `secs` seconds on average, exactly on the 8-bit grid).
#[derive(Default, Clone, Copy, Debug)]
pub struct Decay {
	acc: [f32; 4],
}

impl Decay {
	/// The units to take this step of `dt` game seconds; `secs` = the seconds a full channel takes to empty (<= 0 = never).
	pub fn step(&mut self, dt: f32, secs: [f32; 4]) -> [u8; 4] {
		let mut u = [0u8; 4];
		for k in 0..4 {
			if secs[k] > 0.0 {
				self.acc[k] += 255.0 * dt / secs[k];
				let n = self.acc[k].floor().min(255.0);
				self.acc[k] -= n;
				u[k] = n as u8;
			}
		}
		u
	}
}

/// One mark of one stamp in one tile, in tile-local metres: (centre x, y, half a, half b), (heading, soft, rim width, 0), value.
pub type Inst = [[f32; 4]; 3];

/// The tile-local instances of `s`, one per tile its reach touches (layers assigned on the way). (layer, instance).
pub fn place(pool: &mut Pool, s: &Stamp, hero: [f32; 2], out: &mut Vec<(usize, Inst)>) {
	let r = s.reach();
	let (lo, hi) = (cell(r[0], r[1]), cell(r[2], r[3]));
	if hi.0 - lo.0 > 2 || hi.1 - lo.1 > 2 {
		return; // (a mark larger than a tile: not one the sources make)
	}
	for cy in lo.1..=hi.1 {
		for cx in lo.0..=hi.0 {
			let slot = pool.assign((cx, cy), hero);
			let (ox, oy) = (cx as f32 * TILE_M, cy as f32 * TILE_M);
			out.push((slot, [[s.at[0] - ox, s.at[1] - oy, s.half[0].max(0.005), s.half[1].max(0.005)], [s.heading, s.soft.max(0.001), s.rim_w, s.bowl.max(0.0)], s.value]));
		}
	}
}

/// The CPU twin of the stamp shader (tiles.wgsl `fs_stamp`) at tile-local point (x, y): what the mark writes there (before Max).
pub fn mark(i: &Inst, x: f32, y: f32) -> [f32; 4] {
	let (a, b, v) = (i[0], i[1], i[2]);
	let (dx, dy) = (x - a[0], y - a[1]);
	let (c, s) = (b[0].cos(), b[0].sin());
	let (u, w) = (dx * c + dy * s, -dx * s + dy * c);
	let r = a[2].min(a[3]);
	let (eu, ew) = ((u.abs() - (a[2] - r)).max(0.0), (w.abs() - (a[3] - r)).max(0.0));
	let dm = (eu * eu + ew * ew).sqrt() - r;
	let inner = if b[3] > 0.0 {
		// [b89] P4 a bowl (a blast pit): full at the path, a smooth wall to nothing at the half width.
		let q = ((dm + r) / r.max(1e-4)).clamp(0.0, 1.0);
		(b[3] * (1.0 - q * q)).min(1.0)
	} else {
		let t = ((dm + b[1]) / b[1]).clamp(0.0, 1.0);
		1.0 - t * t * (3.0 - 2.0 * t)
	};
	let rim = if b[2] > 0.0 && dm > 0.0 && dm < b[2] { (std::f32::consts::PI * dm / b[2]).sin() } else { 0.0 };
	[v[0] * inner, v[1] * inner, v[2] * inner, v[3] * rim]
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn tiles_are_reused_then_the_farthest_goes() {
		let mut p = Pool::new(1);
		assert_eq!((p.side, p.slots), (256, 16));
		let a = p.assign((0, 0), [0.0, 0.0]);
		assert_eq!(p.assign((0, 0), [0.0, 0.0]), a, "the same cell keeps its layer");
		for k in 1..16 {
			p.assign((k % 8, k / 8), [0.0, 0.0]);
		}
		assert_eq!(p.resident().count(), 16);
		p.fresh.clear();
		// Full: the hero stands near cell (0, 0); a new cell takes the layer of the farthest one ((7, 1)).
		let far = p.slot((7, 1)).unwrap();
		let got = p.assign((-1, 0), [4.0, 4.0]);
		assert_eq!(got, far, "LRU by distance to the hero");
		assert!(p.slot((7, 1)).is_none() && p.slot((0, 0)) == Some(a));
		assert_eq!(p.fresh, vec![got], "a reused layer is cleared before its first mark");
	}

	#[test]
	fn one_cell_per_ring_entry() {
		let mut p = Pool::new(3);
		let a = p.assign((1, 2), [0.0, 0.0]);
		let b = p.assign((1 + RING, 2), [0.0, 0.0]);
		assert!(p.slot((1, 2)).is_none(), "the old cell on that ring entry went");
		let rows = p.ring_rows();
		let e = rows[(2 * RING + 1) as usize];
		assert_eq!(e, [1 + RING, 2, b as i32, 1]);
		assert_eq!(rows.iter().filter(|r| r[3] == 1).count(), 1);
		let _ = a;
		assert_eq!(cell(-0.5, 8.5), (-1, 1));
	}

	#[test]
	fn decay_takes_whole_units_and_empties_on_time() {
		let mut d = Decay::default();
		let secs = [90.0, 180.0, 0.0, 12.0];
		let mut total = [0u32; 4];
		let steps = (90.0 / DECAY_STEP) as usize;
		for _ in 0..steps {
			let u = d.step(DECAY_STEP, secs);
			for k in 0..4 {
				total[k] += u[k] as u32;
			}
		}
		assert!((254..=255).contains(&total[0]), "R empties in snowrefill seconds: {}", total[0]);
		assert!((127..=128).contains(&total[1]), "G halfway after half of meltrefill: {}", total[1]);
		assert_eq!(total[2], 0, "0 s = never");
		assert!(total[3] >= 255 * 7, "A (12 s) far past empty");
		assert_eq!(Decay::default().step(1000.0, [1.0; 4]), [255; 4], "one step never takes more than everything");
	}

	/// [b89] P4: a blast pit is a bowl (no flat floor ring, no step): it falls smoothly from the centre to the rim, then the lip.
	#[test]
	fn a_bowl_stamp_has_a_smooth_wall_and_a_lip() {
		let mut p = Pool::new(3);
		let mut out = Vec::new();
		let s = Stamp::bowl([4.0, 4.0, 0.0], 1.0, 0.4, 1.2, [1.0, 0.0, 0.0, 1.0]);
		place(&mut p, &s, [4.0, 4.0], &mut out);
		let (_, i) = out[0];
		let v: Vec<f32> = (0..=20).map(|k| mark(&i, 4.0 + 0.05 * k as f32, 4.0)[0]).collect();
		assert_eq!(v[0], 1.0, "the centre is carved to the ground");
		assert!(v.windows(2).all(|w| w[1] <= w[0] + 1e-6), "never rises toward the rim: {v:?}");
		let steps = v.windows(2).map(|w| w[0] - w[1]).fold(0.0f32, f32::max);
		assert!(steps < 0.15, "no step in the wall: {v:?}");
		assert!(v[10] > 0.5 && v[10] < 1.0 && v[20] == 0.0, "half way down the wall, nothing at the rim: {v:?}");
		let lip = mark(&i, 4.0 + 1.2, 4.0);
		assert!(lip[0] == 0.0 && lip[3] > 0.9, "the thrown-out lip outside the bowl: {lip:?}");
	}

	#[test]
	fn a_stamp_lands_in_every_tile_it_touches_and_its_shape() {
		let mut p = Pool::new(3);
		let mut out = Vec::new();
		let s = Stamp { at: [7.9, 4.0, 0.0], half: [0.3, 0.2], heading: 0.0, soft: 0.05, rim_w: 0.1, value: [1.0, 0.0, 0.5, 1.0], bowl: 0.0 };
		place(&mut p, &s, [0.0, 0.0], &mut out);
		assert_eq!(out.len(), 2, "across the x = 8 m border: two tiles");
		let (_, i0) = out[0];
		let m = mark(&i0, 7.9, 4.0);
		assert_eq!((m[0], m[2], m[3]), (1.0, 0.5, 0.0), "centre: full carve, no rim");
		let edge = mark(&i0, 7.9, 4.0 + 0.2 + 0.05);
		assert!(edge[0] == 0.0 && edge[3] > 0.9, "half the rim width outside: the lip");
		assert_eq!(mark(&i0, 7.9 + 0.5, 4.0), [0.0; 4], "beyond the rim: nothing");
		let (_, i1) = out[1];
		assert!((i1[0][0] - (-0.1)).abs() < 1e-5, "local to the second tile");
		let huge = Stamp::disc([0.0; 3], 30.0, [1.0; 4]);
		let n = out.len();
		place(&mut p, &huge, [0.0, 0.0], &mut out);
		assert_eq!(out.len(), n, "a mark larger than a tile is refused");
	}
}
