//! [JA3a] Off-path proof: the pop-up with the text sink off draws the same quads as the code before JA3a (copied below verbatim).
use super::super::{AchPack, Def, Grade};
use super::*;

static DEFS: [Def; 2] = [
	Def { id: "a", name: "Short", desc: "d", grade: Grade::Gold, hidden: false, max: 0, platinum: false },
	Def { id: "b", name: "These are not the droids you're looking for at all", desc: "d", grade: Grade::Bronze, hidden: false, max: 0, platinum: false },
];

fn bits(q: &[Quad]) -> Vec<u32> {
	q.iter().flat_map(|q| [q.tex as u32].into_iter().chain(q.rect.iter().chain(&q.uv).chain(&q.colour).chain([&q.angle]).map(|f| f.to_bits())).chain([q.corners.is_some() as u32])).collect()
}

/// `panel` as it was before JA3a.
fn old_panel(out: &mut Vec<Quad>, w: f32, h: f32, entry: (&AchPack, usize), a: f32, slide: f32) {
	let (p, i) = entry;
	let d = &p.defs[i];
	let k = scale(h);
	let (pw, ph) = (420.0 * k, 80.0 * k);
	let x = w - pw - 18.0 * k + (1.0 - slide) * 60.0 * k;
	let y = 56.0 * k;
	let c = d.grade.colour();
	overlay::rect(out, [x - 2.0 * k, y - 2.0 * k, pw + 4.0 * k, ph + 4.0 * k], [c[0], c[1], c[2], 0.85 * a]);
	overlay::rect(out, [x, y, pw, ph], [0.04, 0.05, 0.08, 0.88 * a]);
	badge(out, p, i, true, [x + 8.0 * k, y + 8.0 * k, 64.0 * k], a);
	let tx = x + 84.0 * k;
	let avail = pw - 94.0 * k;
	overlay::text(out, "ACHIEVEMENT UNLOCKED", tx, y + 12.0 * k, 12.0 * k, [c[0], c[1], c[2], a]);
	let (lines, size) = name_lines(d.name, avail, 20.0 * k, 14.0 * k, 15.0 * k);
	let (top, label_y) = if lines.len() > 1 { (26.0, 62.0) } else { (30.0, 56.0) };
	for (n, l) in lines.iter().enumerate() {
		overlay::text(out, l, tx, y + top * k + n as f32 * size * 1.05, size, [1.0, 1.0, 1.0, a]);
	}
	let line = d.grade.label();
	overlay::text(out, line, tx, y + label_y * k, 11.0 * k, [0.75, 0.78, 0.85, a]);
}

#[test]
fn off_panel_is_the_old_panel() {
	let p = AchPack { game: "test", defs: &DEFS, read: |_| None, icons: None };
	for (w, h) in [(1280.0, 720.0), (1920.0, 1080.0), (3440.0, 1440.0)] {
		for i in 0..DEFS.len() {
			for (a, slide) in [(1.0, 1.0), (0.4, 0.3)] {
				let (mut new, mut old) = (Vec::new(), Vec::new());
				let mut t = Texts::with(false, w, h);
				panel(&mut new, w, h, (&p, i), a, slide, &mut t);
				old_panel(&mut old, w, h, (&p, i), a, slide);
				assert_eq!(bits(&new), bits(&old), "{w}x{h} entry {i}");
				assert!(t.lines().is_empty());
			}
		}
	}
}

#[test]
fn on_panel_moves_only_the_words() {
	let p = AchPack { game: "test", defs: &DEFS, read: |_| None, icons: None };
	let (mut on, mut old) = (Vec::new(), Vec::new());
	let mut t = Texts::with(true, 1920.0, 1080.0);
	panel(&mut on, 1920.0, 1080.0, (&p, 0), 1.0, 1.0, &mut t);
	old_panel(&mut old, 1920.0, 1080.0, (&p, 0), 1.0, 1.0);
	assert!(on.iter().all(|q| q.tex != overlay::FONT || q.uv[2] - q.uv[0] < 0.05), "no glyph quads, only the solid rects");
	assert!(on.len() < old.len());
	assert_eq!(t.lines().iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["ACHIEVEMENT UNLOCKED", "Short", "GOLD"]);
}

/// [b20 B3] The pop-up in each PAL language: the head line and the grade label are the language's words (UI-text sink), and the glyph path
/// draws a different picture per language.
#[test]
fn the_panel_speaks_each_pal_language() {
	use super::super::words;
	struct LangGuard; // [b21 L] the test language is reset also when an assert fails
	impl Drop for LangGuard {
		fn drop(&mut self) {
			super::super::words::set_test_lang(None);
		}
	}
	let _g = LangGuard;
	let p = AchPack { game: "test", defs: &DEFS, read: |_| None, icons: None };
	let mut seen: Vec<Vec<u32>> = Vec::new();
	for lang in 0..5 {
		words::set_test_lang(Some(lang));
		let (mut out, mut t) = (Vec::new(), Texts::with(true, 1920.0, 1080.0));
		panel(&mut out, 1920.0, 1080.0, (&p, 0), 1.0, 1.0, &mut t);
		let lines: Vec<&str> = t.lines().iter().map(|l| l.text.as_str()).collect();
		assert_eq!(lines.first().copied(), Some(words::toast_head(lang)), "lang {lang}");
		assert_eq!(lines.last().copied(), Some(Grade::Gold.label_in(lang)), "lang {lang} grade");
		let (mut g, mut off) = (Vec::new(), Texts::with(false, 1920.0, 1080.0));
		panel(&mut g, 1920.0, 1080.0, (&p, 0), 1.0, 1.0, &mut off);
		seen.push(bits(&g));
	}
	for i in 0..5 {
		for j in i + 1..5 {
			assert_ne!(seen[i], seen[j], "languages {i} and {j} draw the same pop-up");
		}
	}
}
