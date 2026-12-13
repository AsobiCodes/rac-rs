//! The classic menu's dead rows (J4, user 2026-11-13: "if something is obsolete in a particular situation like that it should be
//! greyed out"). The same three rules as the modern menu (`modern_menu/dead.rs`, ONE table): Render scale while an upscaler runs,
//! Fur style while Fur is Off, Lock-on strength while Strafe aiming is Off. A dead row keeps its value and ignores every step
//! (pad, keyboard, mouse click, wheel):
//! - Fur style: its row byte is put back (`pcext::sync`), Cross / Left / Right of the retail item change nothing;
//! - Render scale (`pcdisp::field`) and Lock-on strength (`lockstr_field`) skip the step.
//!
//! Look. The title's Graphics page is drawn by the host (frontend.rs `items`): a dead row there takes retail's own "not selectable"
//! text colours (0x80303030, 0x80006060 while the cursor rests on it). The pause page's rows are drawn by retail's item, which has
//! one colour per page: there a dead row's value reads "( 100 )" / "(Soft)" instead of "< 100 >" / "Soft" (`dim`): no arrows.
use super::*;

/// The title Options list's Language row (PAL text id; `frontend.rs` LANGUAGE).
pub const ID_LANGUAGE: u32 = 0x4f2b;

/// Is the row whose label or value text id is `id` dead right now? (False for every other id.)
pub fn row_dead(id: u32) -> bool {
	use crate::modern_menu::dead::classic;
	use crate::retail::pcdisp;
	match id {
		pcdisp::ID_RSCALE | pcdisp::ID_VRS => classic("rscale"),
		furopt::ID_FURSTYLE | furopt::ID_SOFT | furopt::ID_FLUFFY => classic("furstyle"),
		lockstr::ID_LOCKSTR | lockstr::ID_LPCT => classic("lockon_strength"),
		// Japan: one language on the disc (text bank slot 0), so the title Options list's Language row does nothing.
		ID_LANGUAGE => crate::retail::disc::jp(),
		_ => false,
	}
}

/// Is `id` the VALUE text of a dead row (the label stays as it is)?
pub fn value_dead(id: u32) -> bool {
	matches!(id, crate::retail::pcdisp::ID_VRS | furopt::ID_SOFT | furopt::ID_FLUFFY | lockstr::ID_LPCT) && row_dead(id)
}

/// A dead row's value text without the stepper arrows: "< 100 >" -> "( 100 )", "Soft" -> "(Soft)".
pub fn dim(s: &[u8]) -> Vec<u8> {
	match s.strip_prefix(b"< ").and_then(|t| t.strip_suffix(b" >")) {
		Some(inner) => [b"( ".as_slice(), inner, b" )"].concat(),
		None => [b"(".as_slice(), s, b")"].concat(),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn dim_swaps_the_arrows_for_brackets() {
		assert_eq!(dim(b"< 100 - 1920x1080 >"), b"( 100 - 1920x1080 )");
		assert_eq!(dim(b"< 50 >"), b"( 50 )");
		assert_eq!(dim(b"Soft"), b"(Soft)");
		// "< >": the prefix and suffix overlap, no underflow (b106 review RVX2-B4).
		assert_eq!(dim(b"< >"), b"(< >)");
	}

	#[test]
	fn other_ids_are_never_dead() {
		assert!(!row_dead(furopt::ID_FUR) && !row_dead(0) && !row_dead(crate::retail::pcdisp::ID_FPS));
	}
}
