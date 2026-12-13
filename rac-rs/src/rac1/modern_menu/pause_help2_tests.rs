//! Tests of the Modern 2.0 Help page (`pause_help2.rs`): rows, the picture hole inside the detail panel, the gold name.
use super::super::pause_tests::{facts, text_of, view_of};
use super::*;
use crate::retail::menu_model::extra::Extra;
use crate::retail::menu_model::pages::Page;
use rac_engine::ui::kit::skin2::{col, grid};
use rac_engine::ui::prim::Prim;
use rac_engine::ui::skin::{scoped, Skin};

#[test]
fn the_2_0_help_page_has_rows_a_hole_in_the_side_panel_and_a_gold_name() {
	scoped(Skin::V2, || {
		let rows: Vec<(u16, bool)> = [0x4fd5, 0x4ef1, 0x4ef2, 0x4ee2, 0x4ee3].iter().map(|&i| (i, true)).collect();
		let v = view_of(Page::Help, &rows, 1);
		let g = build(&facts(&v, &Extra::default(), &text_of), &rac_engine::ui::font::FontMeasure).expect("builds");
		assert_eq!(g.cells.len(), 5);
		assert_eq!(g.flat_sel, 1);
		let p = grid::SIDE_PANEL;
		assert!(g.hole.w > 0.0 && g.hole.x >= p.x && g.hole.right() <= p.right() && g.hole.y >= p.y && g.hole.bottom() <= p.bottom());
		assert!(g.cells.iter().all(|c| c.right() <= grid::GRID_AREA.right() + 1.0));
		let want = text_of(0x4ef1).to_uppercase();
		assert!(g.prims.iter().any(|p| matches!(p, Prim::Text(t) if t.colour == col::GOLD_LIGHT && t.text == want)));
	});
}

#[test]
fn help_rows_start_under_the_heading_and_the_picture_clears_the_button_and_text() {
	scoped(Skin::V2, || {
		let rows: Vec<(u16, bool)> = [0x4fd5, 0x4ef1, 0x4ef2, 0x4ee2, 0x4ee3].iter().map(|&i| (i, true)).collect();
		let v = view_of(Page::Help, &rows, 1);
		let g = build(&facts(&v, &Extra::default(), &text_of), &rac_engine::ui::font::FontMeasure).expect("builds");
		assert!(g.cells[0].y >= 244.0, "the first row is under the section heading (y 219), y {}", g.cells[0].y);
		let btn_y = grid::SIDE_PANEL.bottom() - 74.0; // the button's top (the test's facts carry no Cross hint, so it is not in `g.button`)
		assert!(g.hole.bottom() <= btn_y, "the picture ends above the button: {} vs {}", g.hole.bottom(), btn_y);
		// the description's last line (3 lines from panel.y + 74, 22 apart, ~14 high) ends above the picture
		assert!(g.hole.y >= grid::SIDE_PANEL.y + 74.0 + 2.0 * 22.0 + 14.0, "the picture starts under the 3rd description line, y {}", g.hole.y);
		let lines = g.prims.iter().filter(|p| matches!(p, Prim::Text(t) if t.px == 15.0 && t.x == grid::SIDE_PANEL.x + 46.0 && t.y > grid::SIDE_PANEL.y + 60.0)).count();
		assert!(lines <= 3, "at most 3 description lines, got {lines}");
	});
}
