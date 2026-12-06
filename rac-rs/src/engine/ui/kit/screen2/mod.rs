//! [b100] Modern 2.0 of the options `Screen` (the PC Options pages of both games), as on the mockup's Options board
//! (`b100\mock\project`, design units = mockup px x 2/3): the page replaces the pause shell, so it draws its own full-window frame,
//! navy scrim, header bar and badge; the tabs are chamfer pills, the rows chamfer boxes 31 high at a pitch of 33 (the focused one
//! gold), the detail the 9-slice side panel, the hints a centred footer. `layout` returns the same `Layout` Modern 1.0 does (with
//! 2.0 rectangles), so `hit`, the host's scroll and the mouse work unchanged; `prims` draws it. Modern 1.0 never comes here
//! (`layout::build` and `draw::prims` branch once on `skin::v2()`).
pub mod detail;
mod lay;
mod paint;
mod paint_detail;
#[cfg(test)]
mod tests;
mod w;

use crate::ui::kit::data::Screen;
use crate::ui::kit::layout::{Layout, Line};
use crate::ui::kit::scale::Scale;
use crate::ui::kit::skin2;
use crate::ui::kit::text::TextMeasure;
use crate::ui::prim::{Prim, Rect};
use crate::ui::theme::{DESIGN_H, DESIGN_W};

/// The list's rows (x, width) and the box the list sits in (from the sub-tabs' bottom to the side panel's bottom).
pub const LIST: Rect = Rect::new(107.0, 211.0, 611.0, 429.0);
/// The clip of the list: wider than the rows by the focused row's left marker and glow, down to the side panel's bottom.
pub const VIEW: Rect = Rect::new(85.0, 205.0, 655.0, 435.0);
/// The detail = the 9-slice side panel.
pub const PANEL: Rect = Rect::new(760.0, 187.0, 433.0, 453.0);
pub const ROW_H: f32 = 31.0;
pub const ROW_STEP: f32 = 33.0;
pub const SECTION_H: f32 = 30.0;
pub const BANNER_H: f32 = 42.0;
/// The first item's top (scroll 0) and the room under the last.
pub const CONTENT_Y: f32 = 211.0;
pub const CONTENT_PAD: f32 = 8.0;
/// Sub-tab pills and the tab keycaps beside them.
pub const PILL_Y: f32 = 171.0;
pub const PILL_H: f32 = 27.0;
/// The pills end before the side panel (they share its top rows).
pub const PILL_RIGHT: f32 = 750.0;
/// Header bar (follows the window's left / right edge by `HEAD_INSET`), badge, the caption above it.
pub const HEAD_Y: f32 = 100.0;
pub const HEAD_H: f32 = 56.0;
pub const HEAD_INSET: f32 = 80.0;
pub const BADGE: Rect = Rect::new(47.0, 88.0, 80.0, 80.0);
/// Hint footer: vertical centre.
pub const HINT_CY: f32 = 656.0;

// Font sizes (design units) and letter spacing (em).
pub const CAPTION_PX: f32 = 12.0;
pub const CAPTION_TRACK: f32 = 0.28;
pub const WORD_PX: f32 = 20.0;
pub const WORD_TRACK: f32 = 0.067;
pub const PILL_PX: f32 = 15.0;
pub const PILL_TRACK: f32 = 0.04;
pub const SECTION_PX: f32 = 11.0;
pub const SECTION_TRACK: f32 = 0.235;
pub const LABEL_PX: f32 = 15.0;
pub const VALUE_PX: f32 = 15.0;
pub const CHIP_PX: f32 = 12.0;
pub const TAG_PX: f32 = 10.0;
pub const TAG_TRACK: f32 = 0.1;
pub const STATUS_PX: f32 = 12.0;
pub const HINT_PX: f32 = 12.0;

/// What only Modern 2.0 draws: kept in `Layout::extra` (empty in Modern 1.0).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extra {
	/// The small caption above the header bar ("PAUSED"), at its design position (the drawer moves it with the window's left edge).
	pub caption: Option<Line>,
	/// The header bar's word ("OPTIONS"), gold with its underline (`word_bar`).
	pub word: Option<Line>,
	pub word_bar: Rect,
	/// Reason tags of greyed rows: (index in `items`, box, text), shifted by the scroll as the rows are.
	pub tags: Vec<(usize, Rect, String)>,
	/// The detail panel's value chips: (box, text, current).
	pub chips: Vec<(Rect, String, bool)>,
}

/// The 2.0 layout of a screen (same struct as Modern 1.0, 2.0 rectangles).
pub fn layout(s: &Screen, m: &dyn TextMeasure) -> Layout {
	lay::build(s, m)
}

/// The 2.0 draw list. `window` = the window in design units (None = the 1280 x 720 design rect), `front` = from the title screen
/// (the badge shows no pause glyph).
pub fn prims(s: &Screen, l: &Layout, window: Option<Rect>, front: bool) -> Vec<Prim> {
	let win = window.unwrap_or(Rect::new(0.0, 0.0, DESIGN_W, DESIGN_H));
	paint::prims(s, l, win, front)
}

/// Layout and draw list in one call, for the host (it knows the window and whether the page was opened from the title screen).
pub fn frame(s: &Screen, front: bool, scale: &Scale, m: &dyn TextMeasure) -> (Layout, Vec<Prim>) {
	let l = layout(s, m);
	let p = prims(s, &l, Some(skin2::window_rect(scale)), front);
	(l, p)
}
