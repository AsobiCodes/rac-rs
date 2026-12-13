//! [PC] perf (build 118 C4): the screen rectangles the water's half-size targets ("water mirror", "water bed") and the
//! "water shade" pass can be cut to (scissor), computed once a frame in `positions` from the water draws' boxes. Exact: every
//! texel / pixel outside a rectangle is never read by `fs_water` (audit in `b118\handoff_C4.md`), so the picture is the same.
//! Conservative everywhere: any unknown (a draw without a box, a box corner behind the camera, a geometric-sea frame, an empty
//! or non-finite rectangle) gives `None` = the full target, as before. `RAC_C4=0`: no scissor anywhere (today's GPU work).
//!
//! Why the rectangles hold (non-geometric frames only; [C] from the shaders, b118 handoff_C4 Stage 2):
//! - fs_water draws only water pixels (it discards the others), and the water pixels of a non-geometric frame are exactly the
//!   pixels the "water positions" pass wrote from the draws' meshes; a mesh lies inside its box, and a box whose corners all
//!   lie in front of the camera projects inside the bounding rectangle of its projected corners (w is affine, so > 0 on the
//!   whole box; a perspective image of a convex set is the convex hull of the corners' images).
//! - The bed is read at the pixel itself, at a refracted pixel that is again a water pixel, or between the two (all inside the
//!   water rectangle: it is convex), with 2 x 2 bilinear taps: + 1 texel.
//! - The mirror is read at uv0 + mirror_push (<= MIRROR_RIM 10 px) + bend + 4 taps (<= 15 px), bilinear (+ 1 texel); bend =
//!   project(p + off) - project(p) with off horizontal, |off| <= `bend_bound`: so uv0 + bend lies in the projection of the
//!   box grown by that bound in x and y (+ the sub-pixel gap between uv0 and project(p)).

use super::{WaterDraw, WaterFx, WaterU};

/// `RAC_C4=0`: no scissor (today's path); default on. Read once.
pub(super) fn enabled() -> bool {
	static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
	*ON.get_or_init(|| !matches!(std::env::var("RAC_C4").as_deref().map(str::trim), Ok("0")))
}

/// The frame's rectangles in screen uv (u0, v0, u1, v1); `None` = the full target.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Rects {
	/// The water pixels (+ `WATER_PX`): the bed and the shade pass.
	pub(super) water: Option<[f32; 4]>,
	/// What the mirror taps can reach (+ `MIRROR_PX`), for every mirror layer.
	pub(super) mirror: Option<[f32; 4]>,
}

/// Full-res pixels round the projected water: the cell rounding of the position target and float slack.
pub(super) const WATER_PX: f32 = 2.0;
/// Full-res pixels round the projected grown boxes for the mirror: WATER_PX + MIRROR_RIM 10 + taps 15 (mr <= (0.5 + 2) * 2 *
/// (1 + FAR_BLUR 2)) + 1 slack.
pub(super) const MIRROR_PX: f32 = WATER_PX + 10.0 + 15.0 + 1.0;
/// Slack factor on the world bend bound (the bound is summed from the shader's own constants; this keeps it safe).
const BEND_SLACK: f32 = 1.25;
/// `COLD_SWELL` of the shader text (shader.rs).
const COLD_SWELL: f32 = 2.2;

/// The ripple trains' slope sum: sum over the 10 trains of amplitude 0.055 * 0.72^k times frequency 1.6 * 1.33^k (~0.729).
pub(super) fn ripple_sum() -> f32 {
	let (mut s, mut a, mut f) = (0.0f32, 0.055f32, 1.6f32);
	for _ in 0..10 {
		s += a * f;
		a *= 0.72;
		f *= 1.33;
	}
	s
}

/// The world bound of the mirror bend's horizontal offset |off| = 0.25 * (1 - 0.6 ds) * |rs + 3 wsd| for a draw (`sea`, `lake`:
/// its kind) under this frame's uniforms `u` (ripples, rings, wakes, churn, swell, waves; b118 handoff_C4 "Bend bound").
pub(super) fn bend_bound(u: &WaterU, sea: bool, lake: bool) -> f32 {
	use super::contacts::RINGS;
	use super::wakes::{CHURN, TRAIL};
	let rr = ripple_sum();
	let count = |n: f32, cap: usize| if n.is_finite() && n > 0.0 { (n.ceil() as usize).min(cap) } else { 0 };
	let rip = std::f32::consts::SQRT_2 * u.look[0].abs() * COLD_SWELL * rr;
	let ring = 1.36 * (0..count(u.rn[0], RINGS)).map(|k| u.rings[2 * k + 1][0].abs()).sum::<f32>();
	let wake = 3.11 * (0..count(u.rn[1], TRAIL)).map(|k| u.trail[2 * k + 1][3].abs()).fold(0.0f32, f32::max);
	let churn = rr * (1.2 * (0..count(u.rn[2], CHURN)).map(|k| u.churn[2 * k + 1][0].abs()).sum::<f32>().max(1.0) + 0.6);
	let swell = if sea { 0.3207 * 1.45 } else { 0.0 };
	let wsd = if (sea || lake) && u.wave[0] > 0.5 { 4.0 * 3.0611 * u.wave[2].abs() } else { 0.0 };
	let l = 0.25 * (rip + ring + wake + churn + swell + wsd);
	l * 1.01 * BEND_SLACK + 0.01
}

/// The screen uv rectangle of box `b` (min x, y, z, max x, y, z) grown by `g` in x and y under `vp` (column-major, as the
/// shader's `project`); `None` when a corner is at or behind the camera plane or the result is not finite.
pub(super) fn project_box(vp: &[[f32; 4]; 4], b: [f32; 6], g: f32) -> Option<[f32; 4]> {
	let mut r = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
	for i in 0..8 {
		let p = [if i & 1 == 0 { b[0] - g } else { b[3] + g }, if i & 2 == 0 { b[1] - g } else { b[4] + g }, if i & 4 == 0 { b[2] } else { b[5] }];
		let c = |row: usize| vp[0][row] * p[0] + vp[1][row] * p[1] + vp[2][row] * p[2] + vp[3][row];
		let w = c(3);
		if !(w > 1e-4) {
			return None;
		}
		let (x, y) = (c(0) / w * 0.5 + 0.5, -c(1) / w * 0.5 + 0.5);
		if !(x.is_finite() && y.is_finite()) {
			return None;
		}
		r = [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)];
	}
	Some(r)
}

fn union(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
	[a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

/// The rectangles from the draws' (box, bend bound) on a `w` x `h` screen; any draw without a box, any failed projection or no
/// draw at all: both full.
pub(super) fn rects_of(vp: &[[f32; 4]; 4], boxes: impl Iterator<Item = (Option<[f32; 6]>, f32)>, (w, h): (f32, f32)) -> Rects {
	let (mut water, mut mirror): (Option<[f32; 4]>, Option<[f32; 4]>) = (None, None);
	for (b, l) in boxes {
		let Some(b) = b else { return Rects::default() };
		let (Some(rw), Some(rm)) = (project_box(vp, b, 0.0), project_box(vp, b, l.max(0.0))) else { return Rects::default() };
		water = Some(water.map_or(rw, |a| union(a, rw)));
		mirror = Some(mirror.map_or(rm, |a| union(a, rm)));
	}
	let grow = |r: Option<[f32; 4]>, px: f32| r.map(|r| [r[0] - px / w, r[1] - px / h, r[2] + px / w, r[3] + px / h]);
	Rects { water: grow(water, WATER_PX), mirror: grow(mirror, MIRROR_PX) }
}

/// This frame's rectangles (`positions`, after the uniforms): full unless the switch is on and the frame has no geometric
/// sea (`geo`: the shore map reads all the bed, the grid moves pixels off their draws).
pub(super) fn rects_for(vp: &[[f32; 4]; 4], draws: &[WaterDraw], u: &WaterU, size: (f32, f32), geo: bool) -> Rects {
	if geo || !enabled() || draws.is_empty() {
		return Rects::default();
	}
	rects_of(vp, draws.iter().map(|d| (d.bounds, bend_bound(u, d.sea(), d.lake()))), size)
}

/// Rectangle `r` (screen uv) as a scissor (x, y, w, h) on a `tw` x `th` target: rounded outward, + `pad` texels each side,
/// clamped; `None` (full) for no rectangle, an empty one or one that is not finite.
pub(super) fn texels(r: Option<[f32; 4]>, (tw, th): (u32, u32), pad: i64) -> Option<[u32; 4]> {
	let r = r?;
	if !r.iter().all(|v| v.is_finite()) || tw == 0 || th == 0 {
		return None;
	}
	let lo = |v: f32, n: u32| ((v as f64 * n as f64).floor() as i64 - pad).clamp(0, n as i64) as u32;
	let hi = |v: f32, n: u32| ((v as f64 * n as f64).ceil() as i64 + pad).clamp(0, n as i64) as u32;
	let (x0, y0, x1, y1) = (lo(r[0], tw), lo(r[1], th), hi(r[2], tw), hi(r[3], th));
	(x1 > x0 && y1 > y0).then_some([x0, y0, x1 - x0, y1 - y0])
}

fn dims(v: &wgpu::TextureView) -> (u32, u32) {
	let s = v.texture().size();
	(s.width, s.height)
}

impl WaterFx {
	/// The scissor of the "water bed" passes on target view `v` (`None` = full).
	pub(in crate::viewer) fn bed_scissor(&self, v: &wgpu::TextureView) -> Option<[u32; 4]> {
		texels(self.scis.water, dims(v), 1)
	}

	/// The scissor of the "water mirror" passes on target view `v` (`None` = full).
	pub(in crate::viewer) fn mirror_scissor(&self, v: &wgpu::TextureView) -> Option<[u32; 4]> {
		texels(self.scis.mirror, dims(v), 1)
	}

	/// The scissor of the "water shade" pass on the post scene `v` (`None` = full).
	pub(super) fn shade_scissor(&self, v: &wgpu::TextureView) -> Option<[u32; 4]> {
		texels(self.scis.water, dims(v), 1)
	}
}

#[cfg(test)]
#[path = "scissor_tests.rs"]
mod tests;
