//! [b100 E2a] Modern 2.0 (the AM2016-style skin of build 100): the widgets every 2.0 screen draws with (`widgets.rs`: full-window
//! frame, header bar, badge, side panel, chamfered boxes, buttons, section lines, bars, keycaps, hint footer, hex plates), the
//! weapon grid geometry (`grid.rs`: honeycomb or cards), the 2.0 pause shell (`shell2.rs`) and the 2.0 `PageScreen`
//! (`page2.rs` layout, `page2_draw.rs` prims). The kit screens branch once on `skin::v2()`; the packs' own-prim pages call these
//! widgets directly. Numbers: the build 100 mockup in the 1280x720 design space (mockup px x 2/3, `B100_PLAN.md` "Geometry").
//! Nothing here knows a game.
// The 2.0 pause shell is `kit/shell2.rs` (declared in `kit/shell.rs`); page2 / page2_draw come from E2a3.
pub mod grid;
#[cfg(test)]
mod tests;
mod widgets;

pub use widgets::*;

/// The Modern 2.0 colours of the mockup, written as bytes (a six-digit hex literal can look like a RAM address to the boundary
/// test). Straight alpha.
pub mod col {
	use crate::ui::prim::Rgba;

	/// The navy interior scrim under the frame (the pause shell's whole-plane RRect; packs cut holes in it).
	pub const NAVY_SCRIM: Rgba = Rgba::rgba(3, 24, 44, 0.65);
	/// The title's left scrim colour (alpha by `page_draw::scrim_alpha`).
	pub const NAVY: Rgba = Rgba::rgba(3, 24, 44, 1.0);
	pub const GOLD: Rgba = Rgba::rgba(255, 200, 69, 1.0);
	pub const GOLD_LIGHT: Rgba = Rgba::rgba(255, 215, 104, 1.0);
	pub const GOLD_DEEP: Rgba = Rgba::rgba(242, 169, 31, 1.0);
	pub const GOLD_DIM: Rgba = Rgba::rgba(226, 169, 59, 1.0);
	pub const GOLD_RING: Rgba = Rgba::rgba(255, 243, 207, 1.0);
	pub const CYAN: Rgba = Rgba::rgba(48, 210, 255, 1.0);
	pub const LABEL: Rgba = Rgba::rgba(159, 182, 204, 1.0);
	pub const BODY: Rgba = Rgba::rgba(201, 215, 230, 1.0);
	pub const TEXT: Rgba = Rgba::rgba(232, 242, 255, 1.0);
	pub const TEXT2: Rgba = Rgba::rgba(219, 232, 245, 1.0);
	pub const WHITE: Rgba = Rgba::rgba(255, 255, 255, 1.0);
	/// Text on a gold box.
	pub const INK: Rgba = Rgba::rgba(27, 18, 4, 1.0);
	/// The selection fill (top -> bottom) of rows, cards and menu bars.
	pub const SEL_TOP: Rgba = Rgba::rgba(122, 86, 16, 0.96);
	pub const SEL_BOTTOM: Rgba = Rgba::rgba(44, 30, 6, 0.92);
	/// An option row / menu bar at rest.
	pub const ROW_TOP: Rgba = Rgba::rgba(14, 48, 74, 0.78);
	pub const ROW_BOTTOM: Rgba = Rgba::rgba(6, 22, 38, 0.35);
	/// A card at rest.
	pub const CARD_TOP: Rgba = Rgba::rgba(14, 48, 74, 0.92);
	pub const CARD_BOTTOM: Rgba = Rgba::rgba(6, 22, 38, 0.92);
	pub const CARD_BORDER: Rgba = Rgba::rgba(48, 210, 255, 0.42);
	/// An empty card / slot.
	pub const EMPTY_FILL: Rgba = Rgba::rgba(6, 20, 34, 0.55);
	pub const EMPTY_BORDER: Rgba = Rgba::rgba(120, 150, 180, 0.16);
	/// Sub-tab pills and chips at rest.
	pub const PILL_FILL: Rgba = Rgba::rgba(6, 22, 38, 0.85);
	pub const PILL_BORDER: Rgba = Rgba::rgba(48, 210, 255, 0.32);
	/// Keycaps.
	pub const CAP_FILL: Rgba = Rgba::rgba(6, 20, 34, 0.7);
	pub const CAP_BORDER: Rgba = Rgba::rgba(200, 220, 240, 0.55);
	/// A keycap on a gold button.
	pub const CAP_BORDER_INK: Rgba = Rgba::rgba(27, 18, 4, 0.6);
	/// Bar tracks and the off GPU-cost pips.
	pub const TRACK: Rgba = Rgba::rgba(120, 160, 200, 0.2);
	pub const PIP_OFF: Rgba = Rgba::rgba(120, 160, 200, 0.22);
	/// The secondary (cyan) button.
	pub const SEC_TOP: Rgba = Rgba::rgba(13, 53, 80, 1.0);
	pub const SEC_BOTTOM: Rgba = Rgba::rgba(8, 34, 54, 1.0);
	pub const SEC_TEXT: Rgba = Rgba::rgba(191, 240, 255, 1.0);
	/// The ammo bar under a hex plate and its back.
	pub const AMMO: Rgba = Rgba::rgba(255, 90, 60, 1.0);
	pub const AMMO_BACK: Rgba = Rgba::rgba(0, 0, 0, 0.7);
	/// The art box of the side panel.
	pub const ART_TOP: Rgba = Rgba::rgba(4, 18, 32, 0.85);
	pub const ART_BOTTOM: Rgba = Rgba::rgba(10, 40, 64, 0.55);
	/// The whole-screen dim behind a dialog.
	pub const DIALOG_SCRIM: Rgba = Rgba::rgba(3, 12, 22, 0.6);
	/// Opacity of a dim (inert) row or box.
	pub const DIM_ALPHA: f32 = 0.42;

	/// `c` with its alpha scaled by `k` (a dim row: `k` = `DIM_ALPHA`).
	pub fn fade(c: Rgba, k: f32) -> Rgba {
		c.tint(c.a as f32 / 255.0 * k)
	}
}
