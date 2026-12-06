//! [b100] Modern 2.0 geometry of the options `Screen`: header words, sub-tab pills with their keycaps, the list (banner, sections,
//! chamfer rows and their controls), the reason tags, the centred hint footer and the peek pill. Same `Layout` as Modern 1.0.
use crate::ui::kit::data::{Control, HintKind, Item, RowData, Screen};
use crate::ui::kit::layout::{leads, CapBox, CtrlBox, Header, HintBox, ItemBox, Lead, LeadWhat, Line, Layout, TabBox, MAX_PIPS};
use crate::ui::kit::text::{run_width, upper, TextMeasure};
use super::{detail, w, Extra};
use super::{BANNER_H, CONTENT_PAD, CONTENT_Y, LIST, PILL_H, PILL_PX, PILL_RIGHT, PILL_TRACK, PILL_Y, ROW_H, ROW_STEP, SECTION_H, VIEW};
use super::{CAPTION_PX, CHIP_PX, HEAD_H, HEAD_Y, HINT_CY, HINT_PX, LABEL_PX, TAG_PX, TAG_TRACK, VALUE_PX, WORD_PX, WORD_TRACK};
use crate::ui::prim::{FontRole, Rect};
use crate::ui::theme::DESIGN_W;

/// Pill padding (each side) and the gap between pills; a row of pills too wide for its room loses padding first, then text width
/// (the renderer shrinks a run to its `max_w`).
const PILL_PAD: f32 = 14.0;
const PILL_PAD_MIN: f32 = 7.0;
const PILL_GAP: f32 = 6.0;
/// The value box of a Choice row (the mockup's 87 is too narrow for "Ultra Performance"; the run shrinks past it).
const VALUE_W: f32 = 104.0;
const ARROW_W: f32 = 22.0;

pub(super) fn build(s: &Screen, m: &dyn TextMeasure) -> Layout {
	let mut extra = Extra::default();
	let max_scroll = max_scroll(s);
	let scroll = s.scroll.clamp(0.0, max_scroll);
	let items = list(s, m, scroll, &mut extra);
	let head = header(s, m, &mut extra);
	let det = s.detail.as_ref().map(|d| detail::layout(d, s, m, &mut extra));
	let (pill, pill_leads, pill_text) = pill(s, m);
	Layout {
		head,
		list: LIST,
		viewport: VIEW,
		scroll,
		max_scroll,
		items,
		detail: det,
		hints: hints(s, m),
		pill,
		pill_leads,
		pill_text,
		extra,
	}
}

/// "PAUSED · OPTIONS" -> caption "PAUSED" above the bar, word "OPTIONS" in it (no separator: no caption).
fn split_title(t: &str) -> (String, String) {
	match t.rsplit_once(" \u{b7} ") {
		Some((a, b)) => (upper(a), upper(b)),
		None => (String::new(), upper(t)),
	}
}

fn header(s: &Screen, m: &dyn TextMeasure, extra: &mut Extra) -> Header {
	let (caption, word) = split_title(&s.title);
	let ww = run_width(m, FontRole::Condensed, WORD_PX, &word, WORD_TRACK);
	let word_cy = HEAD_Y + HEAD_H * 0.5 - 3.0;
	extra.caption = (!caption.is_empty()).then(|| Line { text: caption, x: 164.0, y: 71.0 });
	extra.word_bar = Rect::new(137.0, HEAD_Y + HEAD_H - 9.0 - 3.0, ww, 3.0);
	extra.word = Some(Line { text: word, x: 137.0, y: word_cy });
	let (pt, nt) = match leads(HintKind::Tabs, s.device, s.glyphs).as_slice() {
		[LeadWhat::Key(a), LeadWhat::Key(b)] => (a.clone(), b.clone()),
		_ => (String::new(), String::new()),
	};
	let cy = PILL_Y + PILL_H * 0.5;
	let cap = |t: &str, x: f32| {
		let cw = w::cap_w(m, t);
		CapBox { rect: Rect::new(x, cy - w::CAP_H * 0.5, cw, w::CAP_H), text: t.to_string() }
	};
	let tab_prev = cap(&pt, LIST.x);
	let texts: Vec<String> = s.tabs.iter().map(|n| upper(n)).collect();
	let tws: Vec<f32> = texts.iter().map(|t| run_width(m, FontRole::Condensed, PILL_PX, t, PILL_TRACK)).collect();
	let next_w = w::cap_w(m, &nt);
	let x0 = tab_prev.rect.right() + 8.0;
	let room = PILL_RIGHT - 8.0 - next_w - x0 - PILL_GAP * (texts.len().max(1) - 1) as f32;
	let (pad, text_w) = fit_pills(&tws, room);
	let mut x = x0;
	let mut tabs = Vec::new();
	for (t, tw) in texts.into_iter().zip(tws) {
		let tw = tw.min(text_w);
		let rect = Rect::new(x, PILL_Y, tw + 2.0 * pad, PILL_H);
		tabs.push(TabBox { text: Line { text: t, x: rect.cx(), y: rect.cy() }, bar: Rect::new(rect.x, rect.bottom(), rect.w, 0.0), rect });
		x = rect.right() + PILL_GAP;
	}
	let tab_next = cap(&nt, if tabs.is_empty() { x0 } else { x - PILL_GAP + 8.0 });
	let notice = s.notice.as_ref().map(|n| {
		let nw = run_width(m, FontRole::SemiBold, CAPTION_PX, n, 0.0) + 20.0;
		(Rect::new(1173.0 - nw, 60.0, nw, 22.0), Line { text: n.clone(), x: 1173.0 - nw * 0.5, y: 71.0 })
	});
	Header {
		title: extra.caption.clone().unwrap_or(Line { text: String::new(), x: 164.0, y: 71.0 }),
		status: Line { text: s.status.clone(), x: 1149.0, y: word_cy },
		notice,
		tab_prev,
		tab_next,
		tabs,
	}
}

/// The pills' padding and the widest text a pill may keep, so the row fits `room` (text widths + padding).
fn fit_pills(tws: &[f32], room: f32) -> (f32, f32) {
	let n = tws.len() as f32;
	let total: f32 = tws.iter().sum();
	if total + n * 2.0 * PILL_PAD <= room || n == 0.0 {
		return (PILL_PAD, f32::MAX);
	}
	let pad = ((room - total) / (n * 2.0)).clamp(PILL_PAD_MIN, PILL_PAD);
	let left = room - n * 2.0 * pad;
	if total <= left {
		return (pad, f32::MAX);
	}
	// cap the widest texts at one width so the sum fits (a water level over the widths)
	let mut sorted = tws.to_vec();
	sorted.sort_by(|a, b| a.total_cmp(b));
	let (mut used, mut cap) = (0.0, left / n);
	for (i, t) in sorted.iter().enumerate() {
		let rest = n - i as f32;
		let c = (left - used) / rest;
		if *t > c {
			cap = c;
			break;
		}
		used += t;
		cap = *t;
	}
	(pad, cap.max(1.0))
}

/// How far the list scrolls at most (heights only, as `list` stacks them).
fn max_scroll(s: &Screen) -> f32 {
	let h: f32 = s
		.items
		.iter()
		.map(|it| match it {
			Item::Banner(_) => 4.0 + BANNER_H + 6.0,
			Item::Section(_) => SECTION_H,
			Item::Row(_) => ROW_STEP,
		})
		.sum();
	(CONTENT_Y + h + CONTENT_PAD - VIEW.bottom()).max(0.0)
}

fn list(s: &Screen, m: &dyn TextMeasure, scroll: f32, extra: &mut Extra) -> Vec<ItemBox> {
	let mut y = CONTENT_Y - scroll;
	let mut out = Vec::with_capacity(s.items.len());
	for (i, it) in s.items.iter().enumerate() {
		match it {
			Item::Banner(b) => {
				y += 4.0;
				let rect = Rect::new(LIST.x, y, LIST.w, BANNER_H);
				// [PC] No button text = no button (a zero rect: never drawn or hit).
				let bw = if b.button.is_empty() { 0.0 } else { run_width(m, FontRole::Condensed, CHIP_PX + 2.0, &upper(&b.button), 0.04) + 28.0 };
				let button = Rect::new(rect.right() - 10.0 - bw, rect.cy() - 13.0, bw, if bw > 0.0 { 26.0 } else { 0.0 });
				out.push(ItemBox::Banner {
					rect,
					text: Line { text: b.text.clone(), x: rect.x + 14.0, y: rect.cy() },
					button,
					button_text: Line { text: upper(&b.button), x: button.cx(), y: button.cy() },
				});
				y += BANNER_H + 6.0;
			}
			Item::Section(t) => {
				let rect = Rect::new(LIST.x, y, LIST.w, SECTION_H);
				out.push(ItemBox::Section { rect, text: Line { text: upper(t), x: rect.x + 2.0, y: rect.y + 19.0 } });
				y += SECTION_H;
			}
			Item::Row(r) => {
				let tag = s.tags.iter().find(|(k, _)| *k == i).map(|(_, t)| t.as_str());
				out.push(row_box(i, r, Rect::new(LIST.x, y, LIST.w, ROW_H), tag, m, extra));
				y += ROW_STEP;
			}
		}
	}
	out
}

fn row_box(i: usize, r: &RowData, rect: Rect, tag: Option<&str>, m: &dyn TextMeasure, extra: &mut Extra) -> ItemBox {
	let right = rect.right() - 12.0;
	let (ctrl, mut left) = ctrl_box(&r.control, rect, right, m);
	if let Some(t) = tag.filter(|_| r.dim) {
		let t = upper(t);
		let tw = run_width(m, FontRole::Condensed, TAG_PX, &t, TAG_TRACK) + 12.0;
		let tr = Rect::new(left - 10.0 - tw, rect.cy() - 7.5, tw, 15.0);
		if tr.x > rect.x + 120.0 {
			left = tr.x;
			extra.tags.push((i, tr, t));
		}
	}
	let hit_w = (left - 10.0 - rect.x).max(0.0);
	ItemBox::Row {
		rect,
		label: Line { text: r.label.clone(), x: rect.x + 16.0, y: rect.cy() },
		label_hit: Rect::new(rect.x, rect.y, hit_w, ROW_H),
		label_w: (hit_w - 16.0).max(0.0),
		ctrl,
	}
}

/// The control's boxes and the x where its column starts (same kinds as Modern 1.0, 2.0 sizes).
pub(super) fn ctrl_box(c: &Control, row: Rect, right: f32, m: &dyn TextMeasure) -> (CtrlBox, f32) {
	match c {
		Control::None => (CtrlBox::None, right),
		Control::Choice { count, .. } => {
			// [PC] One value (or none): no arrows and no pips (zero rects, never drawn or hit; the column stays).
			let live = *count > 1;
			let b = if live { ARROW_W } else { 0.0 };
			let bh = if live { ROW_H - 4.0 } else { 0.0 };
			let next = Rect::new(right - ARROW_W, row.y + 2.0, b, bh);
			let value = Rect::new(right - ARROW_W - 2.0 - VALUE_W, row.y, VALUE_W, ROW_H);
			let prev = Rect::new(value.x - 2.0 - ARROW_W, row.y + 2.0, b, bh);
			let n = *count as f32;
			let x0 = value.cx() - (n * 10.0 + (n - 1.0).max(0.0) * 3.0) * 0.5;
			let pips = if *count > MAX_PIPS {
				vec![Rect::new(value.x + 10.0, row.y + 26.0, value.w - 20.0, 2.0)]
			} else {
				(0..*count).filter(|_| live).map(|i| Rect::new(x0 + i as f32 * 13.0, row.y + 26.0, 10.0, 2.0)).collect()
			};
			(CtrlBox::Choice { prev, next, value, pips }, prev.x)
		}
		Control::Toggle { value, .. } => {
			let switch = Rect::new(right - 40.0, row.y + 6.5, 40.0, 18.0);
			let vw = run_width(m, FontRole::SemiBold, VALUE_PX, value, 0.0).max(30.0);
			let value = Rect::new(switch.x - 10.0 - vw, row.y, vw, ROW_H);
			(CtrlBox::Toggle { switch, value }, value.x)
		}
		Control::Slider { .. } => {
			let value = Rect::new(right - 48.0, row.y, 48.0, ROW_H);
			let track = Rect::new(value.x - 8.0 - 150.0, row.y + 5.5, 150.0, 20.0);
			(CtrlBox::Slider { track, value }, track.x)
		}
		Control::Chips(chips) => {
			let mut x = right;
			let mut rects = Vec::new();
			for c in chips.iter().rev() {
				let cw = run_width(m, FontRole::Condensed, CHIP_PX + 1.0, &upper(&c.text), 0.04) + 18.0;
				x -= cw;
				rects.push(Rect::new(x, row.y + 4.0, cw, ROW_H - 8.0));
				x -= 5.0;
			}
			rects.reverse();
			let left = rects.first().map_or(right, |r| r.x);
			(CtrlBox::Chips(rects), left)
		}
	}
}

/// Places leads (2.0 keycaps or pad glyphs) left to right from `x`, centred on `cy`; returns them and the x after the last.
pub(super) fn place(m: &dyn TextMeasure, whats: &[LeadWhat], x: f32, cy: f32, glyph: f32, gap: f32) -> (Vec<Lead>, f32) {
	let mut out = Vec::new();
	let mut x = x;
	for (i, wh) in whats.iter().enumerate() {
		if i > 0 {
			x += gap;
		}
		let (wd, h) = match wh {
			LeadWhat::Key(t) => (w::cap_w(m, t), w::CAP_H),
			LeadWhat::Pad(_) => (glyph, glyph),
		};
		out.push(Lead { rect: Rect::new(x, cy - h * 0.5, wd, h), what: wh.clone() });
		x += wd;
	}
	(out, x)
}

/// The hint footer: entries centred on the design's middle at `HINT_CY`, 24 apart; Reset / Peek (and Back) are clickable boxes.
fn hints(s: &Screen, m: &dyn TextMeasure) -> Vec<HintBox> {
	let items: Vec<_> = s
		.hints
		.iter()
		.map(|h| {
			let whats = leads(h.kind, s.device, s.glyphs);
			let (_, lead_w) = place(m, &whats, 0.0, 0.0, w::CAP_H, 4.0);
			(h, whats, lead_w, run_width(m, FontRole::Medium, HINT_PX, &h.text, 0.0))
		})
		.collect();
	let total: f32 = items.iter().map(|(_, _, lw, tw)| lw + 7.0 + tw).sum::<f32>() + 24.0 * items.len().saturating_sub(1) as f32;
	let mut x = (DESIGN_W - total) * 0.5;
	let mut out = Vec::new();
	for (h, whats, lw, tw) in items {
		let (ls, end) = place(m, &whats, x, HINT_CY, w::CAP_H, 4.0);
		let wd = lw + 7.0 + tw;
		out.push(HintBox { kind: h.kind, rect: Rect::new(x - 6.0, HINT_CY - 14.0, wd + 12.0, 28.0), leads: ls, text: Line { text: h.text.clone(), x: end + 7.0, y: HINT_CY } });
		x += wd + 24.0;
	}
	out
}

/// The pill shown while peeking: centred, near the bottom.
fn pill(s: &Screen, m: &dyn TextMeasure) -> (Rect, Vec<Lead>, Line) {
	let whats = leads(HintKind::Peek, s.device, s.glyphs);
	let (_, lead_w) = place(m, &whats, 0.0, 0.0, 20.0, 4.0);
	let tw = run_width(m, FontRole::Condensed, LABEL_PX, &upper(&s.peek_text), 0.04);
	let wd = 22.0 + lead_w + 10.0 + tw + 22.0;
	let rect = Rect::new((DESIGN_W - wd) * 0.5, HINT_CY - 18.0, wd, 36.0);
	let (ls, end) = place(m, &whats, rect.x + 22.0, rect.cy(), 20.0, 4.0);
	(rect, ls, Line { text: upper(&s.peek_text), x: end + 10.0, y: rect.cy() })
}
