//! Text measuring for the kit's layout. The kit never owns a font: stage S2's font implements `TextMeasure`, the S1 tests use
//! `FixedAdvance`. Wrapping is done here (greedy, at spaces) so a renderer only draws single lines.
use crate::ui::prim::FontRole;

pub trait TextMeasure {
	/// Advance width of `text` at `px` design units in the face of `role` (no letter spacing).
	fn width(&self, role: FontRole, px: f32, text: &str) -> f32;
	/// [b107 RVX3-F1] Some(id) when this measure's answers never change during the run (the bundled font set): pages measured by it
	/// may be memoized (`page_memo.rs`); a measure with answers of its own needs an id of its own. None (default) = never memoized.
	fn memo_key(&self) -> Option<u32> {
		None
	}
	/// [b128 J m1] The characters the renderer puts letter spacing after: those of the text as DRAWN (a measure that translates the
	/// text, `FontMeasure` on the Japanese disc, counts the Japanese characters; the `KEEP` marker is not drawn).
	fn drawn_chars(&self, text: &str) -> usize {
		text.chars().filter(|&c| c != crate::ui::ja::KEEP).count()
	}
}

/// Every character is `.0` em wide (tests).
pub struct FixedAdvance(pub f32);

impl TextMeasure for FixedAdvance {
	fn width(&self, role: FontRole, px: f32, text: &str) -> f32 {
		if crate::ui::inline::has(text) {
			return crate::ui::inline::width(self, role, px, text);
		}
		text.chars().filter(|&c| c != crate::ui::ja::KEEP).count() as f32 * self.0 * px // the KEEP marker is not drawn (b128 J n1)
	}
}

/// Width of a run with letter spacing `track` (em) between its characters.
pub fn run_width(m: &dyn TextMeasure, role: FontRole, px: f32, text: &str, track: f32) -> f32 {
	m.width(role, px, text) + track * px * m.drawn_chars(text) as f32
}

/// The mockup's `text-transform: uppercase` (German sharp s becomes SS, accepted).
pub fn upper(s: &str) -> String {
	s.to_uppercase()
}

/// Characters a line never starts with (Japanese closing marks, small kana, the long-vowel mark): they hang on the line before.
pub const NO_LINE_START: &str = "、。，．・：；？！ー）」』】〕〉》’”…‥ぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮヵヶ),.:;!?]";

/// Characters a line never ends with (opening brackets): the unit after them joins them.
pub const NO_LINE_END: &str = "「『（【〔〈《‘“([";

/// Katakana and the long-vowel mark (full and half width): a run of them is one word ("メモリーカード" never splits while it fits).
pub fn kata(c: char) -> bool {
	matches!(c as u32, 0x30a1..=0x30fa | 0x30fc..=0x30ff | 0xff66..=0xff9f)
}

/// Hiragana, katakana and the long-vowel mark: the counter after a number ("3こ", "12ボルト") stays with it (a line never breaks
/// between the digits and their counter).
fn kana(c: char) -> bool {
	matches!(c as u32, 0x3041..=0x3096 | 0x30a1..=0x30fa | 0x30fc | 0xff66..=0xff9f)
}

/// Japanese (CJK) text: a character in the CJK punctuation, kana, ideograph or full-width blocks.
fn cjk(c: char) -> bool {
	matches!(c as u32, 0x3000..=0x30ff | 0x3400..=0x9fff | 0xff00..=0xffef)
}

/// Does `s` hold a Japanese (CJK) character? The packs' space-only wraps keep their old path when it does not (PAL / USA unchanged).
pub fn has_cjk(s: &str) -> bool {
	s.chars().any(cjk)
}

/// `text` over at most two lines (`wrap_with`'s first line, then the rest of the text unbroken; the renderer squeezes it if still too
/// wide): the packs' two-line rows for text with Japanese characters, which breaks between characters (`NO_LINE_START` hangs).
pub fn two_lines_with(text: &str, max_w: f32, width: impl Fn(&str) -> f32) -> Vec<String> {
	let text = &*crate::ui::ja::tr(text); // Japanese disc: split the Japanese words (`ui::ja`)
	let mut lines = wrap_with(text, max_w, width);
	if lines.len() > 1 {
		// `wrap_with` keeps every non-blank character in order: the rest starts after the first line's non-blank characters.
		let skip = |c: char| c.is_whitespace() || c == crate::ui::ja::KEEP; // the markers `wrap_with` put in are not text (m1)
		let mut n = lines[0].chars().filter(|&c| !skip(c)).count();
		let at = text.char_indices().find(|&(_, c)| !skip(c) && if n == 0 { true } else { n -= 1; false }).map_or(text.len(), |(i, _)| i);
		lines.truncate(1);
		let rest = text[at..].trim();
		if !rest.is_empty() {
			let kept = text.contains(crate::ui::ja::KEEP) && !rest.starts_with(crate::ui::ja::KEEP);
			lines.push(if kept { format!("{}{rest}", crate::ui::ja::KEEP) } else { rest.to_string() }); // a kept text stays kept (JP4 #7)
		}
	}
	lines
}

/// `t` with an ellipsis, its last words dropped until `fits` (a text without spaces stays whole, except a Japanese one: it loses
/// characters from its end); the detail panels' cut of their last kept line.
pub fn ellipsize(t: &str, fits: impl Fn(&str) -> bool) -> String {
	let t = &*crate::ui::ja::tr(t); // Japanese disc: cut the Japanese words (`ui::ja`)
	let mut t = t.trim_end().to_string();
	loop {
		let cut = format!("{t}\u{2026}");
		let spaced = t.contains(' ');
		if fits(&cut) || !(spaced || (has_cjk(&t) && t.chars().count() > 1)) {
			return cut;
		}
		if spaced {
			t.truncate(t.rfind(' ').unwrap_or(0));
		} else {
			t.pop();
		}
		t.truncate(t.trim_end().len());
	}
}

/// The units of `run` a line may break between: single characters, except a katakana run and an ASCII letter / digit run (one
/// unit each; a digit joins the kana after it, the counter: "3こ"), an inline chip (`inline::OPEN` .. `CLOSE`) whole, and an opening bracket (`NO_LINE_END`) joined to the unit after it.
fn units(run: &str) -> Vec<&str> {
	use crate::ui::inline::{CLOSE, OPEN};
	let mut out: Vec<(usize, usize)> = Vec::new();
	let (mut chip, mut prev) = (None, None::<char>);
	let add = |out: &mut Vec<(usize, usize)>, a: usize, b: usize, glue: bool| match out.last_mut() {
		Some(u) if glue && u.1 == a => u.1 = b,
		_ => out.push((a, b)),
	};
	for (i, c) in run.char_indices() {
		match chip {
			Some((s, glue)) if c == CLOSE => {
				add(&mut out, s, i + c.len_utf8(), glue);
				chip = None;
				prev = Some(c);
			}
			Some(_) => {}
			None if c == OPEN => chip = Some((i, prev.is_some_and(|p| NO_LINE_END.contains(p)))),
			None => {
				let glue = prev.is_some_and(|p| (kata(p) && kata(c)) || (p.is_ascii_alphanumeric() && c.is_ascii_alphanumeric()) || (p.is_ascii_digit() && kana(c)) || NO_LINE_END.contains(p));
				add(&mut out, i, i + c.len_utf8(), glue);
				prev = Some(c);
			}
		}
	}
	if let Some((s, glue)) = chip {
		add(&mut out, s, run.len(), glue);
	}
	out.into_iter().map(|(a, b)| &run[a..b]).collect()
}

/// `u` as single characters when it is wider than a line on its own (a long katakana word), else whole; a chip stays whole.
fn pieces<'a>(u: &'a str, max_w: f32, width: &impl Fn(&str) -> f32) -> Vec<&'a str> {
	if u.starts_with(crate::ui::inline::OPEN) || u.chars().nth(1).is_none() || width(u) <= max_w {
		return vec![u];
	}
	u.char_indices().map(|(i, c)| &u[i..i + c.len_utf8()]).collect()
}

/// Greedy word wrap with any width function (`wrap` for a `TextMeasure`): lines no wider than `max_w`; explicit `\n` breaks; empty
/// lines dropped. A word wider than `max_w` stays on a line of its own, except a run with Japanese characters (Japanese has no
/// spaces): it breaks between characters (inline chips whole), never before a `NO_LINE_START` character.
pub fn wrap_with(text: &str, max_w: f32, width: impl Fn(&str) -> f32) -> Vec<String> {
	let text = &*crate::ui::ja::tr(text); // Japanese disc: wrap the Japanese words (`ui::ja`)
	let kept = text.contains(crate::ui::ja::KEEP);
	let mut lines = Vec::new();
	for para in text.split('\n') {
		let mut cur = String::new();
		for word in para.split_whitespace() {
			// The word goes on the line in place (no new String per word); a line that got too wide gives it back.
			let keep = cur.len();
			if keep > 0 {
				cur.push(' ');
			}
			cur.push_str(word);
			if keep > 0 && width(&cur) > max_w {
				cur.truncate(keep);
				lines.push(std::mem::replace(&mut cur, word.to_string()));
			}
			if !cur.contains(' ') && cur.chars().any(cjk) && width(&cur) > max_w {
				let run = std::mem::take(&mut cur);
				for u in units(&run).into_iter().flat_map(|u| pieces(u, max_w, &width)) {
					let keep = cur.len();
					cur.push_str(u);
					let hangs = u.chars().next().is_some_and(|c| NO_LINE_START.contains(c));
					if keep > 0 && !hangs && width(&cur) > max_w {
						cur.truncate(keep);
						lines.push(std::mem::replace(&mut cur, u.to_string()));
					}
				}
			}
		}
		if !cur.is_empty() {
			lines.push(cur);
		}
	}
	if kept {
		// review JP4 #7: every line of a kept text stays kept (a later line would be translated again at measure and draw)
		for l in lines.iter_mut().filter(|l| !l.starts_with(crate::ui::ja::KEEP)) {
			l.insert(0, crate::ui::ja::KEEP);
		}
	}
	lines
}

/// Greedy word wrap into lines no wider than `max_w` (`wrap_with`: a single word wider than `max_w` stays on a line of its own,
/// Japanese runs break between characters). Explicit `\n` breaks. An empty text gives no lines.
pub fn wrap(m: &dyn TextMeasure, role: FontRole, px: f32, text: &str, max_w: f32) -> Vec<String> {
	wrap_with(text, max_w, |s| m.width(role, px, s))
}

#[cfg(test)]
mod wrap_jp_tests {
	use super::wrap_with;

	/// Review JP4 #7: every wrapped line of a kept text keeps its marker.
	#[test]
	fn kept_text_stays_kept_on_every_line() {
		let w = |t: &str| t.chars().filter(|c| *c != crate::ui::ja::KEEP).count() as f32 * 10.0;
		let k = format!("{}aa bb cc", crate::ui::ja::KEEP);
		let l = wrap_with(&k, 50.0, w);
		assert_eq!(l.len(), 2, "{l:?}");
		assert!(l.iter().all(|s| s.starts_with(crate::ui::ja::KEEP)), "{l:?}");
	}

	/// Review B16 m1: a KEEP marker only in the middle of the text loses no character in the second line.
	#[test]
	fn two_lines_keep_in_the_middle_loses_nothing() {
		let w = |t: &str| t.chars().filter(|c| *c != crate::ui::ja::KEEP).count() as f32 * 10.0;
		let k = crate::ui::ja::KEEP;
		let l = super::two_lines_with(&format!("ab{k}AB CD"), 45.0, w);
		let plain: String = l.iter().flat_map(|s| s.chars()).filter(|c| *c != k && !c.is_whitespace()).collect();
		assert_eq!(plain, "abABCD", "{l:?}");
		assert!(l.len() == 2 && l[1].ends_with("CD"), "{l:?}");
		// no marker: unchanged
		assert_eq!(super::two_lines_with("aa bb cc", 50.0, w), vec!["aa bb", "cc"]);
	}

	#[test]
	fn japanese_breaks_between_characters_latin_words_stay_whole() {
		let w = |t: &str| t.chars().count() as f32 * 10.0;
		assert_eq!(wrap_with("あいうえおかきくけこ。", 50.0, w), vec!["あいうえお", "かきくけこ。"]);
		assert_eq!(wrap_with("あいうえお、かきく", 50.0, w), vec!["あいうえお、", "かきく"]);
		assert_eq!(wrap_with("aa bb cc\ndd", 50.0, w), vec!["aa bb", "cc", "dd"]);
		assert_eq!(wrap_with("abcdefghij", 50.0, w), vec!["abcdefghij"], "a Latin word wider than the box stays whole");
		let chip = format!("あい{}X{}うえお", crate::ui::inline::OPEN, crate::ui::inline::CLOSE);
		let l = wrap_with(&chip, 50.0, w);
		assert!(l.iter().all(|s| s.matches(crate::ui::inline::OPEN).count() == s.matches(crate::ui::inline::CLOSE).count()), "{l:?}");
	}

	#[test]
	fn two_lines_keep_the_rest_whole_and_hang_closing_marks() {
		use super::{has_cjk, two_lines_with};
		let w = |t: &str| t.chars().count() as f32 * 10.0;
		assert!(has_cjk("弾薬") && !has_cjk("Ammo, Bolts \u{2026}"));
		assert_eq!(two_lines_with("補充：ブラスター、ボムグローブ、パイロシター", 80.0, w), vec!["補充：ブラスター、", "ボムグローブ、パイロシター"]);
		assert_eq!(two_lines_with("補充：ABC 弾薬", 60.0, w), vec!["補充：ABC", "弾薬"]);
		assert_eq!(two_lines_with("あいう", 80.0, w), vec!["あいう"]);
		assert!(two_lines_with("ああああああああああ", 50.0, w).iter().all(|l| !l.is_empty()));
	}

	/// The R&C1 JP card box (tour picture: "メモリーカー" / "ド(PS2)には、"): a katakana word, "PS2" and the brackets never split.
	#[test]
	fn card_box_line_keeps_katakana_words_and_brackets_whole() {
		use super::{kata, wrap_with, NO_LINE_START};
		let w = |t: &str| t.chars().count() as f32 * 10.0;
		let s = "メモリーカードさしこみぐち1の、メモリーカード(PS2)には、";
		assert_eq!(wrap_with(s, 210.0, w), vec!["メモリーカードさしこみぐち1の、", "メモリーカード(PS2)には、"]);
		for max in (80..=400).step_by(10) {
			let l = wrap_with(s, max as f32, w);
			assert_eq!(l.concat(), s, "{l:?}");
			for p in l.windows(2) {
				let (a, b) = (p[0].chars().last().unwrap(), p[1].chars().next().unwrap());
				assert!(!(kata(a) && kata(b)) && !(a.is_ascii_alphanumeric() && b.is_ascii_alphanumeric()), "split word at {max}: {l:?}");
				assert!(a != '(' && !NO_LINE_START.contains(b), "bracket / closing mark at {max}: {l:?}");
			}
		}
		// A katakana word wider than the line alone still breaks between its characters.
		assert_eq!(wrap_with("メモリーカード", 40.0, w), vec!["メモリー", "カード"]);
	}

	/// [b22 B] The vendor's "ほか 3こ" tail ("and 3 more"): a cut never falls between the count and its counter, at any box width that
	/// holds the pair (`units` glues a digit run to the kana after it), also behind a list of names.
	#[test]
	fn a_count_and_its_counter_are_never_cut_apart() {
		use super::two_lines_with;
		let w = |t: &str| t.chars().count() as f32 * 10.0;
		for s in ["ほか 3こ", "ほか 12こ", "Zeta Gun、Plasma Coil、ほか 3こ", "ほか 3ボルト"] {
			for max in (40..=300).step_by(5) {
				for l in [wrap_with(s, max as f32, w), two_lines_with(s, max as f32, w)] {
					for p in l.windows(2) {
						let (a, b) = (p[0].chars().last().unwrap(), p[1].chars().next().unwrap());
						assert!(!(a.is_ascii_digit() && super::kana(b)), "{s:?} cut between the count and its counter at {max}: {l:?}");
					}
				}
			}
		}
		// the glue is real: a box wider than the pair but narrower than the whole word still keeps "3こ" together
		assert_eq!(wrap_with("あいう3こ", 40.0, w), vec!["あいう", "3こ"]);
	}

	/// [b21 M] The Options hint / note strings of the JP tables (words kept apart by half-width spaces): a text that fits is ONE line,
	/// a longer one breaks only at its own spaces (never inside "みる") while every word fits, at every box width.
	#[test]
	fn short_japanese_hints_stay_on_one_line_or_break_at_their_spaces() {
		let w = |t: &str| t.chars().map(|c| if c == ' ' { 5.0 } else { 18.0 }).sum::<f32>();
		let hints = [
			"うしろの ゲームがめんを みる",
			"うしろの ゲームを みる",
			"ゲームを みる",
			"デフォルトに もどす",
			"タブ きりかえ",
			"ほとんどの エフェクトは エンハンスド ライティングが ひつようです",
		];
		for s in hints {
			for max in (60..=700).step_by(4) {
				let max = max as f32;
				let l = wrap_with(s, max, w);
				if w(s) <= max {
					assert_eq!(l, vec![s.to_string()], "{s} fits at {max}: one line");
				}
				let longest = s.split(' ').map(w).fold(0.0, f32::max);
				if longest <= max {
					assert_eq!(l.join(" "), s, "{s} at {max}: a break only at a space, got {l:?}");
					assert!(l.iter().all(|x| w(x) <= max), "{s} at {max}: {l:?}");
				}
			}
		}
	}

	/// [b21 M] The PAL / USA text wrap is exactly the greedy word wrap it was (English hints at box widths).
	#[test]
	fn english_hint_wrap_is_unchanged() {
		let w = |t: &str| t.chars().count() as f32 * 10.0;
		assert_eq!(wrap_with("Look at the game behind", 100.0, w), vec!["Look at", "the game", "behind"]);
		assert_eq!(wrap_with("Look at the game behind", 130.0, w), vec!["Look at the", "game behind"]);
		assert_eq!(wrap_with("Look at the game behind", 240.0, w), vec!["Look at the game behind"]);
		assert_eq!(wrap_with("Most effects need Enhanced lighting", 180.0, w), vec!["Most effects need", "Enhanced lighting"]);
	}

	/// The cut before `ellipsize` (detail panels): kept to prove Latin text gives the same line.
	fn old_cut(t: &str, fits: impl Fn(&str) -> bool) -> String {
		let mut t = t.trim_end().to_string();
		loop {
			let cut = format!("{t}\u{2026}");
			if fits(&cut) || !t.contains(' ') {
				return cut;
			}
			t.truncate(t.rfind(' ').unwrap_or(0));
			t.truncate(t.trim_end().len());
		}
	}

	#[test]
	fn ellipsize_cuts_japanese_by_characters_and_keeps_latin_as_before() {
		use super::ellipsize;
		for max in [0.0, 30.0, 60.0, 90.0, 200.0] {
			let fits = |t: &str| t.chars().count() as f32 * 10.0 <= max;
			for s in ["Fast travel between planets  ", "Supercalifragilistic", "a b", "", "Graphics: High quality shadows"] {
				assert_eq!(ellipsize(s, fits), old_cut(s, fits), "{s:?} at {max}");
			}
		}
		let fits = |t: &str| t.chars().count() as f32 * 10.0 <= 60.0;
		assert_eq!(ellipsize("ゲームを中断してタイトルに戻ります", fits), "ゲームを中\u{2026}");
		assert_eq!(ellipsize("あ", |_| false), "あ\u{2026}");
	}

	/// [b128 J m1] The letter spacing counts the characters DRAWN: a measure that translates (the Japanese disc) says how many; PAL / USA
	/// (the default count) are unchanged; [n1] the KEEP marker is not a drawn character.
	#[test]
	fn run_width_tracks_the_drawn_characters() {
		use super::{run_width, FixedAdvance, TextMeasure};
		use crate::ui::prim::FontRole;
		struct Ja; // "Display" is drawn as 4 characters
		impl TextMeasure for Ja {
			fn width(&self, _: FontRole, px: f32, _: &str) -> f32 {
				4.0 * 0.5 * px
			}
			fn drawn_chars(&self, _: &str) -> usize {
				4
			}
		}
		let en = FixedAdvance(0.5);
		assert_eq!(run_width(&en, FontRole::Condensed, 20.0, "Display", 0.1), 7.0 * 0.5 * 20.0 + 0.1 * 20.0 * 7.0);
		assert_eq!(run_width(&Ja, FontRole::Condensed, 20.0, "Display", 0.1), 4.0 * 0.5 * 20.0 + 0.1 * 20.0 * 4.0);
		let k = crate::ui::ja::KEEP;
		assert_eq!(run_width(&en, FontRole::Condensed, 20.0, &format!("{k}Tab"), 0.1), run_width(&en, FontRole::Condensed, 20.0, "Tab", 0.1));
	}
}
