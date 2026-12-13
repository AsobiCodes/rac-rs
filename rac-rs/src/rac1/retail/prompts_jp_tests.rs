//! [b25] Japan's legend lines keep their key name (b24 tour finding 1: the JP New Game "continue without saving" line showed no key).
//! The PAL title font's widths (`FONT_ADV`: 254 px at the kana bytes 0xd0..0xd7) and PAL's 129 px legend box must not decide a JP line.
//! The lines here are synthetic, of the real shape (a glyph, a space, kana font bytes), not the disc's text.
use super::*;
use crate::retail::menu_keys::{self, Screen, DEFAULT, MAP, MISSIONS, VENDOR};
use crate::retail::mouse_menu::{CIRCLE as PAD_CIRCLE, CROSS as PAD_CROSS};

/// The JP New Game slot list as `menu_keys::screen` reads it (Circle selects, Cross = "continue without saving").
const JP_NEW_GAME: Screen = Screen { id: 0x1f, confirm: PAD_CIRCLE, alt: PAD_CROSS, ..DEFAULT };

fn line(glyph: u8, kana: &[u8]) -> Vec<u8> {
	[&[glyph, b' '][..], kana].concat()
}

fn ctx(sc: Screen) -> Ctx {
	Ctx { modern_camera: false, menu: Some(sc) }
}

#[test]
fn the_jp_table_measures_kana_as_the_disc_does() {
	let _g = crate::retail::pcopts::globals_guard();
	assert_eq!(text_px(&[0xd2]), 254, "PAL's table");
	crate::retail::disc::tests::as_jp(|| {
		assert_eq!(text_px(&[0xd2]), 14, "Japan's table (front end 0x1dfcb0)");
		assert_eq!(text_px(b"Tab"), 34, "ASCII as PAL");
	});
}

/// The class: on every kind of legend screen, every face-button glyph, every short-line length and a narrow / wide kana byte, the
/// glyph is named (only the PAL "label alone" arm could drop it).
#[test]
fn a_jp_legend_line_never_loses_its_key_name() {
	let _g = crate::retail::pcopts::globals_guard();
	let screens = [JP_NEW_GAME, Screen { id: 3, ..DEFAULT }, menu_keys::screen_of_id(MAP), menu_keys::screen_of_id(MISSIONS), VENDOR, menu_keys::dialog(1), DEFAULT];
	crate::retail::disc::tests::as_jp(|| {
		for sc in screens {
			for glyph in [CROSS, CIRCLE, TRIANGLE, SQUARE] {
				for fill in [0xd2u8, 0x97, 0xbd] {
					for n in 1..=LEGEND_MAX_BYTES - 2 {
						let raw = line(glyph, &vec![fill; n]);
						let o = substitute_text(&raw, ctx(sc), 0).expect("a glyph line");
						assert!(o[0].is_ascii_graphic(), "screen {:#x} glyph {glyph:#x} {n} x {fill:#x}: {o:?}", sc.id);
					}
				}
			}
		}
	});
}

/// The shape of disc text 0x5288 (Cross, a space, 14 kana bytes holding one long-vowel mark 0xd2): Tab, with the JP sink closed (in-level
/// lookups) and open (the title menu drawn by the engine's font); Circle on the same list is Enter.
#[test]
fn the_jp_continue_without_saving_line_names_tab() {
	let _g = crate::retail::pcopts::globals_guard();
	let raw = line(CROSS, &[&[0xd2u8][..], &[0x97; 13]].concat());
	crate::retail::disc::tests::as_jp(|| {
		assert!(text_px(&raw[1..]) + text_px(b"Tab") > LEGEND_FIT_PX, "wider than PAL's box even by Japan's table");
		let closed = substitute_text(&raw, ctx(JP_NEW_GAME), 0).unwrap();
		assert!(closed.starts_with(b"Tab "), "sink closed: {closed:?}");
		assert!(crate::frontend_jp::begin(), "the JP sink opens");
		let open = substitute_text(&raw, ctx(JP_NEW_GAME), 0);
		let _ = crate::frontend_jp::take();
		assert!(open.unwrap().starts_with(b"Tab "), "sink open");
		let select = substitute_text(&line(CIRCLE, &[0x97; 3]), ctx(JP_NEW_GAME), 0).unwrap();
		assert!(select.starts_with(b"Enter "), "{select:?}");
		// Review B24 B m3: the either-button lead pair is Circle on this list, so it reads Enter as well.
		let pair = substitute_text(&[CIRCLE, b'/', CROSS, b' ', b'X'], ctx(JP_NEW_GAME), 0).unwrap();
		assert_eq!(pair, b"Enter X");
	});
}

/// PAL / USA: a line too wide for the 129 px box keeps its key name and loses the label's right end (b26 F; the "label alone" arm is gone).
#[test]
fn pal_keeps_the_key_name_of_a_wide_line() {
	let _g = crate::retail::pcopts::globals_guard();
	let raw = line(CROSS, &[0xd2; 14]);
	let o = substitute_text(&raw, ctx(Screen { id: 0x1f, ..DEFAULT }), 0).unwrap();
	assert!(o[0].is_ascii_graphic(), "{o:?}");
	assert!(text_px(&o) <= LEGEND_FIT_PX + 1 || !o.contains(&b' '), "{o:?}");
}
