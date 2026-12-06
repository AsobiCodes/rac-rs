//! The vendor page in the "Modern 2.0" skin (build 100, package R1c): the Arsenal Mastery 2016 look (navy scrim, art frame, header
//! bar, chamfer list rows with a gold selection, a navy detail card with the portrait hole, gold primary button, keycap hints).
//! Same positions, same hit rects and the same portrait hole as `vendor.rs` (the 1.0 page stays prim for prim: `vendor::build`
//! branches once on `skin::v2()` and comes here). Pure like `build`.
use super::pause_grid::{holed_panel, holed_scrim};
use super::vendor::{self as v1, rrect, text, Built, Facts, DETAIL, LIST, ROW_GAP, ROW_H, VISIBLE};
use super::vendor_portrait;
use super::vendor_text::{self as t, commas, fill, word};
use rac_engine::ui::kit::skin2::{self, col};
use rac_engine::ui::kit::text::{run_width, upper};
use rac_engine::ui::kit::TextMeasure;
use rac_engine::ui::prim::{Align, Border, FontRole, Prim, Rect, Rgba, Symbol};

/// The header bar's top and height (design units; the frame's top edge and the centre notch end near y 36).
pub(super) const BAR_Y: f32 = 38.0;
pub(super) const BAR_H: f32 = 54.0;

/// The page of `f` in the 2.0 skin (the caller checked that the list is not empty).
pub(super) fn build(f: &Facts, m: &dyn TextMeasure) -> Option<Built> {
	let v = f.view;
	let sel = if v.prompt() { v.sel } else { f.focus.unwrap_or(v.sel) }.min(v.rows.len() - 1);
	let buyall = f.buyall && v1::choosable(v);
	let mut b = Built { prims: Vec::new(), rows: Vec::new(), buy: None, refill: None, buyall, less: None, more: None, confirm: None, cancel: None, hints: Vec::new(), prompt: v.prompt(), sel, count: v.rows.len(), first: 0, portrait: None };
	// [b101 F M1] the navy scrim round the portrait hole only: the hole shows the game's own picture, not a navy-covered one.
	b.prims.extend(holed_scrim(vendor_portrait::hole(DETAIL)));
	skin2::frame_window(&mut b.prims);
	header(&mut b.prims, f, m);
	list(&mut b, f, m);
	detail(&mut b, f, m);
	hints(&mut b, f, m);
	if b.prompt {
		prompt(&mut b, f, m);
	}
	Some(b)
}

fn header(out: &mut Vec<Prim>, f: &Facts, m: &dyn TextMeasure) {
	// [b101 item 13] the bar sits below the frame's top edge and notch (was y 18, against the edge); the list section line stays at 104.
	skin2::header(out, Rect::new(32.0, BAR_Y, 1216.0, BAR_H));
	// [b102 H2] no small top label (it repeats as the list's section label); the title is centred in the bar.
	skin2::text(out, 56.0, BAR_Y + BAR_H * 0.5, FontRole::Condensed, 28.0, col::GOLD, Align::Left, 700.0, 0.04, &upper(word(&t::TITLE, f.lang)));
	let n = commas(f.view.bolts);
	let w = run_width(m, FontRole::Condensed, 24.0, &n, 0.0);
	let right = 1184.0; // left of the right end cap (cap = 1.385 x bar height)
	let cy = BAR_Y + BAR_H * 0.5;
	skin2::text(out, right, cy, FontRole::Condensed, 24.0, col::TEXT, Align::Right, w + 4.0, 0.0, &n);
	skin2::bolt_icon(out, right - w - 22.0, cy, 20.0);
}

/// The look of a stock row's box: (dim, edge colour).
fn row_dim(f: &Facts, r: &crate::retail::shop_view::ShopRow) -> bool {
	!r.can_buy(f.view.bolts) && !r.full()
}

/// A row box (list entry): selected = gold, else a navy chamfer with a cyan edge when it can be had, a dim edge when not.
fn row_frame(out: &mut Vec<Prim>, rect: Rect, selected: bool, dim: bool, owned: bool) {
	if selected {
		skin2::row_box(out, rect, skin2::CUT_ROW, true, dim);
		return;
	}
	let edge = if dim { col::CARD_BORDER } else if owned { skin2::col::fade(col::CYAN, 0.7) } else { col::CARD_BORDER };
	skin2::chamfer(out, rect, skin2::CUT_ROW, col::ROW_TOP, col::ROW_BOTTOM, Some((skin2::LINE, edge)), None);
}

fn buy_all_row(b: &mut Built, f: &Facts, m: &dyn TextMeasure) -> f32 {
	let (v, out) = (f.view, &mut b.prims);
	let rect = Rect::new(LIST.x + 12.0, LIST.y + 12.0, LIST.w - 24.0, ROW_H);
	let ready = !v.prompt() && v.can_refill();
	row_frame(out, rect, b.buyall, !ready, ready);
	let (label, value) = skin2::row_colours(b.buyall, !ready);
	let icon = Rect::new(rect.x + 14.0, rect.cy() - 20.0, 40.0, 40.0);
	rrect(out, icon, 20.0, skin2::col::fade(label, 0.14), None);
	rrect(out, Rect::new(icon.cx() - 8.0, icon.cy() - 1.5, 16.0, 3.0), 1.5, label, None);
	rrect(out, Rect::new(icon.cx() - 1.5, icon.cy() - 8.0, 3.0, 16.0), 1.5, label, None);
	let (hungry, fill_up) = (v.rows.iter().any(|r| r.ammo && !r.full()), v.refill());
	let sub = match (hungry, fill_up.rounds) {
		(false, _) => word(&t::AMMO_FULL, f.lang).to_string(),
		(true, 0) => word(&t::NOT_ENOUGH, f.lang).to_string(),
		_ => format!("{} +{} \u{b7} {} {}", word(&t::AMMO, f.lang), fill_up.rounds, commas(fill_up.cost), v1::bolts_word(f, fill_up.cost)),
	};
	let lw = if ready { v1::lead_w(f, Symbol::Square, m) } else { 0.0 };
	if ready {
		v1::lead(out, f, Symbol::Square, rect.right() - 14.0 - lw, rect.cy(), m);
	}
	let max_w = rect.right() - 14.0 - lw - 12.0 - (rect.x + 68.0);
	text(out, rect.x + 68.0, rect.y + 20.0, FontRole::SemiBold, 18.0, label, Align::Left, max_w, 0.0, word(&t::BUY_ALL, f.lang));
	text(out, rect.x + 68.0, rect.y + 41.0, FontRole::Regular, 14.0, value, Align::Left, max_w, 0.0, &sub);
	b.refill = v1::choosable(v).then_some(rect);
	rect.bottom() + 6.0 + 7.0 // = 1.0's list top (its hairline 6 below the row, then 7): same row hit rects
}

fn list(b: &mut Built, f: &Facts, m: &dyn TextMeasure) {
	skin2::section(&mut b.prims, LIST.x, LIST.y - 12.0, LIST.w, &upper(word(&t::HEADER, f.lang)), "");
	let top = buy_all_row(b, f, m);
	let out = &mut b.prims;
	let n = f.view.rows.len();
	let first = if b.buyall { 0 } else { v1::first_row(f.scroll, b.sel, n) };
	b.first = first;
	for (k, i) in (first..n.min(first + VISIBLE)).enumerate() {
		let r = &f.view.rows[i];
		let rect = Rect::new(LIST.x + 12.0, top + k as f32 * (ROW_H + ROW_GAP), LIST.w - 24.0, ROW_H);
		let on = !b.buyall && i == b.sel;
		let dim = row_dim(f, r);
		row_frame(out, rect, on, dim, r.ammo || !dim);
		let (label, value) = skin2::row_colours(on, dim);
		let icon = Rect::new(rect.x + 14.0, rect.cy() - 20.0, 40.0, 40.0);
		v1::row_icon(out, r, icon, label);
		let (chip, chip_col, _) = v1::chip_of(f, r);
		let w = run_width(m, FontRole::SemiBold, 13.0, chip, 0.0) + 8.0;
		let chip_col = if chip_col == v1::RED { chip_col } else if on || !dim { col::CYAN } else { value };
		text(out, rect.right() - 16.0, rect.cy(), FontRole::SemiBold, 13.0, chip_col, Align::Right, w, 0.0, chip);
		let max_w = rect.right() - 16.0 - w - 12.0 - (rect.x + 68.0);
		text(out, rect.x + 68.0, rect.y + 20.0, FontRole::SemiBold, 18.0, label, Align::Left, max_w, 0.0, v1::name_of(f, i));
		text(out, rect.x + 68.0, rect.y + 41.0, FontRole::Regular, 14.0, value, Align::Left, max_w, 0.0, &v1::sub_of(f, r));
		b.rows.push((i, rect));
	}
}

/// A button of the detail card or the prompt: gold primary with its lead when live, a dim chamfer when not.
fn btn(b: &mut Built, f: &Facts, m: &dyn TextMeasure, rect: Rect, sym: Symbol, label: &str, live: bool, primary: bool) {
	let out = &mut b.prims;
	let ink = skin2::button_bg(out, rect, primary && live);
	let colour = if live { ink } else { skin2::col::fade(col::BODY, 0.5) };
	if live {
		let tw = run_width(m, FontRole::SemiBold, 17.0, label, 0.0);
		let lw = v1::lead_w(f, sym, m);
		let x0 = rect.cx() - (lw + 10.0 + tw) * 0.5;
		v1::lead(out, f, sym, x0, rect.cy(), m);
		text(out, x0 + lw + 10.0, rect.cy(), FontRole::SemiBold, 17.0, colour, Align::Left, rect.w - 24.0 - 10.0 - lw, 0.0, label);
	} else {
		text(out, rect.cx(), rect.cy(), FontRole::SemiBold, 17.0, colour, Align::Center, rect.w - 24.0, 0.0, label);
	}
}

fn price_line(out: &mut Vec<Prim>, rect: Rect, label: &str, price: &str, red: bool) {
	let y = rect.y - 12.0 - 18.0;
	text(out, rect.x, y, FontRole::Regular, 14.0, col::BODY, Align::Left, 190.0, 0.0, label);
	text(out, rect.right(), y, FontRole::Condensed, 28.0, if red { v1::RED } else { col::GOLD_LIGHT }, Align::Right, 130.0, 0.0, price);
}

fn buy_button(b: &mut Built, f: &Facts, m: &dyn TextMeasure, r: &crate::retail::shop_view::ShopRow) {
	let (x, w) = (DETAIL.x + 22.0, DETAIL.w - 44.0);
	let rect = Rect::new(x, DETAIL.bottom() - 22.0 - 46.0, w, 46.0);
	let can = r.can_buy(f.view.bolts);
	let (price_label, price, red) = if r.ammo {
		let missing = r.max.saturating_sub(r.owned);
		if r.full() { (word(&t::AMMO_FULL, f.lang).to_string(), "\u{2014}".to_string(), false) } else { (fill(&t::FILL_UP, f.lang, &missing.to_string()), commas(missing * r.price), !can) }
	} else {
		(word(&t::PRICE, f.lang).to_string(), commas(r.price), !can)
	};
	price_line(&mut b.prims, rect, &price_label, &price, red);
	let label = match (r.ammo, can, r.full()) {
		(true, _, true) => word(&t::AMMO_FULL, f.lang),
		(_, false, _) => word(&t::NOT_ENOUGH, f.lang),
		(true, _, _) => word(&t::BUY_AMMO, f.lang),
		_ => word(&t::BUY_WEAPON, f.lang),
	};
	btn(b, f, m, rect, Symbol::Cross, label, can, true);
	if can {
		b.buy = Some(rect);
	}
}

fn buyall_detail(b: &mut Built, f: &Facts, m: &dyn TextMeasure) {
	let v = f.view;
	let (x, w) = (DETAIL.x + 22.0, DETAIL.w - 44.0);
	let title = word(&t::BUY_ALL, f.lang);
	let mut px = 34.0;
	while px > 24.0 && run_width(m, FontRole::Condensed, px, title, 0.0) > w {
		px -= 2.0;
	}
	text(&mut b.prims, x, DETAIL.y + 38.0, FontRole::Condensed, px, col::GOLD, Align::Left, w, 0.0, title);
	let (rows, fill_up) = (v.refill_rows(), v.refill());
	let hungry = v.rows.iter().any(|r| r.ammo && !r.full());
	let lines: Vec<(String, Rgba)> = if !hungry {
		vec![(word(&t::AMMO_FULL, f.lang).to_string(), col::GOLD_DIM)]
	} else if rows.is_empty() {
		vec![(word(&t::NOT_ENOUGH, f.lang).to_string(), v1::RED)]
	} else {
		let names: Vec<&str> = rows.iter().map(|&(i, _)| v1::name_of(f, i)).collect();
		v1::refill_lines(m, f.lang, &names, w).into_iter().map(|s| (s, col::BODY)).collect()
	};
	for (k, (s, colour)) in lines.iter().enumerate() {
		text(&mut b.prims, x, DETAIL.y + 62.0 + 20.0 * k as f32, FontRole::Regular, 14.0, *colour, Align::Left, w, 0.0, s);
	}
	let rect = Rect::new(x, DETAIL.bottom() - 22.0 - 46.0, w, 46.0);
	let (label, price) = if fill_up.rounds > 0 { (format!("{} +{}", word(&t::AMMO, f.lang), fill_up.rounds), commas(fill_up.cost)) } else { (word(&t::TOTAL, f.lang).to_string(), "\u{2014}".to_string()) };
	price_line(&mut b.prims, rect, &label, &price, false);
	let ready = v.can_refill();
	let say = if ready { &t::BUY_ALL } else if hungry { &t::NOT_ENOUGH } else { &t::AMMO_FULL };
	btn(b, f, m, rect, Symbol::Cross, word(say, f.lang), ready, true);
	if ready {
		b.buy = Some(rect);
	}
}

/// The detail card: the navy panel with the portrait hole cut out (the hole stays the game's picture), a gold ring round the hole.
fn card(hole: Rect) -> Vec<Prim> {
	let mut out = holed_panel(DETAIL, hole, 16.0, col::CARD_BOTTOM, Border { width: 1.5, colour: col::GOLD_DIM });
	rrect(&mut out, hole, 6.0, Rgba::rgba(0, 0, 0, 0.0), Some((1.0, col::GOLD_RING)));
	out
}

fn detail(b: &mut Built, f: &Facts, m: &dyn TextMeasure) {
	let hole = vendor_portrait::hole(DETAIL);
	b.prims.extend(card(hole));
	b.portrait = Some(hole);
	if b.buyall {
		return buyall_detail(b, f, m);
	}
	let Some(r) = f.view.rows.get(b.sel) else { return };
	let (x, w) = (DETAIL.x + 22.0, DETAIL.w - 44.0);
	text(&mut b.prims, x, DETAIL.y + 38.0, FontRole::Condensed, 34.0, col::GOLD, Align::Left, w, 0.0, v1::name_of(f, b.sel));
	text(&mut b.prims, x, DETAIL.y + 62.0, FontRole::Regular, 14.0, col::GOLD_DIM, Align::Left, w, 0.0, &v1::sub_of(f, r));
	if r.ammo {
		let y = DETAIL.y + 90.0;
		let out = &mut b.prims;
		text(out, x, y, FontRole::Regular, 14.0, col::BODY, Align::Left, 70.0, 0.0, word(&t::AMMO, f.lang));
		let frac = if r.max == 0 { 0.0 } else { (r.owned as f32 / r.max as f32).clamp(0.0, 1.0) };
		skin2::bar(out, Rect::new(x + 78.0, y - 4.0, w - 78.0 - 76.0, 8.0), frac, true);
		text(out, x + w, y, FontRole::SemiBold, 16.0, col::TEXT, Align::Right, 72.0, 0.0, &format!("{} / {}", r.owned, r.max));
	}
	buy_button(b, f, m, r);
}

fn hints(b: &mut Built, f: &Facts, m: &dyn TextMeasure) {
	let v = f.view;
	let items = [(Symbol::Cross, word(&t::BUY, f.lang).to_string()), (Symbol::Triangle, word(if v.prompt() { &t::CANCEL } else { &t::LEAVE }, f.lang).to_string())];
	let kb = f.device == rac_engine::ui::input::Device::Keyboard;
	let lead_w = |sym: Symbol| if kb { skin2::cap_w(m, v1::key_name(sym), skin2::HINT_CAP_H) } else { 24.0 };
	let widths: Vec<f32> = items.iter().map(|(sym, s)| lead_w(*sym) + 8.0 + run_width(m, FontRole::Medium, skin2::HINT_PX + 2.0, s, 0.0)).collect();
	let mut x = 1232.0 - widths.iter().sum::<f32>() - 26.0 * (items.len() - 1) as f32;
	let cy = skin2::grid::HINT_Y_LOW; // [b102] under the 540-high side panel (656 sat on its bottom border)
	let clickable = !v.prompt() || v.stage == 2;
	for ((sym, s), w) in items.iter().zip(&widths) {
		if clickable {
			b.hints.push((*sym, Rect::new(x - 6.0, cy - 16.0, w + 12.0, 32.0)));
		}
		let lw = if kb {
			skin2::keycap_h(&mut b.prims, m, x, cy, skin2::HINT_CAP_H, v1::key_name(*sym)) - x
		} else {
			v1::lead(&mut b.prims, f, *sym, x, cy, m)
		};
		text(&mut b.prims, x + lw + 8.0, cy, FontRole::Medium, skin2::HINT_PX + 2.0, col::TEXT2, Align::Left, 0.0, 0.0, s);
		x += w + 26.0;
	}
}

fn prompt(b: &mut Built, f: &Facts, m: &dyn TextMeasure) {
	let Some(r) = f.view.rows.get(b.sel) else { return };
	let live = f.view.stage == 2;
	b.prims.push(Prim::Backdrop { blur_px: rac_engine::ui::theme::BLUR_PEEK, scrim: col::DIALOG_SCRIM });
	let h = if r.ammo { 258.0 } else { 206.0 };
	let d = Rect::new(400.0, 210.0, 480.0, h);
	skin2::side_panel(&mut b.prims, d);
	let (x, w) = (d.x + 30.0, d.w - 60.0);
	let title = fill(if r.ammo { &t::ASK_AMMO } else { &t::ASK_WEAPON }, f.lang, v1::name_of(f, b.sel));
	text(&mut b.prims, x, d.y + 50.0, FontRole::Condensed, 28.0, col::GOLD, Align::Left, w, 0.0, &title);
	let mut y = d.y + 26.0 + 36.0 + 22.0;
	let qty = f.view.qty.max(1);
	if r.ammo {
		let out = &mut b.prims;
		text(out, x, y + 18.0, FontRole::Regular, 16.0, col::BODY, Align::Left, 200.0, 0.0, word(&t::HOW_MANY, f.lang));
		let more = Rect::new(x + w - 36.0, y, 36.0, 36.0);
		let less = Rect::new(more.x - 10.0 - 54.0 - 10.0 - 36.0, y, 36.0, 36.0);
		for (rect, right) in [(less, false), (more, true)] {
			skin2::chamfer(out, rect, skin2::CUT_ROW, col::ROW_TOP, col::ROW_BOTTOM, Some((skin2::LINE, col::CARD_BORDER)), None);
			out.push(Prim::Chevron { rect: Rect::new(rect.cx() - 7.0, rect.cy() - 7.0, 14.0, 14.0), right, colour: col::GOLD });
		}
		text(out, less.right() + 10.0 + 27.0, y + 18.0, FontRole::Condensed, 28.0, col::TEXT, Align::Center, 54.0, 0.0, &qty.to_string());
		(b.less, b.more) = (live.then_some(less), live.then_some(more));
		y += 36.0 + 16.0;
	}
	skin2::fade_line(&mut b.prims, x, x + w, y);
	let total = if r.ammo { qty * r.price } else { r.price };
	let out = &mut b.prims;
	text(out, x, y + 24.0, FontRole::Regular, 15.0, col::BODY, Align::Left, 120.0, 0.0, word(&t::TOTAL, f.lang));
	text(out, x + w, y + 24.0, FontRole::Condensed, 28.0, col::GOLD_LIGHT, Align::Right, w - 130.0, 0.0, &format!("{} {}", commas(total), v1::bolts_word(f, total)));
	let by = d.bottom() - 30.0 - 46.0;
	let half = (w - 12.0) * 0.5;
	let (ok, no) = (Rect::new(x, by, half, 46.0), Rect::new(x + half + 12.0, by, half, 46.0));
	btn(b, f, m, ok, Symbol::Cross, word(&t::BUY, f.lang), true, true);
	btn(b, f, m, no, Symbol::Triangle, word(&t::CANCEL, f.lang), true, false);
	(b.confirm, b.cancel) = (live.then_some(ok), live.then_some(no));
}
