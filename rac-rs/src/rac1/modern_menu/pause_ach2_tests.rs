//! Tests of the Modern 2.0 Achievements card texts (`pause_ach2.rs`): structure only.
use super::*;
use rac_engine::ui::skin::{scoped, Skin};

fn built(prog: Option<f32>) -> AchCard {
	AchCard { index: 0, name: "N".into(), desc: "D".into(), grade: [1.0, 0.8, 0.2], unlocked: false, prog }
}

#[test]
fn a_counting_card_draws_a_bar_and_the_focus_name_is_gold() {
	scoped(Skin::V2, || {
		let r = Rect::new(100.0, 200.0, 560.0, 68.0);
		let (mut with, mut without) = (Vec::new(), Vec::new());
		card(&mut with, r, &built(Some(0.3)), true);
		card(&mut without, r, &built(None), false);
		assert!(with.len() > without.len());
		let gold = with.iter().any(|p| matches!(p, Prim::Text(t) if t.text == "N" && t.colour == col::GOLD_LIGHT));
		assert!(gold);
		let plain = without.iter().any(|p| matches!(p, Prim::Text(t) if t.text == "N" && t.colour == col::GOLD_LIGHT));
		assert!(!plain);
	});
}
