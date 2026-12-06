//! `call_original` between two fields (ABI 1.2 mods: `omni.fn(hookid)` called from an event or `on_frame`, not from inside a hook).
//!
//! Inside a hook dispatch `call_original` runs the retail function the hook sits at with the dispatch's own entry and return address
//! (bridge.rs `call_retail`). Outside one there is no dispatch to take them from, so the entry is found now: the hook point's relocation
//! spec (`hooks::slot(n).reloc`, the same masked hash the hand was installed with) is searched in the code loaded now, like `funcs::resolve`
//! does for a game function number. The call is then made like `native_host::do_call` makes one (`run_at`: registers saved and restored,
//! field timer held off), with the slot's guard TAKEN for its whole length so the hand at the entry falls through to the retail code instead
//! of dispatching the mods' chain again.
//!
//! Refused (and said once in the run log, the mod gets a zero): no machine in scope, the machine stopped, native mods stale, calls nested
//! too deep, an argument count other than the signature's, the hook busy (its dispatch is in progress further up), or the function is not in
//! the code loaded now (another level's overlay).
//!
//! [b107 E3] Where the strict pass misses, the entry is taken from the code table: `Table::build` (oracle `rec/mod.rs`) binds a hook point's
//! hand at every compiled function whose length and masked hash match, with no "after a return" rule, so a hook point whose function follows
//! a tail jump or data fires (and its dispatch can call the original) but the strict pass does not find it. `first_bound` looks only at
//! entries with a hand bound (`Table::has_hand`, a bit test per word) and checks the spec there: the place the hook's own hand fires,
//! without the every-word hash scan (about 0.1 s) that build 106 removed.

use super::binding::Sig;
use super::bridge::{self, Guard};
use super::cabi::Value;
use super::{funcs, hooks, native_host};
use ee_oracle::cpu::Cpu;
use ee_oracle::hs_reloc::Reloc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::collections::HashMap;
use std::sync::Mutex;

/// Per hook slot: the entry found, or the level word and code-table build at which the search failed (no new scan until either
/// changes). [b79] The build is part of a miss: R&C2's cold New Game changes the level word to 0 while the intro still runs the front
/// end's code, so the level-load prescan missed the level's functions and nothing searched again on Aranos (level word still 0) until
/// the next level; the Aranos overlay load rebuilds the table, which now voids the misses.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Found {
	At(u32),
	Missing(i32, u64),
	/// [b86 A2 m2] The level-load prescan's strict pass missed it (no every-word pass was run): `entry_in` repeats only the strict pass once,
	/// then caches a plain miss, so a between-fields call on a level without the function never costs the every-word scan.
	/// [b106 RVX3-B3] Every uncached case does that now, so the level word and build are not needed here.
	StrictMissing,
}

/// The first function start (after a `jr ra`) whose masked hash is the spec's: the strict half of `funcs::find_in`.
fn find_strict(words: &[u32], r: &Reloc) -> Option<u32> {
	let base = funcs::CODE_LO;
	let end = base + 4 * words.len() as u32;
	let at = |a: u32| words.get(((a - base) / 4) as usize).copied().unwrap_or(0);
	funcs::candidates(words, base, true).into_iter().find(|&a| a + r.len <= end && r.masked_hash_by(a, at) == r.mhash)
}

/// [b107 E3] The first entry in `lo..hi` (word steps) where the code table has a hand bound (`has_hand`) and the spec matches (`matches`):
/// where the hook point's own hand fires. Used only after the strict pass missed (see the module doc).
fn first_bound(lo: u32, hi: u32, has_hand: impl Fn(u32) -> bool, matches: impl Fn(u32) -> bool) -> Option<u32> {
	(lo..hi).step_by(4).find(|&a| has_hand(a) && matches(a))
}

/// Code-table builds seen (`rebuilt`, from mod.rs `layer_rebuilt`).
static BUILDS: AtomicU64 = AtomicU64::new(0);

/// A recompiled-function table was (re)built (an overlay load): misses found before it are searched again.
pub(super) fn rebuilt() {
	BUILDS.fetch_add(1, Ordering::Relaxed);
}

/// A cached miss still holds: same level word and no table build since.
fn miss_holds(miss: (i32, u64), level_word: i32, builds: u64) -> bool {
	miss == (level_word, builds)
}

static CACHE: Mutex<Option<HashMap<usize, Found>>> = Mutex::new(None);

/// Records the answer of the level-load prescan for hook slot `n` (prescan.rs).
pub(super) fn seed(n: usize, entry: Option<u32>, level_word: i32) {
	let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
	g.get_or_insert_with(HashMap::new).insert(n, entry.map_or(Found::Missing(level_word, BUILDS.load(Ordering::Relaxed)), Found::At));
}

/// Records that the prescan's strict pass did not find hook slot `n` (no every-word pass was run for it).
pub(super) fn seed_strict_miss(n: usize, _level_word: i32) {
	let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
	g.get_or_insert_with(HashMap::new).insert(n, Found::StrictMissing);
}

/// Refusals that need no machine state: the machine state is passed in so the rules can be tested.
pub fn refusal(stopped: bool, stale: bool, given: usize, wanted: usize) -> Option<&'static str> {
	if stopped {
		Some("the game machine has stopped")
	} else if stale {
		Some("native mods are switched off (a second game load)")
	} else if given != wanted {
		Some("wrong number of arguments for the hook's signature")
	} else {
		None
	}
}

/// The entry of the hook point's function in the code loaded now, using the cache of slot `n`. `strict` runs the strict pass
/// (`find_strict`) over the code words, `bound` the code-table pass (`first_bound`, only after a strict miss); `still_there` tells
/// whether a cached entry still matches the spec in the code now.
/// [b106 RVX3-B3] Between fields the every-word pass never runs (the level-load prescan gives hook points no every-word pass either):
/// a stale entry (another level's), a void miss or an unseeded slot cost one strict pass (and on its miss the code-table pass, [b107 E3]),
/// then the answer is cached (a miss per level word and table build). The every-word pass over 4 MB of code took about 0.1 s per slot
/// inside a mod's call (no budget can stop host code); the code-table pass is a bit test per word plus a hash only at bound entries.
fn entry_in(
	n: usize,
	level_word: i32,
	strict: impl FnOnce() -> Option<u32>,
	bound: impl FnOnce() -> Option<u32>,
	still_there: impl Fn(u32) -> bool,
) -> Option<u32> {
	let builds = BUILDS.load(Ordering::Relaxed);
	let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
	let cache = g.get_or_insert_with(HashMap::new);
	match cache.get(&n).copied() {
		Some(Found::At(e)) if still_there(e) => return Some(e),
		Some(Found::Missing(l, b)) if miss_holds((l, b), level_word, builds) => return None,
		_ => {}
	}
	// A prescan strict miss of this level (`StrictMissing`), a stale entry, a void miss or no entry: one strict pass now, and on a
	// strict miss the code-table pass ([b107 E3]: a hook bound at a start the strict pass does not take).
	let found = strict().or_else(bound);
	cache.insert(n, found.map_or(Found::Missing(level_word, builds), Found::At));
	found
}

/// The retail function of hook `n` with `args`, called between fields. Err: the reason (see the module doc).
pub fn call_between(c: &mut Cpu, n: usize, sig: &Sig, args: &[Value]) -> Result<Value, String> {
	let s = hooks::slot(n);
	let name = s.id.get().map_or("?", String::as_str);
	if let Some(why) = refusal(c.stop.is_some(), native_host::stale(), args.len(), sig.args.len()) {
		return Err(why.to_string());
	}
	native_host::depth_check()?;
	let Some(reloc) = s.reloc.get() else { return Err("the hook point has no relocation spec".into()) };
	let Some(_guard) = Guard::take(&s.guard) else { return Err(format!("hook {name} is busy (its dispatch is in progress)")) };
	let level = native_host::level_word(c);
	let strict = || funcs::with_code_words(c, |w| find_strict(w, reloc));
	let bound = || c.rec.as_deref().and_then(|t| first_bound(funcs::CODE_LO, funcs::CODE_HI, |a| t.has_hand(a), |a| reloc.matches(&c.mem, a)));
	let Some(entry) = entry_in(n, level, strict, bound, |e| reloc.matches(&c.mem, e)) else {
		return Err(format!("the function of hook {name} is not in the code loaded now"));
	};
	native_host::run_at(c, entry, |c| bridge::put_args(c, sig, args), |c| bridge::read_ret(c, sig.ret)).map_err(|why| format!("the function of hook {name} {why}"))
}

/// The host's `call_original` outside a hook dispatch: the value, or zero with the reason said once.
pub fn between_value(c: &mut Cpu, n: usize, sig: &Sig, args: &[Value]) -> Value {
	match call_between(c, n, sig, args) {
		Ok(v) => v,
		Err(why) => {
			native_host::say_once_by("original", native_host::text_key(n as u64, &why), || format!("call_original (hook {n}) refused: {why}"));
			Value::default()
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::cell::Cell;

	/// A code-table pass that must not run (the strict pass hit, or the answer is cached).
	fn no_bound() -> Option<u32> {
		panic!("the code-table pass runs only after a strict miss")
	}

	#[test]
	fn refusals_cover_a_stopped_machine_stale_mods_and_a_wrong_argument_count() {
		assert_eq!(refusal(false, false, 2, 2), None);
		assert!(refusal(true, false, 2, 2).unwrap().contains("stopped"));
		assert!(refusal(false, true, 2, 2).unwrap().contains("second game load"));
		assert!(refusal(false, false, 1, 2).unwrap().contains("number of arguments"));
		assert!(refusal(false, false, 0, 1).is_some());
		// A stopped machine is reported before the other reasons.
		assert!(refusal(true, true, 9, 1).unwrap().contains("stopped"));
	}

	#[test]
	fn a_missing_function_is_searched_once_per_level_and_a_found_one_is_kept_while_it_matches() {
		// Slots 250.. are unused by other tests (the cache is process-wide).
		let scans = Cell::new(0);
		let miss = || {
			scans.set(scans.get() + 1);
			None
		};
		assert_eq!(entry_in(251, 3, miss, || None, |_| true), None);
		assert_eq!(scans.get(), 1);
		// Same level: no new scan.
		assert_eq!(entry_in(251, 3, || panic!("must not scan again"), no_bound, |_| true), None);
		// Another level: scanned again.
		assert_eq!(entry_in(251, 4, miss, || None, |_| true), None);
		assert_eq!(scans.get(), 2);
		// Found: kept while it still matches, no scan.
		assert_eq!(entry_in(251, 5, || Some(0x10_0040), no_bound, |_| true), Some(0x10_0040));
		assert_eq!(entry_in(251, 5, || panic!("a matching entry needs no scan"), no_bound, |e| e == 0x10_0040), Some(0x10_0040));
	}

	/// [b86 A2 m2] A prescan strict miss costs one strict pass on the first call of the level, then a plain cached miss.
	#[test]
	fn a_strict_miss_is_repeated_as_a_strict_pass_once_then_cached() {
		let scans = Cell::new(0);
		let miss = || {
			scans.set(scans.get() + 1);
			None
		};
		seed_strict_miss(252, 3);
		assert_eq!(entry_in(252, 3, miss, || None, |_| true), None);
		assert_eq!(scans.get(), 1);
		assert_eq!(entry_in(252, 3, || panic!("must not scan again"), no_bound, |_| true), None);
	}

	/// [b106 RVX3-B3] An entry of another level (no longer matching) costs one strict pass, whose answer (hit or miss) is cached.
	#[test]
	fn a_stale_entry_costs_one_strict_pass_and_its_answer_is_cached() {
		let scans = Cell::new(0);
		seed(253, Some(0x10_0100), 3);
		let moved = || {
			scans.set(scans.get() + 1);
			Some(0x10_0200)
		};
		assert_eq!(entry_in(253, 4, moved, no_bound, |e| e == 0x10_0200), Some(0x10_0200));
		assert_eq!(entry_in(253, 4, || panic!("cached"), no_bound, |e| e == 0x10_0200), Some(0x10_0200));
		assert_eq!(scans.get(), 1);
		// Stale again, and the strict pass misses: a plain miss for this level word.
		assert_eq!(entry_in(253, 5, || None, || None, |_| false), None);
		assert_eq!(entry_in(253, 5, || panic!("the miss is cached"), no_bound, |_| false), None);
	}

	/// The strict pass takes only starts after a `jr ra` (+ delay slot, up to three pad words): a match elsewhere is not looked at.
	#[test]
	fn the_strict_pass_finds_only_starts_after_a_return() {
		const JR_RA: u32 = 0x03e0_0008;
		// The spec hashes 4 words at its entry with no mask; the same body at word 1 (no return before it) and at word 6 (after one).
		let body = [0x2400_0001u32, 0x2400_0002, 0x2400_0003, 0x2400_0004];
		let mut words = vec![0u32; 12];
		words[1..5].copy_from_slice(&body);
		words[4] = JR_RA; // the first copy ends in a return (its last word differs from the body)
		words[6..10].copy_from_slice(&body);
		let base = funcs::CODE_LO;
		let at = |a: u32| words.get(((a - base) / 4) as usize).copied().unwrap_or(0);
		let probe = Reloc::parse("reloc t entry 0x0 len 0x10\n").unwrap();
		let reloc = Reloc::parse(&format!("reloc t entry 0x0 len 0x10\nmhash {:#x}\n", probe.masked_hash_by(base + 24, at))).unwrap();
		assert_eq!(find_strict(&words, &reloc), Some(base + 24));
		// Only the copy at word 1 matches (no return before it): the strict pass does not find it.
		let mut only_loose = words.clone();
		only_loose[6..10].fill(0);
		only_loose[1..5].copy_from_slice(&body);
		assert_eq!(find_strict(&only_loose, &reloc), None);
		assert_eq!(funcs::find_in(&only_loose, base, &reloc), Some(base + 4));
	}

	/// [b107 E3, RV106 A m1] A hook bound at a start the strict pass does not take (after a tail jump): the code-table pass finds it after
	/// the strict miss, also for a slot the level-load prescan seeded as a strict miss; the answer is cached like a strict hit.
	#[test]
	fn a_strict_miss_takes_the_entry_where_the_hook_hand_is_bound() {
		seed_strict_miss(254, 3);
		let runs = Cell::new(0);
		let bound = || {
			runs.set(runs.get() + 1);
			Some(0x10_0300)
		};
		assert_eq!(entry_in(254, 3, || None, bound, |e| e == 0x10_0300), Some(0x10_0300));
		assert_eq!(entry_in(254, 3, || panic!("cached"), no_bound, |e| e == 0x10_0300), Some(0x10_0300));
		assert_eq!(runs.get(), 1);
		// Unseeded slot: the same order (strict first, the code table only after its miss).
		assert_eq!(entry_in(255, 3, || Some(0x10_0400), no_bound, |_| true), Some(0x10_0400));
		// Both miss: a plain miss for this level word and build, no pass again.
		assert_eq!(entry_in(256, 3, || None, || None, |_| true), None);
		assert_eq!(entry_in(256, 3, || panic!("cached"), no_bound, |_| true), None);
	}

	/// [b107 E3] Only entries with a hand bound are checked against the spec, in address order, inside the code range.
	#[test]
	fn first_bound_checks_the_spec_only_where_a_hand_is_bound() {
		let bound = [0x10_0010u32, 0x10_0020, 0x10_0030];
		let checked = Cell::new(0);
		let matches = |a: u32| {
			checked.set(checked.get() + 1);
			a == 0x10_0020 || a == 0x10_0030
		};
		assert_eq!(first_bound(0x10_0000, 0x10_0100, |a| bound.contains(&a), matches), Some(0x10_0020));
		assert_eq!(checked.get(), 2, "the spec is checked only at bound entries, up to the first match");
		// A matching code with no hand bound is not taken; the range end is exclusive.
		assert_eq!(first_bound(0x10_0000, 0x10_0100, |_| false, |_| true), None);
		assert_eq!(first_bound(0x10_0000, 0x10_0020, |a| bound.contains(&a), |a| a == 0x10_0020), None);
	}

	/// [b106 RVX3-N2] The refusal lines' once-keys need no String per call; the text is built only the first time.
	#[test]
	fn say_once_by_says_each_tag_and_number_once() {
		assert!(native_host::say_once_by("r3 test", 1, || "first".into()));
		assert!(!native_host::say_once_by("r3 test", 1, || panic!("the text is built only the first time")));
		assert!(native_host::say_once_by("r3 test", 2, || "second".into()));
		assert_ne!(native_host::text_key(1, "x"), native_host::text_key(1, "y"));
		assert_ne!(native_host::text_key(1, "x"), native_host::text_key(2, "x"));
	}

	#[test]
	fn a_miss_holds_only_for_its_level_word_and_table_build() {
		assert!(miss_holds((0, 7), 0, 7));
		// [b79] the Aranos overlay load rebuilt the table under the same level word 0: search again
		assert!(!miss_holds((0, 7), 0, 8));
		assert!(!miss_holds((0, 7), 1, 7));
	}
}
