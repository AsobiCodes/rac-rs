//! [PC] The vegetation pipelines (blade, mesh, leaf; moved out of vegfx.rs `VegFx::new`) per fire-shadow set (lane dlit2-9, GPU
//! cost: metalpipe.rs `Pipes::fls`, the fire-shadow lookup compiled out on the frames that read no fire shadow map).

use super::*;

/// Blade, mesh, leaf.
pub(super) type Set = [wgpu::RenderPipeline; 3];

/// The vegetation shader source: the level shader with the vegetation entry points appended, for a forced-early-depth choice
/// (metalpipe.rs test `every_module_takes_the_fire_shadow_constants`).
pub(in crate::viewer) fn source_with(early: bool) -> String {
	format!("{}{}", crate::viewer::volfog::soft::level_source(crate::viewer::SHADER, early), super::shader::WGSL)
}

/// The lazily built sets over the vegetation `layout` and `shader` (each set's fragment constants: metalpipe.rs `fls_constants`; its
/// module: flitquad.rs `Modules::of`).
pub(super) fn pipes(device: &wgpu::Device, layout: wgpu::PipelineLayout, shader: crate::viewer::flitquad::Modules, format: wgpu::TextureFormat, depth_format: wgpu::TextureFormat) -> metalpipe::Pipes<Set> {
	let device = device.clone();
	metalpipe::Pipes::new(move |set| {
		let cache = crate::viewer::pipewarm::cache();
		shader.with(set, |shader| {
		let make = |vs: &str, fs: &str, a2c: bool| {
			device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
				label: Some(vs),
				layout: Some(&layout),
				vertex: wgpu::VertexState {
					module: shader,
					entry_point: Some(vs),
					compilation_options: Default::default(),
					buffers: &[
						Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<VegVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x2, 3 => Float32x4, 4 => Float32x2] }),
						Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<VegInst>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &wgpu::vertex_attr_array![5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4] }),
					],
				},
				fragment: Some(wgpu::FragmentState { module: shader, entry_point: Some(fs), compilation_options: wgpu::PipelineCompilationOptions { constants: metalpipe::fls_constants(set), ..Default::default() }, targets: &[Some(wgpu::ColorTargetState { format, blend: a2c_blend(a2c && crate::viewer::waterfx::cover::on()), write_mask: wgpu::ColorWrites::ALL })] }),
				primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
				depth_stencil: Some(wgpu::DepthStencilState { format: depth_format, depth_write_enabled: Some(true), depth_compare: Some(wgpu::CompareFunction::LessEqual), stencil: Default::default(), bias: Default::default() }),
				multisample: wgpu::MultisampleState { count: msaa(), mask: !0, alpha_to_coverage_enabled: a2c },
				multiview_mask: None,
				cache: cache.as_ref().map(|c| &c.cache),
			})
		};
		[make("vs_veg_blade", "fs_veg_blade", false), make("vs_veg_mesh", "fs_veg_mesh", true), make("vs_veg_leaf", "fs_veg_blade", false)]
		})
	})
}

/// [b128 X] (review RV127_A m2) The mesh vegetation's colour blend: none, or with the Enhanced water's moby cover on (R&C2,
/// waterfx/cover.rs) the colour replaced as without a blend and the frame alpha the larger of the leaf's and the target's. Its
/// alpha-to-coverage leaf edges wrote alpha 0.3..1 into a few samples of a pixel; over a non-moby pixel (alpha 1) the resolve left
/// 0.75..1, the band of the cover mark (> 0.78), so the water left a thin fringe of the frame round each leaf on the shore. Now a
/// leaf sample over a non-moby pixel keeps alpha 1 (no mark) and one over an opaque moby (alpha 0) writes the leaf's alpha as before.
/// The coverage still comes from the shader's alpha (alpha-to-coverage reads the output, not the blend).
fn a2c_blend(cover: bool) -> Option<wgpu::BlendState> {
	cover.then_some(wgpu::BlendState { color: wgpu::BlendComponent::REPLACE, alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Max } })
}

impl VegFx {
	/// `op` on the fire-shadow sets `metalpipe::group(true, fire)` (metalpipe.rs `Gpu::fls_sets`: queue their background build, build
	/// them now, or ask if built).
	pub(in crate::viewer) fn fls_op(&self, op: metalpipe::Op, fire: bool) -> bool {
		self.pipes.op(op, true, fire)
	}

	/// [PC] b129 P2 (metalpipe.rs `Gpu::drawn_prewarm`): with a vegetation plan for the level and Vegetation not Off, the set the
	/// vegetation draws with while no light reads a fire shadow map (`Pipes::fls`, lookup off) is queued for the background pool, so
	/// the first frame the vegetation comes into view does not build it.
	pub(in crate::viewer) fn prewarm_drawn(&self) {
		if self.plan.is_some() && want() > 0 {
			self.pipes.prewarm_set(metalpipe::set_of(true, metalpipe::Fls::Off));
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The GPU result of `a2c_blend(true)` for a leaf sample of alpha `a` over a target alpha `dst`.
	fn written(a: f32, dst: f32) -> f32 {
		a.max(dst)
	}

	#[test]
	fn the_cover_blend_keeps_the_colour_and_leaves_no_mark() {
		assert_eq!(a2c_blend(false), None, "R&C1 / cover off: the old pipeline");
		let b = a2c_blend(true).expect("cover on");
		assert_eq!(b.color, wgpu::BlendComponent::REPLACE, "colour as without a blend");
		assert_eq!(b.alpha.operation, wgpu::BlendOperation::Max);
		for k in 0..=100 {
			let a = k as f32 / 100.0;
			// A leaf edge over a non-moby pixel: alpha 1 on every sample, so the resolve stays 1 (cover.rs `cover_of` 0).
			assert_eq!(written(a, 1.0), 1.0);
			assert_eq!(crate::viewer::waterfx::cover::cover_of(written(a, 1.0)), 0.0);
			// Over an opaque moby (alpha 0): the leaf's alpha as before.
			assert_eq!(written(a, 0.0), a);
		}
	}
}

