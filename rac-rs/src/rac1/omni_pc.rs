//! [b83 PA] R&C1's PC side of the script mods (R&C2's `omni_bind/computed.rs` + `omni_art.rs` parts):
//! - host-computed binding words in the mod window (reference `COMPUTED + k`, window address 0x40E4_0000 + k), served by `read` through
//!   `rac_engine::omni::host::set_dyn_value` (set in `retail/worker.rs Retail::load` before `omni::init`). Read-only, nothing is
//!   written to the game's RAM; words 0 / 1 (R&C2's item table / in-hand slot) answer 0 on R&C1:
//!   +0x08 `rac1.pc.upgrade_request` u32 (`omni_upgrade.rs`: press counter << 8 | R&C1 item id; the read is the button's request),
//!   +0x0C `rac1.pc.weapon_cursor` i32 (R&C1 item id under the pause Weapons page cursor when that cell is owned, else -1; Modern and
//!          Classic style alike: read from the retail page in RAM),
//!   +0x10 / +0x14 / +0x18 `rac1.pc.px_aspect` / `view_left` / `view_right` f32 (`omni::draw::proportions()`: the engine's
//!          `Gpu::frame_buffers` notes R&C1's retail overlay quad (RETAIL_OV_TEX), so it is the true layout: 4:3 space, 1.167 for the
//!          4:3 picture, game x < 0 / > 512 at a wider window's edges; 0.0 each before the first frame),
//!   +0x1C `rac1.pc.sharp_text` u32 (1 = the mods' text is in the sharp vector font), +0x20 `rac1.pc.text_advance` f32.
//! - the player key `modtext` (`sharp_text`): "game" keeps the game font, anything else (default) the sharp font.
//! - `smooth_from`: the first HUD texture sampled LINEAR (the mods' images, `Gpu::set_hud_art_smooth`).
//! - `screen_held`: a mod screen holds the cursor; R&C1's PC pages step aside (frame_pause.rs, frame_vendor.rs, ui_events.rs).
use crate::retail::disc::va;
use crate::retail::menu_model::extra::read_at;
use crate::retail::menu_model::Page;
use crate::retail::mouse_menu::{self, Kind, MenuSnap};

#[path = "mastery_import.rs"]
pub(crate) mod mastery_import;

/// Window reference of the computed words (written as a shift: a window reference, not a RAM address).
const COMPUTED_PAGE: u32 = 0xe4;
pub const COMPUTED: u32 = COMPUTED_PAGE << 16;
pub const UPGRADE_REQUEST: u32 = COMPUTED + 8;
pub const WEAPON_CURSOR: u32 = COMPUTED + 0xc;
pub const PX_ASPECT: u32 = COMPUTED + 0x10;
pub const SHARP_TEXT: u32 = COMPUTED + 0x1c;
pub const TEXT_ADVANCE: u32 = COMPUTED + 0x20;
/// Bytes of the computed block.
pub const LEN: u32 = 0x24;

/// Level byte (0..=18 while a level runs) and the game mode word (3 = page menu).
const LEVEL_BYTE: u32 = 0x15_ed84;
const GAME_MODE: u32 = 0x15_f5a4;
const LEVELS: u32 = 19;
const MASK: u32 = 0x01ff_ffff;

/// Player key: "game" = the mods' text in the game font, else the sharp vector font.
pub const KEY_MODTEXT: &str = "modtext";

pub fn sharp_text(o: &rac_engine::pcopts::PcOptions) -> bool {
	!o.extra_get(KEY_MODTEXT).is_some_and(|v| v.trim().eq_ignore_ascii_case("game"))
}

/// `set_hud_art_smooth`'s first smoothed texture: the mods' images `game_tex..mod_end` when they are the last of the `len` textures;
/// `len` (nothing smoothed) when more follow them (the title's logo / Press Start captions keep nearest sampling).
pub fn smooth_from(game_tex: usize, mod_end: usize, len: usize) -> usize {
	if mod_end == len { game_tex.min(len) } else { len }
}

/// A mod screen holds the cursor (`omni::input::capture_wanted`): R&C1's own PC pages step aside.
pub fn screen_held() -> bool {
	crate::omni::input::capture_wanted()
}

/// [b84 D2 m3] Is `code` on a slot of any of the player's keyboard + mouse actions (Options > Controls)? A key the game uses is not also
/// the host's Upgrade key: pressing it would act in the game (U on Start closes the pause menu) and open the grid in one press.
pub fn key_is_game_bound(code: winit::keyboard::KeyCode) -> bool {
	let (t, b) = (rac_engine::input::kbm::table(), rac_engine::input::kbm::binds());
	let i = rac_engine::input::kbm::Input::Key(code);
	(0..t.actions.len().min(rac_engine::input::kbm::MAX_ACTIONS)).any(|a| b.has(a, i))
}

/// [b84 D2 m2] The player's way out of a mod screen that never lets go of the mouse (R&C2 `omni_input.rs`): Ctrl + Shift + Backspace
/// frees the mod's `capture_mouse(true)`. Tracks Ctrl / Shift from every key event; handled before the pages' early returns.
pub fn escape_chord(e: &winit::event::WindowEvent) {
	use std::sync::atomic::AtomicU32;
	use winit::keyboard::PhysicalKey;
	static MODKEYS: AtomicU32 = AtomicU32::new(0);
	let winit::event::WindowEvent::KeyboardInput { event, .. } = e else { return };
	let PhysicalKey::Code(k) = event.physical_key else { return };
	let pressed = event.state == winit::event::ElementState::Pressed;
	if chord_step(&MODKEYS, k, pressed, event.repeat) && rac_engine::omni::input::capture_wanted() {
		rac_engine::omni::input::capture_mouse(false);
		eprintln!("omni: Ctrl+Shift+Backspace: the mouse capture of a mod was released by the player");
	}
}

/// One key event: tracks Ctrl (bit 1) / Shift (bit 2); true = the combo was just pressed (not an auto-repeat).
fn chord_step(mods: &std::sync::atomic::AtomicU32, k: winit::keyboard::KeyCode, pressed: bool, repeat: bool) -> bool {
	use std::sync::atomic::Ordering::Relaxed;
	use winit::keyboard::KeyCode;
	let bit = match k {
		KeyCode::ControlLeft | KeyCode::ControlRight => 1,
		KeyCode::ShiftLeft | KeyCode::ShiftRight => 2,
		_ => 0,
	};
	if bit != 0 {
		if pressed {
			mods.fetch_or(bit, Relaxed);
		} else {
			mods.fetch_and(!bit, Relaxed);
		}
		return false;
	}
	k == KeyCode::Backspace && pressed && !repeat && mods.load(Relaxed) == 3
}

fn rd32(ram: &[u8], a: u32) -> u32 {
	let a = (a & MASK) as usize;
	ram.get(a..a + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// The owned item id under the Weapons grid's cursor of the menu `m` (settled on the Weapons page), else -1.
pub fn cursor_item(m: &MenuSnap, level: u32, rd: &dyn Fn(u32) -> u32) -> i32 {
	if Page::from_id(m.id) != Page::Weapons || m.state != m.id {
		return -1;
	}
	let Some(x) = read_at(Some(m), level, rd) else { return -1 };
	let Some(g) = x.grids.first() else { return -1 };
	let cursor = m.items.iter().find(|i| i.addr == g.addr).and_then(|i| if let Kind::Grid { cursor, .. } = i.kind { Some(cursor as usize) } else { None });
	match cursor.and_then(|c| g.cells.get(c)) {
		Some(c) if c.owned && c.id != 0 => i32::from(c.id),
		_ => -1,
	}
}

/// `rac1.pc.weapon_cursor` of the RAM image.
pub fn weapon_cursor(ram: &[u8]) -> i32 {
	let level = ram.get(va(LEVEL_BYTE) as usize).map_or(u32::MAX, |&b| u32::from(b));
	if level >= LEVELS {
		return -1;
	}
	let rd = |a: u32| rd32(ram, a);
	let mode = rd(va(GAME_MODE));
	mouse_menu::read(&rd, level, mode).map_or(-1, |m| cursor_item(&m, level, &rd))
}

/// `rac1.pc.sharp_text`: 1 while the mods' text is drawn in the sharp vector font.
pub fn sharp_text_word() -> u32 {
	rac_engine::omni::draw_font::active() as u32
}

/// `rac1.pc.text_advance`: with the sharp font on, the average letter / digit advance in game pixels at size 1 on the current window;
/// 0.0 with the game font or before the first frame.
pub fn text_advance() -> f32 {
	if !rac_engine::omni::draw_font::active() {
		return 0.0;
	}
	rac_engine::omni::draw::view().map_or(0.0, |(_, _, l)| rac_engine::omni::draw_font::avg_advance_game(l.scale()))
}

/// The engine's value reader: fills `out` for a span inside the computed block and answers true; false for every other reference.
pub fn read(ram: &[u8], reference: u32, out: &mut [u8]) -> bool {
	if mastery_import::read(reference, out) {
		return true;
	}
	read_with(reference, out, |w| match w {
		2 => crate::omni_upgrade::read_request(),
		3 => weapon_cursor(ram) as u32,
		4..=6 => rac_engine::omni::draw::proportions().map_or(0.0f32, |p| p[(w - 4) as usize]).to_bits(),
		7 => sharp_text_word(),
		8 => text_advance().to_bits(),
		_ => 0,
	})
}

/// `read` with the word values given (tests). Only the words the span touches are computed (a read of the upgrade request is the mod's
/// request for the Upgrade button, so it is not computed for a span that does not touch it).
pub fn read_with(reference: u32, out: &mut [u8], word: impl Fn(u32) -> u32) -> bool {
	let Some(k) = reference.checked_sub(COMPUTED) else { return false };
	let len = out.len() as u32;
	if k >= LEN || len == 0 || k + len > LEN {
		return false;
	}
	let mut block = [0u8; LEN as usize];
	for w in (k / 4)..(k + len).div_ceil(4) {
		block[4 * w as usize..4 * w as usize + 4].copy_from_slice(&word(w).to_le_bytes());
	}
	out.copy_from_slice(&block[k as usize..(k + len) as usize]);
	true
}

#[cfg(test)]
#[path = "omni_pc_tests.rs"]
mod tests;
