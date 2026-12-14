// [PC] b133 LV1 Enhanced lava (lavafx.rs has the design): the crust look over the lava boxes' surface, the lava's light on what
// stands round it, embers and smoke wisps. Scene colours are gamma-space like the post chain's scene; `lin` is the half-size linear
// view depth (post.rs `fs_lin`: depth along the forward axis, the nearest of 2 x 2). Time u.eye.w = seconds into the fire clock's
// 512 s period: every motion makes whole cycles per period (no seam at the wrap).
// FXC-safe: no local arrays, no texture reads inside loops whose trip count is per pixel (the box loop reads only the uniform).

struct U {
	// (width, height, 1 / width, 1 / height)
	size: vec4<f32>,
	// eye xyz, seconds
	eye: vec4<f32>,
	// unit forward, tan of half the horizontal view
	fwd: vec4<f32>,
	// unit right, tan of half the vertical view
	rgt: vec4<f32>,
	// unit up, number of boxes
	up: vec4<f32>,
	// (1 / tile size, cos heading, sin heading, tiles flowed per second)
	sty: vec4<f32>,
	// (light reach, light height, light gain, [b137 L3] 1 = toxic fumes over sludge (fumes.rs): veil and wisps only, green)
	lit: vec4<f32>,
	// [LV3] rocks: (lattice cell size, cells moved per period, window's first cell x, y)
	rock: vec4<f32>,
	// [LV3] rocks: (window side in cells, share of cells with a rock, scene depth near, far)
	rock2: vec4<f32>,
	// [b134 LV5] (ember density, veil gain, veil height m, wisp density), (wisp alpha gain, -, -, -)
	air: vec4<f32>,
	air2: vec4<f32>,
	// per box: (min x, min y, max x, max y), (top, flicker phase, -, -)
	boxes: array<vec4<f32>, 12>,
	// [b157] the shown Snow & sand craters: row 0 = (count, rim reach in R, -, -), then (x, y, z, R) each (lavafx.rs `with_craters`)
	crater: array<vec4<f32>, 33>,
};

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var lin: texture_2d<f32>;
@group(0) @binding(2) var book: texture_2d<f32>;
@group(0) @binding(3) var samp: sampler;
// [LV3] the rock meshes (rocks.rs: 3 words a vertex), their detail texture and the scene's full-size depth (sample 0).
@group(0) @binding(4) var<storage, read> rockv: array<u32>;
@group(0) @binding(5) var rtex: texture_2d<f32>;
@group(0) @binding(6) var depth_ms: texture_depth_multisampled_2d;
// [b134 LV4] the scene as it was before the lava passes (gpu.rs copies the plan rect): the retail lava's own colour tells lava
// pixels from platforms, rims and ground standing at the lava's height (`lavaish`).
@group(0) @binding(7) var scol: texture_2d<f32>;

const TAU: f32 = 6.2831853;
const PERIOD: f32 = 512.0;
const FADE_NEAR: f32 = 130.0;
const FAR: f32 = 240.0;
const EMBERS: u32 = 656u;
const WISPS: u32 = 100u;
const ROCK_VERTS: u32 = 960u;
const ROCK_VARIANTS: u32 = 8u;
const ROCK_TOP: f32 = 0.5;
const FLOAT_Z: f32 = -0.12;
const SINK_Z: f32 = 0.6;
const BOB_Z: f32 = 0.035;
const SHRINK: f32 = 0.12;
const ROCK_FADE0: f32 = 55.0;
const ROCK_FAR: f32 = 75.0;
// The rocks' own depth is reversed: ndc z = ROCK_NEAR / view depth (compare Greater, clear 0).
const ROCK_NEAR: f32 = 0.05;
// [b134 F1] Height (m) over the lava plane a scene surface may stand and still show the plane (`shows_plane_hd`).
const PLANE_TOL: f32 = 0.1;
// [b134 LV4] Height (m) over the box top the retail lava itself may be drawn (Joba's geometry lava over its collision plane, a
// sheet's wave crest): a pixel this high still shows the plane when its retail colour is lava (`lavaish`).
const LAVA_TOL: f32 = 1.2;
// [b156 L] Depth (m) under a trusted ocean's plane a scene surface may lie and still show the plane (`shows_plane_hd`). A trusted
// ocean is the retail level ocean, a FLAT plane drawn at the box top: its own pixels sit on the plane (depth precision only, the
// taps' footprint is added), while a Gaspar ash crater measured 1.25 m deep ends only 0.225 m under the plane (ground 26.02).
const PIT_DEEP: f32 = 0.05;
// [b134 LV4] The slabs' relief (times the tile size: 0.29 m at 9 m), the distance it flattens out by, the march's steps and the
// most it may reach sideways (m) at a grazing view.
const RELIEF: f32 = 0.032;
const RELIEF_FAR: f32 = 70.0;
const MARCH: i32 = 10;
const MARCH_SIDE: f32 = 2.5;
// [b135 L2] The far crust: plates 1 / FAR_SC times bigger, blended in from FAR_PLATE0 to FAR_PLATE1 m when the view scale is over 1
// (a sea from a cliff: 2 m plates read as a fine yellow speckle from 60..200 m).
const FAR_SC: f32 = 0.35;
const VS_LOW: f32 = 15.0;
const VS_PER: f32 = 20.0;
const VS_MAX: f32 = 3.0;
const FAR_PLATE0: f32 = 45.0;
const FAR_PLATE1: f32 = 120.0;
const FAR_MELT: f32 = 0.45;

struct VO {
	@builtin(position) pos: vec4<f32>,
};

@vertex fn vs_full(@builtin(vertex_index) i: u32) -> VO {
	let x = f32((i << 1u) & 2u);
	let y = f32(i & 2u);
	var o: VO;
	o.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
	return o;
}

// The view ray through full-size pixel position `px` (forward component 1: a ray depth is a view depth).
// [b135 L2] The view scale over the nearest box (lavafx.rs `view_scale`, the twin: 1 for a view up to 15 m over the lava, + 1 per
// 20 m, at most 3 from a high cliff).
fn vscale() -> f32 {
	if (u.up.w < 0.5) { return 1.0; }
	return vscale_of(0);
}

// [b136 L3] RV135 m4: the view scale over box `k` (lavafx.rs `plan` keeps each box by its own; the surface and the veil fade by it).
fn vscale_of(k: i32) -> f32 {
	return min(1.0 + max(u.eye.z - u.boxes[2 * k + 1].x - VS_LOW, 0.0) / VS_PER, VS_MAX);
}

// [b135 L2] The eye's height over the nearest box above `VS_LOW` (0 for a low view): reaches measured from the eye grow by it.
fn vlift() -> f32 {
	if (u.up.w < 0.5) { return 0.0; }
	return max(u.eye.z - u.boxes[1].x - VS_LOW, 0.0);
}

fn ray(px: vec2<f32>) -> vec3<f32> {
	let uv = px * u.size.zw;
	return u.fwd.xyz + u.rgt.xyz * (u.fwd.w * (uv.x * 2.0 - 1.0)) + u.up.xyz * (u.rgt.w * (1.0 - uv.y * 2.0));
}

// [b157] 1 where the scene point under pixel `px` (eye + ray x linear depth, the units `tap_plane` compares) lies inside a shown crater's
// reach (to its rim), 0 from a little past it: there only the strict plane test may paint lava (`fs_surface`), so a crater floor that is
// lit to a lava colour within LAVA_TOL of the plane stays sand while the real lava beside the crater keeps its Enhanced surface.
fn in_crater(px: vec2<f32>) -> f32 {
	let n = min(u32(u.crater[0].x), 32u);
	if (n == 0u) {
		return 0.0;
	}
	let p = u.eye.xyz + ray(px) * lin_at(vec2<i32>(floor(px * 0.5)));
	var m = 0.0;
	for (var k = 0u; k < n; k++) {
		let c = u.crater[1u + k];
		let q = length(p.xy - c.xy) / max(c.w, 1e-3);
		m = max(m, 1.0 - smoothstep(u.crater[0].y, u.crater[0].y + 0.15, q));
	}
	return m;
}

fn lin_at(c: vec2<i32>) -> f32 {
	let hs = vec2<i32>(textureDimensions(lin));
	return textureLoad(lin, clamp(c, vec2<i32>(0), hs - vec2<i32>(1)), 0).r;
}

// Whole cycles per period: a slow wave of `n` cycles per 512 s.
fn wave(n: f32, ph: f32) -> f32 {
	return sin(TAU * n * u.eye.w / PERIOD + ph);
}

// The box whose top the ray `d` meets first inside the box: (box index or -1, ray depth).
fn hit(d: vec3<f32>) -> vec2<f32> {
	var best = vec2<f32>(-1.0, 1e30);
	let n = i32(u.up.w);
	for (var k = 0; k < n; k++) {
		let a = u.boxes[2 * k];
		let top = u.boxes[2 * k + 1].x;
		if (d.z > -1e-5) { continue; }
		let t = (top - u.eye.z) / d.z;
		let p = u.eye.xy + d.xy * t;
		// [b134 LV5] a box whose visible top is not lava (`box_ok`, lavaair.wgsl) is no lava: no crust floats at its height
		if (t > 0.0 && t < best.y && box_ok(k) > 0.5 && p.x >= a.x && p.x <= a.z && p.y >= a.y && p.y <= a.w) {
			best = vec2<f32>(f32(k), t);
		}
	}
	return best;
}

// How much of the pixel shows the plane at ray depth `t` (the four half-size depth taps round it, bilinear): the scene there is not
// in front of the plane by more than the tolerance (the lava itself when it writes depth, its bed when it does not).
// [b134 F1] RV133 A m1: the tolerance along the ray is also capped by a HEIGHT over the plane (`PLANE_TOL` + 3 x the vertical
// footprint of one pixel at this depth: the half-size, nearest-of-2 x 2 depth taps' own spread on the lava plane), so ground that
// rises over the lava plane is not painted at grazing or steep views (the old tolerance alone allowed (0.3 + 1.2 % of the distance)
// x sin(view angle) of height). `dz` = the ray's z (< 0).
// [b156 L] `shows_plane_hd`: the plane test with a DEPTH limit `deep` (m): a scene surface more than `deep` (+ the taps' footprint) BELOW the plane does
// not show it. Over a trusted ocean (the pack's declared lava: its retail lava is drawn at the plane's height) a pit dug into the
// ground below the plane (Snow & sand craters on Gaspar's ash) is not lava: the crust there came from the pit's lit sand passing
// `lavaish`, and popped with every flash of an explosion. `deep` = 1e9: no limit (boxes whose retail lava writes no depth).
fn shows_plane_hd(px: vec2<f32>, t: f32, len: f32, dz: f32, ht: f32, deep: f32) -> f32 {
	let c = px * 0.5 - vec2<f32>(0.5);
	let b = vec2<i32>(floor(c));
	let f = fract(c);
	let foot = t * (abs(u.up.z) * 2.0 * u.rgt.w * u.size.w + abs(u.rgt.z) * 2.0 * u.fwd.w * u.size.z);
	let tol = min((0.3 + ht - PLANE_TOL + 0.012 * t * len) / len, (ht + 3.0 * foot) / max(-dz, 1e-5));
	let low = (deep + 3.0 * foot) / max(-dz, 1e-5);
	let v00 = tap_plane(t, lin_at(b), tol, low);
	let v10 = tap_plane(t, lin_at(b + vec2<i32>(1, 0)), tol, low);
	let v01 = tap_plane(t, lin_at(b + vec2<i32>(0, 1)), tol, low);
	let v11 = tap_plane(t, lin_at(b + vec2<i32>(1, 1)), tol, low);
	return mix(mix(v00, v10, f.x), mix(v01, v11, f.x), f.y);
}

// One depth tap: the scene `s` is not in front of the plane (`t` <= s + tol) and not more than `low` (view depth) behind it.
fn tap_plane(t: f32, s: f32, tol: f32, low: f32) -> f32 {
	return select(0.0, 1.0, t <= s + tol && s <= t + low);
}

// World xy -> tile coordinates, along the flow (`flow` whole tiles per period: seamless).
fn tile_uv(p: vec2<f32>) -> vec2<f32> {
	return tile_uvs(p, 1.0);
}

// [b135 L2] `tile_uv` at `sc` times the tile frequency (the flow still whole tiles per period: seamless at any scale).
fn tile_uvs(p: vec2<f32>, sc: f32) -> vec2<f32> {
	let q = vec2<f32>(u.sty.y * p.x + u.sty.z * p.y, -u.sty.z * p.x + u.sty.y * p.y) * (u.sty.x * sc);
	return q - vec2<f32>(u.sty.w * u.eye.w, 0.0);
}

// Heat -> emissive colour (gamma space), as tools/lavabook/gen.py `RAMP` previews it.
fn ramp(h: f32) -> vec3<f32> {
	let c0 = vec3<f32>(0.055, 0.040, 0.036);
	let c1 = vec3<f32>(0.20, 0.035, 0.012);
	let c2 = vec3<f32>(0.62, 0.12, 0.015);
	let c3 = vec3<f32>(0.95, 0.36, 0.03);
	let c4 = vec3<f32>(1.00, 0.62, 0.12);
	let c5 = vec3<f32>(1.00, 0.88, 0.50);
	if (h < 0.18) { return mix(c0, c1, h / 0.18); }
	if (h < 0.40) { return mix(c1, c2, (h - 0.18) / 0.22); }
	if (h < 0.62) { return mix(c2, c3, (h - 0.40) / 0.22); }
	if (h < 0.82) { return mix(c3, c4, (h - 0.62) / 0.20); }
	return mix(c4, c5, clamp((h - 0.82) / 0.18, 0.0, 1.0));
}

fn book_at(q: vec2<f32>, gx: vec2<f32>, gy: vec2<f32>) -> vec4<f32> {
	return textureSampleGrad(book, samp, q, gx, gy);
}

// [b134 LV4] How much full-size pixel `px` of the scene before the lava passes looks like the retail lava: a saturated red-orange
// (blue well under red, red not dark), bright yellow hot spots allowed; ~0 for brown / grey platforms, rims, rock and ground.
fn lavaish(px: vec2<f32>) -> f32 {
	let dims = vec2<i32>(textureDimensions(scol));
	let c = max(textureLoad(scol, clamp(vec2<i32>(px), vec2<i32>(0), dims - vec2<i32>(1)), 0).rgb, vec3<f32>(0.0));
	let r = max(c.r, 1e-4);
	let hot = smoothstep(0.8, 1.0, c.r);
	let sat = 1.0 - c.b / r;
	// [b135 L] Very bright lava may be pale (R&C1 Gaspar's cream rims round its rocks: sat ~0.4): the saturation floor falls with the
	// brightness (was 0.3 lower at most), so those rims get the Enhanced surface instead of showing through as pale rings.
	return smoothstep(0.2, 0.38, c.r) * smoothstep(0.6 - 0.42 * hot, 0.76 - 0.42 * hot, sat) * (1.0 - smoothstep(0.92, 1.02, c.g / r));
}

// [b134 LV4] A plate's life from its id (5, 6 or 7 lives per period = 73..102 s, phase from the id): (sink 0..1, re-form glow
// 0..1). 28 % sink completely (11..15 s going down, stay molten, re-form hot and cool), 34 % dip under part way and come back
// up, the rest float. Whole lives per period: seamless.
fn plate_life(id: f32) -> vec2<f32> {
	let n = 5.0 + floor(fract(id * 13.17) * 3.0);
	let lp = fract(n * u.eye.w / PERIOD + id * 7.31);
	let fate = fract(id * 91.7);
	var sinkp = 0.0;
	var reform = 0.0;
	if (fate < 0.28) {
		sinkp = smoothstep(0.40, 0.58, lp) * (1.0 - smoothstep(0.80, 0.87, lp));
		reform = smoothstep(0.80, 0.86, lp) * (1.0 - smoothstep(0.86, 1.0, lp));
	} else if (fate < 0.62) {
		sinkp = (0.3 + 0.3 * fract(id * 5.3)) * smoothstep(0.22, 0.34, lp) * (1.0 - smoothstep(0.52, 0.66, lp));
	}
	return vec2<f32>(sinkp, reform);
}

// [b134 LV4] The slab's height over the lava (0..1 of the relief) at crust texel `s`: the plate's bevelled profile (lavabook G),
// shrunk from the rim and lowered while it sinks.
fn slab(s: vec4<f32>) -> f32 {
	let sk = plate_life(s.b).x;
	let th = 0.08 + 0.85 * sk;
	return smoothstep(th, th + 0.3, s.g) * (0.4 + 0.6 * s.g) * (1.0 - 0.8 * sk);
}

// [b134 LV4] The crust field's slow drift (tile units) at tile point `q`: low-frequency displacement fields scrolled on the clock
// (whole tiles per period). The field changes over a few tiles, so each plate moves nearly rigidly while neighbours drift apart
// and together (about 0.2 m in 10 s at a 9 m tile).
fn crust_drift(q: vec2<f32>) -> vec2<f32> {
	let t = u.eye.w / PERIOD;
	let a = textureSampleLevel(book, samp, q * 0.13 + vec2<f32>(5.0, 3.0) * t, 3.0).a;
	let b = textureSampleLevel(book, samp, q * 0.13 + vec2<f32>(0.37, 0.61) - vec2<f32>(4.0, 6.0) * t, 3.0).a;
	let c = textureSampleLevel(book, samp, q * 0.31 + vec2<f32>(0.71, 0.13) + vec2<f32>(-9.0, 7.0) * t, 3.0).a;
	let d = textureSampleLevel(book, samp, q * 0.31 + vec2<f32>(0.19, 0.83) + vec2<f32>(8.0, 11.0) * t, 3.0).a;
	return (vec2<f32>(a, b) - vec2<f32>(0.5)) * 0.2 + (vec2<f32>(c, d) - vec2<f32>(0.5)) * 0.06;
}

// The crust look where the view ray `d` (forward component 1) meets the plane `top` at world point `p` (view distance `dist`),
// with the tile-space footprint of one pixel (`gx`, `gy`).
// [b134 LV4] The plates are rock SLABS standing out of the lava: the ray marches down through their relief (bevelled sides, flat
// tops: `slab`) to the first slab it meets, so the slabs show lit tops, darker sides glowing from the lava at their foot and
// soft outlines; they drift on `crust_drift`, rock on their own slow tilt and sink / re-form on `plate_life`.
// [b135 L2] `sc`: the tile frequency's scale (1; FAR_SC for the far crust's bigger plates).
fn lava_colour(p: vec2<f32>, d: vec3<f32>, top: f32, dist: f32, gx: vec2<f32>, gy: vec2<f32>, sc: f32) -> vec3<f32> {
	let t = u.eye.w;
	let q = tile_uvs(p, sc);
	// Slow organic warp (the plates' shapes) and the drift, both taken at the plane point (the march moves a few dm from it).
	let wdrift = vec2<f32>(0.0, t / PERIOD);
	let wa = book_at(q * 0.29 + wdrift, gx * 0.29, gy * 0.29).a;
	let wb = book_at(q * 0.29 + vec2<f32>(0.5, 0.5) - wdrift, gx * 0.29, gy * 0.29).a;
	let off = (vec2<f32>(wa, wb) - vec2<f32>(0.5)) * 0.16 + crust_drift(q);
	// The relief march (fixed step count, explicit level: FXC-safe), flattened with distance and capped sideways at grazing views.
	let tile_m = 1.0 / (u.sty.x * sc);
	let hm = RELIEF * tile_m * (1.0 - smoothstep(0.4 * RELIEF_FAR, RELIEF_FAR, dist));
	let hme = min(hm, MARCH_SIDE * -d.z / max(length(d.xy), 1e-4));
	let lod = clamp(log2(max(max(length(gx), length(gy)) * 512.0, 1e-6)), 0.0, 9.0);
	let t0 = (top - u.eye.z) / d.z;
	let t_in = max((top + hme - u.eye.z) / d.z, 0.0);
	var th = t0;
	var tp = t_in;
	var dp = hme;
	var found = false;
	for (var i = 1; i <= MARCH; i++) {
		let tt = mix(t_in, t0, f32(i) / f32(MARCH));
		let z = u.eye.z + d.z * tt - top;
		let dc = z - slab(textureSampleLevel(book, samp, tile_uvs(u.eye.xy + d.xy * tt, sc) + off, lod)) * hme;
		if (!found && dc <= 0.0) {
			found = true;
			th = mix(tp, tt, dp / max(dp - dc, 1e-6));
		}
		tp = tt;
		dp = dc;
	}
	let hz = max(u.eye.z + d.z * th - top, 0.0);
	let qw = tile_uvs(u.eye.xy + d.xy * th, sc) + off;
	let s = book_at(qw, gx, gy);
	let lf = plate_life(s.b);
	let sinkp = lf.x;
	// The molten churn: two swirl reads scrolled against each other (whole tiles per period).
	let s1 = book_at(qw * 1.7 + vec2<f32>(2.0, 1.0) * t / PERIOD, gx * 1.7, gy * 1.7).a;
	let s2 = book_at(qw * 2.3 - vec2<f32>(1.0, 3.0) * t / PERIOD, gx * 2.3, gy * 2.3).a;
	// [b135 L2] The far crust (`sc` < 1) leaves more molten lava between its bigger plates: thinner rims (+0.13 at FAR_SC) and
	// FAR_MELT of the plates (by id) molten through: seen from a cliff the sea reads as the reference's molten orange with dark
	// plates, not a pavement (`b135\L2\runs\t3`, `t4`).
	let thr = 0.08 + 0.85 * sinkp + 0.2 * (1.0 - sc);
	let melted = select(0.0, 1.0 - step(FAR_MELT, fract(s.b * 57.3)), sc < 0.999);
	let crust = smoothstep(thr, thr + 0.27, s.g) * (1.0 - melted);
	// A few plates melt at a time (each its own phase from its id, 3 cycles per period), glowing through and dimming again.
	let melt = smoothstep(0.80, 0.97, wave(3.0, s.b * 43.0) * 0.5 + 0.5) * crust;
	var heat = s.r + (s1 + s2 - 1.0) * 0.20 * (1.0 - crust);
	heat = mix(heat, max(heat, 0.42 + 0.35 * s.r), melt);
	// A sinking plate's edge runs hot and a film of molten lava creeps over it; a re-formed one glows until it cools.
	heat = max(heat, crust * (0.5 * sinkp * (1.0 - smoothstep(thr + 0.05, thr + 0.3, s.g)) + 0.3 * sinkp + 0.55 * lf.y));
	// Where a plate sank (its crust gone where the tile still has it) the molten lava closes over it, a little cooler.
	let gone = (1.0 - crust) * smoothstep(0.03, 0.15, s.g) * smoothstep(0.0, 0.25, sinkp);
	heat = max(heat, gone * (0.58 + 0.25 * (s1 + s2 - 1.0)));
	heat = max(heat, melted * smoothstep(0.03, 0.2, s.g) * (0.55 + 0.25 * (s1 + s2 - 1.0)));
	heat = clamp(heat * (1.0 + 0.04 * wave(31.0, 0.0)), 0.0, 1.0);
	// The slab's normal from its relief (flow frame, metres; a floor of relief far away keeps the shape), turned to the world, and
	// the plate's own slow rocking (more while it sinks).
	let e = 1.5 / 512.0;
	let h0 = slab(s);
	let hx = slab(book_at(qw + vec2<f32>(e, 0.0), gx, gy)) - h0;
	let hy = slab(book_at(qw + vec2<f32>(0.0, e), gx, gy)) - h0;
	let k = max(hm, 0.02 * tile_m) / (e * tile_m);
	let rk = vec2<f32>(sin(TAU * 11.0 * t / PERIOD + s.b * 29.0), cos(TAU * 13.0 * t / PERIOD + s.b * 41.0)) * (0.08 + 0.25 * sinkp);
	let n = normalize(vec3<f32>(flow_world(vec2<f32>(-hx, -hy) * k + rk * crust), 1.0));
	let shade = 0.4 + 0.6 * max(dot(n, normalize(vec3<f32>(0.35, 0.25, 0.9))), 0.0);
	let near_heat = textureSampleLevel(book, samp, qw, 4.0).r;
	// Sides glow from the molten lava at their foot (strongest at the waterline); the tops only from the heat round them.
	let side = 1.0 - smoothstep(0.35, 0.85, n.z);
	let foot = exp(-hz / (0.18 * max(hm, 0.05) + 0.02));
	let under = vec3<f32>(0.95, 0.3, 0.05) * (0.35 * near_heat + side * (0.25 + 0.9 * foot));
	let rock = vec3<f32>(0.17, 0.14, 0.13) * shade * (0.6 + 0.5 * s.g) * (1.0 - 0.35 * side) + under * 0.5;
	let cold = crust * (1.0 - smoothstep(0.25, 0.6, heat));
	return rock * cold + ramp(heat) * (1.0 - 0.6 * cold);
}

@fragment fn fs_surface(v: VO) -> @location(0) vec4<f32> {
	let d = ray(v.pos.xy);
	let h = hit(d);
	if (h.x < 0.0) { return vec4<f32>(0.0); }
	let len = length(d);
	// [b134 LV4] The plane shows where the scene is the retail lava: near the plane (F1's strict height) a fairly lava-coloured
	// pixel, up to `LAVA_TOL` over it a clearly lava-coloured one (lava drawn over its box top: Joba); platforms, rims and ground
	// at the lava's height are not lava-coloured and stay as drawn.
	let lv = lavaish(v.pos.xy);
	// [b156 L] over a trusted ocean a surface more than PIT_DEEP below the plane (a crater) is not lava.
	let deep = select(1e9, PIT_DEEP, u.boxes[2 * i32(h.x) + 1].w > 0.5);
	// [b157] inside a shown crater only the strict test (`in_crater`); over a trusted ocean (`deep` < 1e8: its retail lava is drawn
	// at the plane) only the strict test everywhere: the loose band painted Gaspar's orange sand ~1 m over the plane from steep views.
	let vis = max(shows_plane_hd(v.pos.xy, h.y, len, d.z, PLANE_TOL, deep) * smoothstep(0.12, 0.4, lv), shows_plane_hd(v.pos.xy, h.y, len, d.z, LAVA_TOL, deep) * smoothstep(0.65, 0.9, lv) * (1.0 - max(in_crater(v.pos.xy), select(0.0, 1.0, deep < 1e8))));
	let dist = h.y * len;
	let vs = vscale_of(i32(h.x));
	let a = vis * (1.0 - smoothstep(FADE_NEAR * vs, FAR * vs, dist)) * box_ok(i32(h.x));
	if (a <= 0.002) { return vec4<f32>(0.0); }
	let top = u.boxes[2 * i32(h.x) + 1].x;
	// The pixel's footprint on the plane, exactly (the neighbour rays through the same plane): mips and filtering with no dpdx.
	let p = u.eye.xy + d.xy * h.y;
	let dx = ray(v.pos.xy + vec2<f32>(1.0, 0.0));
	let dy = ray(v.pos.xy + vec2<f32>(0.0, 1.0));
	let px = u.eye.xy + dx.xy * ((top - u.eye.z) / min(dx.z, -1e-5));
	let py = u.eye.xy + dy.xy * ((top - u.eye.z) / min(dy.z, -1e-5));
	let q = tile_uv(p);
	let gx = clamp(tile_uv(px) - q, vec2<f32>(-4.0), vec2<f32>(4.0));
	let gy = clamp(tile_uv(py) - q, vec2<f32>(-4.0), vec2<f32>(4.0));
	// [b135 L2] From a high view the far crust's bigger plates take over (only then: a low view's picture is as before).
	let m = smoothstep(FAR_PLATE0, FAR_PLATE1, dist) * clamp(vs - 1.0, 0.0, 1.0);
	var c = vec3<f32>(0.0);
	if (m < 0.999) { c = lava_colour(p, d, top, dist, gx, gy, 1.0); }
	if (m > 0.001) { c = mix(c, lava_colour(p, d, top, dist, gx * FAR_SC, gy * FAR_SC, FAR_SC), m); }
	return vec4<f32>(c * a, a);
}

// The lava's light on the scene round it: L (orange, with a slow flicker per box), blended as dst * (1 + L).
@fragment fn fs_light(v: VO) -> @location(0) vec4<f32> {
	let d = ray(v.pos.xy);
	let c = vec2<i32>(v.pos.xy * 0.5);
	let ts = lin_at(c);
	let len = length(d);
	let h = hit(d);
	// The lava itself takes no light ([b134 LV4]: also retail lava drawn up to `LAVA_TOL` over the box top, told by its colour).
	if (h.x >= 0.0 && (h.y <= ts + (0.3 + 0.012 * h.y * len) / len || (lavaish(v.pos.xy) > 0.65 && h.y <= ts + (LAVA_TOL + 0.3) / max(-d.z, 1e-5)))) { return vec4<f32>(0.0); }
	let dist = ts * len;
	let vs = vscale();
	if (dist > FAR * vs) { return vec4<f32>(0.0); }
	let p = u.eye.xyz + d * ts;
	let p1 = u.eye.xyz + ray(v.pos.xy + vec2<f32>(2.0, 0.0)) * lin_at(c + vec2<i32>(1, 0));
	let p2 = u.eye.xyz + ray(v.pos.xy + vec2<f32>(0.0, 2.0)) * lin_at(c + vec2<i32>(0, 1));
	var n = cross(p1 - p, p2 - p);
	n = select(vec3<f32>(0.0, 0.0, 1.0), normalize(n), dot(n, n) > 1e-12);
	if (dot(n, u.eye.xyz - p) < 0.0) { n = -n; }
	var l = 0.0;
	let cnt = i32(u.up.w);
	for (var k = 0; k < cnt; k++) {
		let a = u.boxes[2 * k];
		let b = u.boxes[2 * k + 1];
		let above = p.z - b.x;
		let q = vec3<f32>(clamp(p.xy, a.xy, a.zw), b.x);
		let to = q - p;
		let r = length(to);
		if (above < -0.2 || above > u.lit.y || r > u.lit.x) { continue; }
		let dir = select(vec3<f32>(0.0, 0.0, -1.0), to / max(r, 1e-4), r > 0.05);
		let lam = clamp(dot(n, dir) * 0.65 + 0.35, 0.0, 1.0);
		let att = (1.0 - smoothstep(0.3 * u.lit.x, u.lit.x, r)) / (1.0 + 0.35 * r * r) * (1.0 - smoothstep(0.4 * u.lit.y, u.lit.y, above));
		let fl = 1.0 + 0.16 * wave(23.0, b.y) + 0.09 * wave(57.0, 2.0 * b.y);
		l += att * lam * fl * box_ok(k);
	}
	l = min(l, 2.0) * u.lit.z * (1.0 - smoothstep(FADE_NEAR * vs, FAR * vs, dist));
	return vec4<f32>(vec3<f32>(1.0, 0.42, 0.12) * l * 1.1, 0.0);
}

// Particles: instance -> box, a seed, a life of 512 / n s (n whole: seamless), a spawn point near where the camera looks.
struct PO {
	@builtin(position) pos: vec4<f32>,
	@location(0) uv: vec2<f32>,
	@location(1) col: vec4<f32>,
	// view depth, seed
	@location(2) zs: vec2<f32>,
};

fn hash(n: u32) -> f32 {
	var x = n * 747796405u + 2891336453u;
	x = ((x >> ((x >> 28u) + 4u)) ^ x) * 277803737u;
	x = (x >> 22u) ^ x;
	return f32(x) / 4294967295.0;
}

fn corner(vi: u32) -> vec2<f32> {
	let k = vi % 6u;
	let x = select(-1.0, 1.0, k == 1u || k == 2u || k == 4u);
	let y = select(-1.0, 1.0, k == 2u || k == 4u || k == 5u);
	return vec2<f32>(x, y);
}

// A clipped-away vertex (no box for this instance).
fn none() -> PO {
	var o: PO;
	o.pos = vec4<f32>(2.0, 2.0, 0.5, 1.0);
	o.uv = vec2<f32>(0.0);
	o.col = vec4<f32>(0.0);
	o.zs = vec2<f32>(0.0);
	return o;
}

// A camera-facing quad of half size `size` at `p`: clip position and view depth.
fn place(p: vec3<f32>, c: vec2<f32>, size: f32) -> vec4<f32> {
	let w = p + (u.rgt.xyz * c.x + u.up.xyz * c.y) * size;
	let rel = w - u.eye.xyz;
	let z = dot(rel, u.fwd.xyz);
	return vec4<f32>(dot(rel, u.rgt.xyz) / u.fwd.w, dot(rel, u.up.xyz) / u.rgt.w, 0.5 * z, z);
}

fn behind_scene(pos: vec2<f32>, z: f32) -> bool {
	return lin_at(vec2<i32>(pos * 0.5)) < z - 0.05;
}

@fragment fn fs_ember(v: PO) -> @location(0) vec4<f32> {
	if (behind_scene(v.pos.xy, v.zs.x)) { discard; }
	let r2 = dot(v.uv, v.uv);
	let a = exp(-r2 * 5.0) + 0.6 * exp(-r2 * 30.0);
	return vec4<f32>(v.col.rgb * a, 0.0);
}

// ---------------------------------------------------------------- [LV3] floating rocks (rocks.rs has the design)

// One rock at this moment (rocks.rs `Rock`, the twin of `state`): flow-frame centre `q` and its life's drift ends `q0` / `q1`.
struct Rock {
	q: vec2<f32>,
	q0: vec2<f32>,
	q1: vec2<f32>,
	size: f32,
	sink: f32,
	temp: f32,
	yaw: f32,
	tilt: f32,
	tax: f32,
	bob: f32,
	variant: u32,
	present: bool,
};

fn rock_at(c: vec2<i32>) -> Rock {
	let cell = u.rock.x;
	let kk = i32(u.rock.y);
	var ix = c.x;
	if (kk > 0) { ix = ((c.x % kk) + kk) % kk; }
	let s0 = (bitcast<u32>(ix) * 73856093u) ^ (bitcast<u32>(c.y) * 19349663u);
	let hn = min(u32(hash(s0 + 1u) * 4.0), 3u);
	let n = select(select(select(8.0, 6.0, hn == 2u), 5.0, hn == 1u), 4.0, hn == 0u);
	let h0 = hash(s0 + 2u);
	let x = u.eye.w * n / PERIOD + h0;
	let cyc = u32(floor(x)) % u32(n);
	let ph = fract(x);
	let s1 = s0 ^ (cyc * 2654435769u + 1013904223u);
	var r: Rock;
	r.present = hash(s1 + 1u) < u.rock2.y;
	r.variant = min(u32(hash(s1 + 2u) * f32(ROCK_VARIANTS)), ROCK_VARIANTS - 1u);
	let hz = hash(s1 + 3u);
	r.size = min(0.55 + 1.1 * hz * hz, 0.5 * cell);
	let jit = (vec2<f32>(hash(s1 + 4u), hash(s1 + 5u)) - vec2<f32>(0.5)) * 0.5 * cell;
	let fate = hash(s1 + 6u);
	let d = 0.35 + 0.35 * hash(s1 + 7u);
	let rr = 0.03 + 0.03 * hash(s1 + 8u);
	let yaw0 = hash(s1 + 9u) * TAU;
	let bobn = 29.0 + floor(hash(s0 + 3u) * 24.0);
	r.bob = sin(TAU * bobn * u.eye.w / PERIOD + hash(s0 + 4u) * TAU);
	let v = f32(max(kk, 0)) * cell / PERIOD;
	let base = (vec2<f32>(c) + vec2<f32>(0.5)) * cell + jit;
	let t0 = (floor(x) - h0) * PERIOD / n;
	r.q = base + vec2<f32>(v * u.eye.w, 0.0);
	r.q0 = base + vec2<f32>(v * t0, 0.0);
	r.q1 = base + vec2<f32>(v * (t0 + PERIOD / n), 0.0);
	var sink = 1.0 - smoothstep(0.0, rr, ph) + smoothstep(0.9, 0.98, ph);
	if (fate >= 0.8) {
		sink += smoothstep(0.45, 0.6, ph) - smoothstep(0.9, 0.98, ph);
	} else if (fate >= 0.5) {
		sink += d * (smoothstep(0.3, 0.42, ph) - smoothstep(0.6, 0.72, ph));
	}
	r.sink = clamp(sink, 0.0, 1.0);
	r.temp = max(1.0 - smoothstep(0.5 * rr, rr + 0.12, ph), 0.9 * r.sink);
	let side = select(-1.0, 1.0, hash(s1 + 10u) < 0.5);
	r.yaw = yaw0 + 0.4 * (ph - 0.5);
	r.tilt = r.sink * 0.22 * side + 0.04 * r.bob;
	r.tax = yaw0 * 1.7;
	return r;
}

// Flow frame -> world xy (the inverse of `tile_uv`'s turn).
fn flow_world(q: vec2<f32>) -> vec2<f32> {
	return vec2<f32>(u.sty.y * q.x - u.sty.z * q.y, u.sty.z * q.x + u.sty.y * q.y);
}

fn in_box(p: vec2<f32>, a: vec4<f32>, m: f32) -> bool {
	return p.x >= a.x + m && p.x <= a.z - m && p.y >= a.y + m && p.y <= a.w - m;
}

// [b134 LV4] Whether world point `p` lies in a box other than `k` whose top is within 0.3 m of `top` (boxes split by place, or a
// sheet's cells, that meet edge to edge are one lava for the rocks).
fn open_past(p: vec2<f32>, top: f32, k: i32) -> bool {
	let n = i32(u.up.w);
	var other = false;
	for (var j = 0; j < n; j++) {
		if (j != k && abs(u.boxes[2 * j + 1].x - top) < 0.3 && in_box(p, u.boxes[2 * j], 0.0)) { other = true; }
	}
	return other;
}

// [b134 LV4] The room (m) round `w` in box `k`: the distance to its nearest edge that does not run on into another box of its height.
fn room_in(w: vec2<f32>, k: i32) -> f32 {
	let a = u.boxes[2 * k];
	let top = u.boxes[2 * k + 1].x;
	let r1 = select(w.x - a.x, 1e9, open_past(vec2<f32>(a.x - 0.5, w.y), top, k));
	let r2 = select(a.z - w.x, 1e9, open_past(vec2<f32>(a.z + 0.5, w.y), top, k));
	let r3 = select(w.y - a.y, 1e9, open_past(vec2<f32>(w.x, a.y - 0.5), top, k));
	let r4 = select(a.w - w.y, 1e9, open_past(vec2<f32>(w.x, a.w + 0.5), top, k));
	return min(min(r1, r2), min(r3, r4));
}

// The box the rock floats in now (its top is the rock's lava) and the room round it there: (box index or -1, room m).
// [b134 LV4] Was: only the box that held the rock's WHOLE drift path this life (6..11 m along the flow), so the narrow boxes of
// level 14 got rocks only near their far ends. Now any box under the rock; a rock that drifts towards an edge sinks before it
// (`rock_settled`).
fn rock_box(r: Rock) -> vec2<f32> {
	let w = flow_world(r.q);
	let n = i32(u.up.w);
	var best = vec2<f32>(-1.0, 0.0);
	for (var k = 0; k < n; k++) {
		if (best.x < 0.0 && in_box(w, u.boxes[2 * k], 0.0) && box_ok(k) > 0.5) { best = vec2<f32>(f32(k), room_in(w, k)); }
	}
	return best;
}

// [b134 LV4] The rock with the edge's sink: fully under 0.7 x its size before the lava's edge, sinking over the 2.5 m before that
// (the drift brings it there in ~15 s), hot while it goes down.
fn rock_settled(r: Rock, room: f32) -> Rock {
	var o = r;
	o.sink = max(r.sink, 1.0 - smoothstep(0.7 * r.size, 0.7 * r.size + 2.5, room));
	o.temp = max(r.temp, 0.9 * o.sink);
	return o;
}

// The rock's centre (world) and scale, for box `k`.
fn rock_centre(r: Rock, k: i32) -> vec4<f32> {
	let top = u.boxes[2 * k + 1].x;
	let zc = top + r.size * (FLOAT_Z - SINK_Z * r.sink + BOB_Z * r.bob);
	return vec4<f32>(flow_world(r.q), zc, r.size * (1.0 - SHRINK * r.sink));
}

// The window's cell of instance `ii` (or none: x = 1 << 30).
fn rock_cell(ii: u32) -> vec2<i32> {
	let side = u32(u.rock2.x);
	if (ii >= side * side) { return vec2<i32>(1 << 30, 0); }
	return vec2<i32>(i32(u.rock.z) + i32(ii % side), i32(u.rock.w) + i32(ii / side));
}

// Turn `o` by the rock's yaw (about z) and then its tilt (about the horizontal axis at angle `tax`).
fn rock_turn(o: vec3<f32>, r: Rock) -> vec3<f32> {
	let cy = cos(r.yaw);
	let sy = sin(r.yaw);
	let v = vec3<f32>(cy * o.x - sy * o.y, sy * o.x + cy * o.y, o.z);
	let ax = vec3<f32>(cos(r.tax), sin(r.tax), 0.0);
	let c = cos(r.tilt);
	return v * c + cross(ax, v) * sin(r.tilt) + ax * dot(ax, v) * (1.0 - c);
}

struct RO {
	@builtin(position) pos: vec4<f32>,
	@location(0) wp: vec3<f32>,
	@location(1) nw: vec3<f32>,
	@location(2) o: vec3<f32>,
	@location(3) no: vec3<f32>,
	// crack, occlusion, temperature, distance fade
	@location(4) info: vec4<f32>,
	// lava top, size
	@location(5) info2: vec2<f32>,
};

fn no_rock() -> RO {
	var o: RO;
	o.pos = vec4<f32>(2.0, 2.0, 0.5, 1.0);
	o.wp = vec3<f32>(0.0);
	o.nw = vec3<f32>(0.0, 0.0, 1.0);
	o.o = vec3<f32>(0.0);
	o.no = vec3<f32>(0.0, 0.0, 1.0);
	o.info = vec4<f32>(0.0);
	o.info2 = vec2<f32>(0.0);
	return o;
}

@vertex fn vs_rock(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> RO {
	let c = rock_cell(ii);
	if (c.x == (1 << 30)) { return no_rock(); }
	let r0 = rock_at(c);
	if (!r0.present) { return no_rock(); }
	let kb = rock_box(r0);
	if (kb.x < 0.0) { return no_rock(); }
	let k = i32(kb.x);
	let r = rock_settled(r0, kb.y);
	let ce = rock_centre(r, k);
	let top = u.boxes[2 * k + 1].x;
	// Wholly under the lava (the tilt lifts an edge by at most sin(0.26) of the radius), too far or behind the eye: nothing.
	if (ce.z + ce.w * (ROCK_TOP + 0.26) < top) { return no_rock(); }
	let rel_c = ce.xyz - u.eye.xyz;
	let dist = length(rel_c);
	if (dist > ROCK_FAR + ce.w || dot(rel_c, u.fwd.xyz) < -1.5 * ce.w) { return no_rock(); }
	// [b135 L] Not where something solid stands over its spot (a pillar, a platform, the walkway, a ledge: tour 134 A `mv_sheet.jpg`).
	// [b136 L3] RV135 n1: after the cheap culls (5 depth + colour taps per vertex only for rocks that may show).
	if (covered(vec3<f32>(ce.xy, top), ce.w)) { return no_rock(); }
	let at = (r.variant * ROCK_VERTS + min(vi, ROCK_VERTS - 1u)) * 3u;
	let pxy = unpack2x16snorm(rockv[at]);
	let pza = unpack2x16snorm(rockv[at + 1u]);
	let nc = unpack4x8snorm(rockv[at + 2u]);
	let ob = vec3<f32>(pxy, pza.x);
	let w = ce.xyz + rock_turn(ob * ce.w, r);
	let rel = w - u.eye.xyz;
	let z = dot(rel, u.fwd.xyz);
	var o: RO;
	o.pos = vec4<f32>(dot(rel, u.rgt.xyz) / u.fwd.w, dot(rel, u.up.xyz) / u.rgt.w, ROCK_NEAR, z);
	o.wp = w;
	o.nw = rock_turn(nc.xyz, r);
	o.o = ob;
	o.no = nc.xyz;
	o.info = vec4<f32>(nc.w * 0.5 + 0.5, pza.y * 0.5 + 0.5, r.temp, 1.0 - smoothstep(ROCK_FADE0, ROCK_FAR, dist));
	o.info2 = vec2<f32>(top, r.size);
	return o;
}

// [b135 L] Whether something solid stands over lava point `c` (the box top under a rock or an ember, radius `r`): of 5 taps (the
// point and 4 at 0.6 r round it) none shows lava (the scene at the plane in the lava's colour, `lavaish`), and one shows a scene
// point more than 0.12 m above the plane within 1 + 0.5 r of the tap (also the low round platforms of level 14) (a pillar or platform round it, the walkway or a ledge over it; an object far in front of
// it does not count). Half-size linear depth (`lin`, vertex-readable). Taps off screen or behind the eye count neither way.
fn covered(c: vec3<f32>, r: f32) -> bool {
	var hit = false;
	for (var j = 0; j < 5; j++) {
		let a = f32(j) * 1.5707963;
		let p = vec3<f32>(c.xy + select(vec2<f32>(cos(a), sin(a)) * 0.6 * r, vec2<f32>(0.0), j == 4), c.z);
		let rel = p - u.eye.xyz;
		let z = dot(rel, u.fwd.xyz);
		if (z < 0.3) { continue; }
		let px = vec2<f32>((dot(rel, u.rgt.xyz) / (z * u.fwd.w) * 0.5 + 0.5) * u.size.x, (0.5 - dot(rel, u.up.xyz) / (z * u.rgt.w) * 0.5) * u.size.y);
		if (px.x < 0.0 || px.y < 0.0 || px.x >= u.size.x || px.y >= u.size.y) { continue; }
		let ts = lin_at(vec2<i32>(px * 0.5));
		if (ts >= z - (0.35 + 0.015 * z) && lavaish(px) > 0.3) { return false; }
		let w = u.eye.xyz + ray(px) * ts;
		if (w.z > c.z + 0.12 && length(w.xy - p.xy) < 1.0 + 0.5 * r) { hit = true; }
	}
	return hit;
}

// The scene's view depth at full-size pixel `px` (the main depth's sample 0; the sky far away).
fn scene_z(px: vec2<f32>) -> f32 {
	let dims = vec2<i32>(textureDimensions(depth_ms));
	let d = textureLoad(depth_ms, clamp(vec2<i32>(px), vec2<i32>(0), dims - vec2<i32>(1)), 0);
	let n = u.rock2.z;
	let f = u.rock2.w;
	return select(n * f / (f - d * (f - n)), 1e9, d >= 1.0);
}

fn rtex_at(q: vec2<f32>, g: vec2<f32>, h: vec2<f32>) -> vec4<f32> {
	return textureSampleGrad(rtex, samp, q, g, h);
}

@fragment fn fs_rock(v: RO) -> @location(0) vec4<f32> {
	// Texture reads first (uniform control flow): triplanar detail in object space, 0.65 repeats a unit.
	let no = normalize(v.no);
	var tw = pow(abs(no), vec3<f32>(4.0));
	tw = tw / (tw.x + tw.y + tw.z);
	let oq = v.o * 0.65;
	let gx = dpdx(oq);
	let gy = dpdy(oq);
	let t = rtex_at(oq.yz, gx.yz, gy.yz) * tw.x + rtex_at(oq.xz, gx.xz, gy.xz) * tw.y + rtex_at(oq.xy, gx.xy, gy.xy) * tw.z;
	let h = v.wp.z - v.info2.x;
	let size = v.info2.y;
	let zf = ROCK_NEAR / max(v.pos.z, 1e-6);
	// Under the lava, or behind what the scene drew there: not shown.
	if (h < 0.0 || scene_z(v.pos.xy) < zf - (0.03 + 0.004 * zf)) { discard; }
	let nw = normalize(v.nw);
	let ao = v.info.y;
	let temp = v.info.z;
	// Dark basalt, darker in the cracks and pores; lit by a neutral key from above, the lava's glow from below and round it
	// (strongest near the surface), a warm grazing rim.
	let alb = mix(vec3<f32>(0.10, 0.088, 0.08), vec3<f32>(0.34, 0.30, 0.27), t.r) * (1.0 - 0.55 * t.g) * (1.0 - 0.35 * t.a) * (0.5 + 0.5 * ao);
	let key = vec3<f32>(0.62, 0.6, 0.6) * (0.12 + max(dot(nw, normalize(vec3<f32>(0.35, 0.25, 0.9))), 0.0));
	let below = clamp(0.5 - 0.5 * nw.z, 0.0, 1.0);
	let glow = vec3<f32>(1.0, 0.42, 0.12) * u.lit.z * (0.15 + 1.5 * below) * (0.5 + 1.4 * exp(-h / (0.4 * size + 0.2)));
	let vd = normalize(u.eye.xyz - v.wp);
	let rim = pow(1.0 - abs(dot(vd, nw)), 3.0);
	var col = alb * (key + glow + vec3<f32>(0.16, 0.08, 0.04)) * 1.4 + vec3<f32>(1.0, 0.45, 0.15) * (0.35 * rim * (0.6 + 0.4 * ao));
	// Heat: the waterline band, the cracks (more when the rock is hot: just risen or sinking) and the whole body when hot.
	let wl = exp(-h / (0.05 + 0.06 * size));
	let cr = max(v.info.x, t.g);
	let crh = cr * smoothstep(0.35, 0.9, cr) * (0.3 + 0.7 * temp) * (0.4 + 0.6 * exp(-h / (0.7 * size)));
	let body = temp * 0.6 * (0.45 + 0.55 * exp(-h / size));
	let heat = clamp(max(max(wl * 0.97, crh * 0.92), body) * (1.0 + 0.04 * wave(31.0, 0.0)), 0.0, 1.0);
	col = col * (1.0 - 0.7 * smoothstep(0.3, 0.8, heat)) + ramp(heat) * smoothstep(0.1, 0.55, heat);
	let a = v.info.w;
	return vec4<f32>(col * a, a);
}

// A hot rock's top for ember `id` in its life `cyc` (xyz, 1) or (0, 0, 0, 0) when the picked cell has none.
fn rock_spawn(id: u32, cyc: u32) -> vec4<f32> {
	let side = u32(u.rock2.x);
	if (side == 0u) { return vec4<f32>(0.0); }
	let pick = u32(hash(id * 2246822519u + cyc * 3266489917u) * f32(side * side));
	let c = rock_cell(min(pick, side * side - 1u));
	let r0 = rock_at(c);
	if (!r0.present) { return vec4<f32>(0.0); }
	let kb = rock_box(r0);
	if (kb.x < 0.0) { return vec4<f32>(0.0); }
	let k = i32(kb.x);
	let r = rock_settled(r0, kb.y);
	if (r.temp < 0.3) { return vec4<f32>(0.0); }
	let ce = rock_centre(r, k);
	let top = u.boxes[2 * k + 1].x;
	let s = vec2<f32>(hash(id * 7919u + cyc * 31u), hash(id * 104729u + cyc * 17u)) * 2.0 - vec2<f32>(1.0);
	return vec4<f32>(ce.xy + s * 0.5 * ce.w, max(top, ce.z + ce.w * ROCK_TOP * 0.7), 1.0);
}
