//! [PC] Dynamic shadows (Split view: hangs on `DrawFrame.sun`, made only under `post_on` = `splitview::fx`) (Pause -> Options -> Graphics -> Dynamic shadows On, with Lighting Enhanced; retail/pcext.rs
//! `graphics`; no retail counterpart). Off, or with Lighting Classic, nothing here runs.
//!
//! - The light: the level's own outdoor light, light row 0 (the pair a hero or moby outside every light zone takes; on all 19
//!   planets that is the sun), its brighter direction. One light for the whole level: following the hero's zone light (a
//!   hangar's lamp is 90 degrees off Veldin's sun) turned every shadow round as he walked through a doorway. Should the row
//!   change while the level runs, the light turns over about three quarters of a second (time based; a big turn also softens
//!   the shadows while it lasts); a new level starts at its light. It is raised to at least `MIN_RISE` above the horizon (a low
//!   key light, Veldin's 20 degrees, threw shadows almost three times an object's height across the whole view). The strength
//!   follows the light's brightness: a level without a real key light (space, ship scenes) gets weak or no shadows. A light
//!   from below the horizon casts none, nor does a level the pack calls sunless (`Looks::sunless`: R&C1's Drek's fleet).
//! - Three cascades (view depth up to 12, 36 and 110 world units), 2048 x 2048 each, every one fitted to the bounding sphere of
//!   its slice of the view (the same size whatever way the camera turns) and moved in whole texels (no shimmer while the camera
//!   moves). Each reaches 200 units towards the light, so buildings behind the camera still shade the ground in front of it.
//! - Casters: the static world (terrain fragments and ties with the LOD mesh the frame drew them with, so a surface never
//!   shadows itself through a coarser copy of its own mesh; undrawn ones with the full mesh; the merged world) culled per cascade by their
//!   bounding spheres, and every moby of this frame (the props batch as `vs_props` poses it, the hero, debris and the clipped
//!   props, and the mobys retail's draw culled for the game camera alone: `gpuskin::KIND_CAST`, so a caster beside or behind the
//!   view keeps its shadow; not see-through shells such as blast domes and glows, nor a moby faded below alpha 0x60, nor a slot
//!   drawn additively). Depth, cut by texel alpha where the main pass cuts (shrubs, terrain below 96/128, ties below 64/128: a
//!   see-through overlay casts nothing; mobys below 96/128 of texel x draw alpha, propcut.rs), both faces, slope-scaled depth
//!   bias; one multi-draw per batch per cascade.
//! - Receivers (viewer.rs SHADER `sun_occ`): every opaque world, shrub, terrain and moby fragment, 4x4 hardware PCF, the light's
//!   offset by 2 texels against acne. Baked world colours already hold 2002's painted shadows, so a fragment darkens by
//!   STRENGTH x how lit its baked colour is (a painted shadow takes no second one); a moby keeps its ambient and loses its
//!   directional light. The retail shadow volumes (shadowvol.rs) are not drawn while this runs (no double shadows).

use super::*;

mod diag;
mod props;
mod propcut;
mod small;
pub(super) mod bounds;
pub(super) mod walls;
mod view;
mod grow;
pub(super) mod omni;
pub(super) mod omni_mom;
pub(super) mod tiles;
#[cfg(test)]
mod omni_msm;

pub const CASCADES: usize = 3;
/// Shadow map size per cascade (the allocation; Low and Medium draw into the corner of it, see `Quality`).
pub(super) const RES: u32 = 2048;
/// Far end of each cascade (view depth, world units) at High.
const SPLITS: [f32; CASCADES] = [12.0, 36.0, 110.0];

/// Graphics -> Dynamic shadows Low / Medium / High: what the level costs the GPU. High is the whole map (`RES`, three cascades
/// out to `SPLITS`, 4x4 hardware PCF taps) = the picture before the levels existed. Low and Medium render into the corner
/// `res` x `res` of the same map (the receivers scale their map uv by `res / RES`, `write_uniforms`), so a change of level
/// needs no new texture or bind group; a smaller map also means fewer casters (the cascades reach less far), fewer cascades
/// (Low: two, the third is not drawn or read) and a smaller PCF kernel (`pcf` x `pcf` compare taps per receiver pixel).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality {
	/// Texels per cascade side actually drawn and read.
	pub res: u32,
	/// Cascades drawn and read (the last one fades out at its rim).
	pub cascades: usize,
	pub splits: [f32; CASCADES],
	/// PCF kernel side (taps = pcf^2).
	pub pcf: u32,
}

/// The shadow settings of a Graphics level (`Graphics::shadows_q`: 1 Low, 2 Medium, anything else High).
pub const fn quality(level: u8) -> Quality {
	match level {
		1 => Quality { res: 1024, cascades: 2, splits: [16.0, 56.0, 56.0], pcf: 2 },
		2 => Quality { res: 1536, cascades: 3, splits: [12.0, 36.0, 80.0], pcf: 3 },
		_ => Quality { res: RES, cascades: CASCADES, splits: SPLITS, pcf: 4 },
	}
}
/// How far each cascade reaches towards the light beyond its sphere (world units).
const REACH: f32 = 200.0;
/// The darkest a fully lit surface gets in a shadow (fraction of its light removed).
const STRENGTH: f32 = 0.6;
/// The lowest the light may stand (sine of its elevation, 35 degrees): a lower key light keeps its compass heading but is raised.
const MIN_RISE: f32 = 0.5736;
/// Time constant of the light's turn towards a new zone's (seconds).
const TURN_TAU: f32 = 0.25;

/// [PC] The bind groups of every shadow pipeline (one layout prefix for all, `SunShadow::new`): the scene's texture array (None in
/// the layout without bindless), the view's uniform, the posed props. The array stays bound and valid across the pipeline changes
/// and the per-view uniform rebinds of a pass (wgpu re-flushes groups from the changed index up), so wgpu walks its `TEX_CAP` views
/// once a pass instead of at every texel-alpha run of every face (FIRE_CPU_HANDOFF.md: ~31 us a flush, 5.8 ms a 4-fire frame).
pub(super) const G_ARR: u32 = 0;
pub(super) const G_SU: u32 = 1;
pub(super) const G_SKIN: u32 = 2;

/// The cascade uniform (`grow::uniform`) and `sh_grow`, the head of both shader modules (`SUN_SHADER`, `shrub_shader`).
macro_rules! su_wgsl {
	() => {
		r#"
struct SU { vp: mat4x4<f32>, grow: vec4<f32> };
@group(1) @binding(0) var<uniform> su: SU;

// [PC] lane nsun: a moby or shrub vertex at clip position `c` moved `su.grow.x` world units along its normal `n`, across the light
// only (the depth stays), so a thin caster keeps a shadow wider than the far cascades' texels (sunshadow/grow.rs).
fn sh_grow(c: vec4<f32>, n: vec3<f32>) -> vec4<f32> {
	let l = dot(n, n);
	if (su.grow.x <= 0.0 || l < 1e-20) { return c; }
	let d = (su.vp * vec4<f32>(n * (su.grow.x * inverseSqrt(l)), 0.0)).xy;
	return vec4<f32>(c.xy + d * c.w, c.zw);
}
"#
	};
}

const SUN_SHADER: &str = concat!(
	su_wgsl!(),
	r#"
@vertex fn vs_sh(@location(0) p: vec3<f32>) -> @builtin(position) vec4<f32> {
	return su.vp * vec4<f32>(p, 1.0);
}

// vs_props' placement (viewer.rs SHADER), position only; a hidden or faded slot casts nothing. Kind 4 (`gpuskin::KIND_CAST`):
// a moby the game camera alone culled, placed as a prop (kind 1) and drawn by this pass only.
struct PropInst { m0: vec4<f32>, m1: vec4<f32>, m2: vec4<f32>, m3: vec4<f32>, light: vec4<f32>, tint: vec4<f32>, ptint: vec4<f32>, a: vec4<f32>, k: vec4<u32> };
@group(2) @binding(0) var<storage, read> insts: array<PropInst>;
@group(2) @binding(1) var<storage, read> poses: array<f32>;

// The draw alpha of a slot (`moby_alpha` in viewer.rs).
fn sh_alpha(s: PropInst) -> f32 {
	return 128.0 - round(abs(s.a.y - floor(s.a.y + 0.5)) * 512.0);
}

@vertex fn vs_sh_props(@location(0) p: vec3<f32>, @location(2) n: vec3<f32>, @location(5) sj: vec2<u32>) -> @builtin(position) vec4<f32> {
	return sh_place(p, n, sj);
}

// The clip position of a props vertex (also `vs_sh_props_cut`, sunshadow/propcut.rs), widened along its normal (`sh_grow`; the
// normal placed as `vs_props_pose` places it).
fn sh_place(p: vec3<f32>, n: vec3<f32>, sj: vec2<u32>) -> vec4<f32> {
	let s = insts[sj.x];
	let j = sj.y;
	let kind = s.k.x & 0xffu;
	var q = p;
	var nn = n;
	if (j < s.k.w) {
		let b = (s.k.z + j) * 6u;
		q = vec3<f32>(poses[b], poses[b + 1u], poses[b + 2u]);
		nn = vec3<f32>(poses[b + 3u], poses[b + 4u], poses[b + 5u]);
	}
	// A faded moby (draw alpha below 0x60, `moby_alpha` in viewer.rs: an explosion or glow fading out) casts nothing.
	let alpha = sh_alpha(s);
	if ((kind == 1u || kind == 2u || kind == 4u) && (s.k.x & 0x100u) == 0u && alpha >= 96.0) {
		var pos = q + s.m3.xyz;
		var nrm = nn;
		if (kind != 2u) {
			let a = q * s.a.x;
			pos = s.m0.xyz * a.x + s.m1.xyz * a.y + s.m2.xyz * a.z + s.m3.xyz;
			nrm = s.m0.xyz * nn.x + s.m1.xyz * nn.y + s.m2.xyz * nn.z;
		}
		return sh_grow(su.vp * vec4<f32>(pos, 1.0), nrm);
	}
	return vec4<f32>(0.0, 0.0, -2.0, 1.0);
}
"#
);

/// Shrubs, terrain and ties cast with their texel alpha: the bindless texture array (bindless.rs), slot in the low 16 bits of
/// the first instance (`bindless::first_instance`). A shrub texel below alpha 0x30 / 0x80 casts nothing (the leaves' holes); a
/// terrain texel below 0x60 and a tie texel below 0x40 neither, the alphas from which the main pass writes depth (`fs_tfrag`,
/// `fs_tie`): a see-through overlay (a sand patch laid over the ground, its outside clear) shadowed the ground right under it
/// in a fine ripple and cut other shadows off at its invisible edge.
fn shrub_shader() -> String {
	format!(
		r#"enable wgpu_binding_array;
{su}
@group(0) @binding(0) var texs: binding_array<texture_2d<f32>, {cap}>;
@group(0) @binding(1) var samp: sampler;
struct SOut {{ @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) @interpolate(flat) ti: u32 }};

@vertex fn vs_sh_shrub(@location(0) p: vec3<f32>, @location(1) uv: vec2<f32>, @builtin(instance_index) inst: u32) -> SOut {{
	var o: SOut;
	o.pos = su.vp * vec4<f32>(p, 1.0);
	o.uv = uv;
	o.ti = inst & 0xffffu;
	return o;
}}

// [PC] lane nsun: `vs_sh_shrub` widened along the vertex normal (`sh_grow`): shrubs and the world-space mobys.
@vertex fn vs_sh_grow(@location(0) p: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) n: vec3<f32>, @builtin(instance_index) inst: u32) -> SOut {{
	var o: SOut;
	o.pos = sh_grow(su.vp * vec4<f32>(p, 1.0), n);
	o.uv = uv;
	o.ti = inst & 0xffffu;
	return o;
}}

@fragment fn fs_sh_shrub(i: SOut) {{
	if (textureSampleLevel(texs[i.ti], samp, i.uv, 0.0).a < 0.375) {{ discard; }}
}}

@fragment fn fs_sh_tfrag(i: SOut) {{
	if (textureSampleLevel(texs[i.ti], samp, i.uv, 0.0).a * 128.0 < 95.5) {{ discard; }}
}}

@fragment fn fs_sh_tie(i: SOut) {{
	if (textureSampleLevel(texs[i.ti], samp, i.uv, 0.0).a * 128.0 < 63.5) {{ discard; }}
}}
"#,
		su = su_wgsl!(),
		cap = super::bindless::TEX_CAP
	)
}

/// One cascade: its light view-projection and the light-space box it covers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cascade {
	pub vp: [[f32; 4]; 4],
	/// World units per shadow texel.
	pub texel: f32,
	/// Light basis (right, up, travel direction) and the box: x, y within `r` of (cx, cy), z (along the light) in zmin..zmax.
	basis: [[f32; 3]; 3],
	c: [f32; 2],
	r: f32,
	z: [f32; 2],
	/// [PC] lane dlit: a point light's cube face (omni.rs `face`): the light's position; then `r` is the face's projection scale and
	/// `z` (near, far). None: a sun cascade.
	eye: Option<[f32; 3]>,
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
	a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm3(v: [f32; 3]) -> [f32; 3] {
	let l = dot3(v, v).sqrt().max(1e-9);
	[v[0] / l, v[1] / l, v[2] / l]
}

/// Bounding sphere of the view slice `near..far`: (distance of its centre from the camera along the view axis, radius). The centre is
/// where the near and far corners are equally far (k = corner spread^2).
fn slice_sphere(tan_half: f32, aspect: f32, near: f32, far: f32) -> (f32, f32) {
	let k = tan_half * tan_half * (1.0 + aspect * aspect);
	let t = ((far + near) * (1.0 + k) / 2.0).min(far);
	let r = ((far - t) * (far - t) + far * far * k).sqrt().max(((t - near) * (t - near) + near * near * k).sqrt());
	(t, r)
}

/// How far from the camera the centre of a caster sphere of radius `rho` can still be and have geometry that enters a cascade box of
/// quality `q` (the props batch goes into every cascade whole and the GPU clips it to the box; `Cascade::touches` is the exact test of
/// that box), whatever the light's direction: the cascade box is the slice sphere's square (+- `r` plus a texel's snap sideways) and reaches `REACH`
/// towards the light, so its points lie within `sqrt(2 (r + texel)^2 + (r + REACH)^2)` of the sphere's centre, which is `t` from the camera;
/// a sphere reaches `rho` further. Used to skip posing casters that no cascade can take (viewer/handler/frame_props.rs).
pub fn cast_reach(q: Quality, tan_half: f32, aspect: f32, rho: f32) -> f32 {
	let mut near = RETAIL_NEAR;
	let mut reach = 0.0f32;
	for &far in &q.splits[..q.cascades.min(CASCADES)] {
		let (t, r) = slice_sphere(tan_half, aspect, near, far);
		let texel = 2.0 * r / q.res as f32;
		let (side, depth) = (r + texel + rho, r + REACH + rho);
		reach = reach.max(t + (2.0 * side * side + depth * depth).sqrt());
		near = far;
	}
	reach
}

impl Cascade {
	/// The cascade for the view slice `near..far` of a camera at `pos` looking along `fwd` (vertical half-angle tangent
	/// `tan_half`, `aspect` width / height), lit along `dir` (the light's travel direction), on a `res`-texel map.
	pub(super) fn fit(pos: [f32; 3], fwd: [f32; 3], tan_half: f32, aspect: f32, near: f32, far: f32, dir: [f32; 3], res: u32) -> Cascade {
		let (t, r) = slice_sphere(tan_half, aspect, near, far);
		let centre = [pos[0] + fwd[0] * t, pos[1] + fwd[1] * t, pos[2] + fwd[2] * t];
		let d = norm3(dir);
		let up_ref = if d[2].abs() < 0.99 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
		let right = norm3([d[1] * up_ref[2] - d[2] * up_ref[1], d[2] * up_ref[0] - d[0] * up_ref[2], d[0] * up_ref[1] - d[1] * up_ref[0]]);
		let up = [right[1] * d[2] - right[2] * d[1], right[2] * d[0] - right[0] * d[2], right[0] * d[1] - right[1] * d[0]];
		// Whole texels only: the map slides under the world instead of resampling it.
		let texel = 2.0 * r / res as f32;
		let snap = |v: f32| (v / texel).floor() * texel;
		let (cx, cy, cz) = (snap(dot3(centre, right)), snap(dot3(centre, up)), dot3(centre, d));
		let (zmin, zmax) = (cz - r - REACH, cz + r);
		let zr = zmax - zmin;
		let vp = [
			[right[0] / r, up[0] / r, d[0] / zr, 0.0],
			[right[1] / r, up[1] / r, d[1] / zr, 0.0],
			[right[2] / r, up[2] / r, d[2] / zr, 0.0],
			[-cx / r, -cy / r, -zmin / zr, 1.0],
		];
		Cascade { vp, texel, basis: [right, up, d], c: [cx, cy], r, z: [zmin, zmax], eye: None }
	}

	/// Whether a sphere can cast into the cascade.
	pub fn touches(&self, centre: [f32; 3], radius: f32) -> bool {
		if let Some(p) = self.eye {
			return omni::face_touches(self, p, centre, radius);
		}
		let [right, up, d] = self.basis;
		(dot3(centre, right) - self.c[0]).abs() <= self.r + radius && (dot3(centre, up) - self.c[1]).abs() <= self.r + radius && {
			let z = dot3(centre, d);
			z >= self.z[0] - radius && z <= self.z[1] + radius
		}
	}
}

/// Whether the sun shadow pass runs: `post_on` = the Enhanced passes of this frame (`splitview::fx(enhanced && modern_ok)`), Dynamic
/// shadows on, no warp, no ship fight, not a level without a sun (`sunless`: `Looks::sunless` of the loaded level). The one test of
/// `Gpu::prepare` and of the props phase (handler/sun_gate.rs).
pub fn casts(post_on: bool, shadows: bool, warp_shown: bool, ship_fight: bool, sunless: bool) -> bool {
	post_on && shadows && !warp_shown && !ship_fight && !sunless &&!crate::viewer::pipe_guard::off(crate::viewer::pipe_guard::Effect::SunShadow) // [PC] pipe_guard.rs: a refused shadow map draws no cascades
}

/// The cascades of quality `q` for `cam` (`aspect` = width / height), lit along `dir`.
pub fn fit_all(cam: &Camera, aspect: f32, dir: [f32; 3], q: Quality) -> [Cascade; CASCADES] {
	let fwd = forward(cam);
	let mut near = RETAIL_NEAR;
	q.splits.map(|far| {
		let c = Cascade::fit(cam.pos, fwd, cam.tan_half, aspect, near, far, dir, q.res);
		near = far;
		c
	})
}

/// This frame's light: travel direction, strength (0..STRENGTH) and the cascades.
pub(super) struct SunFrame {
	pub dir: [f32; 3],
	pub strength: f32,
	pub cascades: [Cascade; CASCADES],
	pub q: Quality,
	/// RAC_SUN_FRUSTUM: the view pyramid casters are tested against (view.rs); None = off.
	pub view: Option<view::View>,
	/// None: everything casts. Some: `Looks::sun_mobys_only`, only these prop slots (retail's shadow casters this field,
	/// shadowvol.rs `ShadowPipes::casters`) and the marker cast; no terrain, ties, shrubs, world batch, clipped props or debris.
	pub casters: Option<props::SlotSet>, // [PC] b106 FPS1 (RV1-F1): a bit set (props.rs `SlotSet`), built once per frame
	/// [PC] b103 W: with `casters`, the ties and mobys up to these radii cast too (`Looks::sun_small_casters`).
	pub small: Option<crate::looks::SmallCasters>,
	/// [PC] b103 W6: with `small`, a tie whose box bottom lies above this height casts nothing (small.rs `tie_over`): the eased
	/// camera height + `SmallCasters::roof`. None: no such rule.
	pub roof_z: Option<f32>,
}

/// Writes this frame's shadow uniforms (`Uniforms::sun_*`): cascade matrices, (dir, strength), per cascade the receiver depth
/// bias (one texel's worth of depth) and map size, texel sizes. None leaves them zero: the shaders skip every shadow read.
pub(super) fn write_uniforms(u: &mut Uniforms, f: Option<&SunFrame>) {
	let Some(f) = f else { return };
	u.sun_vp = f.cascades.map(|c| c.vp);
	u.sun = [f.dir[0], f.dir[1], f.dir[2], f.strength];
	let c = &f.cascades;
	let bias = |k: usize| c[k].texel / (c[k].z[1] - c[k].z[0]);
	u.sun_bias = [bias(0), bias(1), bias(2), RES as f32];
	u.sun_texel = [c[0].texel, c[1].texel, c[2].texel, 0.0];
	// Receivers: PCF kernel side, map uv scale (the drawn corner of the map; 1.0 at High), cascades read.
	// [PC] build 118 C3: + 0.5 = the receivers take the min / max tile test (tiles.rs `write_flag`).
	u.sun_q = [f.q.pcf as f32, f.q.res as f32 / RES as f32, tiles::write_flag(f.q.cascades, tiles::ready()), 0.0];
}

/// The key light of a blended light pair: rows as `Gpu::light_rows` gives them (colour A + wrap, to-light A, colour B + wrap,
/// to-light B), slots `a` / `b` mixed by `t` as `slot_blend` does. Returns (travel direction, brightness), None without a lit
/// direction.
pub(super) fn key_light(rows: &[[[f32; 4]; 4]; 16], a: usize, b: usize, t: f32) -> Option<([f32; 3], f32)> {
	let (ra, rb) = (rows[a.min(15)], rows[b.min(15)]);
	let mix = |x: [f32; 4], y: [f32; 4]| [0, 1, 2, 3].map(|k| x[k] + (y[k] - x[k]) * t);
	let luma = |c: [f32; 4]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
	let pairs = [(mix(ra[0], rb[0]), mix(ra[1], rb[1])), (mix(ra[2], rb[2]), mix(ra[3], rb[3]))];
	pairs
		.into_iter()
		.filter(|(_, to)| dot3([to[0], to[1], to[2]], [to[0], to[1], to[2]]) > 1e-6)
		.map(|(c, to)| (norm3([-to[0], -to[1], -to[2]]), luma(c)))
		.max_by(|x, y| x.1.total_cmp(&y.1))
}

/// Shadow strength for a key light of brightness `luma` travelling along `dir`: none from below the horizon or for a dim light.
pub(super) fn strength(dir: [f32; 3], luma: f32) -> f32 {
	let down = (-dir[2]).clamp(0.0, 1.0);
	let lit = ((luma - 0.1) / 0.4).clamp(0.0, 1.0);
	STRENGTH * lit * (down / 0.15).min(1.0)
}

/// A light travelling along `d` raised to at least `MIN_RISE` above the horizon, compass heading kept (a light from below the
/// horizon, or straight down, is left as it is).
pub(super) fn raise(d: [f32; 3]) -> [f32; 3] {
	raise_to(d, MIN_RISE)
}

/// [PC] b103 W2: `raise` to at least `min` (sine of the elevation; never under `MIN_RISE`, never over 0.999): `Looks::sun_min_rise`.
pub(super) fn raise_to(d: [f32; 3], min: f32) -> [f32; 3] {
	let min = if min.is_finite() { min.clamp(MIN_RISE, 0.999) } else { MIN_RISE };
	let down = -d[2];
	let h = (d[0] * d[0] + d[1] * d[1]).sqrt();
	if down <= 0.0 || down >= min || h < 1e-6 {
		return d;
	}
	let k = (1.0 - min * min).sqrt() / h;
	[d[0] * k, d[1] * k, -min]
}

/// Turns unit vector `a` towards unit vector `b` by the fraction `k` of the angle between them (along the great circle; through
/// straight down when they are opposite).
pub(super) fn turn(a: [f32; 3], b: [f32; 3], k: f32) -> [f32; 3] {
	let c = dot3(a, b).clamp(-1.0, 1.0);
	if c > 0.99999 {
		return b;
	}
	if c < -0.999 {
		let mid = turn(a, [0.0, 0.0, -1.0], 0.999);
		return turn(mid, b, (2.0 * k - 1.0).max(0.0));
	}
	let th = c.acos();
	let (wa, wb) = (((1.0 - k) * th).sin(), (k * th).sin());
	norm3([0, 1, 2].map(|i| a[i] * wa + b[i] * wb))
}

/// A batch the shadow pass draws: which buffers, which pipeline.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Src {
	World,
	Tfrags,
	Ties,
	Props,
	Marker,
	Clip,
	Debris,
	Shrubs,
	/// Terrain, ties and shrubs whose texture never goes below the cut: the depth-only pipeline (`plain_ok`).
	TfragsPlain,
	TiesPlain,
	ShrubsPlain,
	/// [b137 E] The world batch on an objects level: its wall faces only (`vs_sh_wall`), no roofs / floors.
	WorldWalls,
	/// [PC] lane nsun: the moby draws whose texture goes below the cut (propcut.rs); `Props`, `Clip` and `Debris` cast depth-only.
	PropsCut,
	ClipCut,
	DebrisCut,
}

impl Src {
	/// [probe] The batch's name in the RAC_GPU_PASSES lap rows.
	fn name(self) -> &'static str {
		match self {
			Src::World => "world",
			Src::WorldWalls => "world_walls",
			Src::Tfrags => "tfrags",
			Src::Ties => "ties",
			Src::Props => "props",
			Src::Marker => "marker",
			Src::Clip => "clip",
			Src::Debris => "debris",
			Src::Shrubs => "shrubs",
			Src::TfragsPlain => "tfrags_plain",
			Src::TiesPlain => "ties_plain",
			Src::ShrubsPlain => "shrubs_plain",
			Src::PropsCut => "props_cut",
			Src::ClipCut => "clip_cut",
			Src::DebrisCut => "debris_cut",
		}
	}
}

/// The smallest texel alpha (texture value, 0..255) at which a caster of each kind still casts: the cuts of `shrub_shader`
/// (terrain: alpha x 128 >= 95.5, tie: >= 63.5, shrub: >= 0.375) rounded up to whole texture values. A slot whose smallest
/// texel (`Scene::sun_alpha`) is at least this never discards, so its draws need no alpha test.
const TFRAG_OPAQUE: u8 = 191;
const TIE_OPAQUE: u8 = 127;
const SHRUB_OPAQUE: u8 = 96;

/// The draw lists of `SunShadow::lists` and the vectors it builds them from.
#[derive(Default)]
struct Scratch {
	/// Indirect-draw arguments, and the runs over them (cascade, batch, byte offset of the first argument, number of draws).
	args: Vec<[u32; 5]>,
	runs: Vec<(usize, Src, u64, u32)>,
	/// One batch's draws that keep the alpha test / that cast depth-only (`(first index, index count, slot word)`).
	cut_l: Vec<(u32, u32, u32)>,
	plain_l: Vec<(u32, u32, u32)>,
	/// `props::draws`: the slots' index runs, and the merged draws.
	props_runs: Vec<(u32, u32, u32)>,
	props_out: Vec<(u32, u32, u32)>,
}

pub struct SunShadow {
	/// [PC] lane dlit: the fire / weapon lights' cube shadows (omni.rs), drawn with these pipelines into the map's last layer.
	pub(super) omni: omni::Omni,
	/// [PC] build 118 C3: the cascades' dilated min / max depth tiles (tiles.rs), group 0 binding `tiles::BINDING`.
	tiles: tiles::SunTiles,
	tex: wgpu::Texture,
	layers: [wgpu::TextureView; CASCADES],
	/// The whole array, sampled by the world shaders (bound in the level's group 0 with `cmp`).
	pub array: wgpu::TextureView,
	pub cmp: wgpu::Sampler,
	ubuf: [wgpu::Buffer; CASCADES],
	ubind: [wgpu::BindGroup; CASCADES],
	pipeline: wgpu::RenderPipeline,
	pipeline_props: Option<wgpu::RenderPipeline>,
	/// Texel-alpha casters (`shrub_shader`): shrubs, terrain, ties.
	pipeline_shrub: Option<wgpu::RenderPipeline>,
	pipeline_tfrag: Option<wgpu::RenderPipeline>,
	pipeline_tie: Option<wgpu::RenderPipeline>,
	/// [PC] lane v042_shadow: the texel-alpha casters' own vertex entry (`vs_sh_shrub`) without a fragment stage, for the draws
	/// whose texture never goes below the cut (`Scene::sun_alpha`): the depth is the alpha-tested pipelines' by construction.
	pipeline_plain: Option<wgpu::RenderPipeline>,
	/// [PC] lane nsun: shrubs and the world-space mobys (CPU-posed props, clipped props, debris) widened along their normals
	/// (`vs_sh_grow`, sunshadow/grow.rs): depth only, and the mobys' texel-alpha casts (`fs_sh_tfrag`).
	pipeline_plain_grow: Option<wgpu::RenderPipeline>,
	pipeline_moby_tcut: Option<wgpu::RenderPipeline>,
	/// [PC] lane nsun: the posed props by texel alpha (propcut.rs); needs both the props' storage group and the texture array.
	pipeline_props_cut: Option<wgpu::RenderPipeline>,
	/// [PC] `G_ARR` of a pass whose scene has no texture array (`Scene::sun_tex` None; the texel-alpha runs are skipped then): one 1 x 1
	/// texture in every slot, never sampled. None without bindless (no array in the layouts).
	arr_fill: Option<wgpu::BindGroup>,
	/// Per-frame draw-list buffers, kept between frames (no allocation per cascade).
	scratch: Scratch,
	indirect: Option<wgpu::Buffer>,
	cap: usize,
	/// The eased key light (direction before `raise`, strength) and the scene it belongs to (a new level snaps), and when it
	/// was last eased.
	dir: Option<([f32; 3], f32)>,
	scene_id: usize,
	/// [PC] b103 W2: the light's lowest elevation (sine) of the last `frame` (`Looks::sun_min_rise`), for `settled_cascades`.
	rise: f32,
	/// [PC] b103 W6: the eased camera height of the overhead rule (small.rs `ease_ref`) and the scene it belongs to.
	roof_ref: Option<(f32, usize)>,
	last: Option<std::time::Instant>,
	/// [PC] Group 0 binding 3 of the mirrors, previews and bed: the fog's no-Z texel buffer of size 0 (volfog/soft.rs `off_buffer`).
	soft_off: wgpu::Buffer,
}

impl SunShadow {
	/// `skin_layout`: the GPU-posed props' storage group (None: CPU posing); `array_layout`: the bindless texture array's
	/// layout when draws can carry their slot in the first instance (None: shrubs cast nothing, terrain and ties cast whole).
	pub(super) fn new(device: &wgpu::Device, skin_layout: Option<&wgpu::BindGroupLayout>, array_layout: Option<&wgpu::BindGroupLayout>) -> SunShadow {
		// [PC] The map's out-of-memory is caught here (pipe_guard.rs): the effect goes off and a 1 x 1 map stands in, so the views the
		// uniform bind groups and the mirrors take stay valid (nothing draws into it while the effect is off).
		let make_map = |res: u32| {
			device.create_texture(&wgpu::TextureDescriptor {
				label: Some("sun shadow map"),
				size: wgpu::Extent3d { width: res, height: res, depth_or_array_layers: CASCADES as u32 + 1 },
				mip_level_count: 1,
				sample_count: 1,
				dimension: wgpu::TextureDimension::D2,
				format: wgpu::TextureFormat::Depth32Float,
				usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
				view_formats: &[],
			})
		};
		let scope = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
		let tex = make_map(RES);
		let tex = match pollster::block_on(scope.pop()) {
			None => tex,
			Some(e) => {
				super::pipe_guard::refuse(super::pipe_guard::Effect::SunShadow, &e.to_string());
				make_map(1)
			}
		};
		let layers = std::array::from_fn(|k| tex.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2), base_array_layer: k as u32, array_layer_count: Some(1), ..Default::default() }));
		// [PC] lane dlit: layer CASCADES = the point lights' shadow atlas (omni.rs), read by flitshadow.wgsl through the same array.
		let atlas = tex.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2), base_array_layer: CASCADES as u32, array_layer_count: Some(1), ..Default::default() });
		let array = tex.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
		let cmp = device.create_sampler(&wgpu::SamplerDescriptor {
			label: Some("sun shadow compare"),
			mag_filter: wgpu::FilterMode::Linear,
			min_filter: wgpu::FilterMode::Linear,
			compare: Some(wgpu::CompareFunction::LessEqual),
			..Default::default()
		});
		let ulayout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
			label: Some("sun shadow uniforms"),
			entries: &[wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None }],
		});
		let ubuf: [wgpu::Buffer; CASCADES] = std::array::from_fn(|_| device.create_buffer(&wgpu::BufferDescriptor { label: Some("sun shadow cascade"), size: grow::SU_BYTES, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }));
		let ubind = std::array::from_fn(|k| device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("sun shadow cascade"), layout: &ulayout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: ubuf[k].as_entire_binding() }] }));
		let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("sun shadow"), source: wgpu::ShaderSource::Wgsl(crate::devtune::wgsl("sun shadow", SUN_SHADER.into())) });
		let vertex = wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &wgpu::vertex_attr_array![0 => Float32x3] };
		// Position, uv and normal (`sh_grow`) of a `Vertex`.
		let vun = wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x3] };
		let sj = wgpu::VertexBufferLayout { array_stride: 8, step_mode: wgpu::VertexStepMode::Vertex, attributes: &wgpu::vertex_attr_array![5 => Uint32x2] };
		let make = |layouts: &[Option<&wgpu::BindGroupLayout>], entry: &str, buffers: &[Option<wgpu::VertexBufferLayout>]| {
			let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("sun shadow"), bind_group_layouts: layouts, immediate_size: 0 });
			device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
				label: Some(entry),
				layout: Some(&pl),
				vertex: wgpu::VertexState { module: &shader, entry_point: Some(entry), compilation_options: Default::default(), buffers },
				fragment: None,
				primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
				depth_stencil: Some(wgpu::DepthStencilState {
					format: wgpu::TextureFormat::Depth32Float,
					depth_write_enabled: Some(true),
					depth_compare: Some(wgpu::CompareFunction::Less),
					stencil: Default::default(),
					bias: wgpu::DepthBiasState { constant: 0, slope_scale: 1.5, clamp: 0.0 },
				}),
				multisample: Default::default(),
				multiview_mask: None,
				cache: None,
			})
		};
		// Every pipeline: groups `G_ARR`, `G_SU` (+ `G_SKIN` with the posed props), the array in the layout also where the shader
		// does not read it (the depth-only ones), so no pipeline change of a pass invalidates it.
		let pipeline = make(&[array_layout, Some(&ulayout)], "vs_sh", &[Some(vertex.clone())]);
		let pipeline_props = skin_layout.map(|sl| make(&[array_layout, Some(&ulayout), Some(sl)], "vs_sh_props", &[Some(vun.clone()), Some(sj)]));
		// The texel-alpha module's pipelines: `vs` its vertex entry (`vs_sh_shrub`, or `vs_sh_grow` with the normal), `fs` the cut
		// (None: depth only; the vertex entries do not touch the array).
		let cut = array_layout.map(|al| {
			let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("sun shadow texel alpha"), source: wgpu::ShaderSource::Wgsl(crate::devtune::wgsl("sun shadow texel alpha", shrub_shader().into())) });
			let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("sun shadow texel alpha"), bind_group_layouts: &[Some(al), Some(&ulayout)], immediate_size: 0 });
			(module, pl)
		});
		let make_cut = |vs: &str, fs: Option<&str>| cut.as_ref().map(|(module, pl)| {
			device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
				label: Some(fs.unwrap_or("vs_sh_shrub depth only")),
				layout: Some(pl),
				vertex: wgpu::VertexState { module, entry_point: Some(vs), compilation_options: Default::default(), buffers: &[Some(vun.clone())] },
				fragment: fs.map(|fs| wgpu::FragmentState { module, entry_point: Some(fs), compilation_options: Default::default(), targets: &[] }),
				primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
				depth_stencil: Some(wgpu::DepthStencilState {
					format: wgpu::TextureFormat::Depth32Float,
					depth_write_enabled: Some(true),
					depth_compare: Some(wgpu::CompareFunction::Less),
					stencil: Default::default(),
					bias: wgpu::DepthBiasState { constant: 0, slope_scale: 1.5, clamp: 0.0 },
				}),
				multisample: Default::default(),
				multiview_mask: None,
				cache: None,
			})
		});
		let (pipeline_shrub, pipeline_tfrag, pipeline_tie) = (make_cut("vs_sh_grow", Some("fs_sh_shrub")), make_cut("vs_sh_shrub", Some("fs_sh_tfrag")), make_cut("vs_sh_shrub", Some("fs_sh_tie")));
		// Depth-only twins: terrain and ties as they are, shrubs and the world-space mobys widened (`sh_grow`); and the world-space
		// mobys' texel-alpha casts with the terrain cut, widened.
		let (pipeline_plain, pipeline_plain_grow, pipeline_moby_tcut) = (make_cut("vs_sh_shrub", None), make_cut("vs_sh_grow", None), make_cut("vs_sh_grow", Some("fs_sh_tfrag")));
		let pipeline_props_cut = skin_layout.zip(array_layout).map(|(sl, al)| propcut::pipeline(device, &ulayout, sl, al));
		let omni = omni::Omni::new(device, &ulayout, atlas);
		let tiles = tiles::SunTiles::new(device, &array, tex.width(), CASCADES as u32);
		let arr_fill = array_layout.map(|al| array_fill(device, al));
		SunShadow { omni, tiles, tex, layers, array, cmp, ubuf, ubind, pipeline, pipeline_props, pipeline_shrub, pipeline_tfrag, pipeline_tie, pipeline_plain, pipeline_plain_grow, pipeline_moby_tcut, pipeline_props_cut, arr_fill, scratch: Scratch::default(), indirect: None, cap: 0, dir: None, scene_id: 0, rise: MIN_RISE, roof_ref: None, last: None, soft_off: super::volfog::soft::off_buffer(device) }
	}

	/// The level's group-0 entries: `ubuf` at binding 0, the cascades and their compare sampler at 1 and 2, at 3 the fog's no-Z
	/// texel buffer of size 0 (the level pass binds the real one: `entries_soft`), at 4..9 the metal look's sources (metalenv.rs), at 10 the fire maps' moment cubes (omni_mom.rs).
	pub(super) fn entries<'a>(&'a self, ubuf: &'a wgpu::Buffer, metal: &'a super::metalenv::MetalEnv) -> [wgpu::BindGroupEntry<'a>; 12] {
		self.entries_soft(ubuf, &self.soft_off, metal, false)
	}

	/// `entries` of the level pass's group (the planar floor reflection at binding 9, metalenv.rs `entries_for`).
	pub(super) fn entries_level<'a>(&'a self, ubuf: &'a wgpu::Buffer, metal: &'a super::metalenv::MetalEnv) -> [wgpu::BindGroupEntry<'a>; 12] {
		self.entries_soft(ubuf, &self.soft_off, metal, true)
	}

	/// `entries` with the fog's no-Z texel buffer `soft` (volfog/soft.rs `Soft::prepare`) at binding 3; `level` = the level pass's
	/// group (metalenv.rs `entries_for`: the planar floor reflection at binding 9).
	pub(super) fn entries_soft<'a>(&'a self, ubuf: &'a wgpu::Buffer, soft: &'a wgpu::Buffer, metal: &'a super::metalenv::MetalEnv, level: bool) -> [wgpu::BindGroupEntry<'a>; 12] {
		let [m4, m5, m6, m7, m8, m9] = metal.entries_for(level);
		[
			wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
			wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.array) },
			wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.cmp) },
			wgpu::BindGroupEntry { binding: 3, resource: soft.as_entire_binding() },
			m4, m5, m6, m7, m8, m9,
			// [PC] fire light v2 stage 4: the fire maps' moment cubes (omni_mom.rs, flitshadow.wgsl `fls_mom`).
			wgpu::BindGroupEntry { binding: omni_mom::BINDING, resource: wgpu::BindingResource::TextureView(&self.omni.mom.cube) },
			// [PC] build 118 C3: the cascades' min / max tiles (tiles.rs, sunrecv.wgsl `sun_tile`).
			wgpu::BindGroupEntry { binding: tiles::BINDING, resource: wgpu::BindingResource::TextureView(&self.tiles.view) },
		]
	}

	/// This frame's light and cascades, or None when nothing casts (no lit key light). `rows` are the level's light rows;
	/// `scene_id` tells a new level (the light snaps instead of easing).
	/// `casters`: `SunFrame::casters` and `SunFrame::small`. `rise`: `Looks::sun_min_rise` of the level (0 = `MIN_RISE`).
	pub(super) fn frame(&mut self, cam: &Camera, aspect: f32, rows: &[[[f32; 4]; 4]; 16], scene_id: usize, q: Quality, casters: Option<(&[usize], Option<crate::looks::SmallCasters>)>, rise: f32) -> Option<SunFrame> {
		self.rise = rise;
		let now = std::time::Instant::now();
		let dt = self.last.map_or(0.0, |t| crate::viewer::test_clock::dt(crate::viewer::test_clock::Site::Sun, || now.duration_since(t).as_secs_f32())).min(0.1);
		self.last = Some(now);
		let (target, luma) = match key_light(rows, 0, 0, 0.0) {
			Some(k) => k,
			// No lit key light: the shadows fade out along the last direction (none at all in a new level).
			None => match self.dir.filter(|_| self.scene_id == scene_id) {
				Some((d, _)) => (d, 0.0),
				None => return None,
			},
		};
		let want = strength(target, luma);
		// A changed light row turns the light over about three quarters of a second (time based, whatever the frame rate) instead
		// of snapping every shadow at once; a new level starts at its light.
		let (key, st) = match self.dir.filter(|_| self.scene_id == scene_id) {
			Some((d, s)) => {
				let k = 1.0 - (-dt / TURN_TAU).exp();
				(turn(d, target, k), s + (want - s) * k)
			}
			None => (target, want),
		};
		self.dir = Some((key, st));
		// [PC] b103 W6: the overhead rule's height, eased from the camera's (a new level snaps).
		let roof = casters.as_ref().and_then(|c| c.1).map(|s| s.roof).filter(|r| r.is_finite());
		self.roof_ref = roof.and_then(|_| small::ease_ref(self.roof_ref.filter(|r| r.1 == scene_id).map(|r| r.0), cam.pos[2], small::REF_RATE * dt)).map(|z| (z, scene_id));
		let roof_z = roof.zip(self.roof_ref).map(|(r, z)| z.0 + r);
		self.scene_id = scene_id;
		let dir = raise_to(key, rise);
		// While a big turn is under way the shadows soften (half strength at a right angle).
		let s = st * (0.5 + 0.5 * dot3(key, target).clamp(0.0, 1.0));
		if s <= 0.0 {
			return None;
		}
		let f = SunFrame { dir, strength: s, cascades: fit_all(cam, aspect, dir, q), q, view: super::gfxq::sun_frustum().then(|| view::View::new(cam, aspect, dir)).flatten(), small: casters.as_ref().and_then(|c| c.1), roof_z, casters: casters.map(|c| props::SlotSet::of(c.0)) };
		diag::begin(cam, aspect, &f); // [PC] lane nsun: RAC_SUN_LOG (sunshadow/diag.rs)
		Some(f)
	}

	/// The cascades `frame` fits for `cam` while the light holds still (the eased key light of this level already is its target, so
	/// `frame` takes it as it is), else None. Changes nothing: viewer/handler/frame_props.rs asks before the draw which casters the
	/// maps will take.
	pub fn settled_cascades(&self, cam: &Camera, aspect: f32, rows: &[[[f32; 4]; 4]; 16], scene_id: usize, q: Quality) -> Option<[Cascade; CASCADES]> {
		let (target, _) = key_light(rows, 0, 0, 0.0)?;
		let (key, _) = self.dir.filter(|_| self.scene_id == scene_id)?;
		(key == target).then(|| fit_all(cam, aspect, raise_to(key, self.rise), q))
	}

	/// Whether terrain and ties cast by texel alpha (their texture slot in the first instance) this frame.
	fn cuts(&self, scene: &Scene) -> bool {
		self.pipeline_tfrag.is_some() && scene.sun_tex().is_some() && !super::gfxq::sun_plain()
	}

	/// [PC] lane nsun: whether mobys cast by texel alpha this frame (propcut.rs; the world-space batches through `pipeline_tfrag`).
	fn moby_cut(&self, scene: &Scene) -> bool {
		self.pipeline_tfrag.is_some() && scene.sun_tex().is_some() && super::gfxq::sun_propcut()
	}

	/// The draw lists of this frame into `sc`: per cascade, per batch (`Src`), the merged index ranges of the casters as indirect-draw
	/// arguments, and the runs (cascade, batch, first argument's byte offset, number of draws).
	/// `pre` (light faces, tb4 fix S1): per light (`omni::FACES` cascades each) its casters in reach; only those are tested.
	fn lists(&self, scene: &Scene, cs: &[Cascade], view: Option<&view::View>, f: Option<&SunFrame>, pre: Option<&[omni::Reach]>, sc: &mut Scratch) {
		let Scratch { args, runs, cut_l, plain_l, props_runs, props_out } = sc;
		args.clear();
		runs.clear();
		let push = |args: &mut Vec<[u32; 5]>, runs: &mut Vec<(usize, Src, u64, u32)>, k: usize, src: Src, draws: &[(u32, u32, u32)]| {
			let first = args.len();
			for &(start, count, fi) in draws {
				// Adjacent ranges (texture runs of one mesh) merge when they cast alike: depth only, or the same slot for texel alpha.
				let n = args.len();
				match args.last_mut().filter(|a| n > first && a[2] + a[0] == start && a[4] == fi) {
					Some(a) => a[0] += count,
					None => args.push([count, 1, start, 0, fi]),
				}
			}
			if args.len() > first {
				runs.push((k, src, (first * 20) as u64, (args.len() - first) as u32));
			}
		};
		// A whole batch's draws (no slot word), into `v`.
		let whole = |v: &mut Vec<(u32, u32, u32)>, draws: &[Draw], solid: &dyn Fn(&Draw) -> bool| {
			v.clear();
			v.extend(draws.iter().filter(|d| solid(d)).map(|d| (d.start, d.count, 0)));
		};
		// Terrain and ties carry their texture slot when they cast by texel alpha (`shrub_shader`).
		let cut = self.cuts(scene);
		// [PC] lane v042_shadow: a draw whose texture never goes below its cut (`Scene::sun_alpha`) casts depth-only (no texture fetch,
		// early depth test); the same vertex entry as the alpha-tested draw. `scene.sun_alpha` is all zeros when the scene was built with
		// a textures mod. `with_slot`: the batch casts by texel alpha (else everything keeps the one plain pipeline).
		let nocull = super::gfxq::sun_nocull();
		let plain_ok = !nocull && self.pipeline_plain.is_some();
		let mcut = self.moby_cut(scene);
		let split = |draws: &mut dyn Iterator<Item = &Draw>, min: u8, with_slot: bool, cut_l: &mut Vec<(u32, u32, u32)>, plain_l: &mut Vec<(u32, u32, u32)>| {
			cut_l.clear();
			plain_l.clear();
			for d in draws {
				if plain_ok && with_slot && scene.sun_alpha.get(d.texture).is_some_and(|&a| a >= min) {
					plain_l.push((d.start, d.count, 0));
				} else {
					cut_l.push((d.start, d.count, if with_slot { super::bindless::first_instance(d) } else { 0 }));
				}
			}
		};
		// RAC_SUN_FRUSTUM: a caster whose shadow cannot enter the camera's view pyramid (view.rs).
		let seen_out = |c: [f32; 3], r: f32| view.is_some_and(|v| v.rejects_sphere(c, r));
		// A tie / shrub box (bounds.rs) that cannot reach the cascade (not with RAC_SUN_NOCULL) or the view (RAC_SUN_FRUSTUM).
		let box_out = |c: &Cascade, b: Option<&bounds::Aabb>| b.is_some_and(|b| (!nocull && !c.reaches(b)) || view.is_some_and(|v| v.rejects_box(b)));
		// [PC] lane nsun: a tie or terrain piece no camera cell shows is never drawn (hidden by design, `Occlusion::ever_visible`, as
		// `Gpu::cull_ties` / `cull_tfrags` hide it even with Culling Off: `!passes && !ever_visible`, culling.rs), so it casts nothing
		// either; while the cell mask falls back to all on (`passes`), the main pass draws it and it casts (RAC_SUN_UNSEEN=1: always).
		let unseen = super::gfxq::sun_unseen();
		let hidden = |occ: (u8, u8)| !unseen && !scene.occ.passes(occ) && !scene.occ.ever_visible(occ);
		let casters = f.and_then(|f| f.casters.as_ref()); // [R&C2] Looks::sun_mobys_only: the world casts unless the pack says only the mobys do (rac2/looks.rs)
		let small = f.and_then(|f| f.casters.as_ref().and(f.small)); // [PC] b103 W: with `casters`, the ties / mobys up to these radii too
		let roof_z = f.and_then(|f| f.small.and(f.roof_z)).filter(|_| casters.is_some()); // [PC] b103 W6: overhead ties cast nothing (small.rs `tie_over`)
		for (k, c) in cs.iter().enumerate() {
			let pr = pre.map(|p| &p[k / omni::FACES]);
			let terrain_small = small.is_some_and(|s| s.terrain);
			if casters.is_none() || terrain_small {
				// tfrag_ranges[i]: 0 far, 1 mid, 2 near. A fragment casts with the LOD `Gpu::cull_tfrags` drew it with this frame (its
				// receiving surface: a coarser mesh lying above the drawn one shadowed it in dots and jagged bands that came and went as
				// the camera moved); an undrawn one (off screen) with the near mesh.
				let tlod = |i: usize| match scene.tfrag_lod.get(i).copied() {
					Some(l) if l < 3 => l as usize,
					_ => 2,
				};
				if let Some(f) = f {
					diag::near_ray(scene, f, k, c);
				}
				let tf = omni::ix(scene.tfrag_set.len(), pr.map(|r| &r.tf[..])).map(|i| (i, &scene.tfrag_set[i])).filter(|(_, t)| c.touches(t.cull.centre, t.cull.radius) && !seen_out(t.cull.centre, t.cull.radius) && !hidden(t.cull.occ) && !small::tie_over(t.cull.centre[2] - t.cull.radius, roof_z)).flat_map(|(i, _)| {
					let lod = tlod(i);
					scene.tfrag_draws[scene.tfrag_ranges[i][lod].start as usize..scene.tfrag_ranges[i][lod].end as usize].iter()
				});
				split(&mut { tf }, TFRAG_OPAQUE, cut, cut_l, plain_l);
				push(args, runs, k, Src::Tfrags, cut_l);
				push(args, runs, k, Src::TfragsPlain, plain_l);
			}
			if casters.is_none() || small.is_some() {
				// Ties likewise: the LOD `Gpu::cull_ties` drew, LOD 0 when undrawn.
				let ilod = |i: usize| match scene.tie_lod.get(i).copied() {
					Some(l) if l < 3 => l as usize,
					_ => 0,
				};
				let tie_in = |i: usize, t: &crate::ties::TieCull| small::tie_casts(casters.is_none(), small, t.radius) && scene.tie_hid.get(i) != Some(&true) /* [PC] b77 K: hidden by the game */ && c.touches(t.centre, t.radius) && !seen_out(t.centre, t.radius) && !hidden(t.occ) && !box_out(c, scene.sun_bb.ties.get(i).and_then(|b| b[ilod(i)].as_ref())) && !small::tie_over(scene.sun_bb.ties.get(i).and_then(|b| b[ilod(i)]).map_or(t.centre[2] - t.radius, |b| b.lo[2]), roof_z);
				let ties = omni::ix(scene.tie_cull.len(), pr.map(|r| &r.tie[..])).map(|i| (i, &scene.tie_cull[i])).filter(|(i, t)| tie_in(*i, t)).flat_map(|(i, _)| {
					let lod = ilod(i);
					scene.tie_draws[scene.tie_ranges[i][lod].start as usize..scene.tie_ranges[i][lod].end as usize].iter()
				});
				split(&mut { ties }, TIE_OPAQUE, cut, cut_l, plain_l);
				push(args, runs, k, Src::Ties, cut_l);
				push(args, runs, k, Src::TiesPlain, plain_l);
			}
			if casters.is_none() {
				whole(cut_l, &scene.world.draws, &|_| true);
				push(args, runs, k, Src::World, cut_l);
			} else if terrain_small && super::gfxq::sun_world() && self.pipeline_plain.is_some() && scene.walls.is_some() {
				// [b138 SH] one draw over the wall-triangle list (walls.rs, per triangle), not the whole world batch.
				cut_l.clear();
				cut_l.push((0, scene.walls.as_ref().map_or(0, |w| w.count), 0));
				push(args, runs, k, Src::WorldWalls, cut_l);
			}
			if casters.is_none() {
				if self.pipeline_shrub.is_some() && scene.sun_tex().is_some() && grow::shrubs_cast(k) {
					let sh = omni::ix(scene.shrub_cull.len(), pr.map(|r| &r.shrub[..])).map(|i| (i, &scene.shrub_cull[i])).filter(|(i, s)| c.touches(s.centre, s.radius) && !seen_out(s.centre, s.radius) && !box_out(c, scene.sun_bb.shrubs.get(*i).and_then(|b| b.as_ref()))).flat_map(|(i, _)| scene.shrubs.draws[scene.shrub_ranges[i].0.clone()].iter());
					split(&mut { sh }, SHRUB_OPAQUE, true, cut_l, plain_l);
					push(args, runs, k, Src::Shrubs, cut_l);
					push(args, runs, k, Src::ShrubsPlain, plain_l);
				}
			}
			if scene.props_shown && !super::gfxq::sun_nodyn() {
				// See-through shells (blast domes, glows) cast nothing (`clear_tex`).
				let solid = |d: &Draw| !scene.clear_tex.get(d.texture).copied().unwrap_or(false);
				// [PC] lane v042_shadow: only the slots that can reach this cascade (props.rs; no sphere test with RAC_SUN_NOCULL).
				// [PC] lane nsun: a draw whose texture goes below the cut casts by texel alpha, an additive slot not at all (propcut.rs;
				// the additive rule needs no texture, so it holds without the texture array too). Clipped props and debris take the
				// terrain cut (`fs_sh_tfrag`, texel alpha alone), hence the terrain's threshold.
				props::draws(scene, (!nocull).then_some(c), view, super::gfxq::sun_propcut(), casters, small.map(|s| s.moby), &solid, pr.map(|r| &r.slots[..]), props_runs, props_out);
				propcut::split(&scene.props.draws, &scene.sun_alpha, props_out, mcut, plain_ok, cut_l, plain_l);
				push(args, runs, k, Src::PropsCut, cut_l);
				push(args, runs, k, Src::Props, plain_l);
				for (b, psrc, csrc) in [(Some(&scene.clip_batch), Src::Clip, Src::ClipCut), (scene.debris.as_ref(), Src::Debris, Src::DebrisCut)].into_iter().filter(|_| casters.is_none()) {
					let Some(b) = b else { continue };
					split(&mut b.draws.iter().filter(|d| solid(d)), TFRAG_OPAQUE, mcut, cut_l, plain_l);
					push(args, runs, k, csrc, cut_l);
					push(args, runs, k, psrc, plain_l);
				}
			}
			if scene.marker_shown {
				whole(cut_l, &scene.marker.draws, &|_| true);
				push(args, runs, k, Src::Marker, cut_l);
			}
		}
	}

	/// Renders the three cascades of `f` from the scene's casters.
	/// `skin` is the GPU-posed props batch's bind group and slot attribute (None: the CPU poses the props in world space).
	pub(super) fn encode(&mut self, device: &wgpu::Device, queue: &GatedQueue, enc: &mut wgpu::CommandEncoder, scene: &Scene, f: &SunFrame, skin: Option<(&wgpu::BindGroup, Option<&wgpu::Buffer>)>) {
		let _s = super::profile::span("sun_shadow");
		let mut sc = std::mem::take(&mut self.scratch);
		self.lists(scene, &f.cascades[..f.q.cascades.min(CASCADES)], f.view.as_ref(), Some(f), None, &mut sc);
		self.encode_lists(device, queue, enc, scene, f, skin, &sc.args, &sc.runs);
		self.scratch = sc;
	}

	#[allow(clippy::too_many_arguments)]
	fn encode_lists(&mut self, device: &wgpu::Device, queue: &GatedQueue, enc: &mut wgpu::CommandEncoder, scene: &Scene, f: &SunFrame, skin: Option<(&wgpu::BindGroup, Option<&wgpu::Buffer>)>, args: &[[u32; 5]], runs: &[(usize, Src, u64, u32)]) {
		let (cut, mcut) = (self.cuts(scene), self.moby_cut(scene));
		let texels = grow::texels();
		for (k, c) in f.cascades.iter().enumerate().take(f.q.cascades) {
			queue.write_buffer(&self.ubuf[k], 0, bytemuck::cast_slice(&grow::uniform(c, k, texels[k])));
		}
		if args.len() > self.cap {
			self.cap = args.len().next_power_of_two().max(4096);
			self.indirect = Some(device.create_buffer(&wgpu::BufferDescriptor { label: Some("sun shadow draws"), size: (self.cap * 20) as u64, usage: wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }));
		}
		// No caster yet (no indirect buffer): the passes still run, so every cascade is cleared to the far plane (a map never
		// cleared reads depth 0 = everything in shadow: R&C2's vendor and space shots with no caster on the list, wave 2B).
		let ind = self.indirect.as_ref();
		if let (Some(ind), false) = (ind, args.is_empty()) {
			queue.write_buffer(ind, 0, bytemuck::cast_slice(args));
		}
		for k in 0..f.q.cascades {
			let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
				label: Some("sun shadow"),
				color_attachments: &[],
				depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &self.layers[k], depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }), stencil_ops: None }),
				timestamp_writes: crate::viewer::passtime::rw(["sun shadow c0", "sun shadow c1", "sun shadow c2"][k]),
				occlusion_query_set: None,
				multiview_mask: None,
			});
			if f.q.res < RES {
				// Low / Medium: the corner of the map (the receivers read it scaled, `write_uniforms`).
				pass.set_viewport(0.0, 0.0, f.q.res as f32, f.q.res as f32, 0.0, 1.0);
			}
			pass.set_bind_group(G_SU, &self.ubind[k], &[]);
			crate::viewer::passtime::lap(&mut pass, "start"); // [probe] RAC_GPU_PASSES laps: one row per caster batch of each cascade
			if let Some(ind) = ind {
				self.draw_runs(&mut pass, &mut Bound::default(), scene, skin, ind, runs, k, (cut, mcut));
			}
		}
		// [PC] build 118 C3: the tiles follow every write of the cascade layers (tiles.rs).
		self.tiles.encode(enc, f.q.res, f.q.cascades as u32);
		let _ = &self.tex;
	}

	/// The runs of view `k` (`lists`) into `pass`, each batch with its pipeline; `cuts` = (`cuts`, `moby_cut`) of this frame. The sun
	/// cascades and the point lights' cube faces (omni.rs) alike. `bound`: the pass's groups `G_ARR` and `G_SKIN` (one `Bound` per
	/// pass); the caller binds the view's uniform at `G_SU`.
	#[allow(clippy::too_many_arguments)]
	fn draw_runs(&self, pass: &mut wgpu::RenderPass<'_>, bound: &mut Bound, scene: &Scene, skin: Option<(&wgpu::BindGroup, Option<&wgpu::Buffer>)>, ind: &wgpu::Buffer, runs: &[(usize, Src, u64, u32)], k: usize, cuts: (bool, bool)) {
		let (cut, mcut) = cuts;
		// Every pipeline's layout holds the array (when there is bindless): the scene's, or the stand-in when it has none.
		if let Some(fill) = &self.arr_fill {
			bound.set(pass, G_ARR, scene.sun_tex().unwrap_or(fill));
		}
		for &(_, src, off, n) in runs.iter().filter(|r| r.0 == k) {
			let batch = match src {
				Src::World | Src::WorldWalls => &scene.world,
				Src::Tfrags | Src::TfragsPlain => &scene.tfrags,
				Src::Ties | Src::TiesPlain => &scene.ties,
				Src::Props | Src::PropsCut => &scene.props,
				Src::Marker => &scene.marker,
				Src::Clip | Src::ClipCut => &scene.clip_batch,
				Src::Shrubs | Src::ShrubsPlain => &scene.shrubs,
				Src::Debris | Src::DebrisCut => match &scene.debris {
					Some(b) => b,
					None => continue,
				},
			};
			match (src, &self.pipeline_props, skin) {
				(Src::Props, Some(p), Some((bind, Some(sj)))) => {
					pass.set_pipeline(p);
					bound.set(pass, G_SKIN, bind);
					pass.set_vertex_buffer(1, sj.slice(..));
				}
				(Src::PropsCut, _, Some((bind, Some(sj)))) => match (&self.pipeline_props_cut, scene.sun_tex()) {
					(Some(p), Some(_)) => {
						pass.set_pipeline(p);
						bound.set(pass, G_SKIN, bind);
						pass.set_vertex_buffer(1, sj.slice(..));
					}
					_ => continue,
				},
				// GPU-posed props without their slot attribute: model space, nothing to cast.
				(Src::Props | Src::PropsCut, _, Some(_)) => continue,
				// World-space mobys (CPU-posed props, clipped props, debris) by texel alpha: the terrain cut, the same 95.5/128.
				(Src::PropsCut | Src::ClipCut | Src::DebrisCut, _, _) if mcut => match (&self.pipeline_moby_tcut, scene.sun_tex()) {
					(Some(p), Some(_)) => pass.set_pipeline(p),
					_ => continue,
				},
				(Src::TfragsPlain | Src::TiesPlain, _, _) => match &self.pipeline_plain {
					Some(p) => pass.set_pipeline(p),
					None => continue,
				},
				(Src::WorldWalls, _, _) => match &self.pipeline_plain {
					Some(p) => pass.set_pipeline(p),
					None => continue,
				},
				(Src::ShrubsPlain, _, _) => match &self.pipeline_plain_grow {
					Some(p) => pass.set_pipeline(p),
					None => continue,
				},
				// [PC] lane nsun: world-space mobys depth-only, widened (grow.rs); the array is bound at `G_ARR` (shared layout) but not read.
				(Src::Props | Src::Clip | Src::Debris, _, _) => pass.set_pipeline(self.pipeline_plain_grow.as_ref().unwrap_or(&self.pipeline)),
				(Src::Shrubs, _, _) => match (&self.pipeline_shrub, scene.sun_tex()) {
					(Some(p), Some(_)) => pass.set_pipeline(p),
					_ => continue,
				},
				(Src::Tfrags | Src::Ties, _, _) if cut => {
					let p = if matches!(src, Src::Tfrags) { &self.pipeline_tfrag } else { &self.pipeline_tie };
					if let (Some(p), Some(_)) = (p, scene.sun_tex()) {
						pass.set_pipeline(p);
					}
				}
				_ => pass.set_pipeline(&self.pipeline),
			}
			pass.set_vertex_buffer(0, batch.vbuf.slice(..));
			pass.set_index_buffer(if let (Src::WorldWalls, Some(w)) = (src, &scene.walls) { w.ibuf.slice(..) } else { batch.ibuf.slice(..) }, wgpu::IndexFormat::Uint32);
			pass.multi_draw_indexed_indirect(ind, off, n);
			crate::viewer::passtime::lap_with(pass, || format!("sun c{k} {}", src.name()));
		}
	}
}

/// [PC] The groups `G_ARR` and `G_SKIN` a shadow pass has bound, so `draw_runs` binds a group only when it changes. A bind of the
/// scene's texture array (bindless.rs, `TEX_CAP` views) costs wgpu a walk over all its views at `finish` (usage merge, then the init
/// check of every view at the next draw); bound once per pass it stays bound across pipeline changes (WebGPU; the one layout
/// prefix of `G_ARR`), so the draws and the picture are those of a bind per run.
#[derive(Default)]
pub(super) struct Bound([Option<wgpu::BindGroup>; 3]);

impl Bound {
	fn set(&mut self, pass: &mut wgpu::RenderPass<'_>, i: u32, g: &wgpu::BindGroup) {
		let s = &mut self.0[i as usize];
		if s.as_ref() != Some(g) {
			pass.set_bind_group(i, g, &[]);
			*s = Some(g.clone());
		}
	}
}

/// `SunShadow::arr_fill`: a texture-array group (bindless.rs `layout`) with one 1 x 1 texture in every slot and one sampler.
fn array_fill(device: &wgpu::Device, layout: &wgpu::BindGroupLayout) -> wgpu::BindGroup {
	let t = device.create_texture(&wgpu::TextureDescriptor { label: Some("sun shadow array fill"), size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba8Unorm, usage: wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[] });
	let v = t.create_view(&Default::default());
	let s = device.create_sampler(&Default::default());
	let list = vec![&v; super::bindless::TEX_CAP as usize];
	let samp = |binding: u32| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::Sampler(&s) };
	device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("sun shadow array fill"), layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureViewArray(&list) }, samp(1), samp(2), samp(3), samp(4)] })
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The shaders' group numbers are `G_ARR`, `G_SU`, `G_SKIN` (the one layout prefix of every shadow pipeline).
	#[test]
	fn the_shaders_use_the_shared_group_numbers() {
		let (tex, cut) = (shrub_shader(), propcut::shader());
		for src in [SUN_SHADER, tex.as_str(), cut.as_str()] {
			assert!(src.contains(&format!("@group({G_SU}) @binding(0) var<uniform> su: SU;")));
		}
		assert!(SUN_SHADER.contains(&format!("@group({G_SKIN}) @binding(0) var<storage, read> insts")) && SUN_SHADER.contains(&format!("@group({G_SKIN}) @binding(1) var<storage, read> poses")));
		for src in [&tex, &cut] {
			assert!(src.contains(&format!("@group({G_ARR}) @binding(0) var texs:")) && src.contains(&format!("@group({G_ARR}) @binding(1) var samp:")));
		}
		assert_eq!((G_ARR, G_SU, G_SKIN), (0, 1, 2), "the array below the per-view uniform: a uniform rebind never re-flushes it");
	}

	#[test]
	fn cascade_covers_its_slice_and_snaps_to_texels() {
		let (pos, fwd, dir) = ([100.0, 50.0, 10.0], norm3([1.0, 0.3, -0.2]), norm3([0.3, -0.5, -0.8]));
		let c = Cascade::fit(pos, fwd, 0.6, 16.0 / 9.0, 0.03, 12.0, dir, RES);
		// Every corner of the slice projects inside the map, depth inside 0..1.
		let up_ref = [0.0, 0.0, 1.0];
		let s = norm3([fwd[1] * up_ref[2] - fwd[2] * up_ref[1], fwd[2] * up_ref[0] - fwd[0] * up_ref[2], fwd[0] * up_ref[1] - fwd[1] * up_ref[0]]);
		let u = [s[1] * fwd[2] - s[2] * fwd[1], s[2] * fwd[0] - s[0] * fwd[2], s[0] * fwd[1] - s[1] * fwd[0]];
		for (depth, sx, sy) in [(0.03f32, 1.0f32, 1.0f32), (12.0, 1.0, 1.0), (12.0, -1.0, 1.0), (12.0, 1.0, -1.0), (12.0, -1.0, -1.0), (0.03, -1.0, -1.0)] {
			let (hx, hy) = (depth * 0.6 * 16.0 / 9.0 * sx, depth * 0.6 * sy);
			let p = [0, 1, 2].map(|k| pos[k] + fwd[k] * depth + s[k] * hx + u[k] * hy);
			let m = c.vp;
			let q = [0, 1, 2].map(|r| m[0][r] * p[0] + m[1][r] * p[1] + m[2][r] * p[2] + m[3][r]);
			assert!(q[0].abs() <= 1.0 && q[1].abs() <= 1.0, "corner {p:?} -> {q:?}");
			assert!((0.0..=1.0).contains(&q[2]), "depth {q:?}");
			assert!(c.touches(p, 0.0));
		}
		// Turning the camera keeps the sphere's size; moving it a little moves the map in whole texels.
		let turned = Cascade::fit(pos, norm3([-0.2, 1.0, 0.1]), 0.6, 16.0 / 9.0, 0.03, 12.0, dir, RES);
		assert!((turned.r - c.r).abs() < 1e-4 && (turned.texel - c.texel).abs() < 1e-7);
		let moved = Cascade::fit([pos[0] + 0.0137, pos[1], pos[2]], fwd, 0.6, 16.0 / 9.0, 0.03, 12.0, dir, RES);
		for k in 0..2 {
			let d = (moved.c[k] - c.c[k]) / c.texel;
			assert!((d - d.round()).abs() < 1e-2, "moved by {d} texels");
		}
		// A caster far towards the light still counts, one behind the receivers does not.
		let towards = [0, 1, 2].map(|k| pos[k] + fwd[k] * 6.0 - dir[k] * 150.0);
		let behind = [0, 1, 2].map(|k| pos[k] + fwd[k] * 6.0 + dir[k] * 150.0);
		assert!(c.touches(towards, 1.0));
		assert!(!c.touches(behind, 1.0));
	}

	/// `cast_reach` bounds every caster sphere a cascade of any light direction takes: sampled spheres on the box faces' far corners and
	/// the camera views of a wide window never touch beyond it.
	#[test]
	fn cast_reach_bounds_what_a_cascade_touches() {
		let (pos, th, asp) = ([10.0f32, -4.0, 3.0], 0.62, 21.0 / 9.0);
		for qi in [0u8, 1, 2, 3] {
			let q = quality(qi);
			for dir in [[0.3, 0.2, -0.93], [0.0, 0.0, -1.0], [0.9, 0.1, -0.42], [-0.5, 0.6, -0.62]] {
				for fwd in [[1.0, 0.0, 0.0], norm3([0.4, 0.8, -0.3]), norm3([-1.0, 0.2, 0.5])] {
					let mut near = RETAIL_NEAR;
					for &far in &q.splits[..q.cascades] {
						let c = Cascade::fit(pos, fwd, th, asp, near, far, norm3(dir), q.res);
						near = far;
						for rho in [0.0, 3.0, 40.0] {
							let reach = cast_reach(q, th, asp, rho);
							// The touched region's farthest corner from the camera: box corners (eight) pushed out by rho.
							for (sx, sy, sz) in [(-1.0f32, -1.0f32, -1.0f32), (1.0, 1.0, 1.0), (1.0, -1.0, -1.0), (-1.0, 1.0, -1.0), (1.0, 1.0, -1.0), (-1.0, -1.0, 1.0), (1.0, -1.0, 1.0), (-1.0, 1.0, 1.0)] {
								let [right, up, d] = c.basis;
								let (zc, ext) = (0.5 * (c.z[0] + c.z[1]), 0.5 * (c.z[1] - c.z[0]));
								let p: [f32; 3] = std::array::from_fn(|k| right[k] * (c.c[0] + sx * (c.r + rho)) + up[k] * (c.c[1] + sy * (c.r + rho)) + d[k] * (zc + sz * (ext + rho)));
								let dist = (0..3).map(|k| (p[k] - pos[k]) * (p[k] - pos[k])).sum::<f32>().sqrt();
								assert!(dist <= reach, "q {qi} rho {rho}: corner {dist} > reach {reach}");
							}
						}
					}
				}
			}
		}
	}

	#[test]
	fn key_light_and_strength() {
		let mut rows = [[[0.0f32; 4]; 4]; 16];
		// Slot 2: bright A from above (to-light +z), dim B sideways; slot 3: a dim light.
		rows[2] = [[0.9, 0.9, 0.8, 0.0], [0.0, 0.0, 1.0, 0.0], [0.1, 0.1, 0.1, 0.0], [1.0, 0.0, 0.0, 0.0]];
		rows[3] = [[0.05, 0.05, 0.05, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0; 4], [0.0; 4]];
		let (d, l) = key_light(&rows, 2, 2, 0.0).unwrap();
		assert_eq!(d, [0.0, 0.0, -1.0], "travels downwards");
		assert!(l > 0.8);
		assert!((strength(d, l) - STRENGTH).abs() < 1e-6);
		let (d3, l3) = key_light(&rows, 3, 3, 0.0).unwrap();
		assert_eq!(strength(d3, l3), 0.0, "a dim sideways light casts nothing");
		assert!(key_light(&[[[0.0; 4]; 4]; 16], 0, 0, 0.0).is_none(), "no light, no shadows");
		assert_eq!(strength([0.0, 0.0, 1.0], 1.0), 0.0, "from below the horizon");
	}

	#[test]
	fn low_light_is_raised_and_turns_smoothly() {
		// Veldin's key light (20 degrees up) keeps its heading at 35 degrees; a high one is left alone.
		let low = norm3([-0.39713123, 0.8516507, -0.3420202]);
		let r = raise(low);
		assert!((r[2] + MIN_RISE).abs() < 1e-6 && (dot3(r, r) - 1.0).abs() < 1e-5);
		assert!((r[1] / r[0] - low[1] / low[0]).abs() < 1e-4, "heading kept");
		assert_eq!(raise([0.0, 0.6, -0.8]), [0.0, 0.6, -0.8]);
		assert_eq!(raise([0.0, 0.9, 0.1]), [0.0, 0.9, 0.1], "below the horizon: left for `strength`");
		// [b103 W2] A pack's floor above 35 degrees raises further, heading kept; 0 / NaN keep MIN_RISE, a high light stays.
		let r60 = raise_to(low, 0.866);
		assert!((r60[2] + 0.866).abs() < 1e-6 && (dot3(r60, r60) - 1.0).abs() < 1e-5 && (r60[1] / r60[0] - low[1] / low[0]).abs() < 1e-4);
		assert_eq!(raise_to(low, 0.0), r);
		assert_eq!(raise_to(low, f32::NAN), r);
		assert_eq!(raise_to([0.0, 0.3, -0.9539392], 0.866), [0.0, 0.3, -0.9539392]);
		// The hangar's light (+x) from the outdoor one: each step is a small turn, the end is the target, never a jump.
		let inside = norm3([0.8838404, 0.35856837, -0.30042458]);
		let mut d = low;
		let mut biggest = 0.0f32;
		for _ in 0..60 {
			let n = turn(d, inside, 1.0 - (-1.0f32 / 60.0 / TURN_TAU).exp());
			biggest = biggest.max(dot3(d, n).clamp(-1.0, 1.0).acos());
			d = n;
		}
		assert!(dot3(d, inside) > 0.999, "arrives within a second");
		assert!(biggest < 0.2, "largest step {biggest} rad");
		// Opposite directions turn through straight down.
		let m = turn([1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], 0.5);
		assert!(m[2] < -0.9, "{m:?}");
	}

	/// [b103 W4] The receiver face test: only `sun_baked` takes it (world faces), only at u.sun_texel.w = 2 (prepare.rs with
	/// `Looks::sun_face_test`; R&C1 writes 0 / 1), its derivatives come before any branch, and the grass keeps the flat term.
	#[test]
	fn the_face_test_is_flagged_and_grass_keeps_its_shadow() {
		let w = include_str!("sunrecv.wgsl");
		let face = &w[w.find("fn sun_face(").unwrap()..];
		let face = &face[..face.find("
}").unwrap()];
		assert!(!face.contains("dpdx") && !face.contains("dpdy"), "[b103 K] A-m4: no derivative inside: the entry passes the normal");
		assert!(face.contains("u.sun_texel.w < 1.5") && face.contains("return 1.0"), "off unless the flag is 2");
		let baked = &w[w.find("fn sun_baked(").unwrap()..];
		assert!(baked.find("let face = sun_face(p, gn);").unwrap() < baked.find("if (").unwrap());
		// [b103 K] A-m4: every fragment entry that reaches `sun_baked` takes the derivatives as its first statement.
		let s = crate::viewer::SHADER;
		for e in ["fs", "fs_tfrag", "fs_tfrag_lt96", "fs_tie", "fs_tie_lt64", "fs_shrub_ge12", "fs_shrub_lt12", "fs_shrub_ge96", "fs_shrub_lt96", "fs_shrub_all"] {
			let h = format!("@fragment fn {e}(i: VOut) -> @location(0) vec4<f32> {{
	let gn = cross(dpdx(i.w), dpdy(i.w));");
			assert!(s.contains(&h), "{e}: the normal first");
		}
		let m = &s[s.find("fn moby_shade(").unwrap()..];
		assert!(m.find("let gn = cross(dpdx(i.w), dpdy(i.w));").unwrap() < m.find("if (").unwrap(), "moby tail: the normal before the branch");
		assert!(s.matches("sun_baked(").count() == s.matches("sun_baked(min(").count() + 2, "every call passes the shade + normal (and one definition, one call in sun_baked_a)");
		// [b103 W6] the tfrag / tie texels pass their alpha (glass takes less shadow only under the flag 2).
		assert_eq!(s.matches("sun_baked_a(min(i.c.rgb, vec3<f32>(255.0 / 128.0)), i.w, gn, world_alpha(c))").count(), 2, "tfrag_rgb + tie_rgb");
		let ba = &w[w.find("fn sun_baked_a(").unwrap()..];
		assert!(ba.contains("select(1.0, smoothstep(0.75, 1.0, a), u.sun_texel.w >= 1.5)") && ba.contains("mix(shade, sun_baked(shade, p, gn), k)"), "flag 0 / 1: sun_baked exactly");
		let veg = include_str!("vegfx/shader.rs");
		assert!(!veg.contains("sun_baked(") && veg.matches("sun_baked_flat(").count() == 2, "grass cards: no face test");
		assert!((crate::looks::NONE.sun_face_test)(1) == false, "the engine default (R&C1): off");
		let prep = include_str!("gpu/draw/prepare.rs");
		assert!(prep.contains("sun_face_test)(self.level) { 2.0 } else { 1.0 }"));
	}
}
