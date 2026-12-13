//! [b83 PB] Tests of the Upgrade button's look (pause_upgrade.rs).
use super::pause_grid::BUTTON;
use super::pause_upgrade::*;
use rac_engine::ui::input::Device;
use rac_engine::ui::kit::text::FixedAdvance;
use rac_engine::ui::prim::Prim;

const FIXED: FixedAdvance = FixedAdvance(0.5);

#[test]
fn the_button_sits_beside_equip_inside_the_detail_panel() {
	assert!(RECT.x >= BUTTON.right() + 8.0 && RECT.y == BUTTON.y && RECT.h == BUTTON.h);
	// the detail viewport ends at 1208, the detail panel at 1232
	assert!(RECT.right() <= 1208.0);
}

#[test]
fn the_cap_follows_the_device() {
	assert_eq!(cap(Device::Keyboard), "U");
	assert_ne!(cap(Device::Pad), "U");
}

#[test]
fn the_button_and_hint_draw_their_label() {
	let mut out = Vec::new();
	let b = draw_button(&mut out, &FIXED, Device::Keyboard, 2);
	assert_eq!(b, RECT);
	let h = draw_hint(&mut out, &FIXED, Device::Keyboard, 9, 900.0);
	assert!(h.right() <= 900.0 + 8.0, "left of the first hint");
	let texts: Vec<&str> = out.iter().filter_map(|p| if let Prim::Text(t) = p { Some(t.text.as_str()) } else { None }).collect();
	assert!(texts.contains(&"Verbessern"));
	assert!(texts.contains(&"Potenzia"), "a language past the table clamps to the last");
	assert!(texts.contains(&"U"));
}

#[test]
fn japanese_names_break_between_characters_latin_names_at_spaces() {
	use rac_engine::ui::prim::FontRole;
	// FIXED: 0.5 em at px 20 = 10 per character
	let w = |s: &str| super::pause_grid::wrap(&FIXED, FontRole::Regular, 20.0, s, 50.0, 2);
	assert_eq!(w("ブラスターガン改良型"), vec!["ブラスター", "ガン改良型"]);
	assert_eq!(w("あいうえおかきくけこさしす"), vec!["あいうえお", "かきくけこ"], "cut at max_lines");
	assert_eq!(w("Bomb Glove"), vec!["Bomb", "Glove"]);
}
