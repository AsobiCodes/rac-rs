//! [PC] Weapon effects (b126 B0): the GPU side. Made on the first frame the kit has a card to draw (`WeaponFx::draw`), inside the build
//! guard (`pipe_guard::Effect::Wfx`: a refusal = the kit is off for the run and the retail sprites stay). One pipeline (wfx.wgsl), the
//! frame's cards in a storage buffer, the atlas array (atlas.rs: the code-drawn layer + the art layers, full mip chains) and [b133 WA2]
//! the explosion books (book.rs: RG8, full mip chains).
//! [b135 W1] Two pipelines over one layout: `pipe` (fs_wfx, every card but the ground marks) and `mark` (fs_wfx_mark, the ground marks
//! only, drawn first in the particle pass: RV134 B M1). The frame's cards are uploaded once (`upload`) and drawn as two instance ranges.

use super::super::firefx::FireEnv;
use super::super::*;
use super::atlas;
use super::book;
use super::budget::cards_cap;
use super::parts::Card;

pub(super) const WGSL: &str = include_str!("wfx.wgsl");

/// wfx.wgsl `WU`.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct WfxU {
	eye: [f32; 4],
	right: [f32; 4],
	up: [f32; 4],
	/// (kit time s, soft distance m, glow gain, -).
	t: [f32; 4],
}

/// Soft-particle fade distance (m) and glow gain.
const SOFT_M: f32 = 0.3;
const GLOW: f32 = 1.0;

pub(super) struct Res {
	pipe: wgpu::RenderPipeline,
	/// [b135 W1] The ground marks' pipeline (wfx.wgsl `fs_wfx_mark`).
	mark: wgpu::RenderPipeline,
	ubuf: wgpu::Buffer,
	sbuf: wgpu::Buffer,
	bind: wgpu::BindGroup,
	cap: usize,
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
	[a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(v: [f32; 3]) -> [f32; 3] {
	let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
	[v[0] / l, v[1] / l, v[2] / l]
}

/// The atlas array: every layer and mip of `atlas::chain()`.
fn atlas_view(env: &FireEnv<'_>) -> wgpu::TextureView {
	let layers = atlas::layers().max(1);
	let size = wgpu::Extent3d { width: atlas::LAYER, height: atlas::LAYER, depth_or_array_layers: layers };
	let tex = env.device.create_texture(&wgpu::TextureDescriptor { label: Some("wfx atlas"), size, mip_level_count: atlas::MIPS, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba8Unorm, usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[] });
	for (z, mips) in atlas::chain().iter().enumerate().take(layers as usize) {
		for (l, data) in mips.iter().enumerate().take(atlas::MIPS as usize) {
			let w = (atlas::LAYER >> l).max(1);
			if data.len() < (w * w * 4) as usize {
				continue;
			}
			let origin = wgpu::Origin3d { x: 0, y: 0, z: z as u32 };
			env.queue.write_texture(wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: l as u32, origin, aspect: wgpu::TextureAspect::All }, data, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(w) }, wgpu::Extent3d { width: w, height: w, depth_or_array_layers: 1 });
		}
	}
	// (A one-layer texture's default view is D2: the array view is asked for by name.)
	tex.create_view(&wgpu::TextureViewDescriptor { label: Some("wfx atlas"), dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() })
}

/// [b133 WA2] The explosion books (book.rs): every book and mip of `book::chain()`, RG8.
fn book_view(env: &FireEnv<'_>) -> wgpu::TextureView {
	let chain = book::chain();
	let layers = (chain.len() as u32).max(1);
	let size = wgpu::Extent3d { width: book::SIZE, height: book::SIZE, depth_or_array_layers: layers };
	let tex = env.device.create_texture(&wgpu::TextureDescriptor { label: Some("wfx books"), size, mip_level_count: book::MIPS, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rg8Unorm, usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[] });
	for (z, mips) in chain.iter().enumerate() {
		for (l, data) in mips.iter().enumerate().take(book::MIPS as usize) {
			let w = (book::SIZE >> l).max(1);
			if data.len() < (w * w * 2) as usize {
				continue;
			}
			let origin = wgpu::Origin3d { x: 0, y: 0, z: z as u32 };
			env.queue.write_texture(wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: l as u32, origin, aspect: wgpu::TextureAspect::All }, data, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 2), rows_per_image: Some(w) }, wgpu::Extent3d { width: w, height: w, depth_or_array_layers: 1 });
		}
	}
	tex.create_view(&wgpu::TextureViewDescriptor { label: Some("wfx books"), dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() })
}

impl Res {
	pub(super) fn new(env: &FireEnv<'_>) -> Res {
		let device = env.device;
		let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("wfx"), source: wgpu::ShaderSource::Wgsl(crate::devtune::wgsl("wfx", std::borrow::Cow::Borrowed(WGSL))) });
		let view = atlas_view(env);
		let books = book_view(env);
		atlas::release(); // [b134 EN] the CPU copies (~21 MiB) are not read again
		let cl = wgpu::AddressMode::ClampToEdge;
		let lin = wgpu::FilterMode::Linear;
		let samp = device.create_sampler(&wgpu::SamplerDescriptor { label: Some("wfx"), address_mode_u: cl, address_mode_v: cl, mag_filter: lin, min_filter: lin, mipmap_filter: wgpu::MipmapFilterMode::Linear, ..Default::default() });
		let cap = cards_cap(3);
		let ubuf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("wfx"), size: std::mem::size_of::<WfxU>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
		let sbuf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("wfx cards"), size: (cap * std::mem::size_of::<Card>()) as u64, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
		let (vs, fs, vf) = (wgpu::ShaderStages::VERTEX, wgpu::ShaderStages::FRAGMENT, wgpu::ShaderStages::VERTEX_FRAGMENT);
		let e = |binding, visibility, ty| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
		let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
			label: Some("wfx"),
			entries: &[
				e(0, vf, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
				e(1, vs, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None }),
				e(2, fs, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false }),
				e(3, fs, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
				e(4, fs, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false }),
			],
		});
		let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
			label: Some("wfx"),
			layout: &layout,
			entries: &[
				wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
				wgpu::BindGroupEntry { binding: 1, resource: sbuf.as_entire_binding() },
				wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&view) },
				wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&samp) },
				wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&books) },
			],
		});
		let l0 = env.pipeline.get_bind_group_layout(0);
		let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("wfx"), bind_group_layouts: &[Some(&l0), Some(&layout), Some(env.partfx.soft_layout())], immediate_size: 0 });
		let bf = |src_factor, dst_factor| wgpu::BlendComponent { src_factor, dst_factor, operation: wgpu::BlendOperation::Add };
		use wgpu::BlendFactor::{One, OneMinusSrcAlpha};
		let (pre, add) = (bf(One, OneMinusSrcAlpha), bf(One, One));
		let targets = [Some(wgpu::ColorTargetState { format: env.format, blend: Some(wgpu::BlendState { color: pre, alpha: pre }), write_mask: wgpu::ColorWrites::ALL }), Some(wgpu::ColorTargetState { format: partfx::GLOW_FORMAT, blend: Some(wgpu::BlendState { color: add, alpha: add }), write_mask: wgpu::ColorWrites::ALL })];
		let make = |label: &'static str, fs: &'static str| {
			device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
				label: Some(label),
				layout: Some(&pl),
				vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_wfx"), compilation_options: Default::default(), buffers: &[] },
				fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some(fs), compilation_options: Default::default(), targets: &targets }),
				primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
				depth_stencil: Some(wgpu::DepthStencilState { format: env.depth_format, depth_write_enabled: Some(false), depth_compare: Some(wgpu::CompareFunction::Less), stencil: Default::default(), bias: Default::default() }),
				multisample: wgpu::MultisampleState { count: msaa(), ..Default::default() },
				multiview_mask: None,
				cache: None,
			})
		};
		let (pipe, mark) = (make("wfx", "fs_wfx"), make("wfx marks", "fs_wfx_mark"));
		Res { pipe, mark, ubuf, sbuf, bind, cap }
	}

	/// [b130 E] First-use warm-up: one invisible card (born in the far future: the vertex shader returns a degenerate triangle, no
	/// fragment) through the full draw state, on the frame the pipeline is made, not at the first shot. Pictures unchanged.
	pub(super) fn warm(&self, pass: &mut wgpu::RenderPass<'_>, env: &FireEnv<'_>, cam: &Camera, t: f32) {
		let card = Card { p0: [0.0, 0.0, 0.0, 1.0e9], v0: [0.0, 0.0, 0.0, 1.0], ..Default::default() };
		if self.upload(env, cam, t, &[card]) == 1 {
			self.draw_range(pass, true, 0..1);
			self.draw_range(pass, false, 0..1);
		}
	}

	/// [b135 W1] The frame's cards into the card buffer (once per frame: a second `write_buffer` in the same submission would replace
	/// the first for both draws), `t` = kit time; returns how many fit (`cap`).
	pub(super) fn upload(&self, env: &FireEnv<'_>, cam: &Camera, t: f32, cards: &[Card]) -> u32 {
		let n = cards.len().min(self.cap);
		if n == 0 {
			return 0;
		}
		let f = [cam.pitch.cos() * cam.yaw.cos(), cam.pitch.cos() * cam.yaw.sin(), cam.pitch.sin()];
		let right = unit(cross3(f, cam.up));
		let up = cross3(right, f);
		let u = WfxU { eye: [cam.pos[0], cam.pos[1], cam.pos[2], 0.0], right: [right[0], right[1], right[2], 0.0], up: [up[0], up[1], up[2], 0.0], t: [t, SOFT_M, GLOW, 0.0] };
		env.queue.write_buffer(&self.ubuf, 0, bytemuck::bytes_of(&u));
		env.queue.write_buffer(&self.sbuf, 0, bytemuck::cast_slice(&cards[..n]));
		n as u32
	}

	/// [b135 W1] Inside the particle pass (groups 0 and 2 bound by the caller): the uploaded cards `range` (far to near), through the
	/// ground marks' pipeline (`marks`) or the cards' one.
	pub(super) fn draw_range(&self, pass: &mut wgpu::RenderPass<'_>, marks: bool, range: std::ops::Range<u32>) {
		if range.is_empty() {
			return;
		}
		pass.set_pipeline(if marks { &self.mark } else { &self.pipe });
		pass.set_bind_group(1, &self.bind, &[]);
		pass.draw(0..6, range);
		crate::viewer::passtime::lap(pass, if marks { "wfx_mark" } else { "wfx" });
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The kit's shader parses and validates (naga) with both entry points; the uniform block is 64 bytes and a card 128.
	#[test]
	fn wfx_shader_validates() {
		let m = naga::front::wgsl::parse_str(WGSL).unwrap_or_else(|e| panic!("wfx: {}", e.emit_to_string(WGSL)));
		let names: Vec<_> = m.entry_points.iter().map(|e| e.name.as_str()).collect();
		for want in ["vs_wfx", "fs_wfx", "fs_wfx_mark"] {
			assert!(names.contains(&want), "missing entry {want}");
		}
		let mut v = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all());
		v.validate(&m).unwrap_or_else(|e| panic!("wfx validates: {e:?}"));
		assert_eq!(std::mem::size_of::<WfxU>(), 64);
		assert_eq!(std::mem::size_of::<Card>(), 128);
	}

	/// DX12 parity: the shader also goes through naga's HLSL writer (as firefx `fire_shader_writes_hlsl`).
	#[cfg(windows)]
	#[test]
	fn wfx_shader_writes_hlsl() {
		let m = naga::front::wgsl::parse_str(WGSL).expect("wgsl parse");
		let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).expect("wgsl validate");
		let (options, pipeline) = (naga::back::hlsl::Options::default(), naga::back::hlsl::PipelineOptions::default());
		let mut out = String::new();
		naga::back::hlsl::Writer::new(&mut out, &options, &pipeline).write(&m, &info, None).expect("HLSL writes");
		assert!(out.contains("vs_wfx") && out.contains("fs_wfx") && out.contains("fs_wfx_mark"), "the entry points are in the HLSL");
	}
}
