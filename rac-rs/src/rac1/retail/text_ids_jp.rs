//! R&C1 Japan (SCPS-15037) text ids against PAL's (scratch_jp/jt/NOTES_FONT.md "R&C1 JP control codes and text ids").
//! [C] The JP text table inserts and drops strings, so its ids are not PAL's. The whole map is four constant offsets:
//! - PAL ..0x4f27 = JP same id (JP 0x4f28 "[CIRCLE]/[CROSS] えらぶ" is new);
//! - PAL 0x4f28..0x5135 = JP +1;
//! - PAL 0x5136..0x5232 = JP +0x56 (JP 0x5137..0x518b = the Japanese credits, new); PAL 0x51a6..0x5211 (the Goodies
//!   newspaper headlines and estate texts) have no JP twin;
//! - PAL 0x5233..0x53fc = JP +0x57 (JP 0x5289, a memory card text, is new).
//! Proof: 649 of 652 PAL / JP id pairs read from the same instruction word of 1:1 matched functions (jt\textid_lits_rc1.tsv)
//! agree; the 3 others are not twins by content (0x4fff, 0x5353: the literal is no text id there; 0x524e " Yes": JP code
//! shows another button); every offset step and every id the pack hard-codes was read side by side (J1T2, 2026-12-07).
//! The pack keeps its text bank in PAL id space: `frontend::Text::parse` stores each JP string under `to_pal(jp)`, retail
//! RAM ids come in through `to_pal`, ids the PC writes into retail RAM go out through `to_jp`.

/// First id a JP-only string gets in the PAL id space (`JP_ONLY + (jp - 0x4f00)`: 0x6028..=0x6389; PC ids are 0x7f00..).
pub const JP_ONLY: u32 = 0x6000;
/// Last PAL text id (all_text slot 0) / last JP text id.
pub const PAL_LAST: u32 = 0x53fc;
pub const JP_LAST: u32 = 0x5453;

/// The JP twin of a PAL text id; None = no JP twin (the Goodies headlines). Ids above the text table (PC ids) are unchanged.
pub fn to_jp(pal: u32) -> Option<u32> {
	Some(match pal {
		0..=0x4f27 => pal,
		0x4f28..=0x5135 => pal + 1,
		0x5136..=0x51a5 => pal + 0x56,
		0x51a6..=0x5211 => return None,
		0x5212..=0x5232 => pal + 0x56,
		0x5233..=PAL_LAST => pal + 0x57,
		_ => pal,
	})
}

/// The PAL id of a JP text id; a JP-only string gets `JP_ONLY + (jp - 0x4f00)`. Ids above the text table are unchanged.
pub fn to_pal(jp: u32) -> u32 {
	match jp {
		0..=0x4f27 => jp,
		0x4f28 => JP_ONLY + (jp - 0x4f00),
		0x4f29..=0x5136 => jp - 1,
		0x5137..=0x518b => JP_ONLY + (jp - 0x4f00),
		0x518c..=0x51fb => jp - 0x56,
		0x51fc..=0x5267 => JP_ONLY + (jp - 0x4f00),
		0x5268..=0x5288 => jp - 0x56,
		0x5289 => JP_ONLY + (jp - 0x4f00),
		0x528a..=JP_LAST => jp - 0x57,
		_ => jp,
	}
}

#[cfg(test)]
#[path = "text_ids_jp_tests.rs"]
mod tests;
