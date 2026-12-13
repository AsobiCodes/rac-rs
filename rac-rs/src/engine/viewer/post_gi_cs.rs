//! [PC] build 118 C7: the global illumination gather (`fs_gi`) with one geometry fetch per tap instead of two. Switch: env
//! `RAC_C7=0` = today's `fs_gi` (read once).
//!
//! `fs_gi`'s cost is its spiral taps: each reads the tap cell's normal (`ao_in`, the grid's Rgba8Unorm target), its linear
//! depth (`view_pos` -> `lin`, the half-size R32Float target, at `qs * s`) and, when the weight is above 0, its colour. The taps
//! of neighbouring cells point in unrelated directions (the spiral's rotation is a per-pixel hash) up to `p.gi2.z` cells away
//! (High at 1440 lines: 64 cells), so every fetch is its own cache line. A workgroup tile in shared memory cannot hold that
//! apron (64 cells round an 8 x 8 tile = 136 x 136 cells x 28 bytes = 518 KB against 16..48 KB of shared memory), so this is
//! a pixel pass, not a compute pass: `fs_gi_geo` packs each cell's depth and stored normal into one Rgba32Float texel (one
//! 16-byte fetch instead of two fetches in two textures), then `fs_gi_p` gathers from it.
//!
//! Exact: `fs_gi_geo` stores the f32 values `fs_gi` loads (the normal as loaded from its Rgba8Unorm target, the depth as loaded
//! from `lin` at the same clamped texel `view_pos` reads); an Rgba32Float target keeps every f32 bit. `fs_gi_p` is made from
//! `fs_gi`'s own text by fixed replacements (`gather_text`): only where each value comes from changes, every operation and its
//! order stay; `gi_pos` is `view_pos` with its depth load taken out. An empty cell (normal alpha < 0.5) stores depth -1: the
//! linear depth is never below 0 (`linear_depth`, sky = the far plane), and `fs_gi` skips such a cell before it reads its depth.

use super::*;

/// The packed grid geometry: x = linear depth (-1: empty cell), yzw = the stored normal.
const GEO_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;

/// The new path is on unless `RAC_C7=0` (read once).
pub(super) fn on() -> bool {
	static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
	*ON.get_or_init(|| std::env::var("RAC_C7").map_or(true, |v| v.trim() != "0"))
}

/// Each grid cell's depth and normal in one texel (inputs: the cells' normals in `ao_in`, `lin`).
const GEO_WGSL: &str = r#"
// [PC] build 118 C7: x = the linear depth fs_gi's view_pos(q * s) loads (-1: the cell is empty, its normal's alpha < 0.5),
// yzw = the cell's normal as fs_gi loads it.
@fragment fn fs_gi_geo(v: VO) -> @location(0) vec4<f32> {
	let q = vec2<i32>(v.pos.xy);
	let s = i32(p.gi2.w);
	let nr = textureLoad(ao_in, q, 0);
	if (nr.a < 0.5) { return vec4<f32>(-1.0, 0.0, 0.0, 0.0); }
	let hs = vec2<i32>(textureDimensions(lin));
	let h = clamp(q * s, vec2<i32>(0), hs - vec2<i32>(1));
	return vec4<f32>(textureLoad(lin, h, 0).r, nr.xyz);
}
"#;

/// `text` with `from` replaced by `to`, None unless `from` occurs exactly `count` times.
fn swap(text: &str, from: &str, to: &str, count: usize) -> Option<String> {
	(text.matches(from).count() == count).then(|| text.replace(from, to))
}

/// The body of function `head` (from its head to its closing brace at column 0) in `src`.
fn body<'a>(src: &'a str, head: &str) -> Option<&'a str> {
	let start = src.find(head)?;
	let len = src[start..].find("\n}\n")? + 3;
	Some(&src[start..start + len])
}

/// `gi_pos` (from `view_pos`) and `fs_gi_p` (from `fs_gi`) made from the post shader's text `src`; None when the text is not the
/// one these replacements were written for (then the caller keeps `fs_gi`).
pub(super) fn gather_text(src: &str) -> Option<String> {
	let vp = body(src, "fn view_pos(c: vec2<i32>) -> vec3<f32> {")?;
	let vp = swap(vp, "fn view_pos(c: vec2<i32>)", "fn gi_pos(c: vec2<i32>, z: f32)", 1)?;
	let vp = swap(&vp, "\tlet z = textureLoad(lin, q, 0).r;\n", "", 1)?;
	let gi = body(src, "@fragment fn fs_gi(v: VO)")?;
	let mut gi = swap(gi, "@fragment fn fs_gi(v: VO)", "@fragment fn fs_gi_p(v: VO)", 1)?;
	for (from, to) in [
		("if (nr.a < 0.5)", "if (nr.x < 0.0)"),
		("normalize(nr.xyz * 2.0 - 1.0)", "normalize(nr.yzw * 2.0 - 1.0)"),
		("view_pos(q * s)", "gi_pos(q * s, nr.x)"),
		("if (ns.a < 0.5)", "if (ns.x < 0.0)"),
		("view_pos(qs * s)", "gi_pos(qs * s, ns.x)"),
		("ns.xyz * 2.0 - 1.0", "ns.yzw * 2.0 - 1.0"),
	] {
		gi = swap(&gi, from, to, 1)?;
	}
	if gi.contains("view_pos") || gi.contains(".a <") || gi.contains(".xyz") || !components_covered(&gi) {
		return None;
	}
	Some(format!("\n// [PC] build 118 C7 (post_gi_cs.rs gather_text): made from view_pos.\n{vp}\n// [PC] build 118 C7: made from fs_gi.\n{gi}"))
}

/// Review b118 B m6: after the rewrite every read of `nr` / `ns` is `.x` (depth) or `.yzw` (normal), and `ao_in` is only asked for
/// its size and loaded twice (`nr`, `ns`); any other component or load would read the packed layout wrongly (false = refuse).
fn components_covered(gi: &str) -> bool {
	let is_id = |c: char| c.is_ascii_alphanumeric() || c == '_';
	for name in ["nr", "ns"] {
		let pat = format!("{name}.");
		for (i, _) in gi.match_indices(&pat) {
			if gi[..i].chars().next_back().is_some_and(is_id) {
				continue; // part of a longer identifier
			}
			let rest = &gi[i + pat.len()..];
			let comp: String = rest.chars().take_while(|&c| is_id(c)).collect();
			if comp != "x" && comp != "yzw" {
				return false;
			}
		}
	}
	let left = gi.replace("textureDimensions(ao_in)", "").replace("textureLoad(ao_in, q, 0)", "").replace("textureLoad(ao_in, qs, 0)", "");
	!left.contains("ao_in")
}

/// The post shader with the two passes appended (None: `gather_text` refused the text).
pub(super) fn shader_text() -> Option<String> {
	Some(format!("{POST_SHADER}{GEO_WGSL}{}", gather_text(POST_SHADER)?))
}

/// The two pipelines (made by `Post::new` with the post pipeline layout).
pub(super) struct Pipes {
	pub(super) geo: wgpu::RenderPipeline,
	pub(super) gather: wgpu::RenderPipeline,
}

impl Pipes {
	/// None with `RAC_C7=0` or when the shader text is not the expected one: `encode` then runs `fs_gi`.
	pub(super) fn new(device: &wgpu::Device, pl: &wgpu::PipelineLayout) -> Option<Pipes> {
		if !on() {
			return None;
		}
		let Some(text) = shader_text() else {
			eprintln!( "post gi: C7 gather text not recognised, keeping fs_gi");
			return None;
		};
		let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("post gi c7"), source: wgpu::ShaderSource::Wgsl(crate::devtune::wgsl("post_gi_cs", text.into())) });
		let make = |fs: &str, format: wgpu::TextureFormat| {
			device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
				label: Some(fs),
				layout: Some(pl),
				vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
				fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some(fs), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
				primitive: Default::default(),
				depth_stencil: None,
				multisample: Default::default(),
				multiview_mask: None,
				cache: None,
			})
		};
		Some(Pipes { geo: make("fs_gi_geo", GEO_FORMAT), gather: make("fs_gi_p", GI_FORMAT) })
	}
}

/// The packed geometry target of one grid and the two passes' bind groups.
pub(super) struct Geo {
	pub(super) view: wgpu::TextureView,
	pub(super) g_geo: wgpu::BindGroup,
	pub(super) g_gi: wgpu::BindGroup,
}

impl Post {
	/// The packed geometry for a `gw` x `gh` grid whose cells are `src` (colour, normal); None while the path is off.
	pub(super) fn gi_geo(&self, device: &wgpu::Device, t: &Targets, gw: u32, gh: u32, src: &[wgpu::TextureView; 2]) -> Option<Geo> {
		self.gi_cs.as_ref()?;
		let view = device
			.create_texture(&wgpu::TextureDescriptor {
				label: Some("post gi geo"),
				size: wgpu::Extent3d { width: gw.max(1), height: gh.max(1), depth_or_array_layers: 1 },
				mip_level_count: 1,
				sample_count: 1,
				dimension: wgpu::TextureDimension::D2,
				format: GEO_FORMAT,
				usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
				view_formats: &[],
			})
			.create_view(&Default::default());
		let lin = Some(&t.lin);
		let g_geo = self.bind(device, &self.ubuf, t, &t.scene, Views { lin, ao: Some(&src[1]), ..Default::default() });
		let g_gi = self.bind(device, &self.ubuf, t, &t.scene, Views { lin, ao: Some(&view), bloom: Some(&src[0]), ..Default::default() });
		Some(Geo { view, g_geo, g_gi })
	}
}

#[cfg(test)]
#[path = "post_gi_cs_tests.rs"]
mod tests;
