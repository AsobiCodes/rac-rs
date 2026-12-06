//! [PC] b89 Snow & sand blast particles, GPU half (burst.rs has the CPU half): one pipeline (burst.wgsl), a uniform block and the
//! instance buffer, drawn in the level pass right after the snow layer (gpu.rs `pass_ground`), so the layer never paints over them.
//! Also draws the hero's kicked-up puffs. Built at the first frame with a particle; a refused shader turns only Snow & sand off
//! (`pipe_guard`). `RAC_BURST_WGSL=<file>` loads the shader from disk (dev). Look knobs (RAC_TUNE): gfx_lx/ly/lz the light (shared
//! with the prints), gfb_lit shading strength, gfb_bright brightness, gfb_glint snow fleck glint, gfb_blur motion-blur time (s),
//! gfb_spin / gfb_cspin clump / cloud spin (rad/s), gfb_wind wind speed (m/s, burst.rs).
use super::super::*;
use super::burst::{instances, CAP};
use super::gpu::{fit, GroundEnv};
use super::GroundFx;

const WGSL: &str = include_str!("burst.wgsl");

/// Rows of the uniform block (struct BU): view-projection (4), eye, right, up, light, look.
pub(super) const ROWS: usize = 9;

pub(super) struct BurstGpu {
	pub(super) key: (wgpu::TextureFormat, wgpu::TextureFormat, u32),
	pipe: wgpu::RenderPipeline,
	bind: wgpu::BindGroup,
	ubuf: wgpu::Buffer,
	ibuf: Option<(wgpu::Buffer, u64)>,
}

impl BurstGpu {
	pub(super) fn new(env: &GroundEnv<'_>) -> BurstGpu {
		let device = env.device;
		let src = match std::env::var_os("RAC_BURST_WGSL").and_then(|p| std::fs::read_to_string(p).ok()) {
			Some(s) => std::borrow::Cow::Owned(s),
			None => std::borrow::Cow::Borrowed(WGSL),
		};
		let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("snow & sand bursts"), source: wgpu::ShaderSource::Wgsl(crate::devtune::wgsl("burst", src)) });
		let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
			label: Some("snow & sand bursts"),
			entries: &[wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None }],
		});
		let ubuf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("snow & sand bursts"), size: (ROWS * 16) as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
		let bind = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("snow & sand bursts"), layout: &layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() }] });
		let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("snow & sand bursts"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
		let samples = msaa();
		let blend = |src, dst| wgpu::BlendComponent { src_factor: src, dst_factor: dst, operation: wgpu::BlendOperation::Add };
		// Premultiplied over; the destination alpha stays.
		let pre = wgpu::BlendState { color: blend(wgpu::BlendFactor::One, wgpu::BlendFactor::OneMinusSrcAlpha), alpha: blend(wgpu::BlendFactor::Zero, wgpu::BlendFactor::One) };
		let inst = [Some(wgpu::VertexBufferLayout { array_stride: 64, step_mode: wgpu::VertexStepMode::Instance, attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4] })];
		let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
			label: Some("snow & sand bursts"),
			layout: Some(&pl),
			vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_burst"), compilation_options: Default::default(), buffers: &inst },
			fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs_burst"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: env.format, blend: Some(pre), write_mask: wgpu::ColorWrites::ALL })] }),
			primitive: Default::default(),
			depth_stencil: Some(wgpu::DepthStencilState { format: env.depth_format, depth_write_enabled: Some(false), depth_compare: Some(wgpu::CompareFunction::LessEqual), stencil: Default::default(), bias: Default::default() }),
			multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
			multiview_mask: None,
			cache: None,
		});
		BurstGpu { key: (env.format, env.depth_format, samples), pipe, bind, ubuf, ibuf: None }
	}
}

/// The uniform rows (struct BU in burst.wgsl).
pub(super) fn rows(env: &GroundEnv<'_>, time: f32) -> [[f32; 4]; ROWS] {
	let t = crate::devtune::f32;
	let l = normalise([t("gfx_lx", 0.55), t("gfx_ly", 0.35), t("gfx_lz", 0.76)]);
	let mut r = [[0.0f32; 4]; ROWS];
	r[..4].copy_from_slice(&env.view_proj);
	r[4] = [env.eye[0], env.eye[1], env.eye[2], time];
	r[5] = [env.right[0], env.right[1], env.right[2], t("gfb_blur", 1.0 / 60.0)];
	r[6] = [env.up[0], env.up[1], env.up[2], 0.0];
	r[7] = [l[0], l[1], l[2], t("gfb_lit", 0.8)];
	r[8] = [t("gfb_bright", 1.0), t("gfb_glint", 1.2), t("gfb_spin", 5.0), t("gfb_cspin", 0.25)];
	r
}

/// A monotonic wall clock in seconds (the pause detection's).
fn wall() -> f64 {
	static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
	T0.get_or_init(std::time::Instant::now).elapsed().as_secs_f64()
}

impl GroundFx {
	/// Steps and draws the blast particles and the hero's puffs into the level pass (after the snow layer). True = it changed the
	/// pass's bind group 0 (the caller sets the level's back). Nothing when Off, in the arrival warp, on the Classic half of the split
	/// view, for another scene or with nothing in the air.
	pub(crate) fn draw_bursts(&mut self, pass: &mut wgpu::RenderPass<'_>, surf: &super::Surface, env: &GroundEnv<'_>) -> bool {
		let level = crate::snow_option::level();
		if level == 0 || env.warp || surf.is_empty() || surf.id != self.surface || !crate::splitview::fx(true) || super::super::pipe_guard::off(super::super::pipe_guard::Effect::Snow) {
			return false;
		}
		let dt = self.bursts.pace(self.clock, wall());
		if dt > 0.0 {
			let under = |p: [f32; 3]| surf.under(p).map(|(_, z)| z);
			self.bursts.step(dt, &under, CAP[level.min(3) as usize]);
			self.puffs.step(dt);
		}
		if self.bursts.list.is_empty() && self.puffs.list.is_empty() {
			return false;
		}
		let key = (env.format, env.depth_format, msaa());
		if self.burst_gpu.as_ref().is_none_or(|r| r.key != key) {
			self.burst_gpu = super::super::pipe_guard::guard(env.device, super::super::pipe_guard::Effect::Snow, || BurstGpu::new(env));
		}
		let Some(res) = self.burst_gpu.as_mut() else { return false };
		let mut inst = std::mem::take(&mut self.burst_inst);
		instances(&self.bursts.list, &self.puffs.list, env.eye, &mut inst);
		let n = inst.len() as u32;
		if n > 0 {
			let b = fit(env.device, &mut res.ibuf, (inst.len() * 64) as u64, "snow & sand bursts");
			env.queue.write_buffer(b, 0, bytemuck::cast_slice(&inst));
			env.queue.write_buffer(&res.ubuf, 0, bytemuck::cast_slice(&rows(env, self.bursts.time)));
		}
		self.burst_inst = inst;
		let Some(ib) = res.ibuf.as_ref().filter(|_| n > 0) else { return false };
		super::super::passtime::lap(pass, "level before bursts"); // RAC_GPU_PASSES: the particles' own GPU time (the lap below)
		pass.set_bind_group(0, &res.bind, &[]);
		pass.set_pipeline(&res.pipe);
		pass.set_vertex_buffer(0, ib.0.slice(..));
		pass.draw(0..6, 0..n);
		super::super::passtime::lap(pass, "snow & sand bursts");
		true
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn parse() -> naga::Module {
		naga::front::wgsl::parse_str(WGSL).unwrap_or_else(|e| panic!("burst: {}", e.emit_to_string(WGSL)))
	}

	/// The shader parses and validates (naga) with its two entry points; its uniform block is as large as the rust rows.
	#[test]
	fn burst_shader_validates() {
		let m = parse();
		let names: Vec<_> = m.entry_points.iter().map(|e| e.name.as_str()).collect();
		for want in ["vs_burst", "fs_burst"] {
			assert!(names.contains(&want), "missing entry {want}");
		}
		let mut v = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all());
		v.validate(&m).unwrap_or_else(|e| panic!("burst validates: {e:?}"));
		let bu = m.types.iter().find(|(_, t)| t.name.as_deref() == Some("BU")).expect("struct BU");
		match &bu.1.inner {
			naga::TypeInner::Struct { span, .. } => assert_eq!(*span as usize, ROWS * 16, "the rust block and the shader block differ"),
			other => panic!("BU is {other:?}"),
		}
	}

	/// DX12 parity: the shader also goes through naga's HLSL writer.
	#[cfg(windows)]
	#[test]
	fn burst_shader_writes_hlsl() {
		let m = parse();
		let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).expect("wgsl validate");
		let (options, pipeline) = (naga::back::hlsl::Options::default(), naga::back::hlsl::PipelineOptions::default());
		let mut out = String::new();
		naga::back::hlsl::Writer::new(&mut out, &options, &pipeline).write(&m, &info, None).expect("HLSL writes");
		assert!(out.contains("vs_burst") && out.contains("fs_burst"));
	}
}
