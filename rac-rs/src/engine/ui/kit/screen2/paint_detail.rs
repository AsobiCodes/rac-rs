//! [b100] Draws the Modern 2.0 detail column (`detail.rs` places it): the 9-slice side panel, the gold path line and title, the
//! value chips, body, note, the boxed action, the meter pips and the footer button.
use super::detail::{BODY_PX, BOX_PX, BTN_PX, CHIP_PX, METER_PX, NOTE_PX, PATH_PX, PATH_TRACK, TITLE_PX, W};
use super::Extra;
use crate::ui::kit::data::Screen;
use crate::ui::kit::layout::Line;
use crate::ui::kit::layout_detail::DetailLayout;
use crate::ui::kit::skin2::{self, col, Look};
use crate::ui::kit::text::upper;
use crate::ui::prim::{Align, FontRole, Prim, Rect, Rgba};

#[allow(clippy::too_many_arguments)]
fn run(out: &mut Vec<Prim>, l: &Line, role: FontRole, px: f32, colour: Rgba, align: Align, max_w: f32, track: f32) {
	if !l.text.is_empty() {
		skin2::text(out, l.x, l.y, role, px, colour, align, max_w, track, &l.text);
	}
}

/// A thin cyan rule (the meter's and the footer's separators).
fn sep(out: &mut Vec<Prim>, r: Rect) {
	out.push(Prim::RRect { rect: r, radius: 0.0, fill: col::CYAN.tint(0.22), border: None });
}

pub(super) fn detail(out: &mut Vec<Prim>, s: &Screen, d: &DetailLayout, extra: &Extra) {
	skin2::side_panel(out, d.panel);
	run(out, &d.path, FontRole::SemiBold, PATH_PX, col::GOLD_DIM, Align::Left, W, PATH_TRACK);
	for l in &d.title {
		run(out, l, FontRole::Condensed, TITLE_PX, col::GOLD, Align::Left, W, 0.0);
	}
	for (r, t, cur) in &extra.chips {
		// Plain labels, not pills: the panel's values are not clickable (a pill plate would promise a click); the current one is
		// gold with a thin rule under it.
		let ink = if *cur { col::GOLD } else { col::LABEL };
		skin2::text(out, r.cx(), r.cy(), FontRole::Condensed, CHIP_PX, ink, Align::Center, r.w - 8.0, 0.04, &upper(t));
		if *cur {
			out.push(Prim::RRect { rect: Rect::new(r.x + 6.0, r.bottom() - 4.0, (r.w - 12.0).max(0.0), 2.0), radius: 0.0, fill: col::GOLD, border: None });
		}
	}
	for l in &d.body {
		run(out, l, FontRole::Regular, BODY_PX, col::BODY, Align::Left, W, 0.0);
	}
	for l in &d.note {
		run(out, l, FontRole::Regular, NOTE_PX, col::LABEL, Align::Left, W, 0.0);
	}
	if let Some(b) = &d.boxed {
		skin2::boxed(out, b.rect, Look::Owned);
		for l in &b.lines {
			run(out, l, FontRole::Regular, BOX_PX, col::TEXT2, Align::Left, b.rect.w - 28.0, 0.0);
		}
		if b.button.w > 0.0 {
			let ink = skin2::button_bg(out, b.button, true);
			run(out, &b.button_text, FontRole::Condensed, BTN_PX, ink, Align::Center, b.button.w - 8.0, 0.03);
		}
	}
	if let Some(mt) = &d.meter {
		sep(out, mt.sep);
		for l in &mt.label {
			run(out, l, FontRole::Regular, METER_PX, col::LABEL, Align::Left, mt.label_w, 0.0);
		}
		for (i, r) in mt.bars.iter().enumerate() {
			if (i as u8) < mt.level {
				skin2::glow_bar(out, *r, col::CYAN, 3.0);
			} else {
				out.push(Prim::RRect { rect: *r, radius: 0.0, fill: col::PIP_OFF, border: None });
			}
		}
		skin2::text(out, mt.text.right(), mt.text.cy(), FontRole::SemiBold, METER_PX, col::TEXT, Align::Right, 0.0, 0.0, &mt.word);
	}
	if let Some(f) = &d.footer {
		sep(out, f.sep);
		for l in &f.note {
			run(out, l, FontRole::Regular, NOTE_PX, col::LABEL, Align::Left, f.note_w, 0.0);
		}
		let ink = skin2::button_bg(out, f.button, false);
		for l in &f.leads {
			skin2::lead(out, l, s.glyphs);
		}
		let room = f.button.right() - 14.0 - f.leads.last().map_or(f.button.x + 12.0, |l| l.rect.right() + 8.0);
		run(out, &f.text, FontRole::Condensed, BTN_PX, ink, Align::Center, room.max(0.0), 0.03);
	}
}
