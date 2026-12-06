//! The mods' draw list (OmniLoader ABI 1.2 `draw_submit`, src/omni/draw.rs) as the last 2D layer of the HUD pass: over the GS overlay (retail's
//! HUD and menus), the prompt model and the item previews. Both layers ("hud" and "menu") sit here: the overlay is one picture, so the renderer
//! cannot put a mod's HUD between retail's HUD and retail's menus.
//!
//! Zero cost without mods: `crate::omni::draw::current` answers `None` from one atomic load until a mod has submitted a non-empty list; no
//! buffer, no pipeline (the HUD alpha pipeline and the built-in font texture already exist) and no draw call are made. Both backends (Vulkan, DX12)
//! take the same path: wgpu quads in window pixels, mapped from the game's 512 x 448 space by `omni::draw_map::Layout`.
//!
//! Sharp HUD (`retail::ui_sharp`: Graphics row HUD = Sharp, window >= 896 px tall): the game-art quads (the game font's glyphs, the icons;
//! every texture past slot 0) take the edge-aware sampler of viewer/hudsharp.rs, the one the front end's art and the retail HUD's second,
//! window-resolution picture use, so a mod's text and icons are as crisp as the game's own. Solid rectangles and bars are painted into small
//! game-pixel pictures (omni/draw_mask.rs, exact coverage, in submit order) that take the same sampler, so a shape a mod builds from stacked
//! rects (a cut corner) is smoothed like retail art; the pictures are kept between frames while the rects stay the same (`MASKS`). A picture
//! too large for that falls back to plain quads. HUD = Original (or a window below 896 px): plain quads, nearest sampling, the classic look.
//! [b82 E] Sharp mod text (omni/draw_font.rs, R&C2): glyph quads (`GLYPH_TEX`) bind the glyph atlas, uploaded only when it changed
//! (`glyph_atlas`), with the plain HUD pipeline: they are placed 1:1 on window pixels, no reconstruction needed.

use super::*;
use crate::omni::draw_mask::{self, Piece, Run, Solid};
use crate::omni::draw_quads::build as plain_build;
use crate::omni::draw_font::TEX as GLYPH_TEX;
use crate::overlay::{Quad, FONT};
use std::sync::Mutex;

/// Slot marker of a mask picture's quad (past every HUD texture slot).
const MASK: usize = usize::MAX;

/// A kept solids piece: where it sits in game pixels and its texture, or the rects to draw as plain quads.
enum Kept {
	Mask { x: f32, y: f32, w: f32, h: f32, bind: wgpu::BindGroup },
	Plain(Vec<Solid>),
}

/// The pieces of one solids run of the last frame, valid while the same rects and the same visible game area come again.
struct Cached {
	solids: Vec<Solid>,
	clip: [i32; 4],
	pieces: Vec<Kept>,
}

/// Pictures of the mods' solids by run number (MAIN only; see STATE.md).
static MASKS: Mutex<Vec<Cached>> = Mutex::new(Vec::new());

/// The vertex and index buffers of the layer, kept between frames and grown when a frame needs more (MAIN only, like `MASKS`; the Gpu is created
/// once per process). Every frame uploads into the front of them with `write_buffer` before the pass's submit, and a split-view pass submits on
/// its own before the main one, so the uploads never overlap a draw that is still waiting.
static BUFFERS: Mutex<(Option<wgpu::Buffer>, Option<wgpu::Buffer>)> = Mutex::new((None, None));

/// [b82 E] The sharp-text glyph atlas on the GPU (omni/draw_font.rs): its generation, bind group (linear, clamped: 1:1 placed glyphs sample
/// exactly their texels, a HUD-scaled one is filtered), side and texture (b104 RV4-F1: kept; new glyphs write only their rows). MAIN only,
/// like `MASKS`.
static GLYPH_ATLAS: Mutex<Option<(u64, wgpu::BindGroup, f32, wgpu::Texture)>> = Mutex::new(None);
/// [PC] b106 FPS1 (RV4-F4): the mods' images uploaded once: per step of `draw_images::decoded` (flattened, in `append`'s order) its
/// bind group, made with the sampler kept here (a sampler of another device never matches: the cache starts again).
static MOD_IMAGES: Mutex<Option<(wgpu::Sampler, Vec<Option<wgpu::BindGroup>>)>> = Mutex::new(None);

/// [b104 RV4-F2] The quads and draw calls built for the last frame and what they were built from: the same list (`Arc` pointer), overlay
/// layout, window, sharp switches, game art and glyph-atlas generation give the same build, so it is reused instead of laid out again
/// (the lists change once per game tick, the display runs faster). MAIN only, like `MASKS`.
struct Built {
	frame: std::sync::Arc<crate::omni::draw::Frame>,
	art: Option<std::sync::Arc<crate::omni::draw_art::Art>>,
	layout: crate::omni::draw_map::Layout,
	key: [u64; 4],
	quads: Vec<Quad>,
	items: Vec<Item>,
}

static BUILT: Mutex<Option<Built>> = Mutex::new(None);

/// A buffer of at least `need` bytes for `usage`: the kept one while it is big enough, else a new one of the next power of two (at least 64 KiB,
/// at most the device's largest buffer).
fn kept_buffer(device: &wgpu::Device, slot: &mut Option<wgpu::Buffer>, label: &str, need: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
	if let Some(b) = slot.as_ref().filter(|b| b.size() >= need) {
		return b.clone();
	}
	let size = need.max(1).next_power_of_two().max(1 << 16).min(device.limits().max_buffer_size).max(need);
	let b = device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
	*slot = Some(b.clone());
	b
}

/// What one draw call binds.
#[derive(Clone, Copy)]
enum Src {
	Slot(usize),
	/// Piece `.1` of solids run `.0` in `MASKS`.
	Mask(usize, usize),
}

/// A draw call: the quads up to `to` (from the end of the previous item).
#[derive(Clone, Copy)]
struct Item {
	to: usize,
	src: Src,
}

/// Records that the last quad of `quads` is drawn with `src`: joins the previous call when it binds the same slot.
fn add_item(items: &mut Vec<Item>, quads: &[Quad], src: Src) {
	let same = |a: Src, b: Src| matches!((a, b), (Src::Slot(x), Src::Slot(y)) if x == y);
	match items.last_mut() {
		Some(last) if same(last.src, src) => last.to = quads.len(),
		_ => items.push(Item { to: quads.len(), src }),
	}
}

impl Gpu {
	/// [b82 E] `set_hud_art` with the textures from index `smooth_from` on (a pack's mod images, omni/draw_images.rs `append`) sampled
	/// LINEAR (clamped): an image the size chain shrinks (up to 1.41 : 1) is filtered instead of taking every n-th texel, so a plate's edges
	/// stay smooth. Magnified, the sharp HUD's filter reads texels directly (unchanged); with HUD = Original a magnified mod image is now
	/// bilinear instead of nearest. Slots as `set_hud_art` (texture i = slot 1 + i).
	/// [PC] b106 FPS1 (RV4-F4): a smooth texture whose size and texels equal step `i - smooth_from` of the decoded mod images (what
	/// `append` copies there) takes that step's bind group, uploaded at the first publish and kept, instead of a new upload per level.
	pub fn set_hud_art_smooth(&mut self, ts: &[crate::level::Texture], smooth_from: usize) {
		self.hud_textures.truncate(1);
		let flat: Vec<&crate::level::Texture> = crate::omni::draw_art::images::decoded_ready().map_or_else(Vec::new, |d| d.iter().flatten().collect());
		let mut kept = MOD_IMAGES.lock().unwrap_or_else(|e| e.into_inner());
		if !kept.as_ref().is_some_and(|k| k.0 == self.clamp_sampler) {
			*kept = Some((self.clamp_sampler.clone(), Vec::new()));
		}
		let cache = &mut kept.as_mut().expect("set above").1;
		cache.resize(flat.len(), None);
		for (i, t) in ts.iter().enumerate() {
			let b = if i >= smooth_from {
				let k = i - smooth_from;
				match flat.get(k).filter(|f| f.w == t.w && f.h == t.h && bytemuck::cast_slice::<[u8; 4], u8>(&f.rgba) == bytemuck::cast_slice::<[u8; 4], u8>(&t.rgba)) {
					Some(_) => cache[k].get_or_insert_with(|| self.upload(Some(t), &self.clamp_sampler)).clone(),
					None => self.upload(Some(t), &self.clamp_sampler),
				}
			} else {
				self.upload(Some(t), &self.nearest)
			};
			self.hud_textures.push(b);
		}
	}

	/// [b82 E] The glyph atlas of the sharp mod text, uploaded again when it changed; (bind group, side) or None (never drawn).
	fn glyph_atlas(&self) -> Option<(wgpu::BindGroup, f32)> {
		let mut kept = GLYPH_ATLAS.lock().unwrap_or_else(|e| e.into_inner());
		let era = kept.as_ref().map_or(0, |k| k.0);
		if let Some(u) = crate::omni::draw_font::upload_due(era) {
			let rows = u.rgba.len() as u32 / u.size.max(1);
			let fits = kept.as_ref().is_some_and(|k| k.2 == u.size as f32);
			if u.whole || !fits {
				// First upload, growth or clear: a new texture at the atlas size (the rows are then the whole atlas: `kept` era 0 or `whole`).
				let tex = self.device.create_texture(&wgpu::TextureDescriptor {
					label: Some("omni glyph atlas"),
					size: wgpu::Extent3d { width: u.size, height: u.size, depth_or_array_layers: 1 },
					mip_level_count: 1,
					sample_count: 1,
					dimension: wgpu::TextureDimension::D2,
					format: wgpu::TextureFormat::Rgba8Unorm,
					usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
					view_formats: &[],
				});
				let view = tex.create_view(&Default::default());
				let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
					label: Some("omni glyph atlas"),
					layout: &self.tex_layout,
					entries: &[
						wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
						wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.clamp_sampler) },
					],
				});
				*kept = Some((u.era, bind, u.size as f32, tex));
			}
			if let Some(k) = kept.as_mut() {
				// Only changed rows for a texture of another size (cannot happen: growth and clear send all rows): ask for all of it next time.
				k.0 = if u.whole || fits { u.era } else { 0 };
				if rows > 0 && (u.whole || fits) {
					self.queue.write_texture(
						wgpu::TexelCopyTextureInfo { texture: &k.3, mip_level: 0, origin: wgpu::Origin3d { x: 0, y: u.y0, z: 0 }, aspect: wgpu::TextureAspect::All },
						bytemuck::cast_slice(&u.rgba),
						wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(u.size * 4), rows_per_image: Some(rows) },
						wgpu::Extent3d { width: u.size, height: rows, depth_or_array_layers: 1 },
					);
				}
			}
		}
		kept.as_ref().map(|k| (k.1.clone(), k.2))
	}

	/// The previews, then the mods' layer (called in place of `pass_previews` by `draw_passes`).
	pub(super) fn pass_previews_omni(&self, pass: &mut wgpu::RenderPass<'_>, scene: &Scene, sw: f32, sh: f32) {
		self.pass_previews(pass, scene, sw, sh);
		self.pass_omni(pass, sw, sh);
	}

	/// The sharp layer: quads and draw calls in submit order (game-art quads as they are, solids as kept pictures).
	fn omni_sharp(&self, runs: Vec<Run>, layout: &crate::omni::draw_map::Layout, clip: [i32; 4], cache: &mut Vec<Cached>) -> (Vec<Quad>, Vec<Item>) {
		let (mut quads, mut items, mut ordinal) = (Vec::new(), Vec::new(), 0);
		for run in runs {
			match run {
				Run::Quads(v) => {
					for q in v {
						let tex = q.tex;
						quads.push(q);
						add_item(&mut items, &quads, Src::Slot(tex));
					}
				}
				Run::Solids(v) => {
					if cache.get(ordinal).is_none_or(|c| c.clip != clip || c.solids != v) {
						let pieces = draw_mask::pieces(&v, clip).into_iter().map(|p| self.keep(p)).collect();
						let fresh = Cached { solids: v, clip, pieces };
						if ordinal < cache.len() {
							cache[ordinal] = fresh;
						} else {
							cache.push(fresh);
						}
					}
					for (j, k) in cache[ordinal].pieces.iter().enumerate() {
						match k {
							Kept::Mask { x, y, w, h, .. } => {
								let [x0, y0] = layout.to_window(*x, *y);
								let [x1, y1] = layout.to_window(x + w, y + h);
								quads.push(Quad { tex: MASK, rect: [x0, y0, x1 - x0, y1 - y0], uv: [0.0, 0.0, 1.0, 1.0], colour: [1.0; 4], angle: 0.0, corners: None });
								items.push(Item { to: quads.len(), src: Src::Mask(ordinal, j) });
							}
							Kept::Plain(s) => {
								draw_mask::plain_quads(&mut quads, layout, s);
								if let Some(last) = items.last_mut().filter(|l| matches!(l.src, Src::Slot(FONT))) {
									last.to = quads.len();
								} else {
									items.push(Item { to: quads.len(), src: Src::Slot(FONT) });
								}
							}
						}
					}
					ordinal += 1;
				}
			}
		}
		cache.truncate(ordinal);
		(quads, items)
	}

	/// A piece as kept state: the picture uploaded (straight alpha, nearest sampler; the sharp shader does its own reconstruction).
	fn keep(&self, p: Piece) -> Kept {
		match p {
			Piece::Mask(m) => {
				let t = crate::level::Texture { w: m.w, h: m.h, rgba: m.rgba };
				Kept::Mask { x: m.x as f32, y: m.y as f32, w: m.w as f32, h: m.h as f32, bind: self.upload(Some(&t), &self.nearest) }
			}
			Piece::Plain(s) => Kept::Plain(s),
		}
	}

	fn pass_omni(&self, pass: &mut wgpu::RenderPass<'_>, sw: f32, sh: f32) {
		if self.mods_hidden {
			return; // [PC] a modern page covers the overlay the mods' shapes sit on (the host's `mods_hidden`)
		}
		let Some(frame) = crate::omni::draw::current() else { return };
		let Some((_, _, layout)) = crate::omni::draw::view() else { return };
		let art = crate::omni::draw_art::get();
		// [PC] a refused sharp HUD shader (pipe_guard.rs) = the plain layer: no sharp vertex data is written or drawn.
		let sharp_pipe = (crate::pack::get().ui_sharp)(sh as u32).then(|| super::hudsharp::pipelines(&self.device, &self.pipeline, &self.tex_layout, self.config.format, self.depth_format).map(|p| &p[0])).flatten();
		let sharp = sharp_pipe.is_some();
		// A fixed budget (64K quads, a few MB of buffers that stay allocated), and never more than the device's largest buffer holds.
		let max_quads = crate::omni::draw_quads::quad_budget(self.device.limits().max_buffer_size, std::mem::size_of::<Vertex>() as u64);
		let mut cache = MASKS.lock().unwrap_or_else(|e| e.into_inner());
		crate::omni::draw_font::begin_frame(layout.scale()[1]); // [b82 E] a new window scale / a full atlas starts the glyphs over
		// [b104 RV4-F2] the build of the last frame when nothing it depends on changed (the glyph generation after `begin_frame`: a clear misses).
		let key = [(sw.to_bits() as u64) << 32 | sh.to_bits() as u64, sharp as u64 | (crate::omni::draw_font::sharp_on() as u64) << 1 | (crate::omni::draw_quads::square_text() as u64) << 2, max_quads as u64, crate::omni::draw_font::generation()];
		let mut built = BUILT.lock().unwrap_or_else(|e| e.into_inner());
		let same = built.as_ref().is_some_and(|b| {
			std::sync::Arc::ptr_eq(&b.frame, &frame) && b.layout == layout && b.key == key && match (&b.art, &art) {
				(Some(a), Some(c)) => std::sync::Arc::ptr_eq(a, c),
				(None, None) => true,
				_ => false,
			}
		});
		let (mut quads, items) = if let Some(b) = built.as_ref().filter(|_| same) {
			(b.quads.clone(), b.items.clone())
		} else if sharp {
			let [gx0, gy0] = layout.to_game(0.0, 0.0);
			let [gx1, gy1] = layout.to_game(sw, sh);
			let clip = [gx0.min(gx1).floor() as i32, gy0.min(gy1).floor() as i32, gx0.max(gx1).ceil() as i32, gy0.max(gy1).ceil() as i32];
			self.omni_sharp(draw_mask::build(&frame, &layout, art.as_deref(), max_quads), &layout, clip, &mut cache)
		} else {
			cache.clear();
			let quads = plain_build(&frame, &layout, art.as_deref(), max_quads);
			let mut items = Vec::new();
			for i in 0..quads.len() {
				add_item(&mut items, &quads[..=i], Src::Slot(quads[i].tex));
			}
			(quads, items)
		};
		if !same {
			// The generation AFTER the build (new glyphs raised it): the next frame with the same list then matches.
			let key = [key[0], key[1], key[2], crate::omni::draw_font::generation()];
			*built = Some(Built { frame: frame.clone(), art: art.clone(), layout, key, quads: quads.clone(), items: items.clone() });
		}
		drop(built);
		if quads.is_empty() {
			return;
		}
		// [b82 E] Sharp-text quads carry their UV in atlas texels: the atlas as uploaded now (it can grow while the list is built).
		let glyphs = if quads.iter().any(|q| q.tex == GLYPH_TEX) { self.glyph_atlas() } else { None };
		if let Some((_, side)) = &glyphs {
			for q in quads.iter_mut().filter(|q| q.tex == GLYPH_TEX) {
				q.uv = q.uv.map(|v| v / side);
			}
		}
		// [PC] HUD position / scale (Display rows, handler/hud_place.rs): a mod's HUD in a top corner moves with the retail HUD there.
		if let Some(p) = self.hud_place {
			for q in &mut quads {
				q.rect = crate::viewer::hud_place::map_rect(q.rect, sw, sh, p);
			}
		}
		// Solids pieces come on top of the glyph budget: the draw calls keep to the quads that fit.
		let (mut quads, items) = (quads, items);
		quads.truncate(max_quads);
		let items: Vec<Item> = items.into_iter().map(|it| Item { to: it.to.min(quads.len()), src: it.src }).collect();
		let mut verts = Vec::with_capacity(quads.len() * 4);
		let mut idx = Vec::with_capacity(quads.len() * 6);
		for q in &quads {
			let [x, y, w, h] = q.rect;
			let base = verts.len() as u32;
			for (px, py, u, v) in [(x, y, q.uv[0], q.uv[1]), (x + w, y, q.uv[2], q.uv[1]), (x + w, y + h, q.uv[2], q.uv[3]), (x, y + h, q.uv[0], q.uv[3])] {
				verts.push(Vertex { pos: [px / sw * 2.0 - 1.0, 1.0 - py / sh * 2.0, 0.0], uv: [u, v], normal: [0.0; 3], colour: q.colour, light: if sharp && q.tex != FONT && q.tex != GLYPH_TEX { q.uv } else { [0.0; 4] } });
			}
			idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
		}
		let (vdata, idata): (&[u8], &[u8]) = (bytemuck::cast_slice(&verts), bytemuck::cast_slice(&idx));
		let (vb, ib) = {
			let mut kept = BUFFERS.lock().unwrap_or_else(|e| e.into_inner());
			(kept_buffer(&self.device, &mut kept.0, "omni vertices", vdata.len() as u64, wgpu::BufferUsages::VERTEX), kept_buffer(&self.device, &mut kept.1, "omni indices", idata.len() as u64, wgpu::BufferUsages::INDEX))
		};
		self.queue.write_buffer(&vb, 0, vdata);
		self.queue.write_buffer(&ib, 0, idata);
		// The previews left their own viewport, scissor and uniforms bound.
		let [_, _, fw, fh] = self.upscale.hud_rect([0.0, 0.0, sw, sh]); // [PC] RAC_UPSCALE (upscale/slot.rs): the HUD pass is at the window size
		pass.set_viewport(0.0, 0.0, fw, fh, 0.0, 1.0);
		pass.set_scissor_rect(0, 0, fw as u32, fh as u32);
		pass.set_bind_group(0, &self.ubind, &[]);
		pass.set_vertex_buffer(0, vb.slice(0..vdata.len() as u64));
		pass.set_index_buffer(ib.slice(0..idata.len() as u64), wgpu::IndexFormat::Uint32);
		// One draw per run of quads that share a texture (the built-in font, the game font, icons, a solids picture), in list order.
		let mut from = 0;
		for it in &items {
			let (bind, sharp_here) = match it.src {
				Src::Slot(GLYPH_TEX) => (glyphs.as_ref().map(|g| &g.0), false),
				Src::Slot(tex) => (self.hud_textures.get(tex), tex != FONT),
				Src::Mask(n, j) => (cache.get(n).and_then(|c| c.pieces.get(j)).and_then(|k| if let Kept::Mask { bind, .. } = k { Some(bind) } else { None }), true),
			};
			if let Some(bind) = bind {
				pass.set_pipeline(sharp_pipe.filter(|_| sharp_here).unwrap_or(&self.hud_pipeline[0]));
				pass.set_bind_group(1, bind, &[]);
				pass.draw_indexed(from as u32 * 6..it.to as u32 * 6, 0, 0..1);
			}
			from = it.to;
		}
	}
}
