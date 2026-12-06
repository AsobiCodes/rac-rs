//! Finds every game function a loaded mod can reach in ONE pass over the code, when a level has just loaded (events.rs `send`), so the first
//! `call_game` / `raycast` / `call_original` of the level costs nothing. Without it each of them scanned the ~3 MB of code on its first use
//! (tens of ms inside a mod call, which blew the mod's time budget).
//!
//! The wanted set: every spec of `rac1_funcs.txt` (call_game), the line test of raycast.rs and the hook points mods hold (call_original).
//! The pass looks at each function start (after a `jr ra`, `funcs::candidates`) once and tests all wanted specs there; specs that did not match
//! at a strict start get one more pass over every word (as `funcs::find_in` does), split over threads, but only after a level load (the
//! front-end scan skips it: a miss there stays with the lazy path). The answers seed the caches of
//! funcs.rs / raycast.rs / original.rs under the level word; the cost is logged once per level load. Never runs without a loaded mod.

use super::{funcs, hooks, original, raycast};
use ee_oracle::cpu::Cpu;
use ee_oracle::hs_reloc::Reloc;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;

/// What one pass found: per wanted spec the entry (None = not in the code), how many needed the every-word pass, and how many every-word
/// answers came from the per-level cache (`LOOSE`) instead of a scan.
#[derive(Debug, PartialEq)]
pub struct Found {
	pub entries: Vec<Option<u32>>,
	pub loose: usize,
	pub cached: usize,
}

/// [b104 FO RV4b-F1] Every-word answers per (level word, code key, spec): a level's overlay code is the same on every visit, so a revisit
/// takes the answer (hit or miss) instead of scanning all the code again. The code key is a hash of the strict function starts and their
/// first words (`code_key`): other code at the same level word gives another key and a fresh scan. Bounded: cleared when full.
type LooseKey = (i32, u64, u64, u32);
static LOOSE: Mutex<Option<HashMap<LooseKey, Option<u32>>>> = Mutex::new(None);
const LOOSE_MAX: usize = 4096;

/// FNV-1a over the strict function starts and the two words at each: which code is loaded.
fn code_key(words: &[u32], base: u32, starts: &[u32]) -> u64 {
	let at = |a: u32| words.get(((a - base) / 4) as usize).copied().unwrap_or(0);
	let mix = |h: u64, w: u32| (h ^ w as u64).wrapping_mul(0x100_0000_01b3);
	starts.iter().fold(mix(0xcbf2_9ce4_8422_2325, words.len() as u32), |h, &a| mix(mix(mix(h, a), at(a)), at(a + 4)))
}

/// The first function start in `words` (code from `base`) for each of `relocs`; same answers as `funcs::find_in` per spec for the first `loose_upto`
/// specs. [b85 R] The every-word pass runs only for those: a spec of a function the game always has. The rest (the held hook points, most of them
/// enemy update functions of other levels: 45 of 62 are absent from Eudora's code) were 45 full scans of the code, 5.7 s on every level load (build 84,
/// difficulty mod); they get the strict pass only, and a miss is not cached, so the hook's own install keeps its answer.
pub fn scan(words: &[u32], base: u32, relocs: &[&Reloc], loose_upto: usize) -> Found {
	scan_at(words, base, relocs, loose_upto, None)
}

/// `scan`, with the every-word answers kept per `level` word (None = no cache): the same answers, a revisit without the every-word passes.
pub fn scan_at(words: &[u32], base: u32, relocs: &[&Reloc], loose_upto: usize, level: Option<i32>) -> Found {
	let end = base + 4 * words.len() as u32;
	let at = |a: u32| words.get(((a - base) / 4) as usize).copied().unwrap_or(0);
	let mut entries: Vec<Option<u32>> = vec![None; relocs.len()];
	let mut left = relocs.len();
	let starts = funcs::candidates(words, base, true);
	for &a in &starts {
		for (k, r) in relocs.iter().enumerate() {
			if entries[k].is_none() && a + r.len <= end && r.masked_hash_by(a, at) == r.mhash {
				entries[k] = Some(a);
				left -= 1;
			}
		}
		if left == 0 {
			break;
		}
	}
	let key = level.map(|l| (l, code_key(words, base, &starts)));
	let (mut loose, mut cached) = (0, 0);
	for (k, r) in relocs.iter().enumerate() {
		if entries[k].is_some() || k >= loose_upto {
			continue;
		}
		let lk = key.map(|(l, h)| (l, h, r.mhash, r.len));
		// a kept hit is taken only if the code there still has the spec's hash (a kept miss rests on the code key)
		let hit = lk
			.and_then(|lk| LOOSE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&lk).copied()))
			.filter(|e| e.is_none_or(|a| a >= base && a + r.len <= end && r.masked_hash_by(a, at) == r.mhash));
		let e = match hit {
			Some(e) => {
				cached += 1;
				e
			}
			None => {
				let e = loose_scan(words, base, r);
				if let Some(lk) = lk {
					let mut g = LOOSE.lock().unwrap_or_else(|e| e.into_inner());
					let m = g.get_or_insert_with(HashMap::new);
					if m.len() >= LOOSE_MAX {
						m.clear();
					}
					m.insert(lk, e);
				}
				loose += e.is_some() as usize;
				e
			}
		};
		entries[k] = e;
	}
	Found { entries, loose, cached }
}

/// The first address (every word is a candidate) whose masked hash is the spec's; the words are cut into chunks, one thread each.
fn loose_scan(words: &[u32], base: u32, r: &Reloc) -> Option<u32> {
	let end = base + 4 * words.len() as u32;
	let at = |a: u32| words.get(((a - base) / 4) as usize).copied().unwrap_or(0);
	let threads = std::thread::available_parallelism().map_or(2, |n| n.get().min(8));
	let chunk = words.len().div_ceil(threads).max(1);
	let hits: Vec<Option<u32>> = std::thread::scope(|s| {
		let handles: Vec<_> = (0..threads)
			.map(|t| {
				s.spawn(move || {
					let (lo, hi) = (t * chunk, ((t + 1) * chunk).min(words.len()));
					(lo..hi).map(|i| base + 4 * i as u32).find(|&a| a + r.len <= end && r.masked_hash_by(a, at) == r.mhash)
				})
			})
			.collect();
		handles.into_iter().map(|h| h.join().ok().flatten()).collect()
	});
	hits.into_iter().flatten().min()
}

/// After a level loaded: resolves everything and seeds the caches. Returns the log line.
pub fn run(c: &Cpu, cache_missing: bool) -> String {
	let t0 = Instant::now();
	let level = super::native_host::level_word(c);
	let specs = funcs::all();
	let held: Vec<(usize, &'static Reloc)> = (0..hooks::MAX_HOOKS)
		.filter_map(|n| {
			let s = hooks::slot(n);
			(s.active.load(std::sync::atomic::Ordering::Relaxed)).then(|| s.reloc.get()).flatten().map(|r| (n, r))
		})
		.collect();
	// [b78 C] A game without a line-test spec (R&C2: `seg_collide` is empty) has no raycast entry to look for: parsing its empty spec
	// panicked the game thread as soon as R&C2's hook point specs made `scans_code` true (build 78 tour, every script mod).
	let (ray_at, held_at) = layout(specs.len(), super::game_ext::has_seg_collide(super::game::get()));
	let mut wanted: Vec<&Reloc> = specs.iter().map(|s| &s.reloc).collect();
	if ray_at.is_some() {
		wanted.push(raycast::reloc());
	}
	wanted.extend(held.iter().map(|&(_, r)| r));
	let loose_upto = if cache_missing { held_at } else { 0 };
	// [b104 FO] every-word answers cached per level word only after a level load (the front end's code may still be loading)
	let found = funcs::with_code_words(c, |w| scan_at(w, funcs::CODE_LO, &wanted, loose_upto, cache_missing.then_some(level)));
	// A function that is not there is remembered as missing only after a level load (the front end may still be loading its code).
	let keep = |e: Option<u32>| e.is_some() || cache_missing;
	for (s, e) in specs.iter().zip(&found.entries) {
		if keep(*e) {
			funcs::seed(s, *e, level);
		}
	}
	if let Some(k) = ray_at {
		if keep(found.entries[k]) {
			raycast::seed(level, found.entries[k]);
		}
	}
	for (i, &(n, _)) in held.iter().enumerate() {
		// a hook point that is not found stays unknown (the strict pass is not proof that it is absent): [b86 A2 m2] it is cached as a
		// strict miss, so a between-fields call repeats only the strict pass once per level, never the every-word scan
		if found.entries[held_at + i].is_some() {
			original::seed(n, found.entries[held_at + i], level);
		} else if cache_missing {
			original::seed_strict_miss(n, level);
		}
	}
	let hit = found.entries.iter().filter(|e| e.is_some()).count();
	format!(
		"omni: prescan level word {level}: {} of {} game functions found ({} needed the slow pass, {} slow answers kept from an earlier visit) in {:.1} ms",
		hit,
		found.entries.len(),
		found.loose,
		found.cached,
		t0.elapsed().as_secs_f64() * 1000.0
	)
}

/// Where the line test and the held hook points sit in the wanted list after the `specs` function specs: (line test index, first hook index).
/// No line test when the game has no `seg_collide` spec.
fn layout(specs: usize, seg_collide: bool) -> (Option<usize>, usize) {
	if seg_collide { (Some(specs), specs + 1) } else { (None, specs) }
}

#[cfg(test)]
mod tests {
	use super::*;

	const BASE: u32 = 0x10_0000;

	/// [b78 C] R&C1 (a line-test spec) keeps its old layout; R&C2 (none) puts the hook points right after the function specs.
	#[test]
	fn the_line_test_is_wanted_only_when_the_game_has_its_spec() {
		assert_eq!(layout(5, true), (Some(5), 6));
		assert_eq!(layout(5, false), (None, 5));
		assert_eq!(layout(0, false), (None, 0));
	}

	/// A tiny "function": `n` distinct words, then `jr ra` and its delay slot.
	fn func(seed: u32, n: usize) -> Vec<u32> {
		let mut v: Vec<u32> = (0..n as u32).map(|i| 0x2400_0000 | (seed << 8) | i).collect();
		v.extend([0x03e0_0008, 0]);
		v
	}

	fn spec(words: &[u32]) -> Reloc {
		let h = words.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &w| (h ^ w as u64).wrapping_mul(0x100_0000_01b3));
		Reloc::parse(&format!("reloc t entry 0x0 len 0x{:x}\nmhash {h:x}\n", 4 * words.len())).expect("spec")
	}

	#[test]
	fn one_pass_answers_like_find_in_for_every_spec() {
		let (a, b, c) = (func(1, 6), func(2, 9), func(3, 4));
		let words: Vec<u32> = [func(0, 2), a.clone(), b.clone(), vec![0; 2], c.clone()].concat();
		let (ra, rb, rc, rx) = (spec(&a), spec(&b), spec(&c), spec(&func(9, 5)));
		let f = scan(&words, BASE, &[&ra, &rb, &rc, &rx], 4);
		let one = |r: &Reloc| funcs::find_in(&words, BASE, r);
		assert_eq!(f.entries, vec![one(&ra), one(&rb), one(&rc), None]);
		assert_eq!(f.entries[0], Some(BASE + 16));
		assert_eq!(f.entries[1], Some(BASE + 16 + 4 * a.len() as u32));
		assert_eq!(f.loose, 0);
	}

	/// [b85 R] A spec past `loose_upto` (a hook point) gets no every-word pass: a miss costs one strict pass, not a scan of all the code.
	#[test]
	fn specs_past_the_limit_get_the_strict_pass_only() {
		let a = func(1, 6);
		let words: Vec<u32> = [vec![7; 10], a.clone()].concat();
		let r = spec(&a);
		assert_eq!(scan(&words, BASE, &[&r, &r], 1).entries, vec![Some(BASE + 40), None]);
	}

	/// [b104 FO RV4b-F1] The cached scan finds the same starts as the uncached one and as `find_in` per spec (strict hits, slow-pass hits,
	/// misses); a revisit of the same code at the same level word takes every slow answer from the cache, with the same entries.
	#[test]
	fn the_level_cache_finds_the_same_starts_and_a_revisit_scans_nothing() {
		let (a, b, c) = (func(1, 6), func(2, 9), func(3, 4));
		let words: Vec<u32> = [func(0, 2), a.clone(), vec![7; 5], b.clone(), vec![0; 3], vec![9; 3], c.clone()].concat();
		let (ra, rb, rc, rx) = (spec(&a), spec(&b), spec(&c), spec(&func(8, 5)));
		let rs = [&ra, &rb, &rc, &rx];
		let old = scan(&words, BASE, &rs, 4);
		let one: Vec<Option<u32>> = rs.iter().map(|r| funcs::find_in(&words, BASE, r)).collect();
		assert_eq!(old.entries, one);
		assert_eq!(old.entries[3], None);
		let first = scan_at(&words, BASE, &rs, 4, Some(-9104));
		let again = scan_at(&words, BASE, &rs, 4, Some(-9104));
		assert_eq!(first.entries, old.entries);
		assert_eq!((first.loose, first.cached), (old.loose, 0));
		assert_eq!(again.entries, old.entries);
		// b and c sit after padding, not after a `jr ra`; x is nowhere: three slow answers, two of them hits
		let slow = (0..4).filter(|&k| scan(&words, BASE, &[rs[k]], 0).entries[0].is_none()).count();
		assert_eq!((slow, old.loose), (3, 2));
		assert_eq!((again.loose, again.cached), (0, slow));
		// the specs that needed the slow pass, run alone with the cache on, still give the same starts
		for (k, r) in rs.iter().enumerate() {
			assert_eq!(scan_at(&words, BASE, &[*r], 1, Some(-9104)).entries[0], one[k]);
		}
	}

	/// [b104 FO] Other code at the same level word (another overlay) gets its own scan, never the kept answers.
	#[test]
	fn other_code_at_the_same_level_word_is_scanned_again() {
		let a = func(1, 6);
		let words: Vec<u32> = [func(0, 3), vec![7; 4], a.clone()].concat();
		let r = spec(&a);
		let first = scan_at(&words, BASE, &[&r], 1, Some(-9105));
		assert_eq!((first.entries[0], first.cached), (Some(BASE + 4 * 9), 0));
		let mut other = words.clone();
		other[5] = 0x2400_0042; // the first word of the strict start after func(0, 3)
		let f = scan_at(&other, BASE, &[&r], 1, Some(-9105));
		assert_eq!((f.entries[0], f.loose, f.cached), (funcs::find_in(&other, BASE, &r), 1, 0));
	}

	#[test]
	fn a_function_not_after_a_jr_ra_is_found_by_the_slow_pass() {
		let a = func(1, 6);
		let words: Vec<u32> = [vec![7; 10], a.clone()].concat();
		let f = scan(&words, BASE, &[&spec(&a)], 1);
		assert_eq!(scan(&words, BASE, &[&spec(&a)], 0).entries, vec![None]);
		assert_eq!(f.entries, vec![Some(BASE + 40)]);
		assert_eq!(f.loose, 1);
	}
}
