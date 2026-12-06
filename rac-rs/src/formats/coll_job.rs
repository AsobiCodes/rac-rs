//! [PC] Crater collision, the builder off the game thread (build 88 D4e). `coll_ram::step` hands a job (a byte copy of the
//! original tree + the crater list) to a worker thread and applies its result a fixed number of fields later (`Field::delay`):
//! the RAM never depends on how fast the worker was, the game thread waits only when the worker is late. A job is named by a
//! token over the RAM table (`token`), so a savestate loaded while a build was due starts the same job again.
//! `build_list` is the pure builder with the drop rules: the crater that fails goes (no ground under it; the crater nearest to
//! the cell that overflowed); a full region drops the newest crater (the one that did not fit), with no new one the oldest.

use crate::coll_cells as cc;
use crate::coll_dent::{self as cd, DentErr, Hole};
use crate::coll_ram::{rebase, Dent, Entry, END, REGION};
use std::sync::mpsc::{self, Receiver};
use std::time::Instant;

/// The ground offset of a crater list at (x, y) (the engine's `ground_crater::dz`); a plain fn so the worker can run it.
pub type Profile = fn(&[Dent], f32, f32) -> f32;

/// What one build made.
#[derive(Clone, Debug, Default)]
pub struct Outcome {
	/// The craters built, in job order, with their ground kinds (empty = nothing could be built).
	pub kept: Vec<Entry>,
	/// The bytes for `REGION` (index, then pool).
	pub region: Vec<u8>,
	pub cells: usize,
	pub dropped: usize,
	/// The last builder error (why a crater was dropped).
	pub err: Option<DentErr>,
	/// Builder time (ms, on whatever thread ran it).
	pub ms: f32,
}

/// The bytes the tree at `mem[0]` spans (head, every z / y / x table and every cell); None when it does not read.
pub fn tree_len(mem: &[u8]) -> Option<usize> {
	tree_len_at(mem, 0)
}

/// `tree_len` of a tree whose x-table words may be shifted by `delta` (`coll_rebase`; 0 = none): words read through `pristine`.
pub fn tree_len_at(mem: &[u8], delta: u32) -> Option<usize> {
	let r16 = |o: usize| mem.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize);
	let r32 = |o: usize| mem.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
	let zn = r16(2)?;
	let mut end = 4 + 2 * zn;
	for zi in 0..zn {
		let zo = r16(4 + 2 * zi)? * 4;
		if zo == 0 {
			continue;
		}
		let yn = r16(zo + 2)?;
		end = end.max(zo + 4 + 4 * yn);
		for yi in 0..yn {
			let yo = r32(zo + 4 + 4 * yi)? as usize;
			if yo == 0 {
				continue;
			}
			let xn = r16(yo + 2)?;
			end = end.max(yo + 4 + 4 * xn);
			for xi in 0..xn {
				let w = rebase::pristine(r32(yo + 4 + 4 * xi)?, delta);
				if w >> 8 != 0 {
					end = end.max((w >> 8) as usize + (w & 0xff) as usize * 16);
				}
			}
		}
	}
	(end <= mem.len()).then_some(end)
}

/// The cell named by a builder message "cell [x, y, z]...".
fn err_cell(m: &str) -> Option<cc::Idx> {
	let s = m.strip_prefix("cell [")?;
	let v: Vec<i32> = s.split(']').next()?.split(',').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
	<[i32; 3]>::try_from(v).ok()
}

/// The crater to drop after `e` (None = none can be named: drop them all). `added` = how many craters at the end are new.
fn offender(e: &DentErr, list: &[Entry], added: usize) -> Option<usize> {
	let newest = (added > 0).then(|| list.len() - 1);
	match e {
		DentErr::NoGround(i) if *i < list.len() => Some(*i),
		DentErr::Full(m) if m.starts_with("cell") => {
			let Some(c) = err_cell(m) else { return newest };
			let p = cc::centre(c);
			let (x, y) = (p[0] as f32 / 16.0, p[1] as f32 / 16.0);
			let gap = |e: &Entry| (x - e.at[0]).abs().max((y - e.at[1]).abs()) - e.r * cd::RIM_OUT;
			(0..list.len()).min_by(|&a, &b| gap(&list[a]).total_cmp(&gap(&list[b])))
		}
		DentErr::Full(_) => newest.or((!list.is_empty()).then_some(0)),
		_ => None,
	}
}

/// Builds `list` against the original tree `tree` (its bytes, `tree[0]` = address `orig`), dropping the crater that fails until
/// the rest fits. `added` = how many craters at the end of `list` are new since the last build.
pub fn build_list(tree: &[u8], orig: u32, mut list: Vec<Entry>, added: usize, profile: Profile) -> Outcome {
	let t0 = Instant::now();
	let cap = (END - REGION) as usize;
	let mut added = added.min(list.len());
	let mut out = Outcome::default();
	while !list.is_empty() {
		let holes: Vec<Hole> = list.iter().map(|e| Hole { at: e.at, r: e.r }).collect();
		let dents: Vec<Dent> = list.iter().map(|e| Dent { at: e.at, r: e.r, d: e.applied }).collect();
		let dz = |x: f32, y: f32| profile(&dents, x, y);
		let e = match cd::build(tree, orig, orig, REGION, cap, &holes, &dz) {
			Ok(b) if b.region.len() <= cap && b.kinds.len() == list.len() => {
				for (e, k) in list.iter_mut().zip(&b.kinds) {
					e.kind = *k as u32;
				}
				out.kept = list;
				out.region = b.region;
				out.cells = b.rebuilt;
				out.ms = t0.elapsed().as_secs_f32() * 1e3;
				return out;
			}
			Ok(b) if b.region.len() > cap => DentErr::Full(format!("region {} bytes > {cap}", b.region.len())),
			Ok(_) => DentErr::Bad("kinds".into()),
			Err(e) => e,
		};
		match offender(&e, &list, added) {
			Some(i) => {
				if i >= list.len() - added {
					added -= 1;
				}
				list.remove(i);
			}
			None => list.clear(),
		}
		out.dropped += 1;
		out.err = Some(e);
	}
	out.ms = t0.elapsed().as_secs_f32() * 1e3;
	out
}

thread_local! {
	static BUILDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// [b105 M, review C1b-n1] The panic hook's question (engine `texpack::guard::take_expected`): is this panic inside `build_guarded`'s
/// catch on the calling thread? Clears the mark (a second panic before the catch returns is a real one).
pub fn take_builder_panic() -> bool {
	BUILDING.with(|b| b.replace(false))
}

/// [b104] RV2b-B2: `build_list` that never unwinds into its caller. A panic in the builder drops the newest crater and builds the
/// rest again (the new craters are the list's tail, as in `offender`); with no new crater left it gives an Outcome that drops the
/// whole job (`apply` then keeps those craters picture-only). Without a panic: exactly one `build_list` on `list` (same result).
pub fn build_guarded(tree: &[u8], orig: u32, mut list: Vec<Entry>, mut added: usize, profile: Profile) -> Outcome {
	let mut lost = 0;
	loop {
		let try_list = list.clone();
		// [b105 M, review C1b-n1] marked for the panic hook while the builder runs: a caught panic is one log line, no crash.log.
		BUILDING.with(|b| b.set(true));
		let tried = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| build_list(tree, orig, try_list, added, profile)));
		BUILDING.with(|b| b.set(false));
		match tried {
			Ok(mut out) => {
				if lost > 0 {
					out.dropped += lost;
					out.err = out.err.or_else(|| Some(DentErr::Bad("builder panicked".into())));
				}
				return out;
			}
			Err(_) => {
				lost += 1;
				if added == 0 || list.is_empty() {
					return Outcome { err: Some(DentErr::Bad("builder panicked".into())), dropped: list.len() + lost - 1, ..Outcome::default() };
				}
				list.pop();
				added -= 1;
			}
		}
	}
}

/// The name of a job: the original tree, its hash, the craters and how many are new (FNV-1a 64).
pub fn token(orig: u32, hash: u64, list: &[Entry], added: u32) -> u64 {
	let mut h = 0xcbf2_9ce4_8422_2325u64;
	let mut eat = |v: u32| {
		for b in v.to_le_bytes() {
			h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
		}
	};
	eat(orig);
	eat(hash as u32);
	eat((hash >> 32) as u32);
	eat(added);
	for e in list {
		for v in [e.at[0].to_bits(), e.at[1].to_bits(), e.at[2].to_bits(), e.r.to_bits(), e.applied.to_bits()] {
			eat(v);
		}
	}
	h
}

enum Run {
	/// The worker's channel and the job's crater count (a lost worker drops them all: RV2b-B2).
	Thread(Receiver<Outcome>, usize),
	Ready(Outcome),
}

/// The job in flight (one at a time; a newer job replaces it, the old thread's result is dropped) and the game-thread costs.
#[derive(Default)]
pub struct Worker {
	run: Option<(u64, Run)>,
	/// (orig, hash) -> tree bytes of the last copy.
	extent: Option<(u32, u64, usize)>,
	/// Bytes copied and copy time (ms) of the last job; game-thread wait (ms) and worker build time (ms) at the last apply.
	pub copied: usize,
	pub copy_ms: f32,
	pub waited_ms: f32,
	pub built_ms: f32,
}

impl Worker {
	pub fn has(&self, token: u64) -> bool {
		self.run.as_ref().is_some_and(|(t, _)| *t == token)
	}

	pub fn forget(&mut self) {
		self.run = None;
	}

	/// A byte copy of the original tree at `orig`, pristine: `delta` = the shift in force on its x-tables (`coll_rebase`; 0 = none),
	/// taken back in the copy (None when it does not read).
	pub fn copy(&mut self, ram: &[u8], orig: u32, hash: u64, delta: u32) -> Option<Vec<u8>> {
		let t0 = Instant::now();
		let len = match self.extent {
			Some((o, h, n)) if o == orig && h == hash => n,
			_ => {
				let n = tree_len_at(ram.get(orig as usize..)?, delta)?;
				self.extent = Some((orig, hash, n));
				n
			}
		};
		let mut v = ram.get(orig as usize..orig as usize + len)?.to_vec();
		rebase::unshift_copy(&mut v, delta);
		self.copied = len;
		self.copy_ms = t0.elapsed().as_secs_f32() * 1e3;
		Some(v)
	}

	/// Starts `list` on a worker thread (the tree copied now). False when the tree does not read (the job then fails at its apply).
	#[allow(clippy::too_many_arguments)]
	pub fn submit(&mut self, ram: &[u8], orig: u32, hash: u64, delta: u32, token: u64, list: Vec<Entry>, added: usize, profile: Profile) -> bool {
		let Some(tree) = self.copy(ram, orig, hash, delta) else {
			self.run = None;
			return false;
		};
		let (tx, rx) = mpsc::channel();
		let n = list.len();
		let job = move || {
			let _ = tx.send(build_guarded(&tree, orig, list, added, profile));
		};
		let run = match std::thread::Builder::new().name("crater-coll".into()).spawn(job) {
			Ok(_) => Run::Thread(rx, n),
			Err(_) => Run::Ready(Outcome { err: Some(DentErr::Bad("no worker thread".into())), ..Outcome::default() }),
		};
		self.run = Some((token, run));
		true
	}

	/// The result of job `token` (waits for the worker when it is late); None when no such job runs.
	pub fn take(&mut self, token: u64) -> Option<Outcome> {
		if !self.has(token) {
			return None;
		}
		let t0 = Instant::now();
		let out = match self.run.take()?.1 {
			// [b104] RV2b-B2: a worker that died without an answer drops its job here (never re-run on the game thread: `build_now`).
			Run::Thread(rx, n) => Some(rx.recv().unwrap_or_else(|_| Outcome { err: Some(DentErr::Bad("crater worker lost".into())), dropped: n, ..Outcome::default() })),
			Run::Ready(o) => Some(o),
		};
		self.waited_ms = t0.elapsed().as_secs_f32() * 1e3;
		self.built_ms = out.as_ref().map_or(0.0, |o| o.ms);
		out
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::coll_dent::tests::{floor, prof, ram_with, TREE};

	fn pf(ds: &[Dent], x: f32, y: f32) -> f32 {
		let l: Vec<(f32, f32, f32, f32)> = ds.iter().map(|d| (d.at[0], d.at[1], d.r, d.d)).collect();
		prof(&l, x, y)
	}

	/// A builder that panics while the crater of radius 1.5 is in the job.
	fn pf_bad(ds: &[Dent], x: f32, y: f32) -> f32 {
		assert!(!ds.iter().any(|d| d.r == 1.5), "test: builder panic");
		pf(ds, x, y)
	}

	thread_local! {
		static SEEN: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
	}

	/// A builder that asks, as the panic hook does, whether its panic is expected, then panics.
	fn pf_probe(_: &[Dent], _: f32, _: f32) -> f32 {
		SEEN.with(|s| s.set(Some(take_builder_panic())));
		panic!("test: probe panic");
	}

	#[test]
	fn coll_job_a_caught_builder_panic_is_marked_expected_for_the_hook() {
		// [b105 M] review C1b-n1: no crash.log line for a panic `build_guarded` catches; the mark is gone afterwards.
		let ram = ram_with(&floor(8.0, 0..6, 0..6, &|_, _| 7));
		let n = tree_len(&ram[TREE as usize..]).unwrap();
		let tree = &ram[TREE as usize..][..n];
		let a = Entry { at: [6.0, 6.0, 8.0], r: 1.0, applied: 0.3, ..Entry::default() };
		assert!(!take_builder_panic());
		let g = build_guarded(tree, TREE, vec![a], 1, pf_probe);
		assert!(g.err.is_some());
		assert_eq!(SEEN.with(|s| s.get()), Some(true), "marked while the builder runs");
		assert!(!take_builder_panic(), "not marked after");
	}

	#[test]
	fn coll_job_a_builder_panic_drops_the_newest_crater_only() {
		// [b104] RV2b-B2: never unwinds into the caller; no panic = exactly `build_list`.
		let ram = ram_with(&floor(8.0, 0..6, 0..6, &|_, _| 7));
		let n = tree_len(&ram[TREE as usize..]).unwrap();
		let tree = &ram[TREE as usize..][..n];
		let a = Entry { at: [6.0, 6.0, 8.0], r: 1.0, applied: 0.3, ..Entry::default() };
		let b = Entry { at: [14.0, 14.0, 8.0], r: 1.5, applied: 0.3, ..Entry::default() };
		let plain = build_list(tree, TREE, vec![a, b], 1, pf);
		assert_eq!(plain.kept.len(), 2, "{:?}", plain.err);
		let g = build_guarded(tree, TREE, vec![a, b], 1, pf);
		assert!(g.region == plain.region && g.kept.len() == 2 && g.dropped == plain.dropped && g.err.is_none());
		let g = build_guarded(tree, TREE, vec![a, b], 1, pf_bad);
		let only_a = build_list(tree, TREE, vec![a], 0, pf);
		assert_eq!(g.kept.len(), 1);
		assert_eq!(g.kept[0].r, 1.0);
		assert!(g.region == only_a.region && g.dropped == 1 && g.err.is_some());
		let g = build_guarded(tree, TREE, vec![b], 0, pf_bad);
		assert!(g.kept.is_empty() && g.dropped == 1 && g.err.is_some(), "no new crater to drop: the whole job goes");
	}

	#[test]
	fn coll_job_a_lost_worker_drops_its_job() {
		let (tx, rx) = mpsc::channel::<Outcome>();
		drop(tx);
		let mut w = Worker { run: Some((7, Run::Thread(rx, 3))), ..Worker::default() };
		let out = w.take(7).expect("an answer, not None (None = re-run on the game thread)");
		assert!(out.kept.is_empty() && out.dropped == 3 && out.err.is_some());
		assert!(!w.has(7));
	}

	#[test]
	fn coll_job_names_the_failing_cell() {
		assert_eq!(err_cell("cell [3, -2, 7]: 300 qwords > 240"), Some([3, -2, 7]));
		assert_eq!(err_cell("region 9 bytes > 3"), None);
		let at = |x: f32| Entry { at: [x, 2.0, 0.0], r: 1.0, ..Entry::default() };
		let list = [at(2.0), at(40.0), at(80.0)];
		// Cell [9, 0, 0] spans x 36..40 m: the second crater.
		assert_eq!(offender(&DentErr::Full("cell [9, 0, 0]: more than 255 vertices".into()), &list, 1), Some(1));
		assert_eq!(offender(&DentErr::Full("region 9 bytes > 3".into()), &list, 1), Some(2));
		assert_eq!(offender(&DentErr::Full("region 9 bytes > 3".into()), &list, 0), Some(0));
		assert_eq!(offender(&DentErr::NoGround(1), &list, 0), Some(1));
		assert_eq!(offender(&DentErr::Bad("x".into()), &list, 2), None);
	}
}
