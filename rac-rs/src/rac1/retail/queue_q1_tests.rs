//! Tests of the code-recognition gate of `queue_q1` (`reloc_mask`, `fnv_words`, `words_are`, `code_is`, `MASKED`): the pure rules on
//! seeded words, and, with the discs on disk, the 18 gated functions on the real PAL and USA level images (a missing ISO prints
//! SKIPPED and passes unless RAC_REQUIRE_ISOS=1).

use super::*;
use crate::retail::queue_fxa::{WATER_FN, WATER_FN_USA};
use std::path::{Path, PathBuf};

const LUI_A0: u32 = 0x3c04_0000; // lui a0, 0
const ADDIU_A0: u32 = 0x2484_0000; // addiu a0, a0, 0
const JAL: u32 = 0x0c00_0000;

/// A 0x40-word function body with relocatable fields: the address halves (`imm`) and the call target (`tgt`) vary.
fn body(imm: u32, tgt: u32) -> [u32; 0x40] {
	std::array::from_fn(|k| match k % 4 {
		0 => LUI_A0 | imm,
		1 => ADDIU_A0 | (imm + 0x1c0),
		2 => JAL | tgt,
		_ => 0x0080_2021 + k as u32, // addu, R-type
	})
}

#[test]
fn reloc_mask_masks_exactly_the_relocated_fields() {
	// j / jal keep only the opcode (the 26-bit target is relocated).
	assert_eq!(reloc_mask(0x0c0b_04a8), 0x0c00_0000);
	assert_eq!(reloc_mask(0x0c0b_065e), 0x0c00_0000);
	assert_eq!(reloc_mask(0x0810_0000 | 0x1234), 0x0800_0000);
	// I-type words keep opcode, rs, rt; the 16-bit immediate goes (lui / addiu / ori halves, load / store offsets, branches).
	for (w, want) in [(0x3c05_001f, 0x3c05_0000), (0x24a5_62c0, 0x24a5_0000), (0x3484_8a60, 0x3484_0000), (0x8c82_1234, 0x8c82_0000), (0xac82_0010, 0xac82_0000), (0xc7a1_00a8, 0xc7a1_0000), (0x1000_ffff, 0x1000_0000)] {
		assert_eq!(reloc_mask(w), want, "{w:#010x}");
	}
	// R-type words (opcode 0: addu, jr, sll, ...) stay whole.
	for w in [0x0080_2021u32, 0x03e0_0008, 0x0004_2080, 0x0000_0000] {
		assert_eq!(reloc_mask(w), w);
	}
	// Nothing else: every other opcode keeps the top 16 bits, only j / jal lose more.
	for op in 1u32..64 {
		let w = (op << 26) | 0x03ea_beef;
		let keep = if op == 2 || op == 3 { 0xfc00_0000 } else { 0xffff_0000 };
		assert_eq!(reloc_mask(w), w & keep, "opcode {op}");
	}
}

#[test]
fn masked_hash_ignores_relocated_fields_only() {
	let masked = |w: &[u32; 0x40]| fnv_words(w.iter().map(|&x| reloc_mask(x)));
	let (a, b) = (body(0x1f, 0x0b_04a8), body(0x20, 0x0b_065e));
	assert_ne!(fnv_words(a.iter().copied()), fnv_words(b.iter().copied()), "the raw hash sees the relocation");
	assert_eq!(masked(&a), masked(&b), "the masked hash does not");
	// A different opcode, a different register, a different R-type word, or a j in place of a jal is another function.
	let mut c = a;
	c[0] = 0x3c05_001f; // lui a1
	assert_ne!(masked(&c), masked(&a), "register");
	let mut c = a;
	c[1] = 0x3484_0000 | (c[1] & 0xffff); // ori instead of addiu
	assert_ne!(masked(&c), masked(&a), "opcode");
	let mut c = a;
	c[3] ^= 4; // another R-type word
	assert_ne!(masked(&c), masked(&a), "R-type");
	let mut c = a;
	c[2] = 0x0800_0000 | (c[2] & 0x03ff_ffff); // j instead of jal
	assert_ne!(masked(&c), masked(&a), "j vs jal");
}

#[test]
fn fnv_words_is_fnv1a_over_the_little_endian_bytes() {
	assert_eq!(fnv_words(std::iter::empty()), 0x811c_9dc5);
	let words = [0x0c0b_04a8u32, 0x3c04_001f, 0];
	let mut h = 0x811c_9dc5u32;
	for b in words.iter().flat_map(|w| w.to_le_bytes()) {
		h = (h ^ b as u32).wrapping_mul(0x0100_0193);
	}
	assert_eq!(fnv_words(words.into_iter()), h);
}

#[test]
fn pal_keeps_the_raw_hash_rule_and_usa_the_masked_one() {
	let pal = body(0x1f, 0x0b_04a8);
	let usa = body(0x20, 0x0b_065e);
	let pal_hash = fnv_words(pal.iter().copied());
	// PAL: bit-for-bit the old rule (raw hash equals the table's hash), whatever MASKED holds.
	assert!(words_are(false, &pal, pal_hash));
	assert!(!words_are(false, &usa, pal_hash), "relocated code is not the PAL code on PAL");
	assert!(!words_are(false, &pal, pal_hash ^ 1));
	// USA: a hash that has no MASKED row never matches; a row matches the masked hash only.
	assert!(!words_are(true, &pal, pal_hash), "no MASKED row for a made-up hash");
	let (key, masked) = MASKED[4]; // 0x9c28a011 (Kalebo III glass)
	let rowwise = |w: &[u32; 0x40]| fnv_words(w.iter().map(|&x| reloc_mask(x))) == masked;
	assert!(!rowwise(&pal) && !rowwise(&usa), "synthetic words are not that function");
	assert!(!words_are(true, &usa, key));
}

/// One row per gated hash, none twice; the 18 gates are 4 pools + 10 glass + 4 water.
#[test]
fn masked_table_has_a_row_for_every_gated_hash() {
	let mut gated: Vec<u32> = POOL_FN.iter().map(|p| p.1).chain(GLASS_FN.iter().map(|g| g.2)).chain(WATER_FN.iter().map(|w| w.hash)).collect();
	assert_eq!(gated.len(), 18);
	let mut rows: Vec<u32> = MASKED.iter().map(|r| r.0).collect();
	gated.sort_unstable();
	rows.sort_unstable();
	assert_eq!(rows, gated, "MASKED keys = the PAL hashes of POOL_FN, GLASS_FN and WATER_FN");
	gated.dedup();
	assert_eq!(gated.len(), 18, "no hash twice");
	// The USA tables carry the same PAL hashes (they are looked up in MASKED).
	assert!(POOL_FN_USA.iter().zip(POOL_FN.iter()).all(|(u, p)| u.1 == p.1));
	assert!(GLASS_FN_USA.iter().zip(GLASS_FN.iter()).all(|(u, p)| u.0 == p.0 && u.2 == p.2));
	assert!(WATER_FN_USA.iter().zip(WATER_FN.iter()).all(|(u, p)| u.hash == p.hash));
}

// ---- the discs ----------------------------------------------------------------------------------------------------------

const PAL_ISO: &str = "Ratchet & Clank (Europe) (En,Fr,De,Es,It) (v1.00).iso";
const USA_ISOS: [&str; 2] = ["Ratchet & Clank (USA) (En,Fr,De,Es,It).iso", "Ratchet & Clank (USA) (En,Fr,De,Es,It)/Ratchet & Clank (USA) (En,Fr,De,Es,It).iso"];

fn find_iso(rels: &[&str]) -> Option<PathBuf> {
	Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().flat_map(|a| rels.iter().map(move |r| a.join(r))).find(|p| p.is_file())
}

/// The PAL ISO: `ORACLE_ISO` when it names the PAL image (not the USA one), else the project folder's.
fn pal_iso() -> Option<PathBuf> {
	std::env::var_os("ORACLE_ISO").map(PathBuf::from).filter(|p| p.is_file() && !p.to_string_lossy().contains("USA")).or_else(|| find_iso(&[PAL_ISO]))
}

/// The level overlay image (`sections[0]`) of `level`.
fn overlay(path: &Path, level: usize) -> Vec<u8> {
	let mut disc = crate::iso::Disc::open(path).expect("open the ISO");
	let levels = crate::toc::read_levels(&mut disc).expect("read the level table");
	crate::level::Level::load(&mut disc, &levels[level]).ok().and_then(|l| l.sections.first().cloned().flatten()).expect("level overlay")
}

fn words_at(img: &[u8], f: u32) -> [u32; 0x40] {
	let b = crate::retail::disc::ov_bytes(img, f as usize, 0x100).unwrap_or_else(|| panic!("{f:#x} not in the overlay"));
	std::array::from_fn(|k| u32::from_le_bytes(b[4 * k..4 * k + 4].try_into().unwrap()))
}

/// Every gated function: (level, address, PAL hash) of the PAL table or of the USA table.
fn gates(usa: bool) -> Vec<(usize, u32, u32)> {
	let (pool, glass, water) = if usa { (&POOL_FN_USA, &GLASS_FN_USA, &WATER_FN_USA) } else { (&POOL_FN, &GLASS_FN, &WATER_FN) };
	let mut v: Vec<(usize, u32, u32)> = pool.iter().map(|p| (12, p.0, p.1)).collect();
	v.extend(glass.iter().map(|g| (g.0 as usize, g.1, g.2)));
	v.extend(water.iter().map(|w| (17, w.f, w.hash)));
	v
}

/// With the PAL ISO (ORACLE_ISO or the project folder): all 18 gated functions still pass `code_is`'s PAL rule, and are the same
/// functions under the masked rule.
#[test]
fn all_18_pal_functions_pass_the_raw_gate() {
	let Some(iso) = pal_iso() else {
		eprintln!("all_18_pal_functions_pass_the_raw_gate: SKIPPED: PAL ISO missing; checked 0 functions");
		assert!(std::env::var_os("RAC_REQUIRE_ISOS").is_none(), "RAC_REQUIRE_ISOS is set but the PAL ISO is missing");
		return;
	};
	let mut imgs: std::collections::BTreeMap<usize, Vec<u8>> = Default::default();
	let rows = gates(false);
	for &(level, f, hash) in &rows {
		let img = imgs.entry(level).or_insert_with(|| overlay(&iso, level));
		let w = words_at(img, f);
		assert!(words_are(false, &w, hash), "PAL level {level} {f:#x}: the raw hash differs from the table's");
		let masked = MASKED.iter().find(|r| r.0 == hash).expect("MASKED row").1;
		assert_eq!(fnv_words(w.iter().map(|&x| reloc_mask(x))), masked, "PAL level {level} {f:#x}: masked hash");
	}
	eprintln!("all_18_pal_functions_pass_the_raw_gate: checked {} functions on the PAL disc", rows.len());
	assert_eq!(rows.len(), 18);
}

/// With the USA ISO: all 18 gated functions pass the masked rule and fail the raw PAL hash (the v0.5.1 bug: no USA twin was ever
/// recognised, so Hoven's pools, Kalebo III / Veldin orbit glass and Veldin orbit hangar water were not drawn on the USA disc).
#[test]
fn all_18_usa_functions_pass_the_masked_gate_and_fail_the_raw_one() {
	let Some(iso) = find_iso(&USA_ISOS) else {
		eprintln!("all_18_usa_functions_pass_the_masked_gate_and_fail_the_raw_one: SKIPPED: USA ISO missing; checked 0 functions");
		assert!(std::env::var_os("RAC_REQUIRE_ISOS").is_none(), "RAC_REQUIRE_ISOS is set but the USA ISO is missing");
		return;
	};
	let mut imgs: std::collections::BTreeMap<usize, Vec<u8>> = Default::default();
	let rows = gates(true);
	for &(level, f, hash) in &rows {
		let img = imgs.entry(level).or_insert_with(|| overlay(&iso, level));
		let w = words_at(img, f);
		assert!(words_are(true, &w, hash), "USA level {level} {f:#x}: masked gate fails");
		assert!(!words_are(false, &w, hash), "USA level {level} {f:#x}: the raw PAL hash unexpectedly matches (the gate was never broken?)");
	}
	eprintln!("all_18_usa_functions_pass_the_masked_gate_and_fail_the_raw_one: checked {} functions on the USA disc", rows.len());
	assert_eq!(rows.len(), 18);
}
