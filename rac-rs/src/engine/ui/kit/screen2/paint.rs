//! [b100] Draws the Modern 2.0 options `Screen` (`lay.rs` places it): backdrop, navy scrim, full-window frame, header bar with
//! badge, caption and word, the sub-tab pills and their keycaps, the list (sections, chamfer rows, controls, reason tags,
//! scrollbar) clipped to `VIEW`, the detail (`paint_detail.rs`) and the hint footer. While peeking only the pill.
use super::{paint_detail, w};
use super::{BADGE, CAPTION_PX, CAPTION_TRACK, CHIP_PX, HEAD_H, HEAD_INSET, HEAD_Y, HINT_PX, LABEL_PX, PILL_PX, PILL_TRACK};
use super::{STATUS_PX, TAG_PX, TAG_TRACK, VALUE_PX, WORD_PX, WORD_TRACK};
use crate::ui::kit::data::{Control, Item, RowData, Screen};
use crate::ui::kit::layout::{CtrlBox, ItemBox, Layout, Line, MAX_PIPS, THUMB_R};
use crate::ui::kit::skin2::{self, col, BadgeGlyph, Look, CUT_ROW};
use crate::ui::prim::{Align, Border, FontRole, Prim, Rect, Rgba};
use crate::ui::theme::{BLUR_MENU, BLUR_PEEK, DESIGN_W, SCRIM_MENU, SCRIM_PEEK};

/// How far outside the list's clip an item may start and still be drawn (the focused row's glow).
const CULL: f32 = 12.0;

pub(super) fn prims(s: &Screen, l: &Layout, win: Rect, front: bool) -> Vec<Prim> {
	let mut out = Vec::new();
	if s.peek {
		out.push(Prim::Backdrop { blur_px: BLUR_PEEK, scrim: SCRIM_PEEK });
		peek_pill(&mut out, s, l);
		return out;
	}
	out.push(Prim::Backdrop { blur_px: BLUR_MENU, scrim: SCRIM_MENU });
	skin2::scrim(&mut out);
	skin2::frame(&mut out, win);
	header(&mut out, l, win, front);
	tabs(&mut out, s, l);
	list(&mut out, s, l);
	if let Some(d) = &l.detail {
		paint_detail::detail(&mut out, s, d, &l.extra);
	}
	for h in &l.hints {
		for ld in &h.leads {
			skin2::lead(&mut out, ld, s.glyphs);
		}
		skin2::text(&mut out, h.text.x, h.text.y, FontRole::Medium, HINT_PX, col::BODY, Align::Left, 0.0, 0.0, &h.text.text);
	}
	out
}

/// The header bar across the window (less `HEAD_INSET` each side), the badge and caption / word moved with the window's left edge,
/// the status and notice with its right edge.
fn header(out: &mut Vec<Prim>, l: &Layout, win: Rect, front: bool) {
	let (dx, dxr) = (win.x, win.right() - DESIGN_W);
	skin2::header(out, Rect::new(win.x + HEAD_INSET, HEAD_Y, win.w - 2.0 * HEAD_INSET, HEAD_H));
	let glyph = if front { BadgeGlyph::None } else { BadgeGlyph::Pause };
	skin2::badge(out, Rect::new(BADGE.x + dx, BADGE.y, BADGE.w, BADGE.h), glyph);
	let e = &l.extra;
	if let Some(c) = &e.caption {
		w::line(out, c, dx, FontRole::SemiBold, CAPTION_PX, col::LABEL, Align::Left, 0.0, CAPTION_TRACK);
	}
	if let Some(word) = &e.word {
		w::line(out, word, dx, FontRole::Condensed, WORD_PX, col::GOLD, Align::Left, 0.0, WORD_TRACK);
		let b = e.word_bar;
		skin2::glow_bar(out, Rect::new(b.x + dx, b.y, b.w, b.h), col::GOLD, 4.0);
	}
	let h = &l.head;
	if let Some((r, line)) = &h.notice {
		let ink = skin2::pill(out, Rect::new(r.x + dxr, r.y, r.w, r.h), true, false);
		w::line(out, line, dxr, FontRole::SemiBold, STATUS_PX, ink, Align::Center, r.w - 8.0, 0.0);
	}
	w::line(out, &h.status, dxr, FontRole::Regular, STATUS_PX, col::LABEL, Align::Right, 0.0, 0.0);
}

/// The sub-tab pills (the current one gold) between the two tab keycaps.
fn tabs(out: &mut Vec<Prim>, s: &Screen, l: &Layout) {
	let h = &l.head;
	if !h.tab_prev.text.is_empty() {
		skin2::cap_rect(out, h.tab_prev.rect, &h.tab_prev.text, false);
	}
	for (i, t) in h.tabs.iter().enumerate() {
		let ink = skin2::pill(out, t.rect, i == s.tab, false);
		skin2::text(out, t.text.x, t.text.y, FontRole::Condensed, PILL_PX, ink, Align::Center, (t.rect.w - 8.0).max(1.0), PILL_TRACK, &t.text.text);
	}
	if !h.tab_next.text.is_empty() {
		skin2::cap_rect(out, h.tab_next.rect, &h.tab_next.text, false);
	}
}

fn shown(r: Rect, vp: Rect) -> bool {
	r.bottom() > vp.y - CULL && r.y < vp.bottom() + CULL
}

fn list(out: &mut Vec<Prim>, s: &Screen, l: &Layout) {
	let vp = l.viewport;
	out.push(Prim::ClipPush { rect: vp, radius: 0.0 });
	for (i, it) in l.items.iter().enumerate() {
		if !shown(it.rect(), vp) {
			continue;
		}
		match (it, s.items.get(i)) {
			(ItemBox::Banner { rect, text, button, button_text }, _) => banner(out, *rect, text, *button, button_text),
			(ItemBox::Section { rect, text }, _) => skin2::section(out, text.x, text.y, rect.right() - text.x, &text.text, ""),
			(ItemBox::Row { rect, label, label_w, ctrl, .. }, Some(Item::Row(r))) => {
				let sel = s.focus == Some(i);
				skin2::row_box(out, *rect, CUT_ROW, sel, r.dim);
				let (lc, vc) = skin2::row_colours(sel, r.dim);
				skin2::text(out, label.x, label.y, FontRole::SemiBold, LABEL_PX, lc, Align::Left, *label_w, 0.0, &label.text);
				control(out, r, ctrl, sel, vc);
			}
			_ => {}
		}
	}
	for (_, r, t) in &l.extra.tags {
		if shown(*r, vp) {
			let c = col::fade(col::LABEL, 0.62);
			out.push(Prim::Chamfer { rect: *r, cut: 4.0, top: Rgba::rgba(0, 0, 0, 0.0), bottom: Rgba::rgba(0, 0, 0, 0.0), border: Some(Border { width: 1.0, colour: col::fade(col::LABEL, 0.4) }), glow: None });
			skin2::text(out, r.cx(), r.cy(), FontRole::Condensed, TAG_PX, c, Align::Center, r.w - 4.0, TAG_TRACK, t);
		}
	}
	scrollbar(out, l);
	out.push(Prim::ClipPop);
}

fn banner(out: &mut Vec<Prim>, rect: Rect, text: &Line, button: Rect, button_text: &Line) {
	skin2::boxed(out, rect, Look::Owned);
	let end = if button.w > 0.0 { button.x - 10.0 } else { rect.right() - 14.0 };
	skin2::text(out, text.x, text.y, FontRole::SemiBold, LABEL_PX - 1.0, col::TEXT2, Align::Left, (end - text.x).max(1.0), 0.0, &text.text);
	if button.w > 0.0 {
		let ink = skin2::button_bg(out, button, true);
		skin2::text(out, button_text.x, button_text.y, FontRole::Condensed, CHIP_PX + 2.0, ink, Align::Center, button.w - 8.0, 0.04, &button_text.text);
	}
}

/// A Choice row's chevron (none for a zero rect: one value).
fn arrow(out: &mut Vec<Prim>, r: Rect, right: bool, colour: Rgba) {
	if r.w > 0.0 {
		out.push(Prim::Chevron { rect: Rect::new(r.cx() - 6.0, r.cy() - 6.0, 12.0, 12.0), right, colour });
	}
}

fn control(out: &mut Vec<Prim>, r: &RowData, b: &CtrlBox, sel: bool, vc: Rgba) {
	let accent = w::dim(if sel { col::GOLD } else { col::CYAN }, r.dim);
	let arrows = w::dim(if sel { col::GOLD } else { col::LABEL }, r.dim);
	let off = w::dim(col::PIP_OFF, r.dim);
	match (&r.control, b) {
		(Control::Choice { value, index, count }, CtrlBox::Choice { prev, next, value: vb, pips }) => {
			arrow(out, *prev, false, arrows);
			arrow(out, *next, true, arrows);
			let dy = if pips.is_empty() { 0.0 } else { -2.0 };
			skin2::text(out, vb.cx(), vb.cy() + dy, FontRole::SemiBold, VALUE_PX, vc, Align::Center, vb.w, 0.0, value);
			if *count > MAX_PIPS {
				if let Some(t) = pips.first() {
					let pw = (t.w / *count as f32).max(10.0).min(t.w);
					let x = t.x + (t.w - pw) * (*index).min(count - 1) as f32 / (count - 1) as f32;
					out.push(Prim::RRect { rect: *t, radius: 1.0, fill: off, border: None });
					out.push(Prim::RRect { rect: Rect::new(x, t.y, pw, t.h), radius: 1.0, fill: accent, border: None });
				}
			} else {
				for (k, p) in pips.iter().enumerate() {
					out.push(Prim::RRect { rect: *p, radius: 1.0, fill: if k == *index { accent } else { off }, border: None });
				}
			}
		}
		(Control::Toggle { value, on }, CtrlBox::Toggle { switch, value: vb }) => {
			skin2::text(out, vb.right(), vb.cy(), FontRole::SemiBold, VALUE_PX, vc, Align::Right, 0.0, 0.0, value);
			let fill = if *on { accent.tint(0.35 * accent.a as f32 / 255.0) } else { off };
			let border = Border { width: 1.0, colour: if *on { accent } else { w::dim(col::CAP_BORDER, r.dim) } };
			out.push(Prim::RRect { rect: *switch, radius: switch.h * 0.5, fill, border: Some(border) });
			let d = switch.h - 6.0;
			let kx = if *on { switch.right() - 3.0 - d } else { switch.x + 3.0 };
			let knob = if *on { accent } else { w::dim(col::TEXT2, r.dim) };
			out.push(Prim::RRect { rect: Rect::new(kx, switch.y + 3.0, d, d), radius: d * 0.5, fill: knob, border: None });
		}
		(Control::Slider { value, t }, CtrlBox::Slider { track, value: vb }) => {
			let cy = track.cy();
			out.push(Prim::RRect { rect: Rect::new(track.x, cy - 2.0, track.w, 4.0), radius: 2.0, fill: off, border: None });
			let cx = track.x + THUMB_R + t.clamp(0.0, 1.0) * (track.w - 2.0 * THUMB_R);
			if cx > track.x {
				skin2::glow_bar(out, Rect::new(track.x, cy - 2.0, cx - track.x, 4.0), accent, if r.dim { 0.0 } else { 3.0 });
			}
			let knob = Rect::new(cx - THUMB_R * 0.8, cy - THUMB_R * 0.8, THUMB_R * 1.6, THUMB_R * 1.6);
			out.push(Prim::RRect { rect: knob, radius: knob.h * 0.5, fill: w::dim(col::WHITE, r.dim), border: Some(Border { width: 2.0, colour: accent }) });
			skin2::text(out, vb.right(), vb.cy(), FontRole::SemiBold, VALUE_PX, vc, Align::Right, 0.0, 0.0, value);
		}
		(Control::Chips(chips), CtrlBox::Chips(rects)) => {
			for (c, rc) in chips.iter().zip(rects) {
				let ink = skin2::pill(out, *rc, c.selected && !r.dim, c.disabled || r.dim);
				let t = crate::ui::kit::text::upper(&c.text);
				skin2::text(out, rc.cx(), rc.cy(), FontRole::Condensed, CHIP_PX + 1.0, ink, Align::Center, (rc.w - 6.0).max(1.0), 0.04, &t);
			}
		}
		_ => {}
	}
}

/// A thin cyan bar at x 724 while the list overflows.
fn scrollbar(out: &mut Vec<Prim>, l: &Layout) {
	if l.max_scroll <= 0.0 {
		return;
	}
	let vp = l.viewport;
	let h = (vp.h * vp.h / (vp.h + l.max_scroll)).max(30.0);
	let y = vp.y + (vp.h - h) * (l.scroll / l.max_scroll);
	out.push(Prim::RRect { rect: Rect::new(724.0, vp.y, 3.0, vp.h), radius: 1.5, fill: col::TRACK, border: None });
	skin2::glow_bar(out, Rect::new(724.0, y, 3.0, h), col::CYAN, 3.0);
}

/// The pill shown while peeking: a chamfer card with the lead and the word.
fn peek_pill(out: &mut Vec<Prim>, s: &Screen, l: &Layout) {
	skin2::chamfer(out, l.pill, 9.0, col::CARD_TOP, col::CARD_BOTTOM, Some((1.0, col::CARD_BORDER)), None);
	for ld in &l.pill_leads {
		skin2::lead(out, ld, s.glyphs);
	}
	skin2::text(out, l.pill_text.x, l.pill_text.y, FontRole::Condensed, LABEL_PX, col::TEXT, Align::Left, 0.0, 0.04, &l.pill_text.text);
}
