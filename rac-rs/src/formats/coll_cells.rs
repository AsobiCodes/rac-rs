//! [PC] The collision tree of both games as the game reads it in RAM (build 88 D4, crater collision; layout of `collision.rs`, notes
//! decomp/notes/collision_and_gameplay.md): the INDEX (head {z0 i16, zn u16, zn x u16 offsets in words}, per z a y-table {y0 i16,
//! yn u16, yn x u32 byte offsets}, per (z, y) an x-table {x0 i16, xn u16, xn x u32 cell words}; every offset is from the tree base)
//! and the CELLS a cell word points at (word = byte offset from the tree << 8 | size in qwords; the game DMAs `size` qwords from
//! tree + offset into the scratchpad, so a cell is 16-byte aligned, <= 255 qwords and lies in [tree, tree + 16 MB)). A cell is
//! {face count u16, vertex count u8, quad count u8}, the vertex words (x, y 10 bits of 1/16 unit, z 12 bits of 1/64 unit, signed,
//! from the cell centre (4 i + 2 per axis)), the faces {v0, v1, v2, surface byte} (clockwise from above) and one fourth-vertex byte
//! per quad (the first `quad count` faces are quads: a second triangle (q, v2, v0)). Read [C] by the R&C1 lookup (Veldin 0x1efb50,
//! the same 40 words on every level) and R&C2's segment test (rac2\modcam_probe.rs). This file decodes and encodes exactly that,
//! byte for byte; `coll_dent.rs` builds the crater region from it. Game-neutral.

use std::collections::BTreeMap;

/// Lattice units per world unit: x / y (1/16) and z (1/64).
pub const XY_UNIT: i64 = 16;
pub const Z_UNIT: i64 = 64;
/// A cell's edge in world units, and in lattice units per axis.
pub const CELL: i64 = 4;
pub const CELL_XY: i64 = CELL * XY_UNIT;
pub const CELL_Z: i64 = CELL * Z_UNIT;
/// The largest cell the game's double buffer takes (qwords; the word keeps 8 bits).
pub const MAX_QWC: usize = 255;
/// The most faces a cell may hold: the head keeps a u16 face count, but every terrain query of the game reads only its low byte
/// [C R&C1 Aridia: `lbu $t6, 0($s7)` at 0x200f48 (segment), 0x201ef8 (sphere), 0x202b58 (third query); the same code on every
/// level], so face 256 and later are never tested and the quad bytes are read from inside the face array (build 88 D4g: the hero
/// fell through a crater cell of 375 faces).
pub const MAX_FACES: usize = 255;

/// A cell index (x, y, z), as the tree counts them (world / 4, floored).
pub type Idx = [i32; 3];

/// One face as stored: three vertex numbers, the surface byte, and the fourth vertex when it is a quad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CFace {
	pub v: [u8; 3],
	pub kind: u8,
	pub quad: Option<u8>,
}

/// A decoded cell: the vertex words as stored and the faces (quads first, as the format wants).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cell {
	pub verts: Vec<u32>,
	pub faces: Vec<CFace>,
}

fn rd16(b: &[u8], a: usize) -> Option<u16> {
	b.get(a..a + 2).map(|s| u16::from_le_bytes([s[0], s[1]]))
}

fn rd32(b: &[u8], a: usize) -> Option<u32> {
	b.get(a..a + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// The bytes a cell of `vc` vertices, `fc` faces and `qc` quads takes (before the 16-byte padding).
pub fn cell_len(vc: usize, fc: usize, qc: usize) -> usize {
	4 + 4 * vc + 4 * fc + qc
}

/// Qwords for `len` bytes.
pub fn qwc_of(len: usize) -> usize {
	len.div_ceil(16)
}

fn sext(v: u32, bits: u32) -> i32 {
	((v << (32 - bits)) as i32) >> (32 - bits)
}

/// A vertex word's offsets from the cell centre in lattice units (x, y 1/16; z 1/64).
pub fn vert_offsets(w: u32) -> [i32; 3] {
	[sext(w & 0x3ff, 10), sext((w >> 10) & 0x3ff, 10), sext(w >> 20, 12)]
}

/// The vertex word of lattice offsets from the centre; None when one does not fit (x / y -512..=511, z -2048..=2047).
pub fn vert_word(o: [i64; 3]) -> Option<u32> {
	let ok = (-512..=511).contains(&o[0]) && (-512..=511).contains(&o[1]) && (-2048..=2047).contains(&o[2]);
	ok.then(|| (o[0] as u32 & 0x3ff) | (o[1] as u32 & 0x3ff) << 10 | (o[2] as u32 & 0xfff) << 20)
}

/// The centre of cell `i` in lattice units.
pub fn centre(i: Idx) -> [i64; 3] {
	[i[0] as i64 * CELL_XY + CELL_XY / 2, i[1] as i64 * CELL_XY + CELL_XY / 2, i[2] as i64 * CELL_Z + CELL_Z / 2]
}

/// The cell holding lattice point `p` (x / y 1/16, z 1/64).
pub fn cell_of(p: [i64; 3]) -> Idx {
	[p[0].div_euclid(CELL_XY) as i32, p[1].div_euclid(CELL_XY) as i32, p[2].div_euclid(CELL_Z) as i32]
}

impl Cell {
	/// The cell at the start of `b` (the bytes from tree + offset).
	pub fn decode(b: &[u8]) -> Result<Cell, String> {
		let fc = rd16(b, 0).ok_or("cell: truncated head")? as usize;
		let (vc, qc) = (*b.get(2).ok_or("cell: truncated head")? as usize, *b.get(3).ok_or("cell: truncated head")? as usize);
		if qc > fc {
			return Err(format!("cell: {qc} quads > {fc} faces"));
		}
		if b.len() < cell_len(vc, fc, qc) {
			return Err("cell: truncated body".into());
		}
		let verts = (0..vc).map(|i| rd32(b, 4 + 4 * i).unwrap_or(0)).collect();
		let f0 = 4 + 4 * vc;
		let q0 = f0 + 4 * fc;
		let mut faces = Vec::with_capacity(fc);
		for i in 0..fc {
			let f = &b[f0 + 4 * i..f0 + 4 * i + 4];
			let quad = (i < qc).then(|| b[q0 + i]);
			if f[..3].iter().chain(quad.iter()).any(|&v| v as usize >= vc) {
				return Err(format!("cell: face {i} names a vertex past {vc}"));
			}
			faces.push(CFace { v: [f[0], f[1], f[2]], kind: f[3], quad });
		}
		Ok(Cell { verts, faces })
	}

	/// The quad count (the faces with a fourth vertex, which must come first).
	pub fn quads(&self) -> usize {
		self.faces.iter().take_while(|f| f.quad.is_some()).count()
	}

	/// Bytes before padding.
	pub fn len(&self) -> usize {
		cell_len(self.verts.len(), self.faces.len(), self.quads())
	}

	/// Qwords the cell word names.
	pub fn qwc(&self) -> usize {
		qwc_of(self.len())
	}

	/// The stored form, zero-padded to 16 bytes. Errors: more than 255 vertices / quads / faces (`MAX_FACES`), a quad after a triangle,
	/// a vertex number out of range, or more than `MAX_QWC` qwords.
	pub fn encode(&self) -> Result<Vec<u8>, String> {
		let (vc, fc, qc) = (self.verts.len(), self.faces.len(), self.quads());
		if vc > 255 || qc > 255 || fc > MAX_FACES {
			return Err(format!("cell: {vc} vertices / {fc} faces / {qc} quads do not fit"));
		}
		if self.faces[qc..].iter().any(|f| f.quad.is_some()) {
			return Err("cell: a quad after a triangle".into());
		}
		if self.faces.iter().any(|f| f.v.iter().chain(f.quad.iter()).any(|&v| v as usize >= vc)) {
			return Err("cell: a face names a missing vertex".into());
		}
		if self.qwc() > MAX_QWC {
			return Err(format!("cell: {} qwords > {MAX_QWC}", self.qwc()));
		}
		let mut b = Vec::with_capacity(self.qwc() * 16);
		b.extend_from_slice(&(fc as u16).to_le_bytes());
		b.extend_from_slice(&[vc as u8, qc as u8]);
		for w in &self.verts {
			b.extend_from_slice(&w.to_le_bytes());
		}
		for f in &self.faces {
			b.extend_from_slice(&[f.v[0], f.v[1], f.v[2], f.kind]);
		}
		b.extend(self.faces[..qc].iter().map(|f| f.quad.unwrap_or(0)));
		b.resize(self.qwc() * 16, 0);
		Ok(b)
	}

	/// Every triangle in lattice units (world), counter-clockwise from above (the stored order reversed; a quad gives two: (v2, v1, v0)
	/// and (q, v2, v0)), with its surface byte and (face number, half).
	pub fn triangles(&self, at: Idx) -> Vec<([[i64; 3]; 3], u8, (usize, u8))> {
		let c = centre(at);
		let p = |i: u8| {
			let o = vert_offsets(self.verts[i as usize]);
			[c[0] + o[0] as i64, c[1] + o[1] as i64, c[2] + o[2] as i64]
		};
		let mut out = Vec::with_capacity(self.faces.len() * 2);
		for (n, f) in self.faces.iter().enumerate() {
			out.push(([p(f.v[2]), p(f.v[1]), p(f.v[0])], f.kind, (n, 0)));
			if let Some(q) = f.quad {
				out.push(([p(q), p(f.v[2]), p(f.v[0])], f.kind, (n, 1)));
			}
		}
		out
	}
}

/// The tree's index read from `mem` (`mem[0]` = the tree base): every non-zero cell word by its cell index.
pub fn read_index(mem: &[u8]) -> Result<BTreeMap<Idx, u32>, String> {
	let bad = || "tree index: truncated".to_string();
	let (z0, zn) = (rd16(mem, 0).ok_or_else(bad)? as i16 as i32, rd16(mem, 2).ok_or_else(bad)? as usize);
	let mut out = BTreeMap::new();
	for zi in 0..zn {
		let zo = rd16(mem, 4 + 2 * zi).ok_or_else(bad)? as usize * 4;
		if zo == 0 {
			continue;
		}
		let (y0, yn) = (rd16(mem, zo).ok_or_else(bad)? as i16 as i32, rd16(mem, zo + 2).ok_or_else(bad)? as usize);
		for yi in 0..yn {
			let yo = rd32(mem, zo + 4 + 4 * yi).ok_or_else(bad)? as usize;
			if yo == 0 {
				continue;
			}
			let (x0, xn) = (rd16(mem, yo).ok_or_else(bad)? as i16 as i32, rd16(mem, yo + 2).ok_or_else(bad)? as usize);
			for xi in 0..xn {
				let w = rd32(mem, yo + 4 + 4 * xi).ok_or_else(bad)?;
				if w >> 8 != 0 {
					out.insert([x0 + xi as i32, y0 + yi as i32, z0 + zi as i32], w);
				}
			}
		}
	}
	Ok(out)
}

/// The bytes of the head and the y-tables (what changes when another tree is put at the same address): the hash input of the
/// crater table's "is this still our tree" check. None when the head does not read.
pub fn head_y_bytes(mem: &[u8]) -> Option<Vec<u8>> {
	let zn = rd16(mem, 2)? as usize;
	let mut out = mem.get(..4 + 2 * zn)?.to_vec();
	for zi in 0..zn {
		let zo = rd16(mem, 4 + 2 * zi)? as usize * 4;
		if zo != 0 {
			let yn = rd16(mem, zo + 2)? as usize;
			out.extend_from_slice(mem.get(zo..zo + 4 + 4 * yn)?);
		}
	}
	Some(out)
}

/// FNV-1a 64 of `head_y_bytes`.
pub fn head_hash(mem: &[u8]) -> Option<u64> {
	Some(head_y_bytes(mem)?.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3)))
}

/// A canonical index of `cells` (word per cell index; 0 words are left out): head, then every z's y-table (the z-table reaches them
/// in words, so they come first), then every y-table's x-tables. Errors when an index range does not fit the format (u16 counts,
/// y-tables past the z-table's 256 KB reach, indices that the game reads as unsigned (>= 0)).
pub fn write_index(cells: &BTreeMap<Idx, u32>) -> Result<Vec<u8>, String> {
	let live: Vec<(Idx, u32)> = cells.iter().filter(|(_, w)| **w >> 8 != 0).map(|(i, w)| (*i, *w)).collect();
	if live.is_empty() {
		return Ok(vec![0; 4]);
	}
	if live.iter().any(|(i, _)| i.iter().any(|&c| !(0..=0x7fff).contains(&c))) {
		return Err("tree index: a cell index outside 0..32767".into());
	}
	let (z0, z1) = (live.iter().map(|(i, _)| i[2]).min().unwrap_or(0), live.iter().map(|(i, _)| i[2]).max().unwrap_or(0));
	let zn = (z1 - z0 + 1) as usize;
	// rows[z] = (y0, y1, per y its (x, word) list)
	let mut rows: BTreeMap<i32, BTreeMap<i32, Vec<(i32, u32)>>> = BTreeMap::new();
	for (i, w) in &live {
		rows.entry(i[2]).or_default().entry(i[1]).or_default().push((i[0], *w));
	}
	let mut b = Vec::new();
	b.extend_from_slice(&(z0 as i16).to_le_bytes());
	b.extend_from_slice(&(zn as u16).to_le_bytes());
	b.resize((4 + 2 * zn).next_multiple_of(4), 0);
	let mut ytab: Vec<(usize, i32, &BTreeMap<i32, Vec<(i32, u32)>>)> = Vec::new();
	for (&z, ys) in &rows {
		let zo = b.len();
		if zo / 4 > 0xffff {
			return Err("tree index: a y-table past the z-table's reach".into());
		}
		b[4 + 2 * (z - z0) as usize..][..2].copy_from_slice(&((zo / 4) as u16).to_le_bytes());
		let (y0, y1) = (*ys.keys().next().unwrap_or(&0), *ys.keys().last().unwrap_or(&0));
		let yn = (y1 - y0 + 1) as usize;
		b.extend_from_slice(&(y0 as i16).to_le_bytes());
		b.extend_from_slice(&(yn as u16).to_le_bytes());
		b.resize(b.len() + 4 * yn, 0);
		ytab.push((zo, y0, ys));
	}
	for (zo, y0, ys) in ytab {
		for (&y, xs) in ys {
			let yo = b.len();
			b[zo + 4 + 4 * (y - y0) as usize..][..4].copy_from_slice(&(yo as u32).to_le_bytes());
			let (x0, x1) = (xs[0].0, xs[xs.len() - 1].0);
			let xn = (x1 - x0 + 1) as usize;
			b.extend_from_slice(&(x0 as i16).to_le_bytes());
			b.extend_from_slice(&(xn as u16).to_le_bytes());
			let base = b.len();
			b.resize(base + 4 * xn, 0);
			for &(x, w) in xs {
				b[base + 4 * (x - x0) as usize..][..4].copy_from_slice(&w.to_le_bytes());
			}
		}
	}
	Ok(b)
}

/// The game's own lookup (Veldin 0x1efb50, [C]): the cell word of index `i`, 0 for none (ranges read unsigned, as the game does).
pub fn lookup(mem: &[u8], i: Idx) -> u32 {
	let one = || -> Option<u32> {
		let zi = i[2] - rd16(mem, 0)? as i32;
		if zi < 0 || zi >= rd16(mem, 2)? as i32 {
			return Some(0);
		}
		let zo = rd16(mem, 4 + 2 * zi as usize)? as usize * 4;
		if zo == 0 {
			return Some(0);
		}
		let yi = i[1] - rd16(mem, zo)? as i32;
		if yi < 0 || yi >= rd16(mem, zo + 2)? as i32 {
			return Some(0);
		}
		let yo = rd32(mem, zo + 4 + 4 * yi as usize)? as usize;
		if yo == 0 {
			return Some(0);
		}
		let xi = i[0] - rd16(mem, yo)? as i32;
		if xi < 0 || xi >= rd16(mem, yo + 2)? as i32 {
			return Some(0);
		}
		rd32(mem, yo + 4 + 4 * xi as usize)
	};
	one().unwrap_or(0)
}

#[cfg(test)]
#[path = "coll_cells_tests.rs"]
pub(crate) mod tests;
