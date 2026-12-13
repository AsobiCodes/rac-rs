use super::*;
use crate::retail::menu_model::text::Span;
use crate::retail::menu_model::text_jp::decode_jp;
use rac_engine::ui::ja::Table as JaTable;

fn dec(b: &[u8]) -> String {
	kana::decode_with(b, Table::sheet(), &mut |_| String::new())
}

fn chars(b: &[u8]) -> String {
	b.iter().map(|&x| x as char).collect()
}

/// Every kana the sheet decodes (plain, voiced, semi-voiced), ー, the punctuation, digits and capitals.
fn all_chars() -> String {
	let t = Table::sheet();
	let mut s: String = kana::charset(t).into_iter().filter(|&c| c != '\u{309b}' && c != '\u{309c}').collect();
	s.push_str("0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ abc?!-:.");
	s
}

#[test]
fn round_trip_every_kana_long_mark_digit_and_capital() {
	let s = all_chars();
	assert!(s.contains('ー') && s.contains('が') && s.contains('ぱ') && s.contains('ヴ') && s.contains('ン'));
	let b = encode(&s).expect("every sheet character encodes");
	assert_eq!(dec(&b), s);
	// One by one too (no join across characters hides a wrong byte).
	for c in s.chars() {
		let one = c.to_string();
		assert_eq!(dec(&encode(&one).unwrap()), one, "{c}");
	}
}

#[test]
fn the_bytes_are_the_sheet_cells() {
	assert_eq!(encode("あ").unwrap(), [0x81]);
	assert_eq!(encode("ア").unwrap(), [0xc1]);
	assert_eq!(encode("ー").unwrap(), [0xbf]);
	assert_eq!(encode("が").unwrap(), [0x8a, 0xbd]);
	assert_eq!(encode("パ").unwrap(), [0xdf, 0xbe]);
	assert_eq!(encode("A1 ?").unwrap(), b"A1 ?");
}

#[test]
fn spacing_marks_only_where_the_decoder_keeps_them() {
	// After あ (no voiced form) the mark stays a mark; after か it would join into が.
	assert_eq!(dec(&encode("あ\u{309b}").unwrap()), "あ\u{309b}");
	assert_eq!(encode("か\u{309b}"), None);
	assert_eq!(dec(&encode("\u{309c}").unwrap()), "\u{309c}");
}

#[test]
fn controls_and_breaks_go_back_to_their_bytes() {
	let b = encode("\\x10 かう\n\\x13 いっぱい").unwrap();
	assert_eq!(b[0], 0x10);
	assert!(b.contains(&0x01) && b.contains(&0x13));
	let r = decode_jp(&chars(&b));
	assert!(r.0.contains(&Span::Break), "the menu decoder sees the break byte: {:?}", r.0);
	// A non-control escape is not a byte of ours.
	assert_eq!(encode("\\x8c"), Some(b"\\x8c".to_vec()), "kept as plain ASCII text, never a raw high byte");
}

#[test]
fn unencodable_text_is_refused() {
	for s in ["漢字", "ゲーム\u{3000}", "【A】", "～", "…"] {
		assert_eq!(encode(s), None, "{s}");
	}
}

#[test]
fn keys_are_the_source_form() {
	assert_eq!(key(b"\x10 Buy\x01\x13 Refill"), "\\x10 Buy\\x01\\x13 Refill");
	assert_eq!(key(b"Waves"), "Waves");
}

fn table() -> JaTable {
	JaTable::from_tsvs(&[
		"en\tja\nWaves\tなみ\nQuit to Desktop?\tデスクトップに もどりますか?\nBad\t漢字\n\\\\x10 Buy\\\\x01\\\\x13 Refill\t\\\\x10 かう\\\\x01\\\\x13 ほじゅう\nLong\tあいうえおあいうえおあいうえおあいうえおあいうえおあいうえおあいうえおあいうえおあいうえおあいうえおあいうえおあいうえおあいうえおあいうえお\n",
	])
}

fn lookup(t: &JaTable) -> impl Fn(&str) -> Option<String> + '_ {
	move |k| {
		let j = t.get(k);
		(j != k).then(|| j.into_owned())
	}
}

#[test]
fn rows_with_a_translation_encode_others_keep_english() {
	let t = table();
	let tr = lookup(&t);
	let got = localize_with(b"Waves", SLOT, &tr).unwrap();
	assert_eq!(dec(&got), "なみ");
	let q = localize_with(b"Quit to Desktop?", SLOT, &tr).unwrap();
	assert_eq!(dec(&q), "デスクトップに もどりますか?");
	let buy = localize_with(b"\x10 Buy\x01\x13 Refill", SLOT, &tr).unwrap();
	assert_eq!(buy[0], 0x10);
	assert_eq!(buy[buy.len() - 5..], encode("ほじゅう").unwrap()[..]);
	assert!(buy.contains(&0x01));
	// No row, a kanji row, a row over the slot: None (the caller writes the English bytes).
	assert_eq!(localize_with(b"Fur", SLOT, &tr), None);
	assert_eq!(localize_with(b"Bad", SLOT, &tr), None);
	assert_eq!(localize_with(b"Long", SLOT, &tr), None);
	assert!(localize_with(b"Long", 0x100, &tr).is_some());
}

#[test]
fn off_the_japan_disc_nothing_changes() {
	// The test process runs no JP disc: the live path keeps every row's own bytes.
	assert!(!disc::jp());
	assert_eq!(jp_bytes(b"Waves", SLOT), None);
	assert_eq!(pick(2, SLOT, |l| vec![b'0' + l as u8]), b"2");
}
