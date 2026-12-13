//! Text checks for a modern-UI table, kept outside the test modules so a game pack's own test can run them on its real `UiMenu`
//! (the engine's tests run them on the demo menu): every string of a table, the characters the fonts lack, and the drawn texts
//! that are wider than the box the layout gave them (the renderer would shrink such a text, so it is a table bug, not a crash).
use super::font::FontSet;
use super::kit::{layout::Layout, text::run_width, TextMeasure};
use super::prim::Prim;
use super::rows::{RowKind, UiMenu, LANGS, T5};
use super::skin::{scoped, Skin};
use std::sync::Arc;
use super::Ui;
use std::collections::BTreeSet;

fn add(out: &mut Vec<String>, t: &T5) {
	out.extend(t.iter().map(|s| s.to_string()));
}

/// Every string of the table in every language: tabs, sections, labels, descriptions, values, notes, slider units, presets,
/// dependency texts, notices and the fixed words of the screen.
pub fn all_texts(menu: &UiMenu) -> Vec<String> {
	let mut out = Vec::new();
	for tab in menu.tabs {
		add(&mut out, &tab.name);
		for sec in tab.sections {
			add(&mut out, &sec.title);
			for r in sec.rows {
				add(&mut out, &r.label);
				add(&mut out, &r.desc);
				r.values.iter().for_each(|v| add(&mut out, v));
				r.note.iter().for_each(|n| add(&mut out, n));
				if let RowKind::Slider { unit, .. } = r.kind {
					out.push(unit.to_string());
				}
			}
		}
	}
	menu.presets.iter().for_each(|p| add(&mut out, &p.name));
	for n in menu.needs {
		add(&mut out, &n.banner);
		add(&mut out, &n.detail);
		add(&mut out, &n.button);
	}
	menu.notices.iter().for_each(|n| add(&mut out, &n.text));
	let c = &menu.chrome;
	for t in [&c.title, &c.title_front, &c.autosave, &c.now, &c.default, &c.speed_impact, &c.peek_note, &c.view_game, &c.back_to_menu, &c.change, &c.back, &c.reset, &c.switch_tab, &c.custom] {
		add(&mut out, t);
	}
	c.cost_names.iter().chain(c.off_on.iter()).for_each(|t| add(&mut out, t));
	out
}

/// Characters of `texts` the fonts have no glyph for, each character once with the first text that holds it.
pub fn missing_in(texts: &[String]) -> Vec<(String, char)> {
	let fonts = FontSet::get();
	let mut seen = BTreeSet::new();
	let mut out = Vec::new();
	for t in texts {
		for c in t.chars() {
			if !fonts.covers(c) && seen.insert(c) {
				out.push((t.clone(), c));
			}
		}
	}
	out
}

/// `missing_in` for every string of the table.
pub fn missing_chars(menu: &UiMenu) -> Vec<(String, char)> {
	missing_in(&all_texts(menu))
}

/// Calls `f(lang, tab, focused row, draw list)` for every language, both caption variants, every tab and every focused row.
pub fn each_frame(menu: &'static UiMenu, make: &dyn Fn() -> Box<dyn TextMeasure + Send>, mut f: impl FnMut(usize, usize, usize, &[Prim])) {
	each_screen(menu, make, 0..LANGS, |lang, tab, focus, _, prims| f(lang, tab, focus, prims));
}

/// Applies the fixes of the rules that hide row `i` (the root of its chain first), as far as the engine offers a value for them.
fn reveal(m: &mut super::model::Model, i: usize) {
	for _ in 0..8 {
		let Some(rule) = m.rule(i).filter(|_| m.blocked(i)) else { return };
		let before = m.vals.clone();
		m.enhance(rule);
		if m.vals == before {
			return; // nothing to switch to on this PC
		}
	}
}

/// `each_frame` with the screen's layout too, for the languages `langs` (under the skin in force on this thread).
fn each_screen(menu: &'static UiMenu, make: &dyn Fn() -> Box<dyn TextMeasure + Send>, langs: std::ops::Range<usize>, mut f: impl FnMut(usize, usize, usize, &Layout, &[Prim])) {
	for lang in langs {
		for front in [false, true] {
			let mut ui = Ui::new(menu, lang, make());
			ui.begin(front, None);
			for tab in 0..menu.tabs.len() {
				ui.model.set_tab(tab);
				for focus in ui.model.cur_rows() {
					// A row hidden at the defaults (Upscale quality while the Upscaler is Off) is checked as it is shown: its
					// banner fixes applied for this frame only.
					let (vals, touched) = (ui.model.vals.clone(), ui.model.touched.clone());
					reveal(&mut ui.model, focus);
					if ui.model.shown(focus) {
						ui.model.focus = focus;
						let (l, prims) = ui.frame();
						f(lang, tab, focus, &l, &prims);
					}
					(ui.model.vals, ui.model.touched) = (vals, touched);
					ui.model.take_changes();
					ui.model.take_sounds();
				}
			}
		}
	}
}

/// Every text the screen really draws (headers in capitals, wrapped description lines, hint bar ...), over `each_frame`.
pub fn drawn_texts(menu: &'static UiMenu, make: &dyn Fn() -> Box<dyn TextMeasure + Send>) -> Vec<String> {
	let mut out = BTreeSet::new();
	each_frame(menu, make, |_, _, _, prims| {
		out.extend(prims.iter().filter_map(|p| if let Prim::Text(t) = p { Some(t.text.clone()) } else { None }));
	});
	out.into_iter().collect()
}

/// Drawn texts the box does not hold, as one line each ("V2 lang 2 tab 1 row 7: 'TEXT' is 210 px, box 176"). [b23 F] Both skins
/// (1.0 and 2.0, thread-scoped) and every language are walked. Modern 1.0 stays strict (any text wider than its box); in Modern 2.0
/// (never walked before b23) a text that the renderer only squeezes (scale >= `RENDER_MIN_SHRINK`, e.g. a long French path line at
/// 0.95) is allowed, a text it would cut with an ellipsis is a hit; `overflows_at` lists the squeezed ones too.
pub fn overflows(menu: &'static UiMenu, make: &dyn Fn() -> Box<dyn TextMeasure + Send>) -> Vec<String> {
	overflows_at(menu, make, |skin| if skin == Skin::V1 { 1.0 } else { RENDER_MIN_SHRINK })
}

/// `overflows` with the squeeze limit per skin: a text is a hit when its box / width is below `min_scale(skin)` (1.0 = any text
/// wider than its box by more than half a unit).
pub fn overflows_at(menu: &'static UiMenu, make: &dyn Fn() -> Box<dyn TextMeasure + Send>, min_scale: impl Fn(Skin) -> f32) -> Vec<String> {
	let m = make();
	let mut bad = BTreeSet::new();
	for skin in [Skin::V1, Skin::V2] {
		scoped(skin, || {
			each_frame(menu, make, |lang, tab, row, prims| {
				for p in prims {
					let Prim::Text(t) = p else { continue };
					if t.max_w > 0.0 {
						let w = run_width(&*m, t.role, t.px, &t.text, t.track);
						if w > t.max_w + 0.5 && (t.max_w / w < min_scale(skin) || min_scale(skin) >= 1.0) {
							bad.insert(format!("{skin:?} lang {lang} tab {tab} row {row}: '{}' is {w:.0} px, box {:.0}", t.text, t.max_w));
						}
					}
				}
			});
		});
	}
	bad.into_iter().collect()
}

/// Detail panels whose body / note text was cut short (a line ending in an ellipsis) or whose lowest line or box passes the meter /
/// footer separator (R1-8), as one line each ("V2 lang 1 tab 2 row 3: 'LAST LINE' cut" / "... ends at 640, floor 600"). [b23 F] Both
/// skins and every language; in Modern 2.0 the bottom of the last value chip counts too (stacked chips can take up to 98 units, and a
/// column with no body / note / box has no other line to show them: `DetailLayout::text_bottom` knows no chips, they live in `Extra`).
pub fn detail_cuts(menu: &'static UiMenu, make: &dyn Fn() -> Box<dyn TextMeasure + Send>) -> Vec<String> {
	let mut bad = BTreeSet::new();
	for skin in [Skin::V1, Skin::V2] {
		scoped(skin, || {
			each_screen(menu, make, 0..LANGS, |lang, tab, row, l, _| {
				let Some(d) = &l.detail else { return };
				if let Some(cut) = d.body.iter().chain(&d.note).find(|t| t.text.ends_with('\u{2026}')) {
					bad.insert(format!("{skin:?} lang {lang} tab {tab} row {row}: '{}' cut", cut.text));
				}
				let chips = l.extra.chips.iter().map(|(r, _, _)| r.bottom()).reduce(f32::max);
				if let Some(b) = d.text_bottom().into_iter().chain(chips).reduce(f32::max).filter(|b| *b > d.floor() + 0.5) {
					bad.insert(format!("{skin:?} lang {lang} tab {tab} row {row}: ends at {b:.0}, floor {:.0}", d.floor()));
				}
			});
		});
	}
	bad.into_iter().collect()
}

/// [b21 M] Rows the screen's list cannot show: for every tab and every focused row (the scroll set the way the game does,
/// `Ui::fix_scroll`) the row must lie inside the list's viewport, and the list must end above the hint bar's top. One line each
/// ("tab 1 row 14 'snow': 640 > viewport 655", "list ends at 700, hint bar starts at 671"). All layout numbers are design units, so
/// the result holds at every window size (the window scale is uniform; 21:9 / 4:3 only add bars).
///
/// [b22 B] Every language (`0..LANGS`) and both skins (1.0 and 2.0, `skin::scoped`) are walked, not only the first language under the
/// skin in force. `skin::scoped` is thread-local, so this needs no `globals_guard`. The Japanese disc lays language 0 out with its
/// Japanese widths (`FontMeasure::width` translates through `ja::tr`); `overflows_ja` is the check that walks that pipeline.
pub fn list_cuts(menu: &'static UiMenu, make: &dyn Fn() -> Box<dyn TextMeasure + Send>) -> Vec<String> {
	let mut bad = BTreeSet::new();
	for skin in [Skin::V1, Skin::V2] {
		for lang in 0..LANGS {
			scoped(skin, || list_cuts_in(menu, make, lang, skin, &mut bad));
		}
	}
	bad.into_iter().collect()
}

fn list_cuts_in(menu: &'static UiMenu, make: &dyn Fn() -> Box<dyn TextMeasure + Send>, lang: usize, skin: Skin, bad: &mut BTreeSet<String>) {
	for front in [false, true] {
		let mut ui = Ui::new(menu, lang, make());
		ui.begin(front, None);
		for tab in 0..menu.tabs.len() {
			ui.model.set_tab(tab);
			for focus in ui.model.cur_rows() {
				let (vals, touched) = (ui.model.vals.clone(), ui.model.touched.clone());
				reveal(&mut ui.model, focus);
				if ui.model.shown(focus) {
					ui.model.focus = focus;
					ui.fix_scroll();
					let (l, _) = ui.frame();
					let (_, map) = ui.screen();
					if let Some(r) = map.row_item(focus).and_then(|i| l.items.get(i)).map(|it| it.rect()) {
						if r.y < l.viewport.y - 0.01 || r.bottom() > l.viewport.bottom() + 0.01 {
							bad.insert(format!("{skin:?} lang {lang} tab {tab} row {} '{}': {:.0}..{:.0} outside viewport {:.0}..{:.0}", focus, ui.model.rows[focus].row.id, r.y, r.bottom(), l.viewport.y, l.viewport.bottom()));
						}
					}
					let top = l.hints.iter().map(|h| h.rect.y).fold(f32::MAX, f32::min);
					if l.list.bottom() > top {
						bad.insert(format!("{skin:?} lang {lang}: list ends at {:.0}, hint bar starts at {top:.0}", l.list.bottom()));
					}
				}
				(ui.model.vals, ui.model.touched) = (vals, touched);
				ui.model.take_changes();
				ui.model.take_sounds();
			}
		}
	}
}

/// [b22 B] `overflows` for the Japan disc, both skins, language 0 only (the disc's English slot). [b23 F] Measured through the path
/// the game uses: `table` is put in force for this thread (`ja::scoped_table`), so the layout itself (chip decision, footer button
/// width, wraps) is measured in Japanese by `FontMeasure::width` -> `ja::tr`; the finished draw list is then translated
/// (`ja::apply_with`, the renderer's `apply_prims` pass) and each Japanese text measured against the box the layout gave it.
pub fn overflows_ja(menu: &'static UiMenu, make: &dyn Fn() -> Box<dyn TextMeasure + Send>, table: &Arc<super::ja::Table>) -> Vec<String> {
	overflows_ja_at(menu, make, table, RENDER_MIN_SHRINK)
}

/// The smallest scale the renderer squeezes a run to (`instances::MIN_SHRINK`, the one shared constant); a run needing less is cut
/// with an ellipsis.
pub use super::instances::MIN_SHRINK as RENDER_MIN_SHRINK;

/// [b22 B2] `overflows_ja` with a squeeze limit: a text is a hit when the renderer would have to scale it below `min_scale`
/// (0.8 = the renderer's own limit, the text is cut; 1.0 = any text wider than its box, squeezed or not).
pub fn overflows_ja_at(menu: &'static UiMenu, make: &dyn Fn() -> Box<dyn TextMeasure + Send>, table: &Arc<super::ja::Table>, min_scale: f32) -> Vec<String> {
	let mut bad = BTreeSet::new();
	super::ja::scoped_table(table.clone(), || {
		let m = make();
		for skin in [Skin::V1, Skin::V2] {
			scoped(skin, || {
				each_screen(menu, make, 0..1, |_, tab, row, _, prims| {
					for p in super::ja::apply_with(prims, table).iter() {
						let Prim::Text(t) = p else { continue };
						if t.max_w > 0.0 {
							let w = run_width(&*m, t.role, t.px, &t.text, t.track);
							if w > t.max_w + 0.5 && t.max_w / w < min_scale {
								bad.insert(format!("{skin:?} tab {tab} row {row}: '{}' is {w:.0} px, box {:.0}, scale {:.2}", t.text, t.max_w, t.max_w / w));
							}
						}
					}
				});
			});
		}
	});
	bad.into_iter().collect()
}
