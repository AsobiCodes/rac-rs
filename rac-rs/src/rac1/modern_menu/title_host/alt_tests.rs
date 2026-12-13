//! The second-button hint of the New Game slot cards (package H, b26): shown only there, Tab on every disc and the pad's Cross on
//! Japan, none for the PAL pad (its Circle is Back); a click on it presses the button the keys press.
use super::*;
use crate::modern_menu::pause_tests::{snap, ADDR};
use crate::modern_menu::title::{build, Facts};
use crate::retail::menu_model::cmd::{self, TEST_LOCK};
use crate::retail::mouse_instant::{Cmd, Request};
use crate::retail::mouse_menu::{Item, Kind, CIRCLE, CROSS};
use crate::retail::menu_model::view::SlotView;
use rac_engine::ui::input::GlyphSet;
use rac_engine::ui::kit::layout::{leads, LeadWhat};
use rac_engine::ui::prim::Symbol;
use std::sync::MutexGuard;

const WIN: (u32, u32) = (1280, 720);
const NO_SAVE: &str = "Continue without saving";

fn world() -> MutexGuard<'static, ()> {
	let g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
	UP.store(false, Ordering::Relaxed);
	SOUND.store(false, Ordering::Relaxed);
	BOX.store(false, Ordering::Relaxed);
	*lock() = None;
	while let Some(Cmd::Submit(_)) = cmd::take_request() {}
	cmd::stamp(None);
	crate::retail::title_quit::clear();
	let _ = rac_engine::quit::take();
	g
}

fn pulses() -> Vec<u16> {
	let ready = MenuSnap { id: cmd::stamped().unwrap_or(8), state: 2, ..Default::default() };
	(0..80).map(|_| cmd::pad_step(Some(&ready), 0)).filter(|&b| b != 0).collect()
}

fn pad(buttons: u16) {
	begin(Some(PadSample { buttons, lx: 0x80, ly: 0x80 }));
}

fn legend(texts: &[u16]) -> Item {
	Item { addr: 0x1d4f68, slot: 4, rect: [0, 0, 10, 10], kind: Kind::Label { rows: vec![(5.0, false)], rowh: 5.0, cursor: 0 }, texts: texts.to_vec(), planet_texts: Vec::new() }
}

/// A slot list menu of the front end (page 0x1f) with the given legend.
fn menu(texts: &[u16]) -> MenuSnap {
	let mut m = snap(8, &[(0x4f00, true); 4], 1);
	(m.front, m.id) = (true, 0x1f);
	m.items.push(legend(texts));
	m
}

fn slots() -> Vec<Option<SlotView>> {
	(0..5).map(|i| Some(SlotView { level: i, name: "Kerwan", bolts: 10, hours: 0, minutes: 39, date: "01/01/26".into() })).collect()
}

fn facts<'a>(page: Page, slots: &'a [Option<SlotView>], device: Device) -> Facts<'a> {
	Facts {
		page,
		rows: &[],
		header: "New Game".into(),
		root: vec!["New Game".into(), "Load Game".into(), "Options".into()],
		slots,
		empty: "Empty".into(),
		no_save: NO_SAVE.into(),
		sel: 1,
		targets: Vec::new(),
		dialog: None,
		sound: None,
		lang: 0,
		device,
		glyphs: GlyphSet::PlayStation,
	}
}

fn show(f: &Facts, m: &MenuSnap) {
	*lock() = Some(State { primed: true, ..State::default() });
	UP.store(true, Ordering::Relaxed);
	end(build(f), Some(m), 1, WIN, false);
}

/// The page's hints: (kind, text).
fn hints() -> Vec<(HintKind, String)> {
	lock().as_ref().unwrap().built.as_ref().unwrap().screen.hints.iter().map(|h| (h.kind, h.text.clone())).collect()
}

fn alt_hint() -> Option<HintKind> {
	hints().into_iter().map(|h| h.0).find(|k| matches!(k, HintKind::Alt(_)))
}

fn click_hint() -> bool {
	let (x, y) = {
		let g = lock();
		let st = g.as_ref().unwrap();
		let r = st.layout.as_ref().unwrap().hints.iter().find(|h| matches!(h.kind, HintKind::Alt(_))).expect("the alt hint is laid out").rect;
		let w = Scale::fit(st.win.0, st.win.1).to_window(r);
		(w.cx(), w.cy())
	};
	mouse(MouseEvent::Down { button: MouseButton::Left, x, y })
}

#[test]
fn the_new_game_cards_show_the_hint_with_the_row_text_and_tab() {
	let _w = world();
	let s = slots();
	show(&facts(Page::NewGame, &s, Device::Keyboard), &menu(&[0x4f27, 0x5232, 0x4ee0]));
	let h = hints();
	assert_eq!(h.len(), 3, "Select, the alt hint, Back: {h:?}");
	assert!(matches!(h[1], (HintKind::Alt(Symbol::Circle), ref t) if t == NO_SAVE), "PAL: the second button is Circle, the text is the row's: {h:?}");
	assert_eq!(h[2].0, HintKind::Back, "Back stays last");
	assert_eq!(leads(HintKind::Alt(Symbol::Circle), Device::Keyboard, GlyphSet::PlayStation), vec![LeadWhat::Key("Tab".into())], "the keyboard lead is Tab");
	assert_eq!(leads(HintKind::Alt(Symbol::Cross), Device::Keyboard, GlyphSet::PlayStation), vec![LeadWhat::Key("Tab".into())]);
	assert_eq!(leads(HintKind::Alt(Symbol::Cross), Device::Pad, GlyphSet::PlayStation), vec![LeadWhat::Pad(Symbol::Cross)]);
}

#[test]
fn no_other_page_gets_it() {
	let _w = world();
	let s = slots();
	// Load Game cards (no 0x5232 row), a list without the row, the root, Options, Overwrite: no alt hint.
	show(&facts(Page::LoadGame, &s, Device::Keyboard), &menu(&[0x6028, 0x4ee0]));
	assert_eq!(alt_hint(), None, "Load Game");
	show(&facts(Page::NewGame, &s, Device::Keyboard), &menu(&[0x4f27, 0x4ee0]));
	assert_eq!(alt_hint(), None, "a New Game list without the continue row");
	for p in [Page::Root, Page::Options, Page::Overwrite, Page::Sound] {
		show(&facts(p, &s, Device::Keyboard), &menu(&[0x4f27, 0x5232, 0x4ee0]));
		assert_eq!(alt_hint(), None, "{p:?}");
	}
}

#[test]
fn the_pal_pad_shows_none_and_the_jp_pad_shows_cross() {
	let _w = world();
	let s = slots();
	let m = menu(&[0x4f27, 0x5232, 0x4ee0]);
	show(&facts(Page::NewGame, &s, Device::Pad), &m);
	assert_eq!(alt_hint(), None, "PAL pad: Circle is Back, no second-button hint");
	crate::retail::disc::tests::as_jp(|| {
		show(&facts(Page::NewGame, &s, Device::Pad), &m);
		assert_eq!(alt_hint(), Some(HintKind::Alt(Symbol::Cross)), "JP pad: Cross");
		show(&facts(Page::NewGame, &s, Device::Keyboard), &m);
		assert_eq!(alt_hint(), Some(HintKind::Alt(Symbol::Cross)), "JP keyboard: the same hint, Tab lead");
	});
	set_up(false);
}

#[test]
fn a_click_on_the_hint_presses_the_alt_bit() {
	let _w = world();
	let s = slots();
	let m = menu(&[0x4f27, 0x5232, 0x4ee0]);
	show(&facts(Page::NewGame, &s, Device::Keyboard), &m);
	assert!(click_hint());
	assert_eq!(pulses(), vec![CIRCLE], "PAL: the click presses Circle");
	crate::retail::disc::tests::as_jp(|| {
		show(&facts(Page::NewGame, &s, Device::Keyboard), &m);
		assert!(click_hint());
		assert_eq!(pulses(), vec![CROSS], "JP: the click presses Cross");
		pad(0);
	});
	set_up(false);
	let _ = ADDR;
}
