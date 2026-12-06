//! [b83 PB] The mod's Upgrade button on the modern pause Weapons page, a child of `pause_host.rs` (it uses the host's private state):
//! drawn in `end` only while a script mod reads `rac1.pc.upgrade_request` (`crate::omni_upgrade::wanted`) and the selected cell is an
//! owned weapon (`GridBuilt::upgrade`); a click on the button or its prompt, or the U key, presses it (`omni_upgrade::press`, the
//! weapon's item id). Without a mod `wanted` is false: nothing is drawn, nothing is taken.
use super::State;
use crate::modern_menu::pause::Built;
use crate::modern_menu::pause_upgrade as pu;
use crate::retail::menu_model::pages::Page;
use rac_engine::ui::font::FontMeasure;
use rac_engine::ui::kit::page::PageLayout;
use rac_engine::ui::kit::Scale;
use rac_engine::ui::prim::{Prim, Rect};

/// What the page shows of the button: its two hit rects (button, prompt) in design space and the weapon's item id.
pub(super) type Shown = Option<([Rect; 2], u32)>;

/// `end`: draws the button and its prompt into `prims` when they are wanted.
pub(super) fn draw(built: &Built, layout: &PageLayout, prims: &mut Vec<Prim>) -> Shown {
	if built.page != Page::Weapons || built.ach.is_some() || built.keys.is_some() {
		return None;
	}
	let (item, lang) = built.grid.as_ref()?.upgrade?;
	if !crate::omni_upgrade::wanted() {
		return None;
	}
	let device = super::device();
	let b = pu::draw_button(prims, &FontMeasure, device, lang);
	let first = layout.hints.first().map_or(1232.0, |h| h.rect.x);
	let h = pu::draw_hint(prims, &FontMeasure, device, lang, first);
	Some(([b, h], item))
}

/// A left click at window point (x, y): true = it was on the button or its prompt (pressed).
pub(super) fn click(st: &State, x: f32, y: f32) -> bool {
	let Some((rects, item)) = st.upgrade else { return false };
	let (dx, dy) = Scale::fit(st.win.0, st.win.1).to_design(x, y);
	if !rects.iter().any(|r| r.contains(dx, dy)) {
		return false;
	}
	crate::omni_upgrade::press(item);
	true
}

/// The U key while the button shows: a fresh press presses it. Never taken (false): the mod reads U too and its toggle gap keeps the
/// two paths one press.
pub(super) fn key(st: &State, pressed: bool, repeat: bool) {
	if let (Some((_, item)), true, false) = (st.upgrade, pressed, repeat) {
		crate::omni_upgrade::press(item);
	}
}
