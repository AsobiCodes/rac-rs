//! [b100 E2a2] The pause shell in Modern 2.0 (the AM2016 look of build 100): the navy scrim over the whole plane (the FIRST big
//! RRect: the packs cut picture holes in it by its fill, `shell::scrim()`), the full-window steel frame, the header bar with the hex
//! badge (pause glyph), "PAUSED" above it, the tabs between the prev / next tab keycaps (active gold with a glowing underline, idle
//! grey), the site name top right and the bolts figure with the hex-nut icon at the bar's right end. The header follows the window
//! (`win` in design units: `skin2::window_rect`, or `DESIGN_RECT`): x from the left edge `L(x) = win.x + x`, from the right edge
//! `R(x) = win.right() - (1280 - x)`, y from the top `T(y) = win.y + y`. The tab hit rects (`MenuBox::rect`) are what is drawn: the
//! tab's text with its padding, the bar's full height. Declared in `shell.rs` (`shell::shell2`); Modern 1.0 never comes here.
use crate::ui::kit::layout::{leads, Lead, LeadWhat, Line};
use crate::ui::kit::page::{MenuBox, PageLayout, PageScreen};
use crate::ui::kit::shell::{Shell, ShellBox};
use crate::ui::kit::skin2::{self, col, BadgeGlyph, KEYCAP_H};
use crate::ui::kit::text::{run_width, upper, TextMeasure};
use crate::ui::kit::HintKind;
use crate::ui::prim::{Align, FontRole, Prim, Rect};
use crate::ui::theme::DESIGN_W;

/// The header bar: left edge `L(80)`, top `T(100)`, as wide as the window less 80 a side, 56 tall.
pub const BAR_X: f32 = 80.0;
pub const BAR_Y: f32 = 100.0;
pub const BAR_H: f32 = 56.0;
/// The badge (80 x 80 at `L(47)`, `T(88)`: centred on the bar's middle line).
pub const BADGE: Rect = Rect::new(47.0, 88.0, 80.0, 80.0);
/// "PAUSED" above the bar.
pub const LABEL_X: f32 = 164.0;
pub const LABEL_Y: f32 = 77.0;
pub const LABEL_PX: f32 = 12.0;
pub const LABEL_TRACK: f32 = 0.28;
/// The tabs: Condensed `TAB_PX` (down to `TAB_MIN_PX` when they would run into the bolts), padding `TAB_PAD` a side, from `L(TABS_X)`
/// after the prev keycap.
pub const TAB_PX: f32 = 20.0;
pub const TAB_MIN_PX: f32 = 13.0;
pub const TAB_TRACK: f32 = 0.067;
pub const TAB_PAD: f32 = 13.5;
pub const TABS_X: f32 = 137.0;
/// The active tab's underline: 3 tall, 12 above the bar's bottom, glowing.
pub const UNDERLINE_H: f32 = 3.0;
pub const UNDERLINE_UP: f32 = 12.0;
pub const UNDERLINE_GLOW: f32 = 6.0;
/// The site block (right-aligned at `R(SITE_RIGHT)`): its small label and the name.
pub const SITE_RIGHT: f32 = 1173.0;
pub const SITE_LABEL_Y: f32 = 72.0;
pub const SITE_LABEL_PX: f32 = 10.0;
pub const SITE_LABEL_TRACK: f32 = 0.14;
pub const SITE_Y: f32 = 88.0;
pub const SITE_PX: f32 = 18.0;
/// The bolts figure (right-aligned at `R(BOLTS_RIGHT)` on the bar's middle line) and the hex-nut icon left of it.
pub const BOLTS_RIGHT: f32 = 1149.0;
pub const BOLTS_PX: f32 = 21.0;
pub const ICON_GAP: f32 = 6.0;
/// Space kept between the next-tab keycap and the bolts block.
pub const BOLTS_GAP: f32 = 24.0;

/// The 2.0 header placed (`ShellBox::v2`): the window, the bar, the badge, the prev / next tab keycaps and the bolt icon.
#[derive(Clone, Debug, PartialEq)]
pub struct Head {
	pub win: Rect,
	pub bar: Rect,
	pub badge: Rect,
	/// The tab keys: the prev key left of the tabs, the next key right of them (keyboard keycaps or the pad's shoulder names).
	pub caps: Vec<Lead>,
	pub icon: Rect,
}

fn line(text: &str, x: f32, y: f32) -> Line {
	Line { text: text.to_string(), x, y }
}

/// The width of a lead placed alone.
fn lead_w(m: &dyn TextMeasure, w: &LeadWhat) -> f32 {
	skin2::place_leads(m, std::slice::from_ref(w), 0.0, 0.0, KEYCAP_H).1
}

/// The tab font size: `TAB_PX`, or smaller (not under `TAB_MIN_PX`) so `n` tabs with their padding fit in `avail`.
fn tab_px(s: &PageScreen, m: &dyn TextMeasure, avail: f32) -> f32 {
	let text: f32 = s.menu.iter().map(|b| run_width(m, FontRole::Condensed, TAB_PX, &upper(&b.text), TAB_TRACK)).sum();
	let pads = s.menu.len() as f32 * 2.0 * TAB_PAD;
	if text <= 0.0 || text + pads <= avail {
		TAB_PX
	} else {
		(TAB_PX * (avail - pads) / text).clamp(TAB_MIN_PX, TAB_PX)
	}
}

/// The 2.0 tabs and header in `win`: the tab boxes (hit rects = drawn tabs) and the `ShellBox` with `v2` set.
pub fn layout(s: &PageScreen, sh: &Shell, m: &dyn TextMeasure, win: Rect) -> (Vec<MenuBox>, ShellBox) {
	let lx = |x: f32| win.x + x;
	let rx = |x: f32| win.right() - (DESIGN_W - x);
	let ty = |y: f32| win.y + y;
	let bar = Rect::new(lx(BAR_X), ty(BAR_Y), (win.w - 2.0 * BAR_X).max(0.0), BAR_H);
	let cy = bar.cy();
	// The bolts block at the bar's right end.
	let fig_w = run_width(m, FontRole::Condensed, BOLTS_PX, &sh.bolts, 0.0);
	let fig_right = rx(BOLTS_RIGHT);
	let icon = Rect::new(fig_right - fig_w - ICON_GAP - BOLTS_PX, cy - BOLTS_PX * 0.5, BOLTS_PX, BOLTS_PX);
	let chip = Rect::new(icon.x, icon.y, fig_right - icon.x, BOLTS_PX);
	// The prev key, the tabs, the next key.
	let whats = leads(HintKind::Tabs, s.device, s.glyphs);
	let (mut caps, mut x) = skin2::place_leads(m, &whats[..whats.len().min(1)], lx(TABS_X), cy, KEYCAP_H);
	let next_w = whats.get(1).map_or(0.0, |w| lead_w(m, w));
	let px = tab_px(s, m, chip.x - BOLTS_GAP - next_w - x);
	let mut menu = Vec::with_capacity(s.menu.len());
	for b in &s.menu {
		let t = upper(&b.text);
		let w = run_width(m, FontRole::Condensed, px, &t, TAB_TRACK) + 2.0 * TAB_PAD;
		let rect = Rect::new(x, bar.y, w, bar.h);
		let under = Rect::new(x + TAB_PAD, bar.bottom() - UNDERLINE_UP, w - 2.0 * TAB_PAD, UNDERLINE_H);
		menu.push(MenuBox { rect, bar: under, text: line(&t, x + TAB_PAD, cy) });
		x += w;
	}
	if whats.len() > 1 {
		caps.extend(skin2::place_leads(m, &whats[1..2], x, cy, KEYCAP_H).0);
	}
	let sb = ShellBox {
		label: line(&upper(&sh.label), lx(LABEL_X), ty(LABEL_Y)),
		site_label: line(&upper(&sh.site_label), rx(SITE_RIGHT), ty(SITE_LABEL_Y)),
		site: line(&sh.site, rx(SITE_RIGHT), ty(SITE_Y)),
		bolts: line(&sh.bolts, fig_right, cy),
		chip,
		tab_px: px,
		v2: Some(Head { win, bar, badge: Rect::new(lx(BADGE.x), ty(BADGE.y), BADGE.w, BADGE.h), caps, icon }),
	};
	(menu, sb)
}

/// The 2.0 shell's prims (before the panel): scrim, frame, header bar, badge, label, tab keys, tabs, site, bolts.
pub fn draw(out: &mut Vec<Prim>, s: &PageScreen, l: &PageLayout, sb: &ShellBox, h: &Head) {
	skin2::scrim(out);
	skin2::frame(out, h.win);
	skin2::header(out, h.bar);
	skin2::badge(out, h.badge, BadgeGlyph::Pause);
	skin2::text(out, sb.label.x, sb.label.y, FontRole::SemiBold, LABEL_PX, col::LABEL, Align::Left, 0.0, LABEL_TRACK, &sb.label.text);
	for cap in &h.caps {
		skin2::lead(out, cap, s.glyphs);
	}
	for (b, bx) in s.menu.iter().zip(&l.menu) {
		let colour = if b.selected { col::GOLD } else { col::LABEL };
		skin2::text(out, bx.text.x, bx.text.y, FontRole::Condensed, sb.tab_px, colour, Align::Left, bx.rect.w - 2.0 * TAB_PAD + 2.0, TAB_TRACK, &bx.text.text);
		if b.selected {
			skin2::glow_bar(out, bx.bar, col::GOLD, UNDERLINE_GLOW);
		}
	}
	let (sl, si) = (&sb.site_label, &sb.site);
	skin2::text(out, sl.x, sl.y, FontRole::SemiBold, SITE_LABEL_PX, col::LABEL, Align::Right, 0.0, SITE_LABEL_TRACK, &sl.text);
	skin2::text(out, si.x, si.y, FontRole::Condensed, SITE_PX, col::TEXT, Align::Right, 0.0, 0.0, &si.text);
	skin2::bolt_icon(out, h.icon.x, h.icon.cy(), h.icon.h);
	skin2::text(out, sb.bolts.x, sb.bolts.y, FontRole::Condensed, BOLTS_PX, col::WHITE, Align::Right, 0.0, 0.0, &sb.bolts.text);
}
