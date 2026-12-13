//! [PC] perf (b118 C2): everything a sky model capture reads, so a due capture whose inputs are bit-identical to the last one's is
//! left out (the map already holds exactly what it would draw). Switch: RAC_C2=0 captures every `EVERY` frames as before.
//!
//! What the capture reads (skymodel.rs `cloud_sky` / `sky_faces` and `sky.rs` REDUCE) and how the key holds it:
//! - the reduce uniform `rv` (sun, disc, map size, pale): its f32 bits;
//! - the level (it picks `rv` and the mask): the index;
//! - the sky batch's vertex / index buffers: their wgpu identity (`ident`: a hash of the handle's backend id, no clone is kept) and,
//!   where the shells turn, the vertex bytes `SkyShells::verts` (`Gpu::set_sky_spin` is the only writer of the sky vertex buffer
//!   after the build and writes exactly those bytes; at the build they are the uploaded vertices);
//! - each shell draw's range, first instance and texture: the numbers plus the draw's bind group by identity (a scene texture is
//!   written once, when its texture is made; every later change of a slot's picture is a new bind group: texture packs
//!   `repl_upload.rs swap_repl`, `pack_feed.rs`, split view `split_orig.rs`);
//! - the clear colour of the capture faces: its f64 bits.
//! The level uniforms are not in the key: `vs_sky` / `fs_sky` read only `u.sky_view_proj`, which the capture sets per face.

/// The inputs of one capture.
#[derive(PartialEq, Eq)]
pub(super) struct SkyKey {
	level: usize,
	rv: [u32; 8],
	clear: [u64; 4],
	vbuf: u64,
	ibuf: u64,
	draws: Vec<(u32, u32, u32, u64)>,
	verts: Option<Vec<u8>>,
}

/// The identity of a wgpu handle as a 64-bit hash of its `Hash` (the backend's object id, which carries an epoch), so the key keeps
/// no texture, buffer or bind group alive (review b118 B m3). A level's old sky resources are freed with its scene.
fn ident<T: std::hash::Hash>(h: &T) -> u64 {
	use std::hash::Hasher;
	let mut s = std::collections::hash_map::DefaultHasher::new();
	h.hash(&mut s);
	s.finish()
}

/// The f32 bits of `rv` (bit-identical, so -0.0 != 0.0 and the same NaN equals itself).
pub(super) fn bits32(v: &[f32; 8]) -> [u32; 8] {
	v.map(f32::to_bits)
}

/// The f64 bits of a colour.
pub(super) fn bits64(c: wgpu::Color) -> [u64; 4] {
	[c.r, c.g, c.b, c.a].map(f64::to_bits)
}

impl SkyKey {
	/// The key of a capture of `scene`'s sky on `level` with reduce uniform `rv`; None without a sky batch.
	pub(super) fn of(level: usize, rv: &[f32; 8], scene: &crate::viewer::Scene) -> Option<SkyKey> {
		let sky = scene.sky.as_ref()?;
		let draws = sky.draws.iter().map(|d| (d.start, d.count, d.inst, ident(&scene.bind_groups[d.texture]))).collect();
		let verts = scene.sky_shells.as_ref().map(|s| bytemuck::cast_slice::<_, u8>(&s.verts).to_vec());
		Some(SkyKey { level, rv: bits32(rv), clear: bits64(scene.clear), vbuf: ident(&sky.vbuf), ibuf: ident(&sky.ibuf), draws, verts })
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The key compares bits, not values: a sign or NaN payload change counts as a change, the same bits never do.
	#[test]
	fn the_key_compares_bits() {
		let a = [0.0f32, 1.0, f32::NAN, 0.5, 48.0, 25.0, 24.0, 0.0];
		let mut b = a;
		assert_eq!(bits32(&a), bits32(&b));
		b[0] = -0.0;
		assert_ne!(bits32(&a), bits32(&b));
		let c = wgpu::Color { r: 0.05, g: 0.07, b: 0.15, a: 1.0 };
		assert_eq!(bits64(c), bits64(c));
		assert_ne!(bits64(c), bits64(wgpu::Color { r: -0.0, ..wgpu::Color::BLACK }));
		assert_ne!(bits64(wgpu::Color::BLACK), bits64(wgpu::Color { r: -0.0, ..wgpu::Color::BLACK }));
	}
}
