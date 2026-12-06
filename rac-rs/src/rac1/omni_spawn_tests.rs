use super::*;
use Slot::{Beyond as T, Busy as B, Free as F};

#[test]
fn the_lowest_run_is_found() {
	assert_eq!(find_run(&[B, F, B, F, F, T, T], 2), Some((3, false)));
	assert_eq!(find_run(&[B, F, B, F, T, T, T], 2), Some((3, true)));
	assert_eq!(find_run(&[B, F, B, T, T], 1), Some((1, false)));
	assert_eq!(find_run(&[B, B, T, T], 2), None, "a run at the tail needs a slot after it for the new tail");
	assert_eq!(find_run(&[B, B, T, T, T], 2), Some((2, true)));
	assert_eq!(find_run(&[F, F, F], 0), None);
	assert_eq!(find_run(&[B, B], 1), None);
	assert_eq!(free_after(&[B, F, T, T], 2), 1);
	assert_eq!(free_after(&[B, B], 1), 0);
}

#[test]
fn rebase_moves_only_words_into_the_original() {
	let (sp, size, cp, s, c) = (0x1a0000, 0x100, 0x1b0000, 0x300000, 0x310000);
	assert_eq!(rebase(0x1a0010, sp, size, cp, s, c), 0x1b0010);
	assert_eq!(rebase(0x1a0100, sp, size, cp, s, c), 0x1a0100, "one past the pvar stays");
	assert_eq!(rebase(0x3000fc, sp, size, cp, s, c), 0x3100fc);
	assert_eq!(rebase(0x300100, sp, size, cp, s, c), 0x300100);
	assert_eq!(rebase(0x3f800000, sp, size, cp, s, c), 0x3f800000);
	assert_eq!(slots_for(0x80), 1);
	assert_eq!(slots_for(0x81), 2);
	assert_eq!(slots_for(0), 1);
}

#[test]
fn refuse_rules() {
	let ok = SrcInfo { state: 1, kind: 5, flags: 0x1020, health: Some(4.0), mission: 0xff, row: Pair::NotRead, snapshot: Pair::NotRead, class: 300, usa: false };
	assert_eq!(refuse_reason(&ok), None);
	assert!(refuse_reason(&SrcInfo { health: Some(40.0), ..ok }).unwrap().contains("boss"));
	assert!(refuse_reason(&SrcInfo { health: Some(0.0), ..ok }).is_some());
	assert!(refuse_reason(&SrcInfo { health: None, ..ok }).is_some());
	assert!(refuse_reason(&SrcInfo { class: 455, ..ok }).is_some());
	assert!(refuse_reason(&SrcInfo { kind: 2, ..ok }).is_some());
	assert!(refuse_reason(&SrcInfo { flags: 0x20, ..ok }).is_some());
	assert!(refuse_reason(&SrcInfo { state: 0xfe, ..ok }).is_some());
}

#[test]
fn a_gone_copy_frees_only_the_slots_its_own_stamp_names() {
	// [b106] RV105 S1 M1: after a quick load slot 12 is held for copy A (slot 10), while a stale entry says copy B (slot 11) held it.
	let base = 0x1000u32;
	let slot = |i: u32| base + i * SLOT;
	let mut ram = vec![0u8; (base + 16 * SLOT) as usize];
	for i in [11, 12] {
		w(&mut ram, slot(i) + 0x20, &[0xfe]);
		w(&mut ram, slot(i) + 0x38, &held_stamp(slot(10)).to_le_bytes());
	}
	let b = Copy { slot: slot(11), class: 300, k: 2, level: 3, start: base };
	free_held(&mut ram, &b);
	assert_eq!(r64(&ram, slot(12) + 0x38), Some(held_stamp(slot(10))), "A's held slot stays held");
	let a = Copy { slot: slot(10), class: 300, k: 3, level: 3, start: base };
	free_held(&mut ram, &a);
	assert_eq!(r64(&ram, slot(11) + 0x38), Some(0));
	assert_eq!(r64(&ram, slot(12) + 0x38), Some(0));
	assert!(held_stamp(0x1fff_ff00) > u64::from(u32::MAX) << 31, "never due for any frame count");
	assert_ne!(held_stamp(slot(10)), held_stamp(slot(11)));
}

/// [b106 AMF2b] A RAM image with level `level`'s mission row `row` and its byte 0xff = `past`.
fn rows_ram(level: i32, row: [u8; 16], past: u8) -> Vec<u8> {
	let mut ram = vec![0u8; 0x16_0000];
	let base = MISSION_ROWS + level as u32 * 16;
	w(&mut ram, base, &row);
	w(&mut ram, base + 0xff, &[past]);
	ram
}

#[test]
fn rule1_a_slot_enemy_is_copied_only_while_the_copy_reads_the_same_mission_byte() {
	// Kerwan 3_0086: row[1] = 0xff, row[0] = 0, row[0xff] = 0.
	let mut row = [0u8; 16];
	row[1] = 0xff;
	let ram = rows_ram(3, row, 0);
	assert_eq!(mission_pairs(&ram, 3, false, 0), (Pair::Bytes(0, 0), Pair::NotRead));
	assert_eq!(mission_pairs(&ram, 3, false, 1), (Pair::Bytes(0xff, 0), Pair::NotRead));
	assert_eq!(mission_pairs(&ram, 3, false, 0xff), (Pair::NotRead, Pair::NotRead), "slot 0xff reads nothing of its own");
	let ok = SrcInfo { state: 1, kind: 5, flags: 0x1020, health: Some(4.0), mission: 0, row: Pair::Bytes(0, 0), snapshot: Pair::NotRead, class: 574, usa: false };
	assert_eq!(refuse_reason(&ok), None, "equal bytes: admitted");
	// [b107 C5] row[1] = 0xff (mission done): PAL admits it under rule A (the copy keeps slot 1), USA still refuses.
	assert_eq!(refuse_reason(&SrcInfo { mission: 1, row: Pair::Bytes(0xff, 0), ..ok }), None);
	assert!(refuse_reason(&SrcInfo { mission: 1, row: Pair::Bytes(0xff, 0), usa: true, ..ok }).unwrap().contains("mission state differs"));
	// Rilgar 5_0216: row[0xff] lies in the uid bitmap (0xfe there).
	assert!(refuse_reason(&SrcInfo { row: Pair::Bytes(0, 0xfe), ..ok }).is_some());
	// Both 0xff: code that skips the row for slot 0xff would take the "not done" way for a copy with slot 0xff: refused on USA; on PAL the
	// copy keeps the slot (rule A) and is admitted.
	assert!(refuse_reason(&SrcInfo { row: Pair::Bytes(0xff, 0xff), usa: true, ..ok }).is_some());
	assert_eq!(copy_slot(&SrcInfo { row: Pair::Bytes(0xff, 0xff), ..ok }), 0);
	// A level the table does not cover.
	assert_eq!(mission_pairs(&ram, -1, false, 2).0, Pair::Unknown);
	assert_eq!(mission_pairs(&ram, 19, false, 2).0, Pair::Unknown);
	assert!(refuse_reason(&SrcInfo { row: Pair::Unknown, ..ok }).unwrap().contains("unknown"));
}

#[test]
fn rule2_persistence_slot_0xfe_is_admitted_and_the_copy_gets_it() {
	// Rilgar 133: +0xb0 0xff, +0xb1 0xfe. The record rules no longer read +0xb1.
	let ok = SrcInfo { state: 1, kind: 5, flags: 0x1020, health: Some(2.0), mission: 0xff, row: Pair::NotRead, snapshot: Pair::NotRead, class: 133, usa: false };
	assert_eq!(refuse_reason(&ok), None);
	let mut ram = vec![0x55u8; 0x400];
	mark_copy(&mut ram, 0x100, copy_slot(&ok));
	assert_eq!(&ram[0x1b0..0x1b4], &[0xff, 0xfe, 0xff, 0xff], "+0xb0 0xff, +0xb1 0xfe, uid -1");
	assert_eq!(ram[0x121], 0xff, "group");
	assert_eq!(ram[0x1af], 0x55);
	assert_eq!(ram[0x1b4], 0x55);
}

#[test]
fn rule3_umbris_snapshot_is_compared_on_pal_and_refused_on_usa() {
	let mut ram = rows_ram(UMBRIS, [0u8; 16], 0);
	// 7_0307: snapshot all zero, byte 0xff = 0 (text padding after it).
	assert_eq!(mission_pairs(&ram, UMBRIS, false, 4), (Pair::Bytes(0, 0), Pair::Bytes(0, 0)));
	let ok = SrcInfo { state: 1, kind: 5, flags: 0x1020, health: Some(1.0), mission: 4, row: Pair::Bytes(0, 0), snapshot: Pair::Bytes(0, 0), class: 1110, usa: false };
	assert_eq!(refuse_reason(&ok), None);
	w(&mut ram, UMBRIS_SNAPSHOT_PAL + 4, &[0xff]);
	let (row, snap) = mission_pairs(&ram, UMBRIS, false, 4);
	assert_eq!(snap, Pair::Bytes(0xff, 0));
	assert!(refuse_reason(&SrcInfo { row, snapshot: snap, ..ok }).unwrap().contains("Umbris"));
	assert_eq!(mission_pairs(&ram, UMBRIS, true, 4).1, Pair::Unknown, "USA: address unknown");
	assert!(refuse_reason(&SrcInfo { snapshot: Pair::Unknown, ..ok }).is_some());
	assert_eq!(mission_pairs(&ram, UMBRIS, true, 0xff).1, Pair::NotRead, "slot 0xff enemies stay admitted on USA Umbris");
	assert_eq!(mission_pairs(&ram, 6, false, 4).1, Pair::NotRead, "other levels: no snapshot rule");
}

#[test]
fn rule5_the_copy_keeps_retails_low_pool_line() {
	assert_eq!(MIN_FREE_AFTER, 0x32);
	let mut sl = vec![B; 4];
	sl.extend(std::iter::repeat_n(T, 52));
	let (_, _) = find_run(&sl, 2).unwrap();
	assert_eq!(free_after(&sl, 2), 50, "50 left: allowed");
	assert!(free_after(&sl, 3) < MIN_FREE_AFTER, "49 left: refused");
}

/// A live slot-0 Rilgar enemy at 0x1000 with the given update function, row[0] = 0 and row[0xff] = 0xfe (the uid kill bitmap).
fn rilgar_enemy(update_fn: u32) -> Vec<u8> {
	let mut ram = rows_ram(5, [0u8; 16], 0xfe);
	let m = 0x1000usize;
	w(&mut ram, m as u32 + 0x78, &0x2000u32.to_le_bytes());
	w(&mut ram, 0x2000, &0x3000u32.to_le_bytes());
	w(&mut ram, 0x3000, &2.0f32.to_le_bytes());
	w(&mut ram, m as u32 + 0x24, &0x4000u32.to_le_bytes());
	w(&mut ram, 0x4046, &5u16.to_le_bytes());
	w(&mut ram, m as u32 + 0x20, &[1]);
	w(&mut ram, m as u32 + 0x34, &0x1020u16.to_le_bytes());
	w(&mut ram, m as u32 + 0xa6, &572u16.to_le_bytes());
	w(&mut ram, m as u32 + 0xb0, &[0]);
	w(&mut ram, m as u32 + 0x74, &update_fn.to_le_bytes());
	ram
}

#[test]
fn rilgar_pal_proven_update_fns_are_admitted() {
	for f in [0x2fe680u32, 0x3018d8, 0x303cb0] {
		let s = info(&rilgar_enemy(f), 0x1000, 5, false).unwrap();
		assert_eq!((s.row, s.snapshot), (Pair::NotRead, Pair::NotRead));
		assert_eq!(refuse_reason(&s), None, "PAL Rilgar {f:#x}");
	}
}

#[test]
fn rilgar_pal_other_update_fn_is_refused() {
	let s = info(&rilgar_enemy(0x2cf670), 0x1000, 5, false).unwrap();
	assert_eq!(s.row, Pair::Bytes(0, 0xfe));
	assert!(refuse_reason(&s).is_some());
}

#[test]
fn rilgar_usa_proven_update_fn_is_still_refused() {
	let s = info(&rilgar_enemy(0x2fe680), 0x1000, 5, true).unwrap();
	assert_eq!(s.row, Pair::Bytes(0, 0xfe));
	assert!(refuse_reason(&s).is_some());
}

/// Placed records of one class each (classes 1, 2, 3, ...).
fn own_classes(pvars: &[u32]) -> Vec<(u32, u16)> {
	pvars.iter().enumerate().map(|(i, &q)| (q, i as u16 + 1)).collect()
}

#[test]
fn layout_sizes_are_the_distance_to_the_next_placed_pvar() {
	// Array order, dead / pvar-less records (0) skipped, the last one unknown (its class has no other record).
	let sz = layout_sizes(&own_classes(&[0x3b0000, 0, 0x3b0110, 0x3b0110 + 0x40, 0, 0x3b0200])).unwrap().sizes;
	assert_eq!(sz.get(&0x3b0000), Some(&0x110));
	assert_eq!(sz.get(&0x3b0110), Some(&0x40));
	assert_eq!(sz.get(&0x3b0150), Some(&0xb0));
	assert_eq!(sz.get(&0x3b0200), None, "the last placed pvar has no successor");
	assert_eq!(sz.len(), 3);
	// No alignment between mobys: odd sizes are kept as they are.
	assert_eq!(layout_sizes(&own_classes(&[0x1000, 0x1004, 0x1007])).unwrap().sizes.get(&0x1004), Some(&3));
	// Over SIZE_MAX: left out, the rest stays.
	let big = layout_sizes(&own_classes(&[0x1000, 0x1000 + SIZE_MAX + 4, 0x1000 + SIZE_MAX + 0x84])).unwrap().sizes;
	assert_eq!(big.get(&0x1000), None);
	assert_eq!(big.get(&(0x1000 + SIZE_MAX + 4)), Some(&0x80));
	assert!(layout_sizes(&[]).unwrap().sizes.is_empty());
	assert!(layout_sizes(&own_classes(&[0, 0x2000, 0])).unwrap().sizes.is_empty(), "one pvar: unknown");
}

#[test]
fn layout_sizes_refuse_a_level_whose_pvars_do_not_rise() {
	assert!(layout_sizes(&own_classes(&[0x3000, 0x2000, 0x4000])).unwrap_err().contains("not rising"));
	assert!(layout_sizes(&own_classes(&[0x3000, 0, 0x3000])).is_err(), "equal = not strictly rising");
	assert!(layout_sizes(&own_classes(&[0x1000, 0x2000, 0x1800, 0x3000])).is_err(), "one step back anywhere refuses the whole level");
}

#[test]
fn m1_a_class_whose_layout_sizes_disagree_is_refused() {
	// RV107_B m1: A (class 10, real 0x200) at 0x1000, B (class 20) rewritten 0x1200 -> 0x1080 inside A's block: the sequence still rises
	// and A's layout size comes out 0x80. A's sibling A2 has the true 0x200, so class 10 has two sizes: refused.
	let placed = [(0x1000, 10), (0x1080, 20), (0x1300, 10), (0x1500, 30), (0x1600, 20)];
	let l = layout_sizes(&placed).unwrap();
	assert_eq!(l.split, vec![(10, vec![0x80, 0x200])]);
	assert!(pvar_size(&l, 0x1000, 10).unwrap_err().contains("class 10: placed pvar sizes disagree (0x80, 0x200)"));
	assert!(pvar_size(&l, 0x1300, 10).is_err(), "every record of the class, the correct-looking one too");
	// Class 20's only layout size (B 0x280) is ended by A2's +0x78 (class 10, split): not trusted, so B and the last B2 stay unknown.
	assert_eq!(pvar_size(&l, 0x1080, 20).unwrap_err(), "pvar size unknown");
	assert_eq!(pvar_size(&l, 0x1600, 20).unwrap_err(), "pvar size unknown");
	// Class 30 (0x100, ended by B2 of the unsplit class 20) keeps its size.
	assert_eq!(pvar_size(&l, 0x1500, 30), Ok(0x100));
}

#[test]
fn m1_a_record_of_a_class_seen_once_next_to_a_split_class_is_not_trusted() {
	// A seen once (class 10): its layout size is ended by B (class 20), whose sizes disagree (0x280 / 0x100): A unknown, B refused.
	let placed = [(0x1000, 10), (0x1080, 20), (0x1300, 30), (0x1380, 20), (0x1480, 40), (0x1500, 40)];
	let l = layout_sizes(&placed).unwrap();
	assert_eq!(l.split, vec![(20, vec![0x100, 0x280])]);
	assert_eq!(pvar_size(&l, 0x1000, 10).unwrap_err(), "pvar size unknown");
	assert!(pvar_size(&l, 0x1080, 20).unwrap_err().contains("disagree"));
	// Class 30 (0x80, ended by class 20): not trusted either. Class 40 agrees (0x80), the last one gets it.
	assert!(pvar_size(&l, 0x1300, 30).is_err());
	assert_eq!((pvar_size(&l, 0x1480, 40), pvar_size(&l, 0x1500, 40)), (Ok(0x80), Ok(0x80)));
	// A trusted size of the same class elsewhere is the class's size for an untrusted record too.
	let placed = [(0x1000, 10), (0x1080, 20), (0x1300, 20), (0x1400, 10), (0x1480, 50)];
	let l = layout_sizes(&placed).unwrap();
	assert_eq!(l.split, vec![(20, vec![0x100, 0x280])]);
	assert_eq!(pvar_size(&l, 0x1000, 10), Ok(0x80), "A's own size is ended by class 20 (split), A2's by class 50: 0x80 trusted");
}

#[test]
fn layout_sizes_agree_per_class_as_in_retail_data() {
	// Every class one size (49 PAL save states): nothing split, each record its own layout size.
	let placed = [(0x1000, 572), (0x1110, 572), (0x1220, 1818), (0x12f0, 572), (0x1400, 500)];
	let l = layout_sizes(&placed).unwrap();
	assert!(l.split.is_empty());
	assert_eq!(l.sizes.get(&0x1000), Some(&0x110));
	assert_eq!(l.sizes.get(&0x12f0), Some(&0x110));
	assert_eq!(l.sizes.get(&0x1220), Some(&0xd0), "Novalis 1_0016: class 1818 0xd0 = its pvar table entry");
	assert_eq!(l.sizes.get(&0x1400), None, "the last one: class 500 has no other record");
}

#[test]
fn m2_the_last_placed_pvar_takes_its_class_size() {
	// RV107_B m2: the last placed pvar has no successor; its class's other records give its size (Veldin 0_0001: class 1564 0x80 = table).
	let placed = [(0x1000, 5), (0x1100, 1564), (0x1180, 5), (0x1280, 1564)];
	let l = layout_sizes(&placed).unwrap();
	assert_eq!(l.sizes.get(&0x1280), Some(&0x80));
	assert_eq!(pvar_size(&l, 0x1280, 1564), Ok(0x80));
	// Only when the class agrees: a split class gives its last record nothing.
	let placed = [(0x1000, 5), (0x1100, 6), (0x1180, 5), (0x1200, 6), (0x1280, 5)];
	let l = layout_sizes(&placed).unwrap();
	assert_eq!(l.split, vec![(5, vec![0x80, 0x100])]);
	assert!(pvar_size(&l, 0x1280, 5).is_err(), "the last record of a split class is refused");
}

/// RAM with live mobys at `mobys` (state 1) whose pvar pointers are `pvars`.
fn named_ram(mobys: &[(u32, u32)]) -> Vec<u8> {
	let mut ram = vec![0u8; 0x40000];
	for &(m, q) in mobys {
		w(&mut ram, m + 0x20, &[1]);
		w(&mut ram, m + 0x78, &q.to_le_bytes());
	}
	ram
}

#[test]
fn m2_the_named_by_check_reads_a_sizeless_last_pvar_past_0x80() {
	// src 0x1000 (pvar 0x10000); a manager 0x1100 is the last placed record (pvar 0x10200, its class seen once: no size) and names src at
	// +0x100. b107 read 0x80 bytes of it and missed this.
	let (src, mgr) = (0x1000u32, 0x1100u32);
	let mut ram = named_ram(&[(src, 0x10000), (mgr, 0x10200)]);
	w(&mut ram, 0x10200 + 0x100, &src.to_le_bytes());
	let l = layout_sizes(&[(0x10000, 572), (0x10200, 1818)]).unwrap();
	assert_eq!(l.sizes.get(&0x10200), None);
	let live = [src, mgr];
	assert_eq!(named_by(&ram, src, &live, 0x2000, &l.sizes, |_| PVAR_SLOT), Some(mgr));
	// With a size it reads that size only: a word past it is another moby's pvar.
	let mut sizes = l.sizes.clone();
	sizes.insert(0x10200, 0x80);
	assert_eq!(named_by(&ram, src, &live, 0x2000, &sizes, |_| PVAR_SLOT), None);
	sizes.insert(0x10200, 0x104);
	assert_eq!(named_by(&ram, src, &live, 0x2000, &sizes, |_| PVAR_SLOT), Some(mgr));
	// A pool moby (at or past the pool start) is read for its held bytes; src itself is never its own namer.
	let pool = 0x1100;
	assert_eq!(named_by(&ram, src, &live, pool, &sizes, |_| 0x80), None);
	assert_eq!(named_by(&ram, src, &live, pool, &sizes, |_| 0x180), Some(mgr));
	w(&mut ram, 0x10000 + 4, &src.to_le_bytes());
	assert_eq!(named_by(&ram, src, &[src], 0x2000, &sizes, |_| 0x80), None);
	// A sizeless pvar near the end of RAM is read up to the end, not past it.
	let mut ram = named_ram(&[(src, 0x10000), (mgr, 0x3fff0)]);
	w(&mut ram, 0x3fffc, &src.to_le_bytes());
	assert_eq!(named_by(&ram, src, &live, 0x2000, &HashMap::new(), |_| PVAR_SLOT), Some(mgr));
}

/// A live Kerwan (level 3) enemy of mission slot 1 at 0x1000 whose row byte row[1] is 0xff (3_0086: row ff ff ff 00.., row[0xff] = 0).
fn kerwan_done_enemy() -> Vec<u8> {
	let mut row = [0u8; 16];
	row[..3].copy_from_slice(&[0xff; 3]);
	let mut ram = rows_ram(3, row, 0);
	let m = 0x1000u32;
	w(&mut ram, m + 0x78, &0x2000u32.to_le_bytes());
	w(&mut ram, 0x2000, &0x3000u32.to_le_bytes());
	w(&mut ram, 0x3000, &2.0f32.to_le_bytes());
	w(&mut ram, m + 0x24, &0x4000u32.to_le_bytes());
	w(&mut ram, 0x4046, &5u16.to_le_bytes());
	w(&mut ram, m + 0x20, &[1]);
	w(&mut ram, m + 0x34, &0x1020u16.to_le_bytes());
	w(&mut ram, m + 0xa6, &573u16.to_le_bytes());
	w(&mut ram, m + 0xb0, &[1]);
	w(&mut ram, m + 0x74, &0x2c54e8u32.to_le_bytes());
	ram
}

#[test]
fn rule_a_pal_copy_of_a_done_slot_enemy_keeps_the_slot() {
	let ram = kerwan_done_enemy();
	let s = info(&ram, 0x1000, 3, false).unwrap();
	assert_eq!(s.row, Pair::Bytes(0xff, 0));
	assert_eq!(refuse_reason(&s), None, "PAL: admitted under rule A");
	assert_eq!(copy_slot(&s), 1, "the copy keeps the original's slot");
	let mut out = vec![0x55u8; 0x400];
	mark_copy(&mut out, 0x100, copy_slot(&s));
	assert_eq!(&out[0x1b0..0x1b4], &[1, 0xfe, 0xff, 0xff], "+0xb0 = the original's slot, +0xb1 0xfe, uid -1");
	assert_eq!(out[0x121], 0xff, "group");
	// Umbris PAL: the snapshot pair does not matter when the copy keeps the slot (it reads snapshot[s] as the original).
	let umbris = SrcInfo { mission: 4, row: Pair::Bytes(0xff, 0), snapshot: Pair::Bytes(0, 0xff), class: 1110, ..s };
	assert_eq!(refuse_reason(&umbris), None);
	assert_eq!(copy_slot(&umbris), 4);
}

#[test]
fn rule_a_is_pal_only_and_needs_a_done_row_byte() {
	let ram = kerwan_done_enemy();
	let usa = info(&ram, 0x1000, 3, true).unwrap();
	assert_eq!(copy_slot(&usa), 0xff);
	assert!(refuse_reason(&usa).unwrap().contains("mission state differs"), "USA keeps the comparison");
	let s = info(&ram, 0x1000, 3, false).unwrap();
	// Equal, not done: admitted by rule 1 with slot 0xff, as before.
	let same = SrcInfo { row: Pair::Bytes(0, 0), ..s };
	assert_eq!((refuse_reason(&same), copy_slot(&same)), (None, 0xff));
	// Any other mismatch stays refused (0x00 vs 0xfe on a function that reads the row; done vs not done the other way round).
	for row in [Pair::Bytes(0, 0xfe), Pair::Bytes(0, 0xff), Pair::Unknown] {
		let r = SrcInfo { row, ..s };
		assert_eq!(copy_slot(&r), 0xff, "{row:?}");
		assert!(refuse_reason(&r).is_some(), "{row:?}");
	}
	// Slot 0xff: nothing to keep.
	assert_eq!(copy_slot(&SrcInfo { mission: 0xff, row: Pair::NotRead, ..s }), 0xff);
	// C2's Rilgar rowless functions stay NotRead (copy slot 0xff).
	let r = info(&rilgar_enemy(0x2fe680), 0x1000, 5, false).unwrap();
	assert_eq!((refuse_reason(&r), copy_slot(&r)), (None, 0xff));
}
