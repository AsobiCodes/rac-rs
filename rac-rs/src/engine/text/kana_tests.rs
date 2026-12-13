//! Samples are real strings of the kana discs (decoded by `scratch_jp/jt/tools/decode.py`, `jt/strings_*.tsv`).
use super::*;
use crate::ui::font::FontSet;
use crate::ui::prim::FontRole;

fn hex(s: &str) -> Vec<u8> {
	(0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn dec(s: &str) -> String {
	decode(&hex(s), Table::sheet(), GlyphSet::PlayStation)
}

#[test]
fn the_sheet_order_matches_the_map() {
	let t = Table::sheet();
	// Rows of the glyph map (jt/map_*.tsv): byte -> character.
	for (b, c) in [(0x80, 'ぁ'), (0x8f, 'さ'), (0x96, 'っ'), (0x9f, 'は'), (0xb4, 'ゎ'), (0xb7, 'ん'), (0xb8, '、'), (0xbb, '「'), (0xbf, 'ー'),
		(0xc0, 'ァ'), (0xd6, 'ッ'), (0xe3, 'ホ'), (0xf4, 'ヮ'), (0xf7, 'ン')]
	{
		assert_eq!(t.high(b), Some(c), "byte {b:#x}");
	}
	assert_eq!(t.high(0xf8), None);
	assert_eq!(t.high(0x7f), None);
	assert!(t.high.iter().all(|&c| c != '\0'), "120 cells filled");
}

#[test]
fn menu_words_decode() {
	assert_eq!(dec("8dbdb78ebd"), "げんご", "id 0x4f2c Language");
	assert_eq!(dec("87838ebd"), "えいご", "id 0x4f2d English");
	assert_eq!(dec("a4b1e3bdd4f7"), "まるボタン", "id 0x4e35");
}

#[test]
fn voiced_and_semi_voiced_katakana_join() {
	assert_eq!(dec("dfbef7d5f7ccbdefe1bd"), "パンチングラブ", "id 0x4e45");
	assert_eq!(dec("cabdefccd9f3f7badfbebfd3daf1ba98bda487bac1d0d1d4f7d9"), "ガラクトロン・パーソナル・でまえ・アシスタント");
	// う / ウ / ワ take ゛ as well.
	assert_eq!(dec("85bdc5bdf5bd"), "ゔヴヷ");
}

#[test]
fn a_mark_with_no_base_stays_a_spacing_mark() {
	assert_eq!(dec("bd"), "\u{309b}", "at the start");
	assert_eq!(dec("81bd"), "あ\u{309b}", "あ has no voiced form");
	assert_eq!(dec("8abebe"), "か\u{309c}\u{309c}", "か has no semi-voiced form; the second mark has nothing to join");
	assert_eq!(dec("8a20bd"), "か \u{309b}", "a space in between");
	assert_eq!(dec("8abdbd"), "が\u{309b}", "a joined kana takes no second mark");
}

#[test]
fn buttons_become_inline_chips() {
	let s = dec("839599bdb82011b6");
	assert_eq!(s, format!("いちど、 {}を", inline::pad(Symbol::Circle, GlyphSet::PlayStation)));
	assert!(inline::has(&s));
	assert_eq!(dec("14"), inline::key("L1"));
	assert_eq!(decode(&[0x17], Table::sheet(), GlyphSet::Letters), inline::key("RT"));
	assert_eq!(dec("18"), "", "a picture with no pad button");
	let mut seen = Vec::new();
	let own = decode_with(&[0x10, 0x81, 0x13], Table::sheet(), &mut |b| {
		seen.push(b);
		"[*]".into()
	});
	assert_eq!(own, "[*]あ[*]");
	assert_eq!(seen, vec![Button::Cross, Button::Square]);
}

#[test]
fn controls_ascii_and_the_end() {
	// id 0x539a: highlight codes dropped, ASCII kept, 0x0a a line break.
	let s = dec("8595ab8583959ea1bd8bb8200ceff7d5e9bf4e6f2e38089fb8200a9d94bdb7a8bb8595ab858395bc98bd91b9");
	assert_eq!(s, "うちゅういちのぶき、 ランチャーNo.8は、 \nねだんも「うちゅういち」です。");
	assert_eq!(dec("8100fc81"), "あ", "a 0 byte ends the string");
	assert_eq!(dec("81fc01ff1b7f8e"), "あこ", "unknown controls and empty cells are dropped");
}

#[test]
fn the_fallback_face_covers_every_decodable_character() {
	let fs = FontSet::get();
	for c in charset(Table::sheet()) {
		for r in crate::ui::font::ROLES {
			assert!(fs.has(r, c), "{c} ({:#x}) in {r:?}", c as u32);
		}
		assert!(fs.uses_fallback(FontRole::Medium, c), "{c}: Barlow has no kana, so the fallback draws it");
	}
}

/// jt/charset.txt: the 161 non-ASCII characters the strings of both kana discs use.
const DISC_CHARS: &str = "、。「」あいぅうぇえぉおかがきぎくぐけげこごさざしじすずせぜそぞただちっつづてでとどなにぬねのはばぱひびぴふぶへべぺほぼぽまみむめもゃやゅゆょよらりるれろわをん゛゜ァアィイゥウェエォオカガキギクグケゲコゴサザシジスズセゼソゾタダチッツテデトドナニヌネノハバパヒビピフブプヘベペホボポマミムメモャヤュユョヨラリルレロワン・ー";

#[test]
fn every_disc_character_has_a_glyph_with_ink() {
	let fs = FontSet::get();
	assert_eq!(DISC_CHARS.chars().count(), 161);
	for c in DISC_CHARS.chars().chain((0x21u8..0x7f).map(char::from)) {
		for r in crate::ui::font::ROLES {
			assert!(fs.covers(c), "{c}");
			let og = fs.outline(r, c, 24.0, 1.0, 0.0).unwrap_or_else(|| panic!("{c} draws nothing in {r:?}"));
			let b = og.px_bounds();
			assert!(b.max.x > b.min.x && b.max.y > b.min.y, "{c}");
			assert!(fs.advance(r, c) > 0.1, "{c} advance");
		}
	}
}

#[test]
fn latin_text_is_measured_as_before() {
	let fs = FontSet::get();
	for r in crate::ui::font::ROLES {
		for c in (0x20u8..0x7f).map(char::from) {
			assert!(!fs.uses_fallback(r, c), "{c} stays Barlow in {r:?}");
		}
	}
	// A kana run: advances from the fallback, no kerning next to it, the Condensed role narrower.
	let w = fs.width(FontRole::Medium, 20.0, "げんご");
	assert!(w > 20.0 * 3.0 * 0.7 && w < 20.0 * 3.0 * 1.0, "{w}");
	assert!(fs.width(FontRole::Condensed, 20.0, "げんご") < w);
	assert_eq!(fs.kern(FontRole::Medium, 'A', 'あ'), 0.0);
	let p = fs.place(FontRole::Medium, 20.0, 0.0, "Aげ");
	assert_eq!(p.chars.len(), 2);
	assert!((p.width - fs.width(FontRole::Medium, 20.0, "Aげ")).abs() < 1e-3);
}

/// Review JP1 #3: off the Japanese UI a non-Japanese character Barlow lacks is NOT drawn from the fallback (PAL / USA keep the
/// missing box and its measure); Japanese script still is. (No unit test turns `ui::ja` on.)
#[test]
fn fallback_is_japanese_only_while_ja_is_off() {
	use crate::ui::font::{fallback_allowed, is_japanese};
	use ab_glyph::Font as _;
	assert!(!crate::ui::ja::on());
	let fs = FontSet::get();
	assert!(is_japanese('\u{3042}') && is_japanese('\u{30fc}') && is_japanese('\u{8a00}') && !is_japanese('A') && !is_japanese('\u{2192}'));
	assert!(fallback_allowed('\u{3042}') && !fallback_allowed('\u{2192}'));
	let mut seen = 0;
	for u in 0xa0u32..0x3000 {
		let Some(c) = char::from_u32(u) else { continue };
		if fs.font(FontRole::Medium).glyph_id(c).0 == 0 && fs.fallback_has(c) {
			seen += 1;
			assert!(!fs.uses_fallback(FontRole::Medium, c), "{c} ({u:#x}) must not use the fallback off JP");
			assert!(!fs.has(FontRole::Medium, c), "{c} ({u:#x})");
		}
	}
	eprintln!("non-Japanese characters only the fallback has: {seen}");
}
