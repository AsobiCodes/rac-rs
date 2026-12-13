//! [PC] b133 LV1 Enhanced lava (viewer/lavafx): the frame's lava boxes and the level's style, for the post chain (pass_post.rs).
//! Split view: every draw hangs on `lavafx::gpu::wanted` = `splitview::fx`, so the Classic half shows the retail lava.

use super::*;

impl Gpu {
	/// The lava boxes of this frame: the heat haze's (the lava oceans and the pack's `haze_lava` boxes) and one per place of each height
	/// run of the fogged water quads the pack names lava (`Looks::water_quad_lava`; [b134 F1] RV133 A m1: split by place,
	/// `waterfx::place_boxes`, so one box never spans two pools and the floor between them). Nothing in the warp.
	/// [b136 L3] With the count of the leading boxes that are lava for sure (the level's lava oceans, `Looks::ocean_liquid` Lava:
	/// R&C1 Gaspar): they skip lavafx's box check (`lavafx::plan_t`).
	pub(super) fn lava_boxes(&self) -> (Vec<[f32; 6]>, usize) {
		if self.scene.as_ref().is_none_or(|s| s.warp_shown) {
			return (Vec::new(), 0);
		}
		let mut v = self.lava_oceans();
		let trusted = v.len();
		v.extend(crate::viewer::haze_lava::boxes());
		let looks = crate::looks::get();
		let pos: Vec<[f32; 3]> = self.water_quads.iter().filter(|q| (looks.water_quad_lava)(self.level, [q.colour[0][0], q.colour[0][1], q.colour[0][2]])).flat_map(|q| q.pos).collect();
		v.extend(super::waterfx::place_boxes(&pos, PLACE_GAP));
		log_quads(self.level, &self.water_quads, &looks);
		(v, trusted)
	}

	/// [b137 L3] The lava boxes, else the toxic sludge's (`lavafx::fumes`, the pack's `Looks::terrain_liquid` Sludge: R&C1 Orxon), all
	/// trusted (no box check vote: the faces are the liquid's own), with the style lavafx draws them in and whether they are toxic.
	pub(super) fn lava_or_fume_boxes(&self) -> (Vec<[f32; 6]>, usize, crate::looks::LavaStyle, bool) {
		let (v, trusted) = self.lava_boxes();
		if !v.is_empty() {
			return (v, trusted, self.lava_style(), false);
		}
		let f = self.fume_boxes();
		(f.clone(), f.len(), crate::viewer::lavafx::fumes::STYLE, !f.is_empty())
	}

	/// [b137 L3] The level's sludge boxes (flat faces of its terrain liquid texture in the near terrain meshes), made once per scene.
	fn fume_boxes(&self) -> Vec<[f32; 6]> {
		let Some(scene) = self.scene.as_ref().filter(|s| !s.warp_shown) else { return Vec::new() };
		let Some((tex, slot)) = super::waterfx::terrain_liquid(self.level) else { return Vec::new() };
		if slot != super::waterfx::SLUDGE_SLOT {
			return Vec::new();
		}
		let set = &scene.tfrag_set;
		crate::viewer::lavafx::fumes::cached((self.level, set.as_ptr() as usize, set.len()), || {
			let sets: Vec<(&[[f32; 3]], &[(u32, [u32; 3])])> = set.iter().map(|t| (&t.near.positions[..], &t.near.faces[..])).collect();
			crate::viewer::lavafx::fumes::boxes_of(&sets, tex)
		})
	}

	/// The level's Enhanced lava style (`Looks::lava_style`, else the default).
	pub(super) fn lava_style(&self) -> crate::looks::LavaStyle {
		(crate::looks::get().lava_style)(self.level).unwrap_or(crate::looks::LavaStyle::DEFAULT)
	}
}

/// [b134 F1] Lava quads of one height farther apart than this (m, in plan) are separate pools: separate boxes (`lava_boxes`).
const PLACE_GAP: f32 = 2.0;


/// [b135 L] RAC_LAVAFX_LOG set: every 60th call, the frame's water quads by height and first vertex colour, and whether the pack names
/// them lava (which surface the Enhanced lava gets on a level).
fn log_quads(level: usize, quads: &[crate::prims::WorldQuad], looks: &crate::looks::Looks) {
	static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
	static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
	if !*ON.get_or_init(|| std::env::var_os("RAC_LAVAFX_LOG").is_some()) || N.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 60 != 0 {
		return;
	}
	let mut g: Vec<(i32, [u8; 3], bool, u32)> = Vec::new();
	for q in quads {
		let c = [q.colour[0][0], q.colour[0][1], q.colour[0][2]];
		let z = (q.pos.iter().map(|p| p[2]).sum::<f32>() / q.pos.len().max(1) as f32).round() as i32;
		let key = (z, c.map(|x| (x * 255.0).clamp(0.0, 255.0) as u8), (looks.water_quad_lava)(level, c));
		match g.iter_mut().find(|e| (e.0, e.1, e.2) == key) {
			Some(e) => e.3 += 1,
			None => g.push((key.0, key.1, key.2, 1)),
		}
	}
	g.truncate(24);
	eprintln!("lavafx quads: level {level} n {} (z, rgb, lava, count) {g:?}", quads.len());
}
