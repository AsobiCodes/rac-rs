//! The R&C1 Japan disc's (SCPS-15037) menu text decoded for the modern screens (scratch_jp/jt/NOTES_FONT.md "R&C1 JP control
//! codes and text ids"): the PAL control codes stay (0x01 break [I: the PAL code, 395 uses], 0x0c / 0x08 highlight, 0x10..0x19
//! the button glyphs), every run of text bytes goes through the engine's kana table (`rac_engine::text::kana`, 0x80..0xf7 kana and
//! punctuation, 0xbd / 0xbe voicing joins, 0x20..0x7e ASCII). Dropped: 0x0a (one mid-sentence use, not drawn [C]) and 0xf8..0xff,
//! except 0xfc, which retail draws as a 14-px blank [C: glyph entry adv 14, an empty sheet cell].
use super::text::{Btn, RichText, Span};
use rac_engine::text::kana;

/// What 0xfc shows: retail's 14-px blank, about one kana wide (three PC spaces).
const BLANK_FC: &str = "   ";

/// One run of text bytes (no control code inside) through the kana table.
fn jp_run(bytes: &[u8]) -> String {
	// The run holds no button byte (split out by `decode_jp`), so the chip callback never runs.
	kana::decode_with(bytes, kana::Table::sheet(), &mut |_| String::new())
}

/// Is `b` a byte of a text run (ASCII or the kana sheet)?
fn is_text(b: u8) -> bool {
	(0x20..0x7f).contains(&b) || (0x80..0xf8).contains(&b)
}

/// Appends the decoded `run` to `text` and empties it.
fn flush_run(run: &mut Vec<u8>, text: &mut String) {
	if !run.is_empty() {
		text.push_str(&jp_run(run));
		run.clear();
	}
}

/// Decodes a JP string whose chars are the font bytes (`frontend::Text::get`). A char above U+00FF is real Unicode (a PC
/// string) and stays as it is.
pub fn decode_jp(s: &str) -> RichText {
	let mut spans = Vec::new();
	let mut text = String::new();
	let mut run: Vec<u8> = Vec::new();
	for c in s.chars() {
		if c as u32 > 0xff {
			flush_run(&mut run, &mut text);
			text.push(c);
			continue;
		}
		let b = c as u8;
		if is_text(b) {
			run.push(b);
			continue;
		}
		flush_run(&mut run, &mut text);
		let piece = match (b, Btn::from_glyph(b)) {
			(0xfc, _) => {
				text.push_str(BLANK_FC);
				continue;
			}
			(1, _) => Span::Break,
			(0x0c, _) => Span::Mark(true),
			(0x08, _) => Span::Mark(false),
			(_, Some(btn)) => Span::Button(btn),
			// 0x0a, 0xf8..0xff and any other control byte show nothing.
			_ => continue,
		};
		if !text.is_empty() {
			spans.push(Span::Text(std::mem::take(&mut text)));
		}
		spans.push(piece);
	}
	flush_run(&mut run, &mut text);
	if !text.is_empty() {
		spans.push(Span::Text(text));
	}
	RichText(spans)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn s(bytes: &[u8]) -> String {
		bytes.iter().map(|&b| b as char).collect()
	}

	#[test]
	fn kana_controls_and_buttons() {
		// 0x11 Circle, "/", 0x10 Cross, " ", then a kana byte of the sheet table.
		let t = kana::Table::sheet();
		let a = (0x80u8..0xb8).find(|&b| t.high(b).is_some()).unwrap();
		let ka = t.high(a).unwrap().to_string();
		let r = decode_jp(&s(&[0x11, b'/', 0x10, b' ', a, 0x01, 0x0c, a, 0x08]));
		assert_eq!(
			r.0,
			vec![
				Span::Button(Btn::Circle),
				Span::Text("/".into()),
				Span::Button(Btn::Cross),
				Span::Text(format!(" {ka}")),
				Span::Break,
				Span::Mark(true),
				Span::Text(ka),
				Span::Mark(false),
			]
		);
	}

	#[test]
	fn drops_0a_and_high_controls_keeps_fc_blank() {
		let r = decode_jp(&s(&[b'A', 0x0a, b'B', 0xf8, 0xff, b'C', 0xfc, b'D', 0x1b, b'E']));
		assert_eq!(r.0, vec![Span::Text(format!("ABC{BLANK_FC}DE"))]);
		// 0x01 is the line break (review J1 m3).
		assert_eq!(decode_jp(&s(&[b'A', 0x01, b'B'])).0, vec![Span::Text("A".into()), Span::Break, Span::Text("B".into())]);
	}

	#[test]
	fn voicing_joins_inside_a_run() {
		// The dakuten byte joins the kana before it (one run), as the engine decodes a whole string.
		let t = kana::Table::sheet();
		let raw = [0x80u8, t.dakuten];
		assert_eq!(decode_jp(&s(&raw)).plain(), kana::decode_with(&raw, t, &mut |_| String::new()));
	}

	/// F2: the JP "[Circle]/[Cross] " lead folds to one button (Cross) and `plain` drops it with its "/"; a text without the pair
	/// (every PAL / USA text, a slash between words) is unchanged.
	#[test]
	fn either_button_lead_folds_and_plain_has_no_slash() {
		let t = kana::Table::sheet();
		let a = (0x80u8..0xb8).find(|&b| t.high(b).is_some()).unwrap();
		let ka = t.high(a).unwrap().to_string();
		let r = decode_jp(&s(&[0x11, b'/', 0x10, b' ', a]));
		assert_eq!(r.fold_alt().0, vec![Span::Button(Btn::Cross), Span::Text(format!(" {ka}"))]);
		assert_eq!(r.plain_on(true).trim(), ka);
		// Off the Japan disc nothing folds (review JP1 #2): the pair keeps its "/".
		assert_eq!(r.plain_on(false), r.plain_with(|_| String::new()));
		assert!(r.plain_on(false).contains('/'));
		// A pair without Cross keeps its first button.
		let tl = RichText(vec![Span::Button(Btn::L1), Span::Text(" / ".into()), Span::Button(Btn::R1), Span::Text(" x".into())]);
		assert_eq!(tl.fold_alt().0, vec![Span::Button(Btn::L1), Span::Text(" x".into())]);
		// PAL shapes: one button lead, a slash between words, a slash after a button with no button after it.
		for spans in [
			vec![Span::Button(Btn::Cross), Span::Text(" Equip".into())],
			vec![Span::Text("A/B".into()), Span::Button(Btn::Circle)],
			vec![Span::Button(Btn::Cross), Span::Text("/".into()), Span::Text("x".into())],
			vec![Span::Button(Btn::Cross), Span::Text("/x".into()), Span::Button(Btn::Circle)],
		] {
			let r = RichText(spans.clone());
			assert_eq!(r.fold_alt().0, spans);
			assert_eq!(r.plain_on(true), r.plain_with(|_| String::new()));
			assert_eq!(r.plain_on(false), r.plain_with(|_| String::new()));
		}
	}

	#[test]
	fn unicode_passes() {
		assert_eq!(decode_jp("Mouse \u{30e9}").plain(), "Mouse \u{30e9}");
	}
}
