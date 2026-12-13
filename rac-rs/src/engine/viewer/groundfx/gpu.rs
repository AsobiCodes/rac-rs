//! [PC] Snow & sand, GPU half (mod.rs has the CPU half): the field texture (Rgba32Float, `n` x `n`, only the stamped rectangles are
//! uploaded), the decal mesh (rebuilt when the set of tiles with prints changes), and the decal pipeline of
//! ground.wgsl in the level pass ([b89] the puffs: burst_gpu.rs). Built at the first frame with a print; a refused shader turns only this effect off (`pipe_guard`).
//! `RAC_GROUND_WGSL=<file>` loads the shader from disk (dev). Look knobs (RAC_TUNE): gfx_lx/ly/lz light direction, gfx_lit shading
//! strength, gfx_snow_d / gfx_sand_d print depth (m), gfx_fade0/1 fade distances, gfx_glint sparkle, gfx_press floor tint, gfx_puff
//! puff brightness.
use super::super::*;
use super::GroundFx;

const WGSL: &str = include_str!("ground.wgsl");

/// [b97] The shader as built: the file (or the dev override) plus the crater profile's constants (`CRATER_RIM_OUT`, layer.rs `source`).
fn full_source(text: &str) -> String {
	format!("{text}\n{}", crate::ground_crater::wgsl_consts())
}

/// Rows of the uniform block (struct GU): view-projection (4), eye, win, light, right, up, snow, sand, look.
pub(super) const ROWS: usize = 12;
/// [b97] The whole uniform block (struct GU): the rows above, then the shown craters' rows (`crater: array<vec4<f32>, 65>`, the layer's).
pub(super) const U_ROWS: usize = ROWS + crate::ground_crater::GPU_ROWS;

/// [b97] M1 (review 96): the crater decal's vertex input. `vertex_attr_array![0 => .., 3 => ..]` gives offsets by LIST ORDER (0, then 16),
/// not by location, so build 96's location 3 read byte 16 (the slope) instead of byte 48. Explicit now: only location 0 = the vec4 `a` (x, y,
/// z moved, dz) of `layer_mesh::Vert`, byte 0; the strength comes from the rows (ground.wgsl `crater_alpha`). A test pins it to the shader.
/// [b105 M, review A-m1] Plus `b` (byte 16, location 1: the LOD dz mid / far) and `d` (byte 48, location 3: the forced-far flag in w), so
/// `vs_decal_crater` follows the drawn terrain LOD like `vs_crater` (`crater_lod_dz`).
const CRATER_ATTRS: [wgpu::VertexAttribute; 3] = [
	wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 0, shader_location: 0 },
	wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 16, shader_location: 1 },
	wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 48, shader_location: 3 },
];

/// What the level pass hands the effect.
pub(crate) struct GroundEnv<'a> {
	pub device: &'a wgpu::Device,
	pub queue: &'a GatedQueue,
	pub format: wgpu::TextureFormat,
	pub depth_format: wgpu::TextureFormat,
	/// Column-major (`m[column][row]`), as the level's uniform.
	pub view_proj: [[f32; 4]; 4],
	pub eye: [f32; 3],
	pub right: [f32; 3],
	pub up: [f32; 3],
	pub warp: bool,
}

/// The pipelines and buffers (made at the first frame with a print).
pub(super) struct Res {
	key: (wgpu::TextureFormat, wgpu::TextureFormat, u32),
	decal: wgpu::RenderPipeline,
	/// [b96] the same decal over the sand crater mesh (layer_mesh `Vert` stride, position only).
	decal_crater: wgpu::RenderPipeline,
	layout: wgpu::BindGroupLayout,
	ubuf: wgpu::Buffer,
	/// The field texture, its bind group and side.
	tex: Option<(wgpu::Texture, wgpu::BindGroup, usize)>,
	vbuf: Option<(wgpu::Buffer, u64)>,
	verts: u32,
}

fn blend(src: wgpu::BlendFactor, dst: wgpu::BlendFactor) -> wgpu::BlendComponent {
	wgpu::BlendComponent { src_factor: src, dst_factor: dst, operation: wgpu::BlendOperation::Add }
}

impl Res {
	fn new(env: &GroundEnv<'_>) -> Res {
		let device = env.device;
		let text = std::env::var_os("RAC_GROUND_WGSL").and_then(|p| std::fs::read_to_string(p).ok());
		let src = std::borrow::Cow::Owned(full_source(text.as_deref().unwrap_or(WGSL)));
		let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("snow & sand"), source: wgpu::ShaderSource::Wgsl(crate::devtune::wgsl("ground", src)) });
		let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
			label: Some("snow & sand"),
			entries: &[
				wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
				wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
			],
		});
		let ubuf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("snow & sand"), size: (U_ROWS * 16) as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
		let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("snow & sand"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
		let samples = msaa();
		let depth = Some(wgpu::DepthStencilState { format: env.depth_format, depth_write_enabled: Some(false), depth_compare: Some(wgpu::CompareFunction::LessEqual), stencil: Default::default(), bias: Default::default() });
		let pipe = |label: &str, vs: &str, fs: &str, buffers: &[Option<wgpu::VertexBufferLayout<'_>>], b: wgpu::BlendState| {
			device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
				label: Some(label),
				layout: Some(&pl),
				vertex: wgpu::VertexState { module: &module, entry_point: Some(vs), compilation_options: Default::default(), buffers },
				fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some(fs), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: env.format, blend: Some(b), write_mask: wgpu::ColorWrites::ALL })] }),
				primitive: Default::default(),
				depth_stencil: depth.clone(),
				multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
				multiview_mask: None,
				cache: None,
			})
		};
		// Modulate 2x: out = src * dst + dst * src; the destination alpha stays.
		let modulate = wgpu::BlendState { color: blend(wgpu::BlendFactor::Dst, wgpu::BlendFactor::Src), alpha: blend(wgpu::BlendFactor::Zero, wgpu::BlendFactor::One) };
		let vtx = [Some(wgpu::VertexBufferLayout { array_stride: 16, step_mode: wgpu::VertexStepMode::Vertex, attributes: &wgpu::vertex_attr_array![0 => Float32x4] })];
		let decal = pipe("snow & sand decal", "vs_decal", "fs_decal", &vtx, modulate);
		let cvtx = [Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<super::layer_mesh::Vert>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &CRATER_ATTRS })];
		let decal_crater = pipe("snow & sand crater decal", "vs_decal_crater", "fs_decal_crater", &cvtx, modulate);
		// [b89] the puffs moved to burst_gpu.rs (drawn after the snow layer); ground.wgsl keeps vs_puff / fs_puff unused.
		Res { key: (env.format, env.depth_format, samples), decal, decal_crater, layout, ubuf, tex: None, vbuf: None, verts: 0 }
	}

	/// The field texture of side `n` (a new one = all zero = no prints).
	fn texture(&mut self, device: &wgpu::Device, n: usize, fresh: bool) {
		if !fresh && self.tex.as_ref().is_some_and(|t| t.2 == n) {
			return;
		}
		let tex = device.create_texture(&wgpu::TextureDescriptor {
			label: Some("snow & sand field"),
			size: wgpu::Extent3d { width: n as u32, height: n as u32, depth_or_array_layers: 1 },
			mip_level_count: 1,
			sample_count: 1,
			dimension: wgpu::TextureDimension::D2,
			format: wgpu::TextureFormat::Rgba32Float,
			usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
			view_formats: &[],
		});
		let view = tex.create_view(&Default::default());
		let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
			label: Some("snow & sand"),
			layout: &self.layout,
			entries: &[wgpu::BindGroupEntry { binding: 0, resource: self.ubuf.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) }],
		});
		self.tex = Some((tex, bind, n));
	}
}

/// A buffer of at least `need` bytes in `slot` (grown by doubling).
pub(super) fn fit<'a>(device: &wgpu::Device, slot: &'a mut Option<(wgpu::Buffer, u64)>, need: u64, label: &str) -> &'a wgpu::Buffer {
	if slot.as_ref().is_none_or(|s| s.1 < need) {
		let size = need.next_power_of_two().max(4096);
		*slot = Some((device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }), size));
	}
	&slot.as_ref().expect("made").0
}

/// The uniform rows (struct GU in ground.wgsl).
pub(super) fn rows(env: &GroundEnv<'_>, clock: f32, n: usize, level: u8, colour: &[[f32; 3]; 3]) -> [[f32; 4]; ROWS] {
	let t = crate::devtune::f32;
	let l = normalise([t("gfx_lx", 0.55), t("gfx_ly", 0.35), t("gfx_lz", 0.76)]);
	let k = t("gfx_puff", 0.9);
	let c = |i: usize| [colour[i][0] * k, colour[i][1] * k, colour[i][2] * k];
	let mut r = [[0.0f32; 4]; ROWS];
	r[..4].copy_from_slice(&env.view_proj);
	r[4] = [env.eye[0], env.eye[1], env.eye[2], clock];
	r[5] = [super::field::CELL, n as f32, level as f32, 0.0];
	r[6] = [l[0], l[1], l[2], t("gfx_lit", 0.7)];
	r[7] = [env.right[0], env.right[1], env.right[2], 0.0];
	r[8] = [env.up[0], env.up[1], env.up[2], 0.0];
	let s = c(0);
	r[9] = [s[0], s[1], s[2], t("gfx_snow_d", 0.025)];
	let s = c(1);
	r[10] = [s[0], s[1], s[2], t("gfx_sand_d", 0.028)];
	r[11] = [t("gfx_fade0", 22.0), t("gfx_fade1", 34.0), t("gfx_glint", 1.4), t("gfx_press", 1.3)];
	r
}

impl Gpu {
	/// The level pass's call: prints and puffs on the listed ground, then the level's bind group 0 back if the effect changed it.
	/// [b127 GX] `parts` = (the ground: prints, layer, crater mesh; the bursts): the level pass draws the blended moby texels between
	/// the two on a frame whose layer or crater mesh draws (gpu/draw/pass_world/blend.rs); else both at once as before.
	pub(in crate::viewer) fn pass_ground(&self, pass: &mut wgpu::RenderPass<'_>, scene: &Scene, cam: &Camera, u: &Uniforms, warp: bool, parts: (bool, bool)) {
		let f = [cam.pitch.cos() * cam.yaw.cos(), cam.pitch.cos() * cam.yaw.sin(), cam.pitch.sin()];
		let right = normalise(cross(f, cam.up));
		let env = GroundEnv { device: &self.device, queue: &self.queue, format: self.config.format, depth_format: self.depth_format, view_proj: u.view_proj, eye: cam.pos, right, up: cross(right, f), warp };
		let mut fx = self.groundfx.borrow_mut();
		let decal = parts.0 && fx.draw(pass, &scene.ground, &env);
		// [PC] build 88: the knee-deep snow layer and the crater mesh after the prints (layer.rs).
		let tex = super::layer::LayerTex { layout: &self.tex_layout, groups: &scene.bind_groups, slots: &scene.tex_slots };
		let layer = parts.0 && fx.draw_layer(pass, &scene.ground, &env, u, &tex);
		// [PC] b89: the blast particles and the hero's puffs after the layer (burst_gpu.rs), so the layer never paints over them.
		if (parts.1 && fx.draw_bursts(pass, &scene.ground, &env)) | layer | decal { pass.set_bind_group(0, &self.ubind, &[]); }
	}
}

/// [b97] m1 (review 96): is a live print tile within a shown crater's reach (R x `RIM_OUT` + a print's reach, as a tile box)? `rows` = the
/// shown craters' rows (row 0 = count, then per crater (x, y, z, R) and one more row). Only then the crater decal has anything to draw.
pub(super) fn prints_reach_craters<V>(tiles: &std::collections::HashMap<(i32, i32), V>, rows: &super::crater_mesh::CraterU) -> bool {
	if tiles.is_empty() {
		return false;
	}
	let n = (rows.0[0][0].max(0.0) as usize).min(crate::ground_crater::MAX_VISUAL);
	(0..n).any(|k| {
		let c = rows.0[1 + 2 * k];
		let reach = c[3].max(0.01) * crate::ground_crater::RIM_OUT + 0.3;
		let (lo, hi) = (super::surface::tile(c[0] - reach, c[1] - reach), super::surface::tile(c[0] + reach, c[1] + reach));
		(lo.1..=hi.1).any(|ty| (lo.0..=hi.0).any(|tx| tiles.contains_key(&(tx, ty))))
	})
}

/// [b96] The prints on the sand crater mesh: drawn right after the mesh (layer.rs `draw_layer`), the mesh's own vertices carry the
/// crater floor height (crater_mesh.rs `vertex`: z moved by the profile), so a print inside a shown crater lies on the floor the picture
/// draws. Shader `fs_decal_crater` (ground.wgsl; the print's shade of `fs_decal`, field texture keyed by world x, y, scaled per pixel by the
/// mesh's own opacity from the uniform's crater rows), depth test on, no depth write. [b97] Nothing without a live print tile near a shown
/// crater (`live`, `prints_reach_craters`) or before the terrain decal made its pipeline and field (`GroundFx::draw` ran first this frame).
pub(super) fn crater_decal(pass: &mut wgpu::RenderPass<'_>, res: Option<&Res>, craters: &super::layer_job::LayerBufs, live: bool) {
	let Some(res) = res else { return };
	let Some(bind) = res.tex.as_ref().map(|t| &t.1) else { return };
	if !live || !craters.shown() {
		return;
	}
	pass.set_bind_group(0, bind, &[]);
	pass.set_pipeline(&res.decal_crater);
	craters.draw(pass, |_, _| {});
}

impl GroundFx {
	/// Draws the prints into the level pass (after the world). True = it changed the pass's bind group 0 (the caller
	/// sets the level's back). Nothing when Off, in the arrival warp, on the Classic half of the split view or with nothing to show.
	pub(crate) fn draw(&mut self, pass: &mut wgpu::RenderPass<'_>, surf: &super::Surface, env: &GroundEnv<'_>) -> bool {
		let level = crate::snow_option::level();
		if level == 0 || env.warp || surf.is_empty() || surf.id != self.surface || !crate::splitview::fx(true) || super::super::pipe_guard::off(super::super::pipe_guard::Effect::Snow) {
			return false;
		}
		if super::log() >= 2 {
			static C: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
			if C.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 20 == 0 {
				eprintln!("snow: draw level {level} field {} tiles {} puffs {} verts {}", self.field.is_some(), self.tiles.len(), self.puffs.list.len(), self.gpu.as_ref().map_or(0, |r| r.verts));
			}
		}
		let Some(n) = self.field.as_ref().map(|f| f.n) else { return false };
		if self.tiles.is_empty() {
			return false;
		}
		let key = (env.format, env.depth_format, msaa());
		if self.gpu.as_ref().is_none_or(|r| r.key != key) {
			self.gpu = super::super::pipe_guard::guard(env.device, super::super::pipe_guard::Effect::Snow, || Res::new(env));
			self.fresh = true;
		}
		// [b90] the burst pipeline is built here too, so the first print compiles both shaders in one frame.
		if self.burst_gpu.as_ref().is_none_or(|r| r.key != key) {
			self.burst_gpu = super::super::pipe_guard::guard(env.device, super::super::pipe_guard::Effect::Snow, || super::burst_gpu::BurstGpu::new(env));
		}
		// [b97] the shown craters' rows (zero unless this frame cuts the terrain's holes): the terrain decal draws nothing over a hole.
		let crows = self.shown_rows();
		let Some(res) = self.gpu.as_mut() else { return false };
		res.texture(env.device, n, std::mem::take(&mut self.fresh));
		let field = self.field.as_mut().expect("checked");
		if let (Some(r), Some(tex)) = (field.take_dirty(), res.tex.as_ref()) {
			for g in field.regions(r) {
				let data = field.region_data(g);
				let origin = wgpu::Origin3d { x: g[0] as u32, y: g[1] as u32, z: 0 };
				let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(g[2] as u32 * 16), rows_per_image: Some(g[3] as u32) };
				env.queue.write_texture(wgpu::TexelCopyTextureInfo { texture: &tex.0, mip_level: 0, origin, aspect: wgpu::TextureAspect::All }, bytemuck::cast_slice(&data), layout, wgpu::Extent3d { width: g[2] as u32, height: g[3] as u32, depth_or_array_layers: 1 });
			}
		}
		if std::mem::take(&mut self.remesh) {
			let v = super::mesh(surf, self.tiles.keys());
			res.verts = v.len() as u32;
			if !v.is_empty() {
				let b = fit(env.device, &mut res.vbuf, (v.len() * 16) as u64, "snow & sand decal");
				env.queue.write_buffer(b, 0, bytemuck::cast_slice(&v));
			}
		}
		env.queue.write_buffer(&res.ubuf, 0, bytemuck::cast_slice(&rows(env, self.clock, n, level, &surf.colour)));
		// [b105 M, review A-m1] row 0 z = 2 B under Draw distance Low (layer.rs sets the same for its own block): `vs_decal_crater`'s LOD dz.
		let mut crows = crows;
		crows.0[0][2] = self.lod_s;
		env.queue.write_buffer(&res.ubuf, (ROWS * 16) as u64, bytemuck::bytes_of(&crows));
		let Some(bind) = res.tex.as_ref().map(|t| &t.1) else { return false };
		super::super::passtime::lap(pass, "level before snow"); // RAC_GPU_PASSES: the effect's own GPU time (the lap below)
		pass.set_bind_group(0, bind, &[]);
		if let (Some(vb), true) = (res.vbuf.as_ref(), res.verts > 0 && !self.tiles.is_empty()) {
			pass.set_pipeline(&res.decal);
			pass.set_vertex_buffer(0, vb.0.slice(..));
			pass.draw(0..res.verts, 0..1);
		}
		super::super::passtime::lap(pass, "snow & sand");
		true
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn parse() -> naga::Module {
		{
			let src = full_source(WGSL);
			naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("ground: {}", e.emit_to_string(&src)))
		}
	}

	/// The shader parses and validates (naga) with its four entry points; its uniform block is as large as the rust rows.
	#[test]
	fn ground_shader_validates() {
		let m = parse();
		let names: Vec<_> = m.entry_points.iter().map(|e| e.name.as_str()).collect();
		for want in ["vs_decal", "vs_decal_crater", "fs_decal_crater", "fs_decal", "vs_puff", "fs_puff"] {
			assert!(names.contains(&want), "missing entry {want}");
		}
		let mut v = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all());
		v.validate(&m).unwrap_or_else(|e| panic!("ground validates: {e:?}"));
		let gu = m.types.iter().find(|(_, t)| t.name.as_deref() == Some("GU")).expect("struct GU");
		match &gu.1.inner {
			naga::TypeInner::Struct { span, .. } => assert_eq!(*span as usize, U_ROWS * 16, "the rust block and the shader block differ"),
			other => panic!("GU is {other:?}"),
		}
	}

	/// DX12 parity: the shader also goes through naga's HLSL writer.
	#[cfg(windows)]
	#[test]
	fn ground_shader_writes_hlsl() {
		let m = parse();
		let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).expect("wgsl validate");
		let (options, pipeline) = (naga::back::hlsl::Options::default(), naga::back::hlsl::PipelineOptions::default());
		let mut out = String::new();
		naga::back::hlsl::Writer::new(&mut out, &options, &pipeline).write(&m, &info, None).expect("HLSL writes");
		assert!(out.contains("fs_decal") && out.contains("vs_puff"));
	}

	/// [b97] M1 (review 96): the crater decal's vertex layout is the shader's input and the mesh vertex's real byte offsets, not list order.
	#[test]
	fn the_crater_decal_reads_the_position_vec4_at_byte_zero_of_the_mesh_vertex() {
		assert_eq!(std::mem::size_of::<super::super::layer_mesh::Vert>(), 64, "the stride is the mesh vertex");
		let m = parse();
		let e = m.entry_points.iter().find(|e| e.name == "vs_decal_crater").expect("vs_decal_crater");
		let locs: Vec<u32> = e.function.arguments.iter().filter_map(|a| match a.binding { Some(naga::Binding::Location { location, .. }) => Some(location), _ => None }).collect();
		assert_eq!(locs, CRATER_ATTRS.iter().map(|a| a.shader_location).collect::<Vec<_>>(), "the shader's inputs are the layout's");
		assert_eq!((CRATER_ATTRS[0].shader_location, CRATER_ATTRS[0].offset, CRATER_ATTRS[0].format), (0, 0, wgpu::VertexFormat::Float32x4), "a = x, y, z moved, dz is vec4 number 0 of the vertex");
		assert_eq!(CRATER_ATTRS.iter().map(|a| (a.shader_location, a.offset)).collect::<Vec<_>>(), vec![(0, 0), (1, 16), (3, 48)], "a, b (LOD dz), d (forced far) at their real byte offsets");
		// the vertex's position really is element 0 of its first vec4 (crater_mesh.rs `vertex`: [[x, y, z, dz], slope, colour, uv])
		let v: super::super::layer_mesh::Vert = [[1.0, 2.0, 3.0, 4.0], [0.0; 4], [0.0; 4], [0.0; 4]];
		let b: &[u8] = bytemuck::cast_slice(&v);
		assert_eq!(f32::from_le_bytes([b[0], b[1], b[2], b[3]]), 1.0);
	}

	/// First float after `marker` in `src` (the shader's own literal, read from the text).
	fn float_after(src: &str, marker: &str) -> f32 {
		let at = src.find(marker).unwrap_or_else(|| panic!("missing: {marker}")) + marker.len();
		let t: String = src[at..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
		t.parse().unwrap_or_else(|_| panic!("no number after {marker}"))
	}

	/// [b97] M2 / [b98] n1 (review 96 / 97): the ground shader's rim alpha is layer.wgsl `fs_crater`'s: same rows, same count cap, same
	/// formula, the NUMBERS read from both sources (edge 1.08, threshold 0.004) and evaluated against `crater_mesh::rim_alpha`.
	#[test]
	fn the_ground_shader_computes_the_rim_alpha_as_the_crater_mesh_does() {
		let layer = include_str!("layer.wgsl");
		for need in ["let n = min(u32(g.crater[0].x), 32u);", "let a = g.crater[1u + 2u * k];", "/ max(a.w, 0.01)", "crater: array<vec4<f32>, 65>"] {
			assert!(layer.contains(need), "layer.wgsl lost: {need}");
			assert!(WGSL.contains(need), "ground.wgsl differs from layer.wgsl in: {need}");
		}
		for (name, src) in [("layer.wgsl", layer), ("ground.wgsl", WGSL)] {
			assert_eq!(src.matches("smoothstep(1.08, CRATER_RIM_OUT, s)").count(), 1, "{name}: one rim smoothstep");
			assert_eq!(src.matches("g.crater[1u + 2u * k]").count(), 1, "{name}: one crater loop");
		}
		assert_eq!(float_after(layer, "alpha <= "), 0.004, "layer.wgsl's discard threshold");
		assert_eq!(float_after(WGSL, "let a = crater_alpha(i.world, false);\n\tif (a <= "), 0.004, "the mesh decal's discard threshold");
		assert_eq!(float_after(WGSL, "if (keep <= "), 0.004, "the terrain decal's discard threshold");
		assert_eq!((crate::ground_crater::MAX_VISUAL, crate::ground_crater::GPU_ROWS), (32, 65));
		assert!(full_source("").contains("const CRATER_RIM_OUT"), "the shader gets the profile's constants");
		// the numbers: the shader's formula with its own edge (read from the text) equals the mesh's rim alpha
		let edge = float_after(&WGSL[WGSL.find("fn crater_alpha").expect("crater_alpha")..], "smoothstep(");
		let out = crate::ground_crater::RIM_OUT;
		let c = crate::ground_crater::Crater { at: [0.0, 0.0, 0.0], r: 1.7, d: 0.2 };
		for s in [0.0f32, 0.9, 1.08, 1.12, 1.19, 1.25, 1.3, 1.6] {
			let t = ((s - edge) / (out - edge)).clamp(0.0, 1.0);
			let shader = 1.0 - t * t * (3.0 - 2.0 * t);
			let mesh = super::super::crater_mesh::rim_alpha(&[c], s * c.r, 0.0);
			assert!((shader - mesh).abs() < 1e-5, "s {s}: shader {shader} mesh {mesh}");
		}
	}

	/// [b98] m1 (review 97): the terrain decal's window is the mesh's (crater_mesh.rs `clusters`): rise = (|gx| + |gy|) R RIM_OUT + 2 BAND +
	/// MAX_DEPTH, the shader's 0.3 literal is 2 BAND and the depth comes from row 0; the mesh's own decal is not windowed.
	#[test]
	fn the_terrain_decal_counts_a_crater_only_inside_its_height_window() {
		assert!((2.0 * crate::ground_crater::BAND - 0.3).abs() < 1e-7, "the shader's 0.3 is 2 BAND");
		assert!(WGSL.contains("let rise = (abs(b.z) + abs(b.w)) * a.w * CRATER_RIM_OUT + 0.3 + g.crater[0].y;"));
		assert!(WGSL.contains("let b = g.crater[2u + 2u * k];"), "row 2 + 2k = (D, hole r, gx, gy)");
		assert!(WGSL.contains("keep = 1.0 - crater_alpha(i.world, true);") && WGSL.contains("let a = crater_alpha(i.world, false);"));
		// the rows' layout the shader reads
		let c = crate::ground_crater::Crater { at: [1.0, 2.0, 0.0], r: 2.0, d: 0.3 };
		let h = crate::ground_crater::Hole { z: 5.0, r: 1.5, gx: 0.2, gy: -0.1 };
		let rows = super::super::crater_mesh::rows(&[(c, h)]);
		assert_eq!(rows.0[1], [1.0, 2.0, 5.0, 2.0]);
		assert_eq!(rows.0[2], [0.3, 1.5, 0.2, -0.1]);
		assert_eq!(rows.0[0][1], crate::ground_crater::MAX_DEPTH);
	}

	/// [b97] m1: the crater decal is wanted only while a print tile is near a shown crater.
	#[test]
	fn prints_reach_a_crater_only_through_a_tile_near_it() {
		use super::super::crater_mesh::CraterU;
		let mut rows = CraterU::ZERO;
		rows.0[0][0] = 1.0;
		rows.0[1] = [10.0, 10.0, 0.0, 1.0];
		let mut tiles: std::collections::HashMap<(i32, i32), f32> = Default::default();
		assert!(!prints_reach_craters(&tiles, &rows), "no print tile");
		tiles.insert(super::super::surface::tile(30.0, 30.0), 0.0);
		assert!(!prints_reach_craters(&tiles, &rows), "a print far from the crater");
		tiles.insert(super::super::surface::tile(10.5, 10.5), 0.0);
		assert!(prints_reach_craters(&tiles, &rows), "a print in its bowl");
		assert!(!prints_reach_craters(&tiles, &CraterU::ZERO), "no crater shown, nothing to draw");
	}

	/// [b98] n2 (review 97): the reach edge (R x RIM_OUT + 0.3) and a crater wider than a tile.
	#[test]
	fn the_reach_box_has_its_edge_and_spans_several_tiles() {
		use super::super::crater_mesh::CraterU;
		let one = |x: f32, y: f32, r: f32| {
			let mut rows = CraterU::ZERO;
			rows.0[0][0] = 1.0;
			rows.0[1] = [x, y, 0.0, r];
			rows
		};
		let at = |x: f32, y: f32| -> std::collections::HashMap<(i32, i32), f32> { [(super::super::surface::tile(x, y), 0.0)].into_iter().collect() };
		// R = 1: reach 1.3 + 0.3 = 1.6 -> the box x 8.4..11.6 = tiles 4..=5; the tile at x 12.5 is tile 6, the one at 11.5 is tile 5
		let r1 = one(10.0, 10.0, 1.0);
		assert!(!prints_reach_craters(&at(12.5, 10.0), &r1), "a print just outside the box");
		assert!(prints_reach_craters(&at(11.5, 10.0), &r1), "a print at the box edge");
		assert!(prints_reach_craters(&at(8.5, 10.0), &r1), "the other edge");
		assert!(!prints_reach_craters(&at(7.5, 10.0), &r1), "outside on the other side");
		// R = 5 (> TILE 2): reach 6.8 -> x -6.8..6.8 = tiles -4..=3: five tiles wide
		let r5 = one(0.0, 0.0, 5.0);
		assert!(prints_reach_craters(&at(6.5, 0.5), &r5), "a print five tiles from the centre, inside the box");
		assert!(prints_reach_craters(&at(-6.5, 0.5), &r5));
		assert!(!prints_reach_craters(&at(8.5, 0.5), &r5), "one tile past the box");
	}

	/// The shader's recovery is the CPU's (field.rs `recover`): same hold and gone times per kind.
	#[test]
	fn the_shader_recovery_matches_the_field() {
		assert!(WGSL.contains("select(1.5, 20.0, snow)") && WGSL.contains("select(12.0, 60.0, snow)"));
		use crate::ground_rows::GroundKind;
		assert_eq!(super::super::field::recover(GroundKind::Snow, 20.0), 1.0);
		assert_eq!(super::super::field::recover(GroundKind::Sand, 12.0), 0.0);
	}
}
