//! [PC] Snow & sand, build 88 (b88\D\DESIGN.md sections 3-4): the GPU side of the knee-deep snow layer (mesh: layer_mesh.rs) and the
//! sand crater mesh (crater_mesh.rs), one pipeline of layer.wgsl drawn in the level pass after the prints, depth write on. The layer
//! reads the tile pool (tiles_gpu.rs: the carve / melt / compaction / rim field and the clear map) in its vertex shader. Look knobs
//! (RAC_TUNE): gfx_layer_spark sparkle, gfx_layer_ao carve tint, gfx_layer_rim rim height (m), gfx_layer_noise puff noise (m).
//! Build 89 (R35, review 88 A-M2): the crater mesh has its own blended pipeline (layer.wgsl `vs_crater` / `fs_crater`), is built on
//! its own worker (layer_job.rs `CraterJob`) and drawn per texture run like the layer; its rows (the craters it shows, the hole
//! radius and ground plane of each) go to the terrain's hole test only while it is drawn ([b90] K2: `crater_step`, run by
//! prepare.rs before the level pass, so the holes and the bowl change in the same frame).
use super::super::*;

/// [b128 X] the replay of the blended moby texels over the layer (RV127_A m1).
pub(super) mod replay;
use super::crater_mesh::CraterU;
use super::gpu::GroundEnv;
use super::layer_job::{CraterDone, CraterJob, LayerBufs, LayerJob};
use super::surface::NO_TEX;
use super::GroundFx;

const WGSL: &str = include_str!("layer.wgsl");
/// Uniform bytes (struct LU): 10 rows, the ring table, the crater rows.
const U_BYTES: usize = 10 * 16 + (super::tiles::RING * super::tiles::RING) as usize * 16 + crate::ground_crater::GPU_ROWS * 16;
/// The layer's default draw range (m) when the player sets none.
pub const RANGE_M: f32 = 40.0;

/// The most layer triangles per quality level (Off, Low, Medium, High) and the extra coarsening at Low.
pub fn cap(level: u8) -> (usize, u32) {
	match level {
		0 | 1 => (50_000, 1),
		2 => (100_000, 0),
		_ => (160_000, 0),
	}
}

/// The full shader (the layer and the crater profile's constants; [b90] K7: no longer the unused `crater_dz` twin).
pub fn source() -> String {
	format!("{WGSL}\n{}", crate::ground_crater::wgsl_consts())
}

pub(super) struct LayerRes {
	key: (wgpu::TextureFormat, wgpu::TextureFormat, u32),
	pipe: wgpu::RenderPipeline,
	/// The crater mesh's pipeline (blended: the outer rim fades into the sand under it).
	cpipe: wgpu::RenderPipeline,
	layout: wgpu::BindGroupLayout,
	ubuf: wgpu::Buffer,
	sampler: wgpu::Sampler,
	/// The bind group and the tile textures' generation it holds.
	bind: Option<(wgpu::BindGroup, u64)>,
	/// The layer's front / back buffers (layer_job.rs: built by the worker, copied in pieces).
	mesh: LayerBufs,
	/// The crater mesh's front / back buffers, its worker, the rows of the front mesh and of the one being copied.
	craters: LayerBufs,
	cjob: Option<CraterJob>,
	crows: CraterU,
	crows_next: Option<CraterU>,
	/// [b90] K5 (review 89 A-m5): the newest worker answer, waiting while a copy is in progress (started after its swap).
	cpending: Option<CraterDone>,
	/// [b90] K2 / K3 (review 89 A-m1, A-m2): this frame's `crater_step` wrote `crows` into the terrain's hole rows, so this frame's
	/// `draw_layer` draws the crater mesh (taken there: hole and bowl in the same frame, per split-view half).
	cut: bool,
	/// [b157] this frame's `draw_layer` took `cut` (the crater mesh drew `crows`): what the later lava pass reads (`drawn_craters`),
	/// after `cut` is gone; cleared by the next `crater_step`.
	drawn: bool,
	/// [b128 X] the mask / restore pipelines of the blend replay over the layer (replay.rs), made at its first frame.
	replay: Option<replay::Replay>,
}

/// The level's texture side the layer samples (D2f): the texture bind group layout (group 1) and the scene's bind groups by slot key.
pub(super) struct LayerTex<'a> {
	pub layout: &'a wgpu::BindGroupLayout,
	pub groups: &'a [wgpu::BindGroup],
	pub slots: &'a std::collections::HashMap<u32, usize>,
}

impl LayerTex<'_> {
	/// The bind group of texture slot key `key` (the full key, then the same texture under another CLAMP wrap; none / `NO_TEX` = group
	/// 0: the vertex then says untextured). [b92 L] The old fallback, the key's low byte with wrap 0, found no slot for a terrain texture
	/// drawn only with a CLAMP wrap and drew group 0 = another texture.
	fn slot(&self, key: u32) -> usize {
		slot_of(self.slots, key).filter(|&s| s < self.groups.len()).unwrap_or(0)
	}
}

/// `LayerTex::slot`'s lookup: `key`, else the same texture (`KEY_MASK`) under each wrap (bits 26..27) and no K code.
fn slot_of(slots: &std::collections::HashMap<u32, usize>, key: u32) -> Option<usize> {
	if key == NO_TEX {
		return None;
	}
	let bare = key & crate::mobies::KEY_MASK;
	slots.get(&key).or_else(|| (0..4u32).find_map(|w| slots.get(&(bare | w << crate::shrubs::WRAP_SHIFT)))).copied()
}

impl LayerRes {
	fn new(device: &wgpu::Device, format: wgpu::TextureFormat, depth_format: wgpu::TextureFormat, tex_layout: &wgpu::BindGroupLayout) -> LayerRes {
		let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("snow layer"), source: wgpu::ShaderSource::Wgsl(crate::devtune::wgsl("ground_layer", std::borrow::Cow::Owned(source()))) });
		let tex = |binding: u32, dim: wgpu::TextureViewDimension| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: dim, multisampled: false }, count: None };
		let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
			label: Some("snow layer"),
			entries: &[
				wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
				tex(1, wgpu::TextureViewDimension::D2Array),
				tex(2, wgpu::TextureViewDimension::D2),
				wgpu::BindGroupLayoutEntry { binding: 3, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
			],
		});
		let ubuf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("snow layer"), size: U_BYTES as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
		let sampler = device.create_sampler(&wgpu::SamplerDescriptor { label: Some("snow layer"), mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
		let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("snow layer"), bind_group_layouts: &[Some(&layout), Some(tex_layout)], immediate_size: 0 });
		let samples = msaa();
		// [b128 X] both mark the stencil of every sample they draw (replay.rs `MARK`; read only by the blend replay of a snow-layer frame).
		let depth = Some(wgpu::DepthStencilState { format: depth_format, depth_write_enabled: Some(true), depth_compare: Some(wgpu::CompareFunction::LessEqual), stencil: replay::mark(), bias: Default::default() });
		let vtx = [Some(wgpu::VertexBufferLayout { array_stride: 64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4] })];
		let make = |label: &str, vs: &str, fs: &str, blend: Option<wgpu::BlendState>| {
			device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
				label: Some(label),
				layout: Some(&pl),
				vertex: wgpu::VertexState { module: &module, entry_point: Some(vs), compilation_options: Default::default(), buffers: &vtx },
				fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some(fs), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })] }),
				primitive: Default::default(),
				depth_stencil: depth.clone(),
				multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
				multiview_mask: None,
				cache: None,
			})
		};
		let pipe = make("snow layer", "vs_layer", "fs_layer", None);
		// The target's alpha stays 1 (One / OneMinusSrcAlpha over an opaque target).
		let over = wgpu::BlendState {
			color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::SrcAlpha, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
			alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
		};
		let cpipe = make("sand craters", "vs_crater", "fs_crater", Some(over));
		LayerRes { key: (format, depth_format, samples), pipe, cpipe, layout, ubuf, sampler, bind: None, mesh: LayerBufs::default(), craters: LayerBufs::default(), cjob: None, crows: CraterU::ZERO, crows_next: None, cpending: None, cut: false, drawn: false, replay: None }
	}

	/// No crater mesh: nothing drawn, nothing copied, no rows; answers in flight are dropped.
	fn clear_craters(&mut self, sent: &mut Vec<crate::ground_crater::Crater>) {
		self.craters.clear();
		self.crows = CraterU::ZERO;
		self.crows_next = None;
		self.cpending = None;
		self.cut = false;
		self.drawn = false;
		if let Some(j) = self.cjob.as_mut() {
			j.forget(sent);
		}
		sent.clear();
	}
}

/// The uniform bytes (struct LU in layer.wgsl).
fn uniform(env: &GroundEnv<'_>, u: &Uniforms, clock: f32, depth: f32, range: f32, origin: [f32; 2], ring: &[[i32; 4]], crows: &CraterU) -> Vec<u8> {
	let t = crate::devtune::f32;
	let l = normalise([t("gfx_lx", 0.55), t("gfx_ly", 0.35), t("gfx_lz", 0.76)]);
	let mut r: Vec<[f32; 4]> = env.view_proj.to_vec();
	r.push([env.eye[0], env.eye[1], env.eye[2], clock]);
	r.push(u.fog_colour);
	r.push(u.fog);
	r.push([l[0], l[1], l[2], t("gfx_lit", 0.7)]);
	r.push([depth, range, origin[0], origin[1]]);
	r.push([t("gfx_layer_spark", 0.8), t("gfx_layer_ao", 0.6), t("gfx_layer_rim", 0.06), t("gfx_layer_noise", 0.02)]);
	let mut b: Vec<u8> = bytemuck::cast_slice(&r).to_vec();
	let n = (super::tiles::RING * super::tiles::RING) as usize;
	let mut ring = ring.to_vec();
	ring.resize(n, [0, 0, -1, 0]);
	b.extend_from_slice(bytemuck::cast_slice(&ring[..n]));
	b.extend_from_slice(bytemuck::bytes_of(crows));
	b
}

impl GroundFx {
	/// The layer's pipelines and buffers for these target formats (made, or remade when they change: the workers start over).
	/// False = none (a refused shader turned the effect off, `pipe_guard`).
	fn ensure_res(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat, depth_format: wgpu::TextureFormat, tex_layout: &wgpu::BindGroupLayout) -> bool {
		let key = (format, depth_format, msaa());
		if self.layer_gpu.as_ref().is_none_or(|r| r.key != key) {
			self.layer_gpu = super::super::pipe_guard::guard(device, super::super::pipe_guard::Effect::Snow, || LayerRes::new(device, format, depth_format, tex_layout));
			self.layer = None;
			self.craters.clear();
		}
		self.layer_gpu.is_some()
	}

	/// [b90] K2 / K3 / K5 (review 89 A-m1, A-m2, A-m5, A-n1): the crater mesh's frame work, run by prepare.rs `ground_prepare` BEFORE
	/// the level pass (after the tile pool's `prepare`, which makes the tile textures the mesh's bind group holds): the worker's tick,
	/// the newest answer started only when no copy runs (a copy in progress is never restarted), one copy piece, the mesh's rows
	/// promoted on exactly its swap. Returns the rows for the terrain's hole test (viewer.rs `crater_hole`) when this frame's
	/// `draw_layer` draws the crater mesh (`cut`): the holes and the drawn bowl change in the same frame. Same gates as `draw_layer`;
	/// the Classic half of the split view touches nothing (its `draw_layer` returns at the same gate). `formats` = (colour, depth) of
	/// the level pass; `has_tex` = the level has texture bind groups.
	#[allow(clippy::too_many_arguments)]
	pub(super) fn crater_step(&mut self, device: &wgpu::Device, queue: &GatedQueue, formats: (wgpu::TextureFormat, wgpu::TextureFormat), tex_layout: &wgpu::BindGroupLayout, surf: &super::Surface, warp: bool, has_tex: bool) -> Option<CraterU> {
		if !crate::splitview::fx(true) {
			return None;
		}
		if let Some(r) = self.layer_gpu.as_mut() {
			r.cut = false;
			r.drawn = false;
		}
		if crate::snow_option::level() == 0 {
			// A-n1: switched Off, the old mesh and rows go (switched on again, only a new answer is drawn).
			if let Some(r) = self.layer_gpu.as_mut() {
				r.clear_craters(&mut self.craters);
			}
			self.craters.clear();
			return None;
		}
		if warp || surf.is_empty() || surf.id != self.surface || !has_tex || super::super::pipe_guard::off(super::super::pipe_guard::Effect::Snow) {
			return None;
		}
		let craters = self.crater_list();
		if craters.is_empty() {
			if let Some(r) = self.layer_gpu.as_mut() {
				r.clear_craters(&mut self.craters);
			}
			self.craters.clear();
			return None;
		}
		if self.tiles_gpu.is_none() || !self.ensure_res(device, formats.0, formats.1, tex_layout) {
			return None;
		}
		let res = self.layer_gpu.as_mut()?;
		// Build 89 (review 88 A-M2): the crater worker builds; this thread sends the list and copies a finished mesh in pieces.
		if res.cjob.is_none() {
			res.cjob = CraterJob::new();
		}
		if let Some(job) = res.cjob.as_mut() {
			let (new_surface, done) = job.tick(surf, &craters, &mut self.craters);
			if new_surface {
				res.craters.clear();
				res.crows = CraterU::ZERO;
				res.crows_next = None;
				res.cpending = None;
			}
			if done.is_some() {
				res.cpending = done;
			}
		}
		if res.craters.idle() {
			if let Some(d) = res.cpending.take() {
				res.craters.start(d.mesh.built, d.ms, Some(d.mesh.geom));
				res.crows_next = Some(d.mesh.rows);
			}
		}
		if res.craters.pump(device, queue, "craters") {
			if let Some(r) = res.crows_next.take() {
				res.crows = r;
			}
		}
		res.cut = res.craters.shown();
		res.cut.then_some(res.crows)
	}

	/// [b97] The rows of the craters this frame's `crater_step` cut the terrain's holes for (`cut`), zero when it cut none: what the
	/// ground decal's uniform carries (gpu.rs `draw`; the same rows as the layer's uniform gives `fs_crater`, never a second list).
	pub(super) fn shown_rows(&self) -> CraterU {
		self.layer_gpu.as_ref().filter(|r| r.cut).map_or(CraterU::ZERO, |r| r.crows)
	}

	/// [b116 R] (review RV116 m2) The craters behind `shown_rows`: the ones this frame's crater mesh draws, none when it draws none
	/// (Snow & sand off or refused, no level textures, the mesh not built yet). The fire's list (particle_fx.rs `fire_ground`): only
	/// there does a patch lose its scorch decal and its flames go down into the bowl.
	pub(in crate::viewer) fn shown_craters(&self) -> Vec<crate::ground_crater::Crater> {
		super::crater_mesh::craters_of(&self.shown_rows())
	}

	/// [b157] The craters this frame's `draw_layer` drew (the passes after the level pass: `shown_craters` is empty once `draw_layer`
	/// took `cut`). The lava surface leaves them alone (lavafx.rs `with_craters`).
	pub(in crate::viewer) fn drawn_craters(&self) -> Vec<crate::ground_crater::Crater> {
		self.layer_gpu.as_ref().filter(|r| r.drawn).map_or_else(Vec::new, |r| super::crater_mesh::craters_of(&r.crows))
	}

	/// Draws the raised snow layer and the crater mesh (after the prints; the crater mesh only when this frame's `crater_step` cut
	/// its holes). True = it changed the pass's bind groups 0 and 1.
	pub(super) fn draw_layer(&mut self, pass: &mut wgpu::RenderPass<'_>, surf: &super::Surface, env: &GroundEnv<'_>, u: &Uniforms, tex: &LayerTex<'_>) -> bool {
		let level = crate::snow_option::level();
		if level == 0 || env.warp || surf.is_empty() || surf.id != self.surface || tex.groups.is_empty() || !crate::splitview::fx(true) || super::super::pipe_guard::off(super::super::pipe_guard::Effect::Snow) {
			return false;
		}
		// [b90] K2: taken, so a frame whose step did not run (or did not cut) never draws the bowl over uncut terrain.
		let cut = self.layer_gpu.as_mut().is_some_and(|r| std::mem::take(&mut r.cut));
		if let Some(r) = self.layer_gpu.as_mut() {
			r.drawn = cut; // [b157] for the lava pass after the level pass (`drawn_craters`)
		}
		let tune = crate::ground_tune::get();
		let depth = tune.snow_depth_m();
		let origin = self.clear_origin();
		let layer_on = self.has_snow && depth > 0.0;
		if !layer_on && self.layer.take().is_some() {
			// The worker ends; switched on again, a new one builds from scratch.
			if let Some(r) = self.layer_gpu.as_mut() {
				r.mesh.clear();
			}
		}
		if !layer_on && !cut {
			return false;
		}
		if self.tiles_gpu.is_none() || !self.ensure_res(env.device, env.format, env.depth_format, tex.layout) {
			return false;
		}
		let Some(tg) = self.tiles_gpu.as_ref() else { return false };
		let Some(res) = self.layer_gpu.as_mut() else { return false };
		let range = tune.snow_range(RANGE_M);
		if layer_on {
			// D2f: the worker builds (layer_job.rs); this thread sends the eye and copies a finished mesh in pieces.
			if self.layer.is_none() {
				self.layer = LayerJob::new();
				res.mesh.clear();
			}
			if let Some(job) = self.layer.as_mut() {
				let (cap, coarse) = cap(level);
				let t = job.tick(surf, env.eye, range, coarse, cap, res.mesh.idle());
				if t.new_surface {
					res.mesh.clear();
				}
				if let Some((b, ms)) = t.built {
					res.mesh.start(b, ms, None);
				}
				res.mesh.pump(env.device, env.queue, "layer");
			}
		}
		let craters_on = cut && res.craters.shown();
		if !res.mesh.shown() && !craters_on {
			return false;
		}
		let ring = self.pool.as_ref().map_or_else(Vec::new, |p| p.ring_rows());
		// [b104 KN2] Row 0 z = 2 B while the terrain morphs by view depth (prepare.rs `lod_s`): `vs_crater` follows the drawn LOD.
		let mut crows = res.crows;
		crows.0[0][2] = self.lod_s;
		env.queue.write_buffer(&res.ubuf, 0, &uniform(env, u, self.clock, if layer_on { depth } else { 0.0 }, range, origin, &ring, &crows));
		if res.bind.as_ref().is_none_or(|b| b.1 != self.tiles_gen) {
			let bind = env.device.create_bind_group(&wgpu::BindGroupDescriptor {
				label: Some("snow layer"),
				layout: &res.layout,
				entries: &[
					wgpu::BindGroupEntry { binding: 0, resource: res.ubuf.as_entire_binding() },
					wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&tg.array) },
					wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&tg.clear_view) },
					wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&res.sampler) },
				],
			});
			res.bind = Some((bind, self.tiles_gen));
		}
		super::super::passtime::lap(pass, "level before snow layer"); // RAC_GPU_PASSES: the layer's own GPU time (the lap below)
		pass.set_bind_group(0, &res.bind.as_ref().expect("made").0, &[]);
		// The ground's own texture per run (group 1 = the level's texture bind group of the run's slot key).
		let mut last = usize::MAX;
		let mut bind = |pass: &mut wgpu::RenderPass<'_>, key: u32| {
			let slot = tex.slot(key);
			if slot != last {
				pass.set_bind_group(1, &tex.groups[slot], &[]);
				last = slot;
			}
		};
		if res.mesh.shown() {
			pass.set_pipeline(&res.pipe);
			res.mesh.draw(pass, &mut bind);
		}
		if craters_on {
			pass.set_pipeline(&res.cpipe);
			res.craters.draw(pass, &mut bind);
			// [b96] prints inside a shown crater, on the crater floor (gpu.rs `crater_decal`); [b97] m1: only while a live print tile
			// lies within a shown crater's reach.
			let live = self.field.is_some() && super::gpu::prints_reach_craters(&self.tiles, &res.crows);
			super::gpu::crater_decal(pass, self.gpu.as_ref(), &res.craters, live);
		}
		super::super::passtime::lap(pass, "snow layer");
		true
	}
}

impl GroundFx {
	/// [PC] b126 Q8d/Q8e: the snow layer will draw this frame (the gates of `draw_layer`), so the level pass copies its depth before
	/// the layer for the particle pass (partfx/pre_depth.rs). `groups` = the level has bind groups (`draw_layer`'s `tex.groups`).
	/// Sand levels (no layer) and craters alone never copy.
	pub(in crate::viewer) fn layer_depth_due(&self, surf: &super::Surface, warp: bool, groups: bool) -> bool {
		let surf_ok = !surf.is_empty() && surf.id == self.surface && groups;
		let fx_ok = crate::splitview::fx(true) && !super::super::pipe_guard::off(super::super::pipe_guard::Effect::Snow);
		let mesh = self.layer_gpu.as_ref().is_some_and(|r| r.mesh.shown() || !r.mesh.idle());
		copy_needed(crate::snow_option::level(), warp, surf_ok, fx_ok, self.has_snow, crate::ground_tune::get().snow_depth_m(), mesh)
	}

	/// [b127 GX] Whether the level pass draws the blended moby texels after the ground this frame (gpu/draw/pass_world/blend.rs):
	/// when the snow layer (`layer_depth_due`) or a sand crater mesh draws, both paint the ground over anything blended before them.
	pub(in crate::viewer) fn blend_after_ground(&self, surf: &super::Surface, warp: bool, groups: bool) -> bool {
		let craters = self.layer_gpu.as_ref().is_some_and(|r| r.craters.shown());
		let surf_ok = !surf.is_empty() && surf.id == self.surface && groups;
		let fx_ok = crate::splitview::fx(true) && !super::super::pipe_guard::off(super::super::pipe_guard::Effect::Snow);
		self.layer_depth_due(surf, warp, groups) || blend_late(crate::snow_option::level(), warp, surf_ok, fx_ok, craters)
	}
}

impl GroundFx {
	/// [b128 X] The stencil reference the level tail sets before the ground on a snow-layer frame (replay.rs step 1: the layer and the
	/// crater mesh write it into every sample they draw).
	pub(in crate::viewer) fn replay_reference(&self) -> u32 {
		replay::MARK
	}

	/// [b128 X] Step 2 of the blend replay (replay.rs): depth 0 on every sample the layer / crater mesh did not mark this frame. False =
	/// no layer resources or the replay's pipelines were refused (`pipe_guard`): the caller replays nothing.
	pub(in crate::viewer) fn replay_mask(&mut self, device: &wgpu::Device, pass: &mut wgpu::RenderPass<'_>) -> bool {
		let Some(res) = self.layer_gpu.as_mut() else { return false };
		if res.replay.is_none() {
			let (format, depth_format, samples) = res.key;
			res.replay = super::super::pipe_guard::guard(device, super::super::pipe_guard::Effect::Snow, || replay::Replay::new(device, format, depth_format, samples));
		}
		let Some(r) = res.replay.as_ref() else { return false };
		r.mask(pass);
		true
	}

	/// [b128 X] Step 4: the depth copy `copy` back on every unmarked sample (after `replay_mask` answered true).
	pub(in crate::viewer) fn replay_restore(&mut self, device: &wgpu::Device, pass: &mut wgpu::RenderPass<'_>, copy: &wgpu::TextureView) {
		if let Some(r) = self.layer_gpu.as_mut().and_then(|res| res.replay.as_mut()) {
			r.restore(device, pass, copy);
		}
	}
}

/// The crater half of `blend_after_ground`: Snow & sand on, no warp, the listed surface, the effect allowed, a crater mesh shown.
fn blend_late(level: u8, warp: bool, surf_ok: bool, fx_ok: bool, craters: bool) -> bool {
	level != 0 && !warp && surf_ok && fx_ok && craters
}

/// The pure decision of `layer_depth_due`: Snow & sand on, no warp, the listed surface, the effect allowed, a snow layer of some
/// depth and a mesh shown (or being copied in).
fn copy_needed(level: u8, warp: bool, surf_ok: bool, fx_ok: bool, has_snow: bool, depth_m: f32, mesh: bool) -> bool {
	level != 0 && !warp && surf_ok && fx_ok && has_snow && depth_m > 0.0 && mesh
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_depth_copy_needs_every_gate() {
		assert!(copy_needed(2, false, true, true, true, 0.3, true), "all on: copied");
		assert!(!copy_needed(0, false, true, true, true, 0.3, true), "Snow & sand off");
		assert!(!copy_needed(2, true, true, true, true, 0.3, true), "warp");
		assert!(!copy_needed(2, false, false, true, true, 0.3, true), "another surface");
		assert!(!copy_needed(2, false, true, false, true, 0.3, true), "effect refused / split half");
		assert!(!copy_needed(2, false, true, true, false, 0.3, true), "sand level: no layer");
		assert!(!copy_needed(2, false, true, true, true, 0.0, true), "snowdepth 0");
		assert!(!copy_needed(2, false, true, true, true, 0.3, false), "no mesh yet");
	}

	/// [b127 GX] A shown crater mesh alone (a sand level: no layer, no copy) also moves the blends after the ground.
	#[test]
	fn a_crater_mesh_moves_the_blends_after_the_ground() {
		assert!(blend_late(2, false, true, true, true), "crater shown");
		assert!(!blend_late(2, false, true, true, false), "no crater shown");
		assert!(!blend_late(0, false, true, true, true), "Snow & sand off");
		assert!(!blend_late(2, true, true, true, true), "warp");
		assert!(!blend_late(2, false, false, true, true), "another surface");
		assert!(!blend_late(2, false, true, false, true), "effect refused / split half");
	}

	#[test]
	fn the_layer_shader_validates() {
		let m = naga::front::wgsl::parse_str(&source()).expect("parse");
		let mut v = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all());
		v.validate(&m).expect("valid");
		let lu = m.types.iter().find(|(_, t)| t.name.as_deref() == Some("LU")).expect("struct LU");
		if let naga::TypeInner::Struct { span, .. } = lu.1.inner {
			assert_eq!(span as usize, U_BYTES, "struct LU = the uniform bytes");
		}
	}

	#[test]
	fn a_slot_falls_back_to_the_same_texture_under_any_wrap() {
		let w = |k: u32| k << crate::shrubs::WRAP_SHIFT;
		let slots: std::collections::HashMap<u32, usize> = [(5 | w(2), 7), (0x1_0005, 3), (9, 4)].into_iter().collect();
		assert_eq!(slot_of(&slots, 5 | w(2)), Some(7), "the exact key");
		assert_eq!(slot_of(&slots, 5), Some(7), "terrain texture 5 drawn only with CLAMP v: its slot, not group 0");
		assert_eq!(slot_of(&slots, 0x1_0005 | w(1)), Some(3), "a moby key under another wrap");
		assert_eq!(slot_of(&slots, 6), None, "no slot of that texture");
		assert_eq!(slot_of(&slots, NO_TEX), None);
	}

	#[test]
	fn the_caps_shrink_with_the_quality() {
		assert!(cap(1).0 < cap(2).0 && cap(2).0 < cap(3).0 && cap(1).1 == 1);
	}
}
