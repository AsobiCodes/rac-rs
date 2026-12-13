//! [b100 E2a] The Modern 2.0 widgets: each appends prims in design space (1280x720; `window_rect` gives the whole window in
//! design units for the frame). Boxes are `Prim::Chamfer` (top-left and bottom-right corners cut, vertical gradient, inside
//! border, outer glow), pictures are `Prim::Art` pieces of `skin_art`. Widgets that take no `TextMeasure` size their keycaps with
//! an estimate (`EST`); the `*_m` / `hint_boxes` forms measure with the caller's font and give hit rects.
use super::col;
use crate::ui::input::{Device, GlyphSet};
use crate::ui::kit::data::Hint;
use crate::ui::kit::layout::{leads, Lead, LeadWhat, Line};
use crate::ui::kit::page::HintBox;
use crate::ui::kit::scale::Scale;
use crate::ui::kit::text::{run_width, upper, FixedAdvance, TextMeasure};
use crate::ui::prim::{Align, Border, FontRole, Glow, Prim, Rect, Rgba, TextRun};
use crate::ui::skin_art::{self, Art};
use crate::ui::theme::{symbol_colour, DESIGN_H, DESIGN_W};

/// How a box or a hex plate looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
	/// An empty slot (no item).
	Empty,
	/// An item the player has.
	Owned,
	/// The highlighted one (gold).
	Selected,
	/// Inert right now (faded).
	Dim,
}

/// What the badge left of the header shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadgeGlyph {
	Pause,
	None,
}

/// The 1280x720 design rectangle (the window of a 16:9 screen).
pub const DESIGN_RECT: Rect = Rect::new(0.0, 0.0, DESIGN_W, DESIGN_H);
/// The whole design plane (the shell scrim's rectangle, as Modern 1.0's).
pub const PLANE: Rect = Rect::new(-5000.0, -5000.0, 10000.0, 10000.0);
/// Estimated text widths for widgets without a measure (Barlow is about 0.55 em per character).
pub const EST: FixedAdvance = FixedAdvance(0.55);
/// Corner cuts: option rows / menu bars, cards / boxes, buttons.
pub const CUT_ROW: f32 = 7.0;
pub const CUT_CARD: f32 = 9.0;
pub const CUT_BUTTON: f32 = 11.0;
/// Border widths (mockup 1.5 px and 2 px).
pub const LINE: f32 = 1.0;
pub const LINE_SEL: f32 = 1.33;
/// The selection's outer glow (mockup r12).
pub const GLOW_SEL: f32 = 8.0;
/// Keycaps: the header's (mockup 30 px) and the hint footer's (28 px) height; label size as a fraction of the height.
pub const KEYCAP_H: f32 = 20.0;
pub const HINT_CAP_H: f32 = 19.0;
const CAP_LABEL: f32 = 0.53;
const CAP_PAD: f32 = 6.0;
/// The hint footer: text size, gap between entries, glyph disc size.
pub const HINT_PX: f32 = 12.0;
pub const HINT_GAP: f32 = 24.0;
pub const HINT_GLYPH: f32 = 19.0;
/// Section header: size and letter spacing (mockup 17 px, 4 px).
pub const SECTION_PX: f32 = 11.0;
pub const SECTION_TRACK: f32 = 0.235;
/// The left marker of a selected row (mockup 8 x 26 at x - 22).
pub const MARKER_W: f32 = 5.0;
pub const MARKER_H: f32 = 17.0;
pub const MARKER_DX: f32 = 15.0;
/// The skin art's source numbers (`b100\art\SLICES.md`): frame 9-slice border and the notches at 2560x1440, side panel 9-slice.
pub const FRAME_SRC: f32 = 380.0;
pub const NOTCH_W: f32 = 600.0;
pub const NOTCH_H: f32 = 90.0;
pub const PANEL_SRC: f32 = 169.0;
pub const PANEL_BORDER: f32 = 56.0;
pub const PANEL_BORDER_MIN: f32 = 43.0;
/// The cursor ring's size over a plate's (mockup 164 / 136).
pub const RING_SCALE: f32 = 164.0 / 136.0;

/// Appends a text run.
#[allow(clippy::too_many_arguments)]
/// [b101 m1] Inline keycaps in the text take the 2.0 cap (`inline::modern2`): only text drawn by a 2.0 widget does; game prompts,
/// message boxes and Classic / Original screens keep build 99's cap whatever the skin.
pub fn text(out: &mut Vec<Prim>, x: f32, y: f32, role: FontRole, px: f32, colour: Rgba, align: Align, max_w: f32, track: f32, t: &str) {
	out.push(Prim::Text(TextRun { x, y, role, px, colour, align, max_w, track, text: crate::ui::inline::modern2(t) }));
}

/// A chamfered box: `border` = (width, colour), `glow` = (colour, radius).
pub fn chamfer(out: &mut Vec<Prim>, rect: Rect, cut: f32, top: Rgba, bottom: Rgba, border: Option<(f32, Rgba)>, glow: Option<(Rgba, f32)>) {
	if rect.w <= 0.0 || rect.h <= 0.0 {
		return;
	}
	let border = border.map(|(width, colour)| Border { width, colour });
	let glow = glow.map(|(colour, radius)| Glow { colour, radius });
	out.push(Prim::Chamfer { rect, cut, top, bottom, border, glow });
}

/// A flat bar with an outer glow (underlines, bar fills, the pause glyph).
pub fn glow_bar(out: &mut Vec<Prim>, rect: Rect, colour: Rgba, glow: f32) {
	chamfer(out, rect, 0.0, colour, colour, None, (glow > 0.0).then_some((colour.tint(0.6), glow)));
}

/// The whole window in design units (the frame and the header follow the window edges; content keeps its design positions).
pub fn window_rect(sc: &Scale) -> Rect {
	let (x0, y0) = sc.to_design(0.0, 0.0);
	let (x1, y1) = sc.to_design(sc.win_w, sc.win_h);
	Rect::new(x0, y0, x1 - x0, y1 - y0)
}

/// The window of the last drawn UI frame in design units (`ui::gpu` sets it every frame from its `Scale`; `DESIGN_RECT` until
/// the first frame). Pages that build their own prims without a `Scale` (vendors, maps, grids) pass `window()` to `frame` so
/// the frame follows the real window edges on ultrawide / 16:10 windows. One frame late after a resize.
static WINDOW: std::sync::RwLock<Rect> = std::sync::RwLock::new(DESIGN_RECT);

/// Sets the window rect in design units (`window_rect(&scale)`); called by the UI renderer each frame.
pub fn set_window(r: Rect) {
	#[cfg(test)]
	TEST_WINDOW.with(|o| o.set(Some(r)));
	*WINDOW.write().unwrap_or_else(|e| e.into_inner()) = r;
}

#[cfg(test)]
thread_local! {
	/// [b102 F6] `set_window`'s value for the calling thread only (tests): `window()` reads it instead of the shared global.
	static TEST_WINDOW: std::cell::Cell<Option<Rect>> = const { std::cell::Cell::new(None) };
}

thread_local! {
	/// [b101 n3] `scoped_window`'s override for the calling thread.
	static WINDOW_OVERRIDE: std::cell::Cell<Option<Rect>> = const { std::cell::Cell::new(None) };
}

/// The window rect in design units of the last drawn UI frame (see `set_window`); a `scoped_window` override first. [b101 n3] In
/// the engine's own test build the global is never read (`DESIGN_RECT` without an override): the renderer tests write it from
/// other threads, so a test that lays out a page must not see their window.
pub fn window() -> Rect {
	if let Some(r) = WINDOW_OVERRIDE.with(|o| o.get()) {
		return r;
	}
	if cfg!(test) {
		#[cfg(test)]
		if let Some(r) = TEST_WINDOW.with(|o| o.get()) {
			return r;
		}
		return DESIGN_RECT;
	}
	*WINDOW.read().unwrap_or_else(|e| e.into_inner())
}

/// Runs `f` with `window()` = `r` on this thread only (tests; nests, restored also after a panic).
pub fn scoped_window<R>(r: Rect, f: impl FnOnce() -> R) -> R {
	struct Back(Option<Rect>);
	impl Drop for Back {
		fn drop(&mut self) {
			let old = self.0;
			WINDOW_OVERRIDE.with(|o| o.set(old));
		}
	}
	let _back = Back(WINDOW_OVERRIDE.with(|o| o.replace(Some(r))));
	f()
}

/// [JP b21 K] How far a kit page that has NO side panel (a list, a table, the Save slots: content `content_w` wide, hung at the
/// grid's left edge `grid::GRID_AREA.x`) moves toward the window's middle. The 1280 x 720 design sits centred in the window, so on a
/// window wider than 16:9 such a page left a third of the window empty on its right. The shift is the window's extra half width
/// (`window()` is in design units: 1280 wide at 16:9, wider on ultrawide), at most the shift that centres the content on the design
/// middle; 0 at 16:9, 16:10 and 4:3, so those rectangles stay as they were. Pages WITH a side panel (the grids, Help, the Options
/// tabs) fill the design width and are not moved. Draw and hit both read it through the page's layout.
pub fn solo_shift(content_w: f32) -> f32 {
	let extra = ((window().w - DESIGN_W) * 0.5).max(0.0);
	let to_centre = ((DESIGN_W - content_w) * 0.5 - super::grid::GRID_AREA.x).max(0.0);
	extra.min(to_centre)
}

/// `frame(out, window())`: the frame for pages without a `Scale`.
pub fn frame_window(out: &mut Vec<Prim>) {
	frame(out, window());
}

/// The navy interior scrim over the whole plane (draw it first: the frame's centre is clear).
pub fn scrim(out: &mut Vec<Prim>) {
	out.push(Prim::RRect { rect: PLANE, radius: 0.0, fill: col::NAVY_SCRIM, border: None });
}

/// The full-window steel frame (9-slice ring, made at 2560x1440: the corner is `FRAME_SRC * win.h / 1440` design units) and the
/// two notches, unstretched at the top and bottom centre, above the frame. `win` = `window_rect` (or `DESIGN_RECT`).
pub fn frame(out: &mut Vec<Prim>, win: Rect) {
	let k = win.h / 1440.0;
	skin_art::slice9_ring(out, win, Art::Frame, FRAME_SRC, FRAME_SRC * k, col::WHITE);
	let (nw, nh) = (NOTCH_W * k, NOTCH_H * k);
	skin_art::whole(out, Rect::new(win.cx() - nw * 0.5, win.y, nw, nh), Art::FrameNotchTop, col::WHITE);
	// The bottom notch is stored flipped (its window edge on top): drawn with the picture turned upside down.
	skin_art::piece(out, Rect::new(win.cx() - nw * 0.5, win.bottom() - nh, nw, nh), Art::FrameNotchBottom, [0.0, 1.0, 1.0, -1.0], col::WHITE);
}

/// The header bar: left cap, stretched middle, right cap (caps keep their aspect at the bar height).
pub fn header(out: &mut Vec<Prim>, rect: Rect) {
	skin_art::strip3(out, rect, [Art::HeaderL, Art::HeaderM, Art::HeaderR], col::WHITE);
}

/// The hex badge with its glyph.
pub fn badge(out: &mut Vec<Prim>, rect: Rect, glyph: BadgeGlyph) {
	skin_art::whole(out, rect, Art::Badge, col::WHITE);
	if glyph == BadgeGlyph::Pause {
		let (bw, bh, gap) = (rect.w * 0.085, rect.h * 0.3, rect.w * 0.075);
		let y = rect.cy() - bh * 0.5;
		glow_bar(out, Rect::new(rect.cx() - gap * 0.5 - bw, y, bw, bh), col::GOLD, 5.0);
		glow_bar(out, Rect::new(rect.cx() + gap * 0.5, y, bw, bh), col::GOLD, 5.0);
	}
}

/// The 9-slice side panel (corner `PANEL_BORDER`, smaller on a small panel but not under `PANEL_BORDER_MIN` while it fits).
pub fn side_panel(out: &mut Vec<Prim>, rect: Rect) {
	let b = PANEL_BORDER.min(rect.w * 0.5).min(rect.h * 0.5).max(PANEL_BORDER_MIN.min(rect.w * 0.5).min(rect.h * 0.5));
	skin_art::slice9(out, rect, Art::SidePanel, PANEL_SRC, b, col::WHITE);
}

/// A card / slot box (the mockup's weapon cards).
pub fn boxed(out: &mut Vec<Prim>, rect: Rect, look: Look) {
	match look {
		Look::Empty => chamfer(out, rect, CUT_CARD, col::EMPTY_FILL, col::EMPTY_FILL, Some((LINE, col::EMPTY_BORDER)), None),
		Look::Owned => chamfer(out, rect, CUT_CARD, col::CARD_TOP, col::CARD_BOTTOM, Some((LINE, col::CARD_BORDER)), None),
		Look::Selected => chamfer(out, rect, CUT_CARD, col::SEL_TOP, col::SEL_BOTTOM, Some((LINE_SEL, col::GOLD)), Some((col::GOLD.tint(0.55), GLOW_SEL))),
		Look::Dim => {
			let f = |c| col::fade(c, col::DIM_ALPHA);
			chamfer(out, rect, CUT_CARD, f(col::CARD_TOP), f(col::CARD_BOTTOM), Some((LINE, f(col::CARD_BORDER))), None)
		}
	}
}

/// An option row / menu bar: at rest a navy gradient, selected gold with a glow and the left marker; `dim` fades it.
pub fn row_box(out: &mut Vec<Prim>, rect: Rect, cut: f32, selected: bool, dim: bool) {
	if selected {
		chamfer(out, rect, cut, col::SEL_TOP, col::SEL_BOTTOM, Some((LINE_SEL, col::GOLD)), Some((col::GOLD.tint(0.5), GLOW_SEL)));
		marker(out, rect.x - MARKER_DX, rect.cy());
	} else {
		let k = if dim { col::DIM_ALPHA } else { 1.0 };
		chamfer(out, rect, cut, col::fade(col::ROW_TOP, k), col::fade(col::ROW_BOTTOM, k), None, None);
	}
}

/// The gold marker left of a selected row, centred on `cy` with its left edge at `x`.
pub fn marker(out: &mut Vec<Prim>, x: f32, cy: f32) {
	glow_bar(out, Rect::new(x, cy - MARKER_H * 0.5, MARKER_W, MARKER_H), col::GOLD, 6.0);
}

/// The label colours of a row / bar: (label, value).
/// Selected wins over dim, as in `row_box` ([b101 n1]: a selected inert row is a gold box with gold text, not faded text).
pub fn row_colours(selected: bool, dim: bool) -> (Rgba, Rgba) {
	if selected {
		(col::GOLD_LIGHT, col::WHITE)
	} else if dim {
		(col::fade(col::TEXT2, col::DIM_ALPHA + 0.2), col::fade(col::WHITE, col::DIM_ALPHA + 0.2))
	} else {
		(col::TEXT2, col::WHITE)
	}
}

/// A sub-tab pill or a chip: cyan outline at rest, gold gradient when active. Returns the text colour to put on it.
pub fn pill(out: &mut Vec<Prim>, rect: Rect, active: bool, disabled: bool) -> Rgba {
	if active {
		chamfer(out, rect, CUT_ROW, col::GOLD_LIGHT, col::GOLD_DEEP, None, Some((col::GOLD.tint(0.45), 6.0)));
		col::INK
	} else if disabled {
		chamfer(out, rect, CUT_ROW, col::fade(col::PILL_FILL, col::DIM_ALPHA), col::fade(col::PILL_FILL, col::DIM_ALPHA), Some((LINE, col::fade(col::PILL_BORDER, col::DIM_ALPHA))), None);
		col::fade(col::LABEL, col::DIM_ALPHA + 0.2)
	} else {
		chamfer(out, rect, CUT_ROW, col::PILL_FILL, col::PILL_FILL, Some((LINE, col::PILL_BORDER)), None);
		col::LABEL
	}
}

/// A button's box: primary = gold gradient (ink text), secondary = cyan outline on dark blue. Returns the text colour.
pub fn button_bg(out: &mut Vec<Prim>, rect: Rect, primary: bool) -> Rgba {
	let cut = (rect.h * 0.25).min(CUT_BUTTON);
	if primary {
		chamfer(out, rect, cut, col::GOLD_LIGHT, col::GOLD_DEEP, None, Some((col::GOLD.tint(0.45), GLOW_SEL)));
		col::INK
	} else {
		chamfer(out, rect, cut, col::SEC_TOP, col::SEC_BOTTOM, Some((LINE_SEL, col::CYAN)), None);
		col::SEC_TEXT
	}
}

/// A button: its box, the keycap at the left (none for an empty `key`), the word centred in the room right of it.
pub fn button(out: &mut Vec<Prim>, rect: Rect, primary: bool, key: &str, word: &str) {
	let ink = button_bg(out, rect, primary);
	let px = (rect.h * 0.4).min(17.0);
	let mut left = rect.x + 12.0;
	if !key.is_empty() {
		let h = (rect.h * 0.47).min(KEYCAP_H + 2.0);
		let w = cap_w(&EST, key, h);
		cap_rect(out, Rect::new(left, rect.cy() - h * 0.5, w, h), key, primary);
		left += w + 8.0;
	}
	text(out, (left + rect.right() - 12.0) * 0.5, rect.cy(), FontRole::Condensed, px, ink, Align::Center, rect.right() - 12.0 - left, 0.03, &upper(word));
}

/// A section header: the label (upper case, spaced), a cyan line fading out to the right, `right` right-aligned at `x + w`.
pub fn section(out: &mut Vec<Prim>, x: f32, y: f32, w: f32, label: &str, right: &str) {
	section_m(out, &EST, x, y, w, label, right);
}

/// `section` with measured text widths.
#[allow(clippy::too_many_arguments)]
pub fn section_m(out: &mut Vec<Prim>, m: &dyn TextMeasure, x: f32, y: f32, w: f32, label: &str, right: &str) {
	let label = upper(label);
	let mut lx = x;
	if !label.is_empty() {
		text(out, x, y, FontRole::SemiBold, SECTION_PX, col::LABEL, Align::Left, 0.0, SECTION_TRACK, &label);
		lx = x + run_width(m, FontRole::SemiBold, SECTION_PX, &label, SECTION_TRACK) + 10.0;
	}
	let mut rx = x + w;
	if !right.is_empty() {
		text(out, x + w, y, FontRole::Regular, SECTION_PX + 1.0, col::LABEL, Align::Right, 0.0, 0.0, right);
		rx -= run_width(m, FontRole::Regular, SECTION_PX + 1.0, right, 0.0) + 10.0;
	}
	fade_line(out, lx, rx, y);
}

/// A 1-unit cyan line from `x0` to `x1` at `y`, alpha 0.55 fading to 0 (8 steps).
pub fn fade_line(out: &mut Vec<Prim>, x0: f32, x1: f32, y: f32) {
	const STEPS: usize = 8;
	if x1 - x0 < 2.0 {
		return;
	}
	let sw = (x1 - x0) / STEPS as f32;
	for i in 0..STEPS {
		let a = 0.55 * (1.0 - (i as f32 + 0.5) / STEPS as f32);
		out.push(Prim::RRect { rect: Rect::new(x0 + i as f32 * sw, y - 0.5, sw, 1.0), radius: 0.0, fill: col::CYAN.tint(a), border: None });
	}
}

/// A progress bar: the track and a gold or cyan fill with a glow, `frac` 0..1.
pub fn bar(out: &mut Vec<Prim>, rect: Rect, frac: f32, gold: bool) {
	out.push(Prim::RRect { rect, radius: rect.h * 0.5, fill: col::TRACK, border: None });
	let w = rect.w * frac.clamp(0.0, 1.0);
	if w > 0.0 {
		glow_bar(out, Rect::new(rect.x, rect.y, w, rect.h), if gold { col::GOLD } else { col::CYAN }, 4.0);
	}
}

/// Width of a keycap of height `h` for `key`, measured with `m`.
pub fn cap_w(m: &dyn TextMeasure, key: &str, h: f32) -> f32 {
	(run_width(m, FontRole::SemiBold, h * CAP_LABEL, &crate::ui::ja::keep_str(key), 0.0) + 2.0 * CAP_PAD).max(h)
}

/// A keycap filling `rect` (`ink` = the dark-outlined cap on a gold button).
pub fn cap_rect(out: &mut Vec<Prim>, rect: Rect, key: &str, ink: bool) {
	let (fill, border, label) = if ink { (col::INK.tint(0.08), col::CAP_BORDER_INK, col::INK) } else { (col::CAP_FILL, col::CAP_BORDER, col::TEXT) };
	out.push(Prim::RRect { rect, radius: rect.h / 6.0, fill, border: Some(Border { width: LINE, colour: border }) });
	text(out, rect.cx(), rect.cy(), FontRole::SemiBold, rect.h * CAP_LABEL, label, Align::Center, 0.0, 0.0, &crate::ui::ja::keep_str(key)); // a key NAME: never translated (JP2 #3)
}

/// A keycap (`KEYCAP_H` tall) with its left edge at `x`, centred on `cy`; returns the x after it.
pub fn keycap(out: &mut Vec<Prim>, x: f32, cy: f32, key: &str) -> f32 {
	keycap_h(out, &EST, x, cy, KEYCAP_H, key)
}

/// `keycap` of height `h`, measured with `m`.
pub fn keycap_h(out: &mut Vec<Prim>, m: &dyn TextMeasure, x: f32, cy: f32, h: f32, key: &str) -> f32 {
	let w = cap_w(m, key, h);
	cap_rect(out, Rect::new(x, cy - h * 0.5, w, h), key, false);
	x + w
}

/// A lead (keycap or pad disc) in its rect.
pub fn lead(out: &mut Vec<Prim>, l: &Lead, glyphs: GlyphSet) {
	match &l.what {
		LeadWhat::Key(k) => cap_rect(out, l.rect, k, false),
		LeadWhat::Pad(sym) => out.push(Prim::Glyph { rect: l.rect, kind: glyphs.glyph(*sym), colour: symbol_colour(*sym) }),
	}
}

/// Places leads from `x` on `cy` in the 2.0 sizes (keycaps `h` tall, discs `h`); returns them and the x after the last.
pub fn place_leads(m: &dyn TextMeasure, whats: &[LeadWhat], x: f32, cy: f32, h: f32) -> (Vec<Lead>, f32) {
	let mut out = Vec::new();
	let mut x = x;
	for (i, w) in whats.iter().enumerate() {
		if i > 0 {
			x += 4.0;
		}
		let wd = match w {
			LeadWhat::Key(t) => cap_w(m, t, h),
			LeadWhat::Pad(_) => h,
		};
		out.push(Lead { rect: Rect::new(x, cy - h * 0.5, wd, h), what: w.clone() });
		x += wd;
	}
	(out, x)
}

/// The hint footer placed: the entries side by side, the whole row centred on `cx` at `y`. The hit rect of each entry is its leads
/// and text with a small margin (as Modern 1.0's).
pub fn hint_boxes(m: &dyn TextMeasure, hints: &[Hint], device: Device, glyphs: GlyphSet, cx: f32, y: f32) -> Vec<HintBox> {
	let whats: Vec<Vec<LeadWhat>> = hints.iter().map(|h| leads(h.kind, device, glyphs)).collect();
	let widths: Vec<f32> = hints
		.iter()
		.zip(&whats)
		.map(|(h, w)| place_leads(m, w, 0.0, 0.0, HINT_CAP_H).1 + 6.0 + run_width(m, FontRole::Medium, HINT_PX, &h.text, 0.0))
		.collect();
	let total: f32 = widths.iter().sum::<f32>() + HINT_GAP * hints.len().saturating_sub(1) as f32;
	let mut x = cx - total * 0.5;
	let mut out = Vec::new();
	for ((h, w), wd) in hints.iter().zip(&whats).zip(&widths) {
		let (ls, end) = place_leads(m, w, x, y, HINT_CAP_H);
		out.push(HintBox { kind: h.kind, rect: Rect::new(x - 6.0, y - 14.0, wd + 12.0, 28.0), leads: ls, text: Line { text: h.text.clone(), x: end + 6.0, y } });
		x += wd + HINT_GAP;
	}
	out
}

/// Draws placed hints.
pub fn draw_hints(out: &mut Vec<Prim>, boxes: &[HintBox], glyphs: GlyphSet) {
	for h in boxes {
		for l in &h.leads {
			lead(out, l, glyphs);
		}
		text(out, h.text.x, h.text.y, FontRole::Medium, HINT_PX, col::BODY, Align::Left, 0.0, 0.0, &h.text.text);
	}
}

/// The hint footer centred on the design width at `y` (keyboard keys, estimated widths; screens with hit tests use `hint_boxes`).
pub fn hints(out: &mut Vec<Prim>, hints: &[Hint], y: f32) {
	draw_hints(out, &hint_boxes(&EST, hints, Device::Keyboard, GlyphSet::PlayStation, DESIGN_W * 0.5, y), GlyphSet::PlayStation);
}

/// A hex plate of `size` centred on (`cx`, `cy`); `Selected` also draws the cursor ring round it.
pub fn plate(out: &mut Vec<Prim>, cx: f32, cy: f32, size: f32, look: Look) {
	let r = Rect::new(cx - size * 0.5, cy - size * 0.5, size, size);
	match look {
		Look::Empty => skin_art::whole(out, r, Art::PlateEmpty, col::WHITE),
		Look::Owned => skin_art::whole(out, r, Art::PlateOwned, col::WHITE),
		Look::Dim => skin_art::whole(out, r, Art::PlateEmpty, col::WHITE.tint(col::DIM_ALPHA)),
		Look::Selected => {
			skin_art::whole(out, r, Art::PlateSelected, col::WHITE);
			cursor_ring(out, cx, cy, size);
		}
	}
}

/// The cursor ring round a plate of `size` centred on (`cx`, `cy`).
pub fn cursor_ring(out: &mut Vec<Prim>, cx: f32, cy: f32, size: f32) {
	let s = size * RING_SCALE;
	skin_art::whole(out, Rect::new(cx - s * 0.5, cy - s * 0.5, s, s), Art::CursorRing, col::WHITE);
}

/// The equipped dot on a plate (mockup 16 px at (100, 16) of the 136 box: gold with a light ring).
pub fn equipped_dot(out: &mut Vec<Prim>, plate: Rect) {
	let k = plate.w / 136.0;
	let d = 16.0 * k;
	let r = Rect::new(plate.x + 100.0 * k, plate.y + 16.0 * k, d, d);
	out.push(Prim::RRect { rect: r, radius: d * 0.5, fill: col::GOLD, border: Some(Border { width: (1.5 * k).max(1.0), colour: col::GOLD_RING }) });
}

/// The ammo bar on a plate (mockup 56 x 5 at (40, 122) of the 136 box), `frac` 0..1.
pub fn ammo_bar(out: &mut Vec<Prim>, plate: Rect, frac: f32) {
	let k = plate.w / 136.0;
	let r = Rect::new(plate.x + 40.0 * k, plate.y + 122.0 * k, 56.0 * k, (5.0 * k).max(2.0));
	out.push(Prim::RRect { rect: r, radius: 0.0, fill: col::AMMO_BACK, border: None });
	let w = r.w * frac.clamp(0.0, 1.0);
	if w > 0.0 {
		out.push(Prim::RRect { rect: Rect::new(r.x, r.y, w, r.h), radius: 0.0, fill: col::AMMO, border: None });
	}
}

/// The preview box at the top of the side panel (a picture goes over it).
pub fn art_box(out: &mut Vec<Prim>, rect: Rect) {
	chamfer(out, rect, CUT_CARD, col::ART_TOP, col::ART_BOTTOM, Some((LINE, col::PILL_BORDER)), None);
}

/// The bolt (hex-nut) icon, `size` square, left edge `x`, centred on `cy`.
pub fn bolt_icon(out: &mut Vec<Prim>, x: f32, cy: f32, size: f32) {
	skin_art::whole(out, Rect::new(x, cy - size * 0.5, size, size), Art::Bolt, col::WHITE);
}
