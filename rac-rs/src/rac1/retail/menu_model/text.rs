//! Retail menu text as the modern screens need it: the game's font byte table decoded (accents, button glyphs, line breaks,
//! highlight marks), per language, with no drawing. `frontend::Text` keeps every byte of a string as one char (U+0000..U+00FF),
//! so everything here works on those strings; the UI formats `%d` itself.
//!
//! Byte table [C: all five languages of all_text.bin; the (I) entries are the pattern of their vowel block]: 0x20..0x7e as ASCII,
//! 0x01 newline, 0x0c highlight on, 0x08 highlight off, 0x10..0x19 the button glyphs (Cross, Circle, Triangle, Square, L1, R1, L2,
//! R2, right stick, left stick), 0x80..0xb0 the accents (vowel blocks of eight: upper acute / grave / circumflex / umlaut, then the
//! same lower case; then N and C with tilde / cedilla, sharp s, em dash, inverted ! and ?, oe).
use crate::frontend::Text;
use rac_engine::ui::prim::Symbol;

/// A pad button a text names with a glyph byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Btn {
	Cross,
	Circle,
	Triangle,
	Square,
	L1,
	R1,
	L2,
	R2,
	StickR,
	StickL,
}

/// The glyph byte of Cross; the other buttons follow in `Btn` order.
const GLYPH_FIRST: u8 = 0x10;
const BTNS: [Btn; 10] = [Btn::Cross, Btn::Circle, Btn::Triangle, Btn::Square, Btn::L1, Btn::R1, Btn::L2, Btn::R2, Btn::StickR, Btn::StickL];

impl Btn {
	/// The button a glyph byte (0x10..=0x19) shows.
	pub fn from_glyph(b: u8) -> Option<Btn> {
		BTNS.get(b.checked_sub(GLYPH_FIRST)? as usize).copied()
	}

	/// The button of a pad word with exactly this one bit set (menu_keys / mouse_menu bits; sticks have none).
	pub fn from_pad(bits: u16) -> Option<Btn> {
		BTNS.iter().copied().find(|b| b.pad_bit() != 0 && b.pad_bit() == bits)
	}

	/// The PS2 pad bit (0 for the two sticks).
	pub fn pad_bit(self) -> u16 {
		match self {
			Btn::Cross => 0x40,
			Btn::Circle => 0x20,
			Btn::Triangle => 0x10,
			Btn::Square => 0x80,
			Btn::L1 => 4,
			Btn::R1 => 8,
			Btn::L2 => 1,
			Btn::R2 => 2,
			Btn::StickR | Btn::StickL => 0,
		}
	}

	/// The engine's shape for the four face buttons (it has no shoulder or stick symbols).
	pub fn symbol(self) -> Option<Symbol> {
		match self {
			Btn::Cross => Some(Symbol::Cross),
			Btn::Circle => Some(Symbol::Circle),
			Btn::Triangle => Some(Symbol::Triangle),
			Btn::Square => Some(Symbol::Square),
			_ => None,
		}
	}

	/// A plain-text name (used where no glyph can be drawn).
	pub fn label(self) -> &'static str {
		match self {
			Btn::Cross => "Cross",
			Btn::Circle => "Circle",
			Btn::Triangle => "Triangle",
			Btn::Square => "Square",
			Btn::L1 => "L1",
			Btn::R1 => "R1",
			Btn::L2 => "L2",
			Btn::R2 => "R2",
			Btn::StickR => "Right stick",
			Btn::StickL => "Left stick",
		}
	}
}

/// One piece of a decoded string.
#[derive(Clone, Debug, PartialEq)]
pub enum Span {
	Text(String),
	Button(Btn),
	/// A line break (byte 1).
	Break,
	/// The highlight colour switches on (true, byte 0x0c) or off (false, byte 0x08).
	Mark(bool),
}

/// A decoded string.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RichText(pub Vec<Span>);

impl RichText {
	/// The text alone: breaks as a space, buttons and marks dropped (on the Japan disc an either-button pair `[A]/[B]` with its "/"
	/// too: `fold_alt`; PAL / USA unchanged).
	pub fn plain(&self) -> String {
		self.plain_on(crate::retail::disc::jp())
	}

	/// `plain` with the Japan fold on or off (`jp`): pure, for tests.
	pub fn plain_on(&self, jp: bool) -> String {
		if jp {
			self.fold_alt().plain_with(|_| String::new())
		} else {
			self.plain_with(|_| String::new())
		}
	}

	/// `fold_alt` on the Japan disc only; PAL / USA get the text as it is (review JP1 #2).
	pub fn fold_alt_jp(&self) -> std::borrow::Cow<'_, RichText> {
		if crate::retail::disc::jp() {
			std::borrow::Cow::Owned(self.fold_alt())
		} else {
			std::borrow::Cow::Borrowed(self)
		}
	}

	/// Retail's either-button lead `[A]/[B]` (the Japan disc's hint lines lead with `11 2f 10` = "[Circle]/[Cross]", where PAL has
	/// one button [C] jt/NOTES_FONT.md): kept as ONE button, the "/" and the other dropped, so a page that drops or draws its own lead
	/// never leaves a stray "/". The kept one is Cross when the pair holds it (JP retail confirms with Circle OR Cross [C masks 0x60],
	/// and the keyboard's confirm key is named for Cross on every screen: `menu_keys` gives Circle other keys, Tab on the map), else
	/// the first. Texts without such a pair come back unchanged (PAL / USA).
	pub fn fold_alt(&self) -> RichText {
		let s = &self.0;
		let mut out = Vec::with_capacity(s.len());
		let mut i = 0;
		while i < s.len() {
			match (&s[i], s.get(i + 1), s.get(i + 2)) {
				(Span::Button(a), Some(Span::Text(t)), Some(Span::Button(b))) if t.trim() == "/" => {
					out.push(Span::Button(if *b == Btn::Cross { *b } else { *a }));
					i += 3;
				}
				(x, ..) => {
					out.push(x.clone());
					i += 1;
				}
			}
		}
		RichText(out)
	}

	/// The text with each button spelled by `f`; breaks as a space, marks dropped.
	pub fn plain_with(&self, f: impl Fn(Btn) -> String) -> String {
		let mut out = String::new();
		for s in &self.0 {
			match s {
				Span::Text(t) => out.push_str(t),
				Span::Button(b) => out.push_str(&f(*b)),
				Span::Break => out.push(' '),
				Span::Mark(_) => {}
			}
		}
		out
	}

	/// The buttons in order of appearance.
	pub fn buttons(&self) -> Vec<Btn> {
		self.0.iter().filter_map(|s| if let Span::Button(b) = s { Some(*b) } else { None }).collect()
	}

	pub fn is_empty(&self) -> bool {
		self.0.is_empty()
	}
}

/// The character a printable font byte shows (moved to rac-formats `font_bytes`; R&C2 decodes its movie subtitles with it).
pub use rac_formats::font_bytes::font_char;

/// Decodes a string whose chars are the font bytes (what `frontend::Text::get` returns). A char above U+00FF is a real Unicode
/// char and stays as it is. The Japan disc decodes through its kana table (`text_jp::decode_jp`).
pub fn decode(s: &str) -> RichText {
	if crate::retail::disc::jp() {
		return super::text_jp::decode_jp(s);
	}
	let mut spans = Vec::new();
	let mut run = String::new();
	for c in s.chars() {
		if c as u32 > 0xff {
			run.push(c);
			continue;
		}
		let b = c as u8;
		let piece = match (b, font_char(b), Btn::from_glyph(b)) {
			(_, Some(ch), _) => {
				run.push(ch);
				continue;
			}
			(1, ..) => Span::Break,
			(0x0c, ..) => Span::Mark(true),
			(0x08, ..) => Span::Mark(false),
			(_, _, Some(btn)) => Span::Button(btn),
			// An unknown control byte (none occurs in the five languages) shows nothing.
			_ => continue,
		};
		if !run.is_empty() {
			spans.push(Span::Text(std::mem::take(&mut run)));
		}
		spans.push(piece);
	}
	if !run.is_empty() {
		spans.push(Span::Text(run));
	}
	RichText(spans)
}

/// Decodes raw bytes (text straight out of RAM or all_text.bin), up to the first zero.
pub fn decode_bytes(raw: &[u8]) -> RichText {
	let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
	decode(&raw[..end].iter().map(|&b| b as char).collect::<String>())
}

/// The UI's text index (0..=4: English, French, German, Spanish, Italian) of the game's language word (0, 2, 3, 4, 5).
/// The Japan disc has one language (its text bank is all_text slot 0): always 0, the PC words stay English.
pub fn lang_index(word: u32) -> usize {
	if crate::retail::disc::jp() {
		return 0;
	}
	(word.saturating_sub(1) as usize).min(4)
}

/// The strings of one language, decoded on demand.
#[derive(Clone, Copy)]
pub struct Strings<'a>(pub &'a Text);

impl Strings<'_> {
	/// The decoded text; empty when the id has none.
	pub fn rich(&self, id: u32) -> RichText {
		decode(self.0.get(id))
	}

	/// `rich(id).plain()`.
	pub fn plain(&self, id: u32) -> String {
		self.rich(id).plain()
	}

	/// Does the id have a text in this language?
	pub fn has(&self, id: u32) -> bool {
		!self.0.get(id).is_empty()
	}
}

/// The five languages' text banks, each loaded the first time it is asked for.
#[derive(Default)]
pub struct Bank([Option<Text>; 5]);

impl Bank {
	/// The bank of the game language word `lang_word`; `loader(index)` reads it from the disc once. None when the loader fails.
	pub fn get_or_load(&mut self, lang_word: u32, loader: impl FnOnce(usize) -> Option<Text>) -> Option<&Text> {
		let i = lang_index(lang_word);
		if self.0[i].is_none() {
			self.0[i] = loader(i);
		}
		self.0[i].as_ref()
	}
}
