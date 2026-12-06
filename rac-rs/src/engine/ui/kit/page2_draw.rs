//! [b100 E2a3] `PageScreen` + `PageLayout` -> prims in the Modern 2.0 look (layout `page2.rs`; `page_draw::prims` comes here
//! under `skin::v2()`). The title keeps Modern 1.0's left scrim (the same 160 strips and ramp, in navy) under chamfer menu bars
//! with the gold selection; the panel is a 9-slice side panel (title only: under the pause shell the frame holds it) with a
//! section line, chamfer rows / cards and 2.0 sliders; the hint footer is `skin2::draw_hints`; a dialog dims the plane and is a
//! side panel with a gold primary and cyan secondary buttons. The pause shell's header is `shell::draw`'s. Pure: no device, no
//! font, no clock.
use super::layout::{Lead, LeadWhat, Line};
use super::page::{ItemBox, PageLayout, PageRow, PageScreen, Panel, PanelBox, DialogBox, CARD_PX, MENU_PX, MENU_TRACK, MENU_W, PANEL_PAD, ROW_LABEL_PX, ROW_VALUE_PX, STAT_LABEL_PX, STAT_VALUE_PX};
use super::page2::{button_room, dialog_inner, BUTTON_PX, BUTTON_TRACK, DIALOG_PX, MENU_CUT, PANEL_OUTSET};
use super::page_draw::{scrim_alpha, SCRIM_STRIPS, SCRIM_STRIP_W};
use super::skin2::{self, col, Look};
use crate::ui::input::GlyphSet;
use crate::ui::prim::{Align, FontRole, Prim, Rect, Rgba};

#[allow(clippy::too_many_arguments)]
fn run(out: &mut Vec<Prim>, ln: &Line, role: FontRole, px: f32, colour: Rgba, align: Align, max_w: f32, track: f32) {
	skin2::text(out, ln.x, ln.y, role, px, colour, align, max_w, track, &ln.text);
}

/// The title's left scrim: Modern 1.0's strips and ramp (`page_draw::scrim_alpha`) in navy.
fn strips(out: &mut Vec<Prim>) {
	for i in 0..SCRIM_STRIPS {
		let (x, w) = (i as f32 * SCRIM_STRIP_W, SCRIM_STRIP_W);
		let a = scrim_alpha(x + w * 0.5);
		let (x, w) = if i == 0 { (-5000.0, w + 5000.0) } else { (x, w) };
		out.push(Prim::RRect { rect: Rect::new(x, -5000.0, w, 10000.0), radius: 0.0, fill: col::NAVY.tint(a), border: None });
	}
}

fn menu(out: &mut Vec<Prim>, s: &PageScreen, l: &PageLayout) {
	for (b, bx) in s.menu.iter().zip(&l.menu) {
		skin2::row_box(out, bx.rect, MENU_CUT, b.selected, false);
		let colour = if b.selected && b.live { col::GOLD_LIGHT } else if b.selected { col::GOLD_DIM } else { col::TEXT2 };
		run(out, &bx.text, FontRole::Condensed, MENU_PX, colour, Align::Left, MENU_W - 38.0 - 16.0, MENU_TRACK);
	}
}

/// A save card: the 2.0 box (gold when selected, the empty look when dim), the label and the stat columns.
fn card(out: &mut Vec<Prim>, r: &PageRow, b: &ItemBox) {
	let look = if r.selected { Look::Selected } else if r.dim { Look::Empty } else { Look::Owned };
	skin2::boxed(out, b.rect, look);
	let k = col::DIM_ALPHA + 0.2;
	let (title, label, body) = if r.selected {
		(col::GOLD_LIGHT, col::LABEL, col::WHITE)
	} else if r.dim {
		(col::fade(col::TEXT2, k), col::fade(col::LABEL, k), col::fade(col::BODY, k))
	} else {
		(col::WHITE, col::LABEL, col::BODY)
	};
	run(out, &b.label, FontRole::Condensed, CARD_PX, title, Align::Left, b.label_w, 0.0);
	for (lab, val) in &b.stats {
		run(out, lab, FontRole::Regular, STAT_LABEL_PX, label, Align::Right, 0.0, 0.0);
		run(out, val, FontRole::SemiBold, STAT_VALUE_PX, body, Align::Right, 0.0, 0.0);
	}
}

/// A slider's bar in the 2.0 palette: gold on the selected row, cyan otherwise, faded flat on a dim row.
fn slider(out: &mut Vec<Prim>, t: Rect, f: f32, selected: bool, dim: bool) {
	if !dim {
		skin2::bar(out, t, f, selected);
		return;
	}
	out.push(Prim::RRect { rect: t, radius: t.h * 0.5, fill: col::fade(col::TRACK, col::DIM_ALPHA), border: None });
	let w = t.w * f.clamp(0.0, 1.0);
	if w > 0.0 {
		out.push(Prim::RRect { rect: Rect::new(t.x, t.y, w, t.h), radius: t.h * 0.5, fill: col::fade(col::LABEL, col::DIM_ALPHA), border: None });
	}
}

/// A row (or the cards panel's extra row): the 2.0 row box with its marker when selected, label, value and slider.
fn row(out: &mut Vec<Prim>, r: &PageRow, b: &ItemBox) {
	skin2::row_box(out, b.rect, skin2::CUT_ROW, r.selected, r.dim);
	let (label, value) = skin2::row_colours(r.selected, r.dim);
	run(out, &b.label, FontRole::Medium, ROW_LABEL_PX, label, Align::Left, b.label_w, 0.0);
	if let Some(v) = &b.value {
		run(out, v, FontRole::SemiBold, ROW_VALUE_PX, value, Align::Right, 0.0, 0.0);
	}
	if let (Some(t), Some(f)) = (b.bar, r.bar) {
		slider(out, t, f, r.selected, r.dim);
	}
}

fn panel(out: &mut Vec<Prim>, s: &PageScreen, p: &PanelBox) {
	if s.shell.is_none() {
		let o = PANEL_OUTSET;
		skin2::side_panel(out, Rect::new(p.rect.x - o, p.rect.y - o, p.rect.w + 2.0 * o, p.rect.h + 2.0 * o));
	}
	if !p.caption.text.is_empty() || p.side.is_some() {
		let right = p.side.as_ref().map_or("", |l| l.text.as_str());
		skin2::section(out, p.caption.x, p.caption.y, p.rect.right() - PANEL_PAD - p.caption.x, &p.caption.text, right);
	}
	let rows: Vec<&PageRow> = match &s.panel {
		Panel::Cards { cards, extra, .. } => cards.iter().chain(extra.iter()).collect(),
		Panel::Rows { rows, .. } => rows.iter().collect(),
		Panel::None => Vec::new(),
	};
	for (r, b) in rows.into_iter().zip(&p.items) {
		if b.card {
			card(out, r, b);
		} else {
			row(out, r, b);
		}
	}
}

/// A dialog button's lead: a keycap in the button's ink on the gold primary, the 2.0 keycap or pad disc otherwise.
fn button_lead(out: &mut Vec<Prim>, l: &Lead, primary: bool, glyphs: GlyphSet) {
	match &l.what {
		LeadWhat::Key(k) => skin2::cap_rect(out, l.rect, k, primary),
		LeadWhat::Pad(_) => skin2::lead(out, l, glyphs),
	}
}

fn dialog(out: &mut Vec<Prim>, s: &PageScreen, d: &DialogBox) {
	out.push(Prim::RRect { rect: skin2::PLANE, radius: 0.0, fill: col::DIALOG_SCRIM, border: None });
	skin2::side_panel(out, d.rect);
	for ln in &d.lines {
		run(out, ln, FontRole::Medium, DIALOG_PX, col::TEXT2, Align::Center, dialog_inner(), 0.0);
	}
	for (i, b) in d.buttons.iter().enumerate() {
		let primary = i == 0;
		let ink = skin2::button_bg(out, b.rect, primary);
		button_lead(out, &b.lead, primary, s.glyphs);
		let (x0, x1) = button_room(b);
		run(out, &b.text, FontRole::Condensed, BUTTON_PX, ink, Align::Center, (x1 - x0).max(1.0), BUTTON_TRACK);
	}
}

/// `page_draw::prims` in Modern 2.0 (same order: shell or scrim + column, panel, hints, footer, dialog).
pub fn prims(s: &PageScreen, l: &PageLayout) -> Vec<Prim> {
	let mut out = Vec::new();
	if let Some(sb) = &l.shell {
		super::shell::draw(&mut out, s, l, sb);
	} else {
		if !s.menu.is_empty() {
			strips(&mut out);
		}
		menu(&mut out, s, l);
	}
	if let Some(p) = &l.panel {
		panel(&mut out, s, p);
	}
	skin2::draw_hints(&mut out, &l.hints, s.glyphs);
	if let Some(f) = &l.footer {
		run(&mut out, f, FontRole::Regular, 13.0, col::LABEL, Align::Left, 0.0, 0.0);
	}
	if let Some(d) = &l.dialog {
		dialog(&mut out, s, d);
	}
	out
}
