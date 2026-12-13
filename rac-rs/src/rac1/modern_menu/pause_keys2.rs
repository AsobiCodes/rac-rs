//! The Controls table in the "Modern 2.0" skin (build 100, package R1b): the same table (rows, cells, focus logic) as
//! `pause_keys::draw` at Modern 2.0's own geometry `GEO` (the 2.0 content area under the pause shell's header bar and badge), which
//! `hit` and `cell_rect` also read (`pause_keys::geo`), drawn with the 2.0 widgets: a navy chamfer panel, section lines for the
//! groups, gold chamfer rows, the bindings as keycaps in chamfer cells (gold when focused or waiting), a gold scroll thumb.
use super::*;
use rac_engine::ui::kit::skin2::{self, col, grid};

/// [JP b18 A2] The 2.0 geometry (review B17 P1 / M1: the 1.0 positions put the panel over the shell's tab bar, y 100..156, and its
/// badge, 47..127 x 88..168). The panel starts at the 2.0 content's left edge (`grid::GRID_AREA.x` 107) and at the side panels' top
/// (`grid::SIDE_PANEL.y` 187) and ends with them at 640, above the hint row (centre `grid::HINT_Y` 656: the shell's hint caps
/// `skin2::HINT_CAP_H` 19 high from 646.5, the chips' keycaps `skin2::KEYCAP_H` 20 high from 646). Caption at 211, column heads at
/// 234; 13 rows of 28 (row box 26, cells 22: the 20-high keycap fits) run 246..610; the refusal notice under them, 614..636.
pub(super) const GEO: Geo = Geo {
	px: grid::GRID_AREA.x,
	py: grid::SIDE_PANEL.y,
	pw: 776.0,
	ph: grid::SIDE_PANEL.h,
	list_y: grid::SIDE_PANEL.y + 59.0,
	rh: 28.0,
	label_x: grid::GRID_AREA.x + 24.0,
	cell1_x: grid::GRID_AREA.x + 276.0,
	cell2_x: grid::GRID_AREA.x + 516.0,
	cell_w: 232.0,
};

/// [JP b21 K] `GEO` as the window shows it: a page with no side panel is moved toward the window's middle when the window is wider
/// than 16:9 (`skin2::solo_shift`; 0 at 16:9 and narrower, so today's numbers stay). Draw, `hit` and `cell_rect` read this one value.
pub(super) fn geo_now() -> Geo {
	let dx = skin2::solo_shift(GEO.pw);
	Geo { px: GEO.px + dx, label_x: GEO.label_x + dx, cell1_x: GEO.cell1_x + dx, cell2_x: GEO.cell2_x + dx, ..GEO }
}

/// How far the list clip reaches left of the panel (the selected row's marker: 15 left of the row box at px + 12, 5 wide, 6 px glow).
pub(super) const LIST_CLIP_LEFT: f32 = 24.0;

/// The refusal notice's height (its 13 px line) and its gap under the list.
const NOTICE_H: f32 = 22.0;
const NOTICE_GAP: f32 = 4.0;

fn cell(out: &mut Vec<Prim>, r: Rect, wait: bool, focus: bool) {
	let (top, bottom, edge, glow) = if wait {
		(col::SEL_TOP, col::SEL_BOTTOM, (skin2::LINE_SEL, col::GOLD), Some((col::GOLD.tint(0.5), skin2::GLOW_SEL)))
	} else if focus {
		(col::CARD_TOP, col::CARD_BOTTOM, (skin2::LINE_SEL, col::GOLD_DIM), None)
	} else {
		(col::EMPTY_FILL, col::EMPTY_FILL, (skin2::LINE, col::EMPTY_BORDER), None)
	};
	skin2::chamfer(out, r, 6.0, top, bottom, Some(edge), glow);
}

/// A bound slot: its key as a keycap (the value area of a device / mouse row is plain text), `shared` adds the x2 note.
fn slot_text(out: &mut Vec<Prim>, r: Rect, row: &Row, s: usize, wait: Option<String>, l: usize) {
	let tx = r.x + 10.0;
	if let Some(w) = wait {
		skin2::text(out, tx, r.cy(), FontRole::SemiBold, 13.0, col::GOLD, Align::Left, r.w - 16.0, 0.0, &w);
		return;
	}
	match row {
		Row::Action { slots, shared, .. } => {
			let t = &slots[s];
			if t == "\u{2014}" {
				skin2::text(out, tx, r.cy(), FontRole::SemiBold, 14.0, col::fade(col::LABEL, 0.6), Align::Left, 0.0, 0.0, t);
				return;
			}
			let x = skin2::keycap(out, tx, r.cy(), t);
			if shared[s] {
				skin2::text(out, x + 8.0, r.cy(), FontRole::SemiBold, 12.0, col::GOLD_DIM, Align::Left, 0.0, 0.0, "\u{d7}2");
			}
		}
		Row::Device { value, .. } | Row::Mouse { value, .. } => {
			skin2::text(out, tx, r.cy(), FontRole::SemiBold, 14.0, col::TEXT, Align::Left, r.w - 20.0, 0.0, value);
		}
		_ => {
			let _ = l;
		}
	}
}

fn row_2(out: &mut Vec<Prim>, g: Geo, k: &KeysBuilt, ui: &Ui, cap: kbm::Cap, kk: usize, row: &Row) {
	let (i, l) = (ui.top + kk, k.lang);
	let y = g.list_y + kk as f32 * g.rh;
	let cy = y + g.rh * 0.5;
	let sel = i == ui.row;
	if let Row::Head(h) = row {
		skin2::section(out, g.label_x, cy + 6.0, g.pw - 2.0 * (g.label_x - g.px), h, "");
		return;
	}
	skin2::row_box(out, Rect::new(g.px + 12.0, y + 1.0, g.pw - 34.0, g.rh - 2.0), skin2::CUT_ROW, sel, false);
	let label = match row {
		Row::Action { label, .. } | Row::Device { label, .. } | Row::Reset { label, .. } | Row::Mouse { label, .. } => label,
		Row::Head(h) => h,
	};
	let (lc, _) = skin2::row_colours(sel, false);
	skin2::text(out, g.label_x, cy, FontRole::Medium, 16.0, lc, Align::Left, g.cell1_x - g.label_x - 12.0, 0.0, label);
	let slots = if matches!(row, Row::Action { .. }) { 2 } else if matches!(row, Row::Device { .. } | Row::Mouse { .. }) { 1 } else { 0 };
	for s in 0..slots {
		let r = cell_rect_in(g, kk, s);
		let wait = waiting(row, cap) == Some(s);
		let focus = sel && (ui.slot == s || slots == 1);
		cell(out, r, wait, focus);
		let w = wait.then(|| if matches!(row, Row::Action { pad: true, .. }) { PRESS_PAD[l] } else { PRESS_KEY[l] }.to_string());
		slot_text(out, r, row, s, w, l);
	}
}

fn scroll(out: &mut Vec<Prim>, g: Geo, k: &KeysBuilt, ui: &Ui) {
	if k.rows.len() <= VISIBLE {
		return;
	}
	let track = Rect::new(g.px + g.pw - 14.0, g.list_y, 3.0, VISIBLE as f32 * g.rh);
	out.push(Prim::RRect { rect: track, radius: 1.5, fill: col::TRACK, border: None });
	let th = (track.h * VISIBLE as f32 / k.rows.len() as f32).max(24.0);
	let ty = track.y + (track.h - th) * ui.top as f32 / (k.rows.len() - VISIBLE) as f32;
	out.push(Prim::RRect { rect: Rect::new(track.x, ty, 3.0, th), radius: 1.5, fill: col::GOLD, border: None });
}

/// The hint chips at the left of the hint row (from the panel's left edge): keyboard Tab = 2nd key, Del = clear; pad Square = clear.
fn chips_2(out: &mut Vec<Prim>, g: Geo, k: &KeysBuilt) {
	let (l, y, x0) = (k.lang, grid::HINT_Y, g.px);
	let word = |out: &mut Vec<Prim>, x: f32, w: &str| {
		skin2::text(out, x + 8.0, y, FontRole::Medium, skin2::HINT_PX, col::BODY, Align::Left, 0.0, 0.0, w);
		x + 8.0 + run_width(&FontMeasure, FontRole::Medium, skin2::HINT_PX, w, 0.0) + 22.0
	};
	match k.device {
		Device::Keyboard => {
			let x = skin2::keycap(out, x0, y, "Tab");
			let x = word(out, x, KEY2[l]);
			let x = skin2::keycap(out, x, y, "Del");
			word(out, x, CLEAR[l]);
		}
		Device::Pad => {
			out.push(Prim::Glyph { rect: Rect::new(x0, y - 10.0, 20.0, 20.0), kind: k.glyphs.glyph(Symbol::Square), colour: symbol_colour(Symbol::Square) });
			word(out, x0 + 20.0, CLEAR[l]);
		}
	}
}

pub(super) fn draw(k: &KeysBuilt, ui: &Ui, cap: kbm::Cap, now: u64, mut out: Vec<Prim>) -> Vec<Prim> {
	let (l, g) = (k.lang, geo_now());
	skin2::chamfer(&mut out, Rect::new(g.px, g.py, g.pw, g.ph), skin2::CUT_CARD, col::CARD_TOP, col::CARD_BOTTOM, Some((skin2::LINE, col::CARD_BORDER)), None);
	skin2::section(&mut out, g.px + 20.0, g.py + 24.0, g.pw - 40.0, &k.caption, "");
	let hy = g.list_y - 12.0;
	for (x, c) in [(g.label_x, 0), (g.cell1_x + 10.0, 1), (g.cell2_x + 10.0, 2)] {
		skin2::text(&mut out, x, hy, FontRole::SemiBold, 11.0, col::LABEL, Align::Left, 0.0, 0.12, &upper(&k.cols[c]));
	}
	let list_h = VISIBLE as f32 * g.rh;
	// [b20 P1] The clip reaches LIST_CLIP_LEFT left of the panel: the focused row's gold marker + glow sit at row.x - MARKER_DX
	// (review B19 B M1). Row TEXT starts at `label_x` (inside the panel), so the wider clip lets no text out; it only cuts rows
	// vertically (a scrolled row at the list's top / bottom edge).
	out.push(Prim::ClipPush { rect: Rect::new(g.px - LIST_CLIP_LEFT, g.list_y, g.pw + LIST_CLIP_LEFT, list_h), radius: 0.0 });
	for (kk, row) in k.rows.iter().skip(ui.top).take(VISIBLE).enumerate() {
		row_2(&mut out, g, k, ui, cap, kk, row);
	}
	out.push(Prim::ClipPop);
	scroll(&mut out, g, k, ui);
	if let Some((c, at)) = ui.notice.filter(|n| now.saturating_sub(n.1) < NOTICE_MS) {
		if matches!(c, Clear::Refused) {
			let r = Rect::new(g.px + 20.0, g.list_y + list_h + NOTICE_GAP, g.pw - 40.0, NOTICE_H);
			skin2::chamfer(&mut out, r, 7.0, Rgba::rgba(242, 139, 130, 0.18), Rgba::rgba(242, 139, 130, 0.08), Some((skin2::LINE, SYMBOL_CIRCLE)), None);
			skin2::text(&mut out, r.x + 14.0, r.cy(), FontRole::Medium, 13.0, col::TEXT, Align::Left, r.w - 28.0, 0.0, REFUSED[l]);
		}
		let _ = at;
	}
	chips_2(&mut out, g, k);
	out
}
