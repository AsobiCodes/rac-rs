//! [PC] b128 X (review RV127_A m1): a snow-layer frame draws the blended moby texels (`pass_world_blend`: the ABE pass, the late
//! rounds' blends, the additive mobys, the fur) in their own place, before the oceans, R&C1's water quads,
//! `pass_art` and the level tail's depth copy (partfx/pre_depth.rs), exactly as a frame without the layer; then, after the layer,
//! replays them over the samples the layer or crater mesh covered, so the layer never paints over an effect in front of it.
//!
//! Why a replay [C]: the depth copy must hold everything before the layer (also the blends' own Z writes: ABE pass a, the late
//! rounds' opaque draws) and nothing of the layer, the blends must come after the layer, and the oceans / quads / art must
//! come after the blends (the Z-writing pools run inside `pass_world` before the blend step, so they are not part of this: [b129 R m3]): no single order does all three (build 127 GX moved the blends after the layer and so after those passes).
//!
//! How, inside the level tail (its stencil starts at `STENCIL_CLEAR` everywhere):
//! 1. the layer's and the crater mesh's pipelines (layer.rs `mark`) write `MARK` into the stencil of every sample they draw;
//! 2. `mask`: every UNMARKED sample gets depth 0, so nothing replayed can draw there (all moby pipelines depth-test);
//! 3. the caller replays `pass_world_blend`: on a marked sample the layer's colour replaced the first draw, the replay blends over
//!    the layer and depth-tests against it (the part of an effect buried in the snow stays hidden, as GX);
//! 4. `restore`: every unmarked sample gets the depth copy back (= its depth before the layer: the layer did not touch it).
//! A marked sample keeps the layer's depth, an unmarked one ends as it was, so everything after (bursts, particles, post) sees the
//! depth of build 127's order. Known [I]: at the crater mesh's faded outer rim (alpha-over) the first draw shows through the rim and
//! the replay adds to it (a crater mesh on a snow-layer frame only; sand levels have no layer and take `GroundFirst`, order.rs).

/// The stencil value the layer and the crater mesh write (the tail clears it to `STENCIL_CLEAR`, 128).
pub(in crate::viewer) const MARK: u32 = 0;
/// The level tail's stencil clear: an unmarked sample.
pub(in crate::viewer) const UNMARKED: u32 = crate::viewer::shadowvol::STENCIL_CLEAR;

const WGSL: &str = "struct Out { @location(0) c: vec4<f32>, @builtin(frag_depth) d: f32 }\n\
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {\n\
\tlet p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));\n\
\treturn vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);\n}\n\
@fragment fn fs_mask() -> Out { return Out(vec4<f32>(0.0), 0.0); }\n";

/// The shaders: the full-screen triangle, the mask (depth 0) and the restore (the copy, per sample when multisampled). The colour
/// output is never written (`write_mask` empty); it is there so the pipelines fit the level pass's colour target.
pub(in crate::viewer) fn source(multisampled: bool) -> String {
	let fs = if multisampled {
		"@group(0) @binding(0) var src: texture_depth_multisampled_2d;\n\
		 @fragment fn fs_restore(@builtin(position) p: vec4<f32>, @builtin(sample_index) s: u32) -> Out {\n\
		 \treturn Out(vec4<f32>(0.0), textureLoad(src, vec2<i32>(p.xy), i32(s)));\n}\n"
	} else {
		"@group(0) @binding(0) var src: texture_depth_2d;\n\
		 @fragment fn fs_restore(@builtin(position) p: vec4<f32>) -> Out {\n\
		 \treturn Out(vec4<f32>(0.0), textureLoad(src, vec2<i32>(p.xy), 0));\n}\n"
	};
	format!("{WGSL}{fs}")
}

/// The layer's and the crater mesh's stencil: `MARK` on every sample they draw (depth test passed).
pub(in crate::viewer) fn mark() -> wgpu::StencilState {
	let f = wgpu::StencilFaceState { compare: wgpu::CompareFunction::Always, fail_op: wgpu::StencilOperation::Keep, depth_fail_op: wgpu::StencilOperation::Keep, pass_op: wgpu::StencilOperation::Replace };
	wgpu::StencilState { front: f, back: f, read_mask: 0xff, write_mask: 0xff }
}

/// The mask's and the restore's stencil: only unmarked samples (`UNMARKED` as the reference), the stencil kept.
fn unmarked() -> wgpu::StencilState {
	let f = wgpu::StencilFaceState { compare: wgpu::CompareFunction::Equal, fail_op: wgpu::StencilOperation::Keep, depth_fail_op: wgpu::StencilOperation::Keep, pass_op: wgpu::StencilOperation::Keep };
	wgpu::StencilState { front: f, back: f, read_mask: 0xff, write_mask: 0 }
}

/// The two pipelines and the restore's bind group (remade when the depth copy's texture is).
pub(in crate::viewer) struct Replay {
	mask: wgpu::RenderPipeline,
	restore: wgpu::RenderPipeline,
	layout: wgpu::BindGroupLayout,
	bind: Option<(wgpu::Texture, wgpu::BindGroup)>,
}

impl Replay {
	/// For the level pass's colour `format`, `depth_format` and sample count.
	pub(in crate::viewer) fn new(device: &wgpu::Device, format: wgpu::TextureFormat, depth_format: wgpu::TextureFormat, samples: u32) -> Replay {
		let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
			label: Some("blend replay"),
			entries: &[wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: samples > 1 }, count: None }],
		});
		let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("blend replay"), source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Owned(source(samples > 1))) });
		let empty = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("blend replay mask"), bind_group_layouts: &[], immediate_size: 0 });
		let with_src = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("blend replay restore"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
		let make = |label: &str, fs: &str, pl: &wgpu::PipelineLayout| {
			device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
				label: Some(label),
				layout: Some(pl),
				vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
				fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some(fs), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::empty() })] }),
				primitive: Default::default(),
				depth_stencil: Some(wgpu::DepthStencilState { format: depth_format, depth_write_enabled: Some(true), depth_compare: Some(wgpu::CompareFunction::Always), stencil: unmarked(), bias: Default::default() }),
				multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
				multiview_mask: None,
				cache: None,
			})
		};
		let mask = make("blend replay mask", "fs_mask", &empty);
		let restore = make("blend replay restore", "fs_restore", &with_src);
		Replay { mask, restore, layout, bind: None }
	}

	/// Step 2: depth 0 on every unmarked sample. The caller sets the level's bind group 0 back before the replay.
	pub(in crate::viewer) fn mask(&self, pass: &mut wgpu::RenderPass<'_>) {
		pass.set_stencil_reference(UNMARKED);
		pass.set_pipeline(&self.mask);
		pass.draw(0..3, 0..1);
	}

	/// Step 4: the depth copy `copy` (partfx/pre_depth.rs, this frame's) back on every unmarked sample. Leaves bind group 0 changed.
	pub(in crate::viewer) fn restore(&mut self, device: &wgpu::Device, pass: &mut wgpu::RenderPass<'_>, copy: &wgpu::TextureView) {
		let tex = copy.texture();
		if self.bind.as_ref().is_none_or(|(t, _)| t != tex) {
			let depth = tex.create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
			let bind = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("blend replay restore"), layout: &self.layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&depth) }] });
			self.bind = Some((tex.clone(), bind));
		}
		let Some((_, bind)) = self.bind.as_ref() else { return };
		pass.set_stencil_reference(UNMARKED);
		pass.set_pipeline(&self.restore);
		pass.set_bind_group(0, bind, &[]);
		pass.draw(0..3, 0..1);
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_replay_shaders_validate_single_and_multisampled() {
		for ms in [false, true] {
			let m = naga::front::wgsl::parse_str(&source(ms)).unwrap_or_else(|e| panic!("parse (ms {ms}): {e}"));
			let mut v = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all());
			v.validate(&m).unwrap_or_else(|e| panic!("valid (ms {ms}): {e:?}"));
			assert_eq!(m.entry_points.len(), 3, "vs + fs_mask + fs_restore");
		}
	}

	#[test]
	fn marks_and_tests_agree() {
		assert_ne!(MARK, UNMARKED, "a marked sample must fail the unmarked test");
		assert!(MARK <= 0xff && UNMARKED <= 0xff);
		let m = mark();
		assert_eq!((m.front.pass_op, m.back.pass_op, m.write_mask), (wgpu::StencilOperation::Replace, wgpu::StencilOperation::Replace, 0xff));
		assert_eq!((m.front.depth_fail_op, m.front.fail_op), (wgpu::StencilOperation::Keep, wgpu::StencilOperation::Keep), "a sample the layer does not draw stays unmarked");
		let u = unmarked();
		assert_eq!((u.front.compare, u.back.compare, u.write_mask), (wgpu::CompareFunction::Equal, wgpu::CompareFunction::Equal, 0));
	}
}
