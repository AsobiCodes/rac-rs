//! The second-button hint of the Modern title's New Game slot cards: "continue without saving" (retail text 0x5232, drawn by the
//! page as the cards' extra row) shows in the hint bar with its key (Tab; the keyboard works on every disc) and, with a pad, the
//! pad button that runs it (Japan's Cross; on PAL / USA the pad's Circle is the pages' Back, so no pad hint there). The key route
//! and the pad route are in `title_host.rs` (`card_alt`, `pad_back`); a click on the hint presses the same button.
use super::title::{symbol, Built};
use super::title_slots::is_cards;
use crate::frontend::Page;
use crate::retail::mouse_menu::MenuSnap;
use rac_engine::ui::input::Device;
use rac_engine::ui::kit::data::{Hint, HintKind};
use rac_engine::ui::kit::page::Panel;

/// The pad bit of the page's second button (`menu_keys::screen(..).alt`; 0 = none): only on a slot cards page.
pub fn alt_bit(page: Page, snap: Option<&MenuSnap>) -> u16 {
	if !is_cards(page) {
		return 0;
	}
	snap.map_or(0, |m| crate::retail::menu_keys::screen(m).alt)
}

/// Adds the hint (before Back) to a page that lists the "continue without saving" row; `pad_is_back` = the pad button `alt` is the
/// pad's Back on this disc (then the pad shows no hint). No hint under a dialog, on a page without the extra row, or with `alt == 0`.
pub fn add_hint(b: &mut Built, alt: u16, pad_is_back: bool) {
	if alt == 0 || !b.buttons.is_empty() || b.screen.dialog.is_some() || (b.screen.device == Device::Pad && pad_is_back) {
		return;
	}
	let Panel::Cards { extra: Some(row), .. } = &b.screen.panel else { return };
	let hint = Hint { kind: HintKind::Alt(symbol(alt)), text: row.label.clone() };
	let at = b.screen.hints.iter().position(|h| h.kind == HintKind::Back).unwrap_or(b.screen.hints.len());
	b.screen.hints.insert(at, hint);
}
