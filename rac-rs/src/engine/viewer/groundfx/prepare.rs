//! [PC] Snow & sand, build 88: the frame's field work before the level pass (draw/passes.rs): the tile pool's fresh layers, decay and
//! stamps and the clear map (tiles_gpu.rs), from what deform.rs gathered per field, then ([b90] K2) the crater mesh's frame work and
//! its rows into the level uniform (the terrain's crater holes, viewer.rs `crater_hole`).
use super::super::*;
use super::tiles_gpu::{TilesGpu, Work, CLEAR_M, CLEAR_TAPER};
use super::GroundFx;

impl GroundFx {
	/// The clear map's origin (world xy): the hero - half the map, snapped to its texels.
	pub(super) fn clear_origin(&self) -> [f32; 2] {
		let h = self.hero.unwrap_or([0.0; 3]);
		let k = CLEAR_M / super::tiles_gpu::CLEAR_SIDE as f32;
		[((h[0] - CLEAR_M * 0.5) / k).floor() * k, ((h[1] - CLEAR_M * 0.5) / k).floor() * k]
	}

	fn prepare(&mut self, device: &wgpu::Device, queue: &GatedQueue, enc: &mut wgpu::CommandEncoder, surf: &super::Surface) {
		let level = crate::snow_option::level();
		if level == 0 || surf.is_empty() || surf.id != self.surface || super::super::pipe_guard::off(super::super::pipe_guard::Effect::Snow) {
			return;
		}
		let layer_on = self.has_snow && crate::ground_tune::get().snow_depth_m() > 0.0;
		if !layer_on && self.crater_list().is_empty() {
			return;
		}
		let pool = self.pool.get_or_insert_with(|| super::tiles::Pool::new(level));
		if self.tiles_gpu.as_ref().is_none_or(|t| t.side != pool.side || t.slots != pool.slots) {
			self.tiles_gpu = super::super::pipe_guard::guard(device, super::super::pipe_guard::Effect::Snow, || TilesGpu::new(device, pool.side, pool.slots));
			// Review 88 A2-M1: process-wide, so a generation after a reset (which zeroes `tiles_gen`) is never one an old bind group holds.
			static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
			self.tiles_gen = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
			let all: Vec<usize> = pool.resident().map(|r| r.0).collect();
			pool.fresh.extend(all);
		}
		let Some(tg) = self.tiles_gpu.as_mut() else { return };
		let o = {
			let h = self.hero.unwrap_or([0.0; 3]);
			let k = CLEAR_M / super::tiles_gpu::CLEAR_SIDE as f32;
			[((h[0] - CLEAR_M * 0.5) / k).floor() * k, ((h[1] - CLEAR_M * 0.5) / k).floor() * k]
		};
		let clears = self.facts.clear.iter().map(|c| [c.at[0] - o[0], c.at[1] - o[1], c.r, CLEAR_TAPER]).filter(|c| c[0] > -2.0 && c[1] > -2.0 && c[0] < CLEAR_M + 2.0 && c[1] < CLEAR_M + 2.0).collect();
		let mut fresh = std::mem::take(&mut pool.fresh);
		fresh.sort_unstable();
		fresh.dedup();
		let mut w = Work { fresh, decay: self.decay_due.take(), resident: pool.resident().map(|r| r.0).collect(), stamps: std::mem::take(&mut self.placed), clears };
		pool.changed = false;
		tg.encode(device, queue, enc, &mut w);
	}
}

impl Gpu {
	/// [PC] Snow & sand (build 88): the field work of this frame, encoded before the level pass (draw/passes.rs).
	pub(in crate::viewer) fn ground_prepare(&self, enc: &mut wgpu::CommandEncoder, scene: &Scene) {
		let mut fx = self.groundfx.borrow_mut();
		// [b104 KN2] The terrain leaves its near LOD by view depth only under Draw distance Low (gpu/culling.rs `tfrag_verdict`: Medium /
		// High draw the near mesh unmorphed, a forced-far fragment its far mesh): 2 B then, else 0 (the hole band and the bowl's follow).
		let lod_b = if self.far_draw().is_none() { scene.tfrag_b } else { 0.0 };
		fx.lod_s = if lod_b.is_finite() && lod_b > 0.0 { 2.0 * lod_b } else { 0.0 };
		fx.prepare(&self.device, &self.queue, enc, &scene.ground);
		// The terrain's crater holes (viewer.rs `crater_hole`): [b90] K2 / K3 (review 89 A-m1, A-m2) the crater mesh's frame work runs
		// HERE, before the level pass (layer.rs `crater_step`: tick, copy, swap, rows), and its rows are written only when this frame's
		// `draw_layer` draws exactly that mesh (hole and bowl in the same frame; a crater the mesh does not show cuts nothing). Every
		// frame, since the frame's whole-uniform write (draw/prepare.rs) puts zero rows back.
		let formats = (self.config.format, self.depth_format);
		if let Some(rows) = fx.crater_step(&self.device, &self.queue, formats, &self.tex_layout, &scene.ground, scene.warp_shown, !scene.bind_groups.is_empty()) {
			self.queue.write_buffer(&self.ubuf, std::mem::offset_of!(Uniforms, crater) as u64, bytemuck::bytes_of(&super::crater_mesh::with_lod(rows, lod_b)));
		}
	}
}
