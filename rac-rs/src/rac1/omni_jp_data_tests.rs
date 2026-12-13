//! [OR1] Tests of omni_jp_data.rs: the native mods' data map on the Japanese disc (SCPS-15037), composed from rac1_data.txt's `pal L`
//! runs and disc_map_jp.rs's proven (kind 0) runs. Pure: no disc, no machine.

use crate::omni::data_map::{DataMap, MapDisc};
use crate::omni::native_host::{relocate_for, Miss};
use crate::retail::disc_map_jp as jp;

/// The R&C1 JP `Game::exe_data_end` (omni_bind.rs `game`: PAL's + 0x100).
const JP_EXE_END: u32 = 0x15_F000;

fn map() -> DataMap {
	DataMap::parse(crate::omni_jp_data::text()).expect("the composed map parses")
}

/// PAL -> JP by the seg table alone: only a kind-0 segment answers.
fn seg_jp(segs: &[crate::retail::disc_map::Seg], pal: u32) -> Option<u32> {
	segs.iter().find(|s| (s.lo..s.hi).contains(&pal)).filter(|s| s.kind == 0).map(|s| (i64::from(pal) + i64::from(s.d)) as u32)
}

/// The two-step chain the composed map must agree with: reference -> PAL level L (the shipped `pal L` runs) -> JP (proven segments).
fn chain(m: &DataMap, level: i32, a: u32) -> Option<u32> {
	if a < 0x10_0000 {
		return Some(a);
	}
	if a < crate::omni_jp_data::REF_EXE_END {
		return seg_jp(jp::CORE, a);
	}
	let pal = m.lookup(false, level, a)?;
	if pal < crate::omni_jp_data::REF_EXE_END {
		return seg_jp(jp::CORE, pal);
	}
	match usize::try_from(level).ok().and_then(|l| jp::LEVELS.get(l)) {
		Some(segs) => seg_jp(segs, pal),
		None => seg_jp(jp::BOOTOV, pal).filter(|&b| seg_jp(jp::FRONT, pal) == Some(b)),
	}
}

fn rel(m: &DataMap, disc: MapDisc, exe_end: u32, from: Option<i32>, loaded: i32, a: u32) -> Result<u32, Miss> {
	relocate_for(m, exe_end, 19, disc, from, Some(loaded), &|x| x, a)
}

#[test]
fn every_level_has_a_jp_section_and_the_pal_usa_sections_are_untouched() {
	let (m, base) = (map(), DataMap::parse(crate::omni_bind::DATA_MAP).unwrap());
	assert_eq!(m.exe_moves(MapDisc::Jp), Some(0x15_EF00));
	assert_eq!((m.exe_moves(false), m.exe_moves(true)), (None, None), "PAL / USA keep their executable's globals");
	for l in -1..19 {
		assert!(m.runs(MapDisc::Jp, l) > 0, "no jp {l} section");
		assert_eq!((m.runs(false, l), m.runs(true, l)), (base.runs(false, l), base.runs(true, l)), "level {l}");
	}
	assert_eq!(m.sections().count(), base.sections().count());
	assert_eq!(m.disc_sections().filter(|s| s.0 == MapDisc::Jp).count(), 20);
}

/// Every answer of a `jp L` section is the two proven maps' answer (sampled every 0x20 bytes over each `pal L` run and the core), and a
/// round trip (`reverse`) gives the address back.
#[test]
fn jp_answers_are_the_two_proven_maps_answers() {
	let m = map();
	let (mut answered, mut refused) = (0usize, 0usize);
	for l in -1..19 {
		let mut addrs: Vec<u32> = (0x10_0000..0x15_EF00).step_by(0x20).collect();
		for (_, runs) in crate::omni_jp_data::pal_sections(crate::omni_bind::DATA_MAP).into_iter().filter(|s| s.0 == l) {
			for (lo, hi, _) in runs {
				addrs.extend((lo..hi).step_by(0x20));
				addrs.push(hi - 4);
			}
		}
		for a in addrs {
			let got = m.lookup(MapDisc::Jp, l, a);
			let want = chain(&m, l, a);
			if let Some(t) = got {
				assert_eq!(Some(t), want, "jp {l} 0x{a:x}");
				assert_eq!(m.reverse(MapDisc::Jp, l, t), Some(a), "jp {l} 0x{a:x} back");
				answered += 1;
			} else if want.is_some() {
				refused += 1; // two runs land on one address: the strict lookup refuses it (as on PAL)
			}
		}
	}
	assert!(answered > 100_000 && refused * 50 < answered, "answered {answered}, refused {refused}");
}

/// Known pairs: the lock-strafe camera yaw (PAL 0x166dd8 / 0x1671d8 / 0x166e58 / 0x166ed8 / 0x167758 in levels 0 / 1 / 3 / 4 / 18, JP
/// +0x100 there) and core words of omni_jp_abs.rs (hero position, level word, hero base; core +0x100 / +0x108).
#[test]
fn known_pal_to_jp_pairs() {
	let m = map();
	let yaw = |l| m.lookup(MapDisc::Jp, l, 0x16_6DD8);
	assert_eq!((yaw(0), yaw(1), yaw(3), yaw(4), yaw(18)), (Some(0x16_6ED8), Some(0x16_72D8), Some(0x16_6F58), Some(0x16_6FD8), Some(0x16_7858)));
	for (pal, jp) in [(0x13_F3D0, 0x13_F4D0), (0x15_ED84, 0x15_EE84), (0x13_F350, 0x13_F450), (0x13_D300, 0x13_D400), (0x13_D390, 0x13_D498)] {
		for l in -1..19 {
			assert_eq!(m.lookup(MapDisc::Jp, l, pal), Some(jp), "core 0x{pal:x} level {l}");
		}
		assert_eq!(crate::omni_bind::jp_abs(pal), Some(jp), "the script mods' core table agrees");
	}
	assert_eq!(m.lookup(MapDisc::Jp, 0, 0x8_0000), Some(0x8_0000), "below the executable nothing moves");
	assert_eq!(m.lookup(MapDisc::Jp, 0, 0x12_3400), None, "kind 4 (ambiguous) core rows are not answered");
	assert_eq!(m.lookup(MapDisc::Jp, -1, 0x15_EF30), Some(0x15_F030), "boot head: BOOTOV and FRONT agree (+0x100)");
	let rec = crate::omni_bind::RAC1.seg_record; // the line-test hit record (raycast.rs), a reference address on every disc
	assert_eq!(m.lookup(MapDisc::Jp, 0, rec), seg_jp(jp::LEVELS[0], rec), "seg_record in Veldin's JP program");
	assert!(m.lookup(MapDisc::Jp, 0, rec).is_some(), "seg_record is mapped on JP");
}

/// The engine's relocate_data / relocate_level_data on the JP disc: core globals mapped (never answered unchanged), the overlay head
/// below the JP executable's end (0x15f000) mapped, `from` levels through the USA sections; PAL / USA answers unchanged.
#[test]
fn relocate_on_jp_maps_core_and_overlay() {
	let m = map();
	let jpd = MapDisc::Jp;
	assert_eq!(rel(&m, jpd, JP_EXE_END, None, 3, 0x13_F3D0), Ok(0x13_F4D0));
	assert_eq!(rel(&m, jpd, JP_EXE_END, None, 3, 0x16_6DD8), Ok(0x16_6F58));
	assert_eq!(rel(&m, jpd, JP_EXE_END, Some(0), 3, 0x16_6DD8), Ok(0x16_6F58), "lock-strafe: relocate_level_data(0, a)");
	let usa3 = m.lookup(true, 3, 0x16_6DD8).expect("USA level 3 yaw");
	assert_eq!(rel(&m, jpd, JP_EXE_END, Some(3), 4, usa3), Ok(0x16_6FD8), "level 3's (USA) yaw in level 4's JP program");
	assert_eq!(rel(&m, jpd, JP_EXE_END, Some(5), 3, 0x13_F3D0), Ok(0x13_F4D0), "a core global is the same in every level's numbering");
	assert_eq!(rel(&m, jpd, JP_EXE_END, None, -1, 0x15_EF30), Ok(0x15_F030), "not answered unchanged below the JP executable's end");
	assert_eq!(rel(&m, jpd, JP_EXE_END, None, 3, 0x12_3400), Err(Miss::Unmapped));
	assert_eq!(relocate_for(&m, JP_EXE_END, 19, jpd, None, None, &|x| x, 0x13_F3D0), Err(Miss::NoProgram));
	// PAL / USA on the same map: as before
	assert_eq!(rel(&m, MapDisc::Pal, 0x15_EF00, None, 3, 0x13_F3D0), Ok(0x13_F3D0));
	assert_eq!(rel(&m, MapDisc::Pal, 0x15_EF00, None, 3, 0x16_6DD8), Ok(0x16_6E58));
	assert_eq!(rel(&m, MapDisc::Usa, 0x15_EF00, Some(5), 3, 0x13_F3D0), Ok(0x13_F3D0));
}

/// The composition itself: a reference run split by the segments it falls in, adjacent runs of one delta joined.
#[test]
fn compose_splits_and_joins() {
	use crate::omni_jp_data::compose;
	let runs = [(0x1000, 0x1100, -0x10), (0x1100, 0x1200, -0x10)];
	let segs = [(0x0ff0, 0x1080, 0x100), (0x1080, 0x10a0, 0x104), (0x10a0, 0x2000, 0x100)];
	assert_eq!(compose(&runs, &segs), vec![(0x1000, 0x1090, 0xf0), (0x1090, 0x10b0, 0xf4), (0x10b0, 0x1200, 0xf0)]);
	assert_eq!(compose(&runs, &[]), vec![]);
}
