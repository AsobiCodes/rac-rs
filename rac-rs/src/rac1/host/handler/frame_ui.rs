//! Display-frame step of the modern Options page (v0.5; `modern_menu/host.rs` owns the `Ui`): opens it when the worker's swallow
//! (`retail/modern_swallow.rs`) queued a request, feeds it the pad and the repeat clock, hands the engine's UI pass the draw list
//! for this frame (`Gpu::ui_gpu.set_scene`, drawn by `viewer/gpu/ui_pass.rs`), plays its ticks, and closes it when the retail menu
//! it was opened from is gone. Before `frame_input`; nothing else runs on a frame without the page (one flag read).
use super::*;
use crate::modern_menu::host;
use crate::retail::modern_swallow;
use rac_engine::ui::{self, gpu as ui_gpu};

/// [PC] While the page is up over the pause menu, the retail overlay (menu panels, HUD, screen filter, panel previews) is not drawn:
/// the blurred backdrop is the world alone. Over the title nothing is hidden (the title's picture is the overlay). The same holds for a
/// screen with a modern page of its own (`modern_menu::hide`: pause, vendor, ship). The mods' draw layer (OmniLoader shapes, laid out
/// on the overlay's HUD) goes with the overlay: it would sit over the modern page where retail's HUD was. `frame_render`.
pub(super) fn hide_retail(g: &mut crate::viewer::Gpu) {
	use crate::viewer::{ITEM_PANEL_TEX, POPUP_PANEL_TEX, PORTRAIT_PANEL_TEX, RETAIL_FILTER_TEX, RETAIL_HD_TEX, RETAIL_OV_TEX};
	let h = crate::modern_menu::hide::HideSet::now();
	let portrait = g.hud.iter().find(|q| q.tex == PORTRAIT_PANEL_TEX).copied(); // [PC] the vendor's live portrait moves into the modern shop's card (vendor_portrait.rs)
	if h.overlay {
		g.hud.retain(|q| match q.tex {
			RETAIL_OV_TEX | RETAIL_HD_TEX | RETAIL_FILTER_TEX => false,
			ITEM_PANEL_TEX | POPUP_PANEL_TEX | PORTRAIT_PANEL_TEX => !h.targets,
			_ => true,
		});
		g.hud_split = None;
	}
	g.mods_hidden = h.overlay; // [PC] ... and so do the mods' shapes laid out on it (Arsenal Mastery's level bar under the ammo box ran through the shop title)
	// The HUD list's pixel space is the render size (`config`; prepare.rs maps it to clip space), not the window: with a Render scale
	// below 100 % or an upscaler (RAC_UPSCALE) window pixels put these quads off screen. Uniform scale, so the design rects still fit.
	let win = (g.config.width, g.config.height);
	crate::modern_menu::vendor_host::place_portrait(&mut g.hud, win, portrait); // [PC] ... and the vendor's portrait into the modern shop's card
	crate::modern_menu::pause_host::place_preview(&mut g.hud, win); // [PC] the modern Weapons / Gadgets / Items pages crop Ratchet (or the gold bolt) out of the overlay
	crate::modern_menu::ship_host::place_art(g, win); // [PC] the modern Galactic Map lays its galaxy painting under the page (and frees it again)
	crate::modern_menu::ship_host::place_planet(&mut g.hud, win); // [PC] ... and crops the game's planet picture out of the overlay into the page's card
	crate::modern_menu::map_host::place_crops(&mut g.hud, win); // [PC] the modern planet map crops the game's globe, map and mission pictures into its holes
}

impl App {
	pub(super) fn frame_ui(&mut self) {
		crate::modern_menu::host::watchdog(); // [PC] a modern page up with nothing drawn for 1.5 s is given up (modern_menu/watchdog.rs)
		self.frame_pause(); // [PC] the modern pause menu: decides, builds and draws its page (frame_pause.rs)
		self.frame_vendor(); // [PC] the modern vendor shop, the same way (frame_vendor.rs)
		self.frame_ship(); // [PC] the modern Galactic Map of the ship, the same way (frame_ship.rs)
		self.frame_map(); // [PC] the modern planet map and mission list, last: while the Map tab opens the map it wins over the closing pause page (frame_map.rs)
		let options = self.frame_options();
		// ONE write of the F6 hint badge's page flag, after every producer of this frame's page scene (b24 review M1 / m1 / n3): the
		// badge goes over the page's chrome only on a pause page (the engine adds the Modern 2.0 skin test, `ui_text::badge_over_page`).
		use crate::modern_menu::{map_host, pause_host, ship_host, vendor_host};
		let other = map_host::up() || vendor_host::up() || ship_host::up();
		rac_engine::overlay::ui_text::note_pause_page(pause_picture(options, pause_host::up(), other));
	}

	/// The modern Options page's step of this frame; true = it queued a page scene over the pause menu (not over the title).
	fn frame_options(&mut self) -> bool {
		let refused = ui_gpu::refused();
		modern_swallow::set_gpu_refused(refused);
		if let Some(a) = self.audio.as_mut() {
			ui::sound::drain(a);
		}
		let Some(r) = self.retail.as_ref() else { return false };
		if r.front_ram().is_none() {
			crate::modern_menu::title_host::set_up(false); // the front end is over: the modern title page lets go of the keys and the pad
		}
		let was_open = ui::is_open();
		let request = modern_swallow::take_open();
		if !was_open && request.is_none() {
			return false;
		}
		let pad = crate::retail::prompts::pad_peek().map(|p| host::pad_sample(p.buttons, p.sticks));
		if !was_open {
			// A request made while the UI pipes were refused (or the pack has no modern menu) opens nothing: the classic page is the fallback.
			if let Some(o) = request.filter(|_| !refused) {
				host::open(o, pad);
			}
		}
		// The page lives while the retail menu it was opened from is up (the pause menu, or the title's Options list).
		let menu_up = if host::from_title() { r.front_ram().is_some() } else { r.front_ram().is_none() && r.paused() };
		let win = self.gpu.as_ref().map_or((1280, 720), |g| g.win_size());
		let scene = host::step(win, pad, menu_up && !refused);
		let queued = scene.is_some() && !host::from_title();
		if let (Some(prims), Some(g)) = (scene, self.gpu.as_mut()) {
			g.ui_gpu.set_scene(prims);
		}
		queued
	}
}

/// Is this frame's page scene a pause page (the F6 badge's `note_pause_page`)? The PC Options page over the pause menu always is
/// (it draws over the pause page; Original style keeps skin V2, so the badge sits centred over its 2.0 frame; Modern 1.0 keeps the
/// left HUD badge by the engine's `skin::v2()` test). The modern pause page is one unless the planet map, the vendor or the Galactic
/// Map is up in the same frame (the Map tab opening the map wins over the closing pause page). The pause page's closing hold counts
/// too: its page is empty, so the badge over it is harmless. Classic style / nothing up = false.
fn pause_picture(options: bool, pause: bool, other: bool) -> bool {
	options || (pause && !other)
}

#[cfg(test)]
mod tests {
	use super::pause_picture;

	#[test]
	fn pause_picture_rules() {
		assert!(pause_picture(true, true, false), "the Options page over the pause page");
		assert!(pause_picture(true, false, false), "the Options page alone (pause host given back)");
		assert!(pause_picture(false, true, false), "the modern pause page");
		assert!(!pause_picture(false, true, true), "the pause page's closing hold under the opening planet map");
		assert!(!pause_picture(false, false, true), "the vendor / Galactic Map / planet map");
		assert!(!pause_picture(false, false, false), "Classic style or nothing up");
	}
}
