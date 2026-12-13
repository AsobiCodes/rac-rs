//! The level pass's render pass (moved out of `draw_passes`, a pure move: the attachments and clear values are unchanged).

use super::*;

impl Gpu {
	/// Begins the level pass: the MSAA colour target resolving into the post scene (or the frame), depth and stencil cleared.
	/// `flags` = (post_on, part_on, water_on, rs): whether the colour result is stored.
	pub(super) fn begin_level_pass<'e>(&self, enc: &'e mut wgpu::CommandEncoder, scene: &Scene, view: &wgpu::TextureView, flags: (bool, bool, bool, bool)) -> wgpu::RenderPass<'e> {
		let (post_on, part_on, water_on, rs) = flags;
		// [PC] b126 Q8d/Q8e: a frame whose snow layer draws splits the pass before the ground (`level_tail`): this head keeps its colour
		// and resolves nothing; the tail resolves.
		let head = self.partfx.pre.begin_frame(self.groundfx.borrow().layer_depth_due(&scene.ground, scene.warp_shown, !scene.bind_groups.is_empty()));
		enc.begin_render_pass(&wgpu::RenderPassDescriptor {
			label: Some("level"),
			// [PC] lane noaa: at 1 sample the resolve is a copy after the pass (scene_msaa.rs `att`, flushed in passes.rs / draw.rs).
			color_attachments: &[Some(crate::viewer::scene_msaa::att(&self.msaa, Some(self.post.scene().filter(|_| post_on).unwrap_or(&view)).filter(|_| !head), wgpu::Operations {
					load: wgpu::LoadOp::Clear(if crate::viewer::no_world::on() { wgpu::Color::BLACK } else { self.warp_fx.as_ref().filter(|_| scene.warp_shown).map_or(scene.clear, |w| w.clear) }), // [R&C2] no world: black (viewer/no_world.rs)
					store: if head || part_on || water_on || rs { wgpu::StoreOp::Store } else { wgpu::StoreOp::Discard },
				}))],
			depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
				view: &self.depth,
				depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
				// BRIDGE-64a: the shadow-volume counter starts at 128 every frame.
				stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(super::shadowvol::STENCIL_CLEAR), store: wgpu::StoreOp::Discard }),
			}),
			timestamp_writes: crate::viewer::passtime::rw("level"),
			occlusion_query_set: None,
			multiview_mask: None,
		})
	}

	/// [PC] b126 Q8d/Q8e: the level pass's tail on a frame whose snow layer draws (begun in `draw_passes` right before the ground):
	/// copies the depth as it stands (partfx/pre_depth.rs), then goes on with the same colour and depth (loaded) and resolves as the
	/// level pass would. Stored always: with Particles Original the particles follow in `pre_particles`, which loads it.
	pub(super) fn level_tail<'e>(&self, enc: &'e mut wgpu::CommandEncoder, view: &wgpu::TextureView, post_on: bool) -> wgpu::RenderPass<'e> {
		self.partfx.pre.copy(&self.device, enc, &self.depth);
		let ops = wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store };
		let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
			label: Some("level tail"),
			color_attachments: &[Some(crate::viewer::scene_msaa::att(&self.msaa, Some(self.post.scene().filter(|_| post_on).unwrap_or(view)), ops))],
			depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
				view: &self.depth,
				depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
				stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(super::shadowvol::STENCIL_CLEAR), store: wgpu::StoreOp::Discard }),
			}),
			timestamp_writes: crate::viewer::passtime::rw("level tail"),
			occlusion_query_set: None,
			multiview_mask: None,
		});
		pass.set_bind_group(0, &self.ubind, &[]);
		pass
	}

	/// [PC] b126 Q8d/Q8e: with Particles Original (the pool drawn in the level pass) on a frame whose depth copy was made: the pool
	/// (and what follows it in `draw_passes`) draws in this pass over the depth before the snow layer, colour loaded and resolved as
	/// the level pass would. `flags` = (post_on, water_on, rs).
	pub(super) fn pre_particles<'e>(&self, enc: &'e mut wgpu::CommandEncoder, view: &wgpu::TextureView, flags: (bool, bool, bool)) -> wgpu::RenderPass<'e> {
		let (post_on, water_on, rs) = flags;
		let pre = self.partfx.pre.view();
		let store = if water_on || rs { wgpu::StoreOp::Store } else { wgpu::StoreOp::Discard };
		let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
			label: Some("particles over the pre-layer depth"),
			color_attachments: &[Some(crate::viewer::scene_msaa::att(&self.msaa, Some(self.post.scene().filter(|_| post_on).unwrap_or(view)), wgpu::Operations { load: wgpu::LoadOp::Load, store }))],
			depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
				view: pre.as_ref().unwrap_or(&self.depth),
				depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
				stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(super::shadowvol::STENCIL_CLEAR), store: wgpu::StoreOp::Discard }),
			}),
			timestamp_writes: crate::viewer::passtime::rw("particles pre-layer"),
			occlusion_query_set: None,
			multiview_mask: None,
		});
		pass.set_bind_group(0, &self.ubind, &[]);
		pass
	}
}
