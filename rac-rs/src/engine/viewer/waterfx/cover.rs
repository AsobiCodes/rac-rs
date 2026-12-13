//! [PC] b127 W: the moby cover of the Enhanced water (R&C2; rac-rs#133 item 2, user 2026-12-09 "Yes dobbo may change").
//!
//! Retail R&C2 draws its program-10 water with no Z write BEFORE every moby, so each moby texel shows over the water, also one under
//! the surface (b126 handoff_Q4g.md [C]). The level pass draws in that order (`looks.rs water_before_mobies`, `pass_world.rs
//! batch_order`), so Water Classic is right; the Enhanced water pass (`shade`, `rim.rs finish`) found the blended moby texels
//! (pass b of the ABE split, texel alpha ra < 96 / 128, no Z write) by the level depth only and shaded them as water. Now those
//! texels mark the frame ALPHA and `finish` leaves a marked pixel as drawn.
//!
//! The mark: pass b's colour blend stays alpha-over; its alpha blend is `(1 - K) * ra + dst * (1 - ra)` with K = the blend
//! constant's alpha (`blend`). With K = 0 that is exactly the old alpha-over (`BlendComponent::OVER`), so a render pass that never
//! sets the constant (HUD, item panel; WebGPU starts every pass at constant 0) draws as before. The level pass sets K = `MARK`
//! before each ABE draw (`pass_tail.rs abe_batch` / `abe_metal`), and the strip / ocean draws that set the constant for their RGB
//! factor keep K = `MARK` too (`constant`), so a pass-b texel over a non-moby pixel (alpha 1) leaves 1 - MARK * ra in
//! [0.8125, 1): above post.rs `moby_cover`'s 0.78 (GI sees no moby there, as before) and apart from the opaque moby (alpha 0) and its
//! MSAA edges (0.25, 0.5, 0.75). Only R&C2 (a pack with `water_before_mobies`) and only with RAC_WATER_COVER != 0 builds the
//! marking pipelines (`on`); R&C1's pipelines are the old ones.
//! Split view: read only inside the water pass (`rim.rs finish`, `DrawFx.water_on`); the Classic half's level pass writes the same
//! frame-alpha mark, which no Classic pass reads (GI's 0.78 sees no moby there, as above).

/// The blend constant's alpha in the level pass while the cover is on: the share of ra the mark takes from the frame alpha.
pub(in crate::viewer) const MARK: f64 = 0.25;
/// Pass b's texels: ra below 96 / 128 (`fs_moby_b`).
pub(crate) const RA_MAX: f32 = 96.0 / 128.0;
/// Below this frame alpha nothing counts as a mark (opaque moby edges 0.75 and lower, stacked marks that near 0.75): post.rs
/// `moby_cover`'s own limit, so a pixel the water leaves as drawn is never one GI takes for a moby.
pub(crate) const MARK_FLOOR: f32 = 0.78;
/// Full cover from a mark of ra >= 0.25 (1 - a >= MARK * 0.25); fainter texels cover in proportion (an invisible one not at all).
pub(crate) const COVER_GAIN: f32 = 1.0 / (MARK as f32 * 0.25);

/// The cover is wanted: RAC_WATER_COVER is not "0" and the game draws its water before the mobies (R&C2).
pub(in crate::viewer) fn on() -> bool {
	env_on() && game_wants(crate::looks::get())
}

fn env_on() -> bool {
	static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
	*ON.get_or_init(|| std::env::var("RAC_WATER_COVER").map_or(true, |v| v.trim() != "0"))
}

/// Some level of the game draws its water before the mobies (`Looks::water_before_mobies`).
pub(crate) fn game_wants(looks: &crate::looks::Looks) -> bool {
	(0..64).any(|l| (looks.water_before_mobies)(l))
}

/// Pass b's blend: alpha-over colour; alpha alpha-over (`cover` false) or the marking blend (`cover` true; = alpha-over at K = 0).
pub(in crate::viewer) fn blend(cover: bool) -> wgpu::BlendState {
	if !cover {
		return wgpu::BlendState::ALPHA_BLENDING;
	}
	wgpu::BlendState {
		color: wgpu::BlendState::ALPHA_BLENDING.color,
		alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::OneMinusConstant, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
	}
}

/// The level pass's blend constant with RGB `k` (the strips' FIX / 128) and alpha `MARK` (no other pipeline reads the alpha).
pub(in crate::viewer) fn constant(k: f64) -> wgpu::Color {
	wgpu::Color { r: k, g: k, b: k, a: MARK }
}

/// The frame alpha after a pass-b texel of alpha `ra` over `dst` with blend constant alpha `k` (the GPU blend of `blend(true)`).
pub(crate) fn mark_alpha(dst: f32, ra: f32, k: f32) -> f32 {
	((1.0 - k) * ra + dst * (1.0 - ra)).clamp(0.0, 1.0)
}

/// How much of the water pixel with frame alpha `a` is left as drawn (CPU twin of `rim.rs moby_mark`).
pub(crate) fn cover_of(a: f32) -> f32 {
	if a <= MARK_FLOOR {
		return 0.0;
	}
	((1.0 - a) * COVER_GAIN).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
	use super::*;

	const K: f32 = MARK as f32;

	/// post.rs `moby_cover` (GI).
	fn gi_moby(a: f32) -> f32 {
		((0.78 - a) / 0.5).clamp(0.0, 1.0)
	}

	/// The swapchain's unorm8 alpha.
	fn unorm8(a: f32) -> f32 {
		(a * 255.0).round() / 255.0
	}

	#[test]
	fn constant_zero_is_the_old_alpha_over() {
		for k in 0..=96 {
			let ra = k as f32 / 128.0;
			for dst in [0.0, 0.25, 0.5, 0.75, 1.0] {
				assert!((mark_alpha(dst, ra, 0.0) - (ra + dst * (1.0 - ra))).abs() < 1e-6);
			}
		}
		assert_eq!(blend(false), wgpu::BlendState::ALPHA_BLENDING);
		assert_eq!(blend(true).color, wgpu::BlendState::ALPHA_BLENDING.color);
		assert_eq!(blend(true).alpha.src_factor, wgpu::BlendFactor::OneMinusConstant);
		assert_eq!(constant(0.5).a, MARK);
	}

	#[test]
	fn a_blended_moby_texel_over_the_water_is_covered_and_gi_sees_no_moby() {
		for k in 1..96 {
			let ra = k as f32 / 128.0;
			let a = mark_alpha(1.0, ra, K);
			assert!(a >= 1.0 - K * RA_MAX - 1e-6 && a < 1.0, "ra {ra} a {a}");
			assert_eq!(gi_moby(unorm8(a)), 0.0, "ra {ra}");
			let c = cover_of(unorm8(a));
			// ra = 1 / 128 rounds back to alpha 1 in unorm8 (no cover: the texel is invisible anyway).
			assert!(c > 0.0 || k == 1, "ra {ra}");
			if ra >= 0.25 {
				assert_eq!(c, 1.0, "ra {ra}");
			}
		}
		// The half-transparent texel: fully left as drawn.
		assert_eq!(cover_of(unorm8(mark_alpha(1.0, 0.5, K))), 1.0);
		// The faintest texel: little cover.
		assert!(cover_of(unorm8(mark_alpha(1.0, 1.0 / 128.0, K))) < 0.1);
	}

	#[test]
	fn non_moby_and_opaque_moby_pixels_are_not_covered() {
		// A non-moby pixel (alpha 1): no cover.
		assert_eq!(cover_of(1.0), 0.0);
		// An opaque moby (alpha 0, viewer.rs `fs`) and a blended texel over it: no cover (the depth handles it as before).
		assert_eq!(cover_of(0.0), 0.0);
		for k in 1..96 {
			assert_eq!(cover_of(unorm8(mark_alpha(0.0, k as f32 / 128.0, K))), 0.0);
		}
	}

	#[test]
	fn opaque_moby_msaa_edges_are_not_covered() {
		// 4 samples, j of them an opaque moby (alpha 0), the rest a plain pixel or a marked one.
		for j in 1..=4 {
			for rest in [1.0, mark_alpha(1.0, 0.5, K), mark_alpha(1.0, 0.25, K), mark_alpha(1.0, 0.74, K)] {
				let resolved = unorm8(rest * (4 - j) as f32 / 4.0);
				assert_eq!(cover_of(resolved), 0.0, "j {j} rest {rest}");
			}
		}
	}

	#[test]
	fn stacked_marks_never_drop_below_the_opaque_edge() {
		let mut a = 1.0;
		for _ in 0..64 {
			a = mark_alpha(a, 0.5, K);
			assert!(a >= 1.0 - K - 1e-6);
		}
	}

	#[test]
	fn only_a_pack_with_water_before_mobies_wants_it() {
		assert!(!game_wants(&crate::looks::NONE));
		static R2: crate::looks::Looks = crate::looks::Looks { water_before_mobies: |_| true, ..crate::looks::NONE };
		assert!(game_wants(&R2));
	}
}
