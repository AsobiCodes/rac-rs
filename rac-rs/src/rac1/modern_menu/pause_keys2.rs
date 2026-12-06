//! The Controls table in the "Modern 2.0" skin (build 100, package R1b): the same table at the same positions as `pause_keys::draw`
//! (so `hit`, `cell_rect` and the host's focus logic stay), drawn with the 2.0 widgets: a navy chamfer panel, section lines for the
//! groups, gold chamfer rows, the bindings as keycaps in chamfer cells (gold when focused or waiting), a gold scroll thumb.
use super::*;
use rac_engine::ui::kit::skin2::{self, col};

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

fn row_2(out: &mut Vec<Prim>, k: &KeysBuilt, ui: &Ui, cap: kbm::Cap, kk: usize, row: &Row) {
	let (i, l) = (ui.top + kk, k.lang);
	let y = LIST_Y + kk as f32 * RH;
	let cy = y + RH * 0.5;
	let sel = i == ui.row;
	if let Row::Head(h) = row {
		skin2::section(out, LABEL_X, cy + 6.0, PW - 2.0 * (LABEL_X - PX), h, "");
		return;
	}
	skin2::row_box(out, Rect::new(PX + 12.0, y + 1.0, PW - 34.0, RH - 2.0), skin2::CUT_ROW, sel, false);
	let label = match row {
		Row::Action { label, .. } | Row::Device { label, .. } | Row::Reset { label, .. } | Row::Mouse { label, .. } => label,
		Row::Head(h) => h,
	};
	let (lc, _) = skin2::row_colours(sel, false);
	skin2::text(out, LABEL_X, cy, FontRole::Medium, 16.0, lc, Align::Left, CELL1_X - LABEL_X - 12.0, 0.0, label);
	let slots = if matches!(row, Row::Action { .. }) { 2 } else if matches!(row, Row::Device { .. } | Row::Mouse { .. }) { 1 } else { 0 };
	for s in 0..slots {
		let r = cell_rect(kk, s);
		let wait = waiting(row, cap) == Some(s);
		let focus = sel && (ui.slot == s || slots == 1);
		cell(out, r, wait, focus);
		let w = wait.then(|| if matches!(row, Row::Action { pad: true, .. }) { PRESS_PAD[l] } else { PRESS_KEY[l] }.to_string());
		slot_text(out, r, row, s, w, l);
	}
}

fn scroll(out: &mut Vec<Prim>, k: &KeysBuilt, ui: &Ui) {
	if k.rows.len() <= VISIBLE {
		return;
	}
	let track = Rect::new(PX + PW - 14.0, LIST_Y, 3.0, VISIBLE as f32 * RH);
	out.push(Prim::RRect { rect: track, radius: 1.5, fill: col::TRACK, border: None });
	let th = (track.h * VISIBLE as f32 / k.rows.len() as f32).max(24.0);
	let ty = track.y + (track.h - th) * ui.top as f32 / (k.rows.len() - VISIBLE) as f32;
	out.push(Prim::RRect { rect: Rect::new(track.x, ty, 3.0, th), radius: 1.5, fill: col::GOLD, border: None });
}

/// The hint chips at the left of the hint row: keyboard Tab = 2nd key, Del = clear; pad Square = clear.
fn chips_2(out: &mut Vec<Prim>, k: &KeysBuilt) {
	let (l, y) = (k.lang, skin2::grid::HINT_Y);
	let word = |out: &mut Vec<Prim>, x: f32, w: &str| {
		skin2::text(out, x + 8.0, y, FontRole::Medium, skin2::HINT_PX, col::BODY, Align::Left, 0.0, 0.0, w);
		x + 8.0 + run_width(&FontMeasure, FontRole::Medium, skin2::HINT_PX, w, 0.0) + 22.0
	};
	match k.device {
		Device::Keyboard => {
			let x = skin2::keycap(out, PX, y, "Tab");
			let x = word(out, x, KEY2[l]);
			let x = skin2::keycap(out, x, y, "Del");
			word(out, x, CLEAR[l]);
		}
		Device::Pad => {
			out.push(Prim::Glyph { rect: Rect::new(PX, y - 10.0, 20.0, 20.0), kind: k.glyphs.glyph(Symbol::Square), colour: symbol_colour(Symbol::Square) });
			word(out, PX + 20.0, CLEAR[l]);
		}
	}
}

pub(super) fn draw(k: &KeysBuilt, ui: &Ui, cap: kbm::Cap, now: u64, mut out: Vec<Prim>) -> Vec<Prim> {
	let l = k.lang;
	skin2::chamfer(&mut out, Rect::new(PX, PY, PW, PH), skin2::CUT_CARD, col::CARD_TOP, col::CARD_BOTTOM, Some((skin2::LINE, col::CARD_BORDER)), None);
	skin2::section(&mut out, PX + 20.0, PY + 24.0, PW - 40.0, &k.caption, "");
	let hy = LIST_Y - 12.0;
	for (x, c) in [(LABEL_X, 0), (CELL1_X + 10.0, 1), (CELL2_X + 10.0, 2)] {
		skin2::text(&mut out, x, hy, FontRole::SemiBold, 11.0, col::LABEL, Align::Left, 0.0, 0.12, &upper(&k.cols[c]));
	}
	out.push(Prim::ClipPush { rect: Rect::new(PX - 24.0, LIST_Y, PW + 24.0, VISIBLE as f32 * RH), radius: 0.0 });
	for (kk, row) in k.rows.iter().skip(ui.top).take(VISIBLE).enumerate() {
		row_2(&mut out, k, ui, cap, kk, row);
	}
	out.push(Prim::ClipPop);
	scroll(&mut out, k, ui);
	if let Some((c, at)) = ui.notice.filter(|n| now.saturating_sub(n.1) < NOTICE_MS) {
		if matches!(c, Clear::Refused) {
			let r = Rect::new(PX + 20.0, LIST_Y + VISIBLE as f32 * RH + 4.0, PW - 40.0, 26.0);
			skin2::chamfer(&mut out, r, 7.0, Rgba::rgba(242, 139, 130, 0.18), Rgba::rgba(242, 139, 130, 0.08), Some((skin2::LINE, SYMBOL_CIRCLE)), None);
			skin2::text(&mut out, r.x + 14.0, r.cy(), FontRole::Medium, 13.0, col::TEXT, Align::Left, r.w - 28.0, 0.0, REFUSED[l]);
		}
		let _ = at;
	}
	chips_2(&mut out, k);
	out
}
