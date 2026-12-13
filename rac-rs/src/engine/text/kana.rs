//! [JP] One-byte kana text of the PS2 kana font sheet -> Unicode, for PC-drawn pages that show a disc's own strings.
//!
//! The encoding (facts: `scratch_jp/jt/NOTES_FONT.md`): ONE BYTE = ONE GLYPH, no lead bytes.
//! - 0x20..0x7e: ASCII.
//! - 0x80..0xb7: the hiragana in Unicode order WITHOUT the voiced forms (ぁ あ ... を ん); 0xb8..0xbf: 、 。 ・ 「 」 ゛ ゜ ー;
//!   0xc0..0xf7: the katakana the same way (ァ ア ... ヲ ン). (Sheet cell = byte - 0x70.)
//! - 0xbd ゛ / 0xbe ゜ are separate glyphs drawn after their base: here they join the previous kana into its voiced form (か + ゛ = が,
//!   は + ゜ = ぱ, う + ゛ = ゔ, ウ + ゛ = ヴ, ワ + ゛ = ヷ ...); a mark with no base it can join stays the spacing mark (゛ U+309B / ゜ U+309C).
//! - 0x10..0x19: pad button pictures (Cross, Circle, Triangle, Square, L1, R1, L2, R2, two more): turned into the UI's inline chips
//!   (`ui::inline`) by a chip function the caller gives (`decode_with`), or the default one (`decode`, `chip`).
//! - 0x0a: line break. 0x00: end of the string.
//! - Dropped: 0x0c / 0x08 (highlight colour on / off), 0x01, 0x1b, every other code under 0x20, 0x7f, and 0xf8..0xff (empty cells;
//!   0xfc stands where a count belongs, "{fc}こ ひつよう", so it is probably a number placeholder the game fills [I]: a caller that
//!   knows the value substitutes the bytes before decoding).
//! The table is data (`Table`, pub fields): `Table::sheet()` is the sheet order both known discs use; a pack may change a row.
//! Nothing here runs for text that is not decoded through it: Latin strings never pass this module.
use crate::ui::inline;
use crate::ui::prim::Symbol;
use crate::ui::GlyphSet;
use std::sync::OnceLock;

/// Hiragana in sheet order (Unicode order without the voiced forms): bytes 0x80..0xb7.
const HIRA: &str = "ぁあぃいぅうぇえぉおかきくけこさしすせそたちっつてとなにぬねのはひふへほまみむめもゃやゅゆょよらりるれろゎわをん";
/// Punctuation and the two voicing marks: bytes 0xb8..0xbf.
const PUNCT: &str = "、。・「」゛゜ー";
/// Katakana in sheet order: bytes 0xc0..0xf7.
const KATA: &str = "ァアィイゥウェエォオカキクケコサシスセソタチッツテトナニヌネノハヒフヘホマミムメモャヤュユョヨラリルレロヮワヲン";

/// First byte of the kana range and its length (0x80..=0xf7).
pub const HIGH_LO: u8 = 0x80;
pub const HIGH_LEN: usize = 0x78;
/// First button byte and the number of button codes (0x10..=0x19).
pub const BUTTON_LO: u8 = 0x10;
pub const BUTTON_LEN: usize = 10;

/// A pad button picture of the sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
	Cross,
	Circle,
	Triangle,
	Square,
	L1,
	R1,
	L2,
	R2,
	/// A picture with no pad button (0x18 / 0x19: magnifier / stick pictures [?]); the byte.
	Other(u8),
}

/// The byte -> character table of one disc's kana sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
	/// Bytes `HIGH_LO..HIGH_LO + HIGH_LEN`; '\0' = an empty cell (dropped).
	pub high: [char; HIGH_LEN],
	/// The voicing marks (joined into the previous kana).
	pub dakuten: u8,
	pub handakuten: u8,
	/// Bytes `BUTTON_LO..BUTTON_LO + BUTTON_LEN`.
	pub buttons: [Button; BUTTON_LEN],
	/// The line-break byte (None = none).
	pub newline: Option<u8>,
}

impl Table {
	/// The sheet order both known kana discs use (hiragana, punctuation, katakana; buttons as the sheet's row 0).
	pub fn sheet() -> &'static Table {
		static T: OnceLock<Table> = OnceLock::new();
		T.get_or_init(|| {
			let mut high = ['\0'; HIGH_LEN];
			for (i, c) in HIRA.chars().chain(PUNCT.chars()).chain(KATA.chars()).enumerate() {
				high[i] = c;
			}
			use Button::*;
			Table {
				high,
				dakuten: 0xbd,
				handakuten: 0xbe,
				buttons: [Cross, Circle, Triangle, Square, L1, R1, L2, R2, Other(0x18), Other(0x19)],
				newline: Some(0x0a),
			}
		})
	}

	/// The character of a kana-range byte (None = not in the range or an empty cell).
	pub fn high(&self, b: u8) -> Option<char> {
		let i = b.checked_sub(HIGH_LO)? as usize;
		self.high.get(i).copied().filter(|&c| c != '\0')
	}

	/// The button of a button byte.
	pub fn button(&self, b: u8) -> Option<Button> {
		let i = b.checked_sub(BUTTON_LO)? as usize;
		self.buttons.get(i).copied()
	}
}

/// `base` with the voiced mark (゛), or None when it has no voiced form.
pub fn voiced(base: char) -> Option<char> {
	const PLUS1: &str = "かきくけこさしすせそたちつてとはひふへほカキクケコサシスセソタチツテトハヒフヘホ";
	if PLUS1.contains(base) {
		return char::from_u32(base as u32 + 1);
	}
	match base {
		'う' => Some('ゔ'),
		'ウ' => Some('ヴ'),
		'ゝ' => Some('ゞ'),
		'ヽ' => Some('ヾ'),
		'ワ' => Some('ヷ'),
		'ヰ' => Some('ヸ'),
		'ヱ' => Some('ヹ'),
		'ヲ' => Some('ヺ'),
		_ => None,
	}
}

/// `base` with the semi-voiced mark (゜), or None when it has none.
pub fn semi_voiced(base: char) -> Option<char> {
	const PLUS2: &str = "はひふへほハヒフヘホ";
	if PLUS2.contains(base) { char::from_u32(base as u32 + 2) } else { None }
}

/// The default chip of a button in a glyph set: the pad disc for the face buttons, a keycap with the set's name for the shoulders
/// (`GlyphSet::shoulders` / `triggers`), nothing for a picture with no pad button.
pub fn chip(b: Button, set: GlyphSet) -> String {
	let (l1, r1) = set.shoulders();
	let (l2, r2) = set.triggers();
	match b {
		Button::Cross => inline::pad(Symbol::Cross, set),
		Button::Circle => inline::pad(Symbol::Circle, set),
		Button::Triangle => inline::pad(Symbol::Triangle, set),
		Button::Square => inline::pad(Symbol::Square, set),
		Button::L1 => inline::key(l1),
		Button::R1 => inline::key(r1),
		Button::L2 => inline::key(l2),
		Button::R2 => inline::key(r2),
		Button::Other(_) => String::new(),
	}
}

/// `bytes` (up to a 0 byte) as Unicode, buttons as the default chips of `set`.
pub fn decode(bytes: &[u8], t: &Table, set: GlyphSet) -> String {
	decode_with(bytes, t, &mut |b| chip(b, set))
}

/// `bytes` (up to a 0 byte) as Unicode, each button as `chip(button)` (a pack's own chips, e.g. the player's rebound keys).
pub fn decode_with(bytes: &[u8], t: &Table, chip: &mut dyn FnMut(Button) -> String) -> String {
	let mut out = String::with_capacity(bytes.len() * 3);
	// The last char pushed was a kana a voicing mark may join (no chip, space or mark in between).
	let mut joinable = false;
	for &b in bytes {
		if b == 0 {
			break;
		}
		if b == t.dakuten || b == t.handakuten {
			let join = if b == t.dakuten { voiced } else { semi_voiced };
			let last = if joinable { out.chars().last() } else { None };
			if let Some(v) = last.and_then(join) {
				out.pop();
				out.push(v);
			} else {
				out.push(if b == t.dakuten { '\u{309b}' } else { '\u{309c}' });
			}
			joinable = false;
			continue;
		}
		joinable = false;
		if Some(b) == t.newline {
			out.push('\n');
		} else if (0x20..0x7f).contains(&b) {
			out.push(b as char);
		} else if let Some(c) = t.high(b) {
			out.push(c);
			joinable = true;
		} else if let Some(btn) = t.button(b) {
			out.push_str(&chip(btn));
		}
		// Anything else (colour codes, unknown controls, empty cells) is dropped.
	}
	out
}

/// The characters any decode through `t` can produce besides ASCII and chips (the kana, the punctuation, the voiced forms and the
/// spacing marks): what the UI's fallback face must cover.
pub fn charset(t: &Table) -> Vec<char> {
	let mut v: Vec<char> = t.high.iter().copied().filter(|&c| c != '\0').collect();
	let more: Vec<char> = v.iter().filter_map(|&c| voiced(c)).chain(v.iter().filter_map(|&c| semi_voiced(c))).collect();
	v.extend(more);
	v.extend(['\u{309b}', '\u{309c}']);
	v.sort_unstable();
	v.dedup();
	v
}

#[cfg(test)]
#[path = "kana_tests.rs"]
mod tests;
