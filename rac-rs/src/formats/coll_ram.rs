//! [PC] Crater collision, the RAM side (build 88 D4; design `b88\handoff_D4.md` "STAGE D4b" item 3 and "STAGE D4c" item 4; the
//! worker of D4e): a small table at `TABLE` (0xC0000) and the rebuilt tree at `REGION` (0xC1000..0x100000: EE RAM below the game's
//! 1 MB start that no code of the tree uses; the R&C1 pcext window ends at 0xC0000). Per field the pack calls `step`: it checks that
//! the table still belongs to the level's tree (level key, the res address, the hash of the ORIGINAL tree's head and y-tables),
//! takes new craters, ages them (full depth for `HOLD_S`, then settled in `STEP_M` steps over the settle time, a step only while
//! the hero is outside the crater's reach square; far from the hero in `FAR_STEP_M` steps), and on any change builds the new tree
//! from the original tree with `coll_dent::build` on a worker thread (`coll_job`). Build 89 (`coll_rebase.rs`): the region holds
//! the head, the y-tables, the changed rows' x-tables and the rebuilt cells; the other rows point at the ORIGINAL x-tables, whose
//! live words are shifted in place while the region is in use (the worker's copy unshifts them; a reload by the game drops the
//! table without touching them; every way out of the table unshifts them first). The result is applied exactly
//! `Field::delay` fields later (the game thread waits only when the worker is late), so the RAM does not depend on timing. The
//! table holds three lists: the craters wanted, the job in flight and the craters built (what the hero stands on: `dents`). No
//! crater left (or switched off, or another level / tree) = the res word and the region are put back byte for byte. The table is
//! game RAM, so savestates (F5 / F9) carry it, a due job included. Game-neutral: the packs give the res address, the level key,
//! the hero position and the profile (the engine's `ground_crater::dz`).

#[path = "coll_rebase.rs"]
pub mod rebase;

use crate::coll_cells as cc;
use crate::coll_dent::{self as cd, DentErr};
pub use crate::coll_job::{Outcome, Profile, Worker};
use crate::coll_job::{build_guarded, token};

/// The table (magic, version, level key, res address, original tree, new tree, head hash, used bytes, count, serial, due, built
/// count, job count, new in the job; the wanted, built and job lists).
pub const TABLE: u32 = 0xC_0000;
/// Where the rebuilt tree goes (head, y-tables, changed rows' x-tables, then the pool of rebuilt cells) and the end of the free block.
pub const REGION: u32 = 0xC_1000;
pub const END: u32 = 0x10_0000;
pub const MAGIC: [u8; 4] = *b"CRCL";
/// 4 = build 90 (the in-place rebase of build 89 + the per-field probe words: field count, tree length, skeleton and y slice hashes).
pub const VERSION: u32 = 4;
/// The build 88 table (a full copy of the index at `REGION`, nothing shifted; savestates of that build): put back once (`old`).
const VERSION_FULL_COPY: u32 = 2;
/// The build 89 table (shifted words, no probe words): put back once (`old`, the build 89 unhook rule).
const VERSION_REBASE_89: u32 = 3;
/// Craters held at once (a 17th flattens the oldest).
pub const MAX: usize = 16;
/// Seconds a crater keeps its full depth before it settles.
pub const HOLD_S: f32 = 60.0;
/// The settling step of the collision (metres): the tree is rebuilt once per step, not every field.
pub const STEP_M: f32 = 0.02;
/// Craters farther than `NEAR_M` (x / y) from the hero settle in `FAR_STEP_M` steps (a 6 cm step there is not seen); a step due
/// anywhere takes every other crater's step along (one build).
pub const NEAR_M: f32 = 24.0;
pub const FAR_STEP_M: f32 = 0.06;
/// Fields between a change and its new tree in RAM (the packs' `Field::delay`).
pub const DELAY: u32 = 4;
const ENTRIES: u32 = 0x40;
const BUILT: u32 = 0x280;
const JOB: u32 = 0x500;
const ENTRY: u32 = 0x20;
/// The probe words (after the three lists, 0x500 + 16 * 0x20 = 0x700): tree length, skeleton hash, the y slice hashes.
const PROBE: u32 = 0x700;

/// A crater as the profile sees it: centre on the original ground, bowl radius, depth now applied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dent {
	pub at: [f32; 3],
	pub r: f32,
	pub d: f32,
}

/// One table entry (0x20 bytes: x y z r full f32, age u32 in fields, applied depth f32, ground surface byte u32).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Entry {
	pub at: [f32; 3],
	pub r: f32,
	pub full: f32,
	pub age: u32,
	pub applied: f32,
	pub kind: u32,
}

/// The table at `TABLE`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
	pub key: u32,
	pub res: u32,
	pub orig: u32,
	pub t_new: u32,
	pub hash: u64,
	pub used: u32,
	pub serial: u32,
	/// Fields left until the job in flight is applied (0 = none in flight).
	pub due: u32,
	/// How many craters at the end of `job` are new since `built`.
	pub job_new: u32,
	/// The craters wanted (aged every field).
	pub entries: Vec<Entry>,
	/// The craters of the tree at `REGION` (what the hero stands on).
	pub built: Vec<Entry>,
	/// The craters of the job in flight.
	pub job: Vec<Entry>,
	/// Fields probed (the phase of the sliced probes: game RAM, review 89 m1).
	pub tick: u32,
	/// The original tree's length (the end of its last table or cell; `rebase::sane`), for `rebase::of_tree`.
	pub len: u32,
	/// `rebase::skeleton` of the original tree (checked every field).
	pub skel: u64,
	/// `rebase::y_slice` of the original tree per slice (one checked per field).
	pub yh: [u64; rebase::SLICES],
}

/// What the pack knows this field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
	/// The crater-collision switch (`ground_tune::crater_coll_active()` and a res address found).
	pub active: bool,
	/// The level key (R&C1: the lookup entry address mixed with `Machine::level`; R&C2: the level word).
	pub key: u32,
	/// The address of the word that holds the tree address (the game's "res").
	pub res: u32,
	/// The hero's world position (None = unknown: settling is never held back).
	pub hero: Option<[f32; 3]>,
	pub fields_per_s: f32,
	pub settle_s: f32,
	/// Fields from a change to its tree in RAM (0 = built at once on this thread; the packs pass `DELAY`).
	pub delay: u32,
}

/// What `step` did (for the pack's log: log everything but `Idle` / `Kept`).
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
	/// No table and nothing queued: no RAM touched.
	Idle,
	/// The table aged; the tree is unchanged.
	Kept,
	/// A build of this many craters went to the worker (applied `delay` fields later).
	Queued(usize),
	/// The game had written its own tree back into the res word: ours again.
	Rewired,
	/// The tree was rebuilt: craters held, cells rebuilt, bytes used, craters dropped (no ground under them, or no room).
	Rebuilt { dents: usize, cells: usize, bytes: usize, dropped: usize },
	/// The res word and the region were put back (why: "empty", "off", "level", "tree").
	Restored(&'static str),
	/// The res word holds another tree than ours or the original: the table was cleared, the res word left as the game set it.
	Dropped(&'static str),
	/// New craters were not applied (why: "region in use", "no tree", "no ground"); they stay pictures only.
	Refused(&'static str),
	/// The builder failed on every crater (its error); nothing applied.
	Failed(String),
}

fn rd32(ram: &[u8], a: u32) -> Option<u32> {
	let a = a as usize;
	Some(u32::from_le_bytes(ram.get(a..a.checked_add(4)?)?.try_into().ok()?))
}

fn rd64(ram: &[u8], a: u32) -> Option<u64> {
	Some(rd32(ram, a)? as u64 | (rd32(ram, a + 4)? as u64) << 32)
}

fn wr32(ram: &mut [u8], a: u32, v: u32) {
	let a = a as usize;
	if let Some(s) = ram.get_mut(a..a + 4) {
		s.copy_from_slice(&v.to_le_bytes());
	}
}

fn zero(ram: &mut [u8], from: u32, to: u32) {
	if let Some(s) = ram.get_mut(from as usize..to as usize) {
		s.fill(0);
	}
}

/// The head + y-table hash of the tree at `tree` (None when it does not read).
pub fn tree_hash(ram: &[u8], tree: u32) -> Option<u64> {
	cc::head_hash(ram.get(tree as usize..)?)
}

/// Exactly `tree_hash(ram, tree).is_some()` (the head and every y-table inside the RAM) without the copy and the hash: the packs'
/// res finders ask it every field of default play (review 90 m3: the full hash cost 14..58 us there).
pub fn tree_reads(ram: &[u8], tree: u32) -> bool {
	let Some(mem) = ram.get(tree as usize..) else { return false };
	let r16 = |o: usize| mem.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize);
	let Some(zn) = r16(2) else { return false };
	if 4 + 2 * zn > mem.len() {
		return false;
	}
	(0..zn).all(|zi| {
		// Inside the head (checked above).
		let zo = r16(4 + 2 * zi).unwrap_or(0) * 4;
		zo == 0 || r16(zo + 2).is_some_and(|yn| zo + 4 + 4 * yn <= mem.len())
	})
}

fn read_list(ram: &[u8], at: u32, n: u32) -> Vec<Entry> {
	let f = |a: u32| f32::from_bits(rd32(ram, a).unwrap_or(0));
	(0..n.min(MAX as u32))
		.map(|i| {
			let e = TABLE + at + ENTRY * i;
			Entry { at: [f(e), f(e + 4), f(e + 8)], r: f(e + 0xc), full: f(e + 0x10), age: rd32(ram, e + 0x14).unwrap_or(0), applied: f(e + 0x18), kind: rd32(ram, e + 0x1c).unwrap_or(0) }
		})
		.collect()
}

fn write_list(ram: &mut [u8], at: u32, list: &[Entry]) {
	for (i, e) in list.iter().take(MAX).enumerate() {
		let a = TABLE + at + ENTRY * i as u32;
		let w = [e.at[0].to_bits(), e.at[1].to_bits(), e.at[2].to_bits(), e.r.to_bits(), e.full.to_bits(), e.age, e.applied.to_bits(), e.kind];
		for (j, v) in w.into_iter().enumerate() {
			wr32(ram, a + 4 * j as u32, v);
		}
	}
}

impl Table {
	pub fn read(ram: &[u8]) -> Option<Table> {
		Self::read_v(ram, VERSION)
	}

	/// `orig - REGION`: what the live words of the original x-tables the region reaches are shifted by.
	pub fn delta(&self) -> u32 {
		self.orig.wrapping_sub(REGION)
	}

	fn read_v(ram: &[u8], version: u32) -> Option<Table> {
		let t = TABLE;
		if ram.get(t as usize..t as usize + 4)? != MAGIC || rd32(ram, t + 4)? != version {
			return None;
		}
		Some(Table {
			key: rd32(ram, t + 8)?,
			res: rd32(ram, t + 0xc)?,
			orig: rd32(ram, t + 0x10)?,
			t_new: rd32(ram, t + 0x14)?,
			hash: rd32(ram, t + 0x18)? as u64 | (rd32(ram, t + 0x1c)? as u64) << 32,
			used: rd32(ram, t + 0x20)?,
			serial: rd32(ram, t + 0x28)?,
			due: rd32(ram, t + 0x2c)?,
			job_new: rd32(ram, t + 0x38)?,
			entries: read_list(ram, ENTRIES, rd32(ram, t + 0x24)?),
			built: read_list(ram, BUILT, rd32(ram, t + 0x30)?),
			job: read_list(ram, JOB, rd32(ram, t + 0x34)?),
			tick: rd32(ram, t + 0x3c)?,
			len: rd32(ram, t + PROBE)?,
			skel: rd64(ram, t + PROBE + 8)?,
			yh: std::array::from_fn(|k| rd64(ram, t + PROBE + 0x10 + 8 * k as u32).unwrap_or(0)),
		})
	}

	/// Writes the table (the whole block up to `REGION` is cleared first, so removed entries leave zeros).
	pub fn write(&self, ram: &mut [u8]) {
		let t = TABLE;
		zero(ram, t, REGION);
		if let Some(s) = ram.get_mut(t as usize..t as usize + 4) {
			s.copy_from_slice(&MAGIC);
		}
		let n = |l: &Vec<Entry>| l.len().min(MAX) as u32;
		let words = [
			(4, VERSION),
			(8, self.key),
			(0xc, self.res),
			(0x10, self.orig),
			(0x14, self.t_new),
			(0x18, self.hash as u32),
			(0x1c, (self.hash >> 32) as u32),
			(0x20, self.used),
			(0x24, n(&self.entries)),
			(0x28, self.serial),
			(0x2c, self.due),
			(0x30, n(&self.built)),
			(0x34, n(&self.job)),
			(0x38, self.job_new),
			(0x3c, self.tick),
			(PROBE, self.len),
			(PROBE + 8, self.skel as u32),
			(PROBE + 0xc, (self.skel >> 32) as u32),
		];
		for (o, v) in words {
			wr32(ram, t + o, v);
		}
		for (k, h) in self.yh.iter().enumerate() {
			let o = t + PROBE + 0x10 + 8 * k as u32;
			wr32(ram, o, *h as u32);
			wr32(ram, o + 4, (*h >> 32) as u32);
		}
		write_list(ram, ENTRIES, &self.entries);
		write_list(ram, BUILT, &self.built);
		write_list(ram, JOB, &self.job);
	}
}

/// The craters the collision holds now, with their applied depth (for the picture, so it matches what the hero stands on).
pub fn dents(ram: &[u8]) -> Vec<Dent> {
	Table::read(ram).map(|t| t.built.iter().map(|e| Dent { at: e.at, r: e.r, d: e.applied }).collect()).unwrap_or_default()
}

/// Puts a region built for the original tree at `orig` (`coll_dent::build` with `t_new` = `REGION`) into a RAM image the way `apply`
/// does from a pristine tree: the region at `REGION`, the original x-tables it reaches shifted (no table, no res word). Test and
/// proof helper. Returns the shifted x-tables.
pub fn install(ram: &mut [u8], orig: u32, region: &[u8]) -> Vec<u32> {
	let delta = orig.wrapping_sub(REGION);
	let xt = rebase::foreign(region, REGION, delta).unwrap_or_default();
	if let Some(s) = ram.get_mut(REGION as usize..REGION as usize + region.len()) {
		s.copy_from_slice(region);
	}
	rebase::shift(ram, &xt, delta, true);
	xt
}

/// The settle schedule: the depth of a crater of full depth `full` `age` fields after it was made (full for `HOLD_S`, then down to 0
/// over `settle_s`), rounded up to the next `STEP_M` step. The packs' sources use it while the collision is off.
pub fn settled(full: f32, age: u32, fields_per_s: f32, settle_s: f32) -> f32 {
	let fps = fields_per_s.max(1.0);
	let (hold, settle) = (HOLD_S * fps, (settle_s * fps).max(1.0));
	let over = age as f32 - hold;
	let target = if over <= 0.0 { full } else { full * (1.0 - over / settle).max(0.0) };
	((target / STEP_M - 1e-3).ceil().max(0.0) * STEP_M).min(full)
}

/// Zeroes the table and the used region (`TABLE..REGION + used`) without touching the original tree.
fn wipe(ram: &mut [u8], used: u32) {
	zero(ram, TABLE, REGION + used.min(END - REGION));
}

/// The original x-tables the tree at `REGION` reaches (their live words are shifted; empty while nothing is built there).
fn hooked(ram: &[u8], t: &Table) -> Vec<u32> {
	if t.used == 0 {
		return Vec::new();
	}
	region(ram, t).and_then(|m| rebase::foreign(m, REGION, t.delta())).unwrap_or_default()
}

/// The used part of the region (the tree at `REGION`).
fn region<'a>(ram: &'a [u8], t: &Table) -> Option<&'a [u8]> {
	ram.get(REGION as usize..(REGION + t.used.min(END - REGION)) as usize)
}

/// Takes the shift back while the tree is still ours (its head and y-tables unchanged), x-table by x-table: every reached x-table
/// whose live words are all cells of the tree, shifted or pristine (a reload of the same tree that is not finished yet: the words
/// it has not reached are taken back too, review 89 M1), is unshifted; an x-table with another block over it is never touched, and
/// the others are still taken back (review 90 m2: one foreign word left every reached x-table shifted). True when nothing is
/// shifted any more (no x-table left).
fn unhook(ram: &mut [u8], t: &Table) -> bool {
	let xt = hooked(ram, t);
	if xt.is_empty() {
		return true;
	}
	if tree_hash(ram, t.orig) != Some(t.hash) {
		return false;
	}
	let delta = t.delta();
	let mut all = true;
	for a in xt.chunks(1) {
		if rebase::of_tree(ram, a, delta, t.len, true) {
			rebase::shift(ram, a, delta, false);
		} else {
			all = false;
		}
	}
	all
}

/// Unhooks, then zeroes the table and the used region.
fn clear(ram: &mut [u8], t: &Table) {
	unhook(ram, t);
	wipe(ram, t.used);
}

/// Puts the original tree back into the res word (only while it holds ours), unhooks and clears the table and region.
fn restore(ram: &mut [u8], t: &Table) {
	if rd32(ram, t.res) == Some(REGION) {
		wr32(ram, t.res, t.orig);
	}
	clear(ram, t);
}

/// A table of an older build, put back once: build 88 (`VERSION_FULL_COPY`: the region is a whole tree, nothing shifted) = the res
/// word back and clear; build 89 (`VERSION_REBASE_89`: no tree length) = also unshift, by build 89's rule (the head and y-tables
/// unchanged and every reached word shifted).
fn old(ram: &mut [u8]) -> Option<Step> {
	let (t, v89) = match Table::read_v(ram, VERSION_FULL_COPY) {
		Some(t) => (t, false),
		None => (Table::read_v(ram, VERSION_REBASE_89)?, true),
	};
	if rd32(ram, t.res) == Some(REGION) {
		wr32(ram, t.res, t.orig);
	}
	if v89 {
		let xt = hooked(ram, &t);
		if !xt.is_empty() && tree_hash(ram, t.orig) == Some(t.hash) && rebase::all_shifted(ram, &xt, t.delta()) {
			rebase::shift(ram, &xt, t.delta(), false);
		}
	}
	wipe(ram, t.used);
	Some(Step::Restored("old"))
}

/// The per-field step. `new` = craters made since the last field (taken and cleared); `profile(dents, x, y)` = the ground offset;
/// `w` = the pack's worker (one per pack, kept across fields).
pub fn step(ram: &mut [u8], f: &Field, new: &mut Vec<Dent>, profile: Profile, w: &mut Worker) -> Step {
	let (tab, early) = check(ram, f);
	if tab.is_none() {
		w.forget();
	}
	if !f.active {
		new.clear();
		return early.unwrap_or(Step::Idle);
	}
	let mut t = match tab {
		Some(t) => t,
		None if new.is_empty() => return early.unwrap_or(Step::Idle),
		None => match start(ram, f) {
			Ok(t) => t,
			Err(why) => {
				new.clear();
				return Step::Refused(why);
			}
		},
	};
	take(&mut t, new);
	age(&mut t, f);
	if t.due > 0 {
		t.due -= 1;
		let tok = token(t.orig, t.hash, &t.job, t.job_new);
		if t.due > 0 {
			// A savestate loaded while this build was due: start it again (same job, same result).
			if !w.has(tok) {
				w.submit(ram, t.orig, t.hash, live_delta(&t), tok, t.job.clone(), t.job_new as usize, profile);
			}
			t.write(ram);
			return early.unwrap_or(Step::Kept);
		}
		let out = w.take(tok).unwrap_or_else(|| build_now(ram, &t, w, profile));
		let (s, alive) = apply(ram, &mut t, out);
		if alive {
			// Craters made or settled while the job ran: the next build starts at once.
			launch(ram, &mut t, f, profile, w);
		}
		return s;
	}
	launch(ram, &mut t, f, profile, w).unwrap_or_else(|| {
		t.write(ram);
		early.unwrap_or(Step::Kept)
	})
}

/// Is the table still ours? Stale (switched off, another level or res, the original tree changed) = restore and clear.
/// Per field (build 90 C, review 89 M1 / m4): the original tree's skeleton (head + y headers) and one y slice, the first live word of
/// every reached x-table and one slice of all their words (the slice = the table's field count); every word and the whole hash
/// when the res word is not ours this field (a load writes it).
fn check(ram: &mut [u8], f: &Field) -> (Option<Table>, Option<Step>) {
	let Some(mut t) = Table::read(ram) else { return (None, old(ram)) };
	// Before the first build the res word still holds the original tree.
	let ours = if t.built.is_empty() { t.orig } else { REGION };
	let cur = rd32(ram, t.res);
	let k = t.tick as usize;
	let orig = ram.get(t.orig as usize..).unwrap_or(&[]);
	let same_tree = if cur == Some(ours) {
		rebase::skeleton(orig) == Some(t.skel) && rebase::y_slice(orig, k) == Some(t.yh[k % rebase::SLICES])
	} else {
		tree_hash(ram, t.orig) == Some(t.hash)
	};
	let why = if !f.active {
		Some("off")
	} else if t.key != f.key || t.res != f.res {
		Some("level")
	} else if !same_tree {
		Some("tree")
	} else {
		None
	};
	if let Some(why) = why {
		restore(ram, &t);
		return (None, Some(Step::Restored(why)));
	}
	// The game wrote the tree again (a reload: pristine x-tables under our region): the res word back and the table dropped at once;
	// the words the reload has not reached yet are unshifted only while every reached word is still a cell of this tree (`unhook`).
	if t.used > 0 {
		let delta = t.delta();
		let intact = match region(ram, &t) {
			None => true,
			Some(m) if cur == Some(ours) => rebase::firsts_shifted(m, REGION, ram, delta) && rebase::sampled(m, REGION, ram, delta, k),
			Some(_) => rebase::all_shifted(ram, &hooked(ram, &t), delta),
		};
		if !intact {
			return (None, Some(drop_reload(ram, &t)));
		}
	}
	t.tick = t.tick.wrapping_add(1);
	if cur == Some(ours) {
		return (Some(t), None);
	}
	if !t.built.is_empty() && cur == Some(t.orig) {
		wr32(ram, t.res, REGION);
		return (Some(t), Some(Step::Rewired));
	}
	clear(ram, &t);
	(None, Some(Step::Dropped("res")))
}

/// A reload under the table: the original tree back into the res word (only while it holds ours), the words the reload has not
/// reached yet unshifted (`unhook`: only while every reached word is a cell of this tree), table and region zeroed.
fn drop_reload(ram: &mut [u8], t: &Table) -> Step {
	restore(ram, t);
	Step::Dropped("reload")
}

/// A new table for the tree in the res word; the whole block must be zero (nobody else uses it).
fn start(ram: &[u8], f: &Field) -> Result<Table, &'static str> {
	if ram.get(TABLE as usize..END as usize).is_none_or(|s| s.iter().any(|&b| b != 0)) {
		return Err("region in use");
	}
	let orig = rd32(ram, f.res).ok_or("no tree")?;
	if orig < END || orig as usize >= ram.len() {
		return Err("no tree");
	}
	let hash = tree_hash(ram, orig).ok_or("no tree")?;
	// Review 88 m1: a stale res word must never let the shift write into a block that is not a collision tree.
	let mem = &ram[orig as usize..];
	let len = rebase::sane(mem, 1 << 24, 1 << 22).ok_or("no tree")?;
	let (skel, yh) = (rebase::skeleton(mem).ok_or("no tree")?, rebase::y_slices(mem).ok_or("no tree")?);
	Ok(Table { key: f.key, res: f.res, orig, t_new: REGION, hash, len, skel, yh, ..Table::default() })
}

/// Takes the queued craters into the wanted list (a full table drops its oldest). [b103] R55: a crater with the centre of a wanted
/// one is that crater dug deeper / wider by a later blast (engine ground_src.rs `dig` keeps the centre's bits): it REPLACES the entry
/// (one entry per spot, never a second one; new depth, radius and age), moved to the end as the newest.
fn take(t: &mut Table, new: &mut Vec<Dent>) {
	for d in new.drain(..) {
		if let Some(i) = t.entries.iter().position(|e| e.at == d.at) {
			t.entries.remove(i);
		} else if t.entries.len() == MAX {
			t.entries.remove(0);
		}
		t.entries.push(Entry { at: d.at, r: d.r, full: d.d, age: 0, applied: d.d, kind: 0 });
	}
}

fn outside(e: &Entry, hero: Option<[f32; 3]>) -> bool {
	let reach = e.r * cd::RIM_OUT;
	hero.is_none_or(|h| (h[0] - e.at[0]).abs() > reach || (h[1] - e.at[1]).abs() > reach)
}

fn near(e: &Entry, hero: Option<[f32; 3]>) -> bool {
	hero.is_none_or(|h| (h[0] - e.at[0]).abs() <= NEAR_M && (h[1] - e.at[1]).abs() <= NEAR_M)
}

/// Ages every wanted crater one field. A settle step is due when a crater outside the hero's reach is a `STEP_M` step (far from the
/// hero a `FAR_STEP_M` step) above its schedule, or its schedule reached 0; then every crater outside the hero's reach takes its
/// step (one build for all). Craters at 0 are removed.
fn age(t: &mut Table, f: &Field) {
	for e in &mut t.entries {
		e.age = e.age.saturating_add(1);
	}
	let want = |e: &Entry| settled(e.full, e.age, f.fields_per_s, f.settle_s);
	let due = t.entries.iter().any(|e| {
		let w = want(e);
		w < e.applied - 1e-6 && outside(e, f.hero) && (w <= 1e-6 || near(e, f.hero) || e.applied - w >= FAR_STEP_M - 1e-6)
	});
	if !due {
		return;
	}
	for e in &mut t.entries {
		let w = want(e);
		if w < e.applied - 1e-6 && outside(e, f.hero) {
			e.applied = w;
		}
	}
	t.entries.retain(|e| e.applied > 1e-6);
}

fn same(a: &Entry, b: &Entry) -> bool {
	a.at == b.at && a.r == b.r
}

/// Starts a build when the wanted craters differ from the built ones (at once when `f.delay` is 0). None = nothing to do.
fn launch(ram: &mut [u8], t: &mut Table, f: &Field, profile: Profile, w: &mut Worker) -> Option<Step> {
	let differs = t.entries.len() != t.built.len() || t.entries.iter().zip(&t.built).any(|(a, b)| !same(a, b) || a.applied != b.applied);
	if !differs {
		return None;
	}
	if t.entries.is_empty() {
		restore(ram, t);
		w.forget();
		return Some(Step::Restored("empty"));
	}
	t.job = t.entries.clone();
	t.job_new = t.job.iter().filter(|j| !t.built.iter().any(|b| same(b, j))).count() as u32;
	if f.delay == 0 {
		let out = build_now(ram, t, w, profile);
		return Some(apply(ram, t, out).0);
	}
	t.due = f.delay;
	let tok = token(t.orig, t.hash, &t.job, t.job_new);
	w.submit(ram, t.orig, t.hash, live_delta(t), tok, t.job.clone(), t.job_new as usize, profile);
	t.write(ram);
	Some(Step::Queued(t.job.len()))
}

/// The shift in force on the original tree's x-tables (0 while nothing is built at `REGION`): the worker's copy takes it back.
fn live_delta(t: &Table) -> u32 {
	if t.used > 0 {
		t.delta()
	} else {
		0
	}
}

/// The job built on this thread (no worker result: a savestate loaded right at the due field, or `delay` 0).
fn build_now(ram: &[u8], t: &Table, w: &mut Worker, profile: Profile) -> Outcome {
	match w.copy(ram, t.orig, t.hash, live_delta(t)) {
		Some(tree) => build_guarded(&tree, t.orig, t.job.clone(), t.job_new as usize, profile), // [b104] RV2b-B2
		None => Outcome { err: Some(DentErr::Bad("the tree does not read".into())), dropped: t.job.len(), ..Outcome::default() },
	}
}

/// Puts a finished build into RAM: the region, the table (built list; the wanted list loses the craters the build dropped) and the
/// res word. Returns the step and whether the table still exists.
fn apply(ram: &mut [u8], t: &mut Table, out: Outcome) -> (Step, bool) {
	let job = std::mem::take(&mut t.job);
	t.entries.retain(|e| !job.iter().any(|j| same(j, e)) || out.kept.iter().any(|k| same(k, e)));
	for e in &mut t.entries {
		if let Some(k) = out.kept.iter().find(|k| same(k, e)) {
			e.kind = k.kind;
		}
	}
	(t.due, t.job_new) = (0, 0);
	if out.kept.is_empty() {
		let why = match &out.err {
			_ if t.serial != 0 => Step::Restored("empty"),
			Some(e) if !matches!(e, DentErr::NoGround(_)) => Step::Failed(format!("{e:?}")),
			_ => Step::Refused("no ground"),
		};
		if t.entries.is_empty() {
			restore(ram, t);
			return (why, false);
		}
		// Newer craters wait: back to the original tree (unshifted) until their build. Review 89 m2: words that cannot be taken back
		// (a block over the x-tables) = a reload: the table goes (the next copy would read them as pristine).
		if rd32(ram, t.res) == Some(REGION) {
			wr32(ram, t.res, t.orig);
		}
		if !unhook(ram, t) {
			return (drop_reload(ram, t), false);
		}
		zero(ram, REGION, REGION + t.used.min(END - REGION));
		(t.used, t.built) = (0, Vec::new());
		t.write(ram);
		return (if matches!(why, Step::Restored(_)) { Step::Failed("every crater dropped".into()) } else { why }, true);
	}
	// The x-tables the old region reached and the new one does not are unshifted, the newly reached ones shifted (both lists are
	// sorted). `check` probed only the skeleton and a slice this field (review 90 m1): the whole head + y-table hash first (the
	// region was built from the tree of that hash: another tree with the same skeleton is never shifted), then every old word is
	// proved a shifted cell of the tree before any is unshifted (a 0xFF fill or large negative floats read as "shifted" alone).
	if tree_hash(ram, t.orig) != Some(t.hash) {
		restore(ram, t);
		return (Step::Restored("tree"), false);
	}
	let delta = t.delta();
	let was = hooked(ram, t);
	if !(rebase::all_shifted(ram, &was, delta) && rebase::of_tree(ram, &was, delta, t.len, true)) {
		return (drop_reload(ram, t), false);
	}
	let now = rebase::foreign(&out.region, REGION, delta).unwrap_or_default();
	let gone: Vec<u32> = was.iter().copied().filter(|a| now.binary_search(a).is_err()).collect();
	let fresh: Vec<u32> = now.iter().copied().filter(|a| was.binary_search(a).is_err()).collect();
	// Review 89 m3: the newly reached x-tables must hold this tree's pristine cells (a WAD block over the tail is never shifted).
	if !rebase::of_tree(ram, &fresh, delta, t.len, false) {
		return (drop_reload(ram, t), false);
	}
	rebase::shift(ram, &gone, delta, false);
	zero(ram, REGION, REGION + t.used.min(END - REGION));
	if let Some(s) = ram.get_mut(REGION as usize..REGION as usize + out.region.len()) {
		s.copy_from_slice(&out.region);
	}
	rebase::shift(ram, &fresh, delta, true);
	t.used = out.region.len() as u32;
	t.built = out.kept;
	t.serial = t.serial.wrapping_add(1);
	t.write(ram);
	wr32(ram, t.res, REGION);
	(Step::Rebuilt { dents: t.built.len(), cells: out.cells, bytes: out.region.len(), dropped: out.dropped }, true)
}

#[cfg(test)]
#[path = "coll_ram_tests.rs"]
mod tests;
