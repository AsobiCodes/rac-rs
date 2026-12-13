//! [PC] b134 MV: FSR 3 reactive marks of the effects the post chain draws AFTER the reactive mask's second input (upscale.rs
//! `alpha_copy`): the Enhanced lava (viewer/lavafx: the crust surface, its light and floating rocks; the embers and smoke wisps).
//! They have no motion vectors of their own (the crust flows, the rocks drift and bob, the embers rise), and before this they were
//! not in the mask at all, so FSR kept their history: trails behind rising embers, a smeared churn. Per effect step
//! (gpu/draw/pass_post.rs): `snap` copies the scene before it, `mark` compares the scene after it with that copy (fx_marks.wgsl)
//! and max-blends the changed pixels into an R8 marks texture with the step's strength (`Kind`); ffx_reactive.wgsl folds the marks
//! into the mask. Only while this frame's FSR dispatch reads them (`Prep::marks_wanted`); DLSS has no mask input (rac_ngx.dll).
//! Nothing marked this frame = no marks texture handed over (the mask is what it was).
//! Split view: marks only follow lava steps that drew, and those hang on `lavafx::gpu::wanted` = `splitview::fx`, so the Classic half
//! gets no marks.

pub(super) const SHADER: &str = include_str!("fx_marks.wgsl");
/// The marks' format (the reactive mask's: ffx_reactive.rs `FORMAT`).
const FORMAT: wgpu::TextureFormat = super::ffx_reactive::FORMAT;

/// How strongly a step's changed pixels are marked (fx_marks.wgsl `SURFACE` / `PARTS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::viewer) enum Kind {
	/// An animated surface with the scene's own depth / vectors (lava crust, its light, rocks): 0.5.
	Surface,
	/// Particles moving with no vectors (embers, wisps): 0.9.
	Parts,
}

struct Pipes {
	layout: wgpu::BindGroupLayout,
	surface: wgpu::RenderPipeline,
	parts: wgpu::RenderPipeline,
}

#[derive(Default)]
pub(in crate::viewer) struct FxMarks {
	pipes: Option<Pipes>,
	/// The scene copy of `snap` (size, format, texture).
	before: Option<((u32, u32), wgpu::TextureFormat, wgpu::Texture, wgpu::TextureView)>,
	/// [b135 U] RV134 A n2: `mark`'s bind group with the scene view it was made for (dropped when `before` is remade).
	bind: Option<(wgpu::TextureView, wgpu::BindGroup)>,
	/// The marks (size, view).
	marks: Option<((u32, u32), wgpu::TextureView)>,
	/// `snap` ran and its `mark` is owed.
	snapped: bool,
	/// Something was marked this frame (the next `mark` loads instead of clearing; `take` hands the marks over).
	fresh: bool,
}

impl FxMarks {
	/// Start of a frame (upscale.rs `upscale_begin`): nothing marked yet.
	pub(super) fn begin(&mut self) {
		self.snapped = false;
		self.fresh = false;
	}

	/// The scene before an effect step (single-sample, COPY_SRC: the post chain's scene).
	pub(super) fn snap(&mut self, device: &wgpu::Device, enc: &mut wgpu::CommandEncoder, scene: &wgpu::TextureView) {
		let st = scene.texture();
		let (size, format) = ((st.width(), st.height()), st.format());
		if self.before.as_ref().is_none_or(|b| b.0 != size || b.1 != format) {
			let tex = device.create_texture(&wgpu::TextureDescriptor { label: Some("fx marks before"), size: extent(size), mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format, usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[] });
			let view = tex.create_view(&Default::default());
			self.before = Some((size, format, tex, view));
			self.bind = None;
		}
		let to = &self.before.as_ref().expect("made above").2;
		enc.copy_texture_to_texture(st.as_image_copy(), to.as_image_copy(), extent(size));
		self.snapped = true;
	}

	/// After the step: its changed pixels into the marks with `kind`'s strength (nothing without a `snap` before it).
	pub(super) fn mark(&mut self, device: &wgpu::Device, enc: &mut wgpu::CommandEncoder, scene: &wgpu::TextureView, kind: Kind) {
		if !std::mem::take(&mut self.snapped) {
			return;
		}
		let Some((size, _, _, before)) = self.before.as_ref() else { return };
		let size = *size;
		if self.marks.as_ref().is_none_or(|m| m.0 != size) {
			let tex = device.create_texture(&wgpu::TextureDescriptor { label: Some("fx marks"), size: extent(size), mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: FORMAT, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[] });
			self.marks = Some((size, tex.create_view(&Default::default())));
			self.fresh = false;
		}
		let pipes = self.pipes.get_or_insert_with(|| Pipes::new(device));
		// [b135 U] RV134 A n2: one bind group per (before, scene) pair, not one per call.
		if self.bind.as_ref().is_none_or(|b| &b.0 != scene) {
			let g = device.create_bind_group(&wgpu::BindGroupDescriptor {
				label: Some("fx marks"),
				layout: &pipes.layout,
				entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(before) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(scene) }],
			});
			self.bind = Some((scene.clone(), g));
		}
		let bind = &self.bind.as_ref().expect("made above").1;
		let load = if self.fresh { wgpu::LoadOp::Load } else { wgpu::LoadOp::Clear(wgpu::Color::BLACK) };
		let view = &self.marks.as_ref().expect("made above").1;
		let att = wgpu::RenderPassColorAttachment { view, resolve_target: None, depth_slice: None, ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } };
		let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("fx marks"), color_attachments: &[Some(att)], depth_stencil_attachment: None, timestamp_writes: crate::viewer::passtime::rw("fx marks"), occlusion_query_set: None, multiview_mask: None });
		p.set_pipeline(match kind {
			Kind::Surface => &pipes.surface,
			Kind::Parts => &pipes.parts,
		});
		p.set_bind_group(0, bind, &[]);
		p.draw(0..3, 0..1);
		drop(p);
		self.fresh = true;
	}

	/// This frame's marks for the reactive mask (ffx_reactive.rs), None when nothing was marked.
	pub(super) fn take(&mut self) -> Option<&wgpu::TextureView> {
		if !std::mem::take(&mut self.fresh) {
			return None;
		}
		self.marks.as_ref().map(|m| &m.1)
	}
}

fn extent(size: (u32, u32)) -> wgpu::Extent3d {
	wgpu::Extent3d { width: size.0.max(1), height: size.1.max(1), depth_or_array_layers: 1 }
}

impl Pipes {
	fn new(device: &wgpu::Device) -> Pipes {
		let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("fx marks"), source: wgpu::ShaderSource::Wgsl(crate::devtune::wgsl("fx marks", SHADER.into())) });
		let tex = |binding| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None };
		let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("fx marks"), entries: &[tex(0), tex(1)] });
		let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("fx marks"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
		let max = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Max };
		let pipe = |entry: &'static str| {
			device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
				label: Some(entry),
				layout: Some(&pl),
				vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
				fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some(entry), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: FORMAT, blend: Some(wgpu::BlendState { color: max, alpha: max }), write_mask: wgpu::ColorWrites::ALL })] }),
				primitive: Default::default(),
				depth_stencil: None,
				multisample: Default::default(),
				multiview_mask: None,
				cache: None,
			})
		};
		Pipes { surface: pipe("fs_surface"), parts: pipe("fs_parts"), layout }
	}
}

#[cfg(test)]
mod tests {
	fn module() -> (naga::Module, naga::valid::ModuleInfo) {
		let m = naga::front::wgsl::parse_str(super::SHADER).expect("wgsl parse");
		let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).expect("wgsl validate");
		(m, info)
	}

	#[test]
	fn the_marks_shader_validates_and_writes_hlsl() {
		let (m, info) = module();
		for e in ["vs_full", "fs_surface", "fs_parts"] {
			assert!(m.entry_points.iter().any(|p| p.name == e), "{e}");
		}
		let mut out = String::new();
		naga::back::hlsl::Writer::new(&mut out, &naga::back::hlsl::Options::default(), &naga::back::hlsl::PipelineOptions::default()).write(&m, &info, None).expect("HLSL writes");
		assert!(out.contains("fs_parts"));
	}

	/// The strengths stay below FFX's "no history" 1.0 and keep the order surface < particles; the ramp ends at the mask's own cut.
	#[test]
	fn the_strengths_and_ramp_match_the_mask() {
		let num = |name: &str, src: &str| -> f32 {
			let l = src.lines().find(|l| l.starts_with(&format!("const {name}:"))).unwrap_or_else(|| panic!("{name}"));
			l.split('=').nth(1).expect("value").trim().trim_end_matches(';').parse().expect("number")
		};
		let (s, r) = (super::SHADER, super::super::ffx_reactive::SHADER);
		assert!(num("SURFACE", s) < num("PARTS", s) && num("PARTS", s) <= num("BINARY", r));
		assert_eq!(num("CUT", s), num("THRESHOLD", r));
		assert!(num("LOW", s) < num("CUT", s));
	}
}
