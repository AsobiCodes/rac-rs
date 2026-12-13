//! The pause shell of the page screen (v0.5 screens stage C): the approved pause mockup's header. `PageScreen::shell = Some(..)` turns
//! the left menu column into a tab bar across the top (label above it, site name and bolts chip at the right), moves the panel to the
//! mockup's list position (48, 116) and darkens the whole scene evenly instead of the title's left scrim. Plain data in, rectangles out
//! (`tab_boxes`, `shell_box`, called by `page::layout`), prims in `draw`. Nothing here knows a game.
//! [b100 E2a2] Modern 2.0 (`skin::v2()`): `place` gives the 2.0 header (`shell2.rs`, `ShellBox::v2` set) and `draw` branches on
//! `ShellBox::v2`; the packs find the scrim RRect by `scrim()` (Modern 1.0 `SHELL_SCRIM`, 2.0 `SHELL_SCRIM_V2`). Modern 1.0 is
//! unchanged prim for prim.
use super::draw::{rrect, rrect_b, text};
use super::layout::Line;
use super::page::{MenuBox, PageLayout, PageScreen};
use super::text::{run_width, upper, TextMeasure};
use crate::ui::prim::{Align, FontRole, Prim, Rect, Rgba};
use crate::ui::skin::Skin;
use crate::ui::theme::*;

/// The Modern 2.0 pause shell (the file `kit/shell2.rs`).
#[path = "shell2.rs"]
pub mod shell2;

pub const TAB_PX: f32 = 25.0;
pub const TAB_MIN_PX: f32 = 15.0;
pub const TAB_TRACK: f32 = 0.05;
pub const TAB_PAD: f32 = 11.0;
pub const TAB_Y: f32 = 61.0;
pub const TAB_H: f32 = 41.0;
/// The list panel's width and the header's right edge.
pub const SHELL_ROWS_W: f32 = 520.0;
pub const SHELL_RIGHT: f32 = 1232.0;
pub const SHELL_SCRIM: Rgba = Rgba::rgba(5, 8, 15, 0.45);
/// The Modern 2.0 shell's scrim (the navy interior; the first RRect of a 2.0 shell page, over the whole plane).
pub const SHELL_SCRIM_V2: Rgba = super::skin2::col::NAVY_SCRIM;
const LABEL_PX: f32 = 13.0;
const SITE_PX: f32 = 22.0;
const CHIP_H: f32 = 40.0;
const CHIP_PAD: f32 = 14.0;

/// The header texts: the label over the tabs ("PAUSED"), the site name with its small label, and the bolts figure.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Shell {
	pub label: String,
	pub site_label: String,
	pub site: String,
	pub bolts: String,
	/// [b127] No prev / next tab keys beside the tabs: a page whose L1 / R1 do something else (Quick Select turns its ring).
	/// Modern 2.0 only (the 1.0 shell draws no tab keys).
	pub no_tab_keys: bool,
}

/// The header placed.
#[derive(Clone, Debug, PartialEq)]
pub struct ShellBox {
	pub label: Line,
	pub site_label: Line,
	pub site: Line,
	pub bolts: Line,
	pub chip: Rect,
	/// The font size the tabs got (shrunk when the tabs would not fit beside the site block).
	pub tab_px: f32,
	/// Modern 2.0's header (frame, bar, badge, tab keys, bolt icon); `None` = Modern 1.0.
	pub v2: Option<shell2::Head>,
}

/// The shell scrim's fill in the current skin (the packs cut picture holes in the first RRect of this fill). A pack that has the
/// page's `PageLayout` uses `PageLayout::scrim` instead: the skin the page was laid out and drawn in ([b101 m2]).
pub fn scrim() -> Rgba {
	scrim_of(crate::ui::skin::get())
}

/// The shell scrim's fill in `skin`.
pub fn scrim_of(skin: Skin) -> Rgba {
	match skin {
		Skin::V2 => SHELL_SCRIM_V2,
		Skin::V1 => SHELL_SCRIM,
	}
}

/// The tabs and header in the current skin (`place_in` with `skin::get()`).
pub fn place(s: &PageScreen, sh: &Shell, m: &dyn TextMeasure) -> (Vec<MenuBox>, ShellBox) {
	place_in(s, sh, m, crate::ui::skin::get())
}

/// The tabs and header in `skin`: Modern 1.0 = `tab_boxes` + `shell_box` (the window unused), Modern 2.0 = `shell2::layout` in
/// `s.window` (the window in design units) or, when None, [b101 M1] the real window of the last drawn UI frame (`skin2::window`,
/// as the own-prim 2.0 pages' `frame_window`): the frame and header follow 16:10 / 21:9 edges, content keeps its design places,
/// hits share this layout. `tab_boxes` / `shell_box` alone are Modern 1.0's: a 2.0 page calls this.
pub fn place_in(s: &PageScreen, sh: &Shell, m: &dyn TextMeasure, skin: Skin) -> (Vec<MenuBox>, ShellBox) {
	if skin == Skin::V2 {
		return shell2::layout(s, sh, m, s.window.unwrap_or_else(super::skin2::window));
	}
	let (tabs, px) = tab_boxes(s, sh, m);
	(tabs, shell_box(sh, m, px))
}

fn line(text: &str, x: f32, y: f32) -> Line {
	Line { text: text.to_string(), x, y }
}

/// The right-hand block: (chip rect, site block's left edge).
fn right_block(sh: &Shell, m: &dyn TextMeasure) -> (Rect, f32) {
	let chip_w = run_width(m, FontRole::Condensed, SITE_PX, &sh.bolts, 0.0) + 2.0 * CHIP_PAD;
	let chip = Rect::new(SHELL_RIGHT - chip_w, 50.0, chip_w, CHIP_H);
	let site_w = run_width(m, FontRole::Condensed, SITE_PX, &sh.site, 0.0).max(run_width(m, FontRole::SemiBold, LABEL_PX, &upper(&sh.site_label), 0.14));
	(chip, chip.x - 22.0 - site_w)
}

/// Both skins measure the same labels they draw. A full localized bar
/// first spends its outer padding, then its font range. Only oversized
/// runs beyond that budget need the text renderer's width limit.
pub(super) fn fit_tabs(s: &PageScreen, m: &dyn TextMeasure, available: f32, size: f32, min: f32, track: f32, pad: f32) -> (f32, f32, f32) {
	let space = available.max(0.0);
	let width = |px| s.menu.iter().map(|b| run_width(m, FontRole::Condensed, px, &upper(&b.text), track)).sum::<f32>();
	let sides = 2.0 * s.menu.len() as f32;
	let text = width(size);
	if sides == 0.0 || text + sides * pad <= space { return (size, pad, 1.0); }
	let pad = (pad * space / (text + sides * pad)).max(4.0).min(pad);
	let pad = pad.min(((space - text * min / size) / sides).max(4.0)).min(space / sides);
	let room = (space - sides * pad).max(0.0);
	let px = if text > 0.0 { (size * room / text).clamp(min, size) } else { size };
	let measured = width(px);
	let scale = if measured > room { room / measured } else { 1.0 };
	(px, pad, scale)
}

/// The tabs left to right from x 48, at `TAB_PX` or smaller when they would run into the site block; and the size used.
pub fn tab_boxes(s: &PageScreen, sh: &Shell, m: &dyn TextMeasure) -> (Vec<MenuBox>, f32) {
	let avail = right_block(sh, m).1 - 24.0 - 48.0;
	let (px, pad, factor) = fit_tabs(s, m, avail, TAB_PX, TAB_MIN_PX, TAB_TRACK, TAB_PAD);
	let mut x = 48.0;
	let boxes = s
		.menu
		.iter()
		.map(|b| {
			let t = upper(&b.text);
			let w = factor * run_width(m, FontRole::Condensed, px, &t, TAB_TRACK) + 2.0 * pad;
			let rect = Rect::new(x, TAB_Y, w, TAB_H);
			x += w;
			MenuBox { rect, bar: Rect::new(rect.x + pad, rect.bottom() - 3.0, w - 2.0 * pad, 3.0), text: line(&t, rect.x + pad, rect.y + 4.0 + px * 0.6) }
		})
		.collect();
	(boxes, px)
}

pub fn shell_box(sh: &Shell, m: &dyn TextMeasure, tab_px: f32) -> ShellBox {
	let chip = right_block(sh, m).0;
	let right = chip.x - 22.0;
	ShellBox {
		label: line(&upper(&sh.label), 48.0, 40.0),
		site_label: line(&upper(&sh.site_label), right, 58.0),
		site: line(&sh.site, right, 80.0),
		bolts: line(&sh.bolts, chip.x + CHIP_PAD, chip.cy()),
		chip,
		tab_px,
		v2: None,
	}
}

/// The tab bar and header as prims (before the panel).
pub fn draw(out: &mut Vec<Prim>, s: &PageScreen, l: &PageLayout, sb: &ShellBox) {
	if let Some(h) = &sb.v2 {
		return shell2::draw(out, s, l, sb, h);
	}
	rrect(out, Rect::new(-5000.0, -5000.0, 10000.0, 10000.0), 0.0, SHELL_SCRIM);
	text(out, sb.label.x, sb.label.y, FontRole::SemiBold, LABEL_PX, TEXT_MUTED, Align::Left, 0.0, 0.18, &sb.label.text);
	for (b, bx) in s.menu.iter().zip(&l.menu) {
		let colour = if b.selected { WHITE } else { TEXT_MUTED };
		text(out, bx.text.x, bx.text.y, FontRole::Condensed, sb.tab_px, colour, Align::Left, bx.bar.w + 2.0, TAB_TRACK, &bx.text.text);
		if b.selected {
			rrect(out, bx.bar, 2.0, s.accent);
		}
	}
	text(out, sb.site_label.x, sb.site_label.y, FontRole::SemiBold, LABEL_PX, TEXT_MUTED, Align::Right, 0.0, 0.14, &sb.site_label.text);
	text(out, sb.site.x, sb.site.y, FontRole::Condensed, SITE_PX, WHITE, Align::Right, 0.0, 0.0, &sb.site.text);
	rrect_b(out, sb.chip, 10.0, PANEL, 1.0, HAIRLINE);
	text(out, sb.bolts.x, sb.bolts.y, FontRole::Condensed, SITE_PX, WHITE, Align::Left, 0.0, 0.0, &sb.bolts.text);
}
