//! [PC] Volumetric fog: the depth of the blended texels that write no Z. Retail fades the bottoms of cliffs, pillars, mesas and
//! buildings by texture alpha: terrain texels below alpha 0x60, tie texels below 0x40 and the shrub fades blend over what lies
//! behind without a Z write (gpu/setup.rs `tfrag_pipeline_lt`, `tie_pipelines`, `shrub_pipelines`). The fog found no depth there,
//! took those pixels for void and painted the far haze and the fog floor over the faded skirt, so the bottoms ended in a hard
//! stair-stepped cut (user 2026-10-25, Veldin / Eudora / Kerwan). With Lighting Enhanced those fragments also store their distance
//! and alpha in a per-pixel buffer (group 0 binding 3, the nearest one wins); `fs_apply` (volfog.rs) fogs such a pixel at that
//! distance, weighted by the alpha, as retail's GS fog fades the texel itself. The level pass's colour and depth stay untouched;
//! Classic writes nothing (`u.sun_texel.w` = 0), the mirrors and previews bind a buffer of size 0 (`off_buffer`).
//! Split view: the Classic pass gets the Classic lighting uniforms (`u.sun_texel.w` = 0), so it writes nothing, and the fog
//! apply that reads the buffer only runs for the Enhanced pass.

use crate::viewer::presenter::GatedQueue;

/// Group 0 binding 3 of the level shader: the per-pixel buffer, read-write from the fragment stage.
pub(in crate::viewer) const LAYOUT_ENTRY: wgpu::BindGroupLayoutEntry = wgpu::BindGroupLayoutEntry {
	binding: 3,
	visibility: wgpu::ShaderStages::FRAGMENT,
	ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None },
	count: None,
};

/// Header words: width, height (0 = no buffer), two spare; the pixels follow, one u32 each: (2^24 - 1 - distance * 256) << 8 |
/// alpha * 255, so the largest value is the nearest texel and 0 is none.
const HEADER: u64 = 16;

/// The level shader's side (appended by `level_source`): `soft_mark` is called by the no-Z fragment entry points.
const WORLD: &str = r#"
@group(0) @binding(3) var<storage, read_write> fog_soft: array<atomic<u32>>;
// [PC] Volumetric fog (volfog/soft.rs): this blended no-Z texel's distance and alpha for the fog, the nearest one per pixel.
fn soft_mark(i: VOut, a: f32) {
	if (u.sun_texel.w <= 0.0) { return; }
	let w = atomicLoad(&fog_soft[0]);
	let p = vec2<u32>(i.pos.xy);
	if (p.x >= w || p.y >= atomicLoad(&fog_soft[1])) { return; }
	let q = u32(clamp(distance(i.w, u.eye.xyz) * 256.0, 0.0, 16777215.0));
	atomicMax(&fog_soft[4u + p.y * w + p.x], ((16777215u - q) << 8u) | u32(clamp(a * 255.0 + 0.5, 1.0, 255.0)));
}
"#;

/// The volfog shader's side (bindings 11 and 12 of its group): the nearest no-Z texel at a pixel, the level's MSAA depth.
pub(super) const READ: &str = r#"
@group(0) @binding(11) var<storage, read> soft_px: array<u32>;
@group(0) @binding(12) var depth_ms: texture_depth_multisampled_2d;
// The nearest blended no-Z texel at full-size pixel `pos` (soft.rs): (distance from the eye, alpha); alpha 0 = none.
fn soft_surface(pos: vec2<f32>) -> vec2<f32> {
	let w = soft_px[0];
	let p = vec2<u32>(pos);
	if (p.x >= w || p.y >= soft_px[1]) { return vec2<f32>(0.0); }
	let s = soft_px[4u + p.y * w + p.x];
	if (s == 0u) { return vec2<f32>(0.0); }
	return vec2<f32>(f32(16777215u - (s >> 8u)) / 256.0, f32(s & 255u) / 255.0);
}
"#;

/// The no-Z fragment entry points that store their texel (`soft_mark`).
const STORERS: [&str; 4] = ["fs_tfrag_lt96", "fs_tie_lt64", "fs_shrub_lt12", "fs_shrub_lt96"];

/// The device feature `level_source` uses where the adapter has it (Vulkan; DirectX 12 has none in wgpu).
pub(in crate::viewer) fn features(adapter: &wgpu::Adapter) -> wgpu::Features {
	wgpu::Features::SHADER_EARLY_DEPTH_TEST & adapter.features()
}

/// The level shader with the fog's no-Z texel store (gpu/setup.rs builds the plain and the bindless module from it). `early`
/// (the device has SHADER_EARLY_DEPTH_TEST; RAC_TUNE fog_early=0 turns it off for A/B): the storing entry points force the depth
/// test before the fragment shader. A storage write otherwise moves it after the shader, so every hidden blended texel (the second
/// terrain pass, shrubs, Lush vegetation) ran the whole shader: Eudora at 2000x1088 fell from ~170 to ~110 fps with any Fog level
/// (user 2026-10-25). These pipelines write no depth, so testing first only skips texels the test drops anyway; the one change is that a
/// hidden texel no longer leaves its mark (772 of 2.2M pixels at that view, single pixels along far plant edges).
pub(in crate::viewer) fn level_source(src: &str, early: bool) -> String {
	let mut s = format!("{src}{WORLD}{}{}", crate::viewer::gpu::moby_add::WGSL, crate::viewer::gpu::moby_fire::wgsl());
	if early && crate::devtune::f32("fog_early", 1.0) >= 0.5 {
		for fs in STORERS {
			s = s.replace(&format!("@fragment fn {fs}("), &format!("@fragment @early_depth_test(force) fn {fs}("));
		}
	}
	s
}

/// Whether `device` can force the early depth test (`level_source`).
pub(in crate::viewer) fn early(device: &wgpu::Device) -> bool {
	device.features().contains(wgpu::Features::SHADER_EARLY_DEPTH_TEST)
}

/// The buffer the mirrors, the previews and the bed bind (sunshadow.rs `entries`): width 0, nothing is written.
pub(in crate::viewer) fn off_buffer(device: &wgpu::Device) -> wgpu::Buffer {
	device.create_buffer(&wgpu::BufferDescriptor { label: Some("volfog soft off"), size: HEADER, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false })
}

/// Whether the buffer for a picture of `size` can be bound as a storage buffer on a device whose binding limit is `limit` bytes
/// (a 5120x2880 window at Render scale 200 % is 8192x4608: 151 MB, over the 128 MiB default). When it cannot, there is no soft
/// buffer, so neither a soft mark nor the volumetric fog (`Plan` is not made): the picture keeps retail's own fog.
pub(in crate::viewer) fn fits(size: (u32, u32), limit: u64) -> bool {
	HEADER + size.0.max(1) as u64 * size.1.max(1) as u64 * 4 <= limit
}

/// The largest soft buffer the device can make and bind: its storage binding limit, and also its `max_buffer_size` (the setup raises
/// the first up to 512 MiB but leaves the second at the 256 MiB default, so an 8192x8192 picture, 268,435,472 bytes, would fail
/// `create_buffer` validation).
pub(in crate::viewer) fn buffer_limit(l: &wgpu::Limits) -> u64 {
	(l.max_storage_buffer_binding_size as u64).min(l.max_buffer_size)
}

/// The level pass's buffer at the picture size, with the group-0 layout to rebind it.
pub(in crate::viewer) struct Soft {
	layout: wgpu::BindGroupLayout,
	/// The buffer, its picture size and whether its header holds that size (false = header zeroed: `soft_mark` writes nothing).
	buf: Option<(wgpu::Buffer, (u32, u32), bool)>,
}

impl Soft {
	pub(in crate::viewer) fn new(layout: &wgpu::BindGroupLayout) -> Soft {
		Soft { layout: layout.clone(), buf: None }
	}

	pub(in crate::viewer) fn layout(&self) -> &wgpu::BindGroupLayout {
		&self.layout
	}

	/// This frame's buffer (None before the first Enhanced frame).
	pub(in crate::viewer) fn buffer(&self) -> Option<&wgpu::Buffer> {
		self.buf.as_ref().map(|b| &b.0)
	}

	/// Every Enhanced frame before the level pass: the buffer for the picture size, emptied. True = the buffer changed (the caller
	/// rebinds group 0: with `buffer()` through sunshadow.rs `entries_soft`, or the off buffer when that is None). A picture too large
	/// for the device's storage binding limit gets no buffer (`fits`). `fog` = the volumetric fog runs this frame (its `Plan`; the
	/// only reader of the buffer): when it does not (Fog Off, no volume, under water, warp, ship fights) the buffer is not emptied and
	/// its header is zeroed once on the on -> off edge, so every no-Z fragment's `soft_mark` returns before its atomic (RV2c-F1);
	/// the header gets the size back on the off -> on edge.
	pub(in crate::viewer) fn prepare(&mut self, device: &wgpu::Device, queue: &GatedQueue, enc: &mut wgpu::CommandEncoder, size: (u32, u32), fog: bool) -> bool {
		let size = (size.0.max(1), size.1.max(1));
		if !fits(size, buffer_limit(&device.limits())) {
			return self.buf.take().is_some();
		}
		if let Some((b, s, live)) = &mut self.buf {
			match header_step(*live, fog, *s == size) {
				Header::Keep => return false,
				Header::Zero => {
					// [b105 M, review A-n1] a queue write, not a clear in `enc`: if this frame's encoder is never submitted the header is
					// still zeroed at the next submit, so `live = false` and the header cannot disagree.
					queue.write_buffer(b, 0, bytemuck::cast_slice(&[0u32; (HEADER / 4) as usize]));
					*live = false;
					return false;
				}
				Header::Clear => {
					enc.clear_buffer(b, HEADER, None);
					return false;
				}
				Header::Restore => {
					queue.write_buffer(b, 0, bytemuck::cast_slice(&[size.0, size.1, 0u32, 0u32]));
					*live = true;
					enc.clear_buffer(b, HEADER, None);
					return false;
				}
				Header::Remake => {}
			}
		} else if !fog {
			return false; // no buffer yet and nothing reads one: the off buffer stays bound
		}
		let b = device.create_buffer(&wgpu::BufferDescriptor { label: Some("volfog soft"), size: HEADER + size.0 as u64 * size.1 as u64 * 4, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: true });
		if let Ok(mut head) = b.slice(..HEADER).get_mapped_range_mut() {
			head.copy_from_slice(bytemuck::cast_slice(&[size.0, size.1, 0, 0]));
		}
		b.unmap();
		self.buf = Some((b, size, true));
		true
	}
}

/// What `prepare` does with a kept buffer this frame.
#[derive(Debug, PartialEq)]
enum Header {
	/// Fog off and the header already zeroed: nothing.
	Keep,
	/// Fog off, header live: zero it (the on -> off edge).
	Zero,
	/// Fog on, header live, same size: empty the pixels.
	Clear,
	/// Fog on, header zeroed, same size: the size back into the header, pixels emptied.
	Restore,
	/// Fog on at another picture size: a new buffer.
	Remake,
}

fn header_step(live: bool, fog: bool, same_size: bool) -> Header {
	match (fog, live, same_size) {
		(false, false, _) => Header::Keep,
		(false, true, _) => Header::Zero,
		(true, _, false) => Header::Remake,
		(true, true, true) => Header::Clear,
		(true, false, true) => Header::Restore,
	}
}

#[cfg(test)]
mod tests {
	/// The buffer is made only when it can be bound: the 128 MiB default limit holds 4K at 200 % but not 5K at 200 %.
	#[test]
	fn header_follows_the_fog_edges() {
		use super::{header_step, Header};
		assert_eq!(header_step(true, true, true), Header::Clear, "fog on every frame: emptied as before");
		assert_eq!(header_step(true, false, true), Header::Zero, "on -> off: header zeroed once");
		assert_eq!(header_step(false, false, true), Header::Keep, "off: no clear, no write");
		assert_eq!(header_step(false, false, false), Header::Keep, "off at another size: the old buffer stays, zeroed");
		assert_eq!(header_step(false, true, true), Header::Restore, "off -> on: size back, emptied");
		assert_eq!(header_step(true, true, false), Header::Remake);
		assert_eq!(header_step(false, true, false), Header::Remake);
	}

	#[test]
	fn fits_the_binding_limit() {
		let limit = 128 << 20;
		assert!(super::fits((1280, 800), limit));
		assert!(super::fits((7680, 4320), limit), "8K at 100 %: 132.7 MB is over, 128 MiB = 134.2 MB holds it");
		assert!(!super::fits((8192, 4608), limit), "5K at 200 %: 151 MB");
		assert!(super::fits((8192, 4608), 1 << 30), "a larger adapter limit keeps it");
		assert!(super::fits((0, 0), limit), "a zero size counts as 1x1");
		// The 8192x8192 picture needs 268,435,472 bytes: over a 256 MiB `max_buffer_size` even when the binding limit is 512 MiB.
		let l = wgpu::Limits { max_storage_buffer_binding_size: 512 << 20, max_buffer_size: 256 << 20, ..Default::default() };
		assert_eq!(super::buffer_limit(&l), 256 << 20);
		assert!(!super::fits((8192, 8192), super::buffer_limit(&l)) && super::fits((8192, 4608), super::buffer_limit(&l)));
		let exact = 16 + 1000 * 1000 * 4;
		assert!(super::fits((1000, 1000), exact) && !super::fits((1000, 1000), exact - 1));
	}

	/// The level shader with the store parses and validates, plain and bindless, and every no-Z entry point stores its texel.
	#[test]
	fn level_source_validates() {
		let src = super::level_source(crate::viewer::SHADER, false);
		let early = super::level_source(crate::viewer::SHADER, true);
		for s in [src.clone(), crate::viewer::bindless::shader_source(&src), early.clone(), crate::viewer::bindless::shader_source(&early)] {
			let m = naga::front::wgsl::parse_str(&s).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&s)));
			naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).expect("level wgsl validate");
		}
		for fs in super::STORERS {
			let body = &src[src.find(&format!("fn {fs}(")).expect(fs)..];
			assert!(body[..body.find("\n}").unwrap()].contains("soft_mark(i, r.a);"), "{fs} stores its texel");
			assert!(early.contains(&format!("@fragment @early_depth_test(force) fn {fs}(")), "{fs} tests depth first");
		}
		// Every entry point that stores is in STORERS (a new one would run its whole shader for hidden texels again).
		assert_eq!(src.matches("soft_mark(i, ").count(), super::STORERS.len());
	}
}
