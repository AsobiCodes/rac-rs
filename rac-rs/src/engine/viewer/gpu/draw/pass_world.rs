//! Level-pass steps that record the world: sky shells and sprites, the opaque world (terrain, ties, shrubs, props, mobies,
//! shadow volumes, ABE texels), and the vendor shop models.

use super::pass_tail::{Blend, Mobies, Round};
use super::*;
use crate::viewer::gpu::moby_add::AddPart;

/// [PC] b127 GX: the blended moby texels of the level pass, now or after the Snow & sand ground.
mod blend;
mod order;

/// [probe] Lap names of the steps of `pass_world`'s batch loop (RAC_GPU_PASSES, passtime.rs `lap`), by step index.
const LAPS: [&str; 11] = ["world", "tfrags", "ties", "marker", "props", "clipped", "debris", "warp", "tfrags lt", "ties lt", "water"];

/// [b126 Q4i] The step of `pass_world`'s batch loop that draws the fogged water quads (`Gpu::pass_water_quads`).
pub(super) const WATER_STEP: usize = 10;

/// [b126 Q4i] rac-rs#133 item 2: the order of `pass_world`'s batch steps (0 world, 1 tfrags, 2 ties tp 0, 3 marker, 4 props,
/// 5 clipped, 6 debris, 7 warp, 8 tfrags lt, 9 ties lt, 10 the fogged water). `water_first` (Looks `water_before_mobies`, R&C2):
/// retail's order [C] (b126 Q4g): every terrain / tie texel, then the program-10 water (no Z), then the moby batches, so every
/// moby texel (also the blended ones that write no Z) is drawn over the water. Otherwise the old order without the water step
/// (R&C1: its fogged water draws after the moby pass, in `pass_world_quads`).
pub(super) fn batch_order(water_first: bool) -> &'static [usize] {
	if water_first { &[0, 1, 2, 8, 9, WATER_STEP, 3, 4, 5, 6, 7] } else { &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9] }
}

impl Gpu {
	pub(in crate::viewer) fn pass_sky(&self, mut pass: &mut wgpu::RenderPass<'_>, scene: &Scene, warp: bool, skip: u64, star: bool) {
			crate::viewer::passtime::lap(pass, "start"); // [probe] RAC_GPU_PASSES laps of the level pass (passtime.rs)
			// The sky first, as retail: the sky pass FUN_0023fbb8 is the first draw of the frame render (aridia_presentation.md;
			// GSPIX play/eudora1_0039 (384,37): sky texel, then the tfrag texel blended over it). It writes no Z, so every world draw
			// covers it, and blended world texels (tfrag texels below alpha 0x60 write no Z) mix with the sky, not the clear colour
			// (Eudora cliff undersides, fx_census_late.md run 21). ARI-4 (FUN_00289d78): shells 0 and 1, the sky sprites (additive),
			// then shells 2 and 3.
			if let Some(sky) = scene.sky.as_ref().filter(|_| !warp && !dskip("sky")) {
				self.volclouds.sky.backdrop(pass); // [PC] Volumetric clouds: the new sky's backdrop first (volclouds/skymodel.rs)
				let split = scene.sky_shells.as_ref().map_or(sky.draws.len(), |s| s.split.min(sky.draws.len()));
				let shells = |pass: &mut wgpu::RenderPass, draws: &[Draw], at: usize| { // [PC] `skip`: shell draws the volumetric clouds replace (volclouds.rs)
					pass.set_pipeline(&self.sky_pipeline);
					pass.set_vertex_buffer(0, sky.vbuf.slice(..));
					pass.set_index_buffer(sky.ibuf.slice(..), wgpu::IndexFormat::Uint32);
					for d in draws.iter().enumerate().filter(|(i, _)| (skip >> (at + i).min(63)) & 1 == 0).map(|(_, d)| d) {
						if self.star_draw(pass, scene, d) { continue; } // [PC] Starfield (starfield.rs): the star texture's shell draw, Enhanced
						pass.set_bind_group(1, &scene.bind_groups[d.texture], &[]);
						let animated = star && self.volclouds.sky.star.begin(pass, d.texture); // [PC] Gemlik's animated star (viewer/star.rs)
						pass.draw_indexed(d.start..d.start + d.count, 0, d.inst..d.inst + 1);
						if animated { pass.set_pipeline(&self.sky_pipeline); }
					}
				};
				shells(&mut pass, &sky.draws[..split], 0);
				if let Some(sp) = scene.sky_sprites.as_ref().filter(|sp| sp.counts.iter().any(|&c| c > 0)) {
					pass.set_pipeline(&self.sky_add_pipeline);
					pass.set_vertex_buffer(0, sp.vbuf.slice(..));
					pass.set_index_buffer(sp.ibuf.slice(..), wgpu::IndexFormat::Uint32);
					let mut first = 0;
					for (k, &n) in sp.counts.iter().enumerate() {
						if n > 0 {
							pass.set_bind_group(1, &scene.bind_groups[sp.bind[k]], &[]);
							pass.draw_indexed(first * 6..(first + n) * 6, 0, 0..1);
						}
						first += n;
					}
				}
				shells(&mut pass, &sky.draws[split..], split);
			}
	}

	/// [PC] build 118 C1 (worldz.rs): the exact depth pre-pass of the world, tfrag and tie batches before the world batch, where
	/// wanted (bindless multi-draw path, no warp, none of the three batches skipped). True = the tie batch owes the stencil restore.
	fn world_prepass(pass: &mut wgpu::RenderPass<'_>, scene: &Scene, warp: bool, array: Option<(&super::bindless::Bindless, &wgpu::BindGroup)>, ties: Option<&super::bindless::Runs>, size: wgpu::Extent3d) -> bool {
		if warp || dskip("world") || dskip("tfrags") || dskip("ties") {
			return false;
		}
		match (array, ties) {
			(Some((bl, tex_array)), Some(ties)) => crate::viewer::worldz::early(pass, bl, scene, ties, tex_array, size),
			_ => false,
		}
	}

	/// One tie pass `tp` of the level pass (`tie_pipelines`); `owed`: the world pre-pass drew the tie pre-pass (only its restore is left).
	fn tie_batch(&self, pass: &mut wgpu::RenderPass<'_>, scene: &Scene, batch: &crate::viewer::Batch, tp: usize, array: Option<(&super::bindless::Bindless, &wgpu::BindGroup)>, multi: Option<&super::bindless::Runs>, owed: bool) {
		pass.set_vertex_buffer(0, batch.vbuf.slice(..));
		pass.set_index_buffer(batch.ibuf.slice(..), wgpu::IndexFormat::Uint32);
		// [PC] perf round 3 (bindless.rs): the tie draws through the texture array (first instance = slot | word << 16).
		if let Some((bl, tex_array)) = array {
			pass.set_bind_group(1, tex_array, &[]);
			if let Some(ties) = multi {
				crate::viewer::tiez::draw_ties(pass, bl, ties, tp, self.msaa.texture().size(), owed); // [PC] lane tpre (tiez.rs): + the exact depth pre-pass of the Z-writing tie batch, where it pays
				return;
			}
			for d in &batch.draws {
				pass.set_pipeline(&bl.tie[tp][d.cull as usize]);
				let inst = super::bindless::first_instance(d);
				pass.draw_indexed(d.start..d.start + d.count, 0, inst..inst + 1);
			}
			return;
		}
		for d in &batch.draws {
			pass.set_pipeline(&self.tie_pipelines[tp][d.cull as usize]);
			pass.set_bind_group(1, &scene.bind_groups[d.texture], &[]);
			pass.draw_indexed(d.start..d.start + d.count, 0, d.inst..d.inst + 1);
		}
	}

	/// `defer` ([PC] b127 GX): stop before the blended moby texels (`pass_world_blend` draws them after the Snow & sand ground, so the
	/// crater mesh never paints over an effect; groundfx/layer.rs `blend_after_ground`). [b128 X] Either way the blend step's lists
	/// come back (`order.rs`: a snow-layer frame draws them here AND replays them over the layer's own samples).
	#[allow(clippy::too_many_arguments)]
	pub(super) fn pass_world(&self, mut pass: &mut wgpu::RenderPass<'_>, scene: &Scene, warp: bool, dc: &DrawFrame, db: &DrawBufs, water_on: bool, wrec: &mut Vec<super::waterfx::WaterDraw>, defer: bool) -> Option<blend::WorldBlend> {
		let (post_on, sun) = (dc.post_on, &dc.sun);
		let multi = &db.multi;
		// Moby draws: the material's TEX1 word (`moby_word`), so a moby texel takes the level the PS2 picks, only for the Classic
		// picture; Lighting Enhanced keeps the sharper plain sample (user, 2026-10-16).
		let moby_inst = move |d: &Draw| blend::moby_inst(scene, post_on, d);
			let blend::Batches { marker, props, debris, clipped, warp: warp_batch, skinned, metal } = self.world_batches(scene, warp);
			let array = self.bindless.as_ref().zip(scene.tex_array.as_ref());
			// BRIDGE-64a: with volumes this frame the deferred-list slots leave the opaque props draws for the redraw after them.
			// M3a shadows: in retail mode a frame whose only deferred caster is the hero still draws its volumes.
			// [PC] Dynamic shadows replace the retail shadow volumes (no double shadows).
			let volumes = self.volume_buf.as_ref().filter(|_| !super::super::pipe_guard::off(super::super::pipe_guard::Effect::ShadowVol) && sun.is_none() && self.volume_counts != (0, 0) && (props.is_some() && !scene.props_late.is_empty() || self.shadow.marker_late && marker.is_some()));
			let marker_late = marker.filter(|_| volumes.is_some() && self.shadow.marker_late);
			// [PC] speed (props_live.rs): the props draws without their dead slots (collapsed to a point by `vs_props`: no pixel).
			let (props_live, props_main, props_late) = scene.props_level_draws(props.is_some(), volumes.is_some());
			// BRIDGE-45 (NOV-35b): the props' metal faces (chrome / glass, clamp sampler) after the LOD batches. [PC] #29 (tail_order.rs):
			// `group(g)` = the CPU-clipped and metal draws of the moby group g (0 first round, 1 late main walk, 2 late deferred list).
			let group = |g: usize| (scene.clip_group(g), metal.map_or(&[][..], |(b, _)| crate::viewer::gpu::tail_order::TailOrder::group_slice(&scene.tail.metal_ends, g, &b.draws)));
			let (clip_first, metal_first) = group(0);
			// Retail frame order: the tfrag pass, then the tie pass (FUN_0021af28: tfrag_frame, then TieProc), so a blended tie texel
			// mixes with the terrain behind it. The texels that write no Z (tfrag below alpha 0x60, tie below 0x40) come last.
			// `tie`: Some(pass) for the two tie passes (`tie_pipelines`).
			// [PC] build 118 C1 (worldz.rs): the exact depth pre-pass of the world, tfrag and tie batches, drawn at `bi` 0 where wanted;
			// then the tie batch owes the stencil restore.
			let (mut wz_owed, mut prev) = (false, None);
			let steps = [(&self.pipeline, Some(&scene.world).filter(|_| !warp), None), (&self.tfrag_pipeline, Some(&scene.tfrags).filter(|_| !warp), None), (&self.pipeline, Some(&scene.ties).filter(|_| !warp), Some(0)), (&self.pipeline, marker.filter(|_| marker_late.is_none()), None), (&self.pipeline, props, None), (&self.pipeline, clipped, None), (&self.pipeline, debris, None), (&self.pipeline, warp_batch, None), (&self.tfrag_pipeline_lt, Some(&scene.tfrags).filter(|_| !warp), None), (&self.pipeline, Some(&scene.ties).filter(|_| !warp), Some(1))];
			for &bi in batch_order((crate::looks::get().water_before_mobies)(self.level)) { // [b126 Q4i] R&C2: the fogged water before the moby batches
					crate::viewer::passtime::lap(pass, prev.map_or("sky", |p: usize| LAPS[p])); prev = Some(bi); // [probe] RAC_GPU_PASSES laps (passtime.rs): the previous step's time
					if bi == WATER_STEP { self.pass_water_quads(pass, warp, water_on, wrec); continue; }
					if bi == 0 { wz_owed = Self::world_prepass(pass, scene, warp, array, multi.as_ref().map(|(t, _, _)| t), self.msaa.texture().size()); }
				let (pipeline, batch, tie) = steps[bi];
				let Some(batch) = batch else { continue };
				if dskip(["world", "tfrags", "ties", "marker", "props", "clipped", "debris", "warp", "tfrags", "ties"][bi]) {
					continue;
				}
				if let Some(tp) = tie {
					self.tie_batch(pass, scene, batch, tp, array, multi.as_ref().map(|(t, _, _)| t), wz_owed && tp == 0);
					continue;
				}
				// [PC] perf round 3: the props batch is posed by `vs_props` (gpuskin.rs).
				let (pipeline, cull) = match skinned.filter(|_| std::ptr::eq(batch, &scene.props)) {
					Some((pg, sj)) => {
						pass.set_bind_group(2, &pg.bind, &[]);
						pass.set_vertex_buffer(1, sj.slice(..));
						(&pg.pipeline, &pg.pipeline_cull)
					}
					None => (pipeline, &self.pipeline_cull),
				};
				pass.set_pipeline(pipeline);
				pass.set_vertex_buffer(0, batch.vbuf.slice(..));
				pass.set_index_buffer(batch.ibuf.slice(..), wgpu::IndexFormat::Uint32);
				let draws: &[Draw] = if volumes.is_some() && std::ptr::eq(batch, &scene.props) { &props_main } else if std::ptr::eq(batch, &scene.props) { &props_live } else if std::ptr::eq(batch, &scene.clip_batch) { clip_first } else { &batch.draws };
				// The moby batches (marker, props, clipped props, debris) carry the material's TEX1 K word as the first instance
				// (`moby_word`); the world and tfrag batches keep theirs (the tfrag pass reads its own word from it).
				let moby_pass = matches!(bi, 3 | 4 | 5 | 6);
				for d in draws {
					if d.cull != 0 {
						pass.set_pipeline(&cull[d.cull as usize - 1]);
					}
					pass.set_bind_group(1, &scene.bind_groups[d.texture], &[]);
					let inst = if moby_pass { moby_inst(d) } else { d.inst };
					pass.draw_indexed(d.start..d.start + d.count, 0, inst..inst + 1);
					if d.cull != 0 {
						pass.set_pipeline(pipeline);
					}
				}
			}
			self.pass_layer_replace(pass, warp); // [PC] R&C2's replace-blend world layers (the level-14 lava; layer_fx.rs): after the world, before the blended mobys and the shadow volumes
			let m = Mobies { scene, skinned, inst: &moby_inst, marker, props, clipped, debris, warp: warp_batch, metal };
			self.pass_pools(&mut pass, warp, metal.map(|(b, tex)| (b, metal_first, tex)), water_on, wrec);
			self.pass_shrubs(&mut pass, scene, warp, array, multi);
			// [PC] #29 (tail_order.rs): the late mobys of retail's main walk draw (opaque, then blended) right after the first round and
			// BEFORE the shadow volumes, so the volumes darken them as in retail; the late ones of the deferred list come last.
			let tail = scene.props_tail_draws(props.is_some());
			let rounds: [Round; 2] = [1, 2].map(|g| { let (clip, metal) = group(g); Round { props: &tail[g - 1], clip, metal } });
			let abe = !dskip("abe") && (scene.props_shown || scene.marker_shown || warp);
			let pre = volumes.is_some() && !rounds[0].is_empty();
			if pre {
				if abe {
					self.abe_round(pass, &m, &Blend { marker: marker_late.is_none(), props: &props_main, clip: clip_first, debris: true, warp: true, metal: metal_first });
				}
				self.tail_round(pass, &m, &rounds[0]);
			}
			if volumes.is_some() { self.add_round(pass, scene, props, skinned, &moby_inst, AddPart::Main); } // [PC] #29 (moby_add.rs): the flagged mobys of the main walk, before the volumes
			// BRIDGE-64a: the shadow volumes and the darken, then the deferred-list slots drawn opaque over them.
			if let Some(vb) = volumes.filter(|_| !dskip("vol")) {
				pass.set_bind_group(0, &self.ubind, &[]);
				self.shadow.draw(&mut pass, vb, self.volume_counts);
			}
			// M3a shadows: the hero on retail's deferred path, drawn opaque after the darken.
			if let Some(batch) = marker_late.filter(|_| !dskip("hlate")) {
				pass.set_pipeline(&self.pipeline);
				pass.set_vertex_buffer(0, batch.vbuf.slice(..));
				pass.set_index_buffer(batch.ibuf.slice(..), wgpu::IndexFormat::Uint32);
				for d in &batch.draws {
					pass.set_pipeline(if d.cull != 0 { &self.pipeline_cull[d.cull as usize - 1] } else { &self.pipeline });
					pass.set_bind_group(1, &scene.bind_groups[d.texture], &[]);
					let inst = moby_inst(d);
					pass.draw_indexed(d.start..d.start + d.count, 0, inst..inst + 1);
				}
			}
			if let (Some(_), Some(batch)) = (volumes.filter(|_| !dskip("plate")), props) {
				let (pipeline, cull) = match skinned {
					Some((pg, sj)) => {
						pass.set_bind_group(2, &pg.bind, &[]);
						pass.set_vertex_buffer(1, sj.slice(..));
						(&pg.pipeline, &pg.pipeline_cull)
					}
					None => (&self.pipeline, &self.pipeline_cull),
				};
				pass.set_pipeline(pipeline);
				pass.set_vertex_buffer(0, batch.vbuf.slice(..));
				pass.set_index_buffer(batch.ibuf.slice(..), wgpu::IndexFormat::Uint32);
				for d in &props_late {
					pass.set_pipeline(if d.cull != 0 { &cull[d.cull as usize - 1] } else { pipeline });
					pass.set_bind_group(1, &scene.bind_groups[d.texture], &[]);
					let inst = moby_inst(d);
					pass.draw_indexed(d.start..d.start + d.count, 0, inst..inst + 1);
				}
			}
			// [PC] b127 GX: the rest (the ABE pass, the late rounds' blends, the additive mobys, the fur) in `pass_world_blend`
			// (pass_world/blend.rs): now, or with `defer` after the Snow & sand ground (the caller draws it).
			let rest = blend::WorldBlend { abe, pre, marker_late: marker_late.is_some(), volumes: volumes.is_some(), props_live, props_late, tail };
			// [b128 X] handed back also when drawn here: the level pass replays them over the snow layer (pass_world/order.rs).
			if !defer {
				self.pass_world_blend(pass, scene, warp, post_on, &rest);
			}
			Some(rest)
	}

	pub(super) fn pass_shop_models(&self, pass: &mut wgpu::RenderPass<'_>, scene: &Scene, cam: &Camera, eye: &Camera, aspect: f32, wfar: f32, warp: bool) {
			crate::viewer::passtime::lap(pass, "quads");
			// NOV-13.3: the vendor shop's item models, world mobies seen by the world camera (decomp/notes/vendor.md
			// "NOV-13.3"). Their meshes are the model-space preview batches, so the view-projection takes the model
			// matrix and the eye, the point lights and the light direction move into the model frame. Lit by the
			// preview's fixed menu light [P] (the shop slots' moby lighting is not mapped).
			for (k, (class, m)) in self.shop_models.iter().take(if warp { 0 } else { 2 }).enumerate() {
				let Some((batch, ..)) = scene.previews.get(class) else { continue };
				let slot = 2 + k;
				let mut pu = self.uniforms(cam, &eye, aspect, (RETAIL_NEAR, wfar));
				let vp = pu.view_proj;
				for (c, col) in pu.view_proj.iter_mut().enumerate() {
					*col = [0, 1, 2, 3].map(|row| (0..4).map(|j| vp[j][row] * m[4 * c + j]).sum());
				}
				let local = |p: [f32; 4]| {
					let d = [p[0] - m[12], p[1] - m[13], p[2] - m[14]];
					let l = [0, 1, 2].map(|c| m[4 * c] * d[0] + m[4 * c + 1] * d[1] + m[4 * c + 2] * d[2]);
					[l[0], l[1], l[2], p[3]]
				};
				pu.eye = local(pu.eye);
				for i in (0..pu.points.len()).step_by(2) {
					pu.points[i] = local(pu.points[i]);
				}
				let (l, c) = (MENU_LIGHT_DIR, MENU_LIGHT_COLOUR);
				let to_light = [0, 1, 2].map(|k| -(m[4 * k] * l[0] + m[4 * k + 1] * l[1] + m[4 * k + 2] * l[2]));
				pu.lights[MENU_LIGHT_SLOT] = [[c[0], c[1], c[2], -0.25], [to_light[0], to_light[1], to_light[2], 0.0], [0.0; 4], [0.0; 4]];
				self.queue.write_buffer(&self.pbuf[slot], 0, bytemuck::bytes_of(&super::super::volfog::fade_retail_fog(pu))); // [PC] the frame's decided fog scale, like the world
				pass.set_pipeline(&self.pipeline);
				pass.set_bind_group(0, &self.pbind[slot], &[]);
				pass.set_vertex_buffer(0, batch.vbuf.slice(..));
				pass.set_index_buffer(batch.ibuf.slice(..), wgpu::IndexFormat::Uint32);
				for d in &batch.draws {
					pass.set_bind_group(1, &scene.bind_groups[d.texture], &[]);
					pass.draw_indexed(d.start..d.start + d.count, 0, 0..1);
				}
				// Texels below alpha 0x80 blend (MOBY-GS), as in the scene pass.
				for pipeline in self.moby_pipelines.iter() {
					pass.set_pipeline(pipeline);
					for d in &batch.draws {
						pass.set_bind_group(1, &scene.bind_groups[d.texture], &[]);
						pass.draw_indexed(d.start..d.start + d.count, 0, 0..1);
					}
				}
			}
	}
}

#[cfg(test)]
mod tests {
	use super::{batch_order, WATER_STEP};

	/// [b126 Q4i] R&C2 (water first): the water after every terrain / tie step and before every moby batch, each step once.
	#[test]
	fn water_first_order() {
		let o = batch_order(true);
		let at = |s: usize| o.iter().position(|&x| x == s).unwrap();
		for s in [0, 1, 2, 8, 9] {
			assert!(at(s) < at(WATER_STEP), "step {s} must come before the water");
		}
		for s in 3..=7 {
			assert!(at(WATER_STEP) < at(s), "moby step {s} must come after the water");
		}
		let mut all = o.to_vec();
		all.sort();
		assert_eq!(all, (0..=WATER_STEP).collect::<Vec<_>>());
		assert_eq!(o[..3], [0, 1, 2], "the world pre-pass (step 0) and the tie restore (step 2) keep their places");
	}

	/// Without the flag (R&C1) the old loop: steps 0..=9 in order, no water step.
	#[test]
	fn old_order() {
		assert_eq!(batch_order(false), &(0..WATER_STEP).collect::<Vec<_>>()[..]);
	}
}
