//! [PC] b126 Q8d: the level depth WITHOUT the knee-deep snow layer, for the retail particle pass (Q8c (d), `b126\handoff_Q8.md`).
//!
//! The layer (groundfx/layer.rs) writes depth up to 30 cm over the PS2 ground. A retail sprite born at the PS2 ground (a blast at the
//! hero's feet) was hidden under it by the particle pass's depth test (partfx.rs, `Less`) and cut by the walls of the layer's own blast
//! pit. On a frame whose layer draws, the level pass is split right before the ground pass (gpu/draw/level_pass.rs `level_tail`): this
//! copies the depth as it stands there (world, water, effects of the level pass; no prints, layer, craters, blast puffs, shop models)
//! into a second depth target, and the particle pass (partfx.rs `begin`; with Particles Original `pre_particles`) tests and soft-fades
//! against it. Everything else (the layer's own blast puffs, mobies, water, fog, post) keeps the full depth. No layer = no copy.
//!
//! The copy is a full-screen draw writing `frag_depth` (per sample when the scene is multisampled): wgpu cannot copy a depth-stencil
//! texture (Depth24PlusStencil8 has no copyable depth aspect), and the target has no COPY_SRC.
use std::cell::{Cell, RefCell};

const WGSL: &str = include_str!("pre_depth.wgsl");

/// The copy's WGSL: the shared full-screen vertex shader + the fragment shader for a single-sampled or multisampled source.
pub(in crate::viewer) fn source(multisampled: bool) -> String {
	let fs = if multisampled {
		"@group(0) @binding(0) var src: texture_depth_multisampled_2d;\n\
		 @fragment fn fs(@builtin(position) p: vec4<f32>, @builtin(sample_index) s: u32) -> @builtin(frag_depth) f32 {\n\
		 \treturn textureLoad(src, vec2<i32>(p.xy), i32(s));\n}\n"
	} else {
		"@group(0) @binding(0) var src: texture_depth_2d;\n\
		 @fragment fn fs(@builtin(position) p: vec4<f32>) -> @builtin(frag_depth) f32 {\n\
		 \treturn textureLoad(src, vec2<i32>(p.xy), 0);\n}\n"
	};
	format!("{WGSL}{fs}")
}

/// The copy target and its pipeline, made for one source depth texture (remade when the source is: resize, new device targets).
struct Res {
	src: wgpu::Texture,
	pipe: wgpu::RenderPipeline,
	bind: wgpu::BindGroup,
	view: wgpu::TextureView,
}

/// Per frame: `want` = the layer draws this frame (decided at the level pass's begin), `made` = the copy was recorded (the level
/// tail began). Cells: the level pass is begun from `&Gpu` while the scene is borrowed.
#[derive(Default)]
pub(in crate::viewer) struct PreDepth {
	want: Cell<bool>,
	made: Cell<bool>,
	res: RefCell<Option<Res>>,
}

impl PreDepth {
	/// A new frame (a new level pass): `want` = the layer will draw. Answers `want`.
	pub(in crate::viewer) fn begin_frame(&self, want: bool) -> bool {
		self.want.set(want);
		self.made.set(false);
		want
	}

	pub(in crate::viewer) fn wanted(&self) -> bool {
		self.want.get()
	}

	pub(in crate::viewer) fn made(&self) -> bool {
		self.made.get()
	}

	/// The copy of this frame, if made.
	pub(in crate::viewer) fn view(&self) -> Option<wgpu::TextureView> {
		if !self.made.get() {
			return None;
		}
		self.res.borrow().as_ref().map(|r| r.view.clone())
	}

	/// Records the copy of `src` (the level depth, between the level pass's head and tail) and marks this frame's copy made.
	pub(in crate::viewer) fn copy(&self, device: &wgpu::Device, enc: &mut wgpu::CommandEncoder, src: &wgpu::TextureView) {
		let tex = src.texture();
		let mut res = self.res.borrow_mut();
		if res.as_ref().is_none_or(|r| r.src != *tex) {
			// [b126 RV126_A m2] built under the guard: a driver that refuses the per-sample shader turns Snow & sand off, no copy.
			*res = crate::viewer::pipe_guard::guard(device, crate::viewer::pipe_guard::Effect::Snow, || Res::new(device, tex));
		}
		let Some(r) = res.as_ref() else { return };
		let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
			label: Some("layer depth copy"),
			color_attachments: &[],
			depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
				view: &r.view,
				depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
				stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Discard }),
			}),
			timestamp_writes: crate::viewer::passtime::rw("layer depth copy"),
			occlusion_query_set: None,
			multiview_mask: None,
		});
		pass.set_pipeline(&r.pipe);
		pass.set_bind_group(0, &r.bind, &[]);
		pass.draw(0..3, 0..1);
		drop(pass);
		self.made.set(true);
	}
}

impl Res {
	fn new(device: &wgpu::Device, src: &wgpu::Texture) -> Res {
		let (samples, format) = (src.sample_count(), src.format());
		let view = device
			.create_texture(&wgpu::TextureDescriptor {
				label: Some("level depth before the layer"),
				size: src.size(),
				mip_level_count: 1,
				sample_count: samples,
				dimension: wgpu::TextureDimension::D2,
				format,
				usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
				view_formats: &[],
			})
			.create_view(&Default::default());
		let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
			label: Some("layer depth copy"),
			entries: &[wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: samples > 1 }, count: None }],
		});
		let src_depth = src.create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
		let bind = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("layer depth copy"), layout: &layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&src_depth) }] });
		let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("layer depth copy"), source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Owned(source(samples > 1))) });
		let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("layer depth copy"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
		let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
			label: Some("layer depth copy"),
			layout: Some(&pl),
			vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
			fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[] }),
			primitive: Default::default(),
			depth_stencil: Some(wgpu::DepthStencilState { format, depth_write_enabled: Some(true), depth_compare: Some(wgpu::CompareFunction::Always), stencil: Default::default(), bias: Default::default() }),
			multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
			multiview_mask: None,
			cache: None,
		});
		Res { src: src.clone(), pipe, bind, view }
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_copy_shader_validates_single_and_multisampled() {
		for ms in [false, true] {
			let m = naga::front::wgsl::parse_str(&source(ms)).unwrap_or_else(|e| panic!("parse (ms {ms}): {e}"));
			let mut v = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all());
			v.validate(&m).unwrap_or_else(|e| panic!("valid (ms {ms}): {e:?}"));
			assert_eq!(m.entry_points.len(), 2, "vs + fs");
		}
	}

	#[test]
	fn a_frame_starts_without_a_copy() {
		let p = PreDepth::default();
		assert!(p.begin_frame(true) && p.wanted() && !p.made() && p.view().is_none());
		p.made.set(true);
		assert!(!p.begin_frame(false) && !p.wanted() && !p.made(), "the next frame forgets the copy");
	}
}
