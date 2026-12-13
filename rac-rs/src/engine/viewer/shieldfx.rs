//! [PC] b137 S: the Enhanced energy shield (R66). A game pack hands the shields of the frame (`set`: centre, radius, how long it is up,
//! how far its drop is, its hits); the particle pass draws each as a sphere (shieldfx.wgsl, made in the vertex shader from the vertex
//! index): fresnel rim, a hexagonal cell grid lit by a slow travelling wave, flowing energy veins, a bright seam where it meets the
//! ground, a sweep band on its raise, cells that flare and dissolve on its drop, ripples + a flash + a crackle where it is hit, and its
//! own soft light (`kit_lights`). Game-neutral: the pack says where a shield is and when; nothing here names a game.
//! Drawn only where the weapon kit can draw (the particle pass with its glow target: Particles Enhanced + post); `will_draw` tells the
//! pack the last frame's answer, so it hides the game's own bubble only when this one is drawn.

use super::firefx::FireEnv;
use super::*;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

const WGSL: &str = include_str!("shieldfx.wgsl");
/// shieldfx.wgsl `SEG_U` x `SEG_V` quads, two triangles each.
const VERTS: u32 = 72 * 48 * 6;
/// Shields drawn at most (shieldfx.wgsl `SU.sh`).
pub const MAX: usize = 4;
/// Hits per shield (shieldfx.wgsl `Shield.hit`).
pub const HITS: usize = 4;

/// One shield of the frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shield {
	pub centre: [f32; 3],
	/// Sphere radius (m).
	pub r: f32,
	/// Seconds since it went up (the raise sweep runs over the first 0.55 s).
	pub up_s: f32,
	/// The drop: 0 = held, 0..1 = dissolving (the pack runs it after the game's bubble is gone).
	pub drop: f32,
	/// Its colour (linear 0..1) and strength.
	pub rgb: [f32; 3],
	pub gain: f32,
	/// Hits: unit direction from the centre and seconds since the hit.
	pub hits: [Option<([f32; 3], f32)>; HITS],
	/// Varies the pattern between shields.
	pub seed: f32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Gpu1 {
	c: [f32; 4],
	s: [f32; 4],
	tint: [f32; 4],
	hit: [[f32; 4]; HITS],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct SU {
	eye: [f32; 4],
	t: [f32; 4],
	sh: [Gpu1; MAX],
}

static FRAME: Mutex<Vec<Shield>> = Mutex::new(Vec::new());
/// What the last ENHANCED pass could draw (the Classic half of the F10 split view never touches it: it draws no dome).
static DRAWN: AtomicBool = AtomicBool::new(false);
/// [b138 SC] Index in `Gpu::water_quads` where the retail bubble's quads start (the pack puts them last while it hides them: only
/// the Enhanced half leaves them out, the Classic half draws the retail bubble); usize::MAX = none kept apart.
static BUBBLE_FROM: AtomicUsize = AtomicUsize::new(usize::MAX);
static RES: OnceLock<Option<Res>> = OnceLock::new();
static EPOCH: OnceLock<std::time::Instant> = OnceLock::new();

/// The dev switch: `RAC_SHIELDFX=0` = the game's own bubble stays (the pack asks `will_draw`).
fn option() -> bool {
	static ON: OnceLock<bool> = OnceLock::new();
	*ON.get_or_init(|| std::env::var("RAC_SHIELDFX").map_or(true, |v| v.trim() != "0"))
}

/// The pack's shields for the coming frames (replaces the last list; empty = none).
pub fn set(shields: &[Shield]) {
	let mut f = FRAME.lock().unwrap_or_else(|e| e.into_inner());
	f.clear();
	f.extend(shields.iter().take(MAX).copied());
}

/// Whether the last frame could draw the Enhanced shield (the pack hides the game's bubble only then).
pub fn will_draw() -> bool {
	option() && DRAWN.load(Ordering::Relaxed)
}

/// [b138 SC] The pack's retail bubble quads start at this index of `water_quads` (usize::MAX = none).
pub fn set_bubble_from(i: usize) {
	BUBBLE_FROM.store(i, Ordering::Relaxed);
}

/// [b138 SC] The pass being recorded leaves the retail bubble out: the Enhanced shield draws in it (never the Classic half).
/// Returns how many of the water quads to draw (`len` = all).
pub fn water_quads_drawn(len: usize) -> usize {
	if will_draw() && crate::splitview::fx(true) { len.min(BUBBLE_FROM.load(Ordering::Relaxed)) } else { len }
}

/// The shields' soft lights (the kit's light list: centre, colour, reach), brighter on a raise and a hit, fading on the drop.
/// Chained into the kit's lights in gpu/draw/passes.rs (`with_kit_lights`); no Vec per redraw.
pub(in crate::viewer) fn kit_lights() -> impl Iterator<Item = super::wfx::lamp::KitLight> {
	let out = match will_draw() {
		true if crate::splitview::fx(true) => lights_of(&FRAME.lock().unwrap_or_else(|e| e.into_inner()), light_knobs()),
		_ => [None; MAX], // [b138 SC] the Classic half of the split view has no dome, so no shield light either
	};
	out.into_iter().flatten()
}

/// [b139 LT] How many lights `kit_lights` yields now (the caller keeps that many of the kit's slots free: wfx `with_lights`).
pub(in crate::viewer) fn kit_light_count() -> usize {
	kit_lights().count()
}

fn lights_of(f: &[Shield], knobs: [f32; 4]) -> [Option<super::wfx::lamp::KitLight>; MAX] {
	let mut out = [None; MAX];
	for (k, s) in f.iter().take(MAX).enumerate() {
		out[k] = Some(light_of(s, knobs));
	}
	out
}

fn light_of(s: &Shield, knobs: [f32; 4]) -> super::wfx::lamp::KitLight {
	let k = light_gain(s, knobs);
	let rgb = [s.rgb[0] * k, s.rgb[1] * k, s.rgb[2] * k];
	super::wfx::lamp::KitLight { pos: s.centre, rgb, reach: s.r * 3.2, seg: s.centre }
}

/// The light's strengths (held, raise flash, per fresh hit, drop flare); dev knobs `shield_light`, `shield_light_raise`,
/// `shield_light_hit`, `shield_light_drop` (RAC_TUNE). [b137 S2] held 0.55 -> 0.4 (it tinted Ratchet cyan), hit 0.9 -> 1.1.
const LIGHT: [f32; 4] = [0.4, 1.0, 1.1, 1.0];

fn light_knobs() -> [f32; 4] {
	let k = |n: &str, v: f32| crate::devtune::f32(n, v);
	[k("shield_light", LIGHT[0]), k("shield_light_raise", LIGHT[1]), k("shield_light_hit", LIGHT[2]), k("shield_light_drop", LIGHT[3])]
}

/// The light's strength: steady while held, a flash on the raise, + each fresh hit, a short flare as the drop starts, then out over
/// the drop.
fn light_gain(s: &Shield, k: [f32; 4]) -> f32 {
	let raise = (-(s.up_s.max(0.0)) * 4.0).exp() * k[1];
	let hits: f32 = s.hits.iter().flatten().map(|h| (-h.1.max(0.0) * 7.0).exp() * k[2]).sum();
	let d = s.drop.clamp(0.0, 1.0);
	let flare = if d > 0.0 { (-d * 10.0).exp() * k[3] } else { 0.0 };
	(k[0] + raise + hits + flare) * (1.0 - d) * s.gain
}

fn pack(s: &Shield) -> Gpu1 {
	let mut hit = [[0.0, 0.0, 1.0, -1.0]; HITS];
	for (k, h) in s.hits.iter().enumerate() {
		if let Some((d, a)) = h {
			hit[k] = [d[0], d[1], d[2], a.max(0.0)];
		}
	}
	let alpha = 1.0 - s.drop.clamp(0.0, 1.0) * 0.35;
	Gpu1 { c: [s.centre[0], s.centre[1], s.centre[2], s.r], s: [s.up_s.max(0.0), s.drop.clamp(0.0, 1.0), alpha, s.seed], tint: [s.rgb[0], s.rgb[1], s.rgb[2], s.gain], hit }
}

struct Res {
	pipe: wgpu::RenderPipeline,
	ubuf: wgpu::Buffer,
	bind: wgpu::BindGroup,
}

impl Res {
	fn new(env: &FireEnv<'_>) -> Res {
		let device = env.device;
		let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("shieldfx"), source: wgpu::ShaderSource::Wgsl(crate::devtune::wgsl("shieldfx", std::borrow::Cow::Borrowed(WGSL))) });
		let ubuf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("shieldfx"), size: std::mem::size_of::<SU>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
		let entry = wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None };
		let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("shieldfx"), entries: &[entry] });
		let bind = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("shieldfx"), layout: &layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() }] });
		let l0 = env.pipeline.get_bind_group_layout(0);
		let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("shieldfx"), bind_group_layouts: &[Some(&l0), Some(&layout), Some(env.partfx.soft_layout())], immediate_size: 0 });
		let bf = |src_factor, dst_factor| wgpu::BlendComponent { src_factor, dst_factor, operation: wgpu::BlendOperation::Add };
		use wgpu::BlendFactor::{One, OneMinusSrcAlpha};
		let (pre, add) = (bf(One, OneMinusSrcAlpha), bf(One, One));
		let targets = [Some(wgpu::ColorTargetState { format: env.format, blend: Some(wgpu::BlendState { color: pre, alpha: pre }), write_mask: wgpu::ColorWrites::ALL }), Some(wgpu::ColorTargetState { format: partfx::GLOW_FORMAT, blend: Some(wgpu::BlendState { color: add, alpha: add }), write_mask: wgpu::ColorWrites::COLOR })];
		let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
			label: Some("shieldfx"),
			layout: Some(&pl),
			vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_shield"), compilation_options: Default::default(), buffers: &[] },
			fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs_shield"), compilation_options: Default::default(), targets: &targets }),
			primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
			depth_stencil: Some(wgpu::DepthStencilState { format: env.depth_format, depth_write_enabled: Some(false), depth_compare: Some(wgpu::CompareFunction::Less), stencil: Default::default(), bias: Default::default() }),
			multisample: wgpu::MultisampleState { count: msaa(), ..Default::default() },
			multiview_mask: None,
			cache: None,
		});
		Res { pipe, ubuf, bind }
	}
}

/// Inside the particle pass (group 0 bound by the caller), after the weapon kit: the frame's shields. `can` = the pass is the
/// particle pass with its glow target and the kit could draw (passes.rs `fire_want`).
pub(in crate::viewer) fn draw(pass: &mut wgpu::RenderPass<'_>, env: &FireEnv<'_>, cam: &Camera, can: bool) {
	if !crate::splitview::fx(true) {
		return; // [b138 SC] the Classic half shows the retail bubble: no dome, and it must not overwrite what the Enhanced half said
	}
	let can = can && option() && !pipe_guard::off(pipe_guard::Effect::Wfx);
	let shields: Vec<Shield> = FRAME.lock().unwrap_or_else(|e| e.into_inner()).clone();
	// [b138 SC] set only after the bind / pipeline checks (a refusal = the game's bubble stays); the pipeline is made on the first shield
	let ready = can && env.partfx.soft_bind().is_some() && RES.get().is_none_or(|r| r.is_some());
	DRAWN.store(ready, Ordering::Relaxed);
	if !ready || shields.is_empty() {
		return;
	}
	let Some(soft) = env.partfx.soft_bind() else { return };
	let Some(res) = RES.get_or_init(|| pipe_guard::guard(env.device, pipe_guard::Effect::Wfx, || Res::new(env))) else {
		DRAWN.store(false, Ordering::Relaxed);
		return;
	}; // made inside the build guard (a refusal = no Enhanced shield; the kit's switch)
	let mut su = SU { eye: [cam.pos[0], cam.pos[1], cam.pos[2], 0.0], t: [EPOCH.get_or_init(std::time::Instant::now).elapsed().as_secs_f64() as f32, 0.0, 0.0, 0.0], sh: [Gpu1 { c: [0.0; 4], s: [0.0; 4], tint: [0.0; 4], hit: [[0.0; 4]; HITS] }; MAX] };
	for (k, s) in shields.iter().enumerate().take(MAX) {
		su.sh[k] = pack(s);
	}
	env.queue.write_buffer(&res.ubuf, 0, bytemuck::bytes_of(&su));
	pass.set_pipeline(&res.pipe);
	pass.set_bind_group(1, &res.bind, &[]);
	pass.set_bind_group(2, soft, &[]);
	pass.draw(0..VERTS, 0..shields.len().min(MAX) as u32);
	crate::viewer::passtime::lap(pass, "shieldfx");
}

#[cfg(test)]
mod tests {
	use super::*;

	fn shield() -> Shield {
		Shield { centre: [1.0, 2.0, 3.0], r: 0.85, up_s: 2.0, drop: 0.0, rgb: [0.4, 0.7, 1.0], gain: 1.0, hits: [None; HITS], seed: 0.0 }
	}

	/// The shader parses, validates (naga) and writes HLSL (DX12 parity); the uniform block matches shieldfx.wgsl.
	#[test]
	fn shield_shader_validates() {
		let m = naga::front::wgsl::parse_str(WGSL).unwrap_or_else(|e| panic!("shieldfx: {}", e.emit_to_string(WGSL)));
		let names: Vec<_> = m.entry_points.iter().map(|e| e.name.as_str()).collect();
		assert!(names.contains(&"vs_shield") && names.contains(&"fs_shield"));
		let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).unwrap_or_else(|e| panic!("shieldfx validates: {e:?}"));
		assert_eq!(std::mem::size_of::<Gpu1>(), 112);
		assert_eq!(std::mem::size_of::<SU>(), 32 + 112 * MAX);
		#[cfg(windows)]
		{
			let mut out = String::new();
			naga::back::hlsl::Writer::new(&mut out, &Default::default(), &Default::default()).write(&m, &info, None).expect("HLSL writes");
			assert!(out.contains("vs_shield") && out.contains("fs_shield"));
		}
		let _ = info;
	}

	/// The light: held steady, brighter on a raise and a fresh hit, gone at the end of the drop.
	#[test]
	fn the_shield_light_follows_raise_hits_and_drop() {
		let g = |s: &Shield| light_gain(s, LIGHT);
		let held = g(&shield());
		assert!((held - LIGHT[0]).abs() < 0.01, "held {held}");
		assert!(g(&Shield { up_s: 0.0, ..shield() }) > held + 0.9, "raise flash");
		let mut hit = shield();
		hit.hits[0] = Some(([1.0, 0.0, 0.0], 0.0));
		assert!(g(&hit) > held + 1.0, "fresh hit");
		assert_eq!(g(&Shield { drop: 1.0, ..shield() }), 0.0, "dropped");
		assert!(g(&Shield { drop: 0.05, ..shield() }) > held * 1.8, "the drop starts with a flare");
		let ls = lights_of(&[shield(); 6], LIGHT);
		assert_eq!(ls.iter().flatten().count(), MAX, "one light per shield, at most MAX");
		assert_eq!(lights_of(&[], LIGHT).iter().flatten().count(), 0);
		let l = light_of(&shield(), LIGHT);
		assert_eq!(l.pos, [1.0, 2.0, 3.0]);
		assert!((l.reach - 0.85 * 3.2).abs() < 1e-5);
	}

	/// The pack: no hit = age -1 (the shader skips it), the drop dims the master alpha, at most MAX shields are kept.
	#[test]
	fn shields_pack_into_the_uniform_block() {
		let mut s = shield();
		s.hits[1] = Some(([0.0, 1.0, 0.0], 0.25));
		let g = pack(&s);
		assert_eq!(g.hit[0][3], -1.0);
		assert_eq!(g.hit[1], [0.0, 1.0, 0.0, 0.25]);
		assert_eq!(g.c, [1.0, 2.0, 3.0, 0.85]);
		assert!(pack(&Shield { drop: 1.0, ..shield() }).s[2] < 0.7);
		set(&[shield(); 6]);
		assert_eq!(FRAME.lock().unwrap().len(), MAX);
		set(&[]);
		assert!(FRAME.lock().unwrap().is_empty());
	}
}
