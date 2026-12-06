use super::*;
use rac_engine::pcopts::PcOptions;

#[test]
fn modtext_key() {
	assert!(sharp_text(&PcOptions::parse("")));
	assert!(sharp_text(&PcOptions::parse("modtext=sharp\n")));
	assert!(!sharp_text(&PcOptions::parse("modtext=game\n")));
	assert!(!sharp_text(&PcOptions::parse("modtext= Game \n")));
}

#[test]
fn smooth_only_trailing_mod_images() {
	assert_eq!(smooth_from(40, 43, 43), 40, "mod images last: smoothed");
	assert_eq!(smooth_from(40, 40, 40), 40, "no mod images: nothing to smooth");
	assert_eq!(smooth_from(40, 43, 49), 49, "title logo / Press Start after them: nothing smoothed");
}

#[test]
fn computed_block_spans() {
	let word = |w: u32| 0x1000 + w;
	let mut b = [0u8; 4];
	assert!(read_with(UPGRADE_REQUEST, &mut b, word));
	assert_eq!(u32::from_le_bytes(b), 0x1002);
	assert!(read_with(WEAPON_CURSOR, &mut b, word));
	assert_eq!(u32::from_le_bytes(b), 0x1003);
	assert!(read_with(PX_ASPECT, &mut b, word));
	assert_eq!(u32::from_le_bytes(b), 0x1004);
	assert!(read_with(SHARP_TEXT, &mut b, word));
	assert_eq!(u32::from_le_bytes(b), 0x1007);
	assert!(read_with(TEXT_ADVANCE, &mut b, word));
	assert_eq!(u32::from_le_bytes(b), 0x1008);
	// A span over two words, a byte read.
	let mut two = [0u8; 8];
	assert!(read_with(COMPUTED + 0x14, &mut two, word));
	assert_eq!(two, [0x05, 0x10, 0, 0, 0x06, 0x10, 0, 0]);
	let mut one = [0u8; 1];
	assert!(read_with(COMPUTED + 0xd, &mut one, word));
	assert_eq!(one[0], 0x10);
	// Outside the block: not ours.
	assert!(!read_with(COMPUTED + LEN, &mut b, word));
	assert!(!read_with(COMPUTED + 0x22, &mut b, word));
	assert!(!read_with(COMPUTED - 4, &mut b, word));
	assert!(!read_with(0x30_0000, &mut b, word));
	assert!(!read_with(COMPUTED, &mut [0u8; 0], word));
}

#[test]
fn upgrade_word_only_when_touched() {
	use std::cell::Cell;
	let asked = Cell::new(false);
	let mut b = [0u8; 4];
	assert!(read_with(WEAPON_CURSOR, &mut b, |w| {
		asked.set(asked.get() || w == 2);
		0
	}));
	assert!(!asked.get(), "a weapon_cursor read is no request for the Upgrade button");
}

#[test]
fn no_level_no_cursor() {
	let mut ram = vec![0u8; 0x20_0000];
	ram[LEVEL_BYTE as usize] = 0xff;
	assert_eq!(weapon_cursor(&ram), -1);
	// A level but not in the page menu.
	ram[LEVEL_BYTE as usize] = 3;
	assert_eq!(weapon_cursor(&ram), -1);
	assert_eq!(weapon_cursor(&[]), -1);
}

#[test]
fn cursor_needs_settled_weapons_page() {
	let rd = |_: u32| 0u32;
	let m = MenuSnap { id: 4, state: 4, ..Default::default() };
	assert_eq!(cursor_item(&m, 3, &rd), -1, "Gadgets page");
	let m = MenuSnap { id: 3, state: 1, ..Default::default() };
	assert_eq!(cursor_item(&m, 3, &rd), -1, "flying in");
	let m = MenuSnap { id: 3, state: 3, ..Default::default() };
	assert_eq!(cursor_item(&m, 3, &rd), -1, "no grid item");
}
