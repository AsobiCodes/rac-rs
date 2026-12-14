//! [PC] b133 LV1: the Enhanced lava's GPU side (lavafx.rs has the plan and the module doc): the pipelines of one shader
//! (`fs_surface` premultiplied over, `fs_light` dst * (1 + src), `vs_ember` additive, `vs_wisp` / [b134 LV5] `fs_veil` premultiplied
//! over, the rocks; only RGB is written; [b134 LV5] `fs_boxes` writes the box check texels first), the crust tile texture, one bind group per post-target generation. Built under `pipe_guard` (Effect::LavaFx) the first
//! time lava is in view with the look on; a refusal turns the look off for the run.

use super::super::pipe_guard::{self, Effect};
use super::super::presenter::GatedQueue;
use super::super::Camera;
use super::{atlas, link, plan_t, rocks, uniform, LavaU, Plan, RockIn, EMBERS, OK_TEXELS, SHADER, WISPS};
use crate::looks::LavaStyle;

/// `RAC_LAVAFX=0`: never (dev A/B, without touching the player's option); unset or anything else: with the option.
fn allowed() -> bool {
	static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
	*ON.get_or_init(|| std::env::var("RAC_LAVAFX").map_or(true, |v| v.trim() != "0"))
}

/// The look may draw this frame (the option, the dev switch, the split view's Enhanced half, not refused by the driver).
pub(crate) fn wanted() -> bool {
	crate::splitview::fx(crate::lava_option::enhanced() && allowed() && !pipe_guard::off(Effect::LavaFx))
}

/// One frame's input (pass_post.rs): the lava boxes, the level's style, the fire clock's second in its period (heathaze::clock).
pub(crate) struct Input<'a> {
	pub boxes: &'a [[f32; 6]],
	pub style: LavaStyle,
	pub t: f32,
	/// [LV3] The rocks' quality and depth planes, and the scene's full-size (multisampled) depth.
	pub rocks: RockIn,
	pub depth: &'a wgpu::TextureView,
	/// [b136 L3] The first `trusted` boxes are lava for sure (the pack's lava oceans): no box check (`plan_t`).
	pub trusted: usize,
	/// [b137 L3] The boxes are toxic sludge, not lava (fumes.rs): only the veil and the wisps, in the toxic kind.
	pub toxic: bool,
	/// [b157] The craters the Snow & sand crater mesh shows this frame (`LavaU::with_craters`).
	pub craters: &'a [crate::ground_crater::Crater],
}

struct Pipes {
	format: wgpu::TextureFormat,
	surface: wgpu::RenderPipeline,
	light: wgpu::RenderPipeline,
	ember: wgpu::RenderPipeline,
	wisp: wgpu::RenderPipeline,
	/// [b134 LV5] The box check (into `ok`, group 0 only), the veil, and group 1 (the box check's texels for every other draw).
	boxes: wgpu::RenderPipeline,
	veil: wgpu::RenderPipeline,
	/// [b136 L3] Two box check targets, written in turn: the check reads last frame's verdicts (hysteresis) from the other one.
	ok: [wgpu::TextureView; 2],
	ok_group: [wgpu::BindGroup; 2],
	/// [LV3] The rocks (None when the packed meshes are broken).
	rock: Option<wgpu::RenderPipeline>,
	rock_buf: wgpu::Buffer,
	rock_tex: wgpu::TextureView,
	layout: wgpu::BindGroupLayout,
	ubuf: wgpu::Buffer,
	samp: wgpu::Sampler,
	book: wgpu::TextureView,
}

/// The look's GPU state.
#[derive(Default)]
pub(crate) struct LavaFx {
	pipes: Option<Pipes>,
	group: Option<(u64, wgpu::TextureView, wgpu::BindGroup)>,
	/// [LV3] The rocks' own reversed depth target (scene size).
	rdepth: Option<((u32, u32), wgpu::TextureView)>,
	/// This frame's plan, from `run_surface` to `run_parts`.
	frame: Option<Plan>,
	/// [b134 LV4] The scene copy the colour gate reads (format, size, texture, view; a new copy drops the bind group).
	copy: Option<(wgpu::TextureFormat, (u32, u32), wgpu::Texture, wgpu::TextureView)>,
	/// [b136 L3] The previous drawn frame's plan boxes (their box check verdicts are in `ok[1 - flip]`) and this frame's target.
	prev: Vec<[[f32; 4]; 2]>,
	flip: usize,
	/// [b137 L3] This frame's plan is toxic fumes (`Input::toxic`): `run_parts` draws no embers.
	toxic: bool,
}

fn blend(src: wgpu::BlendFactor, dst: wgpu::BlendFactor) -> wgpu::BlendState {
	let c = wgpu::BlendComponent { src_factor: src, dst_factor: dst, operation: wgpu::BlendOperation::Add };
	wgpu::BlendState { color: c, alpha: c }
}

fn build(device: &wgpu::Device, queue: &GatedQueue, format: wgpu::TextureFormat) -> Pipes {
	use wgpu::BlendFactor as F;
	let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("lavafx"), source: wgpu::ShaderSource::Wgsl(crate::devtune::wgsl("lavafx", SHADER.into())) });
	let vf = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
	let tex = |binding, filterable| wgpu::BindGroupLayoutEntry { binding, visibility: vf, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None };
	let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
		label: Some("lavafx"),
		entries: &[
			wgpu::BindGroupLayoutEntry { binding: 0, visibility: vf, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
			tex(1, false),
			tex(2, true),
			wgpu::BindGroupLayoutEntry { binding: 3, visibility: vf, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
			wgpu::BindGroupLayoutEntry { binding: 4, visibility: wgpu::ShaderStages::VERTEX, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None }, count: None },
			tex(5, true),
			wgpu::BindGroupLayoutEntry { binding: 6, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: crate::viewer::scene_msaa::msaa() > 1 }, count: None },
			// [b134 LV4] the scene before the lava passes (the colour gate, lavafx.wgsl `lavaish`)
			tex(7, false),
		],
	});
	// [b134 LV5] group 1: the box check's texels (lavaair.wgsl `okt`); the check's own pass has group 0 only (it writes them).
	let ok_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("lavafx box check"), entries: &[wgpu::BindGroupLayoutEntry { binding: 0, visibility: vf, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None }] });
	let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("lavafx"), bind_group_layouts: &[Some(&layout), Some(&ok_layout)], immediate_size: 0 });
	// [b136 L3] The box check pass binds the OTHER target as group 1 (last frame's verdicts) and writes this frame's.
	let ok_view = || {
		let t = device.create_texture(&wgpu::TextureDescriptor { label: Some("lavafx box check"), size: wgpu::Extent3d { width: OK_TEXELS, height: 1, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: OK_FORMAT, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[] });
		t.create_view(&Default::default())
	};
	let ok = [ok_view(), ok_view()];
	let ok_group = [0, 1].map(|k| device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("lavafx box check"), layout: &ok_layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&ok[k]) }] }));
	let boxes = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
		label: Some("lavafx box check"),
		layout: Some(&pl),
		vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
		fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs_boxes"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: OK_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
		primitive: Default::default(),
		depth_stencil: None,
		multisample: Default::default(),
		multiview_mask: None,
		cache: None,
	});
	let pipe = |label, vs, fs, b: wgpu::BlendState| {
		let targets = [Some(wgpu::ColorTargetState { format, blend: Some(b), write_mask: wgpu::ColorWrites::COLOR })];
		device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
			label: Some(label),
			layout: Some(&pl),
			vertex: wgpu::VertexState { module: &shader, entry_point: Some(vs), compilation_options: Default::default(), buffers: &[] },
			fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some(fs), compilation_options: Default::default(), targets: &targets }),
			primitive: Default::default(),
			depth_stencil: None,
			multisample: Default::default(),
			multiview_mask: None,
			cache: None,
		})
	};
	let over = blend(F::One, F::OneMinusSrcAlpha);
	let surface = pipe("lavafx surface", "vs_full", "fs_surface", over);
	let light = pipe("lavafx light", "vs_full", "fs_light", blend(F::Dst, F::One));
	let ember = pipe("lavafx embers", "vs_ember", "fs_ember", blend(F::One, F::One));
	let wisp = pipe("lavafx wisps", "vs_wisp", "fs_wisp", over);
	let veil = pipe("lavafx veil", "vs_veil", "fs_veil", over);
	let verts = rocks::verts();
	let rock = verts.map(|_| {
		let targets = [Some(wgpu::ColorTargetState { format, blend: Some(over), write_mask: wgpu::ColorWrites::COLOR })];
		device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
			label: Some("lavafx rocks"),
			layout: Some(&pl),
			vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_rock"), compilation_options: Default::default(), buffers: &[] },
			fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs_rock"), compilation_options: Default::default(), targets: &targets }),
			primitive: wgpu::PrimitiveState { front_face: wgpu::FrontFace::Ccw, cull_mode: Some(wgpu::Face::Back), ..Default::default() },
			depth_stencil: Some(wgpu::DepthStencilState { format: ROCK_DEPTH, depth_write_enabled: Some(true), depth_compare: Some(wgpu::CompareFunction::Greater), stencil: Default::default(), bias: Default::default() }),
			multisample: Default::default(),
			multiview_mask: None,
			cache: None,
		})
	});
	let words: &[u32] = verts.unwrap_or(&[0; 4]);
	let rock_buf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("lavafx rocks"), size: (words.len() * 4) as u64, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
	queue.write_buffer(&rock_buf, 0, bytemuck::cast_slice(words));
	let ubuf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("lavafx"), size: std::mem::size_of::<LavaU>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
	let samp = device.create_sampler(&wgpu::SamplerDescriptor {
		label: Some("lavafx"),
		address_mode_u: wgpu::AddressMode::Repeat,
		address_mode_v: wgpu::AddressMode::Repeat,
		mag_filter: wgpu::FilterMode::Linear,
		min_filter: wgpu::FilterMode::Linear,
		mipmap_filter: wgpu::MipmapFilterMode::Linear,
		anisotropy_clamp: 4,
		..Default::default()
	});
	let book = mip_texture(device, queue, "lavafx crust tile", atlas::SIDE, atlas::levels());
	let rock_tex = mip_texture(device, queue, "lavafx rock detail", rocks::TEX_SIDE, rocks::tex_levels());
	Pipes { format, surface, light, ember, wisp, boxes, veil, ok, ok_group, rock, rock_buf, rock_tex, layout, ubuf, samp, book }
}

/// [b134 LV5] The box check's format (one texel per box, 0..1).
const OK_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;

/// [LV3] The rocks' depth format (reversed: clear 0, compare Greater).
const ROCK_DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// An RGBA8 texture with the mip chain `levels` (largest first, `side` square).
fn mip_texture(device: &wgpu::Device, queue: &GatedQueue, label: &'static str, side: u32, levels: &[Vec<u8>]) -> wgpu::TextureView {
	let size = wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 };
	let t = device.create_texture(&wgpu::TextureDescriptor { label: Some(label), size, mip_level_count: levels.len() as u32, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba8Unorm, usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[] });
	for (l, data) in levels.iter().enumerate() {
		let s = (side >> l).max(1);
		queue.write_texture(wgpu::TexelCopyTextureInfo { texture: &t, mip_level: l as u32, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All }, data, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(s * 4), rows_per_image: Some(s) }, wgpu::Extent3d { width: s, height: s, depth_or_array_layers: 1 });
	}
	t.create_view(&Default::default())
}

impl LavaFx {
	/// Before the fog (pass_post.rs `mid`): the surface and the light on the rock into `scene`. `lin` = the post chain's half-size
	/// linear depth with its targets' generation. False = nothing drawn (then `run_parts` draws nothing either).
	#[allow(clippy::too_many_arguments)]
	pub(crate) fn run_surface(&mut self, device: &wgpu::Device, queue: &GatedQueue, enc: &mut wgpu::CommandEncoder, scene: &wgpu::TextureView, (lin, generation): (&wgpu::TextureView, u64), cam: &Camera, aspect: f32, inp: &Input<'_>) -> bool {
		self.frame = None;
		if inp.boxes.is_empty() || !wanted() || lin.texture().format() != wgpu::TextureFormat::R32Float {
			return false;
		}
		let st = scene.texture();
		let v = super::super::heathaze::View::of(cam, aspect, st.width(), st.height());
		let p = plan_t(&v, inp.boxes, inp.trusted, &inp.style);
		log_plan(&v, inp.boxes, p.as_ref());
		let Some(mut p) = p else {
			self.prev.clear(); // [b136 L3] no lava drawn: the next box check votes afresh
			return false;
		};
		link(&self.prev, &mut p);
		if self.pipes.as_ref().is_some_and(|pp| pp.format != st.format()) {
			(self.pipes, self.group) = (None, None);
		}
		if self.pipes.is_none() {
			self.pipes = pipe_guard::guard(device, Effect::LavaFx, || build(device, queue, st.format()));
		}
		let Some(pp) = self.pipes.as_ref() else { return false };
		// [b134 F1] RV133 A n2: no rock pipeline (broken "LRK1" data) = no rocks, so no ember rises off one (`rock_spawn`).
		self.flip ^= 1;
		let (cur, last) = (self.flip, self.flip ^ 1);
		let mut u = uniform(&v, &p, inp.t, &inp.style, &inp.rocks).with_craters(inp.craters);
		if inp.toxic {
			super::fumes::toxic(&mut u); // [b137 L3]
		}
		self.toxic = inp.toxic;
		let u = if pp.rock.is_some() { u } else { u.without_rocks() };
		queue.write_buffer(&pp.ubuf, 0, bytemuck::bytes_of(&u));
		// [b134 LV4] The scene copy for the colour gate (scene size and format; only the plan rect is copied each frame, below).
		let wh = (st.width(), st.height());
		if self.copy.as_ref().is_none_or(|c| c.0 != st.format() || c.1 != wh) {
			let t = device.create_texture(&wgpu::TextureDescriptor { label: Some("lavafx scene copy"), size: wgpu::Extent3d { width: wh.0, height: wh.1, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: st.format(), usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[] });
			let v = t.create_view(&Default::default());
			self.copy = Some((st.format(), wh, t, v));
			self.group = None;
		}
		if self.group.as_ref().is_none_or(|g| g.0 != generation || g.1 != *inp.depth) {
			let dv = inp.depth.texture().create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
			let entries = [
				wgpu::BindGroupEntry { binding: 0, resource: pp.ubuf.as_entire_binding() },
				wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(lin) },
				wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&pp.book) },
				wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&pp.samp) },
				wgpu::BindGroupEntry { binding: 4, resource: pp.rock_buf.as_entire_binding() },
				wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&pp.rock_tex) },
				wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&dv) },
				wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&self.copy.as_ref().expect("made above").3) },
			];
			self.group = Some((generation, inp.depth.clone(), device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("lavafx"), layout: &pp.layout, entries: &entries })));
		}
		let group = &self.group.as_ref().expect("made above").2;
		let [x0, y0, x1, y1] = p.rect;
		// [b134 LV4] The plan rect of the scene as the retail lava left it (the surface and the light read it; same size and format).
		// [b137 L3] Toxic fumes read neither (their boxes are trusted: no box check vote).
		if !inp.toxic {
			let ct = &self.copy.as_ref().expect("made above").2;
			let mut from = st.as_image_copy();
			from.origin = wgpu::Origin3d { x: x0, y: y0, z: 0 };
			let mut to = ct.as_image_copy();
			to.origin = from.origin;
			enc.copy_texture_to_texture(from, to, wgpu::Extent3d { width: x1 - x0, height: y1 - y0, depth_or_array_layers: 1 });
		}
		// [b134 LV5] The box check (one texel per box) before anything reads it.
		{
			let mut pass = begin(enc, &pp.ok[cur], "lavafx box check");
			pass.set_bind_group(0, group, &[]);
			pass.set_bind_group(1, &pp.ok_group[last], &[]);
			pass.set_pipeline(&pp.boxes);
			pass.draw(0..3, 0..1);
		}
		if inp.toxic {
			self.prev = p.boxes.clone();
			self.frame = Some(p);
			return true;
		}
		let mut pass = begin(enc, scene, "lavafx surface");
		pass.set_bind_group(0, group, &[]);
		pass.set_bind_group(1, &pp.ok_group[cur], &[]);
		pass.set_scissor_rect(x0, y0, x1 - x0, y1 - y0);
		pass.set_pipeline(&pp.surface);
		pass.draw(0..3, 0..1);
		pass.set_pipeline(&pp.light);
		pass.draw(0..3, 0..1);
		drop(pass);
		// [LV3] The rocks after the light (they are not in the scene depth the light reads), into their own reversed depth.
		if let Some(rock) = &pp.rock {
			let wh = (st.width(), st.height());
			if self.rdepth.as_ref().is_none_or(|d| d.0 != wh) {
				let t = device.create_texture(&wgpu::TextureDescriptor { label: Some("lavafx rock depth"), size: wgpu::Extent3d { width: wh.0, height: wh.1, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: ROCK_DEPTH, usage: wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[] });
				self.rdepth = Some((wh, t.create_view(&Default::default())));
			}
			let dv = &self.rdepth.as_ref().expect("made above").1;
			let side = rocks::window(inp.rocks.quality).0;
			let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
				label: Some("lavafx rocks"),
				color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: scene, resolve_target: None, depth_slice: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
				depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: dv, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Discard }), stencil_ops: None }),
				timestamp_writes: super::super::passtime::rw("lavafx rocks"),
				occlusion_query_set: None,
				multiview_mask: None,
			});
			pass.set_bind_group(0, group, &[]);
			pass.set_bind_group(1, &pp.ok_group[cur], &[]);
			pass.set_scissor_rect(x0, y0, x1 - x0, y1 - y0);
			pass.set_pipeline(rock);
			pass.draw(0..rocks::VERTS, 0..side * side);
		}
		self.prev = p.boxes.clone();
		self.frame = Some(p);
		true
	}

	/// After the fog: this frame's heat veil, steam wisps and embers (only when `run_surface` drew). [b134 LV5] The veil is one
	/// quad per box; wisps and embers are counts IN ALL (world-cell windows), not per box.
	pub(crate) fn run_parts(&mut self, enc: &mut wgpu::CommandEncoder, scene: &wgpu::TextureView) {
		let (Some(p), Some(pp), Some(g)) = (self.frame.take(), self.pipes.as_ref(), self.group.as_ref()) else { return };
		let n = p.boxes.len() as u32;
		let mut pass = begin(enc, scene, "lavafx parts");
		pass.set_bind_group(0, &g.2, &[]);
		pass.set_bind_group(1, &pp.ok_group[self.flip], &[]);
		pass.set_pipeline(&pp.veil);
		pass.draw(0..6, 0..n);
		pass.set_pipeline(&pp.wisp);
		pass.draw(0..6, 0..WISPS);
		if !self.toxic {
			pass.set_pipeline(&pp.ember);
			pass.draw(0..6, 0..EMBERS);
		}
	}
}

fn begin<'e>(enc: &'e mut wgpu::CommandEncoder, scene: &wgpu::TextureView, label: &'static str) -> wgpu::RenderPass<'e> {
	enc.begin_render_pass(&wgpu::RenderPassDescriptor {
		label: Some(label),
		color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: scene, resolve_target: None, depth_slice: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
		depth_stencil_attachment: None,
		timestamp_writes: super::super::passtime::rw(label),
		occlusion_query_set: None,
		multiview_mask: None,
	})
}

/// [b135 L] RAC_LAVAFX_LOG set: every 30th frame with lava boxes, one stderr line (eye, the boxes handed, the plan's boxes and rect).
fn log_plan(v: &super::super::heathaze::View, boxes: &[[f32; 6]], p: Option<&super::Plan>) {
	static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
	static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
	if !*ON.get_or_init(|| std::env::var_os("RAC_LAVAFX_LOG").is_some()) || N.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 30 != 0 {
		return;
	}
	let r = |x: f32| (x * 10.0).round() / 10.0;
	let b: Vec<[f32; 6]> = boxes.iter().map(|b| b.map(r)).collect();
	eprintln!("lavafx: eye {:?} boxes {b:?} plan {:?}", v.eye.map(r), p.map(|p| (p.boxes.iter().map(|b| [b[0].map(r), [r(b[1][0]), 0.0, 0.0, 0.0]]).collect::<Vec<_>>(), p.rect)));
}
