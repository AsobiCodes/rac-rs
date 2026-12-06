//! The Help tab in the "Modern 2.0" skin (build 100, package R1b): the game's own Help rows as chamfer rows (gold selection, locked
//! ones dim) under a section line, and a navy detail panel with a cyan edge (the picture's hole forbids the 9-slice art panel):
//! the row's name in gold, the game's one-line description in the body colour, retail's picture in the hole, the gold primary button.
//! Same `GridBuilt` contract as 1.0 (one column of cells, the hole + uv for `place_preview`, the button rect).
use super::*;
use rac_engine::ui::kit::skin2::{self, col, grid};
use rac_engine::ui::prim::{Prim, Symbol};

const ROW2_H: f32 = 44.0;
const ROW2_GAP: f32 = 8.0;
/// Where the picture shows inside the detail panel.
/// [b101 D3] shorter (ends 8 above the button at y 566) and lower (under the third description line).
const VIEW2: Rect = Rect::new(806.0, 326.0, 341.0, 232.0);
/// [b101 D1] the rows start under the section heading (y 219) like `pause_grid2::AREA`.
const ROWS_Y: f32 = 244.0;
/// [b101 D3] description lines above the picture.
const DESC2_LINES: usize = 3;

pub(super) fn build(f: &Facts, m: &dyn TextMeasure, labels: &[String], l: &super::super::pause::List<'_>, sel: usize) -> GridBuilt {
	let mut out = Vec::new();
	let area = grid::GRID_AREA;
	skin2::section(&mut out, area.x, grid::SECTION_Y, area.w, &(f.text)(TAB_IDS[TAB_HELP]), "");
	let (mut cells, mut targets) = (Vec::new(), Vec::new());
	// [b102 H6] more rows than fit above the footer (hint row top 640) shrink their pitch.
	// [b102 review A m2] the gap shrinks with the pitch, so any row count ends at 640 without overlap (a 24 px floor ran past it at 13+).
	let frac = ROW2_H / (ROW2_H + ROW2_GAP);
	let pitch = ((640.0 - ROWS_Y) / (labels.len().max(1) as f32 - 1.0 + frac)).min(ROW2_H + ROW2_GAP);
	let row_h = pitch * frac;
	for (i, label) in labels.iter().enumerate() {
		let r = Rect::new(area.x + 15.0, ROWS_Y + i as f32 * pitch, area.w - 15.0, row_h);
		let enabled = l.rows[i].enabled;
		skin2::row_box(&mut out, r, skin2::CUT_ROW, i == sel, !enabled);
		let (lc, _) = skin2::row_colours(i == sel, !enabled);
		skin2::text(&mut out, r.x + 20.0, r.cy(), FontRole::Medium, 17.0, lc, Align::Left, r.w - 40.0, 0.0, label);
		cells.push(r);
		targets.push(Some((l.addr, i as u32)));
	}
	let src = picture_src();
	let hole = crop::display_rect(VIEW2, src);
	let panel = grid::SIDE_PANEL;
	out.extend(holed_panel(panel, hole, 16.0, col::NAVY.tint(0.92), Border { width: 1.0, colour: col::fade(col::CYAN, 0.45) }));
	let (x, w) = (panel.x + 46.0, panel.w - 92.0);
	let name_col = if l.rows[sel].enabled { col::GOLD_LIGHT } else { col::fade(col::TEXT2, col::DIM_ALPHA + 0.2) };
	skin2::text(&mut out, x, panel.y + 40.0, FontRole::Condensed, 28.0, name_col, Align::Left, w, 0.03, &upper(&labels[sel]));
	if let Some(desc) = f.extra.help_desc.map(|id| (f.text)(id)).filter(|s| !s.is_empty()) {
		for (i, line) in wrap(m, FontRole::Regular, 15.0, &desc, w, DESC_LINES.min(DESC2_LINES)).iter().enumerate() {
			skin2::text(&mut out, x, panel.y + 74.0 + i as f32 * 22.0, FontRole::Regular, 15.0, col::BODY, Align::Left, w, 0.0, line);
		}
	}
	out.push(Prim::RRect { rect: hole, radius: 0.0, fill: col::WHITE.tint(0.0), border: Some(Border { width: 1.0, colour: col::CARD_BORDER }) });
	let btn = Rect::new(panel.x + 70.0, panel.bottom() - 74.0, panel.w - 140.0, 44.0);
	let button = cross_hint(f).map(|label| {
		crate::modern_menu::style::lead2::button(&mut out, btn, true, f.device, f.glyphs, Symbol::Cross, &label);
		btn
	});
	let groups = vec![GridGroup { addr: l.addr, rows: labels.len() as u32, cols: 1, first: 0 }];
	GridBuilt { prims: out, cells, targets, groups, hole, uv: uv_of(src), flat_sel: l.cursor, button, ring: None, upgrade: None }
}
