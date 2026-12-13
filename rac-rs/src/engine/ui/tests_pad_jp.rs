//! The pad tables and hint leads of the two button conventions: PAL / USA (Cross change, Circle back, Triangle view game) and a disc
//! that confirms with Circle (Japan: Circle and Cross change, Triangle back, Select view game). Pure functions only: the
//! process-wide switch (`set_circle_confirms`) is never flipped here.
use super::input::{back_shown_for, circle_confirms, pad_actions, pad_actions_for, Action, Device, GlyphSet, P_CIRCLE, P_CROSS, P_DOWN, P_L1, P_LEFT, P_R1, P_RIGHT, P_SELECT, P_SQUARE, P_TRIANGLE, P_UP, PAD_ACTIONS};
use super::kit::data::HintKind;
use super::kit::layout::{leads_on, LeadWhat};
use super::prim::Symbol;

fn action_of(table: &[(u16, Action)], bit: u16) -> Option<Action> {
	table.iter().find(|(b, _)| *b == bit).map(|(_, a)| *a)
}

#[test]
fn pal_table_is_unchanged() {
	let want = [
		(P_UP, Action::Up),
		(P_DOWN, Action::Down),
		(P_LEFT, Action::Left),
		(P_RIGHT, Action::Right),
		(P_CROSS, Action::Confirm),
		(P_CIRCLE, Action::Back),
		(P_SQUARE, Action::Reset),
		(P_TRIANGLE, Action::Peek),
		(P_L1, Action::TabPrev),
		(P_R1, Action::TabNext),
	];
	assert_eq!(PAD_ACTIONS, want);
	assert_eq!(pad_actions_for(false), &want[..]);
	assert_eq!(action_of(pad_actions_for(false), P_SELECT), None, "Select does nothing on PAL / USA pages");
	// Nothing in the engine sets the switch: the default disc is the PAL / USA convention.
	assert!(!circle_confirms());
	assert_eq!(pad_actions(), &PAD_ACTIONS[..]);
}

#[test]
fn jp_table_confirms_with_circle_and_cross_and_backs_with_triangle() {
	let t = pad_actions_for(true);
	assert_eq!(action_of(t, P_CIRCLE), Some(Action::Confirm));
	assert_eq!(action_of(t, P_CROSS), Some(Action::Confirm));
	assert_eq!(action_of(t, P_TRIANGLE), Some(Action::Back));
	assert_eq!(action_of(t, P_SELECT), Some(Action::Peek), "view game moves to Select");
	assert_eq!(action_of(t, P_SQUARE), Some(Action::Reset));
	for (bit, a) in [(P_UP, Action::Up), (P_DOWN, Action::Down), (P_LEFT, Action::Left), (P_RIGHT, Action::Right), (P_L1, Action::TabPrev), (P_R1, Action::TabNext)] {
		assert_eq!(action_of(t, bit), Some(a));
	}
	// Each bit once (a pad loop acts once per bit).
	for (i, (b, _)) in t.iter().enumerate() {
		assert!(t[i + 1..].iter().all(|(o, _)| o != b), "bit {b:#x} twice");
	}
}

#[test]
fn hint_leads_follow_the_convention() {
	let pad = |kind, jp| leads_on(kind, Device::Pad, GlyphSet::PlayStation, jp);
	assert_eq!(pad(HintKind::Change, false), vec![LeadWhat::Pad(Symbol::Cross)]);
	assert_eq!(pad(HintKind::Back, false), vec![LeadWhat::Pad(Symbol::Circle)]);
	assert_eq!(pad(HintKind::Peek, false), vec![LeadWhat::Pad(Symbol::Triangle)]);
	assert_eq!(pad(HintKind::Reset, false), vec![LeadWhat::Pad(Symbol::Square)]);
	assert_eq!(pad(HintKind::Change, true), vec![LeadWhat::Pad(Symbol::Circle)]);
	assert_eq!(pad(HintKind::Back, true), vec![LeadWhat::Pad(Symbol::Triangle)]);
	assert_eq!(pad(HintKind::Peek, true), vec![LeadWhat::Key("SELECT".into())]);
	assert_eq!(pad(HintKind::Reset, true), vec![LeadWhat::Pad(Symbol::Square)]);
	assert_eq!(leads_on(HintKind::Peek, Device::Pad, GlyphSet::Switch, true), vec![LeadWhat::Key("-".into())]);
	assert_eq!(back_shown_for(false), Symbol::Circle);
	assert_eq!(back_shown_for(true), Symbol::Triangle);
	// The keyboard is the same on every disc.
	for kind in [HintKind::Change, HintKind::Back, HintKind::Reset, HintKind::Peek, HintKind::Tabs] {
		assert_eq!(leads_on(kind, Device::Keyboard, GlyphSet::PlayStation, true), leads_on(kind, Device::Keyboard, GlyphSet::PlayStation, false));
	}
}

#[test]
fn a_button_hint_keeps_its_symbol_on_every_disc() {
	for jp in [false, true] {
		for sym in [Symbol::Cross, Symbol::Circle, Symbol::Triangle, Symbol::Square] {
			assert_eq!(leads_on(HintKind::Button(sym), Device::Pad, GlyphSet::PlayStation, jp), vec![LeadWhat::Pad(sym)]);
		}
		let kb = |sym| leads_on(HintKind::Button(sym), Device::Keyboard, GlyphSet::PlayStation, jp);
		assert_eq!(kb(Symbol::Cross), leads_on(HintKind::Change, Device::Keyboard, GlyphSet::PlayStation, jp), "Cross = Enter");
		assert_eq!(kb(Symbol::Triangle), leads_on(HintKind::Back, Device::Keyboard, GlyphSet::PlayStation, jp), "Triangle = Esc");
		assert_eq!(kb(Symbol::Square), leads_on(HintKind::Reset, Device::Keyboard, GlyphSet::PlayStation, jp), "Square = Backspace");
		assert_eq!(kb(Symbol::Circle), vec![LeadWhat::Pad(Symbol::Circle)]);
	}
	// PAL / USA: Button(Cross) draws what Change draws; JP: Change moves to Circle, Button(Cross) does not.
	assert_eq!(leads_on(HintKind::Button(Symbol::Cross), Device::Pad, GlyphSet::PlayStation, false), leads_on(HintKind::Change, Device::Pad, GlyphSet::PlayStation, false));
	assert_ne!(leads_on(HintKind::Button(Symbol::Cross), Device::Pad, GlyphSet::PlayStation, true), leads_on(HintKind::Change, Device::Pad, GlyphSet::PlayStation, true));
}
