
// ---------------------------------------------------------------- [b134 LV5] the air over the lava (lavafx.rs item 5)
// Appended to lavafx.wgsl (one module). The box check (`fs_boxes`, its own pass into `okt`), then after the fog: the heat / steam
// veil (`vs_veil` / `fs_veil`), steam wisps (`vs_wisp` / `fs_wisp`) and embers (`vs_ember`, `fs_ember` in lavafx.wgsl). Embers and
// wisps live on WORLD cells of windows round the look point (not a count per box): a sea gets as many near the eye as a pool.
// Everything on the fire clock (whole cycles per 512 s period: seamless, still in a pause).

// One texel per box: 1 = its top is lava where it can be seen, 0 = not (written by `fs_boxes`; group 1 so that pass can write it).
@group(1) @binding(0) var okt: texture_2d<f32>;

const EMB_NEAR: u32 = 20u;
const EMB_FAR: u32 = 16u;
const EMB_CELL_NEAR: f32 = 3.0;
const EMB_CELL_FAR: f32 = 9.0;
const WISP_SIDE: u32 = 10u;
const WISP_CELL: f32 = 6.0;
// The box check's grid (taps per side) and the veil's most opacity.
const OK_GRID: i32 = 5;
const OK_REACH: f32 = 80.0;
// [b135 L] Density 0.09 -> 0.17, the crust's share 0.12 -> 0.3, more light than cover, height 2.5 -> 3 m (lavafx.rs `air`): build
// 134's veil barely showed on level 14, Snivelak or Gaspar (tour 134 A item 1, B `gas_crop.jpg`). Tried on Gaspar (`b135\L\runs1`):
// 0.3 washed the whole view yellow, 0.12 hardly showed, 0.2 read as the reference's warm haze.
const VEIL_MAX: f32 = 0.5;
// The veil's density per metre of path at the lava over the hottest crust (x `air.y`).
const VEIL_DENS: f32 = 0.17;
const VEIL_CRUST: f32 = 0.3;
// [b157 A] How far to either side (m) `molten`'s second set of taps lies.
const MOLTEN_SIDE: f32 = 3.0;
const VEIL_SIDE: f32 = 6.0;

// [b136 L3] The texel is the check's state with hysteresis (`fs_boxes`): >= 0.5 = the box draws. Every reader gets 0 or 1, never a
// fraction (no dimmed half-Enhanced frames).
fn box_ok(k: i32) -> f32 {
	return step(0.5, textureLoad(okt, vec2<i32>(k, 0), 0).r);
}

// The veil's height (`air.z`). [b135 L2] Not scaled with the view: a deeper layer from a cliff washed the whole sea yellow.
// [b157 A] Over a trusted ocean the layer is VEIL_TALL x higher (and VEIL_DENS / VEIL_TALL thinner: the same haze column, spread up) so its
// top thins out over a long distance instead of standing as a sheet (the owner, build 156: "a visible wall ... make it slightly higher
// to dilute it"). Other boxes keep build 135's height.
const VEIL_TALL: f32 = 1.5;
fn veil_tall(k: i32) -> f32 {
	return select(1.0, VEIL_TALL, u.boxes[2 * k + 1].w > 0.5);
}
fn veil_h(k: i32) -> f32 {
	return u.air.z * veil_tall(k);
}

// [b137 L3] The frame's boxes are toxic sludge (lavafx/fumes.rs; `lit.w`): a thin patchy green veil low over it and slow drifting
// green wisps, no embers (lavafx's surface, light and rocks are not drawn).
fn toxic() -> bool {
	return u.lit.w > 0.5;
}

// [b137 L3] The toxic air's patchiness at world xy `p` (0..1): the crust tile's swirl noise on two drifting scales (about 30 and
// 11 m), so the fumes gather in drifting banks with clear gaps between them, never one flat slab (R64's lesson).
fn fume_patch(p: vec2<f32>) -> f32 {
	let per = u.eye.w / PERIOD;
	let a = textureSampleLevel(book, samp, p / 31.0 + vec2<f32>(3.0, -2.0) * per, 4.0).a;
	let b = textureSampleLevel(book, samp, p / 11.0 - vec2<f32>(5.0, 4.0) * per, 3.0).a;
	return smoothstep(0.42, 0.72, a * 0.65 + b * 0.35);
}

fn box_top(k: i32) -> f32 {
	return u.boxes[2 * k + 1].x;
}

// The first checked box over world xy `p` (-1: none).
fn box_at(p: vec2<f32>) -> i32 {
	let n = i32(u.up.w);
	var best = -1;
	for (var k = 0; k < n; k++) {
		if (best < 0 && in_box(p, u.boxes[2 * k], 0.0) && box_ok(k) > 0.5) { best = k; }
	}
	return best;
}

// The crust tile's heat at world xy `p` at mip `lod` (the hot rivers and pools, blurred by the mip).
fn heat_at(p: vec2<f32>, lod: f32) -> f32 {
	return textureSampleLevel(book, samp, tile_uv(p), lod).r;
}

// [b136 L3] Hysteresis of the box check (R65: Gaspar's ocean box was voted off for 2..4 frames at a time while the camera turned,
// and the retail lava flashed between Enhanced frames): a kept box needs `OK_DROP_N` frames in a row of a bad vote to drop, a dropped
// one `OK_RISE_N` of a clear vote to come back; a box no previous slot matches (lavafx.rs `link`) votes afresh; a trusted box (the
// pack's declared lava ocean) is never checked. In the pass `okt` is the PREVIOUS frame's target (gpu.rs ping-pong).
const OK_DROP: f32 = 6.0 / 255.0;
const OK_RISE: f32 = 11.0 / 255.0;

// The box check (one texel per box): the box top's 5 x 5 grid projected to the screen; a tap where the scene stands in front is
// unknown, one where the scene lies at the plane counts as lava by its retail colour (`lavaish`), one where the scene lies behind
// the plane (lava that writes no depth, or real lava far below a box that is no lava) counts half. No visible tap: kept.
@fragment fn fs_boxes(v: VO) -> @location(0) vec4<f32> {
	let k = i32(v.pos.x);
	if (k >= i32(u.up.w) || u.boxes[2 * k + 1].w > 0.5) { return vec4<f32>(1.0); }
	let m = box_vote(k);
	let j = i32(u.boxes[2 * k + 1].z);
	if (j < 0) { return vec4<f32>(select(0.0, 1.0, m > 0.5)); }
	let p = textureLoad(okt, vec2<i32>(j, 0), 0).r;
	var s: f32;
	if (p >= 0.5) {
		s = select(p - OK_DROP, 1.0, m > 0.05);
		s = select(0.0, s, s >= 0.5);
	} else {
		s = select(0.0, p + OK_RISE, m > 0.95);
		s = select(s, 1.0, s >= 0.5);
	}
	return vec4<f32>(s);
}

// This frame's vote of box `k` (0..1; 1 when no tap of its top can be seen).
fn box_vote(k: i32) -> f32 {
	let a = u.boxes[2 * k];
	let top = box_top(k);
	// [b135 L] The grid over the part of the box within OK_REACH of the eye (the whole box if none): Snivelak's sea box is ~2.9 km
	// wide, its 5 x 5 grid put taps ~580 m apart on far shores at the plane's height (brown: no lava) and the box failed (tour 134
	// A item 1: Snivelak's lava flat from the cliffs; RAC_LAVAFX_LOG run `b135\L\runs\s16c`).
	var lo = max(a.xy, u.eye.xy - vec2<f32>(OK_REACH));
	var hi = min(a.zw, u.eye.xy + vec2<f32>(OK_REACH));
	if (any(hi <= lo)) {
		lo = a.xy;
		hi = a.zw;
	}
	var known = 0.0;
	var lava = 0.0;
	for (var j = 0; j < OK_GRID * OK_GRID; j++) {
		let g = (vec2<f32>(f32(j % OK_GRID), f32(j / OK_GRID)) + vec2<f32>(0.5)) / f32(OK_GRID);
		let rel = vec3<f32>(mix(lo, hi, g), top) - u.eye.xyz;
		let z = dot(rel, u.fwd.xyz);
		if (z < 0.3) { continue; }
		let px = vec2<f32>((dot(rel, u.rgt.xyz) / (z * u.fwd.w) * 0.5 + 0.5) * u.size.x, (0.5 - dot(rel, u.up.xyz) / (z * u.rgt.w) * 0.5) * u.size.y);
		if (px.x < 0.0 || px.y < 0.0 || px.x >= u.size.x || px.y >= u.size.y) { continue; }
		let ts = lin_at(vec2<i32>(px * 0.5));
		let tol = 0.35 + 0.015 * z;
		if (ts < z - tol) { continue; }
		known += 1.0;
		lava += smoothstep(0.2, 0.5, lavaish(px)) * select(1.0, 0.5, ts > z + tol);
	}
	if (known < 0.5) { return 1.0; }
	return smoothstep(0.12, 0.3, lava / known);
}

// ---- the veil: per box a quad over the screen rect of its slab (top .. top + air.z)

// [b135 L] The near plane (view depth, m) the slab is clipped at for its screen rect.
const VEIL_NEAR: f32 = 0.05;

// A view-space point (`rel` from the eye, view depth `z` > 0) in clip x / y.
fn veil_q(rel: vec3<f32>, z: f32) -> vec2<f32> {
	return vec2<f32>(dot(rel, u.rgt.xyz) / (z * u.fwd.w), dot(rel, u.up.xyz) / (z * u.rgt.w));
}

struct VVO {
	@builtin(position) pos: vec4<f32>,
	@location(0) @interpolate(flat) k: u32,
};

@vertex fn vs_veil(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VVO {
	var o: VVO;
	o.k = ii;
	o.pos = vec4<f32>(2.0, 2.0, 0.5, 1.0);
	if (i32(ii) >= i32(u.up.w) || u.air.y <= 0.0) { return o; }
	let a = u.boxes[2 * i32(ii)];
	let top = box_top(i32(ii));
	// [b135 L] RV134 A m2: the slab's screen rect from its corners in front of the near plane and the points where its 12 edges cross
	// it (was: the whole screen as soon as one corner lay behind the eye, also with all 8 behind). None in front: no quad.
	var rel: array<vec3<f32>, 8>;
	var zc: array<f32, 8>;
	for (var c = 0u; c < 8u; c++) {
		let p = vec3<f32>(select(a.x, a.z, (c & 1u) != 0u), select(a.y, a.w, (c & 2u) != 0u), select(top, top + veil_h(i32(ii)), (c & 4u) != 0u));
		rel[c] = p - u.eye.xyz;
		zc[c] = dot(rel[c], u.fwd.xyz);
	}
	var lo = vec2<f32>(1e9);
	var hi = vec2<f32>(-1e9);
	var front = 0u;
	for (var c = 0u; c < 8u; c++) {
		if (zc[c] >= VEIL_NEAR) {
			front += 1u;
			let q = veil_q(rel[c], zc[c]);
			lo = min(lo, q);
			hi = max(hi, q);
		}
		for (var b = 1u; b < 8u; b = b << 1u) {
			let e = c | b;
			if ((c & b) == 0u && (zc[c] < VEIL_NEAR) != (zc[e] < VEIL_NEAR)) {
				let x = rel[c] + (rel[e] - rel[c]) * ((VEIL_NEAR - zc[c]) / (zc[e] - zc[c]));
				let q = veil_q(x, VEIL_NEAR);
				lo = min(lo, q);
				hi = max(hi, q);
			}
		}
	}
	if (front == 0u) { return o; }
	lo = clamp(lo, vec2<f32>(-1.0), vec2<f32>(1.0));
	hi = clamp(hi, vec2<f32>(-1.0), vec2<f32>(1.0));
	if (hi.x <= lo.x || hi.y <= lo.y) { return o; }
	let c = corner(vi) * 0.5 + vec2<f32>(0.5);
	o.pos = vec4<f32>(mix(lo, hi, c), 0.5, 1.0);
	return o;
}

// The ray's view-depth interval inside [lo, hi] along one axis (eye `e`, ray component `d`), intersected with `t`.
fn slab_clip(t: vec2<f32>, e: f32, d: f32, lo: f32, hi: f32) -> vec2<f32> {
	if (abs(d) < 1e-6) { return select(vec2<f32>(1.0, 0.0), t, e >= lo && e <= hi); }
	let a = (lo - e) / d;
	let b = (hi - e) / d;
	return vec2<f32>(max(t.x, min(a, b)), min(t.y, max(a, b)));
}

// [b136 L3] The molten share under the ray's segment `t` (view depths) inside the slab of box top `top`: four points of it projected
// straight down onto the lava plane, each lava where the scene there shows the plane (not in front of it) and has the retail lava's
// colour (`lavaish`, as the box check's taps), weighted by the layer's density at the point (low points count most). Dry ground in
// the box (R&C1 Gaspar's ocean box spans the whole level: the sand islands lie a metre over it) and lava hidden behind it give 0.
fn molten(t: vec2<f32>, d: vec3<f32>, top: f32, hs: f32) -> f32 {
	var w = 0.0;
	var s = 0.0;
	var ws = 0.0;
	var ss = 0.0;
	// [b157 A] 8 taps: the 4 along the ray, and the same 4 pushed MOLTEN_SIDE m to either side (alternating), at half weight, kept apart: the
	// result is the larger of the ray's own lava share and the share over the whole set, so the veil never gets thinner than before over
	// lava and fades out over a few metres past the lava's edge instead of standing as a sheet along the shore (u2_steam).
	let perp = normalize(vec2<f32>(-d.y, d.x) + vec2<f32>(1e-6, 0.0));
	for (var i = 0; i < 8; i++) {
		let j = i & 3;
		let side = select(0.0, select(-1.0, 1.0, (j & 1) == 0) * MOLTEN_SIDE, i >= 4);
		let sw = select(1.0, 0.5, i >= 4);
		var p = u.eye.xyz + d * mix(t.x, t.y, 0.12 + 0.26 * f32(j));
		p = vec3<f32>(p.xy + perp * side, p.z);
		let wz = sw * exp(-max(p.z - top, 0.0) / hs);
		let rel = vec3<f32>(p.xy, top) - u.eye.xyz;
		let z = dot(rel, u.fwd.xyz);
		var lv = 0.0;
		if (z > 0.3) {
			let px = vec2<f32>((dot(rel, u.rgt.xyz) / (z * u.fwd.w) * 0.5 + 0.5) * u.size.x, (0.5 - dot(rel, u.up.xyz) / (z * u.rgt.w) * 0.5) * u.size.y);
			// [b156 L] and not a pit more than PIT_DEEP below the plane (`shows_plane_hd`); [b157 A] review m1: the pit bound as a HEIGHT converted to
			// view depth (the pixel ray's depth per metre of height is z / (eye.z - top)), was a flat 0.4 m + 1.5 % of the depth
			let ls = lin_at(vec2<i32>(px * 0.5));
			if (px.x >= 0.0 && px.y >= 0.0 && px.x < u.size.x && px.y < u.size.y && ls >= z - (0.35 + 0.015 * z) && (toxic() || ls <= z + 0.1 + 0.015 * z + (PIT_DEEP + 0.1) * z / max(u.eye.z - top, 0.3))) {
				lv = select(smoothstep(0.2, 0.5, lavaish(px)), 1.0, toxic());
			}
		}
		if (i < 4) {
			w += wz;
			s += wz * lv;
			// [b157] review m6: the ray's own share is already full lava: the side taps cannot raise the max, skip their 8 texture loads
			if (i == 3 && s >= w * 0.9999) {
				return s / max(w, 1e-4);
			}
		} else {
			ws += wz;
			ss += wz * lv;
		}
	}
	return max(s / max(w, 1e-4), (s + ss) / max(w + ws, 1e-4));
}

// [b136 L3] The most density-weighted path (m) a ray takes in over a trusted ocean: a level ray from inside the layer over a wide lake reads as a slight
// steam, not a wall (R64: "the steam is flat around a certain height").
const VEIL_PATH: f32 = 5.0;

// A soft warm layer over the MOLTEN lava (`molten`), `air.z` high, density falling off exponentially with the height (scale 0.45 x
// that) and [b136 L3] to 0 at the layer's top (was cut there: a hard flat line across the view from inside or near the layer, R64),
// x the crust's heat under it, slowly billowing. The optical depth along the ray between the slab's entry and the plane or the scene
// (whichever is nearer) is integrated in closed form, at most `VEIL_PATH`, x the molten share under that stretch: no veil over dry
// ground (R64: the sand far from the lava washed yellow), seen against walls behind a pool only where the ray passed over the pool.
@fragment fn fs_veil(v: VVO) -> @location(0) vec4<f32> {
	let k = i32(v.k);
	let ok = box_ok(k);
	let d = ray(v.pos.xy);
	let len = length(d);
	let a = u.boxes[2 * k];
	let top = box_top(k);
	let hh = veil_h(k);
	let hs = 0.45 * hh;
	// [b135 L] The full-size depth (was the half-size one: a stair-stepped veil edge along platforms in front of the lava).
	let ts = scene_z(v.pos.xy);
	var t = vec2<f32>(0.0, ts);
	t = slab_clip(t, u.eye.z, d.z, top, top + hh);
	t = slab_clip(t, u.eye.x, d.x, a.x, a.z);
	t = slab_clip(t, u.eye.y, d.y, a.y, a.w);
	// Texture reads before any early out (uniform control flow is not needed for Level reads, but keep the shape simple).
	// [b156 L] Near the horizontal the entry / exit pick blends (was a switch at d.z = 0: a hard line across the view where a ray
	// turned from looking down (far end) to looking up (near end, faded out) over a lava field), from the horizon to 9 degrees
	// above it (`edge_on`); also for the heat sample point (review m2).
	let edge_on = smoothstep(0.0, 0.16, d.z / len);
	let tl = mix(t.y, t.x, edge_on);
	let pl = u.eye.xy + d.xy * max(tl, 0.0);
	let pm = u.eye.xy + d.xy * max(0.5 * (t.x + t.y), 0.0);
	let heat = 0.6 * heat_at(pl, 5.0) + 0.4 * heat_at(pm * 0.37, 3.0);
	let per = u.eye.w / PERIOD;
	let n1 = textureSampleLevel(book, samp, pm / 7.0 + vec2<f32>(2.0, 1.0) * 9.0 * per, 3.0).a;
	let n2 = textureSampleLevel(book, samp, pl / 4.3 - vec2<f32>(1.0, 3.0) * 5.0 * per, 3.0).a;
	if (t.y <= t.x || ok <= 0.01) { return vec4<f32>(0.0); }
	// The molten share, the soft top and the path cap only over the pack's lava oceans (`trusted`: R&C1 Gaspar's level-wide ocean,
	// where R64 was seen); R&C2's pools (level 14, Snivelak) keep build 135's approved veil.
	let tr = u.boxes[2 * k + 1].w > 0.5;
	var mo = 1.0;
	if (tr) { mo = molten(t, d, top, hs); }
	if (mo <= 0.002) { return vec4<f32>(0.0); }
	let za = clamp(u.eye.z + d.z * t.x - top, 0.0, hh);
	let zb = clamp(u.eye.z + d.z * t.y - top, 0.0, hh);
	let zl = min(za, zb);
	// Density exp(-z / hs) - exp(-hh / hs): 0 at the layer's top.
	let et = select(0.0, exp(-hh / hs), tr);
	var path: f32;
	if (abs(d.z * (t.y - t.x)) > 1e-3) {
		path = hs * (exp(-zl / hs) - exp(-max(za, zb) / hs)) / abs(d.z) - et * (t.y - t.x);
	} else {
		path = (t.y - t.x) * (exp(-0.5 * (za + zb) / hs) - et);
	}
	path = min(max(path, 0.0) * len, select(1e9, VEIL_PATH * veil_tall(k), tr));
	var hot = smoothstep(0.2, 0.75, heat);
	if (toxic()) { hot = fume_patch(pm); } // [b137 L3] banks, not the crust's heat
	let billow = 0.35 + 1.3 * smoothstep(0.2, 0.8, n1) * (0.5 + n2);
	let tau = VEIL_DENS / veil_tall(k) * u.air.y * (VEIL_CRUST + (1.0 - VEIL_CRUST) * hot) * billow * path * mo;
	let dist = tl * len;
	// [b157 A] No sheet edge at the box's sides either: the cover fades out over `VEIL_SIDE` m inside them (trusted oceans only).
	let inside = min(min(pm.x - a.x, a.z - pm.x), min(pm.y - a.y, a.w - pm.y));
	let side_f = select(1.0, smoothstep(0.0, VEIL_SIDE, inside), tr);
	let near = mix(smoothstep(0.5, 2.0, t.y * len), smoothstep(0.5, 2.0, t.x * len), edge_on);
	// [b135 L2] From a high view (`vscale` > 1) a grazing ray crosses tens of metres of the layer: its most cover falls with the scale
	// (0.5 -> 0.23 from Snivelak's cliffs), or the whole sea reads as a yellow wash (`b135\L2\runs\t1`). [b136 L3] The box's own scale.
	let vs = vscale_of(k);
	let tox = select(1.0, 0.55, toxic()); // [b137 L3] a thin veil over the sludge
	let al = min(1.0 - exp(-tau * tox), VEIL_MAX * tox / vs) * ok * (1.0 - smoothstep(FADE_NEAR * vs, FAR * vs, dist)) * near * side_f;
	// Lit from below: yellow-orange over the hot parts, deeper orange over the crust; brighter low over the lava.
	// [b135 L] More light than cover (x1.35 over 0.8 of the alpha): the glow lifts the lava under it towards yellow and lights the
	// walls / crust seen through it, as heated air over lava does.
	// [b135 L2] Deeper orange from a high view (ramp 0.8 / 0.98 -> 0.68 / 0.86 from scale 2 up): the reference's warm orange haze.
	let warm = 0.12 * clamp(vs - 1.0, 0.0, 1.0);
	let col = mix(ramp(0.8 - warm), ramp(0.98 - warm), hot) * (0.8 + 0.6 * exp(-zl / hs));
	if (toxic()) {
		// [b137 L3] Lit from below by the sludge's glow: dark olive where thin, a sickly lime in the banks, brighter low over it.
		let tc = mix(vec3<f32>(0.05, 0.13, 0.015), vec3<f32>(0.22, 0.5, 0.05), hot) * (0.75 + 0.6 * exp(-zl / hs));
		return vec4<f32>(tc * al * 1.1, al * 0.75);
	}
	return vec4<f32>(col * al * 1.35, al * 0.8);
}

// ---- world-cell windows for the wisps and embers

// The point `ahead` m along the view's horizontal forward (the eye when looking straight down).
fn look_xy(ahead: f32) -> vec2<f32> {
	let f2 = u.fwd.xy;
	let fl = length(f2);
	return select(u.eye.xy, u.eye.xy + f2 / max(fl, 1e-4) * ahead, fl > 0.05);
}

// The first cell of a `side` x `side` window of `cell` m cells centred on the look point 0.35 x the window's width ahead.
fn window0(side: u32, cell: f32) -> vec2<i32> {
	return vec2<i32>(floor(look_xy(0.35 * f32(side) * cell) / cell)) - vec2<i32>(i32(side / 2u));
}

// How far out in its window cell `c` lies (0 centre, 1 edge): particles fade before the edge, so a moving window shows no pop.
fn edge(c: vec2<i32>, w0: vec2<i32>, side: u32) -> f32 {
	let h = f32(side) * 0.5;
	let r = abs(vec2<f32>(c - w0) + vec2<f32>(0.5) - vec2<f32>(h)) / h;
	return max(r.x, r.y);
}

fn chash(c: vec2<i32>, salt: u32) -> u32 {
	return (bitcast<u32>(c.x) * 73856093u) ^ (bitcast<u32>(c.y) * 19349663u) ^ (salt * 83492791u);
}

// Soft warm steam puffs rising off the hot parts, lit from below, one per 6 m cell at most (fewer over the crust).
@vertex fn vs_wisp(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> PO {
	if (ii >= WISPS || u.air.w <= 0.0) { return none(); }
	// [b135 L2] Cells, reach, rise and size grow with the view scale (a sea from a cliff).
	let vs = vscale();
	let wcell = WISP_CELL * vs;
	let w0 = window0(WISP_SIDE, wcell);
	let c = w0 + vec2<i32>(i32(ii % WISP_SIDE), i32(ii / WISP_SIDE));
	let e = edge(c, w0, WISP_SIDE);
	let ch = chash(c, 3u);
	let h0 = hash(ch);
	let cycles = 40.0 + 8.0 * floor(hash(ch + 5u) * 3.0);
	let life = u.eye.w * cycles / PERIOD + h0;
	let ph = fract(life);
	let sd = ch ^ ((u32(floor(life)) % u32(cycles)) * 2654435761u);
	let xy = (vec2<f32>(c) + vec2<f32>(hash(sd + 11u), hash(sd + 13u))) * wcell;
	let k = box_at(xy);
	let tx = toxic();
	let heat = select(heat_at(xy, 4.0), fume_patch(xy), tx);
	if (k < 0 || hash(sd + 7u) >= u.air.w) { return none(); }
	let hot = smoothstep(0.25, 0.7, heat);
	if (hash(sd + 17u) > select(0.2 + 0.8 * hot, 0.1 + 0.9 * hot, tx)) { return none(); }
	let top = box_top(k);
	// [b137 L3] Toxic wisps creep low (0.3..1.2 m up) and drift sideways with the banks.
	let rise = select((1.5 + 3.5 * hash(sd + 19u)) * vs, (0.3 + 0.9 * hash(sd + 19u)) * vs, tx);
	let drift2 = select(vec2<f32>(u.sty.y, u.sty.z) * 0.8 + vec2<f32>(0.4, 0.2), vec2<f32>(1.6, -1.0) * (0.6 + 0.8 * hash(sd + 29u)), tx);
	let p = vec3<f32>(xy + drift2 * ph, top + 0.15 + rise * ph);
	let z = dot(p - u.eye.xyz, u.fwd.xyz);
	if (z < 0.5) { return none(); }
	let dist = length(p - u.eye.xyz);
	let size = (1.0 + 2.6 * ph) * (0.7 + 0.6 * hash(sd + 23u)) * (1.0 + dist / 60.0) * select(1.0, 1.5, tx);
	let a = u.air2.x * 0.32 * pow(sin(3.14159 * ph), 0.8) * (0.35 + 0.65 * hot) * (1.0 - smoothstep(0.7, 1.0, e)) * (1.0 - smoothstep(55.0 * vs + vlift(), 80.0 * vs + vlift(), dist)) * smoothstep(1.5, 4.0, dist) * box_ok(k);
	let under = exp(-(p.z - top) / 2.5);
	var o: PO;
	o.uv = corner(vi);
	o.pos = place(p, o.uv, size);
	o.col = vec4<f32>(mix(vec3<f32>(0.5, 0.3, 0.16), vec3<f32>(1.0, 0.64, 0.24), under * (0.4 + 0.6 * hot)), a);
	if (tx) { o.col = vec4<f32>(mix(vec3<f32>(0.08, 0.2, 0.03), vec3<f32>(0.3, 0.62, 0.08), under * (0.4 + 0.6 * hot)), a * 0.8); }
	o.zs = vec2<f32>(z, h0 + ph * 0.25);
	return o;
}

@fragment fn fs_wisp(v: PO) -> @location(0) vec4<f32> {
	let r = length(v.uv);
	let n = textureSampleLevel(book, samp, v.uv * 0.35 + vec2<f32>(v.zs.y * 7.0, v.zs.y * 3.0), 2.0).a;
	let shape = (1.0 - smoothstep(0.3, 1.0, r)) * smoothstep(0.35, 0.75, n + 0.25 * (1.0 - r));
	// Soft against what stands in front: thins out within 1.5 m of the scene behind it.
	let soft = clamp((lin_at(vec2<i32>(v.pos.xy * 0.5)) - v.zs.x) / 1.5, 0.0, 1.0);
	let a = v.col.a * shape * soft;
	// A little more light than cover: the steam glows with the lava under it.
	return vec4<f32>(v.col.rgb * a * 1.3, a);
}

// Embers: a near window (20 x 20 cells of 3 m) and a far one (16 x 16 of 9 m, its cells inside the near window skipped); at most
// one ember per cell and life (3.2..5.3 s), mostly off the molten parts; the far ones bigger and brighter (seen to ~90 m).
@vertex fn vs_ember(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> PO {
	let nn = EMB_NEAR * EMB_NEAR;
	if (ii >= EMBERS || u.air.x <= 0.0) { return none(); }
	let far = ii >= nn;
	let j = select(ii, ii - nn, far);
	let side = select(EMB_NEAR, EMB_FAR, far);
	// [b135 L2] Cells, reach and size grow with the view scale (a sea from a cliff); the pixel floors stay.
	let vs = vscale();
	let cell = select(EMB_CELL_NEAR, EMB_CELL_FAR, far) * vs;
	let w0 = window0(side, cell);
	let c = w0 + vec2<i32>(i32(j % side), i32(j / side));
	let e = edge(c, w0, side);
	if (far) {
		let lo = vec2<f32>(window0(EMB_NEAR, EMB_CELL_NEAR * vs)) * (EMB_CELL_NEAR * vs);
		let hi = lo + vec2<f32>(f32(EMB_NEAR) * EMB_CELL_NEAR * vs);
		let mid = (vec2<f32>(c) + vec2<f32>(0.5)) * cell;
		if (all(mid > lo) && all(mid < hi)) { return none(); }
	}
	let ch = chash(c, select(1u, 2u, far));
	let h0 = hash(ch);
	let cycles = 96.0 + 32.0 * floor(hash(ch + 5u) * 3.0);
	let life = u.eye.w * cycles / PERIOD + h0;
	let ph = fract(life);
	let cyc = u32(floor(life)) % u32(cycles);
	let sd = ch ^ (cyc * 2654435761u);
	var xy = (vec2<f32>(c) + vec2<f32>(hash(sd + 11u), hash(sd + 13u))) * cell;
	let kb = box_at(xy);
	var heat = heat_at(xy, 3.0);
	var zb = 0.0;
	var ok = 0.0;
	if (kb >= 0) {
		zb = box_top(kb);
		ok = box_ok(kb);
	}
	// [LV3] Every third near ember rises off a hot rock (just risen or sinking) when its pick has one.
	if (!far && ii % 3u == 0u) {
		let rs = rock_spawn(ii, cyc);
		if (rs.w > 0.5) {
			xy = rs.xy;
			zb = rs.z;
			ok = 1.0;
			heat = 1.0;
		}
	}
	if (ok <= 0.0 || hash(sd + 7u) >= u.air.x || hash(sd + 17u) > 0.15 + 0.85 * smoothstep(0.3, 0.75, heat)) { return none(); }
	// [b135 L] None out of lava covered by the walkway, a platform or a pillar (tour 134 A: an ember on level 14's walkway).
	if (covered(vec3<f32>(xy, zb), 0.3)) { return none(); }
	let rise = select(1.2 + 2.6 * hash(sd + 19u), 2.0 + 4.0 * hash(sd + 19u), far) * vs;
	let sway = vec2<f32>(sin(ph * 5.0 + h0 * TAU), cos(ph * 4.0 + h0 * 9.0)) * 0.35 * ph;
	let drift = vec2<f32>(u.sty.y, u.sty.z) * 0.6 * ph;
	let p = vec3<f32>(xy + sway + drift, zb + 0.05 + rise * (1.0 - (1.0 - ph) * (1.0 - ph)));
	let z = dot(p - u.eye.xyz, u.fwd.xyz);
	if (z < 0.3) { return none(); }
	// Small embers stay at least about one pixel wide (the far ones nearly two).
	// [b135 L] near 0.03..0.065 -> 0.045..0.09 m, floors 1.4 / 1.8 -> 2 / 2.4 px, brighter: build 134's barely showed from a cliff.
	// [b135 L2] From a high view the pixel floors grow with the view scale (2 / 2.4 -> 5.8 / 6.9 px from Snivelak's cliffs), the
	// glow with its root and the reach by the eye's height (`vlift`): ~45 embers were in view there, but 2 px dots on the bright lava
	// faded by distance did not show (magenta run `b135\L2\runs\d2`; `t5`, `t6` hardly).
	let size = max(select(0.045 + 0.045 * hash(sd + 23u), 0.08 + 0.07 * hash(sd + 23u), far) * vs, z * u.rgt.w * u.size.w * select(2.0, 2.4, far) * (1.0 + 1.6 * (vs - 1.0)));
	let dist = length(p - u.eye.xyz);
	let reach = select(vec2<f32>(40.0, 60.0), vec2<f32>(70.0, 95.0), far) * vs + vec2<f32>(vlift());
	let fade = smoothstep(0.0, 0.08, ph) * (1.0 - smoothstep(0.5, 1.0, ph)) * (1.0 - smoothstep(0.75, 1.0, e)) * (1.0 - smoothstep(reach.x, reach.y, dist)) * ok;
	var o: PO;
	o.uv = corner(vi);
	o.pos = place(p, o.uv, size);
	o.col = vec4<f32>(mix(vec3<f32>(1.0, 0.86, 0.48), vec3<f32>(0.92, 0.22, 0.04), ph) * fade * select(2.2, 3.0, far) * sqrt(vs), 1.0);
	o.zs = vec2<f32>(z, h0);
	return o;
}
