//! [PC] Snow & sand, the deformation field's GPU half (tiles.rs has the CPU pool, b88\D\DESIGN.md section 2): one Rgba8Unorm 2D-array
//! texture (a layer per resident tile), the stamp and decay passes of tiles.wgsl (one render pass per touched layer: cleared when the
//! layer is fresh, the decay triangle under blend ReverseSubtract by the blend constant, the stamps as instanced quads under blend Max),
//! and the clear map (the objects standing in the snow, `CLEAR_M` metres around the hero at `CLEAR_SIDE` texels, redrawn per frame).
use super::super::GatedQueue;
use super::tiles::Inst;

const WGSL: &str = include_str!("tiles.wgsl");
/// The clear map's side (m) and texels (0.25 m each), as tiles.wgsl `CLEAR_M`. [b104 KN2] (build 103_2 known item: a snow crater
/// more than 32 m from the hero showed the layer over it with the carve stamp's round pit) 64 -> 128 m = the whole tile ring
/// (`tiles::RING` x `TILE_M`): every carved tile lies inside the map, so every snow crater with a pit also has its clear disc.
pub const CLEAR_M: f32 = 128.0;
pub const CLEAR_SIDE: u32 = 512;
/// The taper (m) around a cleared object.
pub const CLEAR_TAPER: f32 = 0.4;

/// One frame's field work: layers handed to new tiles (cleared first), the decay units of this step (if one is due), the stamp
/// instances per layer and the clear discs (map-local metres: x, y, radius, taper).
#[derive(Default)]
pub(super) struct Work {
	pub fresh: Vec<usize>,
	pub decay: Option<[u8; 4]>,
	pub resident: Vec<usize>,
	pub stamps: Vec<(usize, Inst)>,
	pub clears: Vec<[f32; 4]>,
}

pub(super) struct TilesGpu {
	pub side: u32,
	pub slots: usize,
	_tex: wgpu::Texture,
	layers: Vec<wgpu::TextureView>,
	/// The whole array, for the layer's vertex lookup.
	pub array: wgpu::TextureView,
	stamp: wgpu::RenderPipeline,
	decay: wgpu::RenderPipeline,
	clear_pipe: wgpu::RenderPipeline,
	_clear_tex: wgpu::Texture,
	pub clear_view: wgpu::TextureView,
	ibuf: Option<(wgpu::Buffer, u64)>,
	cbuf: Option<(wgpu::Buffer, u64)>,
}

fn target(format: wgpu::TextureFormat, op: wgpu::BlendOperation, src: wgpu::BlendFactor) -> [Option<wgpu::ColorTargetState>; 1] {
	let c = wgpu::BlendComponent { src_factor: src, dst_factor: wgpu::BlendFactor::One, operation: op };
	[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState { color: c, alpha: c }), write_mask: wgpu::ColorWrites::ALL })]
}

impl TilesGpu {
	pub(super) fn new(device: &wgpu::Device, side: u32, slots: usize) -> TilesGpu {
		let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("snow & sand tiles"), source: wgpu::ShaderSource::Wgsl(crate::devtune::wgsl("ground_tiles", std::borrow::Cow::Borrowed(WGSL))) });
		let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
		let fmt = wgpu::TextureFormat::Rgba8Unorm;
		let tex = device.create_texture(&wgpu::TextureDescriptor {
			label: Some("snow & sand tiles"),
			size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: slots as u32 },
			mip_level_count: 1,
			sample_count: 1,
			dimension: wgpu::TextureDimension::D2,
			format: fmt,
			usage,
			view_formats: &[],
		});
		let layers = (0..slots as u32).map(|i| tex.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2), base_array_layer: i, array_layer_count: Some(1), ..Default::default() })).collect();
		let array = tex.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
		let cfmt = wgpu::TextureFormat::R8Unorm;
		let clear_tex = device.create_texture(&wgpu::TextureDescriptor {
			label: Some("snow & sand clear map"),
			size: wgpu::Extent3d { width: CLEAR_SIDE, height: CLEAR_SIDE, depth_or_array_layers: 1 },
			mip_level_count: 1,
			sample_count: 1,
			dimension: wgpu::TextureDimension::D2,
			format: cfmt,
			usage,
			view_formats: &[],
		});
		let clear_view = clear_tex.create_view(&Default::default());
		let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("snow & sand tiles"), bind_group_layouts: &[], immediate_size: 0 });
		let pipe = |label: &str, vs: &str, fs: &str, buffers: &[Option<wgpu::VertexBufferLayout<'_>>], targets: &[Option<wgpu::ColorTargetState>]| {
			device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
				label: Some(label),
				layout: Some(&pl),
				vertex: wgpu::VertexState { module: &module, entry_point: Some(vs), compilation_options: Default::default(), buffers },
				fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some(fs), compilation_options: Default::default(), targets }),
				primitive: Default::default(),
				depth_stencil: None,
				multisample: Default::default(),
				multiview_mask: None,
				cache: None,
			})
		};
		let one = wgpu::BlendFactor::One;
		let inst = [Some(wgpu::VertexBufferLayout { array_stride: 48, step_mode: wgpu::VertexStepMode::Instance, attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4] })];
		let disc = [Some(wgpu::VertexBufferLayout { array_stride: 16, step_mode: wgpu::VertexStepMode::Instance, attributes: &wgpu::vertex_attr_array![0 => Float32x4] })];
		let stamp = pipe("snow & sand stamps", "vs_stamp", "fs_stamp", &inst, &target(fmt, wgpu::BlendOperation::Max, one));
		let decay = pipe("snow & sand decay", "vs_full", "fs_one", &[], &target(fmt, wgpu::BlendOperation::ReverseSubtract, wgpu::BlendFactor::Constant));
		let clear_pipe = pipe("snow & sand clear map", "vs_clear", "fs_clear", &disc, &target(cfmt, wgpu::BlendOperation::Max, one));
		TilesGpu { side, slots, _tex: tex, layers, array, stamp, decay, clear_pipe, _clear_tex: clear_tex, clear_view, ibuf: None, cbuf: None }
	}

	/// Encodes `w` (the stamps sorted by layer on the way). The clear map is redrawn every call (cleared when there is no disc).
	pub(super) fn encode(&mut self, device: &wgpu::Device, queue: &GatedQueue, enc: &mut wgpu::CommandEncoder, w: &mut Work) {
		w.stamps.sort_by_key(|s| s.0);
		if !w.stamps.is_empty() {
			let data: Vec<Inst> = w.stamps.iter().map(|s| s.1).collect();
			let b = super::gpu::fit(device, &mut self.ibuf, (data.len() * 48) as u64, "snow & sand stamps");
			queue.write_buffer(b, 0, bytemuck::cast_slice(&data));
		}
		let decay = w.decay.filter(|u| *u != [0; 4]);
		let mut touch: Vec<usize> = w.fresh.iter().chain(w.stamps.iter().map(|s| &s.0)).copied().collect();
		if decay.is_some() {
			touch.extend(w.resident.iter().copied());
		}
		touch.sort_unstable();
		touch.dedup();
		for slot in touch.into_iter().filter(|&s| s < self.slots) {
			let fresh = w.fresh.contains(&slot);
			let lo = w.stamps.partition_point(|s| s.0 < slot) as u32;
			let hi = w.stamps.partition_point(|s| s.0 <= slot) as u32;
			let ops = wgpu::Operations { load: if fresh { wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT) } else { wgpu::LoadOp::Load }, store: wgpu::StoreOp::Store };
			let att = wgpu::RenderPassColorAttachment { view: &self.layers[slot], resolve_target: None, depth_slice: None, ops };
			let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("snow & sand tile"), color_attachments: &[Some(att)], ..Default::default() });
			if let (Some(u), false) = (decay, fresh) {
				let k = |i: usize| u[i] as f64 / 255.0;
				pass.set_pipeline(&self.decay);
				pass.set_blend_constant(wgpu::Color { r: k(0), g: k(1), b: k(2), a: k(3) });
				pass.draw(0..3, 0..1);
			}
			if let (true, Some(b)) = (hi > lo, self.ibuf.as_ref()) {
				pass.set_pipeline(&self.stamp);
				pass.set_vertex_buffer(0, b.0.slice(..));
				pass.draw(0..6, lo..hi);
			}
		}
		if !w.clears.is_empty() {
			let b = super::gpu::fit(device, &mut self.cbuf, (w.clears.len() * 16) as u64, "snow & sand clear discs");
			queue.write_buffer(b, 0, bytemuck::cast_slice(&w.clears));
		}
		let ops = wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store };
		let att = wgpu::RenderPassColorAttachment { view: &self.clear_view, resolve_target: None, depth_slice: None, ops };
		let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("snow & sand clear map"), color_attachments: &[Some(att)], ..Default::default() });
		if let (false, Some(b)) = (w.clears.is_empty(), self.cbuf.as_ref()) {
			pass.set_pipeline(&self.clear_pipe);
			pass.set_vertex_buffer(0, b.0.slice(..));
			pass.draw(0..6, 0..w.clears.len() as u32);
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_tile_shader_validates() {
		let m = naga::front::wgsl::parse_str(WGSL).unwrap_or_else(|e| panic!("tiles: {}", e.emit_to_string(WGSL)));
		naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).unwrap_or_else(|e| panic!("tiles validates: {e:?}"));
	}

	/// DX12 parity: the shader also goes through naga's HLSL writer.
	#[cfg(windows)]
	#[test]
	fn the_tile_shader_writes_hlsl() {
		let m = naga::front::wgsl::parse_str(WGSL).expect("tiles.wgsl parses");
		let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).expect("tiles.wgsl validates");
		let (options, pipeline) = (naga::back::hlsl::Options::default(), naga::back::hlsl::PipelineOptions::default());
		let mut s = String::new();
		naga::back::hlsl::Writer::new(&mut s, &options, &pipeline).write(&m, &info, None).expect("tiles.wgsl writes HLSL");
	}

	#[test]
	fn the_clear_map_constants_match_the_shader() {
		assert!(WGSL.contains(&format!("const CLEAR_M: f32 = {CLEAR_M:?};")));
		assert!(WGSL.contains(&format!("const TILE_M: f32 = {:?};", super::super::tiles::TILE_M)));
		// [b104 KN2] the layer reads the same map; the map spans the whole tile ring at 0.25 m texels.
		assert!(include_str!("layer.wgsl").contains(&format!("const CLEAR_M: f32 = {CLEAR_M:?};")));
		assert_eq!(CLEAR_M, super::super::tiles::RING as f32 * super::super::tiles::TILE_M);
		assert_eq!(CLEAR_M / CLEAR_SIDE as f32, 0.25);
	}
}
