//! Tests of `coll_dent.rs` on synthetic floors: the profile (crater_shape.rs) pinned to numbers (the pack's test pins the engine's
//! `ground_crater::dz` to the same numbers), watertight results, downward probes on the profile, untouched cells kept, the cell
//! below a shallow floor made, the limits.

use super::*;
use crate::coll_cells::{centre, vert_word, write_index, CELL};

/// The crater profile the engine's `ground_crater::dz` gives too: since 2026-12-04 both are `crate::crater_shape::dz` itself (no
/// mirror to keep in step). (x, y, R, D) per crater.
pub(crate) fn prof(list: &[(f32, f32, f32, f32)], x: f32, y: f32) -> f32 {
	crate::crater_shape::dz(list.iter().copied(), x, y)
}

/// The numbers `ground_crater::dz` must give too (the pack's crater_coll test asserts them against the engine). 2026-12-04: the
/// deeper, uneven shape (crater_shape.rs; numbers printed by that code, the two kinds' new depths; 1.1 and 2.3 lie on the rims).
pub(crate) const PINNED: [((f32, f32), f32); 6] = [((0.0, 0.0), -0.624), ((0.6, 0.0), -0.23293073), ((1.1, 0.0), 0.042820144), ((2.3, 0.0), 0.025853323), ((3.0, 0.0), -0.416), ((3.38, 0.0), -0.1713544)];
pub(crate) const PIN_LIST: [(f32, f32, f32, f32); 2] = [(0.0, 0.0, 1.2, 0.624), (3.0, 0.0, 0.8, 0.416)];

#[test]
fn coll_dent_profile_mirror_pinned() {
	for ((x, y), want) in PINNED {
		let got = prof(&PIN_LIST, x, y);
		assert!((got - want).abs() < 2e-5, "({x}, {y}): {got} != {want}");
	}
}

#[test]
fn coll_dent_pitch_and_groups() {
	assert_eq!((pitch(0.25), pitch(0.8), pitch(1.2), pitch(1.6), pitch(9.0)), (3, 3, 5, 6, 16));
	let h = |x: f32, r: f32| Hole { at: [x, 10.0, 0.0], r };
	let g = groups(&[h(10.0, 0.8), h(11.0, 1.6), h(30.0, 1.2)], 0);
	assert_eq!(g.len(), 2);
	assert_eq!(g[0].p, 6);
	assert_eq!(g[0].holes, vec![0, 1]);
	for q in &g {
		assert!(q.b.iter().all(|c| c % q.p == 0), "{q:?}");
	}
	assert!(!meets(g[0].b, g[1].b));
}

#[test]
fn coll_dent_split_and_ears() {
	let t: Tri = [[0, 0, 0], [64, 0, 0], [0, 64, 0]];
	let pl = Plane::of(&t).unwrap();
	let p = Poly { v: t.iter().map(|p| PV { x: p[0], y: p[1], z: 0.0, pin: false }).collect(), e: (0..3).map(|j| Sup::Orig(t[j], t[(j + 1) % 3], false)).collect() };
	let mut odd = 0;
	let a = split(p.clone(), Cut::X(20), &pl, &mut odd);
	assert_eq!(a.len(), 2);
	let b: Vec<Poly> = a.into_iter().flat_map(|q| split(q, Cut::Y(20), &pl, &mut odd)).collect();
	assert_eq!(b.len(), 4);
	assert_eq!(split(p, Cut::X(64), &pl, &mut odd).len(), 1);
	assert_eq!(odd, 0);
	let mut area = 0;
	for q in &b {
		let mut out = Vec::new();
		ears(q.v.iter().map(|v| [v.x, v.y, 0]).collect(), &mut out, &mut odd);
		area += out.iter().map(|t| orient([t[0][0], t[0][1]], [t[1][0], t[1][1]], [t[2][0], t[2][1]])).sum::<i64>();
	}
	assert_eq!(area, 64 * 64, "pieces cover the triangle exactly (twice the area)");
	// A square with a T-vertex on its bottom edge: three triangles, the T-vertex used.
	let mut out = Vec::new();
	ears(vec![[0, 0, 0], [1, 0, 0], [2, 0, 0], [2, 2, 0], [0, 2, 0]], &mut out, &mut odd);
	assert_eq!(out.len(), 3);
	assert!(out.iter().any(|t| t.contains(&[1, 0, 0])));
	assert_eq!(odd, 0);
}

// ---- synthetic floors -----------------------------------------------------------------------------------------------------------

pub(crate) const TREE: u32 = 0x14_0000;
pub(crate) const TNEW: u32 = 0xC_1000;
pub(crate) const CAP: usize = 0x10_0000 - 0xC_1000;

/// A floor at height `z` over cells x0..x1, y0..y1 (world 4 m cells), as 2 m quads of surface byte `kind(x, y)` (quad centre).
pub(crate) fn floor(z: f32, xs: std::ops::Range<i32>, ys: std::ops::Range<i32>, kind: &dyn Fn(f32, f32) -> u8) -> BTreeMap<Idx, Cell> {
	let mut out = BTreeMap::new();
	let zl = (z * 64.0).round() as i64;
	for cx in xs {
		for cy in ys.clone() {
			let i = [cx, cy, (zl.div_euclid(cc::CELL_Z)) as i32];
			let c = centre(i);
			let mut cell = Cell::default();
			for (qx, qy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
				let (x0, y0) = (cx as i64 * CELL_XY + qx * 32, cy as i64 * CELL_XY + qy * 32);
				let corner = |x: i64, y: i64| vert_word([x - c[0], y - c[1], zl - c[2]]).unwrap();
				let n = cell.verts.len() as u8;
				// Stored clockwise from above: v0 (+,+), v1 (+,-), v2 (-,-), quad (-,+).
				cell.verts.extend([corner(x0 + 32, y0 + 32), corner(x0 + 32, y0), corner(x0, y0), corner(x0, y0 + 32)]);
				let k = kind((x0 + 16) as f32 / 16.0, (y0 + 16) as f32 / 16.0);
				cell.faces.push(CFace { v: [n, n + 1, n + 2], kind: k, quad: Some(n + 3) });
			}
			out.insert(i, cell);
		}
	}
	out
}

/// RAM with the tree of `cells` at `TREE` (index, then the cells).
pub(crate) fn ram_with(cells: &BTreeMap<Idx, Cell>) -> Vec<u8> {
	let enc: BTreeMap<Idx, Vec<u8>> = cells.iter().map(|(i, c)| (*i, c.encode().unwrap())).collect();
	let mut words: BTreeMap<Idx, u32> = enc.iter().map(|(i, b)| (*i, 0x100 | (b.len() / 16) as u32)).collect();
	let mut at = write_index(&words).unwrap().len().next_multiple_of(16);
	for (i, b) in &enc {
		words.insert(*i, (at as u32) << 8 | (b.len() / 16) as u32);
		at += b.len();
	}
	let mut t = write_index(&words).unwrap();
	t.resize(t.len().next_multiple_of(16), 0);
	for b in enc.values() {
		t.extend_from_slice(b);
	}
	let mut ram = vec![0u8; 0x20_0000];
	ram[TREE as usize..][..t.len()].copy_from_slice(&t);
	ram
}

/// Every triangle of the tree at `tree` in `ram` (deduplicated over cells).
pub(crate) fn all_tris(ram: &[u8], tree: u32) -> BTreeSet<(Tri, u8)> {
	let t = &ram[tree as usize..];
	let mut out = BTreeSet::new();
	for (i, w) in cc::read_index(t).unwrap() {
		let c = Cell::decode(&t[(w >> 8) as usize..]).unwrap();
		for (tri, k, _) in c.triangles(i) {
			out.insert(key(&tri, k));
		}
	}
	out
}

fn on_seg(c: [i64; 3], d: [i64; 3], p: [i64; 3]) -> bool {
	let (u, v) = ([d[0] - c[0], d[1] - c[1], d[2] - c[2]], [p[0] - c[0], p[1] - c[1], p[2] - c[2]]);
	let cr = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
	let dot = u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
	cr == [0, 0, 0] && dot >= 0 && dot <= u[0] * u[0] + u[1] * u[1] + u[2] * u[2]
}

/// Watertight: every directed edge has its reverse, or lies inside a reverse-direction edge (a T-vertex on a straight edge), or
/// lies on the floor's outer border (`border(p)`). Returns the number of edges checked.
pub(crate) fn assert_watertight(tris: &BTreeSet<(Tri, u8)>, border: &dyn Fn([i64; 3]) -> bool) -> usize {
	let edges: BTreeSet<([i64; 3], [i64; 3])> = tris.iter().flat_map(|(t, _)| (0..3).map(move |j| (t[j], t[(j + 1) % 3]))).collect();
	for &(a, b) in &edges {
		if edges.contains(&(b, a)) || (border(a) && border(b)) {
			continue;
		}
		// Covered by reverse-direction edges lying on a -> b (a straight edge split by T-vertices on the other side): their union.
		let len2 = (b[0] - a[0]).pow(2) + (b[1] - a[1]).pow(2) + (b[2] - a[2]).pow(2);
		let t = |p: [i64; 3]| (p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1]) + (p[2] - a[2]) * (b[2] - a[2]);
		let mut iv: Vec<(i64, i64)> = edges.iter().filter(|&&(c, d)| on_seg(a, b, c) && on_seg(a, b, d) && t(c) > t(d)).map(|&(c, d)| (t(d), t(c))).collect();
		iv.sort();
		let mut reach = 0;
		for (lo, hi) in iv {
			if lo <= reach {
				reach = reach.max(hi);
			}
		}
		let inside = edges.iter().any(|&(c, d)| on_seg(c, d, a) && on_seg(c, d, b) && t(c) > t(d));
		let covered = reach >= len2 || inside;
		assert!(covered, "open edge {a:?} -> {b:?}");
	}
	edges.len()
}

fn sand(_: f32, _: f32) -> u8 {
	7
}

fn built_ram(cells: &BTreeMap<Idx, Cell>, holes: &[Hole], list: &[(f32, f32, f32, f32)]) -> (Vec<u8>, Vec<u8>, Built) {
	let orig = ram_with(cells);
	let dz = |x: f32, y: f32| prof(list, x, y);
	let b = build(&orig, 0, TREE, TNEW, CAP, holes, &dz).unwrap();
	// Build 89: the region reaches the original x-tables of the rows it did not rebuild; their words are shifted as the RAM side does.
	assert_eq!(TNEW, crate::coll_ram::REGION);
	let mut ram = orig.clone();
	let xt = crate::coll_ram::install(&mut ram, TREE, &b.region);
	// The shift is taken back word for word.
	let mut back = ram.clone();
	crate::coll_ram::rebase::shift(&mut back, &xt, TREE - TNEW, false);
	back[TNEW as usize..][..b.region.len()].fill(0);
	assert!(back == orig, "unshift is not byte-identical");
	(orig, ram, b)
}

fn check_bowl(ram: &[u8], floor_z: f32, list: &[(f32, f32, f32, f32)], skip: &dyn Fn(f32, f32) -> bool) -> usize {
	let mut n = 0;
	let (x0, x1) = (list.iter().map(|c| c.0 - c.2 * 1.4).fold(f32::MAX, f32::min), list.iter().map(|c| c.0 + c.2 * 1.4).fold(f32::MIN, f32::max));
	let (y0, y1) = (list.iter().map(|c| c.1 - c.2 * 1.4).fold(f32::MAX, f32::min), list.iter().map(|c| c.1 + c.2 * 1.4).fold(f32::MIN, f32::max));
	let mut y = y0;
	while y <= y1 {
		let mut x = x0;
		while x <= x1 {
			if !skip(x, y) {
				let want = floor_z + prof(list, x, y);
				let (got, k) = probe_down(ram, 0, TNEW, x, y, floor_z + 1.0, floor_z - 1.0).unwrap_or_else(|| panic!("no ground at ({x}, {y})"));
				assert!((got - want).abs() <= 0.06 + 1.0 / 64.0, "({x}, {y}): {got} != {want} (kind {k})");
				n += 1;
			}
			x += 0.137;
		}
		y += 0.151;
	}
	n
}

fn border_of(x0: f32, x1: f32, y0: f32, y1: f32) -> impl Fn([i64; 3]) -> bool {
	move |p: [i64; 3]| {
		let (x, y) = (p[0] as f32 / 16.0, p[1] as f32 / 16.0);
		x == x0 || x == x1 || y == y0 || y == y1
	}
}

#[test]
fn coll_dent_one_crater_mid_cell_watertight_and_on_profile() {
	let cells = floor(9.0, 10..15, 10..15, &sand);
	// The Medium kind as made since 2026-12-04 (D = SLOPE_K R = 0.624 m): the lattice follows even this deep cone within check_bowl's
	// 0.06 m + 1/64.
	let list = [(50.1, 49.7, 1.2, 0.624)];
	let (orig, ram, b) = built_ram(&cells, &[Hole { at: [50.1, 49.7, 9.0], r: 1.2 }], &list);
	assert_eq!(b.kinds, vec![7]);
	assert_eq!(b.odd, 0);
	assert!(b.rebuilt >= 1 && b.tris.len() > 50, "{} cells, {} tris", b.rebuilt, b.tris.len());
	let n = assert_watertight(&all_tris(&ram, TNEW), &border_of(40.0, 60.0, 40.0, 60.0));
	assert!(n > 100);
	assert!(check_bowl(&ram, 9.0, &list, &|_, _| false) > 300);
	// Cells not beside the crater's cell keep their bytes (the new word points back at them).
	let (ot, nt) = (&orig[TREE as usize..], &ram[TNEW as usize..]);
	for (i, w) in cc::read_index(ot).unwrap() {
		if (i[0] - 12).abs() <= 1 && (i[1] - 12).abs() <= 1 {
			continue;
		}
		let nw = cc::lookup(nt, i);
		assert_eq!((nw & 0xff, TNEW + (nw >> 8)), (w & 0xff, TREE + (w >> 8)), "{i:?} kept");
	}
	assert_eq!(probe_down(&ram, 0, TNEW, 41.0, 41.0, 10.0, 8.0).map(|p| p.0), Some(9.0));
}

#[test]
fn coll_dent_crater_on_a_cell_corner_and_a_kind_border() {
	// Sand west of x = 48, rock (3) east of it; the crater on the corner of 4 cells reaches over the border.
	let kind = |x: f32, _: f32| if x < 48.0 { 7 } else { 3 };
	let cells = floor(9.0, 10..13, 10..13, &kind);
	let list = [(47.4, 48.0, 1.6, 0.4)];
	let (_, ram, b) = built_ram(&cells, &[Hole { at: [47.4, 48.0, 9.0], r: 1.6 }], &list);
	assert_eq!((b.kinds.clone(), b.odd), (vec![7], 0));
	assert_watertight(&all_tris(&ram, TNEW), &border_of(40.0, 52.0, 40.0, 52.0));
	assert!(check_bowl(&ram, 9.0, &list, &|x, _| x > 47.7) > 150);
	for y in [46.5f32, 47.3, 48.0, 49.1] {
		for x in [48.2f32, 48.9, 49.5] {
			assert_eq!(probe_down(&ram, 0, TNEW, x, y, 10.0, 8.0), Some((9.0, 3)), "rock at ({x}, {y}) stays");
		}
	}
}

#[test]
fn coll_dent_overlapping_and_far_craters() {
	let cells = floor(13.0, 10..16, 10..13, &sand);
	let list = [(45.0, 46.0, 1.2, 0.32), (46.3, 46.4, 0.8, 0.22), (58.0, 45.0, 1.6, 0.4)];
	let holes: Vec<Hole> = list.iter().map(|c| Hole { at: [c.0, c.1, 13.0], r: c.2 }).collect();
	let (_, ram, b) = built_ram(&cells, &holes, &list);
	assert_eq!((b.kinds.clone(), b.odd), (vec![7, 7, 7], 0));
	assert_watertight(&all_tris(&ram, TNEW), &border_of(40.0, 64.0, 40.0, 52.0));
	assert!(check_bowl(&ram, 13.0, &list[..2], &|_, _| false) > 200);
	assert!(check_bowl(&ram, 13.0, &list[2..], &|_, _| false) > 200);
}

#[test]
fn coll_dent_shallow_floor_makes_the_cell_below() {
	// Floor 0.3 m above the cell floor z = 8: the bowl (0.4 m) reaches into cell z 1, which did not exist.
	let cells = floor(8.3, 10..13, 10..13, &sand);
	assert!(cells.keys().all(|i| i[2] == 2));
	let list = [(46.0, 46.0, 1.6, 0.4)];
	let (_, ram, _) = built_ram(&cells, &[Hole { at: [46.0, 46.0, 8.3], r: 1.6 }], &list);
	let ix = cc::read_index(&ram[TNEW as usize..]).unwrap();
	assert!(ix.keys().any(|i| i[2] == 1), "a cell below");
	let (z, _) = probe_down(&ram, 0, TNEW, 46.0, 46.0, 9.0, 7.0).unwrap();
	assert!((z - 7.9).abs() < 0.03, "{z}");
	assert!(check_bowl(&ram, 8.3, &list, &|_, _| false) > 200);
}

#[test]
fn coll_dent_limits() {
	let cells = floor(9.0, 10..13, 10..13, &sand);
	let orig = ram_with(&cells);
	let dz = |x: f32, y: f32| prof(&[(46.0, 46.0, 1.2, 0.32)], x, y);
	let hole = [Hole { at: [46.0, 46.0, 9.0], r: 1.2 }];
	assert!(matches!(build(&orig, 0, TREE, TNEW, 64, &hole, &dz), Err(DentErr::Full(_))));
	let off = [Hole { at: [46.0, 46.0, 9.0], r: 1.2 }, Hole { at: [80.0, 80.0, 9.0], r: 1.2 }];
	assert_eq!(build(&orig, 0, TREE, TNEW, CAP, &off, &dz).unwrap_err(), DentErr::NoGround(1));
	let high = [Hole { at: [46.0, 46.0, 11.0], r: 1.2 }];
	assert_eq!(build(&orig, 0, TREE, TNEW, CAP, &high, &dz).unwrap_err(), DentErr::NoGround(0));
	assert!(matches!(build(&orig, 0, TREE, TREE + 16, CAP, &hole, &dz), Err(DentErr::Bad(_))));
	assert_eq!(CELL, 4);
}

/// Two triangles of one surface byte sharing an edge become one quad record whose halves (v0, v1, v2) and (v0, v2, q) are the two
/// triangles [C: the game's quad pass rewrites v1 := v2, v2 := q, Aridia 0x201134]; other surface bytes or no shared edge stay single.
#[test]
fn coll_dent_pair_packs_edge_mates_into_quads() {
	let rot = |t: [u32; 3], u: [u32; 3]| (0..3).any(|r| [t[r], t[(r + 1) % 3], t[(r + 2) % 3]] == u);
	let (t1, t2) = ([10u32, 11, 12], [10u32, 12, 13]);
	let (q, s) = pair(vec![(t1, 5), (t2, 5), ([20, 21, 22], 5), ([11, 12, 30], 6)]);
	assert_eq!(q.len(), 1);
	let ([v0, v1, v2, v3], k) = q[0];
	assert_eq!(k, 5);
	assert!(rot(t1, [v0, v1, v2]) && rot(t2, [v0, v2, v3]), "{:?}", q[0]);
	assert_eq!(s, vec![([20, 21, 22], 5), ([11, 12, 30], 6)]);
	let (q, s) = pair(vec![(t1, 5), (t2, 6)]);
	assert!(q.is_empty() && s.len() == 2);
}

/// A crater as wide as a cell on the fine floor: every rebuilt cell keeps the game's face limit, the new triangles ride in quad
/// records, and the bowl stays watertight and on the profile (the halves decode back to the same triangles).
#[test]
fn coll_dent_big_crater_keeps_the_face_limit() {
	let cells = floor(9.0, 9..16, 9..16, &sand);
	let list = [(50.0, 50.0, 2.0, 0.4)];
	let (_, ram, b) = built_ram(&cells, &[Hole { at: [50.0, 50.0, 9.0], r: 2.0 }], &list);
	let (mut quads, mut faces, mut most) = (0, 0, 0);
	for (_, w) in cc::read_index(&ram[TNEW as usize..]).unwrap() {
		let a = (TNEW + (w >> 8)) as usize;
		if a >= TNEW as usize + b.region.len() {
			continue;
		}
		let c = Cell::decode(&ram[a..]).unwrap();
		assert!(c.faces.len() <= cc::MAX_FACES);
		(quads, faces, most) = (quads + c.quads(), faces + c.faces.len(), most.max(c.faces.len()));
	}
	eprintln!("pairing: {faces} records hold {} triangles, largest cell {most} faces", faces + quads);
	assert!(10 * faces < 7 * (faces + quads), "{faces} records for {} triangles", faces + quads);
	assert_watertight(&all_tris(&ram, TNEW), &border_of(36.0, 64.0, 36.0, 64.0));
	assert!(check_bowl(&ram, 9.0, &list, &|_, _| false) > 300);
}
