//! Tests of the compute sky model reduction (`skyreduce.rs`): the shaders validate, and on a real device (skipped without a Vulkan
//! adapter) the compute + put passes write the same map bits as `fs_reduce` over made-up captures (8-bit faces with ties, dark
//! texels, a graded level).
use super::sky;
use super::{cs_source, put_source, Par};

const W: u32 = 48;
const H: u32 = 25;
const FACE: u32 = 64;

fn validate(src: &str, what: &str, entry: &str) {
	let m = naga::front::wgsl::parse_str(src).unwrap_or_else(|e| panic!("{what}: {}", e.emit_to_string(src)));
	assert!(m.entry_points.iter().any(|e| e.name == entry), "{what}: {entry}");
	let mut v = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all());
	v.validate(&m).unwrap_or_else(|e| panic!("{what} validates: {e:?}"));
}

#[test]
fn the_compute_and_put_shaders_validate() {
	validate(&cs_source(), "sky model reduce", "cs_reduce");
	validate(&put_source(W), "sky model put", "fs_put");
	validate(&put_source(W), "sky model put", "vs_put");
}

fn device(backends: wgpu::Backends) -> Option<(wgpu::Device, wgpu::Queue)> {
	let mut desc = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
	desc.backends = backends;
	let inst = wgpu::Instance::new(desc);
	let adapter = pollster::block_on(inst.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
	pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()
}

/// Six 64 x 64 faces of a made-up sky: a coloured gradient by face and height, pale "cloud" blobs, dark holes, noise (seed `seed`).
fn faces(seed: u32) -> Vec<u8> {
	let mut x = seed.wrapping_mul(2_654_435_761).wrapping_add(12345);
	let mut rnd = || {
		x ^= x << 13;
		x ^= x >> 17;
		x ^= x << 5;
		x
	};
	let mut out = Vec::with_capacity((6 * FACE * FACE * 4) as usize);
	for k in 0..6u32 {
		for y in 0..FACE {
			for _x in 0..FACE {
				let n = rnd();
				let h = y as f32 / FACE as f32;
				let mut c = [40.0 + 120.0 * h + 10.0 * k as f32, 80.0 + 60.0 * (1.0 - h), 200.0 - 30.0 * h];
				match n % 11 {
					0 | 1 => c = [c[0] * 0.5 + 120.0, c[1] * 0.5 + 120.0, c[2] * 0.5 + 120.0], // pale cloud
					2 => c = [2.0, 3.0, 4.0],                                                  // dark hole
					3 => c = [c[0], c[0], c[0]],                                               // grey
					_ => {}
				}
				let j = (n >> 8) % 7;
				for (i, v) in c.iter().enumerate() {
					out.push((v + j as f32 * (i as f32 - 1.0)).clamp(0.0, 255.0) as u8);
				}
				out.push(255);
			}
		}
	}
	out
}

/// The map `fs_reduce` (`old`) or the compute (`!old`) writes from `faces` with reduce uniform `rv`, read back (8 bytes a texel).
fn run(dev: &wgpu::Device, q: &wgpu::Queue, format: wgpu::TextureFormat, px: &[u8], rv: [f32; 8], old: bool) -> Vec<u8> {
	let ft = dev.create_texture(&wgpu::TextureDescriptor { label: None, size: wgpu::Extent3d { width: FACE, height: FACE, depth_or_array_layers: 6 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format, usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[] });
	q.write_texture(ft.as_image_copy(), px, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(FACE * 4), rows_per_image: Some(FACE) }, wgpu::Extent3d { width: FACE, height: FACE, depth_or_array_layers: 6 });
	let array = ft.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
	let map = dev.create_texture(&wgpu::TextureDescriptor { label: None, size: wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba16Float, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[] });
	let mv = map.create_view(&Default::default());
	let rbuf = dev.create_buffer(&wgpu::BufferDescriptor { label: None, size: 32, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
	q.write_buffer(&rbuf, 0, bytemuck::cast_slice(&rv));
	// The same sampler as skymodel.rs `sky_res`.
	let samp = dev.create_sampler(&wgpu::SamplerDescriptor { label: None, mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
	let mut enc = dev.create_command_encoder(&Default::default());
	if old {
		// As skymodel.rs `sky_res` / `cloud_sky` build and record it.
		let rmod = dev.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(sky::REDUCE.into()) });
		let entry = |binding: u32, ty: wgpu::BindingType| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty, count: None };
		let layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
			label: None,
			entries: &[
				entry(0, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
				entry(1, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false }),
				entry(2, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
			],
		});
		let group = dev.create_bind_group(&wgpu::BindGroupDescriptor {
			label: None,
			layout: &layout,
			entries: &[
				wgpu::BindGroupEntry { binding: 0, resource: rbuf.as_entire_binding() },
				wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&array) },
				wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&samp) },
			],
		});
		let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
		let pipe = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
			label: None,
			layout: Some(&pl),
			vertex: wgpu::VertexState { module: &rmod, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
			fragment: Some(wgpu::FragmentState { module: &rmod, entry_point: Some("fs_reduce"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba16Float, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
			primitive: Default::default(),
			depth_stencil: None,
			multisample: Default::default(),
			multiview_mask: None,
			cache: None,
		});
		let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
			label: None,
			color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &mv, resolve_target: None, depth_slice: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
			depth_stencil_attachment: None,
			timestamp_writes: None,
			occlusion_query_set: None,
			multiview_mask: None,
		});
		p.set_pipeline(&pipe);
		p.set_bind_group(0, &group, &[]);
		p.draw(0..3, 0..1);
	} else {
		Par::new(dev, &rbuf, &array, &samp, (W, H), &|_: &str, s: String| s).run(&mut enc, &mv, (None, None));
	}
	let row = 512u32; // 48 x 8 bytes, padded to 256
	let rb = dev.create_buffer(&wgpu::BufferDescriptor { label: None, size: (row * H) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
	enc.copy_texture_to_buffer(map.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &rb, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(H) } }, wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 });
	q.submit([enc.finish()]);
	rb.slice(..).map_async(wgpu::MapMode::Read, |_| {});
	dev.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
	let data = rb.slice(..).get_mapped_range().expect("mapped").to_vec();
	(0..H as usize).flat_map(|y| data[y * row as usize..y * row as usize + W as usize * 8].to_vec()).collect()
}

/// The compute reduction writes the very bits of `fs_reduce`, for 8-bit faces (both channel orders), several suns and with / without
/// the grade, on Vulkan and on DirectX 12 (each skipped where the machine has no such adapter).
#[test]
fn the_compute_reduction_matches_fs_reduce_bit_for_bit() {
	for backends in [wgpu::Backends::VULKAN, wgpu::Backends::DX12] {
		match device(backends) {
			Some((dev, q)) => same_bits(&dev, &q, backends),
			None => eprintln!("no {backends:?} device: skipped"),
		}
	}
}

fn same_bits(dev: &wgpu::Device, q: &wgpu::Queue, backends: wgpu::Backends) {
	let n = |v: [f32; 3]| {
		let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
		[v[0] / l, v[1] / l, v[2] / l]
	};
	let suns = [n([0.3, 0.5, 0.8]), n([-0.7, 0.2, 0.25]), n([0.0, -0.9, 0.05])];
	let mut checked = 0;
	for (si, sun) in suns.iter().enumerate() {
		for (pale, disc) in [(0.0f32, 1.0f32), (0.6, 0.0), (1.0, 1.0)] {
			for format in [wgpu::TextureFormat::Bgra8Unorm, wgpu::TextureFormat::Rgba8Unorm] {
				let px = faces(si as u32 * 7 + (pale * 10.0) as u32);
				let rv = [sun[0], sun[1], sun[2], disc, W as f32, H as f32, (H - 1) as f32, pale];
				let a = run(dev, q, format, &px, rv, true);
				let b = run(dev, q, format, &px, rv, false);
				let diff: Vec<usize> = (0..a.len() / 8).filter(|&t| a[t * 8..t * 8 + 8] != b[t * 8..t * 8 + 8]).collect();
				assert!(diff.is_empty(), "{backends:?} sun {si} pale {pale} {format:?}: {} texels differ, first (x {}, y {})", diff.len(), diff[0] % W as usize, diff[0] / W as usize);
				assert!(a.chunks(8).any(|t| t != [0u8; 8]), "the map is not empty");
				checked += 1;
			}
		}
	}
	assert_eq!(checked, 18);
	eprintln!("{backends:?}: 18 cases bit-identical");
}
