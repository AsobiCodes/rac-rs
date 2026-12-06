//! Tests of the Modern 2.0 Controls table (`pause_keys2.rs`): the plain 1.0 hit geometry stays, keys are keycaps, no 1.0 colours.
use super::*;
use crate::kbm_actions::TABLE;
use rac_engine::input::kbm::{Binds, Cap};
use rac_engine::ui::skin::{scoped, Skin};

#[test]
fn the_2_0_table_draws_keycaps_a_gold_row_and_the_hint_chips() {
	let rows = rows_of(&TABLE, &Binds::defaults(&TABLE), 0, false, false);
	let k = KeysBuilt { caption: "Controls".into(), cols: ["a".into(), "b".into(), "c".into()], rows, lang: 0, device: Device::Keyboard, glyphs: GlyphSet::Letters };
	let mut ui = Ui::default();
	ui.follow(&k.rows);
	let v1 = draw(&k, &ui, Cap::Idle, 0, Vec::new());
	let v2 = scoped(Skin::V2, || draw(&k, &ui, Cap::Idle, 0, Vec::new()));
	assert_ne!(v1, v2);
	let texts = |l: &[Prim]| l.iter().filter(|p| matches!(p, Prim::Text(t) if t.text == "Tab" || t.text == "Del")).count();
	assert_eq!(texts(&v2), 2, "Tab and Del as keycaps");
	assert!(v2.iter().any(|p| matches!(p, Prim::Text(t) if t.colour == rac_engine::ui::kit::skin2::col::GOLD_LIGHT)), "the focused row is gold");
	ui.notice = Some((Clear::Refused, 100));
	assert!(scoped(Skin::V2, || draw(&k, &ui, Cap::Idle, 200, Vec::new())).len() > v2.len());
}
