//! [JP] The R&C1 pack's Japanese for its PC-added words on the Japanese disc (engine `ui::ja`: the swap happens where the engine
//! measures, wraps and draws a UI text; this file only hands in the table and the switch). Table: `ja_ui.tsv` (TSV, `en<TAB>ja`).
pub const TSV: &str = include_str!("ja_ui.tsv");

/// Hands the table to the engine and turns the swap on for a Japanese disc (off = PAL / USA, every text as it is).
pub fn register(jp: bool) {
	rac_engine::ui::ja::set_pack_table(TSV);
	rac_engine::ui::ja::set_on(jp);
}

#[cfg(test)]
mod tests {
	use rac_engine::ui::ja::{Table, ENGINE_TSV};

	/// Tour b14 faults A / C / D: the eyebrow parts, the Controls hint and the Galactic Map counts have rows.
	#[test]
	fn tour_b14_rows() {
		let t = Table::from_tsvs(&[ENGINE_TSV, super::TSV]);
		for (en, ja) in [("2nd key", "2つめの キー"), ("3 of 4", "3 / 4"), ("5 of 18 planets found", "みつけた わくせい 5 / 18"), ("Display", "ひょうじ"), ("Screen", "がめん"), ("Default", "ひょうじゅん"), ("Windowed", "ウィンドウ"), ("Gameplay", "ゲームプレイ")] {
			assert_eq!(t.get(en), ja, "{en}");
		}
		assert!(!t.get("Sea of Fire").contains(" / "), "a `num` hole takes numbers only");
	}
}

#[cfg(test)]
#[path = "ja_ui_tests.rs"]
mod complete; // [JP b18 X] completeness of the Japanese table
