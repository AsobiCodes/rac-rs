//! The Quick Select page in the "Modern 2.0" skin (build 100, package R1b): the two grids the game keeps on this page (weapons,
//! gadgets) as hex plates (or chamfer cards with `menugrid=cards`) with the game's own item pictures, and the ring in a side panel:
//! eight slot plates on a circle, the cursor slot gold with the ring, its item's name in gold in the middle, the two turn arrows and
//! the gold Equip button. Same `GridBuilt` contract as 1.0 (cells, targets, ring rects, button), so the host's keys / mouse stay.
use super::*;
use rac_engine::ui::kit::skin2::{self, col, grid, Look};
use rac_engine::ui::prim::{Prim, Symbol};
use crate::retail::menu_model::extra::GridFacts;

const R2: f32 = 128.0;
const SLOT2: f32 = 58.0;
const ARROW2: f32 = 34.0;

fn centre() -> (f32, f32) {
	(grid::SIDE_PANEL.cx(), grid::SIDE_PANEL.y + 168.0)
}

fn slot_at(i: u32) -> (f32, f32) {
	let (cx, cy) = centre();
	let a = i as f32 * std::f32::consts::FRAC_PI_4 - std::f32::consts::FRAC_PI_2;
	(cx + a.cos() * R2, cy + a.sin() * R2)
}

/// The ring panel's drawing.
fn ring(out: &mut Vec<Prim>, f: &Facts, r: &RingFacts) -> RingBuilt {
	skin2::side_panel(out, grid::SIDE_PANEL);
	let (cx, cy) = centre();
	let mut slots = [Rect::new(0.0, 0.0, 0.0, 0.0); 8];
	for (i, hit) in slots.iter_mut().enumerate() {
		let (sx, sy) = slot_at(i as u32);
		*hit = Rect::new(sx - SLOT2 / 2.0, sy - SLOT2 / 2.0, SLOT2, SLOT2);
		let id = r.ids[i];
		let look = if i as u32 == r.cursor { Look::Selected } else if id != 0 { Look::Owned } else { Look::Empty };
		skin2::plate(out, sx, sy, SLOT2, look);
		if id != 0 {
			let pic = Rect::new(sx - SLOT_PIC / 2.0, sy - SLOT_PIC / 2.0, SLOT_PIC, SLOT_PIC);
			if !icons::draw_item(out, id, pic, WHITE) {
				icon(out, pic, true);
			}
		}
		let c = if i as u32 == r.cursor { col::GOLD } else { col::LABEL };
		skin2::text(out, sx, sy + SLOT2 * 0.5 + 9.0, FontRole::SemiBold, 11.0, c, Align::Center, 0.0, 0.1, &(i + 1).to_string());
	}
	let mid = r.ids[(r.cursor & 7) as usize];
	let name = if mid == 0 { String::new() } else { (f.text)(crate::inventory::name_text(mid)) };
	skin2::text(out, cx, cy - 8.0, FontRole::Condensed, 22.0, col::GOLD_LIGHT, Align::Center, 2.0 * (R2 - SLOT2), 0.02, &upper(&name));
	let prev = Rect::new(cx - 20.0 - ARROW2, cy + 26.0, ARROW2, ARROW2);
	let next = Rect::new(cx + 20.0, cy + 26.0, ARROW2, ARROW2);
	for (rect, glyph) in [(prev, "<"), (next, ">")] {
		skin2::chamfer(out, rect, 6.0, col::CARD_TOP, col::CARD_BOTTOM, Some((skin2::LINE, col::CARD_BORDER)), None);
		skin2::text(out, rect.cx(), rect.cy(), FontRole::Condensed, 22.0, col::TEXT, Align::Center, 0.0, 0.0, glyph);
	}
	RingBuilt { slots, prev, next, cursor: r.cursor }
}

/// [b101 D2] The cell area under the section line (y 219): starts at 244 and ends at the side panel's bottom, like `pause_grid2::AREA`.
const AREA2: Rect = Rect::new(107.0, 244.0, 611.0, 396.0);
const GROUP_GAP: f32 = 12.0;

/// The scale that fits every group (their spans plus the gaps) into `AREA2`; never above 1, never under a quarter.
fn fit(grids: &[&GridFacts], cards: bool) -> f32 {
	let spans: Vec<(f32, f32)> = grids.iter().map(|g| grid::span(g.cols.max(1) as usize, g.rows.max(1) as usize, grid::pitch(g.cols.max(1) as usize, cards))).collect();
	let gaps = grids.len().saturating_sub(1) as f32 * GROUP_GAP;
	let sum_h = spans.iter().map(|s| s.1).sum::<f32>().max(1.0);
	let max_w = spans.iter().map(|s| s.0).fold(1.0, f32::max);
	((AREA2.h - gaps) / sum_h).min(AREA2.w / max_w).clamp(0.25, 1.0)
}

/// One grid's cells (plates or cards), scaled by `k`, drawn; returns their rects and the next free y.
fn cells_of(out: &mut Vec<Prim>, ring: &RingFacts, g: &GridFacts, y: f32, k: f32, flat0: usize, sel: usize) -> (Vec<Rect>, f32) {
	let cards = rac_engine::ui::skin::cards();
	let (cols, rows) = (g.cols as usize, g.rows as usize);
	let p = grid::pitch(cols, cards).scaled(k);
	let (w, _) = grid::span(cols, rows, p);
	let origin = (grid::GRID_AREA.x + (grid::GRID_AREA.w - w) * 0.5, y);
	let rects = grid::cells_with(cols, rows, origin, p, g.cells.len());
	for (k, (c, r)) in g.cells.iter().zip(&rects).enumerate() {
		let look = if flat0 + k == sel { Look::Selected } else if c.owned { Look::Owned } else { Look::Empty };
		if cards {
			skin2::boxed(out, *r, look);
		} else {
			skin2::plate(out, r.cx(), r.cy(), r.w, look);
		}
		let pic = Rect::new(r.cx() - r.h * 0.3, r.cy() - r.h * 0.3, r.h * 0.6, r.h * 0.6);
		if c.id != 0 && !icons::draw_item(out, c.id, pic, if c.owned { WHITE } else { WHITE.tint(0.3) }) {
			icon(out, pic, c.owned);
		}
		if c.owned && c.id != 0 && ring.ids.contains(&c.id) {
			let d = Rect::new(r.cx() + r.h * 0.2, r.cy() - r.h * 0.34, 8.0, 8.0);
			out.push(Prim::RRect { rect: d, radius: 4.0, fill: col::GOLD, border: None });
		}
	}
	let (_, h) = grid::span(cols, rows, p);
	(rects, y + h + GROUP_GAP)
}

pub(super) fn build(f: &Facts, grids: &[&GridFacts], groups: Vec<GridGroup>, r: RingFacts, flat_sel: usize, sel: usize) -> GridBuilt {
	let mut out = Vec::new();
	skin2::section(&mut out, grid::GRID_AREA.x, grid::SECTION_Y, grid::GRID_AREA.w, &(f.text)(TAB_IDS[TAB_QUICK]), "");
	let k = fit(grids, rac_engine::ui::skin::cards());
	let (mut cells, mut targets, mut y, mut flat) = (Vec::new(), Vec::new(), AREA2.y, 0usize);
	for g in grids {
		let (rects, ny) = cells_of(&mut out, &r, g, y, k, flat, sel);
		for k in 0..rects.len() {
			targets.push(Some((g.addr, k as u32)));
		}
		flat += rects.len();
		cells.extend(rects);
		y = ny;
	}
	let ring_built = ring(&mut out, f, &r);
	let label = (f.text)(T_EQUIP);
	let btn = Rect::new(grid::SIDE_PANEL.x + 70.0, grid::SIDE_PANEL.bottom() - 98.0, grid::SIDE_PANEL.w - 140.0, 44.0);
	let button = (!label.is_empty()).then(|| {
		crate::modern_menu::style::lead2::button(&mut out, btn, true, f.device, f.glyphs, Symbol::Cross, &label);
		btn
	});
	GridBuilt { prims: out, cells, targets, groups, hole: Rect::new(0.0, 0.0, 0.0, 0.0), uv: [0.0; 4], flat_sel, button, ring: Some(ring_built), upgrade: None }
}
