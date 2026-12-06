//! Tests of `coll_cells.rs`: synthetic cells and indices, then every cell of 3 R&C1 levels (the PAL disc, `ORACLE_ISO`) and 3 R&C2
//! levels with their terrain chunks (`RAC2_ISO` or the dev PC's copy) decode -> encode to the same bytes, and the canonical index
//! reads back the same cells through the game's lookup. A disc that is not there skips its part.

use super::*;
use crate::bytes::u32_at;
use crate::level::Level;

fn sample_cell() -> Cell {
	let verts = [[-32, -32, 0], [31, -32, 4], [31, 31, -8], [-32, 31, 100], [0, 0, -2048], [511, -512, 2047]];
	Cell {
		verts: verts.iter().map(|&o| vert_word(o).unwrap()).collect(),
		faces: vec![
			CFace { v: [0, 1, 2], kind: 0x1f, quad: Some(3) },
			CFace { v: [2, 4, 5], kind: 0x80, quad: None },
			CFace { v: [5, 0, 1], kind: 3, quad: None },
		],
	}
}

#[test]
fn coll_cells_vertex_words_round_trip() {
	for o in [[0i64, 0, 0], [-512, 511, -2048], [511, -512, 2047], [-1, -1, -1], [17, -300, 999]] {
		let w = vert_word(o).unwrap();
		assert_eq!(vert_offsets(w).map(|c| c as i64), o);
	}
	assert!(vert_word([512, 0, 0]).is_none());
	assert!(vert_word([0, -513, 0]).is_none());
	assert!(vert_word([0, 0, 2048]).is_none());
	assert_eq!(cell_of(centre([3, -2, 7])), [3, -2, 7]);
	assert_eq!(cell_of([-1, 64, 255]), [-1, 1, 0]);
}

#[test]
fn coll_cells_synthetic_cell_round_trip() {
	let c = sample_cell();
	let b = c.encode().unwrap();
	assert_eq!(b.len() % 16, 0);
	assert_eq!(b.len() / 16, c.qwc());
	assert_eq!(c.len(), 4 + 6 * 4 + 3 * 4 + 1);
	assert_eq!(Cell::decode(&b).unwrap(), c);
	let t = c.triangles([1, 2, 3]);
	assert_eq!(t.len(), 4);
	let k = centre([1, 2, 3]);
	// Face 0 half 0 = (v2, v1, v0), half 1 = (q, v2, v0).
	assert_eq!(t[0].0[0], [k[0] + 31, k[1] + 31, k[2] - 8]);
	assert_eq!(t[1].0[0], [k[0] - 32, k[1] + 31, k[2] + 100]);
	assert_eq!(t[1].2, (0, 1));
	let mut bad = c.clone();
	bad.faces[0].v[0] = 6;
	assert!(bad.encode().is_err());
	let mut late_quad = c.clone();
	late_quad.faces[2].quad = Some(0);
	assert!(late_quad.encode().is_err());
	assert!(Cell::decode(&b[..b.len() - 16]).is_err() || c.len() <= b.len() - 16);
}

#[test]
fn coll_cells_synthetic_index_round_trip_and_lookup() {
	let mut m = BTreeMap::new();
	for (i, idx) in [[5, 9, 2], [6, 9, 2], [9, 9, 2], [5, 12, 2], [5, 9, 4], [0, 0, 0], [300, 1, 4]].iter().enumerate() {
		m.insert(*idx, ((0x100 + 0x40 * i as u32) << 8) | (i as u32 + 1));
	}
	let ix = write_index(&m).unwrap();
	assert_eq!(read_index(&ix).unwrap(), m);
	for (i, w) in &m {
		assert_eq!(lookup(&ix, *i), *w);
	}
	for i in [[7, 9, 2], [5, 10, 2], [5, 9, 3], [5, 9, 5], [-1, 9, 2], [301, 1, 4], [5, 8, 2]] {
		assert_eq!(lookup(&ix, i), 0, "{i:?}");
	}
	let mut neg = m.clone();
	neg.insert([-1, 0, 0], 0x100);
	assert!(write_index(&neg).is_err());
	assert_eq!(write_index(&BTreeMap::new()).unwrap(), vec![0; 4]);
	assert_eq!(head_hash(&ix), head_hash(&ix.clone()));
	let mut moved = m.clone();
	moved.insert([5, 13, 2], 0x200);
	assert_ne!(head_hash(&write_index(&moved).unwrap()), head_hash(&ix));
}

/// Every cell of the tree at `tree` decodes and re-encodes to its own bytes, its triangles equal `collision_block`'s, and the
/// canonical index reads back the same words through `lookup`. Returns (cells, canonical index bytes, largest qwc).
pub(crate) fn check_tree(name: &str, block: &[u8]) -> (usize, usize, usize) {
	let tree = &block[u32_at(block, 0).unwrap() as usize..];
	let idx = read_index(tree).unwrap();
	let mut mine = Vec::new();
	let mut max_q = 0;
	for (&i, &w) in &idx {
		let (off, q) = ((w >> 8) as usize, (w & 0xff) as usize);
		let c = Cell::decode(&tree[off..]).unwrap_or_else(|e| panic!("{name} {i:?}: {e}"));
		let e = c.encode().unwrap_or_else(|e| panic!("{name} {i:?}: {e}"));
		assert_eq!(e.len() / 16, q, "{name} {i:?}: qwc");
		assert_eq!(&e[..c.len()], &tree[off..off + c.len()], "{name} {i:?}: bytes");
		assert_eq!(lookup(tree, i), w, "{name} {i:?}: lookup");
		max_q = max_q.max(q);
		for (t, k, _) in c.triangles(i) {
			mine.push((i, t, k));
		}
	}
	let mut theirs: Vec<([i32; 3], [[i64; 3]; 3], u8)> = crate::collision::collision_block(block)
		.unwrap()
		.iter()
		.map(|f| (f.cell, f.v.map(|v| [(v[0] * 16.0).round() as i64, (v[1] * 16.0).round() as i64, (v[2] * 64.0).round() as i64]), f.kind))
		.collect();
	mine.sort();
	theirs.sort();
	assert_eq!(mine.len(), theirs.len(), "{name}: triangle count");
	assert!(mine == theirs, "{name}: triangles differ from collision_block");
	let ix = write_index(&idx).unwrap();
	assert_eq!(read_index(&ix).unwrap(), idx, "{name}: canonical index");
	let mut probes = 0;
	for i in idx.keys().step_by(7) {
		for d in [[0, 0, 0], [1, 0, 0], [0, 1, 0], [-1, 0, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]] {
			let p = [i[0] + d[0], i[1] + d[1], i[2] + d[2]];
			if p.iter().all(|&c| c >= 0) {
				assert_eq!(lookup(&ix, p), lookup(tree, p), "{name} {p:?}");
				probes += 1;
			}
		}
	}
	eprintln!("{name}: {} cells, canonical index {} bytes, largest cell {max_q} qw, {probes} lookups, {} triangles", idx.len(), ix.len(), mine.len());
	(idx.len(), ix.len(), max_q)
}

pub(crate) fn rc1_level(disc: &mut crate::iso::Disc, id: usize) -> Level {
	// The table of contents as rac1\toc.rs reads it (sector 1500, level table 0x28c8, headers 0x2434 bytes).
	let toc = disc.read_bytes(1500, 0x2960).unwrap();
	let h_sec = crate::iso::u32_le(&toc, 0x28c8 + id * 8) as u64;
	let h = disc.read_bytes(h_sec, 0x2434).unwrap();
	let r = |i: usize| crate::level::SectorRange { sector: crate::iso::u32_le(&h, 8 + i * 8) as u64, sectors: crate::iso::u32_le(&h, 12 + i * 8) as u64 };
	let info = crate::level::DiscLevel { id, header_sector: h_sec, data: r(0), gameplay_pal: r(2), occlusion: r(3) };
	Level::load(disc, &info).unwrap()
}

pub(crate) fn core_coll(l: &Level) -> Option<&[u8]> {
	let start = u32_at(&l.index, crate::collision::COLLISION_OFFSET).ok()? as usize;
	(start != 0).then(|| l.block(start).unwrap())
}

#[test]
fn coll_cells_rc1_levels_round_trip() {
	let Ok(p) = std::env::var("ORACLE_ISO") else { return };
	let Ok(mut disc) = crate::iso::Disc::open(std::path::Path::new(&p)) else { return };
	for (id, name) in [(0, "veldin"), (2, "aridia"), (11, "pokitaru")] {
		let l = rc1_level(&mut disc, id);
		let (n, _, q) = check_tree(&format!("rc1 {name}"), core_coll(&l).unwrap());
		assert!(n > 100 && q <= MAX_QWC, "{name}");
	}
}

pub(crate) fn rc2_iso() -> Option<String> {
	let p = std::env::var("RAC2_ISO").unwrap_or_else(|_| "E:/Ratchet & Clank 2 (Europe, Australia) (En,Fr,De,Es,It)/Ratchet & Clank 2 (Europe, Australia) (En,Fr,De,Es,It).iso".into());
	std::path::Path::new(&p).is_file().then_some(p)
}

#[test]
fn coll_cells_rc2_levels_and_chunks_round_trip() {
	let Some(iso) = rc2_iso() else { return };
	for (id, name) in [(0, "aranos"), (4, "barlow"), (7, "siberius")] {
		let (l, _, colls) = crate::rc2::level::load_level_chunk_parts(&iso, id).unwrap();
		if let Some(b) = core_coll(&l) {
			check_tree(&format!("rc2 {name} core"), b);
		}
		for (k, b) in colls.iter().enumerate().filter(|(_, b)| b.len() >= 4) {
			check_tree(&format!("rc2 {name} chunk {k}"), b);
		}
	}
}

/// [C] Every terrain query of the game reads the face count's low byte only (R&C1 Aridia `lbu $t6, 0($s7)` at 0x200f48 / 0x201ef8 /
/// 0x202b58): a cell of 256 faces would be read as 0, so the encoder refuses it.
#[test]
fn coll_cells_face_count_is_the_games_low_byte() {
	assert_eq!(MAX_FACES, 255);
	let mut c = sample_cell();
	let f = CFace { v: [1, 2, 4], kind: 0x1f, quad: None };
	c.faces.resize(MAX_FACES, f);
	let b = c.encode().unwrap();
	assert_eq!((b[0], b[1]), (255, 0));
	assert_eq!(Cell::decode(&b).unwrap(), c);
	c.faces.push(f);
	assert!(c.encode().is_err());
}

/// (build 89 C) The region need per level: the canonical index of every tree of both games next to the region size
/// (`coll_ram::END - REGION`); prints a table (run with `--nocapture`). Since build 89 the region holds the head and every y-table
/// (the skeleton, copied by every build) plus only the changed rows' x-tables and cells, so (review 89 n2) it asserts that every tree
/// reads and that its skeleton takes at most half the region (the rest is the room for craters).
fn need_row(name: &str, block: &[u8], rows: &mut Vec<String>, bad: &mut Vec<String>) {
	let tree = &block[u32_at(block, 0).unwrap() as usize..];
	let Ok(idx) = read_index(tree) else {
		bad.push(format!("{name}: the index does not read"));
		return;
	};
	let ix = write_index(&idx).map(|b| b.len()).unwrap_or(usize::MAX);
	let data: usize = idx.values().map(|w| (w & 0xff) as usize * 16).sum();
	let cap = (crate::coll_ram::END - crate::coll_ram::REGION) as usize;
	let r16 = |o: usize| tree.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize);
	let zn = r16(2).unwrap_or(0);
	let skel = 4 + 2 * zn + (0..zn).filter_map(|zi| r16(4 + 2 * zi).filter(|&z| z != 0)).map(|zo| 4 + 4 * r16(zo * 4 + 2).unwrap_or(0)).sum::<usize>();
	if skel > cap / 2 {
		bad.push(format!("{name}: skeleton {skel} B over half the region"));
	}
	rows.push(format!("{name:<22} cells {:>6}  index {:>7} B  ({:>3}% of region)  skeleton {:>6} B ({:>2}%)  cell data {:>8} B", idx.len(), ix, ix * 100 / cap, skel, skel * 100 / cap, data));
}

#[test]
fn coll_region_need_table() {
	let (mut rows, mut bad) = (Vec::new(), Vec::new());
	if let Some(iso) = rc2_iso() {
		for id in 0..27 {
			let Ok((l, _, colls)) = crate::rc2::level::load_level_chunk_parts(&iso, id) else { continue };
			if let Some(b) = core_coll(&l) {
				need_row(&format!("rc2 level {id} core"), b, &mut rows, &mut bad);
			}
			for (k, b) in colls.iter().enumerate().filter(|(_, b)| b.len() >= 4) {
				need_row(&format!("rc2 level {id} chunk {k}"), b, &mut rows, &mut bad);
			}
		}
	}
	if let Ok(p) = std::env::var("ORACLE_ISO") {
		if let Ok(mut disc) = crate::iso::Disc::open(std::path::Path::new(&p)) {
			for id in 0..19 {
				let Ok(l) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| rc1_level(&mut disc, id))) else { continue };
				if let Some(b) = core_coll(&l) {
					need_row(&format!("rc1 level {id}"), b, &mut rows, &mut bad);
				}
			}
		}
	}
	eprintln!("region = {} bytes\n{}", crate::coll_ram::END - crate::coll_ram::REGION, rows.join("\n"));
	assert!(bad.is_empty(), "{bad:#?}");
}
