//! [b100] Modern 2.0 detail column of the options `Screen` inside the 9-slice side panel: a gold path line ("TAB · DEFAULT X"),
//! the title, the offered values as chips, the body, the note, the boxed action, the speed-cost meter (pips) and the footer with the
//! "View game" button at the bottom right. Same `DetailLayout` as Modern 1.0 (`now` / `default` stay None: the default is in the
//! path line, the current value is the gold chip), so `hit.rs` tests the box and footer buttons unchanged.
use super::{lay, w, Extra, PANEL};
use crate::ui::instances::MIN_SHRINK;
use crate::ui::kit::data::{BoxData, Detail, Footer, Meter, Screen};
use crate::ui::kit::layout::{leads, Line};
use crate::ui::kit::layout_detail::{BoxLayout, DetailLayout, FooterLayout, MeterLayout};
use crate::ui::kit::text::{run_width, upper, wrap, TextMeasure};
use crate::ui::prim::{FontRole, Rect};

/// The column inside the panel (left, width, top, bottom).
pub const X0: f32 = 792.0;
pub const W: f32 = 369.0;
pub const TOP: f32 = 219.0;
pub const BOTTOM: f32 = 610.0;
pub const GAP: f32 = 10.0;
pub const PATH_PX: f32 = 11.0;
pub const PATH_TRACK: f32 = 0.19;
pub const TITLE_PX: f32 = 29.0;
pub const TITLE_LH: f32 = 29.0 * 1.05;
pub const BODY_PX: f32 = 13.0;
pub const BODY_LH: f32 = 18.85;
pub const NOTE_PX: f32 = 11.0;
pub const NOTE_LH: f32 = 15.5;
/// The value chips: height, gap, text size.
pub const CHIP_H: f32 = 30.0;
pub const CHIP_GAP: f32 = 6.0;
pub const CHIP_PX: f32 = 13.0;
/// The stacked chips (one per line, see `chips`): height and gap.
const STACK_H: f32 = 24.0;
const STACK_GAP: f32 = 2.0;
/// The boxed action: text size, line height, button height.
pub const BOX_PX: f32 = 12.0;
pub const BOX_LH: f32 = 17.0;
pub const BOX_BTN_H: f32 = 28.0;
/// Buttons' word size (box and footer) and the footer button's height.
pub const BTN_PX: f32 = 14.0;
pub const BTN_H: f32 = 34.0;
/// The speed-cost meter: pip size and gap, text size.
pub const PIP_W: f32 = 17.0;
pub const PIP_H: f32 = 5.0;
pub const PIP_GAP: f32 = 4.0;
pub const METER_PX: f32 = 12.0;

fn lines(texts: Vec<String>, x: f32, top: f32, lh: f32) -> Vec<Line> {
	texts.into_iter().enumerate().map(|(i, text)| Line { text, x, y: top + (i as f32 + 0.5) * lh }).collect()
}

/// "OPTIONS / DISPLAY" + " · DEFAULT ON" (the Default pair's label without its colon).
fn path_text(d: &Detail) -> String {
	let mut p = upper(&d.path);
	if let Some((l, v)) = &d.default {
		let l = upper(l.trim().trim_end_matches(':').trim());
		if !p.is_empty() {
			p.push_str(" \u{b7} ");
		}
		p.push_str(&l);
		if !l.is_empty() && !v.is_empty() {
			p.push(' ');
		}
		// [REVIEW_JP4 #6] a Bind row's value is a kept key name (`ja::keep`): drop the marker here (`ja::unkept` would drop it anywhere too; the replace keeps the text itself marker-free)
		p.push_str(&upper(&v.replace(crate::ui::ja::KEEP, "")));
	}
	p
}

pub(super) fn layout(d: &Detail, s: &Screen, m: &dyn TextMeasure, extra: &mut Extra) -> DetailLayout {
	let mut floor = BOTTOM;
	let footer = d.footer.as_ref().map(|f| footer(f, s, m));
	if let Some(f) = &footer {
		floor = f.sep.y - GAP;
	}
	let meter = d.meter.as_ref().map(|mt| meter(mt, m, floor));
	if let Some(mt) = &meter {
		floor = mt.sep.y - GAP;
	}
	let mut y = TOP;
	let path = Line { text: path_text(d), x: X0, y: y + 6.0 };
	y += 12.0 + GAP;
	let title = lines(wrap(m, FontRole::Condensed, TITLE_PX, &d.title, W), X0, y, TITLE_LH);
	y += title.len() as f32 * TITLE_LH + GAP;
	if !s.values.is_empty() {
		y += chips(s, y, m, extra) + GAP + 4.0;
	}
	let mut bl = wrap(m, FontRole::Regular, BODY_PX, &d.body, W);
	let mut nl = d.note.as_ref().map(|n| wrap(m, FontRole::Regular, NOTE_PX, n, W)).unwrap_or_default();
	// A long language must not run into the meter / footer: the body, then the note, is cut short with an ellipsis.
	// The box text is cut first (room under the title and chips, one body line kept; 0 box lines when even one does not fit) so the box never passes `floor`.
	let box_ls = d.boxed.as_ref().map(|b| {
		let chrome = 24.0 + if b.button.is_empty() { 0.0 } else { 8.0 + BOX_BTN_H };
		let room = floor - y - BODY_LH - GAP - chrome;
		let mut ls = wrap(m, FontRole::Regular, BOX_PX, &b.text, W - 28.0);
		// No room for even one line: the text goes (0 lines), the button stays; with no button either the box goes.
		cut_lines(&mut ls, (room / BOX_LH).floor().max(0.0) as usize, m, BOX_PX, W - 28.0);
		ls
	});
	let box_ls = box_ls.filter(|ls| !ls.is_empty() || d.boxed.as_ref().is_some_and(|b| !b.button.is_empty()));
	let box_h = d.boxed.as_ref().zip(box_ls.as_ref()).map(|(b, ls)| boxed(b, m, 0.0, ls.clone()).rect.h);
	let tail = |n: usize| -> f32 {
		let note = if n > 0 { GAP + n as f32 * NOTE_LH } else { 0.0 };
		note + box_h.map_or(0.0, |h| GAP + h)
	};
	let body_max = ((floor - y - tail(nl.len())) / BODY_LH).floor().max(1.0) as usize;
	cut_lines(&mut bl, body_max, m, BODY_PX, W);
	let body_end = y + bl.len() as f32 * BODY_LH;
	let note_max = (0..=nl.len()).rev().find(|&n| body_end + tail(n) <= floor).unwrap_or(0);
	cut_lines(&mut nl, note_max, m, NOTE_PX, W);
	let body = lines(bl, X0, y, BODY_LH);
	y = body_end;
	let note = if nl.is_empty() {
		Vec::new()
	} else {
		y += GAP;
		let n = lines(nl, X0, y, NOTE_LH);
		y += n.len() as f32 * NOTE_LH;
		n
	};
	let boxed = d.boxed.as_ref().zip(box_ls).map(|(b, ls)| boxed(b, m, y + GAP, ls));
	DetailLayout { panel: PANEL, path, title, now: None, default: None, body, note, boxed, meter, footer }
}

/// The offered values as chips (the current one gold); returns the height they take. One row of equal chips when every text fits
/// its chip (the renderer squeezes a run only down to `MIN_SHRINK` = 0.8 of its size, then ends it with an ellipsis); otherwise one chip per line,
/// each the panel's full width ([b22 B2]: five upscaler names such as "Ultra performance (33%)" never fit a fifth of 369 units, in
/// any language, and Japanese is wider still). `m` measures the language's own texts (on the Japanese disc `FontMeasure` translates
/// them first), so the decision is the language's. A stacked chip's box is only as wide as its text (+ 24 units, at most the panel
/// width), so the current one's gold rule is as wide as the word, not the panel.
fn chips(s: &Screen, y: f32, m: &dyn TextMeasure, extra: &mut Extra) -> f32 {
	let n = s.values.len() as f32;
	let cw = (W - CHIP_GAP * (n - 1.0).max(0.0)) / n.max(1.0);
	let need = |t: &str| run_width(m, FontRole::Condensed, CHIP_PX, &upper(t), 0.04);
	let fits = s.values.iter().all(|c| need(&c.text) * MIN_SHRINK <= cw - 8.0 + 0.01);
	if fits {
		for (i, c) in s.values.iter().enumerate() {
			let r = Rect::new(X0 + i as f32 * (cw + CHIP_GAP), y, cw, CHIP_H);
			extra.chips.push((r, c.text.clone(), c.selected));
		}
		return CHIP_H;
	}
	for (i, c) in s.values.iter().enumerate() {
		let w = (need(&c.text) + 24.0).min(W);
		let r = Rect::new(X0 + (W - w) * 0.5, y + i as f32 * (STACK_H + STACK_GAP), w, STACK_H);
		extra.chips.push((r, c.text.clone(), c.selected));
	}
	n * STACK_H + (n - 1.0).max(0.0) * STACK_GAP
}

/// Keeps the first `max` lines; when lines were dropped the last one kept ends with an ellipsis (its last words go until it fits).
fn cut_lines(ls: &mut Vec<String>, max: usize, m: &dyn TextMeasure, px: f32, w: f32) {
	if ls.len() <= max {
		return;
	}
	ls.truncate(max);
	let Some(last) = ls.last_mut() else { return };
	*last = crate::ui::kit::text::ellipsize(last, |cut| m.width(FontRole::Regular, px, cut) <= w);
}

fn boxed(b: &BoxData, m: &dyn TextMeasure, top: f32, ls: Vec<String>) -> BoxLayout {
	let text_h = ls.len() as f32 * BOX_LH;
	let word = upper(&b.button);
	// [PC] No button text = no button (a zero rect: never drawn or hit).
	let has = !word.is_empty();
	let h = 12.0 + text_h + if has { 8.0 + BOX_BTN_H } else { 0.0 } + 12.0;
	let bw = if has { run_width(m, FontRole::Condensed, BTN_PX, &word, 0.03) + 28.0 } else { 0.0 };
	let button = Rect::new(X0 + 14.0, top + 12.0 + text_h + 8.0, bw, if has { BOX_BTN_H } else { 0.0 });
	BoxLayout {
		rect: Rect::new(X0, top, W, h),
		lines: lines(ls, X0 + 14.0, top + 12.0, BOX_LH),
		button,
		button_text: Line { text: word, x: button.cx(), y: button.cy() },
	}
}

/// The meter row above `bottom`: the label, `max` pips (cyan up to `level`), the level word at the right.
fn meter(mt: &Meter, m: &dyn TextMeasure, bottom: f32) -> MeterLayout {
	let tw = run_width(m, FontRole::SemiBold, METER_PX, &mt.text, 0.0).max(40.0);
	let n = mt.max as f32;
	let bars_w = n * PIP_W + (n - 1.0).max(0.0) * PIP_GAP;
	let label_w = (W - tw - 10.0 - bars_w - 12.0).max(40.0);
	let label = wrap(m, FontRole::Regular, METER_PX, &mt.label, label_w);
	let label_h = label.len() as f32 * NOTE_LH;
	let row_h = if label.len() > 1 { label_h } else { 18.0 };
	let sep_y = bottom - (10.0 + row_h) - 1.0;
	let cy = sep_y + 1.0 + 10.0 + row_h * 0.5;
	let text = Rect::new(X0 + W - tw, cy - 9.0, tw, 18.0);
	let x0 = text.x - 10.0 - bars_w;
	MeterLayout {
		sep: Rect::new(X0, sep_y, W, 1.0),
		label: match label.len() {
			0 | 1 => label.into_iter().map(|text| Line { text, x: X0, y: cy }).collect(),
			_ => lines(label, X0, cy - label_h * 0.5, NOTE_LH),
		},
		label_w,
		bars: (0..mt.max).map(|i| Rect::new(x0 + i as f32 * (PIP_W + PIP_GAP), cy - PIP_H * 0.5, PIP_W, PIP_H)).collect(),
		level: mt.level,
		text,
		word: mt.text.clone(),
	}
}

/// The footer: the note at the left, the button (lead + word) at the bottom right of the column.
fn footer(f: &Footer, s: &Screen, m: &dyn TextMeasure) -> FooterLayout {
	let whats = leads(f.lead, s.device, s.glyphs);
	let (_, lead_end) = lay::place(m, &whats, 0.0, 0.0, w::CAP_H, 4.0);
	let word = upper(&f.button);
	let tw = run_width(m, FontRole::Condensed, BTN_PX, &word, 0.03);
	let bw = 12.0 + lead_end + 8.0 + tw + 14.0;
	let note_w = (W - bw - 12.0).max(0.0);
	let note = wrap(m, FontRole::Regular, NOTE_PX, &f.note, note_w);
	let note_h = note.len() as f32 * NOTE_LH;
	let row_h = note_h.max(BTN_H);
	let cy = BOTTOM - row_h * 0.5;
	let button = Rect::new(X0 + W - bw, cy - BTN_H * 0.5, bw, BTN_H);
	let (ls, end) = lay::place(m, &whats, button.x + 12.0, cy, w::CAP_H, 4.0);
	FooterLayout {
		sep: Rect::new(X0, BOTTOM - row_h - 10.0 - 1.0, W, 1.0),
		note: lines(note, X0, cy - note_h * 0.5, NOTE_LH),
		note_w,
		button,
		leads: ls,
		// The word is centred in the room right of the lead.
		text: Line { text: word, x: (end + 8.0 + button.right() - 14.0) * 0.5, y: cy },
	}
}
