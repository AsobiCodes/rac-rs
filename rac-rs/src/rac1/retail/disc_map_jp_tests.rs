//! Japan address map (disc_map_jp.rs) rows proven by the JP address audit (scratch_jp/rc1/handoff_ADDR2.md, ADDR3.md): each
//! expected value is the JP twin of the PAL address in that level, read from the two discs (code that forms the address, the
//! words stored there, or pointers to it; rc1/tools/addr_proof_jp.py, twincheck_jp.py, ptrfacts_jp.py). `jp()` is the running
//! disc: these read the tables the way `va_level` does on Japan; a test that needs `va` itself runs it through
//! `disc::tests::as_jp` (a `#[cfg(test)]` thread-local seam, [JP b19 N]).

use super::disc::{jp_core, map_kind};
use super::disc_map_jp as j;

fn at(level: usize, pal: u32) -> u32 {
	map_kind(j::LEVELS[level], pal).0
}

#[test]
fn jp_ocean_gap_moves_by_0x100_in_every_level() {
	// ocean.rs `GAP` (PAL / USA path only) and the boot-overlay data after it: +0x100 in all 19 levels [C].
	for l in 0..19 {
		assert_eq!(at(l, 0x164000), 0x164100, "level {l}");
	}
}

#[test]
fn jp_fixed_rows_of_the_audit() {
	// round 1 (handoff_ADDR2.md "Remaining 4"): noise folds and dropped order artefacts [C]
	assert_eq!(at(0, 0x1d0260), 0x1d09e0);
	assert_eq!(at(0, 0x1c3200), 0x1c3380);
	assert_eq!(at(14, 0x1f9d38), 0x1fa500);
	// free_water.rs (Hoven): all its tables +1984 [C]
	assert_eq!(at(12, 0x2089b0), 0x209170);
	// Kalebo: PAL stores 0x162198 / 0x1621a0 / 0x1621b0 / 0x1621b4, JP only 0x162298 / 0x1622a0 / 0x1622b0 (15 votes for 0x1621b4)
	assert_eq!(at(16, 0x1621b4), 0x1622b0);
	// core: the biased table base stays +0x300
	assert_eq!(jp_core(0x11c178).0, 0x11c478);
}

#[test]
fn jp_fleet_water_slots_are_plus_0x100() {
	// queue_fxa.rs WATER_FN is read on level 17 only (FLEET_LEVEL): there every slot word is PAL + 0x100 [C: addr_proof votes
	// L17 0x162190..0x1621dc]; the Kalebo store difference above is another level's code.
	for pal in [0x162190, 0x162194, 0x1621b0, 0x1621b4, 0x1621b8, 0x1621bc, 0x1621c8, 0x1621e0, 0x1621e8] {
		assert_eq!(at(17, pal), pal + 0x100, "{pal:#x}");
	}
}

#[test]
fn jp_novalis_strip_tables() {
	// strips.rs / queue_q1.rs STRIP_FN read on Novalis (va_level(1, ..)): the tables and the environment pass tables [C: the JP
	// words there are the PAL words mapped, pointers included]
	assert_eq!(at(1, 0x1fbb80), 0x1fc340);
	assert_eq!(at(1, 0x1e2ec0), 0x1e36a0);
	assert_eq!(at(1, 0x1e3280), 0x1e3a60);
	assert_eq!(at(1, 0x202c80), 0x203440);
	assert_eq!(at(1, 0x202da0), 0x203560);
	assert_eq!(at(1, 0x208008), 0x2087c8);
	assert_eq!(at(1, 0x208038), 0x2087f8);
	assert_eq!(at(1, 0x208050), 0x208810);
}

#[test]
fn jp_pointer_fact_runs() {
	// round 5 (handoff_ADDR4.md step 3, jpmap_refine.py --ptr-facts): each run of JP words that point into these PAL ranges +d
	// (rc1/out/ptrfacts.tsv MAP_DIFF, first and last fact of each run) [C]
	for (l, lo, hi, d) in [
		(1, 0x2058d0, 0x207ea4, 1984),
		(6, 0x2f968c, 0x2fa22c, 9796),
		(11, 0x208050, 0x20ff6c, 1984),
		(12, 0x1ee6e0, 0x1f3e44, 1984),
		(12, 0x200180, 0x2057c4, 1984),
		(14, 0x1ee680, 0x1f3ff4, 1984),
	] {
		assert_eq!(at(l, lo), lo + d, "level {l} {lo:#x}");
		assert_eq!(at(l, hi), hi + d, "level {l} {hi:#x}");
	}
	// L6 around the run: the image words pin the cuts (pin_best), the rest of the segment stays +9792
	assert_eq!(at(6, 0x2f9630), 0x2f9630 + 9792);
	assert_eq!(at(6, 0x2fa248), 0x2fa248 + 9792);
	// heads before a run keep the old answer and are kind 4 (no deciding image word; the VA trace logs a lookup there)
	for (l, pal) in [(1, 0x2058b0), (11, 0x207f80), (12, 0x1ee628), (12, 0x200008), (14, 0x1ee628)] {
		assert_eq!(map_kind(j::LEVELS[l], pal), (pal, 4), "level {l} {pal:#x}");
	}
	// tails after a run: kind 4, the lower side d = 1984 (no traced lookup lands there: noref_k4_jp.py --trace)
	for (l, pal) in [(1, 0x207ea8), (11, 0x20ff70), (12, 0x1f3e48), (12, 0x205868)] {
		assert_eq!(map_kind(j::LEVELS[l], pal), (pal + 1984, 4), "level {l} {pal:#x}");
	}
}

#[test]
fn jp_drek_boss_pointer_is_plus_0x100() {
	// trophies.rs BOSS (0x13f928): PAL Drek update FUN_002f2520 stores it at PAL 0x2f5574; the JP twin (0x2f7c5c) forms 0x13fa28 and
	// the function is the same code apart from relocated calls (b18\T\drek_scan.py, drek_cmp.py) [C].
	// BOSS is below the overlay part: `va` maps it by the core table (`traced` -> `jp_core`) in every level; `map_kind`
	// (the level tables, `at`) leaves core addresses as they are by design.
	assert_eq!(jp_core(0x13f928).0, 0x13fa28);
	assert_eq!(at(0, 0x13f928), 0x13f928);
	// [JP b19 N, review B18 A n7] and the address the achievement reads: `va` on a Japan thread (test seam `disc::tests::as_jp`)
	// in every scope answers the core table's +0x100, whichever level overlay is in RAM.
	assert_eq!(super::disc::tests::as_jp(|| super::disc::va(0x13f928u32)), 0x13fa28);
	assert_eq!(super::disc::tests::as_jp(|| super::disc::va_level(18, 0x13f928)), 0x13fa28);
}
