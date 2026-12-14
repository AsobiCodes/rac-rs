//! [PC] b133 LV1 Enhanced lava (Graphics -> Lava Enhanced, engine lava_option.rs; Lighting Enhanced: it runs in the post chain's
//! Split view: every draw hangs on `lavafx::gpu::wanted` = `splitview::fx`, so the Classic half shows the retail lava.
//! `mid`, gpu/draw/pass_post.rs). Game-neutral: it knows only LAVA BOXES (min x, y, z, max x, y, z; z up; the TOP z is the lava
//! surface) that the frame already holds: the lava oceans of a level whose `Looks::ocean_liquid` is Lava (R&C1 Gaspar), the pack's
//! `haze_lava::set` boxes (R&C2 level 14's sheet, Joba's strips) and the height runs of the water quads `Looks::water_quad_lava` names
//! (R&C2 Snivelak / Tabora's kept grid) (gpu/draw/pass_lava.rs `lava_boxes`), plus the level's `Looks::lava_style`.
//! What it draws (lavafx.wgsl, one full-screen triangle per step scissored to the boxes' screen rect, no scene copy):
//! 1. `fs_surface`: where the pixel's view ray meets a box's top inside the box and the scene there is not in front of that plane
//!    (the half-size linear depth `lin`, four taps blended: soft edges at silhouettes; lava that writes no depth shows its bed behind
//!    the plane, lava that writes it shows the plane itself), the retail lava is replaced (premultiplied over) by the crust look: the
//!    generated tile `lavafx/lavabook.rgba.z` (tools/lavabook/gen.py: heat, crust height, plate id, swirl noise; tileable) flowing
//!    along the style's heading, a domain warp and two scrolled swirl reads for the molten churn, a few plates melting at a time,
//!    heat mapped to emissive colour (bright enough for the bloom), the plates shaded from their height and lit from the cracks below.
//!    It fades back to the retail lava from `FADE_NEAR` to `FAR` from the eye (the retail fog is in the retail colour).
//! 2. `fs_light`: the scene round the lava (rock, the hero, enemies) lit orange from below with a slow flicker: blended as
//!    dst * (1 + L), so textures stay, nothing is lit that is not drawn; the normal from the depth.
//! 3. (`run_parts`, after the fog) embers rising and fading (additive, hot cores the bloom takes) and slow steam wisps
//!    (premultiplied, soft against the depth), all made in the vertex shader from the instance id and the clock: no buffers, no CPU
//!    ([b134 LV5] item 5: on world cells, with the veil).
//! 4. [LV3] (`run_surface`, after the light) floating 3D rocks (lavafx/rocks.rs: 8 chiselled meshes, a lattice that drifts with the
//!    flow, a lifecycle per rock: rise out hot, bob, dip, sink completely, surface elsewhere), instanced from the cell window round
//!    the look point, depth-tested against the scene's full-size depth and their own reversed depth target; the crust plates of
//!    `fs_surface` jostle and sink / melt / re-form per plate on the same clock. Every third ember rises off a hot rock.
//! 5. [b134 LV5] the air over the lava (lavafx/lavaair.wgsl): a soft heat / steam VEIL (`fs_veil`: one quad per box over its
//!    `air.z`-high slab; the optical depth through an exponential layer, integrated in closed form along the view ray, clipped by
//!    the box and the scene; denser over the hot parts of the crust tile, lit from below in the lava's colours; visible from far,
//!    since a grazing ray crosses metres of it), steam WISPS (soft warm puffs rising off the hot parts, on a world-cell window round
//!    the look point) and EMBERS spread by AREA (two world-cell windows, 3 m and 9 m cells: a sea gets as many near the eye as a
//!    pool; the far ones bigger and brighter, seen to ~90 m). A tiny pass first (`fs_boxes`, one texel per box) checks each box
//!    against the retail picture (a 5 x 5 grid of its top projected: the visible taps must be lava-coloured, `lavaish`); a box whose
//!    visible top is not lava (R&C2 level 14: boxes left at walkway / pillar-top height) draws nothing: no surface, light, rocks,
//!    embers, steam (`box_ok`). Amounts: RAC_TUNE `LAVA_EMBERS`, `LAVA_STEAM`, `LAVA_STEAM_H`, `LAVA_WISPS` (1, 1, 3 m, 1).
//! 6. [b137 L3] TOXIC FUMES (lavafx/fumes.rs): a frame with no lava boxes takes the level's sludge boxes (`Looks::terrain_liquid`
//!    Sludge: R&C1 Orxon), all trusted; only the veil (thin, green, in drifting banks: `fume_patch`) and low creeping green wisps are
//!    drawn (uniform `lit.w` = 1, lavaair.wgsl `toxic`), no surface, light, rocks or embers.
//! Everything runs on the fire clock's period (512 s, firefx_clock.rs; the flow moves whole tiles per period), so the loop has no
//! seam and the lava stands still in a pause. No box on screen = no pass (zero cost); Original / Lighting Classic / under water / the
//! warp = never called (the picture before b133). Cost (design, 1280 x 800, lava over the whole screen): two full-rect passes, the
//! surface ~6 texture reads + ~4 depth taps a pixel, the light ~3 depth taps; [b134 LV5] the box check (8 texels x 25 taps), the
//! veil (one quad per box: 4 reads + 1 depth tap a pixel, about one screen of coverage), <= 100 wisps (the only real overdraw) and
//! <= 656 ember quads (a few pixels each); about 0.3-0.6 ms on a Steam Deck class GPU, nothing when no lava is in view.
//! `RAC_LAVALOOK=original` = off.

pub(crate) mod gpu;
pub(crate) mod fumes; // [b137 L3] toxic fumes over the sludge (the air pass's toxic kind)
mod atlas;
pub(super) mod rocks;
#[cfg(test)]
mod tests;

use super::heathaze::View;
use crate::looks::LavaStyle;

/// The most lava boxes a frame draws (the nearest).
pub(super) const MAX_BOX: usize = 6;
/// [b134 LV5] Embers and steam wisps IN ALL (vertex-made, lavafx/lavaair.wgsl `vs_ember` / `vs_wisp`; were 40 / 8 per box): the
/// embers' two cell windows (20 x 20 cells of 3 m, 16 x 16 of 9 m) and the wisps' (10 x 10 cells of 6 m) round the look point.
pub(super) const EMBERS: u32 = 20 * 20 + 16 * 16;
pub(super) const WISPS: u32 = 10 * 10;
/// [b134 LV5] Texels of the box check target (`fs_boxes`: one per box, >= `MAX_BOX`).
pub(super) const OK_TEXELS: u32 = 8;
/// The Enhanced lava fades back to the retail lava between these distances from the eye; boxes farther than `FAR` are not drawn.
#[allow(dead_code)] // the shader holds its own copy (lavafx.wgsl `FADE_NEAR`); the tests check they agree
/// [b134 LV4] was 70 / 160: Snivelak's lava sea, seen from its cliffs 60..150 m away, stayed retail.
pub(super) const FADE_NEAR: f32 = 130.0;
pub(super) const FAR: f32 = 240.0;
/// [b135 L2] The view scale over a lava plane `hv` m below the eye: 1 up to `VS_LOW` m, then + 1 per `VS_PER` m, at most `VS_MAX`
/// (R&C2 Snivelak's sea from its 39 m cliffs: 2.2). The surface's, light's and veil's fade distances, the far crust's plate size,
/// the veil's height and the ember / wisp windows grow with it (lavafx.wgsl `vscale`, the twin over the nearest box = the uniform's
/// first), so a sea seen from a cliff shows the Enhanced look out to the fog instead of a fine speckle that turns retail at 130 m.
/// Low views (level 14's walkways, R&C1 Gaspar) keep 1: their picture is as before.
pub(in crate::viewer) fn view_scale(hv: f32) -> f32 {
	if !hv.is_finite() {
		return 1.0;
	}
	(1.0 + (hv - VS_LOW).max(0.0) / VS_PER).min(VS_MAX)
}
pub(super) const VS_LOW: f32 = 15.0;
pub(super) const VS_PER: f32 = 20.0;
pub(super) const VS_MAX: f32 = 3.0;

/// Closest view depth of a box corner that is projected; a nearer corner makes the rect the whole screen.
const NEAR: f32 = 0.05;

/// One frame's boxes as the shader reads them ((min x, min y, max x, max y), (top, flicker phase, previous slot, trusted)) and the screen rect
/// (x0, y0, x1, y1 pixels, x1 / y1 exclusive).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Plan {
	pub boxes: Vec<[[f32; 4]; 2]>,
	pub rect: [u32; 4],
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
	a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn box_dist(p: [f32; 3], lo: [f32; 3], hi: [f32; 3]) -> f32 {
	let d: [f32; 3] = std::array::from_fn(|i| (lo[i] - p[i]).max(p[i] - hi[i]).max(0.0));
	dot(d, d).sqrt()
}

/// The screen rect (pixels, unclamped) of the box `lo..hi`; None when it lies wholly behind the eye or off screen. A corner nearer
/// than `NEAR` makes it the whole screen (the eye stands in or over the box).
fn screen(v: &View, lo: [f32; 3], hi: [f32; 3]) -> Option<[f32; 4]> {
	let mut r = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
	let mut behind = 0;
	for k in 0..8 {
		let p = [if k & 1 == 0 { lo[0] } else { hi[0] }, if k & 2 == 0 { lo[1] } else { hi[1] }, if k & 4 == 0 { lo[2] } else { hi[2] }];
		let rel = [p[0] - v.eye[0], p[1] - v.eye[1], p[2] - v.eye[2]];
		let z = dot(rel, v.f);
		if z < NEAR {
			behind += 1;
			continue;
		}
		let x = (dot(rel, v.r) / (z * v.tx) * 0.5 + 0.5) * v.w as f32;
		let y = (0.5 - dot(rel, v.u) / (z * v.ty) * 0.5) * v.h as f32;
		r = [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)];
	}
	if behind == 8 {
		return None;
	}
	if behind > 0 {
		return Some([0.0, 0.0, v.w as f32, v.h as f32]);
	}
	(r[2] > 0.0 && r[3] > 0.0 && r[0] < v.w as f32 && r[1] < v.h as f32).then_some(r)
}

/// A stable flicker phase per box (its corner), so a box keeps its flicker from frame to frame. [b135 L] Not from its top: R&C2 level
/// 14's box top follows the sinking / rising lava (rac2 ov_lava.rs), and the phase jumped at each new height.
fn phase(b: &[f32; 6]) -> f32 {
	let h = (b[0].to_bits() ^ b[1].to_bits().rotate_left(11)).wrapping_mul(0x9e37_79b9);
	(h >> 8) as f32 / (1u32 << 24) as f32 * std::f32::consts::TAU
}

/// The frame's plan: the boxes whose top lies below the eye, grown by the light's reach and height, on screen within `FAR`, the
/// nearest `MAX_BOX` (repeats dropped), and their joined screen rect. None = nothing to draw.
pub(super) fn plan(v: &View, boxes: &[[f32; 6]], st: &LavaStyle) -> Option<Plan> {
	plan_t(v, boxes, 0, st)
}

/// [b136 L3] `plan` where the first `trusted` boxes are lava for sure (the pack's declared lava oceans: R&C1 Gaspar): they skip the
/// box check (lavaair.wgsl `fs_boxes`), whose per-frame vote flipped Gaspar's ocean box off for 2..4 frames at a time while the
/// camera moved (user R65: the retail lava flashing between the Enhanced frames). Each plan box carries (top, phase, previous
/// frame's slot or -1 (`link`), 1 = trusted).
pub(super) fn plan_t(v: &View, boxes: &[[f32; 6]], trusted: usize, st: &LavaStyle) -> Option<Plan> {
	let mut on: Vec<(f32, [f32; 6], [f32; 4], bool)> = Vec::new();
	for (i, b) in boxes.iter().enumerate() {
		let top = b[5];
		if ![b[0], b[1], b[3], b[4], top].iter().all(|x| x.is_finite()) || b[3] <= b[0] || b[4] <= b[1] || v.eye[2] <= top + 0.05 {
			continue;
		}
		if on.iter().any(|o| o.1[0] == b[0] && o.1[1] == b[1] && o.1[3] == b[3] && o.1[4] == b[4] && o.1[5] == top) {
			continue;
		}
		let lo = [b[0] - st.reach, b[1] - st.reach, top - 0.2];
		let hi = [b[3] + st.reach, b[4] + st.reach, top + st.height.max(3.0)];
		let d = box_dist(v.eye, lo, hi);
		if d > FAR * view_scale(v.eye[2] - top) {
			continue;
		}
		if let Some(s) = screen(v, lo, hi) {
			on.push((d, *b, s, i < trusted));
		}
	}
	on.sort_by(|a, b| a.0.total_cmp(&b.0));
	on.truncate(MAX_BOX);
	let r = on.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |r, o| [r[0].min(o.2[0]), r[1].min(o.2[1]), r[2].max(o.2[2]), r[3].max(o.2[3])]);
	let c = |x: f32, hi: u32| (x.max(0.0) as u32).min(hi);
	let rect = [c(r[0].floor(), v.w), c(r[1].floor(), v.h), c(r[2].ceil() + 1.0, v.w), c(r[3].ceil() + 1.0, v.h)];
	if on.is_empty() || rect[2] <= rect[0] || rect[3] <= rect[1] {
		return None;
	}
	Some(Plan { boxes: on.iter().map(|o| [[o.1[0], o.1[1], o.1[3], o.1[4]], [o.1[5], phase(&o.1), -1.0, if o.3 { 1.0 } else { 0.0 }]]).collect(), rect })
}

/// [b136 L3] Links each box of plan `p` to the slot of the same box in the previous frame's plan `prev` (same top within `LINK_TOP`
/// and overlapping in plan): the box check keeps its verdict there (lavaair.wgsl `fs_boxes` hysteresis), so a box the check drops
/// stays dropped and a kept one stays kept through a few frames of a different vote; no link = a fresh vote.
pub(super) fn link(prev: &[[[f32; 4]; 2]], p: &mut Plan) {
	let mut used = [false; MAX_BOX];
	for b in p.boxes.iter_mut() {
		b[1][2] = -1.0;
		let hit = prev.iter().take(MAX_BOX).enumerate().find(|(j, q)| {
			!used[*j] && (q[1][0] - b[1][0]).abs() < LINK_TOP && q[0][0] < b[0][2] && b[0][0] < q[0][2] && q[0][1] < b[0][3] && b[0][1] < q[0][3]
		});
		if let Some((j, _)) = hit {
			used[j] = true;
			b[1][2] = j as f32;
		}
	}
}
const LINK_TOP: f32 = 0.5;

/// The shader's uniform (lavafx.wgsl `U`).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct LavaU {
	size: [f32; 4],
	eye: [f32; 4],
	fwd: [f32; 4],
	rgt: [f32; 4],
	up: [f32; 4],
	sty: [f32; 4],
	lit: [f32; 4],
	rock: [f32; 4],
	rock2: [f32; 4],
	/// [b134 LV5] (ember density, veil gain, veil height m, wisp density)
	air: [f32; 4],
	/// [b134 LV5] (wisp alpha gain, -, -, -)
	air2: [f32; 4],
	boxes: [[f32; 4]; 2 * MAX_BOX],
	/// [b157] The shown Snow & sand craters (`with_craters`): row 0 = (count, rim reach in R, -, -), then (x, y, z, R) each.
	crater: [[f32; 4]; 1 + crate::ground_crater::MAX_VISUAL],
}

/// [b134 LV5] The air's amounts for Particles quality `q` (embers and wisps thin out on Low / Medium) and the RAC_TUNE knobs:
/// (ember density, veil gain, veil height, wisp density), (wisp alpha gain, 0, 0, 0).
pub(super) fn air(q: u8) -> ([f32; 4], [f32; 4]) {
	let t = crate::devtune::f32;
	let dens = match q {
		0 | 1 => 0.5,
		2 => 0.75,
		_ => 1.0,
	};
	let e = (dens * t("LAVA_EMBERS", 1.0)).clamp(0.0, 1.0);
	let w = (dens * t("LAVA_WISPS", 1.0)).clamp(0.0, 1.0);
	([e, t("LAVA_STEAM", 1.0).max(0.0), t("LAVA_STEAM_H", 3.0).clamp(0.3, 12.0), w], [t("LAVA_WISPS", 1.0).max(0.0), 0.0, 0.0, 0.0])
}

impl LavaU {
	/// [b134 F1] RV133 A n2: the uniform with no rock window (side 0): `rock_spawn` finds no rock, so every ember rises off the lava
	/// (for a frame whose rocks are not drawn: no rock pipeline).
	/// [b157] The craters the crater mesh shows (groundfx `shown_craters`): inside one (to its rim, crater_shape `RIM_OUT` R) `fs_surface`
	/// keeps only the strict plane test, so a crater floor that is lit to a lava colour is not painted as lava (owner on B156: "lava still
	/// shows when u put the camera up and look down"; the floor sits within LAVA_TOL of Gaspar's ocean plane however shallow it is).
	pub(super) fn with_craters(mut self, craters: &[crate::ground_crater::Crater]) -> LavaU {
		let n = craters.len().min(crate::ground_crater::MAX_VISUAL);
		self.crater[0] = [n as f32, crate::ground_crater::RIM_OUT, 0.0, 0.0];
		for (k, c) in craters.iter().take(n).enumerate() {
			self.crater[1 + k] = [c.at[0], c.at[1], c.at[2], c.r];
		}
		self
	}

	pub(super) fn without_rocks(mut self) -> LavaU {
		self.rock2[0] = 0.0;
		self
	}
}

/// [LV3] The rocks' frame input: the Particles quality (window size, density) and the scene depth's near / far planes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RockIn {
	pub quality: u8,
	pub near: f32,
	pub far: f32,
}

/// The uniform of plan `p` at fire-clock second `secs` (0..512) in view `v` with style `st` and the rocks' input `rk`.
pub(super) fn uniform(v: &View, p: &Plan, secs: f32, st: &LavaStyle, rk: &RockIn) -> LavaU {
	let lat = rocks::lattice(st.tile, st.flow);
	let (side, dens) = rocks::window(rk.quality);
	let base = rocks::window_base(v.eye, v.f, (st.heading.cos(), st.heading.sin()), lat, side, secs);
	let mut u = LavaU {
		size: [v.w as f32, v.h as f32, 1.0 / v.w as f32, 1.0 / v.h as f32],
		eye: [v.eye[0], v.eye[1], v.eye[2], secs],
		fwd: [v.f[0], v.f[1], v.f[2], v.tx],
		rgt: [v.r[0], v.r[1], v.r[2], v.ty],
		up: [v.u[0], v.u[1], v.u[2], p.boxes.len().min(MAX_BOX) as f32],
		sty: [1.0 / st.tile.max(0.5), st.heading.cos(), st.heading.sin(), st.flow as f32 / 512.0],
		lit: [st.reach.max(0.1), st.height.max(0.1), st.light.max(0.0), 0.0],
		rock: [lat.0, lat.1 as f32, base[0] as f32, base[1] as f32],
		rock2: [side as f32, dens, rk.near, rk.far],
		air: air(rk.quality).0,
		air2: air(rk.quality).1,
		boxes: [[0.0; 4]; 2 * MAX_BOX],
		crater: [[0.0; 4]; 1 + crate::ground_crater::MAX_VISUAL],
	};
	for (k, b) in p.boxes.iter().take(MAX_BOX).enumerate() {
		u.boxes[2 * k] = b[0];
		u.boxes[2 * k + 1] = b[1];
	}
	u
}

/// The shader: the surface, light and rocks (lavafx.wgsl) + [b134 LV5] the box check, veil, wisps and embers (lavaair.wgsl).
pub(super) const SHADER: &str = concat!(include_str!("lavafx/lavafx.wgsl"), include_str!("lavafx/lavaair.wgsl"));
