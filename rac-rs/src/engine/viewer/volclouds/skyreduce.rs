//! [PC] perf (b118 C2): the sky model reduction (`sky.rs` REDUCE `fs_reduce`) as a compute pass, one workgroup of 96 threads per
//! model texel, and a put pass that writes its results into the model map.
//!
//! Why: `fs_reduce` ran one fragment per map texel (48 x 25 = 1200) with the 96 samples in a private array and `robust`'s
//! 96 x 96 score loop on top: ~3 ms of GPU every capture (GPUCOST.md 3.8). Here each thread takes one sample and counts the samples
//! at or below its own score; only the order-dependent steps stay serial in thread 0 (the cut, the colour sum, the sun colour's
//! brightest sample), in the same order and with the same expressions as `fs_reduce` / `robust`, so the f32 results are the same
//! bits. They go to a storage buffer and `fs_put` returns them as the fragment output into the Rgba16Float map: the f32 -> f16
//! conversion is the very one `fs_reduce`'s output went through. Switch: RAC_C2=0 keeps `fs_reduce` (skymodel.rs `c2_on`).

use super::sky;

/// The compute entry, appended to `sky::REDUCE` (it shares `r`, `faces`, `fsamp` and the helpers `cube`, `dir_of`, `grade`, `score`,
/// `luma`, `N`, `KEEP`).
pub(super) const CS: &str = r#"
@group(0) @binding(3) var<storage, read_write> outv: array<vec4<f32>>;
var<workgroup> wcol: array<vec3<f32>, 96>;
var<workgroup> wsc: array<f32, 96>;
var<workgroup> wbelow: array<i32, 96>;

// One workgroup per model texel (x = column, y = row; the last row holds the single values), thread t = sample t of fs_reduce's
// loops (i = t / 12, j = t % 12).
@compute @workgroup_size(96)
fn cs_reduce(@builtin(workgroup_id) g: vec3<u32>, @builtin(num_workgroups) nw: vec3<u32>, @builtin(local_invocation_index) t: u32) {
	let c = vec2<i32>(g.xy);
	let sun = r.sun.xyz;
	let w = r.p.x;
	let sectors = r.p.z;
	let i = i32(t) / 12;
	let j = i32(t) % 12;
	// 0 = a robust texel (tint 1: the sky bands; tint 0: zenith / horizon / below), 1 = toward the sun, 2 = the sun's colour.
	var kind = 0;
	var tint = 0.0;
	var smid = 0.0;
	if (f32(c.y) < sectors) {
		let s0 = -0.2 + 1.2 * f32(c.x) / (w - 1.0);
		let sec = 6.2831853 / sectors;
		let a0 = sec * (f32(c.y) + 0.5);
		let ds = 1.2 / (w - 1.0);
		let s = clamp(s0 + ds * (f32(i) - 3.5) * 1.2, -0.25, 0.999);
		let a = a0 + (f32(j) - 5.5) * sec * 0.32;
		wcol[t] = cube(dir_of(s, a));
		tint = 1.0;
		smid = s0;
	} else if (c.x == 0) {
		kind = 1;
	} else if (c.x == 1) {
		kind = 2;
		if (t < 64u) {
			let fi = f32(t);
			let rr = 0.06 * sqrt(fi / 64.0);
			let a = fi * 2.39996;
			let up = normalize(cross(sun, vec3<f32>(0.0, 0.0, 1.0)) + vec3<f32>(1.0e-4, 0.0, 0.0));
			let side = cross(up, sun);
			wcol[t] = cube(normalize(sun + (up * cos(a) + side * sin(a)) * rr));
		}
	} else {
		var band = vec2<f32>(0.85, 0.999);
		if (c.x == 3) { band = vec2<f32>(0.0, 0.08); }
		if (c.x == 4) { band = vec2<f32>(-0.2, -0.04); }
		let s = mix(band.x, band.y, (f32(i) + 0.5) / 8.0);
		wcol[t] = cube(dir_of(s, f32(j) * 0.5236 + 0.13));
		smid = (band.x + band.y) * 0.5;
	}
	workgroupBarrier();
	let si = score(wcol[t]);
	wsc[t] = si;
	workgroupBarrier();
	// robust's inner loop: the samples at or below this one's score (ties count).
	var below = 0;
	for (var k = 0; k < N; k++) {
		below += select(0, 1, wsc[k] <= si);
	}
	wbelow[t] = below;
	workgroupBarrier();
	if (t != 0u) { return; }
	var res = r.sun;
	if (kind == 0) {
		// robust's outer loop and its sum, serial in sample order.
		var cut = 1.0e9;
		let want = i32(f32(N) * (1.0 - KEEP));
		for (var k = 0; k < N; k++) {
			let sk = wsc[k];
			if (wbelow[k] > want && sk < cut) { cut = sk; }
		}
		var acc = vec3<f32>(0.0);
		var wt = 0.0;
		for (var k = 0; k < N; k++) {
			let cc = wcol[k];
			let kk = select(0.0, 1.0, score(cc) >= cut);
			acc += cc * kk;
			wt += kk;
		}
		res = vec4<f32>(grade(acc / max(wt, 1.0), smid, tint), 1.0);
	} else if (kind == 2) {
		var best = vec3<f32>(0.0);
		for (var k = 0; k < 64; k++) {
			let s = wcol[k];
			if (luma(s) > luma(best)) { best = s; }
		}
		res = vec4<f32>(best, 1.0);
	}
	outv[g.y * nw.x + g.x] = res;
}
"#;

/// The put pass: the reduction's f32 results as the fragment output of each map texel. `MAPW` is replaced with the map width.
const PUT: &str = r#"
@group(0) @binding(0) var<storage, read> outv: array<vec4<f32>>;
struct VO { @builtin(position) pos: vec4<f32> };
@vertex fn vs_put(@builtin(vertex_index) i: u32) -> VO {
	let x = f32((i << 1u) & 2u);
	let y = f32(i & 2u);
	var o: VO;
	o.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
	return o;
}
@fragment fn fs_put(v: VO) -> @location(0) vec4<f32> {
	let c = vec2<u32>(v.pos.xy);
	return outv[c.y * MAPWu + c.x];
}
"#;

/// The compute module's source: `sky::REDUCE` plus `CS`.
pub(super) fn cs_source() -> String {
	format!("{}{}", sky::REDUCE, CS)
}

/// The put module's source for a map `w` texels wide.
pub(super) fn put_source(w: u32) -> String {
	PUT.replace("MAPW", &w.to_string())
}

/// The parallel reduction's GPU objects (made with the sky model's resources, `skymodel.rs` `sky_res`).
pub(in crate::viewer) struct Par {
	cpipe: wgpu::ComputePipeline,
	cgroup: wgpu::BindGroup,
	ppipe: wgpu::RenderPipeline,
	pgroup: wgpu::BindGroup,
	size: (u32, u32),
}

impl Par {
	/// `rbuf` / `faces` / `samp` = the bindings 0..2 of `fs_reduce`; `size` = the map in texels; `wgsl` = the dev shader hook
	/// (`devtune::wgsl` in the game, identity in tests).
	pub(in crate::viewer) fn new(device: &wgpu::Device, rbuf: &wgpu::Buffer, faces: &wgpu::TextureView, samp: &wgpu::Sampler, size: (u32, u32), wgsl: &dyn Fn(&str, String) -> String) -> Par {
		let out = device.create_buffer(&wgpu::BufferDescriptor { label: Some("sky model reduce"), size: size.0 as u64 * size.1 as u64 * 16, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
		let cmod = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("sky model reduce"), source: wgpu::ShaderSource::Wgsl(wgsl("sky model reduce", cs_source()).into()) });
		let e = |binding: u32, ty: wgpu::BindingType| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::COMPUTE, ty, count: None };
		let clayout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
			label: Some("sky model reduce"),
			entries: &[
				e(0, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
				e(1, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false }),
				e(2, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
				e(3, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None }),
			],
		});
		let cgroup = device.create_bind_group(&wgpu::BindGroupDescriptor {
			label: Some("sky model reduce"),
			layout: &clayout,
			entries: &[
				wgpu::BindGroupEntry { binding: 0, resource: rbuf.as_entire_binding() },
				wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(faces) },
				wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(samp) },
				wgpu::BindGroupEntry { binding: 3, resource: out.as_entire_binding() },
			],
		});
		let cpl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("sky model reduce"), bind_group_layouts: &[Some(&clayout)], immediate_size: 0 });
		let cpipe = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("sky model reduce"), layout: Some(&cpl), module: &cmod, entry_point: Some("cs_reduce"), compilation_options: Default::default(), cache: None });
		let pmod = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("sky model put"), source: wgpu::ShaderSource::Wgsl(wgsl("sky model put", put_source(size.0)).into()) });
		let playout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
			label: Some("sky model put"),
			entries: &[wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None }, count: None }],
		});
		let pgroup = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("sky model put"), layout: &playout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: out.as_entire_binding() }] });
		let ppl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("sky model put"), bind_group_layouts: &[Some(&playout)], immediate_size: 0 });
		let ppipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
			label: Some("sky model put"),
			layout: Some(&ppl),
			vertex: wgpu::VertexState { module: &pmod, entry_point: Some("vs_put"), compilation_options: Default::default(), buffers: &[] },
			fragment: Some(wgpu::FragmentState { module: &pmod, entry_point: Some("fs_put"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba16Float, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
			primitive: Default::default(),
			depth_stencil: None,
			multisample: Default::default(),
			multiview_mask: None,
			cache: None,
		});
		Par { cpipe, cgroup, ppipe, pgroup, size }
	}

	/// Records the reduction into `map` (cleared to black first, as `fs_reduce`'s pass). `ts` = the timestamp writes of the two passes.
	pub(in crate::viewer) fn run(&self, enc: &mut wgpu::CommandEncoder, map: &wgpu::TextureView, ts: (Option<wgpu::ComputePassTimestampWrites<'_>>, Option<wgpu::RenderPassTimestampWrites<'_>>)) {
		let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("sky model reduce"), timestamp_writes: ts.0 });
		cp.set_pipeline(&self.cpipe);
		cp.set_bind_group(0, &self.cgroup, &[]);
		cp.dispatch_workgroups(self.size.0, self.size.1, 1);
		drop(cp);
		let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
			label: Some("sky model"),
			color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: map, resolve_target: None, depth_slice: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
			depth_stencil_attachment: None,
			timestamp_writes: ts.1,
			occlusion_query_set: None,
			multiview_mask: None,
		});
		p.set_pipeline(&self.ppipe);
		p.set_bind_group(0, &self.pgroup, &[]);
		p.draw(0..3, 0..1);
	}
}

#[cfg(test)]
#[path = "skyreduce_tests.rs"]
mod tests;
