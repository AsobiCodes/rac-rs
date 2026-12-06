//! The planet map and mission list in the "Modern 2.0" skin (build 100, package R1d): the same page as `map::build` (same panels,
//! pictures and keys) with navy panels and a cyan edge, gold planet name, chamfer key rows and a keycap-style hint row. The pause shell
//! (tab bar, frame) is the engine's. `map::build` branches here once; Modern 1.0 is untouched. The picture panels have holes for the
//! game's own pictures, so they are navy plates (a 9-slice art panel would cover the pictures).
//! [b102 R1T] The 2.0 pause shell's tab row sits lower than 1.0's (its content starts at the kit's `SIDE_PANEL.y` 187, as every
//! other 2.0 pause page), so 1.0's rects (from y 116) ran over the tab row: the page has its own rects in the kit's content area,
//! the left column = `GRID_AREA`'s x / width, the right column = `SIDE_PANEL`, the hint row on `HINT_Y` right-aligned to the panel.
use super::super::crop::{display_rect, inset, uv_of};
use super::super::pause_grid::holed_panel;
use super::super::ship_pic::CARD_FILL;
use super::super::vendor::{rrect, text as plain};
use super::{location_of, name_of, screen_of, unknown_name, Built, Facts, Stage, CROP_INSET, DESC_SRC, GLOBE_SRC, HINT_GAP, KEY_ROWS, LIST_SRC, MAP_SRC, PORTRAIT_SRC};
use rac_engine::ui::inline;
use rac_engine::ui::kit::skin2::{self as s2, col};
use rac_engine::ui::kit::TextMeasure;
use rac_engine::ui::prim::{Align, Border, FontRole, Rect, Rgba};

const PLATE: Rgba = Rgba::rgba(3, 24, 44, 0.78);

/// The content area under the 2.0 tab row: x 107..1193, y 187..640 (the kit's grid area + side panel).
const TOP: f32 = s2::grid::SIDE_PANEL.y;
const BOTTOM: f32 = TOP + s2::grid::SIDE_PANEL.h;
const LEFT_X: f32 = s2::grid::GRID_AREA.x;
const LEFT_W: f32 = s2::grid::GRID_AREA.w;
const RIGHT: Rect = s2::grid::SIDE_PANEL;
/// Panel padding and the gap between two stacked panels.
const PAD: f32 = 16.0;
const GAP: f32 = 16.0;

/// Map stage: the globe + text column (top left), the key list (bottom left), the map (right).
const GLOBE_PANEL: Rect = Rect::new(LEFT_X, TOP, LEFT_W, 233.0);
const GLOBE_BOX: Rect = Rect::new(LEFT_X + PAD, TOP + PAD, 240.0, 233.0 - 2.0 * PAD);
const KEYS_PANEL: Rect = Rect::new(LEFT_X, TOP + 233.0 + GAP, LEFT_W, BOTTOM - (TOP + 233.0 + GAP));
const MAP_PANEL: Rect = RIGHT;
const MAP_BOX: Rect = Rect::new(RIGHT.x + PAD, RIGHT.y + PAD, RIGHT.w - 2.0 * PAD, RIGHT.h - 2.0 * PAD);
/// The text column beside the globe: from the globe box's right edge + 24 to the panel's padding.
const COL_X: f32 = GLOBE_BOX.x + GLOBE_BOX.w + 24.0;
const COL_W: f32 = LEFT_X + LEFT_W - PAD - COL_X;
/// The key cells: two columns of three filling the key panel's padding box.
const CELL_X: f32 = LEFT_X + PAD;
const CELL_Y: f32 = KEYS_PANEL.y + PAD;
const CELL_W: f32 = (LEFT_W - 2.0 * PAD) / 2.0;
const CELL_H: f32 = 52.0;
const CELL_PITCH: f32 = 60.0;

/// Missions stage: the list (left, with the caption over its box), the portrait (top right), the description (bottom right).
const LIST_PANEL: Rect = Rect::new(LEFT_X, TOP, LEFT_W, BOTTOM - TOP);
const CAPTION_Y: f32 = TOP + 26.0;
const LIST_BOX: Rect = Rect::new(LEFT_X + PAD, TOP + 44.0, LEFT_W - 2.0 * PAD, BOTTOM - PAD - (TOP + 44.0));
const PORTRAIT_PANEL: Rect = Rect::new(RIGHT.x, TOP, RIGHT.w, 260.0);
const PORTRAIT_BOX: Rect = Rect::new(RIGHT.x + PAD, TOP + PAD, RIGHT.w - 2.0 * PAD, 260.0 - 2.0 * PAD);
const DESC_PANEL: Rect = Rect::new(RIGHT.x, TOP + 260.0 + GAP, RIGHT.w, BOTTOM - (TOP + 260.0 + GAP));
const DESC_BOX: Rect = Rect::new(RIGHT.x + PAD, DESC_PANEL.y + PAD, RIGHT.w - 2.0 * PAD, DESC_PANEL.h - 2.0 * PAD);
/// The hint row: on the kit's hint line, right-aligned to the right column's edge.
const HINT_CY: f32 = s2::grid::HINT_Y;
const HINT_RIGHT: f32 = RIGHT.x + RIGHT.w;

fn picture_panel(b: &mut Built, settled: bool, panel: Rect, bx: Rect, src: [f32; 4]) {
	let cut = inset(src, CROP_INSET);
	let hole = display_rect(bx, cut);
	if settled {
		b.prims.extend(holed_panel(panel, hole, 4.0, PLATE, Border { width: 1.0, colour: col::CARD_BORDER }));
		b.holes.push((hole, uv_of(cut)));
	} else {
		s2::chamfer(&mut b.prims, panel, s2::CUT_CARD, PLATE, PLATE, Some((1.0, col::CARD_BORDER)), None);
		rrect(&mut b.prims, bx, 4.0, CARD_FILL, None);
	}
}

fn column(b: &mut Built, f: &Facts) {
	let Some(seen) = f.seen else { return };
	let out = &mut b.prims;
	if let Some(id) = seen.planet {
		let loc = location_of(f, id);
		if !loc.is_empty() {
			s2::text(out, COL_X, GLOBE_PANEL.y + 48.0, FontRole::SemiBold, 12.0, col::GOLD_DIM, Align::Left, COL_W, 0.2, &loc);
		}
		s2::text(out, COL_X, GLOBE_PANEL.y + 88.0, FontRole::Condensed, 34.0, col::GOLD, Align::Left, COL_W, 0.0, &name_of(f, id));
		if let Some((found, total)) = f.gold {
			let s = super::super::title::word(&super::super::ship::OF, f.lang).replacen("{}", &found.to_string(), 1).replacen("{}", &total.to_string(), 1);
			s2::text(out, COL_X, GLOBE_PANEL.y + 136.0, FontRole::Regular, 14.0, col::LABEL, Align::Left, COL_W, 0.0, super::super::title::word(&super::super::ship::GOLD, f.lang));
			s2::text(out, COL_X, GLOBE_PANEL.y + 160.0, FontRole::SemiBold, 18.0, col::GOLD, Align::Left, COL_W, 0.0, &s);
		}
	} else if seen.unknown {
		s2::text(out, COL_X, GLOBE_PANEL.y + 88.0, FontRole::Condensed, 34.0, col::TEXT, Align::Left, COL_W, 0.0, &unknown_name(f));
	}
}

/// The key list: chamfer rows in two columns of three; a row with a pad bit is clickable (same cells as 1.0).
fn key_list(b: &mut Built, f: &Facts) {
	s2::chamfer(&mut b.prims, KEYS_PANEL, s2::CUT_CARD, PLATE, PLATE, Some((1.0, col::CARD_BORDER)), None);
	for (i, k) in f.keys.iter().take(KEY_ROWS).enumerate() {
		let (c, r) = ((i / 3) as f32, (i % 3) as f32);
		let cell = Rect::new(CELL_X + c * CELL_W, CELL_Y + r * CELL_PITCH, CELL_W, CELL_H);
		s2::row_box(&mut b.prims, cell, s2::CUT_ROW, false, k.bit == 0);
		let (ink, _) = s2::row_colours(false, k.bit == 0);
		plain(&mut b.prims, cell.x + 20.0, cell.cy(), FontRole::Medium, 15.0, ink, Align::Left, 0.0, 0.0, &k.text);
		if k.bit != 0 {
			b.acts.push((k.bit, cell));
		}
	}
}

fn caption(b: &mut Built, f: &Facts) {
	let Some(seen) = f.seen else { return };
	let out = &mut b.prims;
	if let Some(id) = seen.planet {
		let loc = location_of(f, id);
		if !loc.is_empty() {
			s2::text(out, LIST_BOX.x, CAPTION_Y, FontRole::SemiBold, 12.0, col::GOLD_DIM, Align::Left, 300.0, 0.2, &loc);
		}
		s2::text(out, LIST_BOX.x + LIST_BOX.w, CAPTION_Y, FontRole::SemiBold, 15.0, col::GOLD, Align::Right, 220.0, 0.0, &name_of(f, id));
	} else if seen.unknown {
		s2::text(out, LIST_BOX.x + LIST_BOX.w, CAPTION_Y, FontRole::SemiBold, 15.0, col::TEXT, Align::Right, 220.0, 0.0, &unknown_name(f));
	}
}

fn hint_bar(b: &mut Built, f: &Facts, m: &dyn TextMeasure) {
	if f.keys.is_empty() {
		return;
	}
	let widths: Vec<f32> = f.keys.iter().map(|k| inline::width(m, FontRole::Medium, 15.0, &k.text)).collect();
	let mut x = HINT_RIGHT - widths.iter().sum::<f32>() - HINT_GAP * (f.keys.len() - 1) as f32;
	for (k, w) in f.keys.iter().zip(&widths) {
		plain(&mut b.prims, x, HINT_CY, FontRole::Medium, 15.0, col::LABEL, Align::Left, 0.0, 0.0, &k.text);
		if k.bit != 0 {
			b.acts.push((k.bit, Rect::new(x - 6.0, HINT_CY - 16.0, w + 12.0, 32.0)));
		}
		x += w + HINT_GAP;
	}
}

/// The 2.0 page of `f` (same contract as `map::build`).
pub(super) fn build(f: &Facts, m: &dyn TextMeasure) -> Built {
	let mut b = Built { screen: screen_of(f), prims: Vec::new(), holes: Vec::new(), acts: Vec::new(), stage: f.stage, map_tab: f.tabs.len().saturating_sub(1) };
	match f.stage {
		Stage::Map => {
			picture_panel(&mut b, f.settled, GLOBE_PANEL, GLOBE_BOX, GLOBE_SRC);
			column(&mut b, f);
			key_list(&mut b, f);
			picture_panel(&mut b, f.settled, MAP_PANEL, MAP_BOX, MAP_SRC);
		}
		Stage::Missions => {
			picture_panel(&mut b, f.settled, LIST_PANEL, LIST_BOX, LIST_SRC);
			caption(&mut b, f);
			picture_panel(&mut b, f.settled, PORTRAIT_PANEL, PORTRAIT_BOX, PORTRAIT_SRC);
			picture_panel(&mut b, f.settled, DESC_PANEL, DESC_BOX, DESC_SRC);
			hint_bar(&mut b, f, m);
		}
	}
	b
}
