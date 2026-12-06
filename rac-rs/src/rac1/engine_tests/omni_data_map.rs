//! Tests of engine/omni/data_map.rs (engine split stage E2, 2026-10-26): they run with R&C1's part of the mod host (rac1/omni_bind.rs: binding,
//! spec files, RAM words), so they live in the R&C1 pack; moved from the engine file's test modules, each test hands that part over first.
#![allow(unused_imports)]
mod tests {
	use crate::omni::data_map::*;
	use std::sync::OnceLock;
	use crate::toc;

	#[test]
	fn parse_reads_sections_and_runs() {
		crate::omni_bind::for_tests();
		let m = DataMap::parse("# c\npal 3\n0x100 0x200 16\n0x300 0x400 -32\nusa -1\n0x10 0x20 0\n").unwrap();
		assert_eq!(m.lookup(false, 3, 0x100), Some(0x110));
		assert_eq!(m.lookup(false, 3, 0x1ff), Some(0x20f));
		assert_eq!(m.lookup(false, 3, 0x200), None);
		assert_eq!(m.lookup(false, 3, 0x310), Some(0x2f0));
		assert_eq!(m.lookup(true, -1, 0x10), Some(0x10));
		assert_eq!(m.lookup(true, 3, 0x100), None);
		assert_eq!(m.lookup(false, 4, 0x100), None);
	}

	#[test]
	fn parse_refuses_damage() {
		crate::omni_bind::for_tests();
		assert!(DataMap::parse("0x1 0x2 0\n").is_err());
		assert!(DataMap::parse("pal 1\n0x5 0x5 0\n").is_err());
		assert!(DataMap::parse("pal 1\nnonsense\n").is_err());
		assert!(DataMap::parse("pal x\n").is_err());
	}

	/// The camera yaw and the other lock-strafe globals, level by level (PAL v1.00): found by the same code in two levels, checked against the
	/// decomp's reference lists (the hero code of Kerwan reads 0x166e58, Eudora 0x166ed8, Novalis 0x1671d8, Veldin finale 0x167758).
	#[test]
	fn lock_strafe_globals() {
		crate::omni_bind::for_tests();
		let m = builtin();
		let yaw = |l| m.lookup(false, l, 0x16_6DD8);
		assert_eq!((yaw(0), yaw(1), yaw(3), yaw(4), yaw(18)), (Some(0x16_6DD8), Some(0x16_71D8), Some(0x16_6E58), Some(0x16_6ED8), Some(0x16_7758)));
		for l in 0..19 {
			assert!(yaw(l).is_some(), "camera yaw unmapped in level {l}");
			assert_eq!(m.lookup(false, l, 0x15_F5C4), Some(0x15_F5A4), "level mode, level {l}");
			assert_eq!(m.lookup(false, l, 0x15_EF40), Some(0x15_EF40), "camera pan, level {l}");
			assert_eq!(m.lookup(true, l, 0x15_F5C4), Some(0x15_F5C4), "USA level mode, level {l}");
		}
	}

	/// [b85 R] reverse() answers only when every run that holds the address agrees: build 84's first-match answer for level 1 (USA) 0x1b00c6 was
	/// 0x1afc46 where the other run says 0x1b0046.
	#[test]
	fn reverse_refuses_overlapping_runs() {
		crate::omni_bind::for_tests();
		let m = DataMap::parse("usa 1
0x1afc00 0x1afd00 0x480
0x1b0000 0x1b0100 0x80
").unwrap();
		assert_eq!(m.reverse(true, 1, 0x1b0046 + 0x80), None, "two runs, two answers");
		assert_eq!(m.reverse(true, 1, 0x1afc46 + 0x480 + 0x1000), None);
		let one = DataMap::parse("usa 1
0x1b0000 0x1b0100 0x80
").unwrap();
		assert_eq!(one.reverse(true, 1, 0x1b00c6), Some(0x1b0046));
		assert_ne!(builtin().reverse(true, 1, 0x1b00c6), Some(0x1afc46));
	}

	#[test]
	fn no_level_loaded_maps_only_the_head() {
		crate::omni_bind::for_tests();
		let m = builtin();
		assert_eq!(m.lookup(false, -1, 0x15_F5C4), Some(0x15_F5A4));
		assert_eq!(m.lookup(false, -1, 0x16_6DD8), None);
		assert!(m.runs(false, 0) > 10 && m.runs(true, 3) > 10);
	}

	/// [b86 O, review b85 A2 m1] `lookup` answers only one-to-one: two runs that disagree, or an address another run also claims, give None.
	#[test]
	fn lookup_refuses_an_address_two_runs_claim() {
		crate::omni_bind::for_tests();
		// 0x100..0x200 +0x100 lands on 0x200..0x300, where the identity run 0x200..0x300 also lands: both refused there
		let m = DataMap::parse("pal 2\n0x100 0x200 0x100\n0x200 0x300 0\n0x400 0x500 0x10\n").unwrap();
		assert_eq!(m.lookup_first(false, 2, 0x180), Some(0x280));
		assert_eq!(m.lookup(false, 2, 0x180), None);
		assert_eq!(m.lookup(false, 2, 0x280), None);
		assert_eq!(m.lookup(false, 2, 0x410), Some(0x420), "a run no other run claims");
		// two runs holding the same reference address with other deltas
		let two = DataMap::parse("pal 2\n0x100 0x200 0x10\n0x180 0x280 0x20\n").unwrap();
		assert_eq!(two.lookup(false, 2, 0x110), Some(0x120));
		assert_eq!(two.lookup(false, 2, 0x190), None);
	}

	/// [b86 O] The strict rule changes NO answer R&C1's mods get (coordinator's rule: R&C1 stays as it is): the binding's field addresses
	/// (both columns), the OpenRAC mods' globals in their NTSC numbering (difficulty-mod, lock-strafe, xbox-icons) and `seg_record`, in every
	/// section of the built-in map. `b86\o\strict_check.py` counts the rest: 1.47 MB of R&C1's reference space (mostly 4-byte islands and the
	/// overlapping tails of USA levels 1, 5..9, 11..14, 17, 18) is refused now where the first run answered, none of it an address in use.
	#[test]
	fn the_strict_lookup_changes_no_r_and_c1_address_in_use() {
		crate::omni_bind::for_tests();
		let m = builtin();
		let mut addrs: Vec<u32> = vec![
			0x15F464, 0x18DB40, 0x18DC40, 0x15F5C4, 0x1C40B0, 0x173E00, 0x15FFD8, 0x15F638, 0x178100, // difficulty-mod (ntsc)
			0x166DD8, 0x15EF40, 0x166E00, // lock-strafe (ntsc, level 0's program)
			0x15F460, 0x18D440, // xbox-icons (ntsc)
			0x173E40, // Game::seg_record
		];
		let b = crate::omni::binding::Binding::parse(crate::omni_bind::RAC1.binding).unwrap();
		addrs.extend(b.fields.iter().flat_map(|f| [f.pal, f.ntsc]).map(|a| a & 0x1ff_ffff));
		let end = crate::omni_bind::RAC1.exe_data_end;
		let mut checked = 0;
		for (usa, level) in m.sections().collect::<Vec<_>>() {
			for &a in addrs.iter().filter(|&&a| a >= end) {
				assert_eq!(m.lookup(usa, level, a), m.lookup_first(usa, level, a), "0x{a:x} usa={usa} level {level}");
				checked += 1;
			}
		}
		assert!(checked > 1000, "{checked}");
	}
}
