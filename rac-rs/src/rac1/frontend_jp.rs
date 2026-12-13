//! [JP] The classic front end's text on the R&C1 Japan disc (SCPS-15037) through the engine's fonts. The classic title menu, its
//! pages and the memory-card box (front mode 4, `Menu::draw_dialog`) draw the game's strings with the PAL-layout glyph sheet
//! (`Art::font`), which has no kana: retail's JP text bytes came out as jumbled Latin letters ("e eu lo (PS2)Qo"). On JP the host
//! opens a SINK around those draws (`begin` / `take`, main thread only): `frontend::fit_text` hands each string here instead of
//! drawing glyph quads, `help::width` / `help::wrap`, `frontend_lines::width` and the box's wrap measure with the engine's face, and
//! the host turns the runs into UI text (`to_prims`: Barlow with the Noto Sans JP kana fallback, button bytes as inline chips),
//! placed where the glyph quads would have been (same rectangles, same 4:3 widening). The panels stay the classic quads. PAL and USA
//! never open the sink, so nothing changes there. Why the engine fonts and not the kana rows of the JP sheet: the PC side rebuilds a
//! PAL-layout 256x128 sheet without the kana rows and the JP glyph table of the kana is not decoded; the kana decoder and the font
//! fallback the modern pages already use cover every kana of the sheet.
use crate::retail::menu_model::text::{Btn, Span};
use crate::retail::menu_model::text_jp::decode_jp;
use rac_engine::ui::font::FontMeasure;
use rac_engine::ui::kit::text::{kata, NO_LINE_END};
use rac_engine::ui::kit::{Scale, TextMeasure};
use rac_engine::ui::prim::{Align, FontRole, Prim, Rgba, TextRun};
use std::cell::RefCell;

/// The em of the engine face in classic pixels (512x448 space): the PS2 glyph cell is 16 px, a kana then stands ~13 px tall.
pub const EM: f32 = 16.0;
const ROLE: FontRole = FontRole::Medium;
/// Marks a string this module already decoded (`wrap`'s lines go back through `fit_text` / `help::width`).
const DONE: char = '\u{F8FF}';
/// `frontend::fit_text`'s colour gain (bytes over 128).
const TEXT_GAIN: f32 = 255.0 / 128.0;

/// One string to draw: centre and fit width in window pixels before the 4:3 widening, em and shadow offset in window pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
	pub centre: [f32; 2],
	pub max_w: f32,
	pub em: f32,
	pub shadow: f32,
	pub text: String,
	pub colour: [f32; 4],
}

thread_local! {
	static SINK: RefCell<Option<Vec<Run>>> = const { RefCell::new(None) };
}

/// Opens the sink for the draws that follow when the running disc is the Japan one and the UI pass can draw; true = opened.
pub fn begin() -> bool {
	open(crate::retail::disc::jp() && !rac_engine::ui::gpu::refused())
}

fn open(on: bool) -> bool {
	SINK.with(|s| *s.borrow_mut() = on.then(Vec::new));
	on
}

/// Closes the sink: the runs captured since `begin` (none when it was not opened).
pub fn take() -> Vec<Run> {
	SINK.with(|s| s.borrow_mut().take().unwrap_or_default())
}

/// Is a sink open on this thread?
pub fn active() -> bool {
	SINK.with(|s| s.borrow().is_some())
}

/// A button byte as the inline chip of the title's hint bar (device, glyph set; the menu layout of a pad).
fn chip_now(b: Btn) -> String {
	use crate::modern_menu::{btn_text, look, title_host};
	let style = btn_text::Style { device: title_host::device(), glyphs: look::glyph_set(), menu: true };
	btn_text::chip(b, style, &btn_text::play_key)
}

/// The lines of `s` (font bytes, split at the break byte 1), decoded: kana as Unicode, buttons as chips, marks dropped.
fn lines_of(s: &str, chip: &dyn Fn(Btn) -> String) -> Vec<String> {
	if let Some(d) = s.strip_prefix(DONE) {
		return vec![d.to_string()];
	}
	let mut out = vec![String::new()];
	for sp in decode_jp(s).0 {
		let last = out.last_mut().expect("never empty");
		match sp {
			Span::Text(t) => last.push_str(&t),
			Span::Button(b) => last.push_str(&chip(b)),
			Span::Break => out.push(String::new()),
			Span::Mark(_) => {}
		}
	}
	out
}

/// `s` as one line (breaks as spaces, as `fit_text` draws a single line).
fn one_line(s: &str, chip: &dyn Fn(Btn) -> String) -> String {
	lines_of(s, chip).join(" ")
}

fn measure(t: &str) -> f32 {
	FontMeasure.width(ROLE, EM, t)
}

/// Width of `s` in classic pixels at scale 1 (`help::width` while the sink is open).
pub fn width(s: &str) -> f32 {
	measure(&one_line(s, &chip_now))
}

/// `s` wrapped to `max` classic pixels (`help::wrap` and the box's wrap while the sink is open); the lines carry the decoded mark.
pub fn wrap(s: &str, max: f32) -> Vec<String> {
	wrap_with(s, max, &chip_now, &measure).into_iter().map(|l| if l.is_empty() { l } else { format!("{DONE}{l}") }).collect()
}

/// Characters a Japanese line does not start with (small kana, prolonged sound mark, closing punctuation): they stay on the line before.
fn no_start(c: char) -> bool {
	"、。，．・ー」』）】！？…ぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮ,.!?)".contains(c)
}

/// The units a line may break between: a chip, an ASCII word, a space, any other character.
fn units(s: &str) -> Vec<String> {
	let (open, close) = (rac_engine::ui::inline::OPEN, rac_engine::ui::inline::CLOSE);
	let mut out: Vec<String> = Vec::new();
	let mut in_chip = false;
	for c in s.chars() {
		let word = c.is_ascii() && c != ' ';
		// A katakana word ("メモリーカード") and a unit after an opening bracket stay whole, like an ASCII word (the engine's rules).
		let joins = |p: char| (word && p.is_ascii() && p != ' ' && p != close) || (kata(c) && kata(p)) || (c != ' ' && NO_LINE_END.contains(p));
		let glue = in_chip || (c != open && out.last().is_some_and(|u| u.chars().last().is_some_and(joins) && !u.starts_with(open)));
		match out.last_mut() {
			Some(u) if glue => u.push(c),
			_ => out.push(c.to_string()),
		}
		if c == open {
			in_chip = true;
		} else if c == close {
			in_chip = false;
		}
	}
	out
}

/// The wrap: paragraphs at the break byte, then units added while the line fits `max` (a unit that may not start a line stays).
pub(crate) fn wrap_with(s: &str, max: f32, chip: &dyn Fn(Btn) -> String, w: &dyn Fn(&str) -> f32) -> Vec<String> {
	let mut out = Vec::new();
	for para in lines_of(s, chip) {
		let mut line = String::new();
		for u in units(&para) {
			if line.is_empty() && u == " " {
				continue;
			}
			let cand = format!("{line}{u}");
			let head = u.chars().next().is_some_and(no_start);
			if line.is_empty() || head || w(&cand) <= max {
				line = cand;
			} else {
				out.push(line.trim_end().to_string());
				line = if u == " " { String::new() } else { u };
			}
		}
		out.push(line.trim_end().to_string());
	}
	out
}

/// `frontend::fit_text` on JP: records `s` fitted into `r` (classic pixels, scale `k`, offset `ox`) like the glyph quads would be (centred,
/// shrunk to the width, at most 1.5x, black shadow 2 px down-right). False when no sink is open: the caller draws the glyphs.
pub(crate) fn capture(s: &str, r: [f32; 4], k: f32, ox: f32, colour: [f32; 4]) -> bool {
	if !active() {
		return false;
	}
	let text = one_line(s, &chip_now);
	if let Some(run) = fit(&text, measure(&text), r, k, ox, colour) {
		SINK.with(|sink| sink.borrow_mut().as_mut().map(|v| v.push(run)));
	}
	true
}

/// The run of a decoded line of width `w` (classic pixels at scale 1) in `r`; None for an empty line.
fn fit(text: &str, w: f32, r: [f32; 4], k: f32, ox: f32, colour: [f32; 4]) -> Option<Run> {
	if w <= 0.0 || text.trim().is_empty() {
		return None;
	}
	let scale = (r[2] / w).min(r[3] / 16.0).min(1.5);
	let colour = [colour[0] * TEXT_GAIN, colour[1] * TEXT_GAIN, colour[2] * TEXT_GAIN, colour[3]];
	Some(Run { centre: [ox + (r[0] + r[2] / 2.0) * k, (r[1] + r[3] / 2.0) * k], max_w: (w * scale).max(r[2]) * k, em: EM * scale * k, shadow: 2.0 * scale * k, text: text.to_string(), colour })
}

fn rgba(c: [f32; 4], dim: f32) -> Rgba {
	let b = |v: f32| (v.clamp(0.0, 1.0) * dim * 255.0).round() as u8;
	Rgba::rgba(b(c[0]), b(c[1]), b(c[2]), c[3].clamp(0.0, 1.0))
}

/// The runs as UI text in design units for a window `win`, widened about its centre by `sx` like the classic quads (1 = not), the
/// colour times `dim` (the scene's fade to black over the menu): shadow first, then the text.
pub fn to_prims(runs: &[Run], win: (f32, f32), sx: f32, dim: f32) -> Vec<Prim> {
	let sc = Scale::fit(win.0 as u32, win.1 as u32);
	let mut out = Vec::with_capacity(runs.len() * 2);
	for r in runs {
		let (x, y) = sc.to_design(win.0 * 0.5 + (r.centre[0] - win.0 * 0.5) * sx, r.centre[1]);
		let (px, max_w, sh) = (r.em / sc.s, r.max_w * sx / sc.s, r.shadow / sc.s);
		let run = |dx: f32, colour: Rgba| Prim::Text(TextRun { x: x + dx, y: y + dx, role: ROLE, px, colour, align: Align::Center, max_w, track: 0.0, text: r.text.clone() });
		out.push(run(sh, rgba([0.0, 0.0, 0.0, r.colour[3]], 1.0)));
		out.push(run(0.0, rgba(r.colour, dim)));
	}
	out
}

#[cfg(test)]
mod tests {
	use super::*;

	fn kana(b: u8) -> char {
		rac_engine::text::kana::Table::sheet().high(b).expect("sheet byte")
	}

	fn raw(bytes: &[u8]) -> String {
		bytes.iter().map(|&b| b as char).collect()
	}

	fn no_chip(b: Btn) -> String {
		format!("<{}>", b.label())
	}

	/// 10 px a character, as a fixed-advance face.
	fn w10(s: &str) -> f32 {
		s.chars().count() as f32 * 10.0
	}

	#[test]
	fn kana_bytes_decode_to_unicode_lines_split_at_the_break_byte() {
		let (a, b) = (kana(0x80), kana(0x81));
		assert!(a as u32 > 0xff && b as u32 > 0xff, "the sheet's high bytes are kana: {a} {b}");
		assert_eq!(lines_of(&raw(&[0x80, 0x01, 0x81]), &no_chip), vec![a.to_string(), b.to_string()]);
		assert_eq!(one_line(&raw(&[0x80, 0x01, 0x81]), &no_chip), format!("{a} {b}"));
		assert_eq!(one_line(&raw(&[0x0c, b'A', 0x08]), &no_chip), "A", "highlight marks dropped");
		let btn = Btn::from_glyph(0x10).expect("0x10 is a button byte");
		assert_eq!(one_line(&raw(&[0x10, 0x80]), &no_chip), format!("<{}>{a}", btn.label()), "a button byte becomes the chip");
		assert_eq!(lines_of(&format!("{DONE}{a}x"), &no_chip), vec![format!("{a}x")], "an already decoded line passes as it is");
	}

	#[test]
	fn the_wrap_breaks_kana_anywhere_keeps_ascii_words_and_small_kana() {
		let bytes: Vec<u8> = (0x80u8..0xf0).filter(|&b| !no_start(kana(b)) && !kata(kana(b))).take(6).collect();
		let k: Vec<char> = bytes.iter().map(|&b| kana(b)).collect();
		let s: String = raw(&bytes);
		let lines = wrap_with(&s, 40.0, &no_chip, &w10);
		assert_eq!(lines, vec![k[..4].iter().collect::<String>(), k[4..].iter().collect::<String>()]);
		assert_eq!(wrap_with("ab cd ef", 50.0, &no_chip, &w10), vec!["ab cd", "ef"], "ASCII words stay whole, spaces break");
		assert_eq!(wrap_with(&raw(&[bytes[0], 0x01, 0x01, bytes[1]]), 100.0, &no_chip, &w10), vec![k[0].to_string(), String::new(), k[1].to_string()], "two breaks = a blank line (the box's two bodies)");
		let small = format!("{DONE}{}{}{}{}っ", k[0], k[1], k[2], k[3]);
		assert_eq!(wrap_with(&small, 40.0, &no_chip, &w10), vec![format!("{}{}{}{}っ", k[0], k[1], k[2], k[3])], "a small tsu never starts a line");
	}

	/// The tour picture's card box ("メモリーカー" / "ド(PS2)には、"): a katakana word and "(PS2)" stay whole.
	#[test]
	fn katakana_words_and_brackets_stay_whole() {
		let s = format!("{DONE}メモリーカードさしこみぐち1の、メモリーカード(PS2)には、");
		assert_eq!(wrap_with(&s, 210.0, &no_chip, &w10), vec!["メモリーカードさしこみぐち1の、", "メモリーカード(PS2)には、"]);
		assert_eq!(wrap_with(&format!("{DONE}あいう「ラチェット"), 60.0, &no_chip, &w10), vec!["あいう", "「ラチェット"], "no break after 「");
	}

	#[test]
	fn a_chip_is_one_unit() {
		let chip = format!("{}Kx{}", rac_engine::ui::inline::OPEN, rac_engine::ui::inline::CLOSE);
		let u = units(&format!("{chip}ab"));
		assert_eq!(u, vec![chip.clone(), "ab".to_string()]);
	}

	#[test]
	fn capture_only_with_an_open_sink_and_where_fit_text_would_draw() {
		let _ = take();
		assert!(!capture("x", [0.0; 4], 1.0, 0.0, [1.0; 4]), "no sink: the caller draws");
		assert!(open(true));
		let run = fit("AB", 20.0, [100.0, 50.0, 40.0, 16.0], 2.0, 10.0, [0.5, 0.25, 0.0, 1.0]).expect("a run");
		assert_eq!(run.centre, [10.0 + 120.0 * 2.0, 58.0 * 2.0]);
		assert_eq!(run.em, EM * 1.0 * 2.0, "16 px high rect: scale 1");
		assert!((run.colour[0] - 0.5 * TEXT_GAIN).abs() < 1e-6 && run.colour[3] == 1.0);
		let wide = fit("AB", 100.0, [0.0, 0.0, 50.0, 16.0], 1.0, 0.0, [1.0; 4]).expect("a run");
		assert_eq!(wide.em, EM * 0.5, "too wide: shrunk to the width");
		assert_eq!(fit(" ", 5.0, [0.0, 0.0, 50.0, 16.0], 1.0, 0.0, [1.0; 4]), None);
		assert!(capture(&raw(&[0x80]), [0.0, 0.0, 50.0, 16.0], 1.0, 0.0, [1.0; 4]));
		assert!(active());
		let got = take();
		assert_eq!(got.len(), 1);
		assert_eq!(got[0].text, kana(0x80).to_string());
		assert!(!active() && take().is_empty(), "take closes the sink");
	}

	#[test]
	fn prims_sit_where_the_widened_quads_would() {
		let run = Run { centre: [640.0 + 100.0, 360.0], max_w: 200.0, em: 16.0, shadow: 2.0, text: "A".into(), colour: [1.0, 1.0, 1.0, 1.0] };
		let p = to_prims(&[run], (1280.0, 720.0), 1.5, 0.5);
		assert_eq!(p.len(), 2, "shadow + text");
		let Prim::Text(t) = &p[1] else { panic!("text") };
		assert_eq!((t.x, t.y, t.px, t.max_w), (640.0 + 150.0, 360.0, 16.0, 300.0));
		assert_eq!((t.colour.r, t.align), (128, Align::Center), "dimmed by the fade");
		let Prim::Text(s) = &p[0] else { panic!("shadow") };
		assert_eq!((s.x, s.y, s.colour.r), (t.x + 2.0, t.y + 2.0, 0));
	}
}
