//! [JP] The Classic menus' PC rows on the R&C1 Japan disc (SCPS-15037). The PC rows are byte strings the text hooks write into the
//! retail text pool (`pcext::text_hook`, `camopts::camopt_text`, `cullwarn::text_hook`, and the pool strings of `pcctl` / `pcmods`
//! rewritten in place). On JP the retail menu (and `frontend_jp` on the title) reads those bytes in the JP retail encoding, so the
//! English bytes would show English. Here: the English text's Japanese from the `ui::ja` table (`ja_ui.tsv`, key = the English
//! bytes in their Rust source form, `key`) encoded back into JP retail bytes (`encode`, the exact inverse of the engine's kana
//! decoder `rac_engine::text::kana::decode_with` over `Table::sheet()` and of `menu_model::text_jp::decode_jp`'s break byte):
//! - 0x20..0x7e: ASCII (digits, Latin, space, `?` `!` ...), one byte each.
//! - 0x80..0xb7 hiragana (no voiced forms), 0xb8..0xbf 、。・「」゛゜ー, 0xc0..0xf7 katakana: one byte each (sheet cell order).
//! - a voiced / semi-voiced kana (が, ぱ, ヴ, ゔ, ヷ ...) = its base byte + 0xbd (゛) / 0xbe (゜); a spacing ゛ / ゜ = 0xbd / 0xbe alone,
//!   only where the decoder would not join it into the kana before it.
//! - `\n` = 0x01 (the menu's break byte); `\xhh` with hh < 0x20 = that control byte (0x01 break, 0x10..0x19 the pad buttons, the
//!   same escapes the English key carries).
//! Anything else (kanji, full-width forms, 『』【】〜…, U+3000) has no byte: the row keeps its English bytes. A row without a
//! translation, or whose Japanese does not fit its slot, keeps its English bytes too (logged once per text). PAL / USA never enter
//! here (`disc::jp()`), so their bytes are unchanged.
use crate::retail::disc;
use ee_oracle::cpu::Cpu;
use rac_engine::text::kana::{self, Table};
use std::borrow::Cow;
use std::sync::Mutex;

/// A text pool slot of the PC rows: 0x40 bytes with the terminator.
pub(crate) const SLOT: usize = 0x40;
/// The longest string `rewrite_v0` reads back.
const READ_MAX: u32 = 0x100;

/// The table key of an English byte text: printable ASCII as is (a backslash doubled), every other byte as `\xhh` (lower-case hex),
/// the Rust source form the string lists carry (`scratch_jp\ja\extract.py`, rows "T5 retail-text bytes").
pub(crate) fn key(en: &[u8]) -> String {
	let mut s = String::with_capacity(en.len());
	for &b in en {
		match b {
			b'\\' => s.push_str("\\\\"),
			0x20..=0x7e => s.push(b as char),
			_ => s.push_str(&format!("\\x{b:02x}")),
		}
	}
	s
}

/// The sheet byte of a kana-range character (the voicing marks excluded: they are joins, see `encode`).
fn sheet_byte(t: &Table, c: char) -> Option<u8> {
	let i = t.high.iter().position(|&h| h == c && h != '\0')?;
	let b = kana::HIGH_LO + i as u8;
	(b != t.dakuten && b != t.handakuten).then_some(b)
}

/// The base kana of the sheet whose voiced (`semi` = false) or semi-voiced form is `c`.
fn base_of(t: &Table, c: char, semi: bool) -> Option<u8> {
	let join = if semi { kana::semi_voiced } else { kana::voiced };
	t.high.iter().position(|&h| h != '\0' && join(h) == Some(c)).map(|i| kana::HIGH_LO + i as u8)
}

/// The control byte of a `\xhh` escape at the start of `rest` (after the backslash), with hh < 0x20.
fn escape(rest: &str) -> Option<u8> {
	let hex = rest.strip_prefix('x')?.get(..2)?;
	u8::from_str_radix(hex, 16).ok().filter(|&b| b < 0x20)
}

/// `s` (Japanese, kana only) in JP retail bytes; None = a character the sheet has no byte for (or a spacing voicing mark the
/// decoder would join into the kana before it).
pub(crate) fn encode(s: &str) -> Option<Vec<u8>> {
	let t = Table::sheet();
	let mut out = Vec::with_capacity(s.len());
	// The decoder joins a voicing mark into the previous char only when that char came from a single sheet byte.
	let mut joinable: Option<char> = None;
	let mut it = s.char_indices();
	while let Some((i, c)) = it.next() {
		let mut next_joinable = None;
		match c {
			'\n' => out.push(1),
			'\\' => match escape(&s[i + 1..]) {
				Some(b) => {
					out.push(b);
					it.nth(2); // the "xhh"
				}
				None => out.push(b'\\'),
			},
			' '..='~' => out.push(c as u8),
			'\u{309b}' | '\u{309c}' => {
				let semi = c == '\u{309c}';
				let join = if semi { kana::semi_voiced } else { kana::voiced };
				if joinable.and_then(join).is_some() {
					return None; // would decode as the voiced kana, not as the mark
				}
				out.push(if semi { t.handakuten } else { t.dakuten });
			}
			_ => {
				if let Some(b) = sheet_byte(t, c) {
					out.push(b);
					next_joinable = Some(c);
				} else if let Some(b) = base_of(t, c, false) {
					out.extend([b, t.dakuten]);
				} else if let Some(b) = base_of(t, c, true) {
					out.extend([b, t.handakuten]);
				} else {
					return None;
				}
			}
		}
		joinable = next_joinable;
	}
	Some(out)
}

/// The texts already logged as not usable (one line each per run).
static WARNED: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn warn_once(k: &str, why: &str) {
	let mut w = WARNED.lock().unwrap_or_else(|e| e.into_inner());
	if !w.iter().any(|x| x == k) {
		eprintln!("retail: JP text: \"{k}\" stays English ({why})");
		w.push(k.to_string());
	}
}

/// The Japanese of English bytes `en` in JP retail bytes under the lookup `tr` (key -> Japanese, None = no entry), when it encodes
/// and fits `cap` bytes with its terminator; else None.
pub(crate) fn localize_with(en: &[u8], cap: usize, tr: &dyn Fn(&str) -> Option<String>) -> Option<Vec<u8>> {
	let k = key(en);
	let ja = tr(&k)?;
	let Some(b) = encode(&ja) else {
		warn_once(&k, "a character with no JP retail byte");
		return None;
	};
	if b.len() + 1 > cap {
		warn_once(&k, "longer than its slot");
		return None;
	}
	Some(b)
}

/// The live `ui::ja` lookup: the Japanese when the table has an entry (`tr` gives back a different text), else None.
fn live_tr(k: &str) -> Option<String> {
	match rac_engine::ui::ja::tr(k) {
		Cow::Borrowed(j) if j == k => None,
		j => Some(j.into_owned()),
	}
}

/// On the JP disc: the Japanese of English bytes `en` in JP retail bytes (fits `cap` with the terminator); None elsewhere, with no
/// entry, or when it cannot be used.
pub(crate) fn jp_bytes(en: &[u8], cap: usize) -> Option<Vec<u8>> {
	if !disc::jp() {
		return None;
	}
	localize_with(en, cap, &live_tr)
}

/// The bytes a PC text row writes: on JP the Japanese of the English text (`en(0)`) when it has a usable one, else `en(lang)` as
/// before (PAL / USA: always `en(lang)`).
pub(crate) fn pick(lang: usize, cap: usize, en: impl Fn(usize) -> Vec<u8>) -> Vec<u8> {
	if disc::jp() {
		if let Some(j) = jp_bytes(&en(0), cap) {
			return j;
		}
	}
	en(lang)
}

/// On JP, after a text hook that wrote its own string (`pcctl`, `pcmods`, `pcdisp`) and returned its address in v0: that string is
/// replaced in place by its Japanese when the Japanese fits the pool slot (`POOL_SLOT` = 0x40 bytes with the terminator in all three
/// pools; the Japanese is often longer than the English). A stepper "< name >" (the Controls / Graphics section names) is translated
/// inside its arrows.
pub(crate) fn rewrite_v0(c: &mut Cpu) {
	if !disc::jp() {
		return;
	}
	let at = c.g(2) as u32;
	let mut en = Vec::new();
	while en.len() < READ_MAX as usize {
		let b = c.mem.rd8(at + en.len() as u32);
		if b == 0 {
			break;
		}
		en.push(b);
	}
	if let Some(j) = pool_text(&en, &live_tr) {
		for (i, b) in j.iter().enumerate() {
			c.mem.wr8(at + i as u32, *b);
		}
		c.mem.wr8(at + j.len() as u32, 0);
	}
}

/// The pool slot of the PC page texts (`pcctl` / `pcmods` / `pcdisp`: 0x40 bytes, the terminator included).
pub(crate) const POOL_SLOT: usize = 0x40;

/// The JP bytes of a pool text `en` under the lookup `tr`: the whole text, the name inside a "< name >" stepper, or a value with the
/// " - restart" note (`pcrender::RESTART`: "DirectX 12 - restart", "< DLSS 2x - restart >") whose base stays as it is and whose note
/// is the table's "restart"; fits `POOL_SLOT`.
pub(crate) fn pool_text(en: &[u8], tr: &dyn Fn(&str) -> Option<String>) -> Option<Vec<u8>> {
	if let Some(j) = localize_with(en, POOL_SLOT, tr) {
		return Some(j);
	}
	let v = if let Some(inner) = en.strip_prefix(b"< ").and_then(|e| e.strip_suffix(b" >")) {
		[b"< ".to_vec(), pool_text(inner, tr)?, b" >".to_vec()].concat()
	} else {
		let base = en.strip_suffix(b" - restart")?;
		let note = localize_with(b"restart", POOL_SLOT, tr)?;
		let head = localize_with(base, POOL_SLOT, tr).unwrap_or_else(|| base.to_vec());
		[head, b" - ".to_vec(), note].concat()
	};
	(v.len() < POOL_SLOT).then_some(v)
}

#[cfg(test)]
#[path = "jp_text_tests.rs"]
mod tests;
