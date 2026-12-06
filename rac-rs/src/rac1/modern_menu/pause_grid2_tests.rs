//! Tests of the Modern 2.0 Weapons / Gadgets / Items pages (`pause_grid2.rs`): the layout stays inside the cell area, the hex hit
//! matches the drawn hexagon, the selection and the preview hole, the side panel's buttons; the 1.0 page is untouched.
use super::*;
use crate::modern_menu::pause_grid_tests::{extra, gadgets, items, view, weapons};
use crate::modern_menu::pause_tests::{facts, text_of};
use crate::retail::menu_model::pages::Page;
use rac_engine::ui::font::FontMeasure;
use rac_engine::ui::kit::skin2::{col, grid};
use rac_engine::ui::prim::Prim;
use rac_engine::ui::prim::Rect;
use rac_engine::ui::skin::{scoped, scoped_cards, Skin};

fn built(page: Page, g: Vec<crate::retail::menu_model::extra::GridFacts>, cursor: u32) -> GridBuilt {
	let cursors: Vec<u32> = (0..g.len()).map(|i| if i == 0 { cursor } else { 0 }).collect();
	let v = view(page, &g, &cursors, 0, Some("Equip"));
	let x = extra(g);
	build_with(&facts(&v, &x, &text_of), &FontMeasure, &Knobs::DEFAULT).unwrap()
}

#[test]
fn honeycomb_cells_sit_in_the_area_and_hit_like_they_draw() {
	let b = scoped(Skin::V2, || scoped_cards(false, || built(Page::Weapons, vec![weapons()], 1)));
	assert_eq!(b.cells.len(), 15);
	for r in &b.cells {
		assert!(r.x >= 100.0 && r.right() <= 725.0 && r.y >= 230.0 && r.bottom() <= 645.0, "{r:?}");
	}
	scoped(Skin::V2, || {
		let c = b.cells[4];
		assert_eq!(b.cell_at(c.cx(), c.cy()), Some(4));
		// the plate's corner is outside its hexagon
		assert_ne!(b.cell_at(c.x + 0.5, c.y + 0.5), Some(4));
	});
	assert!(b.hole.w > 0.0 && b.hole.x >= 780.0 && b.hole.right() <= 1173.0 && b.hole.bottom() <= 207.0 + grid::ART_BOX_H);
	assert!(b.button.is_some() && b.upgrade.is_some());
}

#[test]
fn cards_and_gadget_groups_fit() {
	let b = scoped(Skin::V2, || scoped_cards(true, || built(Page::Weapons, vec![weapons()], 0)));
	assert_eq!(b.cells.len(), 15);
	let g = scoped(Skin::V2, || scoped_cards(false, || built(Page::Gadgets, gadgets(), 0)));
	assert_eq!(g.cells.len(), 6 + 3 + 3 + 2);
	assert!(g.cells.iter().all(|r| r.bottom() <= 645.0 && r.x >= 100.0 && r.right() <= 725.0));
	let i = scoped(Skin::V2, || built(Page::Items, vec![items()], 0));
	assert_eq!(i.cells.len(), 9);
}

#[test]
fn selection_is_gold_and_the_hole_stays_clear() {
	let b = scoped(Skin::V2, || scoped_cards(false, || built(Page::Weapons, vec![weapons()], 0)));
	let has_gold_name = b.prims.iter().any(|p| matches!(p, Prim::Text(t) if t.colour == col::GOLD));
	assert!(has_gold_name, "the item name is gold");
	// no fill rect of the side panel covers the hole's centre
	let (cx, cy) = (b.hole.cx(), b.hole.cy());
	let covered = b.prims.iter().any(|p| matches!(p, Prim::RRect { rect, border: None, fill, radius } if *radius == 0.0 && fill.a > 0 && rect.contains(cx, cy)));
	assert!(!covered, "the preview hole is not filled");
}

#[test]
fn modern_one_page_is_unchanged_by_the_new_code() {
	let a = scoped(Skin::V1, || built(Page::Weapons, vec![weapons()], 0));
	assert_eq!(a.hole.w > 0.0, true);
	assert_eq!(a.button, Some(BUTTON_1));
}

const BUTTON_1: Rect = Rect::new(672.0, 592.0, 260.0, 44.0);
