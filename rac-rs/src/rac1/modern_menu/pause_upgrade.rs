//! [b83 PB] The "Upgrade" button beside Equip on R&C1's modern pause Weapons page (R&C2's `modern_grid_upgrade.rs` look), shown ONLY
//! while a script mod reads `rac1.pc.upgrade_request` (`crate::omni_upgrade::wanted`). A click on it or on its prompt, or the U key,
//! is a press for the selected owned weapon (`omni_upgrade::press(item id)`); R3 is the mod's own. Nothing is written to the game's
//! RAM; without a mod nothing reads the word: no button, the page is unchanged. Drawing only here; the host side is
//! `pause_host/upgrade.rs`.
use super::pause_grid::{fill, fill_b, text, BUTTON};
use rac_engine::ui::input::Device;
use rac_engine::ui::kit::text::run_width;
use rac_engine::ui::kit::TextMeasure;
use rac_engine::ui::prim::{Align, FontRole, Prim, Rect};
use rac_engine::ui::theme::*;
use rac_engine::ui::T5;

/// Beside Equip, the same size; ends inside the detail viewport's right edge (1208).
pub const RECT: Rect = Rect::new(BUTTON.x + BUTTON.w + 12.0, BUTTON.y, BUTTON.w, BUTTON.h);
pub const UPGRADE: T5 = ["Upgrade", "Am\u{e9}liorer", "Verbessern", "Mejorar", "Potenzia"];
/// The hint bar's centre line and keycap size (engine kit/page.rs `HINT_Y`, kit/layout.rs `KEY_PX`).
const HINT_Y: f32 = rac_engine::ui::kit::page::HINT_Y;
const KEY_PX: f32 = 12.0;

/// The key the page names: U on the keyboard (and mouse), R3 on a pad.
pub fn cap(device: Device) -> &'static str {
	if device == Device::Keyboard { "U" } else { "R3" }
}

fn cap_w(m: &dyn TextMeasure, px: f32, cap: &str) -> f32 {
	(run_width(m, FontRole::SemiBold, px, cap, 0.0) + 14.0).max(24.0)
}

/// A keycap (the Equip button's Enter cap look) with `cap` at (x, cy); its width.
fn keycap(out: &mut Vec<Prim>, m: &dyn TextMeasure, x: f32, cy: f32, h: f32, px: f32, cap: &str) -> f32 {
	let w = cap_w(m, px, cap);
	fill_b(out, Rect::new(x, cy - h * 0.5, w, h), 6.0, CAP_BG, 1.0, CAP_BORDER);
	text(out, (x + w * 0.5, cy), FontRole::SemiBold, px, TEXT, Align::Center, 0.0, cap);
	w
}

/// The accent button beside Equip (`pause_grid::draw_button`'s look, the U / R3 cap as its lead); its rect.
pub fn draw_button(out: &mut Vec<Prim>, m: &dyn TextMeasure, device: Device, lang: usize) -> Rect {
	if rac_engine::ui::skin::v2() {
		// [b100] Modern 2.0: the secondary skin button beside Equip in the side panel's foot.
		let b = super::pause_grid::UPGRADE2;
		rac_engine::ui::kit::skin2::button(out, b, false, cap(device), UPGRADE[lang.min(4)]);
		return b;
	}
	let _ = m;
	let b = RECT;
	fill(out, b, 12.0, ACCENT);
	let label = UPGRADE[lang.min(4)];
	let c = cap(device);
	let lw = cap_w(m, 13.0, c);
	let tw = run_width(m, FontRole::Medium, 17.0, label, 0.0).min(b.w - 24.0 - 10.0 - lw);
	let x0 = b.cx() - (lw + 10.0 + tw) * 0.5;
	keycap(out, m, x0, b.cy(), 24.0, 13.0, c);
	text(out, (x0 + lw + 10.0, b.cy()), FontRole::Medium, 17.0, INK_ON_ACCENT, Align::Left, b.w - 24.0 - 10.0 - lw, label);
	b
}

/// The prompt-row entry "U Upgrade" / "R3 Upgrade", left of the shell's first hint (whose clickable rect starts at `first_x`; the
/// shell's hints are 26 apart, their rects 8 wider each side); its clickable rect.
pub fn draw_hint(out: &mut Vec<Prim>, m: &dyn TextMeasure, device: Device, lang: usize, first_x: f32) -> Rect {
	let label = UPGRADE[lang.min(4)];
	let c = cap(device);
	if rac_engine::ui::skin::v2() {
		use rac_engine::ui::kit::skin2::{self, col};
		let y = rac_engine::ui::kit::skin2::grid::HINT_Y;
		let w = skin2::cap_w(m, c, skin2::HINT_CAP_H) + 8.0 + run_width(m, FontRole::Medium, skin2::HINT_PX, label, 0.0);
		let x = first_x - skin2::HINT_GAP - w;
		let after = skin2::keycap_h(out, m, x, y, skin2::HINT_CAP_H, c);
		skin2::text(out, after + 8.0, y, FontRole::Medium, skin2::HINT_PX, col::BODY, Align::Left, 0.0, 0.0, label);
		return Rect::new(x - 8.0, y - 17.0, w + 16.0, 34.0);
	}
	let cw = cap_w(m, KEY_PX, c);
	let w = cw + 8.0 + run_width(m, FontRole::Medium, 15.0, label, 0.0);
	let x = first_x + 8.0 - 26.0 - w;
	keycap(out, m, x, HINT_Y, 22.0, KEY_PX, c);
	text(out, (x + cw + 8.0, HINT_Y), FontRole::Medium, 15.0, TEXT_BODY, Align::Left, 0.0, label);
	Rect::new(x - 8.0, HINT_Y - 17.0, w + 16.0, 34.0)
}
