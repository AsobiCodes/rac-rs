//! [PC] b127 GX: the blended moby texels of the level pass (retail's ABE pass, the late rounds' blends, the additive mobys and the
//! hero's fur shells), split off `pass_world` so the caller can draw them after the Snow & sand ground.
//!
//! Why [C] (b126 tour item 13, `b126\Q8e\sh_d3_b126.jpg` fields 377..380): a see-through or additive moby (R&C2's explosion dome:
//! moby +0x23 alpha 0x30, `rac2\props.rs look`) writes no Z, and `pass_ground` (groundfx/gpu.rs) drew the knee-deep snow layer and
//! the sand crater mesh AFTER it with depth test and write: the layer's colour replaced the dome everywhere the layer lies in front
//! of the PS2 ground, also where the dome stands in front of the layer, so the fireball showed only through the blast pit (a hard
//! pit-shaped column). With `defer` the blends draw after the layer / crater mesh and test against them: the part of an effect
//! above the snow shows whole, the part buried in it stays hidden, every effect over a pit, trench or crater alike (both games).
//! Frames without a layer or a shown crater mesh keep the old order exactly (`pass_world` calls `pass_world_blend` itself).

use super::super::pass_tail::{Blend, Mobies, Round, Skinned};
use super::*;
use crate::viewer::gpu::moby_add::AddPart;

/// What `pass_world` leaves for the blend step: its decisions and draw lists for this frame.
pub(in crate::viewer) struct WorldBlend {
	pub(in crate::viewer) abe: bool,
	pub(in crate::viewer) pre: bool,
	pub(in crate::viewer) marker_late: bool,
	pub(in crate::viewer) volumes: bool,
	pub(in crate::viewer) props_live: Vec<Draw>,
	pub(in crate::viewer) props_late: Vec<Draw>,
	pub(in crate::viewer) tail: [Vec<Draw>; 2],
}

/// The moby batches one level pass draws (`pass_world` and `pass_world_blend` read the same ones).
pub(in crate::viewer) struct Batches<'a> {
	pub(in crate::viewer) marker: Option<&'a Batch>,
	pub(in crate::viewer) props: Option<&'a Batch>,
	pub(in crate::viewer) debris: Option<&'a Batch>,
	pub(in crate::viewer) clipped: Option<&'a Batch>,
	pub(in crate::viewer) warp: Option<&'a Batch>,
	pub(in crate::viewer) skinned: Skinned<'a>,
	pub(in crate::viewer) metal: Option<(&'a Batch, &'a [wgpu::BindGroup; 2])>,
}

/// Moby draws: the material's TEX1 word (`moby_word`), so a moby texel takes the level the PS2 picks, only for the Classic picture;
/// Lighting Enhanced keeps the sharper plain sample (user, 2026-10-16).
pub(in crate::viewer) fn moby_inst(scene: &Scene, post_on: bool, d: &Draw) -> u32 {
	let word = scene.slot_words.get(d.texture).copied().unwrap_or(0);
	d.inst | if post_on { (word & crate::viewer::metalfx::DRAW_FLAGS) | if word & crate::viewer::gpu::scene_ctx::GS_LEVELS != 0 { word & !(crate::viewer::metalfx::DRAW_FLAGS | crate::viewer::gpu::scene_ctx::GS_LEVELS) } else { 0 } } else { word & !crate::viewer::gpu::scene_ctx::GS_LEVELS }
}

impl Gpu {
	/// The moby batches of this frame's level pass (none of them in the arrival warp but its own ship batch).
	pub(in crate::viewer) fn world_batches<'a>(&'a self, scene: &'a Scene, warp: bool) -> Batches<'a> {
		Batches {
			warp: scene.warp_batch.as_ref().filter(|_| warp),
			marker: (scene.marker_shown && !warp).then_some(&scene.marker),
			props: (scene.props_shown && !warp).then_some(&scene.props),
			debris: scene.debris.as_ref().filter(|_| scene.props_shown && !warp),
			clipped: (scene.props_shown && !warp && !scene.clip_batch.draws.is_empty()).then_some(&scene.clip_batch),
			skinned: scene.props_sj.as_ref().map(|sj| (&self.props_gpu, sj)),
			metal: self.metal.props.as_ref().zip(self.metal.tex.as_ref()).filter(|_| scene.props_shown && !warp),
		}
	}

	/// The end of `pass_world`: retail draws every moby texel through one ABE pass (texels below alpha 0x80 blend here, MOBY-GS),
	/// then the late rounds and the additive mobys (`moby_add.rs`; the deferred ones with volumes) over everything blended, then the
	/// hero's fur shells (furfx.rs). `b` = what `pass_world` decided this frame.
	pub(in crate::viewer) fn pass_world_blend(&self, pass: &mut wgpu::RenderPass<'_>, scene: &Scene, warp: bool, post_on: bool, b: &WorldBlend) {
		let w = self.world_batches(scene, warp);
		let inst = move |d: &Draw| moby_inst(scene, post_on, d);
		let m = Mobies { scene, skinned: w.skinned, inst: &inst, marker: w.marker, props: w.props, clipped: w.clipped, debris: w.debris, warp: w.warp, metal: w.metal };
		let group = |g: usize| (scene.clip_group(g), w.metal.map_or(&[][..], |(bt, _)| crate::viewer::gpu::tail_order::TailOrder::group_slice(&scene.tail.metal_ends, g, &bt.draws)));
		let (clip_first, metal_first) = group(0);
		let rounds: [Round; 2] = [1, 2].map(|g| {
			let (clip, metal) = group(g);
			Round { props: &b.tail[g - 1], clip, metal }
		});
		if b.abe {
			let bl = if b.pre {
				Blend { marker: b.marker_late, props: &b.props_late, ..Blend::NONE } // the rest blended before the volumes
			} else {
				Blend { marker: true, props: &b.props_live, clip: clip_first, debris: true, warp: true, metal: metal_first }
			};
			self.abe_round(pass, &m, &bl);
		}
		self.tail_rounds_add(pass, &m, &rounds[b.pre as usize..], if b.volumes { AddPart::Deferred } else { AddPart::All });
		self.fur_draw(pass, scene, warp);
	}
}
