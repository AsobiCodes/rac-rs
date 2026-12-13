//! [PC] b137 R (ledger R75: "better rain and some splash animation"): the Enhanced rain. Game-neutral: the game's own rain is found in
//! the line segments a pack hands each field (detect.rs: R&C2's effect-program lines, rac2 host/ov_rain.rs; the effect pool's lines,
//! gpu/particle_fx.rs), so the new rain starts, stops, slants and takes its colour from the game's; while it draws, the game's
//! streaks are held back (no double rain). The draw (rain.wgsl): streaks in up to three depth layers, the far curtain (b137 R3),
//! splashes (rings on water, crowns on the ground), all hidden under the level's roof map (roof.rs), gust bands for all. Quality from the Particles row (1 Low, 2 Medium, 3 High;
//! Original = the game's rain); `RAC_RAIN=0` = off; knobs `rain_*` (devtune), log `RAC_RAIN_LOG=1`.

pub mod detect;
pub mod roof;

use super::firefx::FireEnv;
use super::*;
use detect::{Rain, Seg};
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

const WGSL: &str = include_str!("rain.wgsl");

/// A level's rain from the pack (`Looks::rain`), drawn when the frame's lines hold none of the game's streaks: amount 0..1, the
/// streaks' lean along the camera's right per metre of fall (the game's screen-space slant), colour and blend factor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RainLook {
	pub amount: f32,
	pub slant: f32,
	pub rgba: [f32; 4],
}

/// Feed sources: 0 the effect pool's lines, 1 the pack's own (layer lines).
pub const SRC_POOL: usize = 0;
pub const SRC_PACK: usize = 1;
/// A source that has not fed for this long (s) has no rain (the game stopped drawing: pause, load, menu).
const STALE_S: f32 = 0.4;

/// Per quality (Low, Medium, High): per layer (box side m, count, fall speed m/s), the splash count and their area's side (m), the
/// far curtain's rings (radius m; 0 = not drawn: rain.wgsl `vs_curtain`).
struct Quality {
	layers: [(f32, u32, f32); 3],
	splashes: u32,
	side: f32,
	rings: [f32; 2],
}

const QUALITY: [Quality; 3] = [
	Quality { layers: [(9.0, 600, 11.0), (24.0, 1800, 12.0), (0.0, 0, 0.0)], splashes: 800, side: 18.0, rings: [0.0, 0.0] },
	Quality { layers: [(9.0, 1000, 11.0), (24.0, 3000, 12.0), (0.0, 0, 0.0)], splashes: 1400, side: 22.0, rings: [0.0, 28.0] },
	Quality { layers: [(9.0, 1400, 11.0), (24.0, 4400, 12.0), (64.0, 7000, 13.0)], splashes: 2400, side: 28.0, rings: [18.0, 34.0] },
];

/// [b137 R3] Panels in one ring of the far curtain.
const PANELS: u32 = 24;

/// Streaks of the game that make full rain (fewer = lighter rain).
const N_FULL: f32 = 90.0;

#[repr(C)]
#[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
struct RU {
	eye: [f32; 4],
	fall: [f32; 4],
	col: [f32; 4],
	scr: [f32; 4],
	roof: [f32; 4],
	lay: [[f32; 4]; 3],
	knob: [f32; 4],
	gust: [f32; 4],
	sheet: [f32; 4],
	look: [f32; 4],
	wbox: [[f32; 4]; WATER_N],
	wz: [[f32; 4]; WATER_N / 4],
}

/// [b137 R2] Flat water planes the splashes may land on (rings): the frame's water draws (waterfx `WaterDraw::plane`), the first
/// this many distinct ones.
const WATER_N: usize = 8;

/// The frame's water planes for the splashes: XY boxes (x0, y0, x1, y1) and heights.
pub(in crate::viewer) struct Water {
	n: u32,
	boxes: [[f32; 4]; WATER_N],
	z: [[f32; 4]; WATER_N / 4],
}

/// The water planes ([height, x0, y0, x1, y1], mirror.rs `Plane`) of the frame: the `WATER_N` distinct ones nearest the eye (flat
/// distance to the box; [b138 RN] RV137 n3: was the first in record order).
pub(in crate::viewer) fn water_of(planes: impl Iterator<Item = [f32; 5]>, eye: [f32; 3]) -> Water {
	let mut w = Water { n: 0, boxes: [[0.0; 4]; WATER_N], z: [[0.0; 4]; WATER_N / 4] };
	let mut all: Vec<[f32; 5]> = Vec::new();
	for p in planes {
		if !all.contains(&p) {
			all.push(p);
		}
	}
	let far = |p: &[f32; 5]| {
		let (dx, dy) = ((p[1] - eye[0]).max(eye[0] - p[3]).max(0.0), (p[2] - eye[1]).max(eye[1] - p[4]).max(0.0));
		dx * dx + dy * dy
	};
	if all.len() > WATER_N {
		all.sort_by(|a, b| far(a).total_cmp(&far(b))); // (stable: ties keep their record order)
	}
	for p in all.into_iter().take(WATER_N) {
		let i = w.n as usize;
		w.boxes[i] = [p[1], p[2], p[3], p[4]];
		w.z[i / 4][i % 4] = p[0];
		w.n += 1;
	}
	w
}

/// What the packs fed and the smoothed rain the draw follows.
struct State {
	fed: [(Option<Rain>, Option<Instant>); 2],
	at: Option<Instant>,
	clock: f32,
	k: f32,
	/// [b138 RN] The level of the last `step`: a change snaps `k` and the clock to 0 (the last level's rain does not fall on the next).
	level: usize,
	dir: [f32; 3],
	rgba: [f32; 4],
	logged: Option<Instant>,
}

static STATE: Mutex<State> = Mutex::new(State { fed: [(None, None), (None, None)], at: None, clock: 0.0, k: 0.0, level: usize::MAX, dir: [0.0, 0.0, -1.0], rgba: [0.5, 0.55, 0.6, 0.5], logged: None });
/// [b138 RN] When the Enhanced rain last drew (ms since the first call + 1; 0 = not drawing). A draw that stops being called (title,
/// menu, load) lets `hides` lapse after `STALE_S`: the retail streaks come back by themselves.
static DRAWN_AT: AtomicU64 = AtomicU64::new(0);
static ROOF: Mutex<(u64, Option<(usize, roof::Roof)>)> = Mutex::new((0, None));
/// [b138 RN] The roof map's cache key: (level, fingerprint of the meshes it was built from).
static ROOF_KEY: Mutex<Option<(usize, u64)>> = Mutex::new(None);
/// [b138 RN] The level whose roof map was left out because Particles were not Enhanced at the scene build (usize::MAX = none).
static ROOF_SKIPPED: AtomicUsize = AtomicUsize::new(usize::MAX);
static RES: OnceLock<Option<Res>> = OnceLock::new();

fn option() -> bool {
	static ON: OnceLock<bool> = OnceLock::new();
	*ON.get_or_init(|| std::env::var("RAC_RAIN").map_or(true, |v| v.trim() != "0"))
}

pub fn log_on() -> bool {
	static ON: OnceLock<bool> = OnceLock::new();
	*ON.get_or_init(|| std::env::var_os("RAC_RAIN_LOG").is_some_and(|v| v != "0"))
}

/// The Enhanced rain drew in the last frame: the packs hold the game's rain streaks back.
pub fn hides() -> bool {
	// [b138 RN] Split view (F10): the retail streaks are shared by both halves (one list of lines), so they stay: the Classic half
	// keeps the retail rain, the Enhanced half draws its rain over them (retail's is nearly invisible).
	option() && !crate::splitview::active() && drawn_recently()
}

fn now_ms() -> u64 {
	static T0: OnceLock<Instant> = OnceLock::new();
	T0.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

fn drawn_recently() -> bool {
	let at = DRAWN_AT.load(Ordering::Relaxed);
	at != 0 && now_ms().saturating_sub(at) as f32 <= STALE_S * 1000.0
}

/// [b137 R2] The splash area's side (m, f32 bits) of the last frame the Enhanced rain drew; 0 = it did not draw.
static SPLASH_SIDE: AtomicU32 = AtomicU32::new(0);

/// [b137 R2] While the Enhanced splashes draw: the distances (m, horizontal, round the eye) over which they fade out (rain.wgsl
/// `vs_splash`), so a pack fades the game's own splashes IN over the same band (no double splashes, rings kept further out).
pub fn splash_fade() -> Option<(f32, f32)> {
	let side = f32::from_bits(SPLASH_SIDE.load(Ordering::Relaxed));
	(hides() && side > 0.0).then_some((side * SPLASH_IN, side * SPLASH_OUT))
}

/// The splash fade band as parts of the area's side (rain.wgsl `vs_splash` reads the same numbers from `RU.roof.w`).
const SPLASH_IN: f32 = 0.33;
const SPLASH_OUT: f32 = 0.5;

/// A field's rain from `src` (None: that source saw no rain this field).
pub fn feed(src: usize, rain: Option<Rain>) {
	let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
	if let Some(f) = s.fed.get_mut(src) {
		*f = (rain, Some(Instant::now()));
	}
}

/// A pack's field of world line segments: feeds its rain (`src`) and, while the Enhanced rain draws, says per segment whether it is a
/// drop to hold back (None: keep them all).
pub fn take(src: usize, segs: &[Seg], eye: [f32; 3]) -> Option<Vec<bool>> {
	if !option() {
		return None;
	}
	let rain = detect::detect(segs, eye);
	feed(src, rain);
	// (the pack's level rain, `Looks::rain`, is drawn too while a source feeds without rain: nothing to hold back then)
	if log_on() && !segs.is_empty() {
		let steep = segs.iter().filter(|s| detect::streak_dir(s).is_some()).count();
		let show: Vec<String> = segs.iter().take(4).map(|s| format!("{:.2?}->{:.2?} {:.2?}", s.a, s.b, s.rgba)).collect();
		eprintln!("rain: src {src} {} segments, {steep} steep, rain {} | {}", segs.len(), rain.is_some(), show.join(" | "));
	}
	rain.filter(|_| hides()).map(|r| detect::drops(segs, &r))
}

/// The effect pool's lines of a frame (gpu/particle_fx.rs): `take` for them.
pub fn pool_lines(lines: &[crate::prims::Line], eye: [f32; 3]) -> Option<Vec<bool>> {
	if !option() {
		return None;
	}
	if lines.len() < detect::MIN_N && STATE.lock().map_or(true, |s| s.fed[SRC_POOL].0.is_none()) {
		// [b137 R2] still a field of the running game: a pack's `Looks::rain` draws on it (R&C1 Batalia hands its frames here only)
		feed(SRC_POOL, None);
		return None;
	}
	let segs: Vec<Seg> = lines.iter().map(|l| Seg { a: l.a, b: l.b, rgba: [(l.col_a[0] + l.col_b[0]) * 0.5, (l.col_a[1] + l.col_b[1]) * 0.5, (l.col_a[2] + l.col_b[2]) * 0.5, (l.col_a[3] + l.col_b[3]) * 0.5] }).collect();
	take(SRC_POOL, &segs, eye)
}

/// [b137 R2] The level of the scene being built next (`scene_level`); usize::MAX = not said.
static SCENE_LEVEL: AtomicUsize = AtomicUsize::new(usize::MAX);

/// [b137 R2] A pack says which level its next scene build is for (before `build_scene`; R&C2 world_build.rs, R&C1 host/app.rs
/// `load_level_from`): the roof map (22..28 ms on Oozla) is made only when that level rains (`Looks::rain`); every other level, and a
/// build that did not say its level, pays nothing.
pub fn scene_level(level: usize) {
	SCENE_LEVEL.store(level, Ordering::Relaxed);
}

/// Whether a scene of `level` (None: not said) needs the roof map.
fn wants_roof(level: Option<usize>, rain: fn(usize) -> Option<RainLook>) -> bool {
	level.is_some_and(|l| rain(l).is_some())
}

/// The level's roof map from the scene's meshes (gpu/scene_build.rs): the world meshes but placed mobies, the near terrain, the ties.
/// Kept per level: a dry level's build (a prefetch while it rains here) leaves the map alone, the draw uses it only on its level.
pub(crate) fn roof_from_scene<'t>(meshes: &[Mesh], tfrags: &[terrain::TfragLods], ties: impl Iterator<Item = &'t Mesh>) {
	let level = Some(SCENE_LEVEL.load(Ordering::Relaxed)).filter(|&l| l != usize::MAX);
	if !option() || !wants_roof(level, crate::looks::get().rain) {
		return;
	}
	let Some(level) = level else { return };
	// [b138 RN] RV137 n5: the map is made only when the rain will draw (Particles Enhanced); with Particles Original the 22..28 ms of
	// every scene build are saved. (Switching Particles to Enhanced inside the level shows the rain without a roof until the next scene
	// build of the level: `draw` logs it.)
	if !crate::gfx::graphics().particles {
		ROOF_SKIPPED.store(level, Ordering::Relaxed);
		return;
	}
	ROOF_SKIPPED.store(usize::MAX, Ordering::Relaxed);
	let t0 = Instant::now();
	let moby = |m: &Mesh| m.lit.as_ref().is_some_and(|l| l.kind == crate::mesh::LitKind::Moby);
	let mut sets: Vec<(&[[f32; 3]], &[(u32, [u32; 3])])> = meshes.iter().filter(|m| !moby(m)).map(|m| (&m.positions[..], &m.faces[..])).collect();
	sets.extend(tfrags.iter().map(|t| (&t.near.positions[..], &t.near.faces[..])));
	sets.extend(ties.map(|m| (&m.positions[..], &m.faces[..])));
	if sets.is_empty() {
		return; // a scene without level meshes (a menu picture): the level's map stays
	}
	// [b138 RN] RV137 n5: one map per (level, meshes): R&C2 rebuilds the scene many times a level (arrival, props), the map is the same.
	let key = (level, roof::fingerprint(&sets));
	{
		let held = ROOF.lock().unwrap_or_else(|e| e.into_inner());
		if held.1.as_ref().is_some_and(|m| m.0 == level) && *ROOF_KEY.lock().unwrap_or_else(|e| e.into_inner()) == Some(key) {
			if log_on() {
				eprintln!("rain: roof map level {level} kept (same meshes), checked in {:.2} ms", t0.elapsed().as_secs_f64() * 1e3);
			}
			return;
		}
	}
	let r = roof::build(&sets);
	if log_on() {
		eprintln!("rain: roof map level {level} {:?} cell {:.2} m from {} meshes in {:.1} ms", r.as_ref().map(|r| (r.w, r.h)), r.as_ref().map_or(0.0, |r| r.cell), sets.len(), t0.elapsed().as_secs_f64() * 1e3);
	}
	let mut g = ROOF.lock().unwrap_or_else(|e| e.into_inner());
	*g = (g.0 + 1, r.map(|r| (level, r)));
	*ROOF_KEY.lock().unwrap_or_else(|e| e.into_inner()) = Some(key);
}

/// The rain of this frame after smoothing: (intensity 0..1, fall direction, colour, clock s); None = nothing to draw.
fn step(now: Instant, level: usize, look: Option<RainLook>, right: [f32; 3]) -> Option<(f32, [f32; 3], [f32; 4], f32)> {
	let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
	let dt = s.at.map_or(0.0, |a| now.duration_since(a).as_secs_f32()).min(0.1);
	s.at = Some(now);
	if s.level != level {
		// [b138 RN] RV137 m1: a new level starts without the last one's rain (it faded over 2-4 s with the no-roof map, indoors too).
		(s.level, s.k, s.clock) = (level, 0.0, 0.0);
	}
	let fresh: Vec<Rain> = s.fed.iter().filter(|f| f.1.is_some_and(|t| now.duration_since(t).as_secs_f32() < STALE_S)).filter_map(|f| f.0).collect();
	let running = s.fed.iter().any(|f| f.1.is_some_and(|t| now.duration_since(t).as_secs_f32() < STALE_S));
	let found = fresh.iter().max_by_key(|r| r.n).copied();
	let target = match (found, look) {
		(Some(r), _) => (r.n as f32 / crate::devtune::f32("rain_full", N_FULL)).clamp(0.3, 1.0),
		(None, Some(l)) if running => l.amount * crate::devtune::f32("rain_amount", 1.0),
		_ => 0.0,
	};
	let best = found.or_else(|| {
		look.map(|l| {
			let d = [right[0] * l.slant, right[1] * l.slant, -1.0];
			let n = (d[0] * d[0] + d[1] * d[1] + 1.0).sqrt();
			Rain { n: 0, dir: d.map(|x| x / n), len: 0.0, rgba: l.rgba, reach: 0.0 }
		})
	});
	let tau = if target > s.k { 0.5 } else { 0.9 };
	s.k += (target - s.k) * (1.0 - (-dt / tau).exp());
	if let Some(r) = best {
		let a = 1.0 - (-dt / 0.4).exp();
		let d: [f32; 3] = std::array::from_fn(|k| s.dir[k] + (r.dir[k] - s.dir[k]) * a);
		let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-4);
		s.dir = d.map(|x| x / l);
		s.rgba = std::array::from_fn(|k| s.rgba[k] + (r.rgba[k] - s.rgba[k]) * a);
	}
	if running {
		s.clock = (s.clock + dt) % 7200.0;
	}
	if s.k <= 0.01 {
		s.clock = 0.0; // [b138 RN] RV137 n8: the 7200 s wrap would jump the drop pattern; every dry spell restarts the clock unseen
	}
	if log_on() && s.logged.is_none_or(|t| now.duration_since(t).as_secs_f32() > 1.0) {
		s.logged = Some(now);
		eprintln!("rain: game streaks {:?} target {target:.2} k {:.2} dir {:.2?} rgba {:.2?} len {:.2?} reach {:.1?}", best.map(|r| r.n), s.k, s.dir, s.rgba, best.map(|r| r.len), best.map(|r| r.reach));
	}
	(s.k > 0.01).then_some((s.k, s.dir, s.rgba, s.clock))
}

struct Res {
	streak: wgpu::RenderPipeline,
	splash: wgpu::RenderPipeline,
	curtain: wgpu::RenderPipeline,
	/// [b139 RW] The same three with ONE colour target (no glow): the rain drawn after the post passes (`draw_late`), so the water's
	/// distortion no longer bends the streaks. Order: streak, splash, curtain.
	late: [wgpu::RenderPipeline; 3],
	/// [b139 RW] The wet ground (a full-screen triangle, one colour target; late pass only).
	wet: wgpu::RenderPipeline,
	ubuf: wgpu::Buffer,
	layout: wgpu::BindGroupLayout,
	bind: Mutex<(u64, Option<(wgpu::BindGroup, [f32; 4])>)>,
}

impl Res {
	fn new(env: &FireEnv<'_>) -> Res {
		let device = env.device;
		let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("rainfx"), source: wgpu::ShaderSource::Wgsl(crate::devtune::wgsl("rain", std::borrow::Cow::Borrowed(WGSL))) });
		let ubuf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("rainfx"), size: std::mem::size_of::<RU>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
		let entries = [
			wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
			wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
		];
		let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("rainfx"), entries: &entries });
		let l0 = env.pipeline.get_bind_group_layout(0);
		let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("rainfx"), bind_group_layouts: &[Some(&l0), Some(&layout), Some(env.partfx.soft_layout())], immediate_size: 0 });
		let pre = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add };
		let targets = [Some(wgpu::ColorTargetState { format: env.format, blend: Some(wgpu::BlendState { color: pre, alpha: pre }), write_mask: wgpu::ColorWrites::ALL }), Some(wgpu::ColorTargetState { format: partfx::GLOW_FORMAT, blend: None, write_mask: wgpu::ColorWrites::empty() })];
		let targets1 = [targets[0].clone()];
		let pipe1 = |vs: &str, fs: &str, targets: &[Option<wgpu::ColorTargetState>]| {
			device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
				label: Some("rainfx"),
				layout: Some(&pl),
				vertex: wgpu::VertexState { module: &module, entry_point: Some(vs), compilation_options: Default::default(), buffers: &[] },
				fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some(fs), compilation_options: Default::default(), targets }),
				primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
				depth_stencil: Some(wgpu::DepthStencilState { format: env.depth_format, depth_write_enabled: Some(false), depth_compare: Some(wgpu::CompareFunction::Less), stencil: Default::default(), bias: Default::default() }),
				multisample: wgpu::MultisampleState { count: msaa(), ..Default::default() },
				multiview_mask: None,
				cache: None,
			})
		};
		let pipe = |vs: &str, fs: &str| pipe1(vs, fs, &targets);
		let late = [pipe1("vs_streak", "fs_streak1", &targets1), pipe1("vs_splash", "fs_splash1", &targets1), pipe1("vs_curtain", "fs_curtain1", &targets1)];
		let wet = pipe1("vs_wet", "fs_wet", &targets1);
		Res { streak: pipe("vs_streak", "fs_streak"), splash: pipe("vs_splash", "fs_splash"), curtain: pipe("vs_curtain", "fs_curtain"), late, wet, ubuf, layout, bind: Mutex::new((u64::MAX, None)) }
	}

	/// The bind group over the current roof map (made again when the level's map changed) and its (origin x, origin y, cell, on).
	fn bind_for(&self, env: &FireEnv<'_>, level: usize) -> Option<(wgpu::BindGroup, [f32; 4])> {
		let roof = ROOF.lock().unwrap_or_else(|e| e.into_inner());
		let mut b = self.bind.lock().unwrap_or_else(|e| e.into_inner());
		// (the map only on its own level: key = generation, on)
		let map = roof.1.as_ref().filter(|m| m.0 == level).map(|m| &m.1);
		let key = roof.0 * 2 + map.is_some() as u64;
		if b.0 != key || b.1.is_none() {
			let (w, h, data, info) = match map {
				Some(r) => (r.w, r.h, bytemuck::cast_slice::<f32, u8>(&r.top).to_vec(), [r.origin[0], r.origin[1], r.cell, 1.0]),
				None => (1, 1, roof::NONE.to_le_bytes().to_vec(), [0.0, 0.0, 1.0, 0.0]),
			};
			let size = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
			let tex = env.device.create_texture(&wgpu::TextureDescriptor { label: Some("rain roof"), size, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::R32Float, usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[] });
			env.queue.write_texture(wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All }, &data, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) }, size);
			let view = tex.create_view(&Default::default());
			let bind = env.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("rainfx"), layout: &self.layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: self.ubuf.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) }] });
			*b = (key, Some((bind, info)));
		}
		b.1.clone()
	}
}

/// The uniform block of a frame: quality `q` (1..3), the smoothed rain, the eye; with the streak count, the splash count and the
/// curtain's instance range.
fn block(q: u8, (k, dir, rgba, clock): (f32, [f32; 3], [f32; 4], f32), cam: &Camera, roof: [f32; 4], water: &Water) -> (RU, u32, u32, std::ops::Range<u32>) {
	let qu = &QUALITY[(q.clamp(1, 3) - 1) as usize];
	let t = |n: &str, v: f32| crate::devtune::f32(n, v);
	let mut lay = [[0.0f32; 4]; 3];
	let mut first = 0u32;
	let nk = t("rain_count", 1.0).clamp(0.0, 4.0);
	for (i, &(b, n, sp)) in qu.layers.iter().enumerate() {
		let n = (n as f32 * nk) as u32;
		lay[i] = [b, first as f32, n as f32, sp * t("rain_speed", 1.0)];
		first += n;
	}
	let splashes = (qu.splashes as f32 * t("rain_splashes", 1.0).clamp(0.0, 4.0)) as u32;
	let rings = [qu.rings[0] * t("rain_r0", 1.0), qu.rings[1] * t("rain_r1", 1.0)];
	// (ring 0 = instances 0..PANELS, ring 1 = PANELS..2 PANELS; a ring of radius 0 is not drawn)
	let curtain = if rings[0] > 0.0 { 0 } else { PANELS }..if rings[1] > 0.0 { 2 * PANELS } else { PANELS };
	let gain = t("rain_gain", 1.0);
	let roof = if t("rain_roof", 1.0) > 0.5 { roof } else { [roof[0], roof[1], roof[2], 0.0] };
	let col = [rgba[0] * gain, rgba[1] * gain, rgba[2] * gain, (rgba[3] * t("rain_alpha", 1.35)).clamp(0.15, 1.0)];
	let ru = RU {
		eye: [cam.pos[0], cam.pos[1], cam.pos[2], clock],
		fall: [dir[0], dir[1], dir[2], k],
		col,
		scr: [water.n as f32, t("rain_sheet", 1.6), 1.0 / cam.tan_half.max(1e-3), roof[3]],
		roof: [roof[0], roof[1], roof[2], qu.side],
		lay,
		knob: [t("rain_streak", 1.0), t("rain_splash", 1.0), t("rain_width", 0.005), t("rain_blur", 0.05)],
		gust: [t("rain_gust", 0.55), t("rain_gust_f", 0.09), t("rain_gust_v", 5.0), t("rain_lean", 0.6)],
		sheet: [rings[0], rings[1], PANELS as f32, t("rain_curtain", 0.5)],
		look: [t("rain_crown", 0.18), t("rain_crown_px", 12.0), t("rain_hi", 0.1), t("rain_haze", 0.06)],
		wbox: water.boxes,
		wz: water.z,
	};
	(ru, first, splashes, curtain)
}

/// The rain in the particle pass (gpu/draw/passes.rs, after the weapon effects): `q` = the Particles quality, `can` as the kit's.
pub(in crate::viewer) fn draw(pass: &mut wgpu::RenderPass<'_>, env: &FireEnv<'_>, cam: &Camera, q: u8, can: bool, level: usize, water: Water, defer: bool) {
	if defer {
		// [b139 RW] post frames: the rain draws after the post passes (`draw_late`), over the finished picture
		let cam = Camera { pos: cam.pos, yaw: cam.yaw, pitch: cam.pitch, tan_half: cam.tan_half, up: cam.up };
		*PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(Pending { cam, q, can, level, water });
		return;
	}
	draw_now(pass, env, cam, q, can, level, &water, false);
}

/// [b139 RW] A frame's rain waiting for the late pass.
struct Pending {
	cam: Camera,
	q: u8,
	can: bool,
	level: usize,
	water: Water,
}

static PENDING: Mutex<Option<Pending>> = Mutex::new(None);

/// [b139 RW] Whether `draw_late` has a frame's rain to draw (the caller then opens its own one-target pass).
pub(in crate::viewer) fn late_wanted() -> bool {
	PENDING.lock().is_ok_and(|p| p.is_some())
}

/// [b139 RW] The rain of a post frame, in a pass of its own over the post-graded MSAA picture (one colour target, depth read-only,
/// group 0 bound by the caller): pass_post.rs, before the upscaler inputs and the HUD pass.
pub(in crate::viewer) fn draw_late(pass: &mut wgpu::RenderPass<'_>, env: &FireEnv<'_>) {
	let p = PENDING.lock().unwrap_or_else(|e| e.into_inner()).take();
	if let Some(p) = p {
		draw_now(pass, env, &p.cam, p.q, p.can, p.level, &p.water, true);
	}
}

#[allow(clippy::too_many_arguments)]
fn draw_now(pass: &mut wgpu::RenderPass<'_>, env: &FireEnv<'_>, cam: &Camera, q: u8, can: bool, level: usize, water: &Water, late: bool) {
	// (`can` holds Particles Enhanced; a level of 0 there = no level picked: High)
	let q = if q == 0 { 3 } else { q };
	if !crate::splitview::fx(true) {
		return; // [b138 RN] RV137 m2: the Classic half has no Enhanced rain and must not touch its state
	}
	let parts = (can, option(), crate::splitview::fx(true), !pipe_guard::off(pipe_guard::Effect::Rain));
	let can = parts.0 && parts.1 && parts.2 && parts.3;
	let now = Instant::now();
	let right = [cam.yaw.sin(), -cam.yaw.cos(), 0.0];
	let rain = step(now, level, (crate::looks::get().rain)(level), right);
	DRAWN_AT.store(if can && rain.is_some() { now_ms() } else { 0 }, Ordering::Relaxed);
	SPLASH_SIDE.store(if can && rain.is_some() { QUALITY[(q.clamp(1, 3) - 1) as usize].side.to_bits() } else { 0 }, Ordering::Relaxed);
	if log_on() && rain.is_some() {
		static LAST: Mutex<Option<Instant>> = Mutex::new(None);
		let mut l = LAST.lock().unwrap_or_else(|e| e.into_inner());
		if l.is_none_or(|t| now.duration_since(t).as_secs_f32() > 1.0) {
			*l = Some(now);
			let top = ROOF.lock().ok().and_then(|r| r.1.as_ref().filter(|m| m.0 == level).and_then(|m| m.1.at(cam.pos[0], cam.pos[1])));
			// (the parts of `can`: the particle pass's fire_want (Particles Enhanced + post glow), RAC_RAIN, split view, not refused)
			if ROOF_SKIPPED.load(Ordering::Relaxed) == level {
				eprintln!("rain: no roof map for level {level}: Particles were Original at its scene build");
			}
			eprintln!("rain draw: can {can} (want {} option {} split {} built {}) q {q} soft {} eye {:.1?} roof top at eye {top:?}", parts.0, parts.1, parts.2, parts.3, env.partfx.soft_bind().is_some(), cam.pos);
		}
	}
	let (true, Some(rain)) = (can, rain) else { return };
	let Some(soft) = env.partfx.soft_bind() else { return };
	// (own guard bit: a refused rain must not switch the weapon effects off, as round 1's Wfx bit did)
	let Some(res) = RES.get_or_init(|| pipe_guard::guard(env.device, pipe_guard::Effect::Rain, || Res::new(env))) else { return };
	let Some((bind, roof)) = res.bind_for(env, level) else { return };
	let (ru, streaks, splashes, curtain) = block(q, rain, cam, roof, water);
	let pipes = if late { [&res.late[2], &res.late[0], &res.late[1]] } else { [&res.curtain, &res.streak, &res.splash] }; // (curtain, streak, splash)
	crate::viewer::passtime::lap(pass, "rain before"); // (RAC_GPU_PASSES: the `rainfx` row is the rain alone)
	env.queue.write_buffer(&res.ubuf, 0, bytemuck::bytes_of(&ru));
	pass.set_bind_group(1, &bind, &[]);
	pass.set_bind_group(2, soft, &[]);
	if late && crate::devtune::f32("rain_wet", 1.0) > 0.5 {
		pass.set_pipeline(&res.wet);
		pass.draw(0..3, 0..1);
		crate::viewer::passtime::lap(pass, "rain wet");
	}
	if !curtain.is_empty() {
		pass.set_pipeline(pipes[0]);
		pass.draw(0..6, curtain);
	}
	pass.set_pipeline(pipes[1]);
	pass.draw(0..6, 0..streaks);
	pass.set_pipeline(pipes[2]);
	pass.draw(0..6, 0..splashes);
	crate::viewer::passtime::lap(pass, "rainfx");
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The shader parses, validates (naga) and writes HLSL (DX12 parity); the block is what rain.wgsl reads.
	#[test]
	fn rain_shader_validates() {
		let m = naga::front::wgsl::parse_str(WGSL).unwrap_or_else(|e| panic!("rain: {}", e.emit_to_string(WGSL)));
		let names: Vec<_> = m.entry_points.iter().map(|e| e.name.as_str()).collect();
		for n in ["vs_streak", "fs_streak", "vs_splash", "fs_splash", "vs_curtain", "fs_curtain"] {
			assert!(names.contains(&n), "{n}");
		}
		let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).unwrap_or_else(|e| panic!("rain validates: {e:?}"));
		assert_eq!(std::mem::size_of::<RU>(), 16 * 22);
		#[cfg(windows)]
		{
			let mut out = String::new();
			naga::back::hlsl::Writer::new(&mut out, &Default::default(), &Default::default()).write(&m, &info, None).expect("HLSL writes");
			assert!(out.contains("vs_streak") && out.contains("fs_splash"));
		}
		let _ = info;
	}

	/// [b137 R2] The roof map is made only for a level that rains; a build that did not say its level makes it only for a pack with
	/// rain somewhere (R&C1: none).
	#[test]
	fn roof_only_where_it_rains() {
		fn wet(l: usize) -> Option<RainLook> {
			(l == 1).then_some(RainLook { amount: 1.0, slant: 0.0, rgba: [0.5; 4] })
		}
		fn dry(_: usize) -> Option<RainLook> {
			None
		}
		assert!(wants_roof(Some(1), wet) && !wants_roof(Some(0), wet) && !wants_roof(Some(7), wet));
		assert!(!wants_roof(None, dry) && !wants_roof(Some(1), dry));
		assert!(!wants_roof(None, wet), "a build that did not say its level pays nothing");
		assert!(SPLASH_IN < SPLASH_OUT);
	}

	/// [b138 RN] RV137 m1 / n8: a level change starts without the last level's rain; a dry spell restarts the clock; the draw stops
	/// being `drawn_recently` when nobody calls it any more.
	#[test]
	fn a_level_change_resets_the_rain() {
		let look = RainLook { amount: 1.0, slant: 0.0, rgba: [0.5; 4] };
		let t0 = Instant::now();
		let feed_at = |at: Instant| STATE.lock().unwrap().fed[SRC_PACK] = (None, Some(at)); // (a running game: a source that feeds without rain)
		let mut last = None;
		for i in 0..40 {
			let at = t0 + std::time::Duration::from_millis(100 * i);
			feed_at(at);
			last = step(at, 7001, Some(look), [1.0, 0.0, 0.0]);
		}
		let (k, _, _, clock) = last.expect("it rains on the wet level");
		assert!(k > 0.5 && clock >= 0.0);
		// the next level is dry: no fading tail
		let at = t0 + std::time::Duration::from_millis(4100);
		feed_at(at);
		let next = step(at, 7002, None, [1.0, 0.0, 0.0]);
		assert!(next.is_none(), "no rain carried over to the next level");
		assert_eq!(STATE.lock().unwrap().clock, 0.0);
		DRAWN_AT.store(0, Ordering::Relaxed);
		assert!(!drawn_recently());
		DRAWN_AT.store(now_ms(), Ordering::Relaxed);
		assert!(drawn_recently());
		DRAWN_AT.store(0, Ordering::Relaxed);
	}

	/// [b138 RN] RV137 n3: with more planes than the shader holds, the nearest ones to the eye are kept.
	#[test]
	fn nearest_water_planes_are_kept() {
		let far: Vec<[f32; 5]> = (0..10).map(|i| [1.0, 100.0 + i as f32 * 20.0, 0.0, 110.0 + i as f32 * 20.0, 10.0]).collect();
		let near = [5.0, -3.0, -3.0, 3.0, 3.0];
		let w = water_of(far.iter().copied().chain(std::iter::once(near)), [0.0, 0.0, 2.0]);
		assert_eq!(w.n as usize, WATER_N);
		assert_eq!((w.boxes[0], w.z[0][0]), ([-3.0, -3.0, 3.0, 3.0], 5.0), "the plane under the eye comes first");
		assert_eq!(w.boxes[1], [100.0, 0.0, 110.0, 10.0], "then the nearest of the rest, in record order");
	}

	/// The layers of each quality follow each other in the instance list; High has three, Low and Medium two; the splash area grows.
	#[test]
	fn quality_layers_and_counts() {
		let cam = Camera { pos: [1.0, 2.0, 3.0], yaw: 0.0, pitch: 0.0, tan_half: 0.5, up: [0.0, 0.0, 1.0] };
		let r = (1.0, [0.0, 0.0, -1.0], [0.5; 4], 3.0);
		let (lo, nlo, slo, clo) = block(1, r, &cam, [0.0; 4], &water_of(std::iter::empty(), [0.0; 3]));
		let (_, _, _, cmid) = block(2, r, &cam, [0.0; 4], &water_of(std::iter::empty(), [0.0; 3]));
		let (hi, nhi, shi, chi) = block(3, r, &cam, [5.0, 6.0, 1.5, 1.0], &water_of([[2.0, 0.0, 0.0, 9.0, 9.0], [2.0, 0.0, 0.0, 9.0, 9.0], [3.0, 1.0, 1.0, 4.0, 4.0]].into_iter(), [1.0, 2.0, 3.0]));
		assert!(nlo < nhi && slo < shi);
		assert_eq!(lo.lay[2][2], 0.0);
		assert!(clo.is_empty() && cmid == (PANELS..2 * PANELS) && chi == (0..2 * PANELS), "curtain: Low none, Medium the far ring, High both");
		assert_eq!(hi.sheet[2], PANELS as f32);
		assert_eq!(hi.lay[1][1], hi.lay[0][2]);
		assert_eq!(hi.lay[2][1], hi.lay[0][2] + hi.lay[1][2]);
		assert_eq!(nhi as f32, hi.lay[2][1] + hi.lay[2][2]);
		assert_eq!(hi.scr[2], 2.0);
		assert_eq!(hi.roof, [5.0, 6.0, 1.5, QUALITY[2].side]);
		assert_eq!(hi.eye, [1.0, 2.0, 3.0, 3.0]);
		assert_eq!((lo.scr[0], hi.scr[0]), (0.0, 2.0), "a repeated plane counts once");
		assert_eq!((hi.wz[0][1], hi.wbox[1]), (3.0, [1.0, 1.0, 4.0, 4.0]));
	}
}
