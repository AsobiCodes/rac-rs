//! Tests of `coll_ram.rs` on the synthetic floors of `coll_dent_tests`: nothing written without craters, the whole life of a crater
//! (made, held while the hero stands in it, settled, removed) ends with RAM byte for byte as before, stale tables are restored,
//! the game's own res writes, a busy region, craters without ground, the 16-crater limit, savestates.

use super::*;
use crate::coll_job::build_list;
use crate::coll_dent::tests::{floor, prof, ram_with, TREE};

const RES: u32 = 0x1F_0000;
const Z: f32 = 8.0;

fn world() -> Vec<u8> {
	let mut ram = ram_with(&floor(Z, 0..6, 0..6, &|_, _| 7));
	wr32(&mut ram, RES, TREE);
	ram
}

fn pf(ds: &[Dent], x: f32, y: f32) -> f32 {
	let l: Vec<(f32, f32, f32, f32)> = ds.iter().map(|d| (d.at[0], d.at[1], d.r, d.d)).collect();
	prof(&l, x, y)
}

fn field(hero: Option<[f32; 3]>) -> Field {
	Field { active: true, key: 7, res: RES, hero, fields_per_s: 1.0, settle_s: 4.0, delay: 0 }
}

fn dent(x: f32, y: f32) -> Dent {
	Dent { at: [x, y, Z], r: 1.2, d: 0.3 }
}

fn go(ram: &mut [u8], f: &Field, new: &[Dent]) -> Step {
	let mut q = new.to_vec();
	let s = step(ram, f, &mut q, pf, &mut Worker::default());
	assert!(q.is_empty(), "queue not taken");
	s
}

fn floor_at(ram: &[u8], x: f32, y: f32) -> f32 {
	let tree = rd32(ram, RES).unwrap();
	cd::probe_down(ram, 0, tree, x, y, Z + 1.0, Z - 1.0).unwrap().0
}

#[test]
fn coll_ram_table_round_trip() {
	let mut ram = vec![0u8; 0x20_0000];
	let e = Entry { at: [1.0, 2.0, 3.0], r: 1.5, full: 0.3, age: 9, applied: 0.2, kind: 7 };
	let t = Table { key: 3, res: RES, orig: TREE, t_new: REGION, hash: 0x1234_5678_9abc_def0, used: 0x40, serial: 5, due: 2, job_new: 1, entries: vec![e, e], built: vec![e], job: vec![e, e, e], tick: 11, len: 0x2340, skel: 0xfedc_ba98_7654_3210, yh: std::array::from_fn(|k| 0x1111_0000_0000_0001 * (k as u64 + 1)) };
	t.write(&mut ram);
	assert_eq!(Table::read(&ram), Some(t));
	assert_eq!(dents(&ram), vec![Dent { at: [1.0, 2.0, 3.0], r: 1.5, d: 0.2 }]);
}

#[test]
fn coll_ram_idle_writes_nothing() {
	let orig = world();
	let mut ram = orig.clone();
	assert_eq!(go(&mut ram, &field(None), &[]), Step::Idle);
	let off = Field { active: false, ..field(None) };
	assert_eq!(go(&mut ram, &off, &[dent(10.0, 10.0)]), Step::Idle);
	assert!(ram == orig);
}

#[test]
fn coll_ram_crater_life_restores_byte_for_byte() {
	let orig = world();
	let mut ram = orig.clone();
	let s = go(&mut ram, &field(None), &[dent(10.0, 10.0)]);
	assert!(matches!(s, Step::Rebuilt { dents: 1, dropped: 0, .. }), "{s:?}");
	assert_eq!(rd32(&ram, RES), Some(REGION));
	assert_eq!(rd32(&orig, RES), Some(TREE));
	let t = Table::read(&ram).unwrap();
	assert_eq!((t.orig, t.entries.len(), t.entries[0].kind), (TREE, 1, 7));
	assert!((floor_at(&ram, 10.0, 10.0) - (Z - 0.3)).abs() <= 0.06 + 1.0 / 64.0);
	assert!((floor_at(&ram, 2.0, 2.0) - Z).abs() < 1e-4);
	// Held at full depth while the hero stands in it, also after the hold time.
	let inside = field(Some([10.3, 9.8, Z - 0.3]));
	for _ in 0..70 {
		assert_eq!(go(&mut ram, &inside, &[]), Step::Kept);
	}
	assert_eq!(Table::read(&ram).unwrap().entries[0].applied, 0.3);
	// A savestate now.
	let saved = ram.clone();
	// The hero walks off after the settle time: flat at once, the RAM is the original again.
	assert_eq!(go(&mut ram, &field(Some([20.0, 20.0, Z])), &[]), Step::Restored("empty"));
	assert!(ram == orig, "RAM differs after the last crater");
	assert_eq!(go(&mut ram, &field(None), &[]), Step::Idle);
	// A crater nobody stands in: held 60 s, then settled in 2 cm steps (0.24, 0.16, 0.08), then removed.
	let mut ram2 = orig.clone();
	assert!(matches!(go(&mut ram2, &field(None), &[dent(10.0, 10.0)]), Step::Rebuilt { .. }));
	let mut steps = Vec::new();
	for _ in 0..70 {
		match go(&mut ram2, &field(None), &[]) {
			Step::Kept => {}
			Step::Rebuilt { .. } => steps.push(Table::read(&ram2).unwrap().entries[0].applied),
			s => {
				assert_eq!(s, Step::Restored("empty"));
				break;
			}
		}
	}
	assert_eq!(steps.len(), 3, "{steps:?}");
	assert!(steps.windows(2).all(|w| w[1] < w[0]) && (steps[0] - 0.24).abs() < 1e-4, "{steps:?}");
	assert!(ram2 == orig);
	// Loading the savestate brings the crater back.
	let mut ram = saved;
	assert_eq!(go(&mut ram, &inside, &[]), Step::Kept);
	assert!((floor_at(&ram, 10.0, 10.0) - (Z - 0.3)).abs() <= 0.06 + 1.0 / 64.0);
}

#[test]
fn coll_ram_stale_tables_restore() {
	let orig = world();
	for (why, f) in [("level", Field { key: 8, ..field(None) }), ("off", Field { active: false, ..field(None) })] {
		let mut ram = orig.clone();
		assert!(matches!(go(&mut ram, &field(None), &[dent(10.0, 10.0)]), Step::Rebuilt { .. }));
		assert_eq!(go(&mut ram, &f, &[]), Step::Restored(why));
		assert!(ram == orig, "{why}");
	}
	// The game put another tree at the same address (an R&C2 chunk; written whole): its head hash differs, its words stay its own.
	let mut ram = orig.clone();
	assert!(matches!(go(&mut ram, &field(None), &[dent(10.0, 10.0)]), Step::Rebuilt { .. }));
	let mut want = orig.clone();
	want[TREE as usize] ^= 1;
	let n = crate::coll_job::tree_len(&orig[TREE as usize..]).unwrap();
	ram[TREE as usize..][..n].copy_from_slice(&want[TREE as usize..][..n]);
	assert_eq!(go(&mut ram, &field(None), &[]), Step::Restored("tree"));
	assert!(ram == want);
	// The game wrote the same tree again (a reload: pristine x-tables under our region), with and without its res word.
	for res_too in [false, true] {
		let mut ram = orig.clone();
		assert!(matches!(go(&mut ram, &field(None), &[dent(10.0, 10.0)]), Step::Rebuilt { .. }));
		ram[TREE as usize..][..n].copy_from_slice(&orig[TREE as usize..][..n]);
		if res_too {
			wr32(&mut ram, RES, TREE);
		}
		assert_eq!(go(&mut ram, &field(None), &[]), Step::Dropped("reload"), "res too {res_too}");
		assert!(ram == orig, "res too {res_too}");
		assert_eq!(go(&mut ram, &field(None), &[]), Step::Idle);
	}
	// A build 88 table (version 2, the region a whole tree, nothing shifted) from an old savestate: put back once.
	let mut ram = orig.clone();
	let t = Table { key: 7, res: RES, orig: TREE, t_new: REGION, hash: tree_hash(&orig, TREE).unwrap(), used: 0x100, serial: 1, ..Table::default() };
	t.write(&mut ram);
	wr32(&mut ram, TABLE + 4, VERSION_FULL_COPY);
	ram[REGION as usize..][..0x100].fill(0x5a);
	wr32(&mut ram, RES, REGION);
	assert_eq!(go(&mut ram, &field(None), &[]), Step::Restored("old"));
	assert!(ram == orig);
	// A build 89 table (version 3: shifted x-tables, no probe words) from an old savestate: unshifted and put back once.
	let mut ram = orig.clone();
	assert!(matches!(go(&mut ram, &field(None), &[dent(10.0, 10.0)]), Step::Rebuilt { .. }));
	wr32(&mut ram, TABLE + 4, VERSION_REBASE_89);
	assert_eq!(go(&mut ram, &field(None), &[]), Step::Restored("old"));
	assert!(ram == orig);
}

#[test]
fn coll_ram_game_writes_the_res_word() {
	let orig = world();
	let mut ram = orig.clone();
	assert!(matches!(go(&mut ram, &field(None), &[dent(10.0, 10.0)]), Step::Rebuilt { .. }));
	wr32(&mut ram, RES, TREE);
	assert_eq!(go(&mut ram, &field(None), &[]), Step::Rewired);
	assert_eq!(rd32(&ram, RES), Some(REGION));
	wr32(&mut ram, RES, 0x15_0000);
	assert_eq!(go(&mut ram, &field(None), &[]), Step::Dropped("res"));
	assert_eq!(rd32(&ram, RES), Some(0x15_0000));
	assert!(ram[TABLE as usize..END as usize].iter().all(|&b| b == 0));
}

#[test]
fn coll_ram_refusals() {
	let orig = world();
	// The block is not free.
	let mut busy = orig.clone();
	busy[0xC_8000] = 1;
	let before = busy.clone();
	assert_eq!(go(&mut busy, &field(None), &[dent(10.0, 10.0)]), Step::Refused("region in use"));
	assert!(busy == before);
	// No ground under the crater (2 m above the floor).
	let mut ram = orig.clone();
	let high = Dent { at: [10.0, 10.0, Z + 2.0], ..dent(0.0, 0.0) };
	assert_eq!(go(&mut ram, &field(None), &[high]), Step::Refused("no ground"));
	assert!(ram == orig);
	// One good, one without ground: the good one stays.
	let s = go(&mut ram, &field(None), &[dent(10.0, 10.0), high]);
	assert!(matches!(s, Step::Rebuilt { dents: 1, dropped: 1, .. }), "{s:?}");
}

#[test]
fn coll_ram_seventeenth_drops_the_oldest() {
	let mut ram = world();
	let list: Vec<Dent> = (0..17).map(|i| Dent { at: [2.0 + 4.0 * (i % 5) as f32, 2.0 + 4.0 * (i / 5) as f32, Z], r: 0.5, d: 0.1 }).collect();
	let s = go(&mut ram, &field(None), &list);
	assert!(matches!(s, Step::Rebuilt { dents: 16, dropped: 0, .. }), "{s:?}");
	let t = Table::read(&ram).unwrap();
	assert_eq!(t.entries.len(), MAX);
	assert_eq!(t.entries[0].at, list[1].at);
	assert!((floor_at(&ram, 2.0, 2.0) - Z).abs() < 1e-4);
	assert!(floor_at(&ram, 6.0, 2.0) < Z - 0.05);
}

/// [b103] R55: a crater dug deeper by later blasts keeps its centre and replaces its entry (one entry per spot, the newest); the
/// floor follows it down to the deepest step (1.6 m, R 3.1 m) and stays solid all the way (no hole to fall through); a crater at
/// another spot is a new entry.
#[test]
fn coll_ram_a_deepened_crater_replaces_its_entry() {
	let mut ram = world();
	let at = [12.0, 12.0, Z];
	let mut list = vec![Dent { at, r: 1.2, d: 0.624 }, dent(4.0, 4.0)];
	let s = go(&mut ram, &field(None), &list);
	assert!(matches!(s, Step::Rebuilt { dents: 2, dropped: 0, .. }), "{s:?}");
	for (k, (r, d)) in [(1.8f32, 0.936f32), (2.4, 1.248), (3.08, 1.6)].into_iter().enumerate() {
		let s = go(&mut ram, &field(None), &[Dent { at, r, d }]);
		assert!(matches!(s, Step::Rebuilt { dents: 2, dropped: 0, .. }), "step {k}: {s:?}");
		let t = Table::read(&ram).unwrap();
		assert_eq!(t.entries.len(), 2, "step {k}: one entry per spot");
		assert_eq!((t.entries[1].at, t.entries[1].r, t.entries[1].full, t.entries[1].age), (at, r, d, 1), "the newest, replaced (aged once by this step)");
		list[0] = Dent { at, r, d };
		let tree = rd32(&ram, RES).unwrap();
		for (x, y) in [(12.0, 12.0), (12.0 + 0.5 * r, 12.0), (12.0, 12.0 - 0.9 * r), (12.0 + 1.1 * r, 12.0)] {
			let want = Z + pf(&list, x, y);
			let got = cd::probe_down(&ram, 0, tree, x, y, Z + 1.0, Z - 3.0).map(|f| f.0);
			assert!(got.is_some_and(|z| (z - want).abs() < (0.04 * r).max(0.08)), "step {k} at ({x}, {y}): floor {got:?}, profile {want}");
		}
	}
	assert!((floor_at(&ram, 4.0, 4.0) - (Z + pf(&list, 4.0, 4.0))).abs() < 0.05, "the other crater kept");
}

/// A crater at (10, 10) built at once: (the pristine RAM, the RAM, the original x-tables the region reaches = their live words shifted).
fn built() -> (Vec<u8>, Vec<u8>, Vec<u32>) {
	let orig = world();
	let mut ram = orig.clone();
	assert!(matches!(go(&mut ram, &field(None), &[dent(10.0, 10.0)]), Step::Rebuilt { .. }));
	let xt = hooked(&ram, &Table::read(&ram).unwrap());
	assert!(xt.len() >= 3, "{} x-tables reached", xt.len());
	(orig, ram, xt)
}

/// The bytes of the x-table at `a` (its count word and its words).
fn xt_bytes(ram: &[u8], a: u32) -> std::ops::Range<usize> {
	let xn = u16::from_le_bytes([ram[a as usize + 2], ram[a as usize + 3]]) as usize;
	a as usize..a as usize + 4 + 4 * xn
}

/// A word of another block: no shifted cell word (its offset is below the shift) and no cell of the tree (offset not a multiple of 16).
const JUNK: u32 = 0x0000_1233;

fn junk_tail(ram: &mut [u8], a: u32, words: usize) {
	let r = xt_bytes(ram, a);
	for c in ram[r.end - 4 * words..r.end].chunks_exact_mut(4) {
		c.copy_from_slice(&JUNK.to_le_bytes());
	}
}

/// Build 90 C (review 89 M1): a reload of the same tree that has rewritten only the first half of the shifted x-tables (pristine
/// words again) is seen at the next field: the table is dropped and the shift of the other half is taken back too (every word still
/// a cell of the tree), so the RAM is the pristine tree byte for byte.
#[test]
fn coll_ram_part_done_reload_unhooks_the_rest() {
	let (orig, mut ram, xt) = built();
	for &a in &xt[..xt.len() / 2] {
		let r = xt_bytes(&orig, a);
		ram[r.clone()].copy_from_slice(&orig[r]);
	}
	assert!(rebase::all_shifted(&ram, &xt[xt.len() / 2..], TREE - REGION), "the second half is still shifted");
	assert!(ram != orig);
	assert_eq!(go(&mut ram, &field(None), &[]), Step::Dropped("reload"));
	assert!(ram == orig, "RAM differs after the part-done reload");
	assert_eq!(go(&mut ram, &field(None), &[]), Step::Idle);
}

/// The pristine RAM with the x-table at `a` as it is in `from` (an x-table another block lies over: never touched).
fn but(orig: &[u8], from: &[u8], a: u32) -> Vec<u8> {
	let mut want = orig.to_vec();
	let r = xt_bytes(from, a);
	want[r.clone()].copy_from_slice(&from[r]);
	want
}

/// Build 90 C: a foreign block over the tail of a shifted x-table (a WAD block; the first word still shifted) is seen within
/// `SLICES` fields; the table is dropped, the res word goes back to the original tree and no word of that x-table is touched (the
/// shift is never taken back over another block's data). Review 90 m2: every OTHER reached x-table is unshifted (before build 91
/// they all stayed shifted under the original tree), so the RAM is the pristine tree but for the block.
#[test]
fn coll_ram_foreign_block_over_a_shifted_xtable() {
	let (orig, mut ram, xt) = built();
	let a = *xt.iter().max_by_key(|&&a| xt_bytes(&ram, a).len()).unwrap();
	assert!(xt_bytes(&ram, a).len() >= 4 + 4 * 3);
	junk_tail(&mut ram, a, 2);
	let mut seen = None;
	for i in 0..=rebase::SLICES {
		let before = ram.clone();
		let s = go(&mut ram, &field(None), &[]);
		if s != Step::Kept {
			seen = Some((i, s, before));
			break;
		}
	}
	let (i, s, before) = seen.expect("the block was never seen");
	assert_eq!(s, Step::Dropped("reload"), "field {i}");
	let r = xt_bytes(&before, a);
	assert!(ram[r.clone()] == before[r], "x-table {a:#x} under the block touched");
	assert!(ram == but(&orig, &before, a), "the other x-tables are not the pristine tree");
	assert_eq!(rd32(&ram, RES), Some(TREE));
	assert!(ram[TABLE as usize..END as usize].iter().all(|&b| b == 0));
	assert_eq!(go(&mut ram, &field(None), &[]), Step::Idle);
}

/// Review 90 m2 on the other ways out (switched off = `restore`): ONE foreign word in ONE reached x-table leaves that x-table as it
/// is and unshifts every other one (all-or-nothing before build 91), for each reached x-table in turn.
#[test]
fn coll_ram_unhook_per_xtable() {
	let (orig, ram0, xt) = built();
	for &a in &xt {
		let mut ram = ram0.clone();
		junk_tail(&mut ram, a, 1);
		let before = ram.clone();
		let off = Field { active: false, ..field(None) };
		assert_eq!(go(&mut ram, &off, &[]), Step::Restored("off"));
		assert!(ram == but(&orig, &before, a), "x-table {a:#x}: the others are not the pristine tree");
	}
	// Directly: true only when no x-table was left.
	let mut ram = ram0.clone();
	let t = Table::read(&ram).unwrap();
	junk_tail(&mut ram, xt[0], 1);
	let before = ram.clone();
	assert!(!unhook(&mut ram, &t));
	let tree = END as usize..RES as usize;
	assert!(ram[tree.clone()] == but(&orig, &before, xt[0])[tree.clone()]);
	let mut ram = ram0;
	assert!(unhook(&mut ram, &t) && ram[tree.clone()] == orig[tree]);
}

/// Review 89 m2: every crater of the job dropped while a newer one waits = back to the original tree (unshifted), the table kept;
/// with a block over a shifted x-table the shift cannot be taken back: Dropped("reload"), the table gone, no word touched.
#[test]
fn coll_ram_kept_empty_with_a_refused_unhook() {
	let (orig, ram0, xt) = built();
	let job = |ram: &[u8]| {
		let mut t = Table::read(ram).unwrap();
		t.job = t.entries.clone();
		t.entries.push(Entry { at: [18.0, 18.0, Z], r: 1.2, full: 0.3, applied: 0.3, ..Entry::default() });
		t
	};
	let mut ram = ram0.clone();
	let mut t = job(&ram);
	assert_eq!(apply(&mut ram, &mut t, Outcome::default()), (Step::Failed("every crater dropped".into()), true));
	assert_eq!(rd32(&ram, RES), Some(TREE));
	assert!(ram[..TABLE as usize] == orig[..TABLE as usize] && ram[REGION as usize..] == orig[REGION as usize..]);
	let t = Table::read(&ram).unwrap();
	assert_eq!((t.used, t.built.len(), t.entries.len()), (0, 0, 1));
	let mut ram = ram0.clone();
	junk_tail(&mut ram, xt[0], 1);
	let before = ram.clone();
	let mut t = job(&ram);
	assert_eq!(apply(&mut ram, &mut t, Outcome::default()), (Step::Dropped("reload"), false));
	assert_eq!(rd32(&ram, RES), Some(TREE));
	// Review 90 m2: the x-table under the block untouched, every other one unshifted.
	assert!(ram == but(&orig, &before, xt[0]), "the tree is not pristine but for the block");
	assert!(ram[TABLE as usize..END as usize].iter().all(|&b| b == 0));
}

/// The x-tables a region at `ram` reaches and a build of `job` (from the pristine tree) does not: (the build, those x-tables).
fn gone_by(orig: &[u8], ram: &[u8], job: &[Entry]) -> (Outcome, Vec<u32>) {
	let n = crate::coll_job::tree_len(&orig[TREE as usize..]).unwrap();
	let out = build_list(&orig[TREE as usize..][..n], TREE, job.to_vec(), job.len(), pf);
	assert!(!out.kept.is_empty(), "{:?}", out.err);
	let was = hooked(ram, &Table::read(ram).unwrap());
	let now = rebase::foreign(&out.region, REGION, TREE - REGION).unwrap();
	(out, was.into_iter().filter(|a| now.binary_search(a).is_err()).collect())
}

/// Review 90 m1: `apply` unshifts the x-tables the old region reached and the new one does not only when every word of the old ones
/// is a shifted CELL of the tree: a 0xFF fill or large negative floats over one (words that read as "shifted" alone, which build 90's
/// `all_shifted` let through and then unshifted) = Dropped("reload"), that x-table untouched, the others unshifted.
#[test]
fn coll_ram_apply_refuses_a_fill_over_a_shifted_xtable() {
	let (orig, ram0, _) = built();
	let job = [Entry { at: [20.0, 20.0, Z], r: 1.2, full: 0.3, applied: 0.3, ..Entry::default() }];
	let (out, gone) = gone_by(&orig, &ram0, &job);
	assert!(!gone.is_empty(), "the second crater reaches every x-table the first one does");
	// The clean case: the crater moves, the RAM is the build at once from the pristine tree.
	let mut ram = ram0.clone();
	let mut t = Table::read(&ram).unwrap();
	(t.entries, t.job) = (job.to_vec(), job.to_vec());
	assert!(matches!(apply(&mut ram, &mut t, out.clone()), (Step::Rebuilt { dents: 1, .. }, true)));
	assert!(rebase::all_shifted(&ram, &hooked(&ram, &Table::read(&ram).unwrap()), TREE - REGION));
	assert!(ram[END as usize..RES as usize] != orig[END as usize..RES as usize] && rebase::of_tree(&ram, &gone, TREE - REGION, t.len, false));
	for fill in [0xffff_ffffu32, 0xc049_0fdb] {
		let mut ram = ram0.clone();
		let a = gone[gone.len() / 2];
		let r = xt_bytes(&ram, a);
		for c in ram[r.start + 4..r.end].chunks_exact_mut(4) {
			c.copy_from_slice(&fill.to_le_bytes());
		}
		assert!(rebase::all_shifted(&ram, &[a], TREE - REGION), "{fill:#x} reads as shifted");
		let before = ram.clone();
		let mut t = Table::read(&ram).unwrap();
		(t.entries, t.job) = (job.to_vec(), job.to_vec());
		assert_eq!(apply(&mut ram, &mut t, out.clone()), (Step::Dropped("reload"), false), "{fill:#x}");
		assert!(ram == but(&orig, &before, a), "{fill:#x}: the fill was touched or the others left shifted");
	}
}

/// Review 90 m1: the y-tables of the original tree changed under the same skeleton (the field's probe saw only the skeleton and a
/// slice) = another tree: `apply` restores without shifting or unshifting a word of it.
#[test]
fn coll_ram_apply_refuses_another_tree_with_the_same_skeleton() {
	let (orig, ram0, _) = built();
	let job = [Entry { at: [20.0, 20.0, Z], r: 1.2, full: 0.3, applied: 0.3, ..Entry::default() }];
	let (out, _) = gone_by(&orig, &ram0, &job);
	let mut ram = ram0.clone();
	let t0 = Table::read(&ram).unwrap();
	// The first live y entry of the last z row: another x-table address (the skeleton reads only the head and the y headers).
	let tr = TREE as usize;
	let r16 = |m: &[u8], o: usize| u16::from_le_bytes([m[o], m[o + 1]]) as usize;
	let zn = r16(&ram, tr + 2);
	let zo = tr + r16(&ram, tr + 4 + 2 * (zn - 1)) * 4;
	let e = (0..r16(&ram, zo + 2)).map(|i| zo + 4 + 4 * i).find(|&o| rd32(&ram, o as u32) != Some(0)).unwrap();
	ram[e] ^= 0x40;
	assert_eq!(rebase::skeleton(&ram[tr..]), Some(t0.skel));
	assert_ne!(tree_hash(&ram, TREE), Some(t0.hash));
	let before = ram.clone();
	let mut t = t0.clone();
	(t.entries, t.job) = (job.to_vec(), job.to_vec());
	assert_eq!(apply(&mut ram, &mut t, out), (Step::Restored("tree"), false));
	assert_eq!(rd32(&ram, RES), Some(TREE));
	assert!(ram[END as usize..RES as usize] == before[END as usize..RES as usize], "a word of the other tree was touched");
	assert!(ram[TABLE as usize..END as usize].iter().all(|&b| b == 0));
}

/// Review 90 m3: `tree_reads` answers exactly `tree_hash(..).is_some()` (the pack glue asks it every field of default play) on the
/// tree, on every cut of the RAM through its head and y-tables, at addresses past the RAM and on noise.
#[test]
fn coll_ram_tree_reads_is_tree_hash_some() {
	let ram = world();
	let n = crate::coll_job::tree_len(&ram[TREE as usize..]).unwrap();
	let same = |m: &[u8], a: u32| assert_eq!(tree_reads(m, a), tree_hash(m, a).is_some(), "at {a:#x} of {:#x}", m.len());
	same(&ram, TREE);
	assert!(tree_reads(&ram, TREE));
	for cut in 0..=n + 8 {
		same(&ram[..TREE as usize + cut], TREE);
	}
	for a in [ram.len() as u32 - 3, ram.len() as u32, ram.len() as u32 + 1, u32::MAX] {
		same(&ram, a);
	}
	// Noise of small u16 counts / offsets (odd bytes 0), so heads and y-tables read near the start and run past the end near the end.
	let mut noise = vec![0u8; 0x1000];
	let mut x = 0x2545_f491u32;
	for (i, b) in noise.iter_mut().enumerate() {
		x ^= x << 13;
		x ^= x >> 17;
		x ^= x << 5;
		*b = if i % 2 == 0 { x as u8 } else { 0 };
	}
	let (mut yes, mut no) = (0, 0);
	for a in 0..noise.len() as u32 + 2 {
		same(&noise, a);
		if tree_reads(&noise, a) {
			yes += 1;
		} else {
			no += 1;
		}
	}
	assert!(yes > 0 && no > 0, "noise reads {yes} / {no}");
}

/// Review 89 m3: an x-table a build reaches for the first time must hold the tree's pristine cells before it is shifted; a block
/// written over it while the build ran = Dropped("reload") at the due field, its words untouched, the res word the game's.
#[test]
fn coll_ram_fresh_xtable_overwritten_before_the_apply() {
	let orig = world();
	let mut sync = orig.clone();
	assert!(matches!(go(&mut sync, &field(None), &[dent(10.0, 10.0)]), Step::Rebuilt { .. }));
	let xt = hooked(&sync, &Table::read(&sync).unwrap());
	let late = Field { delay: 3, ..field(None) };
	let mut ram = orig.clone();
	let mut w = Worker::default();
	assert_eq!(step(&mut ram, &late, &mut vec![dent(10.0, 10.0)], pf, &mut w), Step::Queued(1));
	junk_tail(&mut ram, xt[xt.len() / 2], 1);
	let before = ram.clone();
	for i in 0..2 {
		assert_eq!(step(&mut ram, &late, &mut Vec::new(), pf, &mut w), Step::Kept, "field {i}");
	}
	assert_eq!(step(&mut ram, &late, &mut Vec::new(), pf, &mut w), Step::Dropped("reload"));
	assert_eq!(rd32(&ram, RES), Some(TREE));
	assert!(ram[END as usize..] == before[END as usize..], "the tree was touched");
	assert!(ram[TABLE as usize..END as usize].iter().all(|&b| b == 0));
}

/// Build 90 C (review 89 m1): the probe's phase is game RAM (the table's field count), so the same RAM stepped by two fresh workers
/// (a new process after a quick load) gives the same steps field by field, also when a block over a shifted x-table's tail is seen
/// only by a later slice of the probe.
#[test]
fn coll_ram_probe_phase_is_game_ram() {
	let (_, mut ram, xt) = built();
	for _ in 0..3 {
		assert_eq!(go(&mut ram, &field(None), &[]), Step::Kept);
	}
	junk_tail(&mut ram, xt[xt.len() - 1], 1);
	let run = |mut ram: Vec<u8>| {
		let mut w = Worker::default();
		let steps: Vec<Step> = (0..2 * rebase::SLICES).map(|_| step(&mut ram, &field(None), &mut Vec::new(), pf, &mut w)).collect();
		(steps, ram)
	};
	let (s1, r1) = run(ram.clone());
	let (s2, r2) = run(ram);
	assert_eq!(s1, s2);
	assert!(r1 == r2);
	assert!(s1.contains(&Step::Dropped("reload")), "{s1:?}");
}

/// Flat up-facing ground spread over the tree (`tree` = the tree bytes): up to `n` crater centres at least 8 m apart.
fn flat_spots(tree: &[u8], n: usize) -> Vec<[f32; 3]> {
	let mut cand = Vec::new();
	for (i, w) in cc::read_index(tree).unwrap() {
		let Ok(c) = cc::Cell::decode(&tree[(w >> 8) as usize..]) else { continue };
		for (t, _, _) in c.triangles(i) {
			let p = t.map(|v| [v[0] as f32 / 16.0, v[1] as f32 / 16.0, v[2] as f32 / 64.0]);
			let (a, b) = ([p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]], [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]]);
			let nrm = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
			let len = (nrm[0] * nrm[0] + nrm[1] * nrm[1] + nrm[2] * nrm[2]).sqrt();
			if len * 0.5 >= 3.0 && nrm[2] / len > 0.97 {
				cand.push([(p[0][0] + p[1][0] + p[2][0]) / 3.0, (p[0][1] + p[1][1] + p[2][1]) / 3.0, (p[0][2] + p[1][2] + p[2][2]) / 3.0]);
			}
		}
	}
	let mut out: Vec<[f32; 3]> = Vec::new();
	let step = (cand.len() / (4 * n)).max(1);
	for c in cand.iter().step_by(step).chain(cand.iter()) {
		if out.len() >= n {
			break;
		}
		let Some(c) = landing(tree, *c) else { continue };
		if out.iter().all(|o| (o[0] - c[0]).hypot(o[1] - c[1]) > 8.0) {
			out.push(c);
		}
	}
	out
}

/// Where a blast over the flat triangle's centre `c` digs (build 89 C stage 4), the way the game's craters land: on the HIGHEST
/// up-facing surface of the column (the engine takes the ground under the blast), not on a face lying under another one (Barlow
/// chunk 1 and R&C1 level 6 had a second up-facing face 0.35 m / 0.06 m over the centroid: the probe found that one). None where
/// the strict bowl check is not defined: a face the dent does not cut (another surface byte, or steeper than nz 0.5: the dent cuts
/// only the hole's up-facing ground) inside the bowl's depth under the spot (R&C2 level 2 chunk 1: a nz 0.38 slope of kind 31
/// 0.018 m under kind-1 ground; digging there stops on that slope by design), or any face the probe meets in the 0.2 m above.
fn landing(tree: &[u8], c: [f32; 3]) -> Option<[f32; 3]> {
	let top = *column(tree, 0, c).iter().filter(|f| f.2 > 0.5).max_by(|a, b| a.0.total_cmp(&b.0))?;
	let spot = [c[0], c[1], top.0];
	// Up-facing faces only: the probe (and the game's floor test) ignores the others.
	let uncut = column(tree, 0, spot).iter().any(|f| f.2 > 0.0 && f.0 >= top.0 - 0.5 && f.0 <= top.0 + 0.2 && (f.1 != top.1 || f.2 <= 0.5));
	(!uncut).then_some(spot)
}

/// Capacity on the real sand levels (prints `CAP` lines; needs the discs, skipped without them): 16 big craters (R 1.6, D 0.4)
/// queued at once on flat ground; the rebuild drops the newest until the region holds them.
#[test]
fn coll_ram_capacity_on_sand_levels() {
	use crate::coll_cells::tests::{core_coll, rc1_level, rc2_iso};
	let mut blocks: Vec<(String, Vec<u8>)> = Vec::new();
	if let Some(mut disc) = std::env::var("ORACLE_ISO").ok().and_then(|p| crate::iso::Disc::open(std::path::Path::new(&p)).ok()) {
		for (id, name) in [(0, "veldin"), (18, "veldin2"), (2, "aridia"), (11, "pokitaru")] {
			blocks.push((format!("rc1 {name}"), core_coll(&rc1_level(&mut disc, id)).unwrap().to_vec()));
		}
	}
	if let Some(iso) = rc2_iso() {
		for (id, name) in [(4, "barlow"), (8, "tabora")] {
			let (l, _, colls) = crate::rc2::level::load_level_chunk_parts(&iso, id).unwrap();
			if let Some(b) = core_coll(&l) {
				blocks.push((format!("rc2 {name} core"), b.to_vec()));
			}
			for (k, b) in colls.iter().enumerate().filter(|(k, b)| *k > 0 && b.len() >= 4) {
				blocks.push((format!("rc2 {name} chunk {k}"), b.clone()));
			}
		}
	}
	for (name, block) in &blocks {
		let tree = &block[crate::bytes::u32_at(block, 0).unwrap() as usize..];
		let ix = cc::write_index(&cc::read_index(tree).unwrap()).unwrap().len();
		// Build 89: the tree well above the region (the rebase needs cells below `orig - REGION`; real trees lie at 9..12 MB).
		const AT: u32 = 0x80_0000;
		let mut ram = vec![0u8; AT as usize + tree.len() + 0x100];
		ram[AT as usize..][..tree.len()].copy_from_slice(tree);
		let res = AT + tree.len() as u32 + 0x10;
		wr32(&mut ram, res, AT);
		let spots = flat_spots(tree, 16);
		let mut q: Vec<Dent> = spots.iter().map(|&at| Dent { at, r: 1.6, d: 0.4 }).collect();
		let f = Field { active: true, key: 1, res, hero: None, fields_per_s: 50.0, settle_s: 120.0, delay: 0 };
		let t0 = std::time::Instant::now();
		let s = step(&mut ram, &f, &mut q, pf, &mut Worker::default());
		let ms = t0.elapsed().as_secs_f64() * 1e3;
		// One more build of the craters held (the settle path's cost, now on the worker thread).
		let t1 = std::time::Instant::now();
		let t = Table::read(&ram).unwrap_or_default();
		let s2 = match Worker::default().copy(&ram, AT, t.hash, live_delta(&t)) {
			Some(tree) if !t.built.is_empty() => format!("{} kept", build_list(&tree, AT, t.built.clone(), 0, pf).kept.len()),
			_ => "none".into(),
		};
		let ms2 = t1.elapsed().as_secs_f64() * 1e3;
		eprintln!("CAP {name}: index {ix} B, region used {} B of {}, {} flat spots, {s:?} in {ms:.1} ms, again {s2} in {ms2:.1} ms", t.used, END - REGION, spots.len());
	}
}

/// The worker path: a build applied exactly `delay` fields later, the RAM identical to a build on this thread, also when the worker
/// result is lost (a savestate loaded while the job was due: a fresh worker every field).
#[test]
fn coll_ram_worker_applies_at_the_fixed_field() {
	let orig = world();
	let mut sync = orig.clone();
	assert!(matches!(go(&mut sync, &field(None), &[dent(10.0, 10.0)]), Step::Rebuilt { .. }));
	let late = Field { delay: 3, ..field(None) };
	for fresh in [false, true] {
		let mut ram = orig.clone();
		let mut w = Worker::default();
		let mut q = vec![dent(10.0, 10.0)];
		assert_eq!(step(&mut ram, &late, &mut q, pf, &mut w), Step::Queued(1));
		assert_eq!(rd32(&ram, RES), Some(TREE));
		let saved = ram.clone();
		for i in 0..3 {
			if fresh {
				w = Worker::default();
			}
			let s = step(&mut ram, &late, &mut q, pf, &mut w);
			if i < 2 {
				assert_eq!((s, rd32(&ram, RES)), (Step::Kept, Some(TREE)), "field {i}");
			} else {
				assert!(matches!(s, Step::Rebuilt { dents: 1, .. }), "{s:?}");
			}
		}
		assert_eq!(rd32(&ram, RES), Some(REGION));
		assert!(ram[REGION as usize..END as usize] == sync[REGION as usize..END as usize], "fresh {fresh}");
		assert_eq!(Table::read(&ram).unwrap().built, Table::read(&sync).unwrap().built);
		assert_eq!(dents(&ram).len(), 1);
		// The savestate taken while the build was due brings it back at the same field.
		let mut ram2 = saved;
		for _ in 0..3 {
			step(&mut ram2, &late, &mut Vec::new(), pf, &mut Worker::default());
		}
		assert!(ram2 == ram);
	}
}

/// Far from the hero a crater settles in 6 cm steps (fewer builds), near it in 2 cm steps.
#[test]
fn coll_ram_far_craters_settle_in_bigger_steps() {
	let count = |hero: [f32; 3]| {
		let mut ram = world();
		let f = Field { hero: Some(hero), settle_s: 30.0, ..field(None) };
		go(&mut ram, &f, &[dent(10.0, 10.0)]);
		(0..200).filter(|_| matches!(go(&mut ram, &f, &[]), Step::Rebuilt { .. } | Step::Restored(_))).count()
	};
	assert_eq!(count([20.0, 20.0, Z]), 15);
	assert_eq!(count([60.0, 60.0, Z]), 5);
}

/// The RAM addresses to test each R&C2 level's trees at (its core tree and its chunks, which stream over the core's place; review 89
/// n1): column blob_ram of `rac2\collision_offsets.tsv` (PAL; the res word's value in the bank states); a level no bank state
/// reaches (13..21, 23) at core_offset + the lowest and the highest core_base_word of the levels that have one (0x80c000 /
/// 0x8d0000; blob_ram = core_offset + core_base_word on every level that has both). Empty without the file.
fn rc2_tree_at() -> std::collections::HashMap<usize, Vec<u32>> {
	let mut out = std::collections::HashMap::new();
	let Ok(s) = std::fs::read_to_string("dev-only/rac2/collision_offsets.tsv") else { return out };
	let mut lines = s.lines();
	let head: Vec<&str> = lines.next().unwrap_or("").split('\t').collect();
	let col = |n: &str| head.iter().position(|h| *h == n);
	let (Some(lc), Some(oc), Some(wc), Some(bc)) = (col("level"), col("core_offset"), col("core_base_word"), col("blob_ram")) else { return out };
	let rows: Vec<Vec<&str>> = lines.map(|l| l.split('\t').collect()).collect();
	let hex = |c: &Vec<&str>, i: usize| c.get(i).and_then(|v| u32::from_str_radix(v.trim().trim_start_matches("0x"), 16).ok());
	let bases: Vec<u32> = rows.iter().filter_map(|c| hex(c, wc)).collect();
	let (Some(&lo), Some(&hi)) = (bases.iter().min(), bases.iter().max()) else { return out };
	for c in &rows {
		let Some(id) = c.get(lc).and_then(|v| v.parse::<usize>().ok()) else { continue };
		let (off, base, blob) = (hex(c, oc), hex(c, wc), hex(c, bc));
		if let (Some(o), Some(b), Some(at)) = (off, base, blob) {
			assert_eq!(o + b, at, "level {id}: blob_ram is not core_offset + core_base_word");
		}
		match (blob, off) {
			(Some(at), _) => out.insert(id, vec![at]),
			(None, Some(o)) => out.insert(id, vec![o + lo, o + hi]),
			_ => None,
		};
	}
	out
}

/// Every face through the tree at `tree` (`ram[0]` = address 0) over the spot's (x, y) in its column, 1.5 m below to 1 m above:
/// (plane z, surface byte, normal z (signed, + = up-facing), cell z) per face, highest first (`landing`, the bowl diagnostic).
fn column(ram: &[u8], tree: u32, spot: [f32; 3]) -> Vec<(f32, u8, f32, i32)> {
	let (x, y) = (spot[0] as f64 * 16.0, spot[1] as f64 * 16.0);
	let t = &ram[tree as usize..];
	let lo = cc::cell_of([x.floor() as i64, y.floor() as i64, ((spot[2] - 1.5) as f64 * 64.0).floor() as i64]);
	let hi = cc::cell_of([x.floor() as i64, y.floor() as i64, ((spot[2] + 1.0) as f64 * 64.0).floor() as i64]);
	let mut out = Vec::new();
	for k in lo[2]..=hi[2] {
		let i = [lo[0], lo[1], k];
		let w = cc::lookup(t, i);
		let Some(Ok(c)) = (w >> 8 != 0).then(|| cc::Cell::decode(&t[(w >> 8) as usize..])) else { continue };
		for (tri, kind, _) in c.triangles(i) {
			let p = tri.map(|v| v.map(|c| c as f64));
			let (a, b) = ([p[1][0] - p[0][0], p[1][1] - p[0][1], (p[1][2] - p[0][2]) / 4.0], [p[2][0] - p[0][0], p[2][1] - p[0][1], (p[2][2] - p[0][2]) / 4.0]);
			let n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
			let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
			if n[2].abs() < 1e-9 {
				continue;
			}
			// Inside test (either winding) and the plane height at (x, y).
			let s = |u: [f64; 3], v: [f64; 3]| (v[0] - u[0]) * (y - u[1]) - (v[1] - u[1]) * (x - u[0]);
			let (s0, s1, s2) = (s(p[0], p[1]), s(p[1], p[2]), s(p[2], p[0]));
			if !((s0 >= 0.0 && s1 >= 0.0 && s2 >= 0.0) || (s0 <= 0.0 && s1 <= 0.0 && s2 <= 0.0)) {
				continue;
			}
			let z = p[0][2] / 64.0 - (n[0] * (x - p[0][0]) + n[1] * (y - p[0][1])) / n[2] / 16.0;
			if z >= spot[2] as f64 - 1.5 && z <= spot[2] as f64 + 1.0 {
				out.push((z as f32, kind, (n[2] / len) as f32, k));
			}
		}
	}
	out.sort_by(|a, b| b.0.total_cmp(&a.0));
	out
}

/// One tree through the whole RAM path at address `at` (build 89 C): a crater on a flat spot, built and applied (region + shift),
/// every cell not rebuilt answers through `REGION` as through the original tree, the bowl is under the crater, a second field
/// keeps it (the per-field reload probe), switching off gives the RAM back byte for byte. Err = what failed; Ok = the table row.
fn rebase_one(name: &str, tree: &[u8], at: u32) -> Result<String, String> {
	let n = crate::coll_job::tree_len(tree).ok_or("tree_len")?;
	let mut ram = vec![0u8; (at as usize + n + 0x100).max(0x200_0000)];
	ram[at as usize..][..n].copy_from_slice(&tree[..n]);
	wr32(&mut ram, RES, at);
	let before = ram.clone();
	let delta = at - REGION;
	let idx = cc::read_index(&ram[at as usize..]).map_err(|e| format!("index: {e}"))?;
	let max_off = idx.values().map(|w| w >> 8).max().unwrap_or(0);
	if rebase::sane(&ram[at as usize..], 1 << 24, 1 << 22).is_none() {
		return Err("not sane".into());
	}
	if !rebase::fits(max_off, delta) {
		return Ok(format!("{name:<20} at {at:#08x}: cells up to {max_off:#x} do not fit the shift {delta:#x} (refused by the builder)"));
	}
	let Some(&spot) = flat_spots(&ram[at as usize..][..n], 1).first() else { return Ok(format!("{name:<20} at {at:#08x}: no flat spot")) };
	// The pack glue's field in default play (no crater yet, review 90 m3), before and after build 91; the RAM stays the game's.
	let glue = glue_idle(&mut ram)?;
	if ram != before {
		return Err("the idle glue wrote RAM".into());
	}
	let f = Field { active: true, key: 1, res: RES, hero: None, fields_per_s: 50.0, settle_s: 120.0, delay: 0 };
	let t0 = std::time::Instant::now();
	let s = step(&mut ram, &f, &mut vec![Dent { at: spot, r: 1.6, d: 0.4 }], pf, &mut Worker::default());
	let ms = t0.elapsed().as_secs_f64() * 1e3;
	if !matches!(s, Step::Rebuilt { dents: 1, .. }) {
		return Err(format!("at {spot:?}: {s:?}"));
	}
	let t = Table::read(&ram).ok_or("no table")?;
	let us = |t: std::time::Instant| t.elapsed().as_secs_f64() * 1e6;
	let t0 = std::time::Instant::now();
	let xt = rebase::foreign(&ram[REGION as usize..][..t.used as usize], REGION, delta).ok_or("foreign")?;
	let walk_us = us(t0);
	let t0 = std::time::Instant::now();
	let hashed = tree_hash(&ram, at).is_some();
	let hash_us = us(t0);
	let t0 = std::time::Instant::now();
	let reads = tree_reads(&ram, at);
	let reads_us = us(t0);
	if !(hashed && reads) {
		return Err(format!("tree_hash reads {hashed}, tree_reads {reads}"));
	}
	let words: usize = xt.iter().map(|&a| u16::from_le_bytes([ram[a as usize + 2], ram[a as usize + 3]]) as usize).sum();
	let t1 = std::time::Instant::now();
	let all = rebase::all_shifted(&ram, &xt, delta);
	let probe_us = us(t1);
	if !all {
		return Err("not all shifted after the apply".into());
	}
	// The probe's slices: each reaches some x-tables (when the tree reaches any), all shifted, together exactly `foreign`'s (every word
	// is probed within `SLICES` fields).
	let (mut slice_us, mut union) = (0f64, Vec::new());
	for k in 0..rebase::SLICES {
		let t1 = std::time::Instant::now();
		let part = rebase::foreign_slice(&ram[REGION as usize..][..t.used as usize], REGION, delta, k).ok_or("foreign_slice")?;
		let ok = rebase::all_shifted(&ram, &part, delta);
		slice_us = slice_us.max(us(t1));
		if !ok || (part.is_empty() && !xt.is_empty()) {
			return Err(format!("slice {k}: {} x-tables, shifted {ok}", part.len()));
		}
		union.extend(part);
	}
	union.sort_unstable();
	union.dedup();
	if union != xt {
		return Err(format!("the slices reach {} x-tables, foreign {}", union.len(), xt.len()));
	}
	// The per-field parts of `check` alone (build 90 C, m4): the whole-reload probe and the skeleton + one y slice.
	let t1 = std::time::Instant::now();
	let firsts = rebase::firsts_shifted(&ram[REGION as usize..][..t.used as usize], REGION, &ram, delta);
	let firsts_us = us(t1);
	let t1 = std::time::Instant::now();
	let skel_ok = rebase::skeleton(&ram[at as usize..]) == Some(t.skel) && rebase::y_slice(&ram[at as usize..], 3) == Some(t.yh[3]);
	let skel_us = us(t1);
	if !firsts || !skel_ok {
		return Err(format!("probe after the apply: firsts {firsts}, skeleton {skel_ok}"));
	}
	// One field per slice (the probe's phase rotates): the worst and the mean whole-field cost.
	let (mut field_us, mut field_sum) = (0f64, 0f64);
	for _ in 0..rebase::SLICES {
		let t2 = std::time::Instant::now();
		let s2 = step(&mut ram, &f, &mut Vec::new(), pf, &mut Worker::default());
		field_us = field_us.max(us(t2));
		field_sum += us(t2);
		if s2 != Step::Kept {
			return Err(format!("second field: {s2:?}"));
		}
	}
	let field_mean = field_sum / rebase::SLICES as f64;
	let view = &ram[REGION as usize..];
	let (mut same, mut rebuilt, mut removed) = (0, 0, 0);
	for (i, w) in &idx {
		let nw = cc::lookup(view, *i);
		if nw >> 8 == 0 {
			let c = cc::centre(*i);
			let gap = (c[0] as f32 / 16.0 - spot[0]).abs().max((c[1] as f32 / 16.0 - spot[1]).abs());
			if gap > 1.6 * cd::RIM_OUT + 8.0 {
				return Err(format!("cell {i:?} lost {gap:.1} m from the crater"));
			}
			removed += 1;
		} else if nw >> 8 < t.used {
			rebuilt += 1;
		} else if (REGION + (nw >> 8), nw & 0xff) != (at + (w >> 8), w & 0xff) {
			return Err(format!("cell {i:?}: {nw:#x} through the region, {w:#x} in the tree"));
		} else {
			same += 1;
		}
	}
	let bowl = cd::probe_down(&ram, 0, REGION, spot[0], spot[1], spot[2] + 0.2, spot[2] - 1.0).map(|p| p.0);
	if !bowl.is_some_and(|z| (z - (spot[2] - 0.4)).abs() <= 0.06 + 1.0 / 64.0) {
		let kind = t.built.first().map(|e| e.kind);
		return Err(format!(
			"bowl at {spot:?}: {bowl:?}, hole kind {kind:?}\n  before {:?}\n  after  {:?}",
			column(&before, at, spot),
			column(&ram, REGION, spot)
		));
	}
	let off = Field { active: false, ..f };
	let s3 = step(&mut ram, &off, &mut Vec::new(), pf, &mut Worker::default());
	if s3 != Step::Restored("off") || ram != before {
		return Err(format!("switch off: {s3:?}, RAM back {}", ram == before));
	}
	Ok(format!(
		"{name:<20} at {at:#08x}: {} cells ({same} same, {rebuilt} rebuilt, {removed} gone), region {} B, {} x-tables / {words} words shifted, all_shifted {probe_us:.0} us, slice max {slice_us:.0} us, firsts {firsts_us:.0} us, skeleton + y slice {skel_us:.1} us, y walk {walk_us:.0} us, tree_hash {hash_us:.0} us, tree_reads {reads_us:.1} us, field max {field_us:.0} mean {field_mean:.0} us, build {ms:.1} ms, GLUE idle field (res check + driver) tree_hash mean {:.1} max {:.0} us -> tree_reads mean {:.2} max {:.1} us",
		idx.len(),
		t.used,
		xt.len(),
		glue[0][0],
		glue[0][1],
		glue[1][0],
		glue[1][1]
	))
}

/// The pack glue's field in default play (review 90 m3): the res finder's "a tree is in the res word" (build 90: a whole `tree_hash`;
/// build 91: `tree_reads`) and `coll_drive::Driver::field` (no crater: Idle), as `rac2\crater_coll.rs field` runs it without the
/// code scan cache. `GLUE_FIELDS` fields each, alternating, after a warm-up: [[mean, max] build 90, [mean, max] build 91] in us.
fn glue_idle(ram: &mut [u8]) -> Result<[[f64; 2]; 2], String> {
	use crate::coll_drive::{Driver, Facts};
	const GLUE_FIELDS: usize = 64;
	const WARM: usize = 4;
	let mut d = Driver::default();
	let mut acc = [[0f64; 2]; 2];
	for i in 0..2 * (GLUE_FIELDS + WARM) {
		let new = i % 2 == 1;
		let t0 = std::time::Instant::now();
		let tree = rd32(ram, RES).unwrap_or(0);
		let found = tree == REGION || if new { tree_reads(ram, tree) } else { tree_hash(ram, tree).is_some() };
		let k = Facts { active: true, key: 1, res: found.then_some(RES), hero: None, fields_per_s: 50.0, settle_s: 120.0 };
		let out = d.field(ram, &k, Vec::new(), pf);
		let us = t0.elapsed().as_secs_f64() * 1e6;
		if !found || out.step != Some(Step::Idle) {
			return Err(format!("idle glue field {i}: found {found}, {:?}", out.step));
		}
		if i >= 2 * WARM {
			let a = &mut acc[new as usize];
			(a[0], a[1]) = (a[0] + us / GLUE_FIELDS as f64, a[1].max(us));
		}
	}
	Ok(acc)
}

/// (build 89 C step 4) Every collision tree of both games (the discs; skipped without them) through `rebase_one` at its RAM address
/// (R&C2 cores and their chunks: `rc2_tree_at`, review 89 n1; R&C1 Veldin / Aridia / Kerwan / Pokitaru: the res words of the fg1
/// states; the rest 0xA0_0000, a mid address). Prints one row per tree (`--nocapture`); fails on any tree that breaks.
#[test]
fn coll_ram_rebase_every_tree() {
	use crate::coll_cells::tests::{core_coll, rc1_level, rc2_iso};
	const MID: u32 = 0xA0_0000;
	let mut trees: Vec<(String, Vec<u8>, u32)> = Vec::new();
	let tree_of = |b: &[u8]| b[crate::bytes::u32_at(b, 0).unwrap() as usize..].to_vec();
	if let Some(iso) = rc2_iso() {
		let at = rc2_tree_at();
		for id in 0..27 {
			let Ok((l, _, colls)) = crate::rc2::level::load_level_chunk_parts(&iso, id) else { continue };
			for &a in at.get(&id).map(|v| v.as_slice()).unwrap_or(&[MID]) {
				if let Some(b) = core_coll(&l) {
					trees.push((format!("rc2 {id} core"), tree_of(b), a));
				}
				for (k, b) in colls.iter().enumerate().filter(|(k, b)| *k > 0 && b.len() >= 4) {
					trees.push((format!("rc2 {id} chunk {k}"), tree_of(b), a));
				}
			}
		}
	}
	if let Some(mut disc) = std::env::var("ORACLE_ISO").ok().and_then(|p| crate::iso::Disc::open(std::path::Path::new(&p)).ok()) {
		for id in 0..19 {
			let Ok(l) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| rc1_level(&mut disc, id))) else { continue };
			let at = match id {
				0 => 0x90_6800,
				2 => 0x97_59c0,
				3 => 0xa7_1580,
				11 => 0xb3_2100,
				_ => MID,
			};
			if let Some(b) = core_coll(&l) {
				trees.push((format!("rc1 {id}"), tree_of(b), at));
			}
		}
	}
	let (mut bad, mut unfit) = (Vec::new(), 0);
	for (name, tree, at) in &trees {
		match rebase_one(name, tree, *at) {
			Ok(row) => {
				unfit += row.contains("do not fit") as usize;
				eprintln!("REBASE {row}");
			}
			Err(e) => {
				eprintln!("REBASE {name:<20} at {at:#08x}: FAILED {e}");
				bad.push(format!("{name}: {e}"));
			}
		}
	}
	eprintln!("REBASE {} trees, {} failed, {unfit} do not fit their place (craters refused there)", trees.len(), bad.len());
	assert!(bad.is_empty(), "{bad:#?}");
	// Review 90 n3: every tree fits its place (build 90: 70 trees, 0 do not fit); a regression fails here, not only in the print.
	assert_eq!(unfit, 0, "trees that do not fit their place: craters would be refused there");
}
