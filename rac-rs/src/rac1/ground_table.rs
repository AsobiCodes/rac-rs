//! [PC] R&C1's snow and sand terrain textures (engine `Pack::ground`, viewer/groundfx): footprints and kicked-up puffs on them. By
//! texture identity (engine `viewer::metal_texture_hash` of the original decoded texture), picked by eye from the level contact sheets
//! of lane snow (near-LOD terrain textures with walkable area). One table for every level: an identity names the same image anywhere.
use rac_engine::ground_rows::{row, GroundKind::{Dirt, Sand, Snow}, GroundRow};

pub static ROWS: &[GroundRow] = &[
	// Veldin (levels 0 and 18) sand
	row(0xa230b0e0471b127e, Sand),
	row(0xe1680e6c49e7ff08, Sand),
	row(0x584d523481b4238a, Sand),
	row(0xea551fee7b622202, Sand),
	row(0x3f44aec940b6ca34, Sand),
	row(0xbf89353ab933a59b, Sand),
	row(0x2ebdfaac897eff3a, Sand),
	row(0x6c1980ca44af0890, Sand),
	row(0x357d412ecc4b552c, Sand),
	row(0x17643459f5e9001b, Sand),
	// Aridia (level 2) sand
	row(0x4d75f58fcf7a97e9, Sand),
	row(0xdeed35f352291229, Sand),
	row(0xaa867aa5278194c7, Sand),
	row(0x2de37ec4662dcb14, Sand),
	row(0x96e27cde7f4ddafc, Sand),
	row(0xd0e729d80d3f2f1e, Sand),
	row(0x7d43047e49a8cc27, Sand),
	// Pokitaru (level 11) beach sand
	row(0x5fe78ba46105061d, Sand),
	row(0xf005fc3abeb48859, Sand),
	// Hoven (level 12) snow
	row(0x89e6dca505c8bf8c, Snow),
	row(0x1528659fa8ce6902, Snow),
	// Novalis (level 1) dirt ([b103] R56: a sand crater wearing the dirt; census rac1/ground_dirt.rs)
	row(0x211e8984e117e078, Dirt),
	row(0xda41ea69e50f96ba, Dirt),
	row(0x8626f988edc601b5, Dirt),
	row(0xb18967853009bf5f, Dirt),
	row(0xb60ae69fe0281922, Dirt),
	// Veldin (level 0) dirt ([b103] R56: a sand crater wearing the dirt; census rac1/ground_dirt.rs)
	row(0x44c22dfed6e235a1, Dirt),
	// Aridia (level 2) dirt ([b103] R56: a sand crater wearing the dirt; census rac1/ground_dirt.rs)
	row(0x135c34bffc072714, Dirt),
	row(0xb44f4a4a8038be28, Dirt),
	row(0x30c19037d437832e, Dirt),
	row(0xbaa562f68ea208c1, Dirt),
	row(0xe675a0c17459645e, Dirt),
	// Kerwan (level 3) dirt ([b103] R56: a sand crater wearing the dirt; census rac1/ground_dirt.rs)
	row(0x58e8bc6431ca9831, Dirt),
	row(0x8c7f3534c509366e, Dirt),
	row(0x352a41c8e24e8993, Dirt),
	row(0xb9ca2101a3f7da29, Dirt),
	row(0xa34b24a8ce79a634, Dirt),
	// Eudora (level 4) dirt ([b103] R56: a sand crater wearing the dirt; census rac1/ground_dirt.rs)
	row(0x60d4d045574c049f, Dirt),
	// Rilgar (level 5) dirt ([b103] R56: a sand crater wearing the dirt; census rac1/ground_dirt.rs)
	row(0xceab4bcb9ec8c237, Dirt),
	row(0xe8273ffd913529fb, Dirt),
	// Umbris (level 7) dirt ([b103] R56: a sand crater wearing the dirt; census rac1/ground_dirt.rs)
	row(0x7abc6622fb813876, Dirt),
	row(0x8a0cf12baef3172e, Dirt),
	row(0x8f53f504fe81c902, Dirt),
	// Gaspar (level 9) dirt ([b103] R56: a sand crater wearing the dirt; census rac1/ground_dirt.rs)
	row(0x0b6adafcf888cf6e, Dirt),
	row(0x69812dc2137d5039, Dirt),
	row(0xd596058a24f83fa6, Dirt),
	row(0x46493778353ec17b, Dirt),
	row(0x815b5dfe5b835a83, Dirt),
	row(0x9088e53f71e25a2e, Dirt),
	row(0x379f6ce99f235216, Dirt),
	row(0xa0faf03c6ccb36ce, Dirt),
	row(0xb7178ad2edb509c7, Dirt),
	row(0xf18d58740f8eb871, Dirt),
	// Orxon (level 10) dirt ([b103] R56: a sand crater wearing the dirt; census rac1/ground_dirt.rs)
	row(0x722f115ed3e17a36, Dirt),
	// Veldin (level 18) dirt ([b103] R56: a sand crater wearing the dirt; census rac1/ground_dirt.rs)
	row(0xb6eee06409a65c95, Dirt),
	row(0x106c88d1d661840c, Dirt),
	row(0x705b5723f6667a6f, Dirt),
	row(0x5f831e79a299b0f8, Dirt),
	row(0x3a92ecf486ccc83b, Dirt),
];

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn every_texture_is_listed_once() {
		let mut t: Vec<u64> = ROWS.iter().map(|r| r.tex).collect();
		t.sort_unstable();
		t.dedup();
		assert_eq!(t.len(), ROWS.len());
		assert!(ROWS.iter().any(|r| r.kind == Snow) && ROWS.iter().any(|r| r.kind == Sand) && ROWS.iter().any(|r| r.kind == Dirt));
	}

	#[test]
	fn dirt_rows_answer_dirt() {
		// [b103] R56: the Novalis path (the user's example) and Gaspar ash are Dirt; a Veldin sand row stays Sand.
		use rac_engine::ground_rows::{kind_of, GroundKind};
		assert_eq!(kind_of(ROWS, 0x211e8984e117e078), Some(GroundKind::Dirt));
		assert_eq!(kind_of(ROWS, 0xa230b0e0471b127e), Some(GroundKind::Sand));
		assert!(kind_of(ROWS, 0x211e8984e117e078).is_some_and(|k| k.diggable() && k.sandlike() && !k.prints()));
	}
}
