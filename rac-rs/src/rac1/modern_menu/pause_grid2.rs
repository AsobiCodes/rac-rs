//! The Weapons / Gadgets / Items pause pages in the "Modern 2.0" skin (build 100, package R1a): honeycomb plates (or the chamfered
//! card grid with the launcher key `menugrid=cards`) on the left under a section line, the navy side panel on the right with the
//! preview hole in its art box, the item name in gold, the ammo bar and the Equip / Upgrade buttons. Pure like `build_with`; the
//! 1.0 page stays prim for prim (`pause_grid::build_with` branches once on `skin::v2()` and comes here). The preview picture of
//! the game's own Ratchet / gold panel still shows through the hole, so the side panel is drawn with `holed_panel`.
use super::*;
use rac_engine::ui::kit::skin2::{self, col, grid, Look};
use rac_engine::ui::skin;

/// The side panel's content: the art box (the preview hole), the buttons row.
pub(super) const ART: Rect = Rect::new(780.0, 207.0, 393.0, grid::ART_BOX_H);
/// Equip (primary) and the mod's Upgrade side by side at the panel's foot.
pub(super) const EQUIP: Rect = Rect::new(780.0, 584.0, 190.5, 36.0);
pub(super) const UPGRADE: Rect = Rect::new(982.5, 584.0, 190.5, 36.0);
/// The cell area under the section line.
const AREA: Rect = Rect::new(107.0, 244.0, 611.0, 396.0);
const GROUP_GAP2: f32 = 10.0;
const LABEL_W2: f32 = 80.0;
const SIDE_BOTTOM: f32 = 640.0;

/// Where the cells of every group go (flat order inside each group), and the Gadgets group label anchors (x, centre y).
pub(super) fn layout(page: Page, grids: &[&GridFacts], cards: bool) -> (Vec<Vec<Rect>>, Vec<(f32, f32)>) {
	let label_w = if page == Page::Gadgets { LABEL_W2 } else { 0.0 };
	let pitches: Vec<grid::Pitch> = grids.iter().map(|g| grid::pitch(g.cols.max(1) as usize, cards)).collect();
	let spans: Vec<(f32, f32)> = grids.iter().zip(&pitches).map(|(g, p)| grid::span(g.cols.max(1) as usize, g.rows.max(1) as usize, *p)).collect();
	let gaps = grids.len().saturating_sub(1) as f32 * GROUP_GAP2;
	let sum_h: f32 = spans.iter().map(|s| s.1).sum::<f32>().max(1.0);
	let max_w = spans.iter().map(|s| s.0).fold(1.0, f32::max) + label_w;
	let k = ((AREA.h - gaps) / sum_h).min(AREA.w / max_w).min(1.0).max(0.25);
	let total = sum_h * k + gaps;
	let mut y = AREA.y + (AREA.h - total) * 0.5;
	let (mut out, mut labels) = (Vec::new(), Vec::new());
	for (i, g) in grids.iter().enumerate() {
		let ps = pitches[i].scaled(k);
		let (cols, rows) = (g.cols.max(1) as usize, g.rows.max(1) as usize);
		let (w, h) = grid::span(cols, rows, ps);
		let x = AREA.x + label_w + (AREA.w - label_w - w) * 0.5;
		out.push(grid::cells_with(cols, rows, (x, y), ps, g.cells.len()));
		labels.push((AREA.x, y + h * 0.5));
		y += h + GROUP_GAP2;
	}
	(out, labels)
}

/// The art box's preview hole: the crop's display aspect, centred in the box.
pub(super) fn hole_of(src: [f32; 4]) -> Rect {
	crop::display_rect(ART.inset(2.0), src)
}

fn look_of(c: &GridCell, selected: bool) -> Look {
	if selected {
		Look::Selected
	} else if c.owned {
		Look::Owned
	} else {
		Look::Empty
	}
}

fn ammo_frac(c: &GridCell) -> Option<f32> {
	c.ammo.map(|(n, max)| (n as f32 / max.max(1) as f32).clamp(0.0, 1.0))
}

/// The ammo bar of a hex plate, raised so it sits inside the hexagon's lower part (build 102 H1; the kit's own bar is at 122 / 136).
fn hex_ammo_bar(out: &mut Vec<Prim>, plate: Rect, frac: f32) {
	let k = plate.w / 136.0;
	let r = Rect::new(plate.x + 40.0 * k, plate.y + 105.0 * k, 56.0 * k, (5.0 * k).max(2.0));
	out.push(Prim::RRect { rect: r, radius: 0.0, fill: col::AMMO_BACK, border: None });
	let w = r.w * frac.clamp(0.0, 1.0);
	if w > 0.0 {
		out.push(Prim::RRect { rect: Rect::new(r.x, r.y, w, r.h), radius: 0.0, fill: col::AMMO, border: None });
	}
}

fn draw_hex(out: &mut Vec<Prim>, page: Page, cell: Rect, c: &GridCell, selected: bool) {
	skin2::plate(out, cell.cx(), cell.cy(), cell.w, look_of(c, selected));
	let s = cell.w * 0.5;
	let bx = Rect::new(cell.cx() - s * 0.5, cell.cy() - s * 0.5 - cell.w * 0.03, s, s);
	if c.owned {
		if !picture(out, page, c, bx) {
			icon(out, bx, true);
		}
		if page == Page::Weapons {
			if let Some(fr) = ammo_frac(c) {
				hex_ammo_bar(out, cell, fr);
			}
		}
	} else {
		skin2::text(out, cell.cx(), cell.cy(), FontRole::Condensed, 22.0, col::LABEL, Align::Center, 0.0, 0.0, "?");
	}
}

fn draw_card(out: &mut Vec<Prim>, f: &Facts, page: Page, cell: Rect, c: &GridCell, selected: bool) {
	skin2::boxed(out, cell, look_of(c, selected));
	let s = (cell.h - 16.0).max(8.0);
	let bx = Rect::new(cell.x + 10.0, cell.y + 8.0, s, s);
	let tx = bx.right() + 8.0;
	let tw = (cell.right() - tx - 8.0).max(1.0);
	if !c.owned {
		skin2::text(out, bx.cx(), bx.cy(), FontRole::Condensed, 20.0, col::LABEL, Align::Center, 0.0, 0.0, "?");
		return;
	}
	if !picture(out, page, c, bx) {
		icon(out, bx, true);
	}
	let name = cell_name(f, page, c);
	let cy = if page == Page::Weapons && c.ammo.is_some() { cell.cy() - 8.0 } else { cell.cy() };
	skin2::text(out, tx, cy, FontRole::Medium, 12.0, if selected { col::TEXT } else { col::BODY }, Align::Left, tw, 0.0, &name);
	if let (Page::Weapons, Some(fr)) = (page, ammo_frac(c)) {
		skin2::bar(out, Rect::new(tx, cell.bottom() - 17.0, tw, 4.0), fr, false);
	}
}

/// The side panel's texts and bar for the selected cell, below the art box.
fn detail2(out: &mut Vec<Prim>, f: &Facts, m: &dyn TextMeasure, page: Page, c: &GridCell, has_button: bool) {
	let (x, w) = (ART.x, ART.w);
	let name = if c.owned { upper(&cell_name(f, page, c)) } else { "?".to_string() };
	let y = ART.bottom() + 30.0;
	skin2::text(out, x, y, FontRole::Condensed, 26.0, if c.owned { col::GOLD } else { col::LABEL }, Align::Left, w, 0.03, &name);
	let y2 = y + 34.0;
	if page == Page::Weapons && c.owned {
		match c.ammo {
			Some((n, max)) => {
				skin2::bar(out, Rect::new(x, y2 - 4.0, w - 90.0, 8.0), ammo_frac(c).unwrap_or(0.0), false);
				skin2::text(out, x + w, y2, FontRole::SemiBold, 15.0, col::TEXT, Align::Right, 86.0, 0.0, &format!("{n} / {max}"));
			}
			None => skin2::text(out, x, y2, FontRole::Regular, 14.0, col::LABEL, Align::Left, w, 0.0, &(f.text)(T_NO_AMMO)),
		}
	}
	if page != Page::Items {
		return;
	}
	if let Some(e) = c.owned.then(|| item_entry(c)).flatten() {
		let bottom = if has_button { EQUIP.y - 10.0 } else { SIDE_BOTTOM - 20.0 };
		let max_lines = ((bottom - y2) / 20.0).floor().max(0.0) as usize + 1;
		for (i, l) in wrap(m, FontRole::Regular, 14.0, &(f.text)(e.5), w, max_lines).iter().enumerate() {
			skin2::text(out, x, y2 + i as f32 * 20.0, FontRole::Regular, 14.0, col::BODY, Align::Left, w, 0.0, l);
		}
	}
}

/// The 2.0 page. `tab` indexes `TAB_IDS`; `groups`, `flat_sel` as in `build_with`.
#[allow(clippy::too_many_arguments)]
pub(super) fn build(f: &Facts, m: &dyn TextMeasure, k: &Knobs, page: Page, tab: usize, grids: &[&GridFacts], groups: Vec<GridGroup>, flat_sel: usize, sel: usize) -> GridBuilt {
	let cards = skin::cards();
	let (placed, labels) = layout(page, grids, cards);
	let mut out = Vec::new();
	let total: usize = grids.iter().map(|g| g.cells.len()).sum();
	let owned = grids.iter().flat_map(|g| g.cells.iter()).filter(|c| c.owned).count();
	skin2::section_m(&mut out, m, grid::GRID_AREA.x, grid::SECTION_Y, grid::GRID_AREA.w, &(f.text)(TAB_IDS[tab]), &format!("{owned} / {total}"));
	if page == Page::Gadgets {
		// Zipped (RV6-B2): a group past the 4 named ones gets no label instead of an index panic.
		for (&(x, cy), &id) in labels.iter().zip(T_GROUPS.iter()) {
			skin2::text(&mut out, x, cy, FontRole::Condensed, 13.0, col::LABEL, Align::Left, LABEL_W2 - 8.0, 0.05, &upper(&(f.text)(id)));
		}
	}
	let (mut cells, mut targets, mut chosen) = (Vec::new(), Vec::new(), None);
	for (gi, g) in grids.iter().enumerate() {
		for (ci, c) in g.cells.iter().enumerate() {
			let rect = placed[gi][ci];
			let flat = cells.len();
			if cards {
				draw_card(&mut out, f, page, rect, c, flat == sel);
			} else {
				draw_hex(&mut out, page, rect, c, flat == sel);
			}
			cells.push(rect);
			targets.push(Some((g.addr, ci as u32)));
			if flat == sel {
				chosen = Some(*c);
			}
		}
	}
	let src = preview_src(page, k);
	let hole = hole_of(src);
	out.extend(holed_panel(grid::SIDE_PANEL, hole, 14.0, col::CARD_BOTTOM, Border { width: 1.5, colour: col::CARD_BORDER }));
	out.push(Prim::RRect { rect: ART, radius: 6.0, fill: Rgba::rgba(0, 0, 0, 0.0), border: Some(Border { width: 1.0, colour: col::PILL_BORDER }) });
	let label = cross_hint(f);
	if let Some(c) = chosen {
		detail2(&mut out, f, m, page, &c, label.is_some());
	}
	let button = label.map(|word| {
		crate::modern_menu::style::lead2::button(&mut out, EQUIP, true, f.device, f.glyphs, Symbol::Cross, &word);
		EQUIP
	});
	let upgrade = chosen.filter(|c| c.owned && page == Page::Weapons && button.is_some()).map(|c| (c.id as u32, f.lang));
	GridBuilt { prims: out, cells, targets, groups, hole, uv: uv_of(src), flat_sel, button, ring: None, upgrade }
}
