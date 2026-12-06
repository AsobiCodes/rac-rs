//! Tests of the vendor page in the Modern 2.0 skin (`vendor2.rs`): same hit rects and portrait hole as 1.0, gold selection, buttons.
use super::vendor::*;
use crate::retail::shop_view::tests::{Ram, STOCK};
use crate::retail::shop_view::ShopView;
use rac_engine::ui::font::FontMeasure;
use rac_engine::ui::input::{Device, GlyphSet};
use rac_engine::ui::skin::{scoped, Skin};

fn view(bolts: u32, sel: u32, stage: u32) -> ShopView {
	Ram::shop(&STOCK, &[(10, 22), (16, 150)], bolts, sel, stage).view(true).expect("a shop")
}

fn page(v: &ShopView, buyall: bool) -> Built {
	let names = vec!["Bomb Glove".to_string(), "Pyrocitor Ammo".to_string(), "Blaster Ammo".to_string()];
	build(&Facts { view: v, names: &names, focus: None, buyall, scroll: 0, lang: 0, device: Device::Keyboard, glyphs: GlyphSet::PlayStation }, &FontMeasure).expect("the page builds")
}

#[test]
fn v2_keeps_the_layout_hit_rects_and_the_portrait_hole_of_v1() {
	for (bolts, sel, stage) in [(100_000, 0, 1), (10, 1, 1), (100_000, 1, 2)] {
		let v = view(bolts, sel, stage);
		let a = page(&v, false);
		let b = scoped(Skin::V2, || page(&v, false));
		assert_eq!(a.rows, b.rows);
		assert_eq!(a.portrait, b.portrait);
		assert_eq!(a.buy, b.buy);
		assert_eq!(a.refill, b.refill);
		assert_eq!(a.confirm.is_some(), b.confirm.is_some());
		assert_eq!(a.cancel.is_some(), b.cancel.is_some()); // the 2.0 prompt has its own buttons; the host reads them from `Built`
		assert_eq!(a.hints.len(), b.hints.len());
		assert_ne!(a.prims, b.prims);
		assert!(!b.prims.is_empty());
	}
}

#[test]
fn v2_buy_all_row_card_builds() {
	let v = view(100_000, 0, 1);
	let b = scoped(Skin::V2, || page(&v, true));
	assert!(b.buyall && b.portrait.is_some());
}

/// Every scrim-coloured full-plane strip of `prims` (radius 0, no border) as rects.
fn scrim_rects(prims: &[rac_engine::ui::prim::Prim]) -> Vec<rac_engine::ui::prim::Rect> {
	use rac_engine::ui::kit::skin2::col;
	use rac_engine::ui::prim::Prim;
	prims.iter().filter_map(|p| match p { Prim::RRect { rect, radius, fill, border: None } if *radius == 0.0 && *fill == col::NAVY_SCRIM => Some(*rect), _ => None }).collect()
}

fn covers(r: &rac_engine::ui::prim::Rect, x: f32, y: f32) -> bool {
	x >= r.x && x < r.right() && y >= r.y && y < r.bottom()
}

#[test]
fn v2_scrim_is_cut_round_the_portrait_hole_but_covers_the_rest() {
	let v = view(100_000, 0, 1);
	let b = scoped(Skin::V2, || page(&v, false));
	let hole = b.portrait.expect("the portrait hole");
	let strips = scrim_rects(&b.prims);
	assert!(!strips.is_empty(), "the scrim is there");
	// Over the hole's corners and centre no scrim strip lies (an unclipped full-plane scrim would cover all of them).
	for (x, y) in [(hole.x + 1.0, hole.y + 1.0), (hole.cx(), hole.cy()), (hole.right() - 1.0, hole.bottom() - 1.0)] {
		assert!(!strips.iter().any(|r| covers(r, x, y)), "scrim over the hole at {x},{y}");
	}
	// Elsewhere it still covers the page (list, header, below the hole, far corners).
	for (x, y) in [(300.0, 300.0), (640.0, 60.0), (hole.cx(), hole.bottom() + 5.0), (-4000.0, -4000.0), (4000.0, 4000.0)] {
		assert!(strips.iter().any(|r| covers(r, x, y)), "no scrim at {x},{y}");
	}
}

#[test]
fn v2_header_bar_is_clear_of_the_frame_top_edge() {
	use rac_engine::ui::prim::Prim;
	let v = view(100_000, 0, 1);
	let b = scoped(Skin::V2, || page(&v, false));
	let top = b.prims.iter().filter_map(|p| match p { Prim::Text(t) if t.px >= 28.0 && t.px <= 30.0 => Some(t.y), _ => None }).fold(f32::MAX, f32::min);
	assert!(top >= 60.0, "[b102 H2: centred in the bar] the page title is below the frame edge and the top notch, y {top}");
}
