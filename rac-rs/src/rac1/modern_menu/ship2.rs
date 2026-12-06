//! The Galactic Map in the "Modern 2.0" skin (build 100, package R1d): the same page as `ship::build` (same rects for the list rows,
//! the markers, the planet picture's hole and the buttons, so the mouse code and the host keep working) drawn with the 2.0 widgets of
//! `rac_engine::ui::kit::skin2`: full-window art frame, header strip, chamfer rows (selected = gold), a side panel with the planet card,
//! a gold primary button and the keycap hint row. `ship::build` branches here once at its top; Modern 1.0 is untouched.
//! A holed panel (the planet picture shows through the hole of the List stage) cannot be the 9-slice art panel (it would cover the
//! picture), so on the List stage the right panel is a navy plate with a cyan edge; the Details stage has the art side panel.
use super::super::pause_grid::holed_panel;
use super::super::ship_anim::{clock_s, pulse, travel};
use super::super::ship_marks::gold_total;
use super::super::ship_pic;
use super::super::title::{word, BACK, SELECT};
use super::super::vendor::{key_name, rrect, text as plain};
use super::super::vendor_text::fill;
use super::{
	is_here, label, lead_w, mark_at, Built, Facts, Stage, BLAST, BLAST_OFF, CARD, DETAIL, FOUND, HERE, LAND, LIST, LOCKED, MARK_HIT, NOT_VISITED, OF, ROW_GAP, ROW_H, STATUS,
	T_BLAST, T_EXIT, T_INFOBOT, T_SELECT, T_TITLE, TITLE, VISIBLE, VISITED,
};
use rac_engine::ui::input::Device;
use rac_engine::ui::kit::skin2::{self as s2, col};
use rac_engine::ui::kit::text::{run_width, upper};
use rac_engine::ui::kit::TextMeasure;
use rac_engine::ui::prim::{Align, Border, FontRole, Prim, Rect, Rgba, Symbol};

const CLEAR: Rgba = Rgba::rgba(0, 0, 0, 0.0);
const STAR: Rgba = Rgba::rgb(0xCFE3FF);
/// The side plate's fill (navy, a little see-through like the 2.0 cards).
const PLATE: Rgba = Rgba::rgba(3, 24, 44, 0.86);
const LIST_PLATE: Rgba = Rgba::rgba(3, 24, 44, 0.74);

fn header(b: &mut Built, f: &Facts) {
	let out = &mut b.prims;
	s2::frame_window(out);
	// [b101 item 13] the bar sits below the frame's top edge and notch (was y 24 h 84: the label touched the edge), as vendor2's BAR_Y / BAR_H.
	let (bar_y, bar_h) = (crate::modern_menu::vendor2::BAR_Y, crate::modern_menu::vendor2::BAR_H);
	s2::header(out, Rect::new(32.0, bar_y, 1216.0, bar_h));
	// [b102 H2] no small top label on the bar's border; the title is centred in the bar.
	s2::text(out, 56.0, bar_y + bar_h * 0.5, FontRole::Condensed, 28.0, col::TEXT, Align::Left, 640.0, 0.04, &upper(&label(f, T_TITLE, &TITLE)));
	let (found, n) = (f.list.rows.iter().filter(|r| r.enabled).count(), f.list.rows.len());
	if found < n {
		let s = word(&FOUND, f.lang).replacen("{}", &found.to_string(), 1).replacen("{}", &n.to_string(), 1);
		s2::text(out, 1232.0, bar_y + bar_h + 12.0, FontRole::Regular, 14.0, col::GOLD_DIM, Align::Right, 360.0, 0.0, &s);
	}
}

/// The "You are here" chip with its right edge at `right`, centred on `cy`; returns its left edge.
fn here_chip(out: &mut Vec<Prim>, f: &Facts, m: &dyn TextMeasure, right: f32, cy: f32) -> f32 {
	let s = word(&HERE, f.lang);
	let w = run_width(m, FontRole::SemiBold, 12.0, s, 0.0) + 22.0;
	let chip = Rect::new(right - w, cy - 12.0, w, 24.0);
	let ink = s2::pill(out, chip, true, false);
	s2::text(out, chip.cx(), chip.cy(), FontRole::SemiBold, 12.0, ink, Align::Center, 0.0, 0.0, s);
	chip.x
}

fn list(b: &mut Built, f: &Facts, m: &dyn TextMeasure) {
	s2::chamfer(&mut b.prims, LIST, s2::CUT_CARD, LIST_PLATE, LIST_PLATE, Some((1.0, col::CARD_BORDER)), None);
	let rows = &f.list.rows;
	let n = rows.len();
	let first = super::super::vendor::scroll_first(f.scroll, b.sel, n, VISIBLE);
	b.first = first;
	for (k, i) in (first..n.min(first + VISIBLE)).enumerate() {
		let r = &rows[i];
		let rect = Rect::new(LIST.x + 12.0, LIST.y + 12.0 + k as f32 * (ROW_H + ROW_GAP), LIST.w - 24.0, ROW_H);
		let (on, here) = (i == b.sel && r.enabled, is_here(f, r));
		let out = &mut b.prims;
		s2::row_box(out, rect, s2::CUT_ROW, on, !r.enabled);
		let (label_ink, sub_ink) = s2::row_colours(on, !r.enabled);
		let dot = Rect::new(rect.x + 30.0, rect.cy() - 6.0, 12.0, 12.0);
		if r.enabled {
			rrect(out, dot, 6.0, if on { col::GOLD } else if here { col::CYAN } else { STAR }, None);
		} else {
			rrect(out, dot, 6.0, CLEAR, Some((1.5, LOCKED)));
		}
		let right = if here { here_chip(out, f, m, rect.right() - 14.0, rect.cy()) - 8.0 } else { rect.right() - 14.0 };
		let x = rect.x + 54.0;
		let max_w = (right - x).max(0.0);
		if r.location.is_empty() {
			s2::text(out, x, rect.cy(), FontRole::SemiBold, 18.0, label_ink, Align::Left, max_w, 0.0, &r.name);
		} else {
			s2::text(out, x, rect.y + 19.0, FontRole::SemiBold, 18.0, label_ink, Align::Left, max_w, 0.0, &r.name);
			s2::text(out, x, rect.y + 38.0, FontRole::Regular, 12.0, sub_ink, Align::Left, max_w, 0.0, &r.location);
		}
		if r.enabled {
			b.rows.push((i, rect));
		}
	}
}

/// The markers on the painting, as `ship::marks` with the 2.0 colours (gold = chosen, cyan = here).
fn marks(b: &mut Built, f: &Facts) {
	let (rows, t) = (&f.list.rows, clock_s());
	let order = (0..rows.len()).filter(|&i| i != b.sel || !rows[i].enabled).chain((b.sel < rows.len() && rows[b.sel].enabled).then_some(b.sel));
	for i in order {
		let r = &rows[i];
		let Some((x, y)) = mark_at(r) else { continue };
		let out = &mut b.prims;
		let dot = Rect::new(x - 5.0, y - 5.0, 10.0, 10.0);
		if !r.enabled {
			rrect(out, dot, 5.0, CLEAR, Some((1.5, Rgba::rgba(255, 255, 255, 0.35))));
			continue;
		}
		let here = is_here(f, r);
		if i == b.sel {
			let (p, line) = (pulse(t, 2.4, 0.0), DETAIL.x - x - 22.0);
			if line > 0.0 {
				rrect(out, Rect::new(x + 22.0, y - 1.0, line, 2.0), 0.0, col::GOLD.tint(0.40 + 0.15 * p), None);
				let (k, w) = (travel(t, 2.2), 28.0_f32.min(line));
				let lx = (x + 22.0 + (line - w) * k).max(x + 22.0);
				rrect(out, Rect::new(lx, y - 2.0, w, 4.0), 2.0, col::GOLD_RING.tint(0.85 * (k * std::f32::consts::PI).sin()), None);
			}
			let d = 44.0 + 6.0 * p;
			rrect(out, Rect::new(x - d * 0.5, y - d * 0.5, d, d), d * 0.5, col::GOLD.tint(0.06 + 0.06 * (1.0 - p)), Some((2.0, col::GOLD.tint(0.55 + 0.45 * (1.0 - p)))));
		} else if here {
			let (p, d) = (pulse(t, 3.2, 0.0), 14.0 + 12.0 * pulse(t, 3.2, 0.0));
			rrect(out, Rect::new(x - d * 0.5, y - d * 0.5, d, d), d * 0.5, CLEAR, Some((1.5, col::CYAN.tint(0.65 * (1.0 - p)))));
		}
		let c = if i == b.sel { col::GOLD } else if here { col::CYAN.tint(0.82 + 0.18 * pulse(t, 3.2, 0.5)) } else { STAR.tint(0.72 + 0.28 * pulse(t, 2.0 + 0.37 * (i % 5) as f64, 0.173 * i as f64)) };
		rrect(out, dot, 5.0, c, None);
		b.marks.push((i, Rect::new(x - MARK_HIT * 0.5, y - MARK_HIT * 0.5, MARK_HIT, MARK_HIT)));
	}
}

/// A pad glyph or a keycap of `sym` with its left edge at `x`, centred on `cy`; returns its width.
fn lead2(out: &mut Vec<Prim>, f: &Facts, m: &dyn TextMeasure, sym: Symbol, x: f32, cy: f32) -> f32 {
	let w = lead_w(f, m, sym);
	if f.device == Device::Keyboard {
		s2::keycap(out, x, cy, key_name(sym));
	} else {
		let rect = Rect::new(x, cy - 12.0, w, 24.0);
		out.push(Prim::Glyph { rect, kind: f.glyphs.glyph(sym), colour: rac_engine::ui::theme::symbol_colour(sym) });
	}
	w
}

fn button(b: &mut Built, f: &Facts, m: &dyn TextMeasure, r: &super::Row) {
	let (x, w) = (DETAIL.x + 22.0, DETAIL.w - 44.0);
	let btn = Rect::new(x, DETAIL.bottom() - 22.0 - 50.0, w, 50.0);
	let (lab, live) = match (f.stage, r.enabled) {
		(Stage::Details, _) => (fill(if is_here(f, r) { &LAND } else { &BLAST }, f.lang, &r.name), true),
		(Stage::List, live) => (label(f, T_SELECT, &SELECT), live),
	};
	let out = &mut b.prims;
	let ink = s2::button_bg(out, btn, live);
	if !live {
		s2::text(out, btn.cx(), btn.cy(), FontRole::SemiBold, 17.0, col::LABEL.tint(0.5), Align::Center, w - 24.0, 0.0, &lab);
		return;
	}
	b.acts.push((Symbol::Cross, btn));
	let lw = lead_w(f, m, Symbol::Cross);
	let tw = run_width(m, FontRole::SemiBold, 17.0, &lab, 0.0).min(w - 24.0 - 10.0 - lw);
	let x0 = btn.cx() - (lw + 10.0 + tw) * 0.5;
	lead2(out, f, m, Symbol::Cross, x0, btn.cy());
	s2::text(out, x0 + lw + 10.0, btn.cy(), FontRole::SemiBold, 17.0, ink, Align::Left, w - 24.0 - 10.0 - lw, 0.0, &lab);
}

fn planet_card(b: &mut Built, card: Rect, tone: Rgba) {
	if b.stage == Stage::List {
		let hole = ship_pic::hole_in(card);
		b.prims.extend(holed_panel(card, hole, 4.0, ship_pic::CARD_FILL, Border { width: 1.0, colour: col::CARD_BORDER }));
		b.planet = Some(hole);
		return;
	}
	let out = &mut b.prims;
	s2::art_box(out, card);
	for (d, a) in [(116.0, 0.10), (80.0, 0.18), (44.0, 0.40)] {
		rrect(out, Rect::new(card.cx() - d * 0.5, card.cy() - d * 0.5, d, d), d * 0.5, tone.tint(a), None);
	}
}

fn plate(b: &mut Built) {
	if b.stage == Stage::List {
		b.prims.extend(holed_panel(DETAIL, ship_pic::hole_in(CARD), 4.0, PLATE, Border { width: 1.0, colour: col::CARD_BORDER }));
	} else {
		s2::side_panel(&mut b.prims, DETAIL);
	}
}

fn facts_rows(b: &mut Built, f: &Facts, r: &super::Row, y: f32) {
	let (Some(p), true) = (r.planet, r.enabled) else { return };
	let Some(flag) = f.planets.flag(p) else { return };
	let (x, w) = (DETAIL.x + 22.0, DETAIL.w - 44.0);
	let gold = word(&OF, f.lang).replacen("{}", &f.planets.gold_found(p).to_string(), 1).replacen("{}", &gold_total(p).to_string(), 1);
	let status = word(if flag.visited { &VISITED } else { &NOT_VISITED }, f.lang);
	for (k, (lab, value)) in [(word(&super::GOLD, f.lang), gold.as_str()), (word(&STATUS, f.lang), status)].into_iter().enumerate() {
		let cy = y + 32.0 * k as f32;
		s2::text(&mut b.prims, x, cy, FontRole::Regular, 14.0, col::LABEL, Align::Left, w * 0.55, 0.0, lab);
		s2::text(&mut b.prims, x + w, cy, FontRole::SemiBold, 15.0, col::GOLD, Align::Right, w * 0.45, 0.0, value);
		s2::fade_line(&mut b.prims, x, x + w, cy + 16.0);
	}
}

fn detail(b: &mut Built, f: &Facts, m: &dyn TextMeasure) {
	plate(b);
	let Some(r) = f.list.rows.get(b.sel) else { return };
	let (x, w) = (DETAIL.x + 22.0, DETAIL.w - 44.0);
	let here = is_here(f, r);
	planet_card(b, CARD, if here { col::CYAN } else if r.enabled { col::GOLD } else { LOCKED });
	let out = &mut b.prims;
	let mut y = CARD.bottom() + 30.0;
	if !r.location.is_empty() {
		s2::text(out, x, y, FontRole::SemiBold, 12.0, col::GOLD_DIM, Align::Left, w, 0.2, &upper(&r.location));
	}
	y += 40.0;
	s2::text(out, x, y, FontRole::Condensed, 40.0, col::GOLD, Align::Left, w, 0.0, &r.name);
	if here {
		let chip_w = run_width(m, FontRole::SemiBold, 12.0, word(&HERE, f.lang), 0.0) + 22.0;
		here_chip(out, f, m, x + chip_w, y + 34.0);
	}
	facts_rows(b, f, r, y + 84.0);
	button(b, f, m, r);
}

fn hints(b: &mut Built, f: &Facts, m: &dyn TextMeasure) {
	let first = if f.stage == Stage::List { label(f, T_SELECT, &SELECT) } else { label(f, T_BLAST, &BLAST_OFF) };
	let mut items = vec![(Symbol::Cross, first), (Symbol::Triangle, label(f, T_EXIT, &BACK))];
	let infobot = (f.text)(T_INFOBOT);
	if f.infobot && !infobot.is_empty() {
		items.push((Symbol::Circle, infobot));
	}
	let widths: Vec<f32> = items.iter().map(|(sym, s)| lead_w(f, m, *sym) + 8.0 + run_width(m, FontRole::Medium, 13.0, s, 0.0)).collect();
	let mut x = 1232.0 - widths.iter().sum::<f32>() - 26.0 * (items.len() - 1) as f32;
	let cy = s2::grid::HINT_Y_LOW; // [b102] under the 540-high side panel (656 sat on its bottom border)
	for ((sym, s), w) in items.iter().zip(&widths) {
		b.acts.push((*sym, Rect::new(x - 6.0, cy - 16.0, w + 12.0, 32.0)));
		let lw = lead2(&mut b.prims, f, m, *sym, x, cy);
		plain(&mut b.prims, x + lw + 8.0, cy, FontRole::Medium, 13.0, col::LABEL, Align::Left, 0.0, 0.0, s);
		x += w + 26.0;
	}
}

/// The 2.0 page of `f` (same contract as `ship::build`).
pub(super) fn build(f: &Facts, m: &dyn TextMeasure) -> Option<Built> {
	let n = f.list.rows.len();
	if n == 0 {
		return None;
	}
	let sel = f.focus.unwrap_or(f.list.sel).min(n - 1);
	let enabled = f.list.rows.iter().map(|r| r.enabled).collect();
	let mut b = Built { prims: Vec::new(), rows: Vec::new(), marks: Vec::new(), enabled, sel, count: n, first: 0, stage: f.stage, item: f.list.item, art: true, planet: None, acts: Vec::new() };
	header(&mut b, f);
	if f.stage == Stage::List {
		list(&mut b, f, m);
		marks(&mut b, f);
	}
	detail(&mut b, f, m);
	hints(&mut b, f, m);
	Some(b)
}
