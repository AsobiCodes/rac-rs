//! [PC] b128 X (review RV127_A m1): where the level pass draws the Snow & sand ground (prints, snow layer, crater mesh) and the
//! blended moby texels (`pass_world_blend`) relative to each other and to the oceans, R&C1's water quads, the Z-writing pools
//! (the pools are drawn inside `pass_world`, BEFORE the blend step and so before `ground_first`: [b129 R m3]), `pass_art` and the level tail's depth copy (partfx/pre_depth.rs).
//!
//! - `Normal` (no layer, no shown crater mesh): the order of every build before 127, byte for byte: blends in `pass_world`, the ground
//!   after the art.
//! - `GroundFirst` (a shown sand crater mesh, no snow layer: no depth copy this frame): the ground right after the opaque world, then
//!   the blends, then the oceans / quads / art as always after the blends (the Z-writing pools were drawn before the blends already). The crater mesh writes depth like the world, so the
//!   water drawn after it now tests against it (water in front of a crater shows over it, water behind it stays hidden).
//! - `Replay` (the snow layer draws, so the tail copies the depth before it): the blends in `pass_world` as `Normal` (so the copy holds
//!   their Z writes and the oceans / quads / art come after them), the ground after the copy, then the blends replayed over the
//!   layer's own samples (groundfx/layer/replay.rs).
//!
//! Build 127 (GX) drew the blends after the ground on both kinds of frame, so after the oceans, quads, art and the copy too (the pools were already before the blends).

use super::blend::WorldBlend;
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::viewer) enum GroundOrder {
	Normal,
	GroundFirst,
	Replay,
}

impl GroundOrder {
	/// `late` = groundfx `blend_after_ground` (a layer or a shown crater mesh draws), `copy` = the level tail copies the depth before
	/// the layer (`partfx.pre.wanted()`, the layer half of `late`).
	pub(in crate::viewer) fn of(late: bool, copy: bool) -> GroundOrder {
		match (late, copy) {
			(_, true) => GroundOrder::Replay,
			(true, false) => GroundOrder::GroundFirst,
			(false, false) => GroundOrder::Normal,
		}
	}

	/// `pass_world` leaves the blends to the caller (only `GroundFirst`: drawn after the ground by `ground_first`).
	pub(in crate::viewer) fn defer(self) -> bool {
		self == GroundOrder::GroundFirst
	}
}

impl Gpu {
	/// This frame's order (decided before `pass_world`; the depth copy was decided at the level pass's begin).
	pub(in crate::viewer) fn ground_order(&self, scene: &Scene, warp: bool) -> GroundOrder {
		let late = self.groundfx.borrow().blend_after_ground(&scene.ground, warp, !scene.bind_groups.is_empty());
		GroundOrder::of(late, self.partfx.pre.wanted())
	}

	/// Right after `pass_world`: with `GroundFirst` the ground (prints, crater mesh), then the blends `rest` it handed back.
	#[allow(clippy::too_many_arguments)]
	pub(in crate::viewer) fn ground_first(&self, pass: &mut wgpu::RenderPass<'_>, scene: &Scene, cam: &Camera, u: &Uniforms, warp: bool, post_on: bool, order: GroundOrder, rest: Option<&WorldBlend>) {
		if order != GroundOrder::GroundFirst {
			return;
		}
		self.pass_ground(pass, scene, cam, u, warp, (true, false));
		if let Some(b) = rest {
			self.pass_world_blend(pass, scene, warp, post_on, b);
		}
	}

	/// After `pass_art` and the level tail's begin (the place of the ground before build 127): the ground and the blast particles
	/// for `Normal`, the blast particles alone for `GroundFirst`, and for `Replay` the ground marking the stencil, the replay of the
	/// blends over the marked samples and the blast particles (replay.rs steps 1..4).
	#[allow(clippy::too_many_arguments)]
	pub(in crate::viewer) fn ground_late(&self, pass: &mut wgpu::RenderPass<'_>, scene: &Scene, cam: &Camera, u: &Uniforms, warp: bool, post_on: bool, order: GroundOrder, rest: Option<&WorldBlend>) {
		match order {
			GroundOrder::Normal => self.pass_ground(pass, scene, cam, u, warp, (true, true)),
			GroundOrder::GroundFirst => self.pass_ground(pass, scene, cam, u, warp, (false, true)),
			GroundOrder::Replay => {
				pass.set_stencil_reference(self.groundfx.borrow().replay_reference());
				self.pass_ground(pass, scene, cam, u, warp, (true, false));
				let copy = self.partfx.pre.view();
				if let (Some(b), Some(copy)) = (rest, copy.as_ref()) {
					if self.groundfx.borrow_mut().replay_mask(&self.device, pass) {
						pass.set_bind_group(0, &self.ubind, &[]);
						self.pass_world_blend(pass, scene, warp, post_on, b);
						self.groundfx.borrow_mut().replay_restore(&self.device, pass, copy);
						pass.set_bind_group(0, &self.ubind, &[]);
						crate::viewer::passtime::lap(pass, "blend replay");
					}
				}
				self.pass_ground(pass, scene, cam, u, warp, (false, true));
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_order_follows_the_layer_and_the_craters() {
		assert_eq!(GroundOrder::of(false, false), GroundOrder::Normal, "no layer, no crater: the old order");
		assert_eq!(GroundOrder::of(true, false), GroundOrder::GroundFirst, "a crater mesh alone: no depth copy");
		assert_eq!(GroundOrder::of(true, true), GroundOrder::Replay, "the snow layer (its depth copy)");
		assert_eq!(GroundOrder::of(false, true), GroundOrder::Replay, "a copy always replays");
		assert!(GroundOrder::GroundFirst.defer() && !GroundOrder::Normal.defer() && !GroundOrder::Replay.defer());
	}
}
