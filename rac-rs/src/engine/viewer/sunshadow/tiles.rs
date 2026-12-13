//! [PC] build 118 C3 (GPUCOST.md 3.2): the sun cascades' dilated min / max depth tiles. After the cascades are drawn
//! (sunshadow.rs `encode_lists`) two compute passes turn each drawn layer of the map into a `TILE` x `TILE` grid of (min, max)
//! depth: `cs_raw` per tile over its own texels, `cs_grow` over the 3 x 3 neighbouring tiles. A receiver (sunrecv.wgsl `sun_occ`)
//! loads the tile of its map point and answers without the PCF taps where the answer is already known:
//! - every texel any tap can touch passes the compare (receiver depth <= min): the PCF is exactly 0 (lit), and
//! - every such texel fails (receiver depth > max): the PCF is exactly 1 (blocked),
//! so only penumbra pixels run the 16 taps (+ `sun_thin`'s 5 on R&C2).
//!
//! Why it is exact: the compare sampler is LessEqual (pass = ref <= texel), Linear, ClampToEdge, level 0 of a Depth32Float map
//! (sunshadow.rs `new`). A tap at map texel coordinate c + d (|d| <= 1.5 texels at High, less at Medium / Low) filters the 2 x 2
//! texels from floor(c + d - 0.5); all taps of `sun_pcf` and `sun_thin`'s centre tap lie in [floor(c) - 2, floor(c) + 2] (one more
//! texel each side is the margin for the hardware's sub-texel rounding: `REACH` = 3). floor(c) lies in tile t = floor(c) / TILE,
//! so the footprint lies in [TILE t - REACH, TILE t + TILE - 1 + REACH], inside tiles t - 1 .. t + 1 (REACH <= TILE). If every
//! texel there passes, each tap returns the sum of its bilinear weights = 1 and the PCF 1 - n^2 / n^2 = 0; if every texel fails,
//! each tap returns 0 and the PCF 1 - 0 = 1: the same values the taps give. Texels outside the map clamp to edge texels of
//! the same tiles; Low / Medium read the corner of the map (sun_q.y) and its cleared rest, both in the tiles. The ref is
//! never above 1 (q.z < 1, the bias >= 0); a ref below 0 passes every texel whether the hardware clamps it or not (texels >= 0),
//! and the lit test takes max(ref, 0) so it holds under both rules.
//!
//! Switch: RAC_C3=0 = today's path (no tile passes, a 1 x 1 tile texture bound, the receivers never load it: the flag in
//! `u.sun_q.z`'s fraction, `write_flag`). Pass timing label: "sun tiles".

use std::sync::atomic::{AtomicU8, Ordering};

/// Map texels a tile side.
pub(in crate::viewer) const TILE: u32 = 4;
/// Texels around floor(c) any receiver tap can touch (2 + 1 rounding margin); `cs_grow`'s 3 x 3 tiles cover it while REACH <= TILE.
pub(in crate::viewer) const REACH: u32 = 3;
/// Group 0 binding of the tiles in the level shaders (after omni_mom.rs's 10; sunrecv.wgsl `sun_tile`).
pub(in crate::viewer) const BINDING: u32 = 11;
const WG: u32 = 8;

pub(in crate::viewer) const LAYOUT_ENTRY: wgpu::BindGroupLayoutEntry = wgpu::BindGroupLayoutEntry {
	binding: BINDING,
	visibility: wgpu::ShaderStages::FRAGMENT,
	ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false },
	count: None,
};

/// FXC-safe: no local arrays, textureLoad only, textureDimensions outside loops.
pub(in crate::viewer) const WGSL: &str = r#"
@group(0) @binding(0) var tl_map: texture_depth_2d_array;
@group(0) @binding(1) var tl_raw_out: texture_storage_2d_array<rg32float, write>;
@group(0) @binding(2) var tl_raw: texture_2d_array<f32>;
@group(0) @binding(3) var tl_out: texture_storage_2d_array<rg32float, write>;

// (min, max) depth over the TILE x TILE texels of tile g.xy of layer g.z (texels past the map clamp to its edge, as the sampler).
@compute @workgroup_size(8, 8, 1) fn cs_raw(@builtin(global_invocation_id) g: vec3<u32>) {
	let n = textureDimensions(tl_raw_out);
	if (g.x >= n.x || g.y >= n.y) { return; }
	let last = textureDimensions(tl_map) - vec2<u32>(1u);
	let o = g.xy * TL_TILE;
	var lo = textureLoad(tl_map, min(o, last), i32(g.z), 0);
	var hi = lo;
	for (var j = 0u; j < TL_TILE; j++) {
		for (var i = 0u; i < TL_TILE; i++) {
			let d = textureLoad(tl_map, min(o + vec2<u32>(i, j), last), i32(g.z), 0);
			lo = min(lo, d);
			hi = max(hi, d);
		}
	}
	textureStore(tl_raw_out, g.xy, i32(g.z), vec4<f32>(lo, hi, 0.0, 0.0));
}

// (min, max) over the 3 x 3 tiles around g.xy (clamped to the grid): every texel a receiver tap of a point in tile g.xy can touch.
@compute @workgroup_size(8, 8, 1) fn cs_grow(@builtin(global_invocation_id) g: vec3<u32>) {
	let n = textureDimensions(tl_out);
	if (g.x >= n.x || g.y >= n.y) { return; }
	let last = vec2<i32>(textureDimensions(tl_raw)) - vec2<i32>(1);
	let c = vec2<i32>(g.xy);
	var m = textureLoad(tl_raw, c, i32(g.z), 0).xy;
	for (var j = -1; j <= 1; j++) {
		for (var i = -1; i <= 1; i++) {
			let r = textureLoad(tl_raw, clamp(c + vec2<i32>(i, j), vec2<i32>(0), last), i32(g.z), 0).xy;
			m = vec2<f32>(min(m.x, r.x), max(m.y, r.y));
		}
	}
	textureStore(tl_out, g.xy, i32(g.z), vec4<f32>(m, 0.0, 0.0));
}
"#;

/// The compute module's text (`TL_TILE` = `TILE`).
pub(in crate::viewer) fn wgsl() -> String {
	format!("const TL_TILE: u32 = {TILE}u;\n{WGSL}")
}

/// 0 = no tile set made yet, 1 = ready, 2 = refused (switch off or a pipeline failed): sticky, so one failed Gpu never lets the
/// receivers read tiles nobody builds.
static STATE: AtomicU8 = AtomicU8::new(0);

/// RAC_C3: "0" = off (today's path); anything else / unset = on.
pub(in crate::viewer) fn enabled() -> bool {
	static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
	*ON.get_or_init(|| parse(std::env::var("RAC_C3").ok().as_deref()))
}

pub(in crate::viewer) fn parse(v: Option<&str>) -> bool {
	v.map_or(true, |s| s.trim() != "0")
}

/// The receivers may read the tiles (every frame that writes the shadow uniforms also builds them: prepare.rs).
pub(in crate::viewer) fn ready() -> bool {
	STATE.load(Ordering::Relaxed) == 1
}

/// `u.sun_q.z` = cascades read, + 0.5 when the receivers take the tile test (every reader truncates it: `i32(u.sun_q.z)`).
pub(in crate::viewer) fn write_flag(cascades: usize, tiles: bool) -> f32 {
	cascades as f32 + if tiles { 0.5 } else { 0.0 }
}

struct Passes {
	raw: wgpu::ComputePipeline,
	grow: wgpu::ComputePipeline,
	binds: [wgpu::BindGroup; 2],
}

pub(in crate::viewer) struct SunTiles {
	_raw: wgpu::Texture,
	_tex: wgpu::Texture,
	/// The dilated tiles, every layer (group 0 binding `BINDING`).
	pub(in crate::viewer) view: wgpu::TextureView,
	/// Tiles a side.
	side: u32,
	passes: Option<Passes>,
}

impl SunTiles {
	/// The tile textures of the map `map` (`res` texels a side, `layers` cascades) and their passes. Off (RAC_C3=0, a map that is
	/// not the full `RES` one, a pipeline error): a 1 x 1 stand-in, no passes, `ready` false.
	pub(in crate::viewer) fn new(device: &wgpu::Device, map: &wgpu::TextureView, res: u32, layers: u32) -> SunTiles {
		let on = enabled() && res == super::RES;
		let side = if on { res / TILE } else { 1 };
		let make = |label: &str| {
			device.create_texture(&wgpu::TextureDescriptor {
				label: Some(label),
				size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: layers },
				mip_level_count: 1,
				sample_count: 1,
				dimension: wgpu::TextureDimension::D2,
				format: wgpu::TextureFormat::Rg32Float,
				usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
				view_formats: &[],
			})
		};
		let (raw, tex) = (make("sun tiles raw"), make("sun tiles"));
		let arr = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
		let (raw_v, view) = (arr(&raw), arr(&tex));
		let passes = on.then(|| Self::passes(device, map, &raw_v, &view)).flatten();
		if passes.is_some() {
			let _ = STATE.compare_exchange(0, 1, Ordering::Relaxed, Ordering::Relaxed);
		} else {
			STATE.store(2, Ordering::Relaxed);
		}
		SunTiles { _raw: raw, _tex: tex, view, side, passes }
	}

	fn passes(device: &wgpu::Device, map: &wgpu::TextureView, raw: &wgpu::TextureView, out: &wgpu::TextureView) -> Option<Passes> {
		let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
		let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("sun tiles"), source: wgpu::ShaderSource::Wgsl(crate::devtune::wgsl("sun tiles", wgsl().into())) });
		let pipe = |entry: &str| device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("sun tiles"), layout: None, module: &module, entry_point: Some(entry), compilation_options: Default::default(), cache: None });
		let (rawp, grow) = (pipe("cs_raw"), pipe("cs_grow"));
		let tv = wgpu::BindingResource::TextureView;
		let b0 = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("sun tiles raw"), layout: &rawp.get_bind_group_layout(0), entries: &[wgpu::BindGroupEntry { binding: 0, resource: tv(map) }, wgpu::BindGroupEntry { binding: 1, resource: tv(raw) }] });
		let b1 = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("sun tiles grow"), layout: &grow.get_bind_group_layout(0), entries: &[wgpu::BindGroupEntry { binding: 2, resource: tv(raw) }, wgpu::BindGroupEntry { binding: 3, resource: tv(out) }] });
		match pollster::block_on(scope.pop()) {
			None => Some(Passes { raw: rawp, grow, binds: [b0, b1] }),
			Some(e) => {
				eprintln!("sun tiles: off ({e})");
				None
			}
		}
	}

	/// The tiles of the `cascades` layers just drawn, `res` = the drawn corner (sunshadow.rs `Quality::res`). Must follow every
	/// write of the cascade layers (sunshadow.rs `encode_lists`).
	pub(in crate::viewer) fn encode(&self, enc: &mut wgpu::CommandEncoder, res: u32, cascades: u32) {
		let Some(p) = &self.passes else { return };
		let (raw_n, grow_n) = extents(res, self.side);
		let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("sun tiles"), timestamp_writes: crate::viewer::passtime::cw("sun tiles") });
		pass.set_pipeline(&p.raw);
		pass.set_bind_group(0, &p.binds[0], &[]);
		pass.dispatch_workgroups(raw_n.div_ceil(WG), raw_n.div_ceil(WG), cascades);
		pass.set_pipeline(&p.grow);
		pass.set_bind_group(0, &p.binds[1], &[]);
		pass.dispatch_workgroups(grow_n.div_ceil(WG), grow_n.div_ceil(WG), cascades);
	}
}

/// Tiles to build per side for a drawn corner of `res` texels: a receiver reads map points below 0.99 res (`sun_occ`: e < 0.98),
/// so tiles up to res / TILE - 1, whose grow reads raw tiles up to res / TILE; one more of each for safety, never past `side`.
pub(in crate::viewer) fn extents(res: u32, side: u32) -> (u32, u32) {
	((res.div_ceil(TILE) + 2).min(side), (res.div_ceil(TILE) + 1).min(side))
}

#[cfg(test)]
#[path = "tiles_tests.rs"]
mod tests;
