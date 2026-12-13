//! [b101] The lead of a Modern 2.0 button on R&C1's pages (Equip on the grid / Help / Quick Select pages): the Enter keycap on the
//! keyboard and the player's pad glyph (Cross) on a pad, as 1.0's `pause_grid::draw_button` does. `skin2::button` alone draws a
//! keycap or nothing; a pad got no lead at all. One helper, so every 2.0 button agrees with 1.0.
use rac_engine::ui::input::{Device, GlyphSet};
use rac_engine::ui::keycaps::{self, Cap};
use rac_engine::ui::kit::skin2::{self, KEYCAP_H};
use rac_engine::ui::kit::text::upper;
use rac_engine::ui::prim::{Align, FontRole, Prim, Rect, Symbol};
use rac_engine::ui::theme::symbol_colour;

/// The keycap word of `sym` on the keyboard (Cross = the menu's confirm key, Triangle = back).
pub fn key_of(sym: Symbol) -> &'static str {
	match sym {
		Symbol::Cross => keycaps::name(Cap::Enter),
		Symbol::Triangle => keycaps::name(Cap::Esc),
		Symbol::Circle => "G",
		Symbol::Square => "F",
	}
}

/// A 2.0 button of `rect`: its box, then the lead of `sym` (keycap on the keyboard / mouse, pad glyph on a pad) and the word.
pub fn button(out: &mut Vec<Prim>, rect: Rect, primary: bool, device: Device, glyphs: GlyphSet, sym: Symbol, word: &str) {
	if device == Device::Keyboard {
		skin2::button(out, rect, primary, key_of(sym), word);
		return;
	}
	let ink = skin2::button_bg(out, rect, primary);
	let px = (rect.h * 0.4).min(17.0);
	let h = (rect.h * 0.55).min(KEYCAP_H + 4.0);
	let g = Rect::new(rect.x + 12.0, rect.cy() - h * 0.5, h, h);
	out.push(Prim::Glyph { rect: g, kind: glyphs.glyph(rac_engine::ui::input::confirm_shown(sym)), colour: symbol_colour(rac_engine::ui::input::confirm_shown(sym)) });
	let left = g.right() + 8.0;
	skin2::text(out, (left + rect.right() - 12.0) * 0.5, rect.cy(), FontRole::Condensed, px, ink, Align::Center, rect.right() - 12.0 - left, 0.03, &upper(word));
}

#[cfg(test)]
mod tests {
	use super::*;

	fn has_glyph(v: &[Prim]) -> bool {
		v.iter().any(|p| matches!(p, Prim::Glyph { .. }))
	}

	#[test]
	fn keyboard_gets_the_confirm_cap_and_a_pad_gets_the_glyph() {
		let r = Rect::new(780.0, 584.0, 190.0, 36.0);
		let (mut k, mut p) = (Vec::new(), Vec::new());
		button(&mut k, r, true, Device::Keyboard, GlyphSet::PlayStation, Symbol::Cross, "Equip");
		button(&mut p, r, true, Device::Pad, GlyphSet::PlayStation, Symbol::Cross, "Equip");
		assert!(!has_glyph(&k) && has_glyph(&p));
		let mut plain = Vec::new();
		skin2::button(&mut plain, r, true, keycaps::name(Cap::Enter), "Equip");
		assert_eq!(k, plain, "the keyboard path is skin2::button with the Enter cap");
	}
}
