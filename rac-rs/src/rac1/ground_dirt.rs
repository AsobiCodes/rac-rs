//! [PC] R&C1's DIRT terrain textures (build 103 package D, ledger R56 "also add dirt craters"): earth, mud, soil, ash and
//! grassy dirt where a blast should leave a hole like a sand crater. Same identity as ground_table.rs (engine `viewer::metal_texture_hash`),
//! picked by eye from the per-level contact sheets of the terrain textures (`scratch_rc2_b42\b103\D\sheets`, census `b103\D\picks.tsv`).
//! WIRED in build 103 (D2): every DIRT row is a `row(.., Dirt)` of ground_table.rs (`wire_rows.py`); test-only module. `GRASSY` = flat grass lawns: a hole there
//! is a judgement call (plants may stand on them), kept apart so phase 2 / the user can switch them on or leave them.

/// (texture identity, level it was picked on, what it is). The level is informative only: an identity names the same image anywhere.
pub static DIRT: &[(u64, u32, &str)] = &[
	(0x211e8984e117e078, 1, "Novalis beige dirt path, the main bare ground (reference case); 128x128, terrain on levels 1"),
	(0xda41ea69e50f96ba, 1, "Novalis dirt, second variant of the path ground; 128x128, terrain on levels 1"),
	(0x8626f988edc601b5, 1, "Novalis grass border onto dirt (dirt half); 128x128, terrain on levels 1"),
	(0xb18967853009bf5f, 1, "Novalis dirt with grass tufts; 128x128, terrain on levels 1"),
	(0xb60ae69fe0281922, 1, "Novalis dirt / grass mix; 128x128, terrain on levels 1"),
	(0x44c22dfed6e235a1, 0, "Veldin dark brown soil (same image as Veldin 2); 128x128, terrain on levels 0,18"),
	(0x135c34bffc072714, 2, "Aridia dry cracked brown dirt; 128x128, terrain on levels 2"),
	(0xb44f4a4a8038be28, 2, "Aridia dark red cracked earth with sand edge; 128x128, terrain on levels 2"),
	(0x30c19037d437832e, 2, "Aridia dark red cracked earth; 128x128, terrain on levels 2"),
	(0xbaa562f68ea208c1, 2, "Aridia dark red cracked earth; 128x128, terrain on levels 2"),
	(0xe675a0c17459645e, 2, "Aridia dark red cracked earth with sand edge; 128x128, terrain on levels 2"),
	(0x58e8bc6431ca9831, 3, "Kerwan brown soil; 128x128, terrain on levels 3"),
	(0x8c7f3534c509366e, 3, "Kerwan grass edge over soil; 128x128, terrain on levels 3"),
	(0x352a41c8e24e8993, 3, "Kerwan grass with soil patches; 128x128, terrain on levels 3"),
	(0xb9ca2101a3f7da29, 3, "Kerwan grass edge over soil; 128x128, terrain on levels 3"),
	(0xa34b24a8ce79a634, 3, "Kerwan grass with soil patches; 128x128, terrain on levels 3"),
	(0x60d4d045574c049f, 4, "Eudora brown dirt; 128x128, terrain on levels 4"),
	(0xceab4bcb9ec8c237, 5, "Rilgar brown cracked mud (could be read as rock); 128x128, terrain on levels 5"),
	(0xe8273ffd913529fb, 5, "Rilgar brown cracked mud with dark edge; 128x128, terrain on levels 5"),
	(0x7abc6622fb813876, 7, "Umbris mossy swamp ground; 128x128, terrain on levels 7"),
	(0x8a0cf12baef3172e, 7, "Umbris mossy swamp ground; 128x128, terrain on levels 7"),
	(0x8f53f504fe81c902, 7, "Umbris mossy swamp ground; 128x128, terrain on levels 7"),
	(0x0b6adafcf888cf6e, 9, "Gaspar brown ash ground (main ground); 128x128, terrain on levels 9"),
	(0x69812dc2137d5039, 9, "Gaspar pale cracked ash earth; 128x128, terrain on levels 9"),
	(0xd596058a24f83fa6, 9, "Gaspar brown / pale ash earth blend; 128x128, terrain on levels 9"),
	(0x46493778353ec17b, 9, "Gaspar pale ash earth with pits; 128x128, terrain on levels 9"),
	(0x815b5dfe5b835a83, 9, "Gaspar pale / brown ash blend; 128x128, terrain on levels 9"),
	(0x9088e53f71e25a2e, 9, "Gaspar pale ash earth with crater mark; 128x128, terrain on levels 9"),
	(0x379f6ce99f235216, 9, "Gaspar brown ash ground; 128x128, terrain on levels 9"),
	(0xa0faf03c6ccb36ce, 9, "Gaspar pale ash earth with cracks; 128x128, terrain on levels 9"),
	(0xb7178ad2edb509c7, 9, "Gaspar pale ash earth with cracks; 128x128, terrain on levels 9"),
	(0xf18d58740f8eb871, 9, "Gaspar brown ash ground; 128x128, terrain on levels 9"),
	(0x722f115ed3e17a36, 10, "Orxon brown grainy dirt; 128x128, terrain on levels 10"),
	(0xb6eee06409a65c95, 18, "Veldin 2 brown soil; 128x128, terrain on levels 18"),
	(0x106c88d1d661840c, 18, "Veldin 2 brown soil; 128x128, terrain on levels 18"),
	(0x705b5723f6667a6f, 18, "Veldin 2 cracked dry earth; 128x128, terrain on levels 18"),
	(0x5f831e79a299b0f8, 18, "Veldin 2 dirt with leafy weeds; 128x128, terrain on levels 18"),
	(0x3a92ecf486ccc83b, 18, "Veldin 2 dirt with leafy weeds; 128x128, terrain on levels 18"),
];

/// Flat grass lawns (optional, see the header).
pub static GRASSY: &[(u64, u32, &str)] = &[
	(0xcf3e9d9111d9b632, 1, "Novalis main lawn (flat grass, plants on it); 128x128, terrain on levels 1"),
	(0x2626ae9c8795a0e6, 3, "Kerwan lawn; 128x128, terrain on levels 3"),
	(0x8871bc4d94831fc8, 3, "USA disc twin of 0x2626ae9c8795a0e6 (same terrain slot and size, re-quantised image)"),
	(0xe17701bb045bddf6, 3, "Kerwan lawn; 128x128, terrain on levels 3"),
	(0x5b74fcec184dd9fa, 4, "Eudora forest lawn; 128x128, terrain on levels 4"),
	(0xb75c64e79d832c7e, 5, "Rilgar lawn; 128x128, terrain on levels 4,5"),
	(0xd15354b237acadb1, 8, "Batalia battlefield grass; 128x128, terrain on levels 8"),
	(0xd78ff39646f8af93, 8, "Batalia battlefield grass; 128x128, terrain on levels 8"),
	(0xfba281c47cc498c6, 8, "Batalia battlefield grass; 128x128, terrain on levels 8"),
	(0x75b10cd823681ea8, 11, "Pokitaru lawn; 128x128, terrain on levels 11"),
	(0x9ddd4a123c6cfd1b, 11, "Pokitaru lawn; 128x128, terrain on levels 11"),
];

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn every_dirt_texture_is_listed_once_and_not_as_snow_or_sand() {
		let mut t: Vec<u64> = DIRT.iter().chain(GRASSY).map(|r| r.0).collect();
		t.sort_unstable();
		t.dedup();
		assert_eq!(t.len(), DIRT.len() + GRASSY.len());
		// [b103] D2: every DIRT row is listed in ground_table.rs as Dirt (never as snow / sand), no GRASSY row is listed at all.
		use rac_engine::ground_rows::{kind_of, GroundKind};
		let rows = crate::ground_table::ROWS;
		assert!(DIRT.iter().all(|r| kind_of(rows, r.0) == Some(GroundKind::Dirt)));
		assert!(GRASSY.iter().all(|r| kind_of(rows, r.0).is_none()));
		assert_eq!(rows.iter().filter(|r| r.kind == GroundKind::Dirt).count(), DIRT.len());
	}
}
