//! [b107 RVX3-F1] The memo of `page_draw::frame`. A modern page is laid out and drawn again every display frame, though its
//! `PageScreen` changes at most once per game field (with the game paused: only on input). The last pages built on this thread are
//! kept with everything their layout and prims read besides the screen: the skin (`skin::get`), the keycap language and the tab
//! keys' caps (`layout::leads`), and the measure. Only a measure with a `memo_key` is memoized (`FontMeasure`: the bundled font set
//! is fixed for the run, `FontSet::get` is a `OnceLock`); the tests' `FixedAdvance` never is. The window is in the screen
//! (`PageScreen::window`) or, when that is None, the last drawn UI frame's (`skin2::window`, in the key: review A-M1); the art sizes
//! come from the bundled PNGs, no clock, no device. A hit returns a copy of the kept
//! output, the same values a rebuild gives (`PartialEq` on the screen: a NaN in it only costs a rebuild).
use super::page::{PageLayout, PageScreen};
use crate::ui::prim::Prim;
use crate::ui::skin::Skin;
use std::cell::RefCell;

/// Pages kept per thread (a redraw may build more than one page: a shell and its dialog, a measuring pass).
const SLOTS: usize = 4;

/// What a page's output depends on besides its `PageScreen`.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Key {
	measure: u32,
	skin: Skin,
	lang: usize,
	tabs: (String, String),
	/// [b107 review A-M1] The real window of the last drawn UI frame (`skin2::window`): a Modern 2.0 shell whose `PageScreen::window`
	/// is None lays its frame / header / tabs out in it (`shell.rs`), so a resize must rebuild the page.
	window: crate::ui::prim::Rect,
}

impl Key {
	/// The key of a page built now with a measure of `memo_key` `measure` (None = the measure is not memoizable).
	pub(super) fn now(measure: Option<u32>) -> Option<Key> {
		Some(Key { measure: measure?, skin: crate::ui::skin::get(), lang: crate::ui::keycaps::lang(), tabs: crate::ui::keycaps::tab_keys(), window: super::skin2::window() })
	}
}

struct Slot {
	key: Key,
	screen: PageScreen,
	out: (PageLayout, Vec<Prim>),
	used: u64,
}

#[derive(Default)]
struct Memo {
	slots: Vec<Slot>,
	tick: u64,
	/// Pages built through the memo (misses), for the tests.
	builds: u64,
}

thread_local! {
	static MEMO: RefCell<Memo> = RefCell::new(Memo::default());
}

/// `build()` for page `s`, or the kept output of the same page built under the same `key`. No key: always `build()`, nothing kept.
pub(super) fn get_or_build(s: &PageScreen, key: Option<Key>, build: impl FnOnce() -> (PageLayout, Vec<Prim>)) -> (PageLayout, Vec<Prim>) {
	let Some(key) = key else { return build() };
	let hit = MEMO.with(|m| {
		let mut m = m.borrow_mut();
		m.tick += 1;
		let tick = m.tick;
		let slot = m.slots.iter_mut().find(|sl| sl.key == key && sl.screen == *s)?;
		slot.used = tick;
		Some(slot.out.clone())
	});
	if let Some(out) = hit {
		return out;
	}
	// Built with no borrow held (a page whose layout built another page would find the memo free).
	let out = build();
	// Kept only when nothing in the key changed while it was built (the skin and the tab caps are set by other threads).
	if Key::now(Some(key.measure)).as_ref() != Some(&key) {
		return out;
	}
	MEMO.with(|m| {
		let mut m = m.borrow_mut();
		m.builds += 1;
		let slot = Slot { key, screen: s.clone(), out: out.clone(), used: m.tick };
		if m.slots.len() < SLOTS {
			m.slots.push(slot);
		} else if let Some(old) = m.slots.iter_mut().min_by_key(|sl| sl.used) {
			*old = slot;
		}
	});
	out
}

/// Pages this thread built through the memo so far (tests: a hit does not count).
#[cfg(test)]
pub(super) fn builds() -> u64 {
	MEMO.with(|m| m.borrow().builds)
}

#[cfg(test)]
mod tests {
	use super::super::data::{Hint, HintKind};
	use super::super::page::{layout, MenuButton, PageRow, PageScreen, Panel};
	use super::super::page_draw::{frame, prims};
	use super::super::text::FixedAdvance;
	use super::builds;
	use crate::ui::font::FontMeasure;
	use crate::ui::skin::{scoped, Skin};

	fn screen(footer: &str) -> PageScreen {
		let rows = vec![PageRow { label: "Volume".into(), value: "80".into(), bar: Some(0.8), selected: true, ..Default::default() }, PageRow { label: "Subtitles".into(), value: "On".into(), ..Default::default() }];
		PageScreen {
			menu: vec![MenuButton { text: "Options".into(), selected: true, live: true }, MenuButton { text: "Quit".into(), selected: false, live: true }],
			panel: Panel::Rows { caption: "Sound".into(), rows },
			hints: vec![Hint { kind: HintKind::Change, text: "Change".into() }, Hint { kind: HintKind::Back, text: "Back".into() }],
			footer: footer.into(),
			..PageScreen::default()
		}
	}

	/// What `frame` gave before the memo: layout and prims built now.
	fn fresh(s: &PageScreen) -> (super::PageLayout, Vec<super::Prim>) {
		let l = layout(s, &FontMeasure);
		let p = prims(s, &l);
		(l, p)
	}

	#[test]
	fn the_same_page_is_built_once_and_gives_the_same_output() {
		for skin in [Skin::V1, Skin::V2] {
			scoped(skin, || {
				let s = screen("v1.0 memo a");
				let b0 = builds();
				let a = frame(&s, &FontMeasure);
				let b = frame(&s, &FontMeasure);
				let c = frame(&s.clone(), &FontMeasure);
				assert_eq!(builds() - b0, 1, "{skin:?}: one build for three equal frames");
				assert_eq!(a, fresh(&s), "{skin:?}: the first frame is the plain build");
				assert_eq!((&b, &c), (&a, &a), "{skin:?}: the hits are the same output");
			});
		}
	}

	#[test]
	fn a_changed_screen_skin_or_language_builds_again() {
		scoped(Skin::V1, || {
			let s = screen("v1.0 memo b");
			let b0 = builds();
			frame(&s, &FontMeasure);
			// The screen: one field.
			let mut t = s.clone();
			t.footer = "v1.0 memo b2".into();
			assert_eq!(frame(&t, &FontMeasure), fresh(&t));
			let mut u = s.clone();
			if let Panel::Rows { rows, .. } = &mut u.panel {
				rows[0].bar = Some(0.81);
			}
			assert_eq!(frame(&u, &FontMeasure), fresh(&u));
			assert_eq!(builds() - b0, 3, "each changed screen is built");
			// The skin.
			let v2 = scoped(Skin::V2, || frame(&s, &FontMeasure));
			assert_eq!(builds() - b0, 4, "another skin is built");
			assert_eq!(v2, scoped(Skin::V2, || fresh(&s)));
			assert_eq!(v2.0.skin, Skin::V2);
			assert_eq!(frame(&s, &FontMeasure), fresh(&s));
			assert_eq!(builds() - b0, 4, "the first skin's page is still kept");
			// The keycap language (the Change hint's Enter cap).
			crate::ui::keycaps::set_lang(1);
			let fr = frame(&s, &FontMeasure);
			crate::ui::keycaps::set_lang(0);
			assert_eq!(builds() - b0, 5, "another keycap language is built");
			let fr_fresh = {
				crate::ui::keycaps::set_lang(1);
				let f = fresh(&s);
				crate::ui::keycaps::set_lang(0);
				f
			};
			assert_eq!(fr, fr_fresh);
			assert_ne!(fr.0.hints, fresh(&s).0.hints, "the French Enter cap differs");
			// Back to the first page: still kept (four slots), no build.
			assert_eq!(frame(&s, &FontMeasure), fresh(&s));
			assert_eq!(builds() - b0, 5, "the first page is still kept");
		});
	}

	#[test]
	fn the_oldest_page_goes_first_and_a_measure_without_a_key_is_never_kept() {
		scoped(Skin::V1, || {
			let pages: Vec<PageScreen> = (0..5).map(|i| screen(&format!("v1.0 memo c{i}"))).collect();
			let b0 = builds();
			for p in &pages {
				frame(p, &FontMeasure);
			}
			assert_eq!(builds() - b0, 5);
			for p in &pages[1..] {
				frame(p, &FontMeasure);
			}
			assert_eq!(builds() - b0, 5, "the last four pages are kept");
			assert_eq!(frame(&pages[0], &FontMeasure), fresh(&pages[0]));
			assert_eq!(builds() - b0, 6, "the oldest page was dropped and is built again");
			// FixedAdvance (tests) has no memo key: built every time, the memo untouched.
			let fixed = FixedAdvance(0.5);
			let a = frame(&pages[1], &fixed);
			let b = frame(&pages[1], &fixed);
			assert_eq!(builds() - b0, 6, "no memo for a measure without a key");
			assert_eq!(a, b);
			let l = layout(&pages[1], &fixed);
			assert_eq!(a, (l.clone(), prims(&pages[1], &l)));
			assert_ne!(a, frame(&pages[1], &FontMeasure), "a different measure gives its own layout");
		});
	}

	/// [b108 A-M1] A Modern 2.0 shell with `PageScreen::window` None reads `skin2::window()`: the same screen under another window is built again.
	#[test]
	fn the_same_screen_under_another_window_is_built_again() {
		use super::super::skin2::scoped_window;
		use crate::ui::prim::Rect;
		scoped(Skin::V2, || {
			// [b108 coord] a shell page: only the 2.0 shell (header, tabs, frame) follows the window; a plain page is the same everywhere.
			let shell = super::super::shell::Shell { label: "Paused".into(), site_label: "Logging site".into(), site: "Eudora".into(), bolts: "1,185".into(), ..Default::default() };
			let s = PageScreen { shell: Some(shell), ..screen("v2.0 memo window") };
			assert!(s.window.is_none());
			let b0 = builds();
			let wide = Rect::new(-100.0, 0.0, 712.0, 448.0);
			let a = scoped_window(Rect::new(0.0, 0.0, 512.0, 448.0), || frame(&s, &FontMeasure));
			let b = scoped_window(wide, || frame(&s, &FontMeasure));
			assert_eq!(builds() - b0, 2, "two windows, two builds");
			assert_eq!(b, scoped_window(wide, || fresh(&s)));
			assert_ne!(a, b, "the shell follows the window");
			scoped_window(wide, || frame(&s, &FontMeasure));
			assert_eq!(builds() - b0, 2, "the same window again is a hit");
		});
	}
}
