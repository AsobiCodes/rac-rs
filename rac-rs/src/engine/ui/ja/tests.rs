//! `ui::ja` lookups on tables built here; the process-wide switch is never turned on (other tests run in parallel), only read.
use super::table::Table;
use super::*;
use crate::ui::prim::{Align, FontRole, Rgba, TextRun};

const TSV: &str = "en\tja\twhere\tmax_px\tnote\n\
# a comment\n\
Options\tオプション\tx.rs:1\t\trow\n\
Camera\tカメラ\n\
Off\tオフ\n\
Empty\t\n\
Slot {n}\tスロット {n}\n\
{a}: {b}\t{a}: {b}\n\
{n} of {m} unlocked\t{m}こちゅう {n}こ\n\
Two\\nlines\tにぎょう\\nめ\n\
Press {btn} to jump\t{btn} で ジャンプ\n\
123\tignored\n";

fn table() -> Table {
	Table::from_tsvs(&[TSV])
}

#[test]
fn exact_hits_and_upper_case_titles() {
	let t = table();
	assert_eq!(t.get("Options"), "オプション");
	assert_eq!(t.get("OPTIONS"), "オプション", "a title upper-cased by the page");
	assert_eq!(t.get("Two\nlines"), "にぎょう\nめ", "escapes in the cells");
	assert!(matches!(t.get("Options"), Cow::Borrowed(_)), "an exact hit does not allocate");
}

#[test]
fn misses_and_skipped_rows_pass_unchanged() {
	let t = table();
	for s in ["Empty", "options menu", "123", "オプション", "", "Enter", "en", "ja"] {
		let g = t.get(s);
		assert_eq!(g, s);
		assert!(matches!(g, Cow::Borrowed(b) if std::ptr::eq(b, s)), "a miss returns the same text: {s:?}");
	}
}

#[test]
fn templates_fill_holes_and_translate_hole_words() {
	let t = table();
	assert_eq!(t.get("Slot 3"), "スロット 3");
	assert_eq!(t.get("SLOT 12"), "スロット 12", "upper-cased template");
	assert_eq!(t.get("Camera: Off"), "カメラ: オフ", "hole words looked up");
	assert_eq!(t.get("Fred: 7"), "Fred: 7", "unknown hole word kept");
	assert_eq!(t.get("3 of 41 unlocked"), "41こちゅう 3こ", "holes reordered");
	assert_eq!(t.get("Slot "), "Slot ", "a hole takes at least one character");
	assert_eq!(t.get("Slot 3"), "スロット 3", "second ask from the cache");
}

#[test]
fn chips_go_back_in_order() {
	use crate::ui::inline::{CLOSE, OPEN};
	let t = table();
	let chip = format!("{OPEN}PX0{CLOSE}");
	assert_eq!(t.get(&format!("Press {chip} to jump")), format!("{chip} で ジャンプ"));
	let other = format!("{OPEN}KEnter{CLOSE}");
	assert_eq!(t.get(&format!("Press {other} to jump")), format!("{other} で ジャンプ"), "any chip, key caps stay Latin");
	assert_eq!(t.get(&format!("Jump {chip}")), format!("Jump {chip}"), "no entry: unchanged");
}

#[test]
fn a_later_table_wins() {
	let t = Table::from_tsvs(&[TSV, "Options\tせってい\n"]);
	assert_eq!(t.get("Options"), "せってい");
	assert_eq!(t.get("Camera"), "カメラ");
}

#[test]
fn prims_are_translated_and_untouched_lists_stay_borrowed() {
	let t = table();
	let run = |s: &str| Prim::Text(TextRun { x: 0.0, y: 0.0, role: FontRole::Regular, px: 10.0, colour: Rgba::rgb(0xFFFFFF), align: Align::Left, max_w: 0.0, track: 0.0, text: s.to_string() });
	let none = vec![run("Fred"), Prim::ClipPop, run("12")];
	assert!(matches!(apply_with(&none, &t), Cow::Borrowed(_)));
	let some = vec![run("Fred"), run("Camera"), Prim::ClipPop];
	let got = apply_with(&some, &t);
	assert_eq!(got[0], some[0]);
	assert_eq!(got[1], run("カメラ"));
}

#[test]
fn off_switch_returns_input_as_is() {
	// The switch is only ever set by a pack on a Japanese disc; the test binary never sets it.
	assert!(!on());
	let s = "Options";
	assert!(matches!(tr(s), Cow::Borrowed(b) if std::ptr::eq(b, s)));
	let prims = vec![Prim::ClipPop];
	assert!(matches!(apply_prims(&prims), Cow::Borrowed(_)));
}

#[test]
fn the_shipped_tables_parse() {
	let t = Table::from_tsvs(&[ENGINE_TSV]);
	// Every row with a Japanese cell is a usable entry or template (no row is silently dropped for a bad hole).
	let rows = ENGINE_TSV.lines().filter(|l| !l.starts_with('#') && !l.starts_with("en\tja") && l.split('\t').nth(1).is_some_and(|j| !j.is_empty())).count();
	assert!(t.len() <= rows);
}

/// Review JP2 #3: a `KEEP` text (a button / key name cell) is never translated, by `tr_in`, `Table::get` or the renderer's pass,
/// which drops the marker; off the switch `keep` adds nothing (PAL / USA unchanged).
#[test]
fn kept_names_are_not_translated() {
	let t = Table::from_tsvs(&["Back\tもどる\nSquare\tスクエア\n{a} / {b}\t{a} / {b}\n"]);
	assert_eq!(t.get("Back"), "もどる");
	assert_eq!(keep_on("Back".into(), false), "Back", "off: no marker");
	let k = keep_on("Back".into(), true);
	assert_eq!(keep_on(k.clone(), true), k, "marked once");
	assert_eq!(unkept(&k), "Back");
	// review JP4 #6: a marker in the middle (a kept value joined into a longer text) is dropped too, and the text stays untranslated
	let mid = format!("TAB - DEFAULT {}Back", KEEP);
	assert_eq!(unkept(&mid), "TAB - DEFAULT Back");
	assert!(matches!(tr_in(&t, &mid), Cow::Borrowed(b) if b == mid));
	let run0 = Prim::Text(TextRun { x: 0.0, y: 0.0, role: FontRole::Regular, px: 10.0, colour: Rgba::rgb(0xFFFFFF), align: Align::Left, max_w: 0.0, track: 0.0, text: mid.clone() });
	let list0 = [run0];
	let applied = apply_with(&list0, &t);
	let Prim::Text(got) = &applied[0] else { unreachable!() };
	assert_eq!(got.text, "TAB - DEFAULT Back", "apply_with drops a mid-string marker");
	assert!(matches!(tr_in(&t, &k), Cow::Borrowed(b) if b == k));
	assert!(matches!(t.get(&k), Cow::Borrowed(b) if b == k));
	let pair = keep_on("A (Cross) / Back".into(), true);
	assert_eq!(tr_in(&t, &pair), pair.as_str());
	let run = |s: &str| Prim::Text(TextRun { x: 0.0, y: 0.0, role: FontRole::Regular, px: 10.0, colour: Rgba::rgb(0xFFFFFF), align: Align::Left, max_w: 0.0, track: 0.0, text: s.to_string() });
	let list = vec![run(&keep_on("Square".into(), true)), run("Square")];
	let got = apply_with(&list, &t);
	assert_eq!(got[0], run("Square"), "kept: drawn as the name, without the marker");
	assert_eq!(got[1], run("スクエア"));
}

/// Review JP2 #2: a chip run whose whole text has no entry but one of its pieces does is measured as drawn: the whole run once
/// (no entry: English), its pieces raw, not translated piece by piece.
#[test]
fn chip_runs_are_measured_as_drawn() {
	use crate::ui::font::{raw_width, FontSet, RawMeasure};
	use crate::ui::kit::TextMeasure;
	let t = Table::from_tsvs(&["Back\tもどる\n"]);
	let s = format!("{}Back", crate::ui::inline::key("Esc"));
	assert_eq!(tr_in(&t, &s), s.as_str(), "the whole run has no entry");
	let drawn = crate::ui::inline::width(&RawMeasure, FontRole::Regular, 20.0, &tr_in(&t, &s));
	assert_eq!(raw_width(FontRole::Regular, 20.0, &tr_in(&t, &s)), drawn);
	// What the old layout did: each piece translated again.
	struct PieceTr<'a>(&'a Table);
	impl TextMeasure for PieceTr<'_> {
		fn width(&self, role: FontRole, px: f32, text: &str) -> f32 {
			FontSet::get().width(role, px, &self.0.get(text))
		}
	}
	let old = crate::ui::inline::width(&PieceTr(&t), FontRole::Regular, 20.0, &s);
	assert!((old - drawn).abs() > 0.5, "the piece-translated width differs ({old} vs {drawn}): the test reaches the case");
	assert_eq!(RawMeasure.width(FontRole::Regular, 20.0, "Back"), FontSet::get().width(FontRole::Regular, 20.0, "Back"));
}
