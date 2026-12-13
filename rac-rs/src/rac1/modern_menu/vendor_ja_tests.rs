//! [JP b21 V3] The class test of the vendor text on the Japanese disc: every line the modern vendor page composes (the row subs, the
//! Buy all ammo card, the prompt's Total, the "Refills:" lists with their two-line cut) is Japanese words around names and numbers,
//! measured text = drawn text, and the PAL words per language are unchanged. The REAL composers run over sample shops, under
//! `JaScope` (this thread only), for the 1.0 and the 2.0 skin.
use super::t::ja_scope::{jp_table, JaScope};
use super::*;
use rac_engine::ui::font::FontMeasure;
use rac_engine::ui::ja::tr_in;
use rac_engine::ui::skin::{scoped, Skin};

/// Sample item names: no English vendor word inside (a leftover "Ammo" must not hide in a name).
const NAMES: [&str; 7] = ["Zeta Gun", "Plasma Coil", "Ryno", "Tesla Claw", "Drone Xel", "Visibomb", "Hydro Shock"];

/// Every maximal run of ASCII letters of `s` that is no whole word of a sample name (review B21 n2 / n4: not a substring test, so "is" /
/// "a" / "on" inside a name never hide an English leftover); a piece of a name only at the line's start or end (a cut).
fn latin_left(s: &str) -> Vec<String> {
	let words: Vec<String> = NAMES.iter().flat_map(|n| n.split(' ')).map(|w| w.to_lowercase()).collect();
	// Maximal runs of ASCII letters with their char ranges.
	let chars: Vec<char> = s.chars().collect();
	let (mut runs, mut i) = (Vec::new(), 0);
	while i < chars.len() {
		if chars[i].is_ascii_alphabetic() {
			let a = i;
			while i < chars.len() && chars[i].is_ascii_alphabetic() {
				i += 1;
			}
			runs.push((a, i));
		} else {
			i += 1;
		}
	}
	let mut out = Vec::new();
	for (a, b) in runs {
		let run: String = chars[a..b].iter().collect();
		let low = run.to_lowercase();
		// A whole name word; a piece of a name only where a cut can have split it: at the very start
		// (a name tail) or the very end (a name head) of the line, and only a run of two letters or more (a lone "a" or "s" at an
		// edge is a leftover English article / unit, not a cut).
		let ok = words.contains(&low)
			|| (low.chars().count() >= 2 && a == 0 && words.iter().any(|w| w.ends_with(low.as_str())))
			|| (low.chars().count() >= 2 && b == chars.len() && words.iter().any(|w| w.starts_with(low.as_str())));
		if !ok {
			out.push(run);
		}
	}
	out
}

fn assert_ja(s: &str, what: &str) {
	let left = latin_left(s);
	assert!(left.is_empty(), "{what}: Latin words {left:?} left in {s:?}");
}

fn names(n: usize) -> Vec<String> {
	(0..n).map(|i| NAMES[i % NAMES.len()].to_string()).collect()
}

fn ammo(owned: u32, max: u32, price: u32) -> ShopRow {
	ShopRow { item: 1, ammo: true, price, owned, max }
}

fn weapon(price: u32) -> ShopRow {
	ShopRow { item: 0, ammo: false, price, owned: 0, max: 0 }
}

fn view(rows: Vec<ShopRow>, bolts: u32, sel: usize, stage: u32, qty: u32) -> ShopView {
	ShopView { phase: 1, stage, sel, bolts, qty, refill_on: true, rows, ..Default::default() }
}

fn page(v: &ShopView, n: &[String], buyall: bool) -> Built {
	build(&Facts { view: v, names: n, focus: None, buyall, scroll: 0, lang: 0, device: Device::Pad, glyphs: GlyphSet::PlayStation }, &FontMeasure).expect("page")
}

fn sample_views() -> Vec<(&'static str, ShopView, bool)> {
	let mix = vec![weapon(7500), ammo(22, 40, 5), ammo(150, 240, 1), weapon(1), ammo(0, 100, 1000)];
	let many: Vec<ShopRow> = (0..7).map(|i| if i % 2 == 0 { ammo(i, 100, 10 + i) } else { weapon(100 * (i + 1)) }).collect();
	vec![
		("browse weapon, affordable", view(mix.clone(), 9000, 0, 0, 0), false),
		("browse weapon, too dear", view(mix.clone(), 4200, 0, 0, 0), false),
		("ammo row", view(mix.clone(), 4200, 1, 0, 0), false),
		("ammo row price 1", view(mix.clone(), 4200, 2, 0, 0), false),
		("weapon price 1", view(mix.clone(), 4200, 3, 0, 0), false),
		("buy all, rounds", view(mix.clone(), 4200, 1, 0, 0), true),
		("buy all, 7 long names", view(many.clone(), 90000, 0, 0, 0), true),
		("hungry, 0 bolts", view(mix.clone(), 0, 1, 0, 0), true),
		("all full", view(vec![ammo(40, 40, 5), ammo(240, 240, 1)], 9000, 0, 0, 0), true),
		("prompt qty 1", view(mix.clone(), 4200, 1, 2, 1), false),
		("prompt qty 1000 (1,000+ total)", view(mix.clone(), 99999, 4, 2, 1000), false),
		("prompt weapon price 1", view(mix.clone(), 4200, 3, 2, 1), false),
		("prompt weapon", view(mix, 9000, 0, 2, 1), false),
	]
}

#[test]
fn every_vendor_page_text_is_japanese_on_jp_in_both_skins() {
	let _ja = JaScope::new();
	for skin in [Skin::V1, Skin::V2] {
		for (what, v, buyall) in sample_views() {
			let n = names(v.rows.len());
			let b = scoped(skin, || page(&v, &n, buyall));
			let mut seen = 0;
			for p in &b.prims {
				if let Prim::Text(r) = p {
					seen += 1;
					assert_ja(&r.text, &format!("{what} ({skin:?})"));
				}
			}
			assert!(seen > 3, "{what}: the page has text");
		}
	}
}

#[test]
fn composers_give_japanese_and_the_same_text_when_looked_up_again() {
	let _ja = JaScope::new();
	let mut lines = Vec::new();
	for n in [0u32, 1, 2, 5, 999, 1000, 1500, 1_234_567] {
		lines.push(t::cost_line(0, n));
		lines.push(t::buyall_sub(0, n.max(1), n));
		lines.push(t::rounds_label(0, n));
		for p in [1u32, 5, 1000] {
			lines.push(t::ammo_sub(0, n, n + 40, p));
		}
	}
	for l in &lines {
		assert_ja(l, "composer");
		assert_eq!(tr_in(jp_table(), l), l.as_str(), "a composed line is not translated again: {l:?}");
	}
	assert!(!t::cost_line(0, 1500).contains("1,5 "), "commas kept");
	assert!(t::cost_line(0, 1500).starts_with("1,500 "));
	// 1 vs many take their own word (a different row each), both Japanese.
	assert_ja(&t::cost_line(0, 1), "one");
}

#[test]
fn refill_lists_cut_into_two_japanese_lines_that_measure_as_drawn() {
	let _ja = JaScope::new();
	let mut cut = false;
	for n in 1..=7usize {
		let list: Vec<&str> = (0..n).map(|i| NAMES[i % NAMES.len()]).collect();
		for w in (120..=380).step_by(20) {
			let lines = refill_lines(&FontMeasure, 0, &list, w as f32);
			assert!(!lines.is_empty() && lines.len() <= 2, "{n} names at {w}: {lines:?}");
			// [JP21 R] the list separator is the Japanese comma, no space after it, and no Latin ", " is left
			let all = lines.join("");
			assert!(!all.contains(", "), "no Latin comma on JP: {lines:?}");
			assert!(!all.contains("\u{3001} "), "no space after the Japanese comma: {lines:?}");
			for l in &lines {
				assert_ja(l, "refill line");
				assert_eq!(tr_in(jp_table(), l), l.as_str(), "measured = drawn: {l:?}");
			}
			cut |= lines.join("").contains("\u{307b}\u{304b}");
		}
	}
	assert!(cut, "a long list shows ほか N こ");
}

#[test]
fn names_and_numbers_never_go_through_the_table() {
	let _ja = JaScope::new();
	for name in ["Platinum Bolts", "Bolt", "Total"] {
		assert_eq!(fill(&t::REFILLS, 0, name), format!("\u{307b}\u{3058}\u{3085}\u{3046}\u{ff1a}{name}"), "{name}");
	}
	assert_eq!(fill(&t::REFILLS_MORE, 0, "4"), "\u{307b}\u{304b} 4\u{3053}");
	// A mission line about platinum bolts is not a vendor word.
	let r = jp_table().get("Collect 40 Platinum Bolts");
	assert!(!r.ends_with("\u{30dc}\u{30eb}\u{30c8}"), "{r:?}");
}

#[test]
fn pal_words_are_unchanged_in_each_language() {
	// No scope: the PAL words (the engine switch is off in tests).
	let want = ["Ammo +120 \u{b7} 1,500 Bolts", "Munitions +120 \u{b7} 1,500 Boulons", "Munition +120 \u{b7} 1,500 Bolzen", "Munici\u{f3}n +120 \u{b7} 1,500 Tuercas", "Munizioni +120 \u{b7} 1,500 Bulloni"];
	for (lang, w) in want.iter().enumerate() {
		assert_eq!(t::buyall_sub(lang, 120, 1500), *w, "lang {lang}");
	}
	assert_eq!(t::ammo_sub(0, 22, 40, 5), "Ammo 22 / 40 \u{b7} 5 Bolts each");
	assert_eq!(t::cost_line(0, 1), "1 Bolt");
	assert_eq!(fill(&t::REFILLS, 0, "Platinum Bolts"), "Refills: Platinum Bolts");
}

/// [JP21 R] PAL / USA keep ", " between the names.
#[test]
fn refill_lists_keep_the_latin_comma_off_the_japan_disc() {
	let lines = refill_lines(&FontMeasure, 0, &["Blaster", "Pyrocitor"], 1000.0);
	assert!(lines.join("").contains("Blaster, Pyrocitor"), "{lines:?}");
}

/// [b22 B n5] PAL pins of the composers the Japan-disc work touched, in each of the 5 languages: the singular cost line is "1 " + the
/// language's Bolt word, and a refill list too long for its two lines carries the Latin comma and the language's "+N more" text.
#[test]
fn pal_singular_bolt_and_more_prefix_are_pinned_in_every_language() {
	for lang in 0..5 {
		assert_eq!(t::cost_line(lang, 1), format!("1 {}", t::BOLT[lang]), "lang {lang} singular");
		assert!(t::cost_line(lang, 2).starts_with("2 "), "lang {lang} plural");
		let tail = t::REFILLS_MORE[lang].split("{}").nth(1).unwrap().to_string();
		let mut shown = 0;
		for w in (100..=300).step_by(10) {
			let lines = refill_lines(&FontMeasure, lang, &NAMES, w as f32);
			let all = lines.join(" ");
			if all.contains('+') {
				shown += 1;
				assert!(all.contains(", +") && all.contains(&tail), "lang {lang} at {w}: {lines:?}");
				assert!(!all.contains('\u{3001}'), "no Japanese comma on PAL: {lines:?}");
			}
		}
		assert!(shown > 0, "lang {lang}: no width cut the list");
	}
}

/// [b22 B, tour U2] On JP a price of 1 reads like any other: "{n} ボルト" with the same one space (singular and plural share the word).
#[test]
fn a_price_of_one_reads_like_the_others_on_jp() {
	let _ja = JaScope::new();
	for n in [1u32, 2, 50, 5000] {
		let l = t::cost_line(0, n);
		let want = format!("{} \u{30dc}\u{30eb}\u{30c8}", if n == 5000 { "5,000".to_string() } else { n.to_string() });
		assert_eq!(l, want, "price {n}");
	}
}
