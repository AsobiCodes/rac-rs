//! Decodes the HUD art from the level data (bolt icon, counter bar, nanotech orb, default font) into textures and the `HudArt`
//! slot table; a missing piece falls back to a plain shape.
use super::*;
pub(super) mod glyphtex;

/// Decodes the HUD sprites (bolt icon 0x754f, counter bar 0x7580, nanotech orb 0x7536) and the
/// default font; returns the textures in slot order. Missing pieces fall back to plain shapes.
pub(super) fn hud_art(l: &Level, disc: &mut iso::Disc) -> (Vec<Texture>, HudArt) {
	let (mut tex, mut a) = (Vec::new(), HudArt::default());
	// Pack names of the textures pushed below, by index in `tex` (only the title level with a texture pack: texpack/front_hd.rs).
	let mut names: Vec<(usize, crate::texpack::name::TexName)> = Vec::new();
	match art::hud_sprites(l, rac_engine::texpack::hudrepl::enabled()) {
		Ok(mut h) => {
			eprintln!("hud icons: {:x?}", h.icons.iter().map(|i| i.id).collect::<Vec<_>>());
			for (id, n, out) in [(0x753f, 3, &mut a.breath), (0x7533, 2, &mut a.morph), (0x754f, 30, &mut a.bolt), (0x7580, 2, &mut a.bar), (0x7536, 32, &mut a.orb), (0xea60 + 10, 1, &mut a.glove), (0x755d, 1, &mut a.save)] {
				let Some(i) = h.icons.iter().find(|i| i.id == id).copied() else { continue };
				for k in 0..n.min(i.count) {
					if let Some(sp) = h.frames.get_mut(i.first + k).and_then(|f| f.take()) {
						out.push((1 + tex.len(), sp.tex.w as f32, sp.tex.h as f32));
						push_sprite(&mut tex, &mut names, sp);
					}
				}
			}
		}
		Err(e) => eprintln!("hud art: {e}"),
	}
	// The panel underlay 0xe99e frame 7 comes from the resident global HUD (128x128, black RGB, an alpha
	// vignette), so the title level has it too (decomp/notes/title_assets.md).
	let mut underlay = crate::toc::global_hud_sprites(disc).map_err(|e| eprintln!("global hud: {e}")).ok().and_then(|mut g| {
		let i = g.icons.iter().find(|i| i.id == 0xe99e).copied().filter(|i| 7 < i.count)?;
		let sp = g.frames.get_mut(i.first + 7).and_then(|f| f.take())?;
		push_sprite(&mut tex, &mut names, sp);
		let t = &tex[tex.len() - 1];
		Some((tex.len(), t.w as f32, t.h as f32))
	});
	if let Ok(mut h) = art::hud_sprites(l, rac_engine::texpack::hudrepl::enabled()) {
		let mut take = |id: u16, k: usize| {
			let i = h.icons.iter().find(|i| i.id == id).copied().filter(|i| k < i.count)?;
			let sp = h.frames.get_mut(i.first + k).and_then(|f| f.take())?;
			push_sprite(&mut tex, &mut names, sp);
			let t = &tex[tex.len() - 1];
			Some((tex.len(), t.w as f32, t.h as f32))
		};
		a.vol = [take(0xe99e, 8), take(0xe99e, 9)];
		if underlay.is_none() {
			underlay = take(0xe99e, 7);
		}
		a.wheel_bg = take(0xe934, 0);
		a.wheel_sel = take(0xe99c, 0);
		a.marker = take(0xe99a, 5);
		a.counters = [take(2000, 0), take(2001, 0)];
		a.pics.arrow = take(0xe99e, 0);
		a.pics.tick = take(0xe99e, 1);
		// Galactic Map sprites 0xe99a frames 0xc..0xf (marker, ring, backdrop, stars).
		for k in 0..4 {
			a.pics.galaxy[k] = take(0xe99a, 0xc + k);
		}
	}
	// Global pictures straight from the disc ToC (help_ss 0x488, options_ss 0x4c0) and the map
	// bundle's globe layers (decomp/notes/ingame_pause_menu.md "Pause presentation").
	if let Ok(toc) = toc::read_toc(disc) {
		for i in 0..19 {
			a.pics.planets.push(frontend::planet_picture(disc, &toc, i).map_err(|e| eprintln!("planet picture {i}: {e}")).ok().map(|t| {
				tex.push(t);
				tex.len()
			}));
		}
		for (base, n, out) in [(frontend::HELP_SS, 5, &mut a.pics.help), (frontend::OPTIONS_SS, 7, &mut a.pics.options), (frontend::HELP_GADGETS, 14, &mut a.pics.gadget_help)] {
			for i in 0..n {
				out.push(frontend::ss_picture(disc, &toc, base, i).map_err(|e| eprintln!("ss picture {base:#x}/{i}: {e}")).ok().map(|t| {
					tex.push(t);
					tex.len()
				}));
			}
		}
	}
	// The menu panel slots (class 0x472, in the title WAD and every level; decomp/notes/title_assets.md).
	a.pics.panels = crate::anim::animation(l, 0x472).map_err(|e| eprintln!("menu panels: {e}")).ok().flatten().map(std::sync::Arc::new);
	// Every planet's globe: the Select map shows this level's, the ship's details page the selected one's.
	for p in 0..19 {
		let g = map::load_globe(disc, p).map_err(|e| eprintln!("globe {p}: {e}")).ok().flatten();
		a.pics.globes.push(g.map(|layers| {
			layers.map(|t| {
				tex.push(t);
				tex.len()
			})
		}));
	}
	if let Some(&Some(layers)) = a.pics.globes.get(l.id) {
		a.pics.globe = Some(layers);
		a.pics.globe_inset = map::GLOBE_INSET.get(l.id).copied().unwrap_or(0);
		a.pics.globe_planet = l.id;
	}
	if let Ok(mut h) = art::hud_sprites(l, rac_engine::texpack::hudrepl::enabled()) {
		if let Some(i) = h.icons.iter().find(|i| i.id == 0xe935).copied() {
			if let Some(sp) = h.frames.get_mut(i.first).and_then(|f| f.take()) {
				a.led = Some((1 + tex.len(), sp.tex.w as f32, sp.tex.h as f32));
				push_sprite(&mut tex, &mut names, sp);
			}
		}
	}
	let mut fx = |k: usize| {
		let t = frontend::fx_texture(l, k).map_err(|e| eprintln!("menu frame fx {k:#x}: {e}")).ok()?;
		let (w, h) = (t.w as f32, t.h as f32);
		names.extend(crate::texpack::front_hd::fx_name(l, k).map(|n| (tex.len(), n)));
		tex.push(t);
		Some((tex.len(), w, h))
	};
	let parts = [underlay.or(Some((frontend::NO_UNDERLAY, 0.0, 0.0))), fx(0x1a), fx(0x1c), fx(0x19)];
	a.static_tex = fx(0x1e);
	a.screen_fx = std::array::from_fn(|i| fx(0x21 + i));
	a.pad_fx = crate::game::PAD_FX.map(|n| fx(n as usize));
	a.frame = parts.iter().all(Option::is_some).then(|| parts.map(Option::unwrap));
	match frontend::fx_texture(l, 4) {
		Ok(t) => { tex.push(t); a.help_icon = Some(tex.len()); }
		Err(e) => eprintln!("help icon: {e}"),
	}
	if let Ok(mut h) = art::hud_sprites(l, rac_engine::texpack::hudrepl::enabled()) {
		super::ui_icons::register(&h); // the item pictures of the modern menus (v5i), before the frames below are taken
		for id in 0..crate::inventory::GADGETS as u8 {
			let Some(i) = h.icons.iter().find(|i| i.id == 0xea60 + id as u16).copied() else { continue };
			if let Some(sp) = h.frames.get_mut(i.first).and_then(|f| f.take()) {
				a.items.insert(id, (1 + tex.len(), sp.tex.w as f32, sp.tex.h as f32));
				push_sprite(&mut tex, &mut names, sp);
			}
			if let Some(sp) = h.frames.get_mut(i.first + 1).filter(|_| i.count > 1 && frontend::GADGET_GRID_IDS.contains(&id)).and_then(|f| f.take()) {
				a.pics.worn.insert(id, (1 + tex.len(), sp.tex.w as f32, sp.tex.h as f32));
				push_sprite(&mut tex, &mut names, sp);
			}
			if let Some(sp) = h.frames.get_mut(i.first + 4).filter(|_| i.count > 4).and_then(|f| f.take()) {
				a.pics.gold.insert(id, (1 + tex.len(), sp.tex.w as f32, sp.tex.h as f32));
				push_sprite(&mut tex, &mut names, sp);
			}
			if let Some(sp) = h.frames.get_mut(i.first + 2).filter(|_| i.count > 2).and_then(|f| f.take()) {
				a.ammo_items.insert(id, (1 + tex.len(), sp.tex.w as f32, sp.tex.h as f32));
				push_sprite(&mut tex, &mut names, sp);
			}
			if let Some(sp) = h.frames.get_mut(i.first + 3).filter(|_| i.count > 3).and_then(|f| f.take()) {
				a.weapon_icons.insert(id, (1 + tex.len(), sp.tex.w as f32, sp.tex.h as f32));
				push_sprite(&mut tex, &mut names, sp);
			}
		}
	}
	// The Items grid icons (frontend::ITEM_GRID): 0xea7e frame 0 is item 30's icon, taken above.
	if let Ok(mut h) = art::hud_sprites(l, rac_engine::texpack::hudrepl::enabled()) {
		for (j, &(icon, frame, ..)) in frontend::ITEM_GRID.iter().enumerate() {
			let Some(i) = h.icons.iter().find(|i| i.id == icon).copied().filter(|i| (frame as usize) < i.count) else { continue };
			if let Some(sp) = h.frames.get_mut(i.first + frame as usize).and_then(|f| f.take()) {
				a.pics.items_grid[j] = Some((1 + tex.len(), sp.tex.w as f32, sp.tex.h as f32));
				push_sprite(&mut tex, &mut names, sp);
			}
		}
	}
	a.pics.items_grid[0] = a.pics.items_grid[0].or(a.items.get(&0x1e).copied());
	if let Some(&g) = a.glove.first() { a.items.insert(crate::inventory::BOMB_GLOVE, g); } // the glove's icon, taken above
	load_fonts(l, disc, &mut tex, &mut a);
	finish_names(l, &mut tex, names);
	bare_items(&mut tex, &mut a); append_mod_images(&mut tex, &mut a); // [b116 C2] bare_items: after the pack's pictures
	(tex, a)
}

/// [b79 P3] The mods' own images after the level's art (nothing without a running mod); publish_omni hands their slots on.
/// [b83 PA] Their texture range `game_tex..mod_end` is kept for `set_hud_art_smooth` (rac1/omni_pc.rs `smooth_from`).
fn append_mod_images(tex: &mut Vec<Texture>, a: &mut HudArt) {
	a.game_tex = tex.len();
	a.mod_images = crate::omni::draw_art::images::append(tex);
	a.mod_end = tex.len();
	// [b84 D2] built before the mods finished loading (a savestate start): `App::late_mod_images` adds their images once they run
	LATE_DONE.store(crate::omni::tick_no() > 0, std::sync::atomic::Ordering::Relaxed);
}

/// True once this art holds the mods' images or the mods were running when it was built (nothing more to add).
static LATE_DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

impl App {
	/// [b84 D2] Savestate-start gap: R&C1 builds its HUD art at the first level BEFORE the mods finish loading, so their images (grids,
	/// icons) appeared only after the next level load. Called with every window event; once the mods run and the art has none of their
	/// images, they are appended as new HUD slots (nearest sampled: `hud_texture`) and handed to the mods' draw pass like a level's
	/// publish does. No mod = `omni::tick_no()` stays 0: nothing happens.
	pub(super) fn late_mod_images(&mut self) {
		use std::sync::atomic::Ordering::Relaxed;
		if LATE_DONE.load(Relaxed) || crate::omni::tick_no() == 0 {
			return;
		}
		let Some(gpu) = self.gpu.as_mut() else { return };
		LATE_DONE.store(true, Relaxed);
		let mut tex = Vec::new();
		let chains = crate::omni::draw_art::images::append(&mut tex);
		if tex.is_empty() {
			return;
		}
		// `append` numbers its slots 1 + index in `tex`; here each texture takes the next free slot instead.
		let slots: Vec<usize> = tex.iter().map(|t| gpu.hud_texture(None, t)).collect();
		self.art.mod_images = chains.into_iter().map(|c| c.into_iter().map(|(s, w, h)| (slots[s - 1], w, h)).collect()).collect();
		publish_omni(&self.art);
		eprintln!("omni: mod images added after the HUD art was built: {} textures", tex.len());
	}
}

/// The level's fonts (default, font 3, the shop panels' font 2) into `tex` and the slot table.
fn load_fonts(l: &Level, disc: &mut iso::Disc, tex: &mut Vec<Texture>, a: &mut HudArt) {
	crate::retail::glyphs::set_patch_for(l);
	glyphtex::begin();
	match crate::toc::font_glyph_tables(disc).and_then(|g| art::level_fonts(l, &g)) {
		Ok(mut fonts) if !fonts.is_empty() => {
			let f = fonts.remove(0);
			crate::retail::help_ctl_font::set_table(f.glyphs.iter().map(|g| (g.u as u8, g.v as u8, g.dy as i8, g.adv as u8)).collect());
			a.font = Some((1 + tex.len(), f.glyphs));
			tex.push(glyphtex::dress(1 + tex.len(), f.tex));
			// NOV-14.2b: font 3 (the last of the three level fonts).
			if let Some(f3) = fonts.pop() {
				a.font3 = Some((1 + tex.len(), f3.glyphs));
				tex.push(glyphtex::dress(1 + tex.len(), f3.tex));
			}
			// Font 2 (the shop panels' text).
			if let Some(f2) = fonts.pop() {
				a.font2 = Some((1 + tex.len(), f2.glyphs));
				tex.push(glyphtex::dress(1 + tex.len(), f2.tex));
			}
		}
		r => eprintln!("hud font: {:?}", r.err()),
	}
}

/// The title level's art (menu panel frame, icons) takes the pack's pictures (the logo and Press Start follow in app.rs); any other
/// level's HUD pictures start decoding now, so the GPU capture finds them ready on its first frames (texpack/hudprefetch.rs).
fn finish_names(l: &Level, tex: &mut [Texture], names: Vec<(usize, crate::texpack::name::TexName)>) {
	// Decoded images no capture took (an earlier level's prefetch, names never drawn) go first: the prefetch below counts this level's only.
	crate::texpack::hudrepl::drop_unused();
	if l.title {
		crate::texpack::front_hd::apply(tex, &names);
	} else {
		// the three text font pages (fx records 1..=3) go first: they are the biggest and every text prim samples them
		let fonts = (1..=3).filter_map(|k| crate::texpack::front_hd::fx_name(l, k));
		crate::texpack::hudprefetch::start(fonts.chain(names.into_iter().map(|(_, n)| n)).collect());
	}
}

/// [b116 C2] The item icons without their coloured square (icon_key.rs) for the mods (user 2026-12-05 "just delete the coloured bg"),
/// made from the pictures `tex` holds here: a texture pack's only on the title level (`finish_names` applies the pack there), the
/// disc's on every other level (the pack comes later through the GPU capture prefetch), so the mods' bare icons are the disc glyph
/// [b117, review RV116 n1]. A picture with no square to key gets no copy (the coloured one is drawn).
fn bare_items(tex: &mut Vec<Texture>, a: &mut HudArt) {
	let mut ids: Vec<u8> = a.items.keys().copied().collect();
	ids.sort_unstable();
	for id in ids {
		let (slot, w, h) = a.items[&id];
		if let Some(k) = tex.get(slot.wrapping_sub(1)).and_then(super::icon_key::bare) {
			a.items_bare.insert(id, (1 + tex.len(), w, h));
			tex.push(k);
		}
	}
}

/// Pushes a HUD sprite's texture, remembering its pack names (only with a texture pack): as PSMT8 and as PSMT8H, the first one the
/// pack has wins (`front_hd::apply`; the prefetch asks for both).
fn push_sprite(tex: &mut Vec<Texture>, names: &mut Vec<(usize, crate::texpack::name::TexName)>, sp: crate::hud::Sprite) {
	names.extend([sp.name, sp.name_h].into_iter().flatten().map(|n| (tex.len(), n)));
	tex.push(sp.tex);
}

/// Hands the mods' draw pass (omni/draw_art.rs) this level's default font and icon slots; called right after `set_hud_art` uploads the slots.
pub(super) fn publish_omni(a: &HudArt) {
	use crate::omni::draw_art::{defs, Art, Src};
	let icons = defs()
		.iter()
		.map(|d| match d.src {
			Src::Bolt => a.bolt.first().copied(),
			Src::Nano => a.orb.first().copied(),
			Src::Item(id) => a.items_bare.get(&id).or(a.items.get(&id)).copied(), // [b116 C2] without the coloured square
			Src::Hud(id) => a.weapon_icons.get(&id).copied(),
		})
		.collect();
	crate::omni::draw_art::set(Art { font: a.font.clone(), icons, images: a.mod_images.clone() });
	// [b83 PA] the mods' text in the sharp vector font unless the player keeps the game font (key `modtext`, rac1/omni_pc.rs)
	crate::omni::draw_font::set_sharp_text(crate::omni_pc::sharp_text(&crate::pcopts::PcOptions::load(&crate::pcopts::file())));
}
