//! Class test (JP batch 23 R, review B22 m1; batch 24 T, review B23 M1): every PC fixed text the R&C1 pack writes into retail text, in the
//! five PAL languages, uses only bytes the retail PAL text banks of that language use, and no lower-case accent is spelled with the
//! byte of its capital. The French Mods note had a lower-case e-acute spelled 0x82 where the retail font has it at 0x8c
//! ("d\x82marrage": a wrong glyph on the Classic Mods page) and nothing failed; "Syst\x8ame" (0x8a = capital E-circumflex, where the
//! e-grave is 0x8d) passed the byte check because both bytes occur in retail French text.
//!
//! How `ALLOWED` was derived (once, 2026-12-08, by `scratch_jp\b23\R\derive_allowed_bytes.py`): `extracted/globals/all_text.bin` of the PAL
//! disc holds one block per language (header slot 0 English, 2 French, 3 German, 4 Spanish, 5 Italian; block = count, size, then 16-byte
//! entries whose first u32 is the text offset); every NUL-terminated text of a block was read and the bytes >= 0x80 and the control
//! bytes < 0x20 it uses were collected per language. The font is ONE table shared by every language (`font_char`: 0x8c e-acute, 0x84
//! a-acute, 0x87 a-umlaut, 0x8a capital E-circumflex, 0x8d e-grave); what differs is the glyphs each language's texts use, so a byte
//! another language uses is still wrong here. The second check decodes each text with `font_char` and refuses an upper-case accented
//! letter straight after a lower-case one (all-caps words such as "F\x8aTE" pass). Plain ASCII is not checked: the bank leaves some
//! signs unused ("<", ">", "+") but the PC value texts show them in the real font.
//!
//! How a text is found: every `b"..."` literal of the R&C1 pack's source files outside the test files, in two shapes: a language table
//! (a `T5` / `[&[u8]; 5]` / `[Option<&[u8]>; 5]` item: its literals and `None`s in source order are English, French, German, Spanish,
//! Italian, repeated per row, so a `None` still counts as a column) and a line holding exactly five literals (an inline row). R&C2
//! writes no accented PAL text into retail memory (its PC texts are UTF-8 text the engine draws; `rac2/ja_ui_tests.rs` covers its
//! Japanese rows), so it has no table here.
use rac_formats::font_bytes::font_char;
use std::path::{Path, PathBuf};

/// Bytes >= 0x80 the retail PAL text bank of each language uses [English, French, German, Spanish, Italian].
const ALLOWED_HIGH: [&[u8]; 5] = [
	&[0x9c, 0xad],
	&[0x81, 0x85, 0x86, 0x88, 0x89, 0x8a, 0x8c, 0x8d, 0x8e, 0x92, 0x96, 0x9e, 0xa5, 0xa6, 0xaa, 0xab, 0xad, 0xb0],
	&[0x83, 0x87, 0x8d, 0x8f, 0x94, 0x9b, 0x9c, 0x9f, 0xa3, 0xa7, 0xac, 0xad],
	&[0x80, 0x84, 0x88, 0x8c, 0x90, 0x94, 0x98, 0x9c, 0xa0, 0xa4, 0xa7, 0xa8, 0xa9, 0xad, 0xae, 0xaf],
	&[0x81, 0x85, 0x88, 0x89, 0x8c, 0x8d, 0x91, 0x95, 0x9d, 0xa5, 0xa9, 0xab, 0xad],
];
/// Control bytes < 0x20 the banks use in every language: line break, highlight off / on, the ten button glyphs.
const ALLOWED_CTL: [u8; 13] = [0x01, 0x08, 0x0c, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19];

/// `None` when `b` is fine in language `l`, else why not.
fn refuse(b: u8, l: usize) -> Option<String> {
	if b >= 0x80 && !ALLOWED_HIGH[l].contains(&b) {
		return Some(format!("byte 0x{b:02x} is in no retail {} text", ["English", "French", "German", "Spanish", "Italian"][l]));
	}
	if b < 0x20 && !ALLOWED_CTL.contains(&b) {
		return Some(format!("control byte 0x{b:02x} is in no retail text"));
	}
	if b == 0x7f {
		return Some("DEL is in no retail text".to_string());
	}
	None
}

/// `Some(why)` when the bytes decode (shared font table) to an upper-case accented letter straight after a lower-case letter: a
/// lower-case accent spelled with the byte of its capital (French "Syst\x8ame" shows "SystEme"). All-caps words pass.
fn class_fault(v: &[u8]) -> Option<String> {
	let (mut prev, mut prev2): (Option<char>, Option<char>) = (None, None);
	for &b in v {
		let c = font_char(b);
		if let (Some(p), Some(c)) = (prev, c) {
			if p.is_lowercase() && c.is_uppercase() && !c.is_ascii() {
				return Some(format!("byte 0x{b:02x} shows upper-case {c:?} after lower-case {p:?}"));
			}
			// [b26 T n4] the mirror: a lower-case accent between two capitals (an all-caps word with the small letter's byte, "F\x8eTE").
			if let Some(pp) = prev2 {
				if pp.is_uppercase() && p.is_lowercase() && !p.is_ascii() && c.is_uppercase() {
					return Some(format!("byte before 0x{b:02x} shows lower-case {p:?} inside capitals {pp:?}..{c:?}"));
				}
			}
		}
		(prev2, prev) = (prev, c);
	}
	None
}

/// One `b"..."` literal (its bytes) or a `None` token (an empty table column), and the line it starts on.
type Lit = (usize, Option<Vec<u8>>);

/// The byte-string literals of `src` in order (without the `None` tokens).
fn literals(src: &str) -> Vec<(usize, Vec<u8>)> {
	lits_and_nones(src).into_iter().filter_map(|(l, v)| v.map(|v| (l, v))).collect()
}

/// The byte-string literals and `None` tokens of `src` in order, comments skipped; a `\` before a line break swallows the break and
/// the next line's leading blanks (as rustc does). A char literal such as `'"'` is stepped over, so its quote opens no string.
fn lits_and_nones(src: &str) -> Vec<Lit> {
	let c: Vec<char> = src.chars().collect();
	let (mut out, mut i, mut line) = (Vec::new(), 0, 1);
	while i < c.len() {
		match c[i] {
			'\n' => {
				line += 1;
				i += 1;
			}
			'/' if c.get(i + 1) == Some(&'/') => {
				while i < c.len() && c[i] != '\n' {
					i += 1;
				}
			}
			'\'' => {
				if c.get(i + 1) == Some(&'\\') {
					// Escaped char literal ('\'', '\n', '\x41'): up to the closing quote.
					// [b26 T n3] `i += 3` = quote, backslash, the escaped char: for `'\''` the escaped quote is not the closing one.
					i += 3;
					while i < c.len() && c[i] != '\'' && c[i] != '\n' {
						i += 1;
					}
					i += 1;
				} else if c.get(i + 2) == Some(&'\'') {
					// One plain char ('"', 'x').
					i += 3;
				} else {
					// A lifetime.
					i += 1;
				}
			}
			'N' if c[i..].starts_with(&['N', 'o', 'n', 'e'])
				&& (i == 0 || !(c[i - 1].is_alphanumeric() || c[i - 1] == '_'))
				&& !c.get(i + 4).is_some_and(|ch| ch.is_alphanumeric() || *ch == '_') =>
			{
				out.push((line, None));
				i += 4;
			}
			'"' => {
				// A plain string (not a byte string): step over it.
				i += 1;
				while i < c.len() && c[i] != '"' {
					if c[i] == '\\' {
						i += 1;
					}
					if c.get(i) == Some(&'\n') {
						line += 1;
					}
					i += 1;
				}
				i += 1;
			}
			'b' if c.get(i + 1) == Some(&'"') && (i == 0 || !(c[i - 1].is_alphanumeric() || c[i - 1] == '_')) => {
				let start = line;
				let mut v = Vec::new();
				i += 2;
				while i < c.len() && c[i] != '"' {
					if c[i] == '\\' {
						i += 1;
						match c.get(i) {
							Some('x') => {
								let h: String = c[i + 1..i + 3].iter().collect();
								v.push(u8::from_str_radix(&h, 16).expect("hex escape"));
								i += 3;
							}
							Some('n') => { v.push(b'\n'); i += 1 }
							Some('r') => { v.push(b'\r'); i += 1 }
							Some('t') => { v.push(b'\t'); i += 1 }
							Some('0') => { v.push(0); i += 1 }
							Some('\n') => {
								line += 1;
								i += 1;
								while c.get(i).is_some_and(|ch| ch.is_whitespace()) {
									if c[i] == '\n' {
										line += 1;
									}
									i += 1;
								}
							}
							Some(&e) => { v.push(e as u8); i += 1 }
							None => break,
						}
					} else {
						if c[i] == '\n' {
							line += 1;
						}
						v.extend_from_slice(c[i].to_string().as_bytes());
						i += 1;
					}
				}
				i += 1;
				out.push((start, Some(v)));
			}
			_ => i += 1,
		}
	}
	out
}

/// The language rows of one source file as (line, language, bytes): the literals of every `T5` / `; 5]` item in source order
/// (the item ends at its `;` after the `=`; a `None` is a column that holds no text), and the lines that hold exactly five literals
/// and are not part of such an item.
fn rows(src: &str) -> Vec<(usize, usize, Vec<u8>)> {
	let all = lits_and_nones(src);
	let lits = literals(src);
	let mut out = Vec::new();
	let mut in_item = vec![false; lits.len()];
	// Items: from a line naming the language-row type to the `];` / `;` that ends the initializer.
	let lines: Vec<&str> = src.lines().collect();
	let mut n = 0;
	while n < lines.len() {
		let l = lines[n].split("//").next().unwrap_or("");
		if (l.contains("T5") || l.contains("; 5]")) && l.contains('=') && !l.trim_start().starts_with("fn ") && !l.contains("fn ") {
			let first = n + 1;
			let mut last = n;
			while last < lines.len() && !lines[last].split("//").next().unwrap_or("").trim_end().ends_with(';') {
				last += 1;
			}
			// Columns count literals and `None`s together; `lits` indices advance with the literals only.
			let (mut k, mut idx) = (0, 0);
			for (ln, v) in &all {
				match v {
					Some(v) => {
						if *ln >= first && *ln <= last + 1 {
							in_item[idx] = true;
							out.push((*ln, k % 5, v.clone()));
							k += 1;
						}
						idx += 1;
					}
					None => {
						if *ln >= first && *ln <= last + 1 {
							k += 1;
						}
					}
				}
			}
			n = last;
		}
		n += 1;
	}
	// Inline rows: a line with exactly five literals, none of them in an item above.
	let mut by_line: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
	for (idx, (ln, _)) in lits.iter().enumerate() {
		by_line.entry(*ln).or_default().push(idx);
	}
	for idxs in by_line.values() {
		if idxs.len() == 5 && idxs.iter().all(|&i| !in_item[i]) {
			for (l, &i) in idxs.iter().enumerate() {
				out.push((lits[i].0, l, lits[i].1.clone()));
			}
		}
	}
	out
}

/// `src` without its in-file test module: cut at the first top-level `#[cfg(test)]` that is followed by a `mod name {` BLOCK (a
/// `#[cfg(test)] mod x;` declaration starts no block: the code after it is not test code). CRLF files are read as LF (line numbers
/// stay the same).
fn without_test_module(src: &str) -> String {
	let src = src.replace("\r\n", "\n");
	let mut at = 0;
	while let Some(p) = src[at..].find("\n#[cfg(test)]\nmod ") {
		let start = at + p;
		let head = &src[start + "\n#[cfg(test)]\n".len()..];
		let eol = head.find('\n').unwrap_or(head.len());
		if head[..eol].trim_end().ends_with('{') {
			return src[..start].to_string();
		}
		at = start + 1;
	}
	src
}

fn src_dir() -> PathBuf {
	Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../src/rac1")).to_path_buf()
}

fn is_test_file(p: &Path) -> bool {
	let s = p.to_string_lossy().replace('\\', "/");
	let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
	name.ends_with("_tests.rs") || name == "tests.rs" || s.contains("/engine_tests/") || s.contains("/format_tests/")
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
	let Ok(rd) = std::fs::read_dir(dir) else { return };
	for e in rd.flatten() {
		let p = e.path();
		if p.is_dir() {
			walk(&p, out);
		} else if p.extension().is_some_and(|x| x == "rs") && !is_test_file(&p) {
			out.push(p);
		}
	}
}

/// What the scan reports for `src`: one line per refused text.
fn refused(src: &str) -> Vec<String> {
	let mut bad = Vec::new();
	for (line, l, v) in rows(src) {
		let why = v.iter().find_map(|&b| refuse(b, l)).or_else(|| class_fault(&v));
		if let Some(why) = why {
			bad.push(format!("line {line}, language {l}: {why} in {:?}", String::from_utf8_lossy(&v)));
		}
	}
	bad
}

#[test]
fn the_scan_finds_the_old_french_mods_note_byte() {
	let bad = refused("static NOTE_T: T5 = [b\"Mods change\", b\"Effet au prochain d\\x82marrage\", b\"Gilt\", b\"Cambia\", b\"Cambia\"];\n");
	assert_eq!(bad.len(), 1, "{bad:?}");
	assert!(bad[0].contains("0x82") && bad[0].contains("language 1"), "{bad:?}");
	// The right byte, the German umlaut at its German byte (but not as a French one), a multi-line item and an inline row.
	assert!(refused("static A: T5 = [b\"a\", b\"d\\x8cmarrage\", b\"n\\x87chsten\", b\"p\\x84gina\", b\"pi\\xa5\"];\n").is_empty());
	assert_eq!(refused("static A: T5 = [b\"a\", b\"n\\x87chsten\", b\"b\", b\"c\", b\"d\"];\n").len(), 1, "0x87 is German, not French");
	let item = "pub static HINT: T5 = [\n\tb\"x\",\n\tb\"y\",\n\tb\"z\",\n\tb\"Cuadrado \\x82\",\n\tb\"w\",\n];\n";
	assert_eq!(refused(item).len(), 1, "multi-line item, 4th literal = Spanish: {:?}", refused(item));
	assert_eq!(refused("let x = f(&[b\"a\", b\"b\", b\"c\", b\"d \\xff\", b\"e\"]);\n").len(), 1);
	// Not language rows: a byte table or a line of four literals stays unchecked.
	assert!(refused("static MAGIC: [u8; 4] = *b\"\\x89PNG\";\nlet y = [b\"\\xff\", b\"\\xfe\"];\n").is_empty());
}

#[test]
fn the_scan_finds_a_lower_case_accent_spelled_with_its_capitals_byte() {
	// Review B23 M1: "Syst\x8ame" (0x8a = capital E-circumflex after "t") passed the byte check; 0x8d (e-grave) is right.
	let bad = refused("static S: T5 = [b\"System\", b\"Syst\\x8ame\", b\"System\", b\"Sistema\", b\"Sistema\"];\n");
	assert_eq!(bad.len(), 1, "{bad:?}");
	assert!(bad[0].contains("language 1") && bad[0].contains("upper-case"), "{bad:?}");
	assert!(refused("static S: T5 = [b\"System\", b\"Syst\\x8dme\", b\"System\", b\"Sistema\", b\"Sistema\"];\n").is_empty());
	// An all-caps word with the capital passes; a capital after a space or at the start passes too.
	assert!(refused("static S: T5 = [b\"FEAST\", b\"F\\x8aTE \\x8ate\", b\"System\", b\"Sistema\", b\"Sistema\"];\n").is_empty());
	// [b26 T n4] The mirror: the lower-case e-grave (0x8d) inside capitals is refused, the capital E-circumflex there passes.
	assert_eq!(class_fault(b"F\x8dTE").map(|_| 1), Some(1));
	assert_eq!(class_fault(b"F\x8aTE"), None);
	assert_eq!(class_fault(b"Syst\x8dme"), None, "lower-case accent between lower-case letters");
	assert_eq!(class_fault(b"A\x8d"), None, "a word ending after the accent is not 'inside capitals'");
}

#[test]
fn the_scan_counts_a_none_as_a_column_and_cuts_the_test_module_right() {
	// m1: `[Option<&[u8]>; 5]` row: the French text is the 2nd column even when the English one is `None`.
	let opt = "pub(super) const T: [Option<&[u8]>; 5] = [None, Some(b\"d\\x82marrage\"), Some(b\"x\"), None, None];\n";
	let rows = rows(opt);
	assert_eq!(rows.iter().map(|r| r.1).collect::<Vec<_>>(), vec![1, 2], "{rows:?}");
	assert_eq!(refused(opt).len(), 1, "0x82 is not French: {:?}", refused(opt));
	assert!(refused("const T: [Option<&[u8]>; 5] = [None, Some(b\"Au bureau ?\"), Some(b\"Zum\"), None, None];\n").is_empty());
	// n1: a char literal holding a quote opens no string; a `None` inside an identifier is no column.
	let q = "fn f(c: char) -> bool { c == '\"' }\nstatic A: T5 = [b\"a\", b\"d\\x82marrage\", b\"c\", b\"d\", b\"e\"];\nlet NoneSuch = 1;\n";
	assert_eq!(refused(q).len(), 1, "{:?}", refused(q));
	let esc = "let a = '\\'';\nstatic A: T5 = [b\"a\", b\"d\\x82marrage\", b\"c\", b\"d\", b\"e\"];\n";
	assert_eq!(refused(esc).len(), 1, "{:?}", refused(esc));
	// n1: `#[cfg(test)] mod x;` is no test block; a real block cuts, also in a CRLF file.
	let decl = "#[cfg(test)]\nmod x;\nstatic A: T5 = [b\"a\", b\"d\\x82marrage\", b\"c\", b\"d\", b\"e\"];\n";
	assert!(without_test_module(&format!("a\n{decl}")).contains("marrage"));
	let blk = "a\n#[cfg(test)]\nmod tests {\n    static A: T5 = [b\"a\", b\"d\\x82marrage\", b\"c\", b\"d\", b\"e\"];\n}\n";
	assert!(!without_test_module(blk).contains("marrage"));
	assert!(!without_test_module(&blk.replace('\n', "\r\n")).contains("marrage"));
	assert_eq!(without_test_module(&format!("{}{}", decl, blk)).matches("marrage").count(), 1);
}

/// Every PC fixed text of the R&C1 pack (language rows in the source files outside the tests) uses only bytes of the retail text of its language.
#[test]
fn every_pc_fixed_text_uses_only_bytes_of_the_retail_banks_of_its_language() {
	let mut files = Vec::new();
	walk(&src_dir(), &mut files);
	assert!(files.len() > 100, "the scan found only {} files under {:?}", files.len(), src_dir());
	let (mut bad, mut rows_seen, mut accented) = (Vec::new(), 0usize, 0usize);
	for f in files {
		let src = std::fs::read_to_string(&f).unwrap_or_default();
		// An in-file test module is test data (a mixed-language test line is no text of the pack).
		let src = without_test_module(&src);
		let r = rows(&src);
		rows_seen += r.len();
		accented += r.iter().filter(|(_, l, v)| *l > 0 && v.iter().any(|&b| b >= 0x80)).count();
		bad.extend(refused(&src).into_iter().map(|m| format!("{}: {m}", f.file_name().unwrap().to_string_lossy())));
	}
	assert!(rows_seen > 500, "the scan saw only {rows_seen} texts: the row finder broke");
	assert!(accented > 50, "the scan saw only {accented} accented PAL texts: the row finder broke");
	assert!(bad.is_empty(), "{} PC fixed texts with a byte the retail text of their language never uses:\n{}", bad.len(), bad.join("\n"));
}

/// The Classic Mods page's fixed texts as the game gets them, every language, both page variants (a runtime check next to the scan).
#[test]
fn the_mods_page_texts_use_only_retail_bytes() {
	let _g = super::pcopts::globals_guard();
	for l in 0..5 {
		let texts = super::pcmods::fixed_texts_for_test(l);
		assert!(texts.len() >= 10, "language {l}: {} texts", texts.len());
		for t in texts {
			for &b in &t {
				assert_eq!(refuse(b, l), None, "language {l}: {:?}", String::from_utf8_lossy(&t));
			}
			assert_eq!(class_fault(&t), None, "language {l}: {:?}", String::from_utf8_lossy(&t));
		}
	}
}
