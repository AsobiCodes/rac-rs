// [PC] Dynamic shadows (sunshadow.rs; u.sun.w = 0 when off, and nothing below runs).

// [PC] build 118 C3 (sunshadow/tiles.rs): per cascade the dilated (min, max) depth of TILE x TILE map texels; read only while
// fract(u.sun_q.z) is set (tiles.rs `write_flag`; RAC_C3=0 never sets it).
@group(0) @binding(11) var sun_tile: texture_2d_array<f32>;

// The (min, max) depth of every texel a tap of `sun_pcf` / `sun_thin`'s centre tap at map point uv can touch (tiles.rs: TILE 4).
fn sun_tile_at(uv: vec2<f32>, k: i32) -> vec2<f32> {
	let n = vec2<i32>(textureDimensions(sun_tile)) - vec2<i32>(1);
	let t = clamp(vec2<i32>(floor(uv * u.sun_bias.w)) / 4, vec2<i32>(0), n);
	return textureLoad(sun_tile, t, k, 0).xy;
}

// One map layer at map point uv, receiver depth z: the blocked fraction (High: 4x4 hardware PCF taps half a texel off the grid: a
// smooth 5-texel edge instead of 3x3's stair steps; Medium 3x3, Low 2x2: u.sun_q.x is the kernel side).
fn sun_pcf(uv: vec2<f32>, layer: i32, z: f32) -> f32 {
	let ts = 1.0 / u.sun_bias.w;
	let n = i32(u.sun_q.x);
	let h = (u.sun_q.x - 1.0) * 0.5;
	var lit = 0.0;
	for (var y = 0; y < n; y++) {
		for (var x = 0; x < n; x++) {
			lit += textureSampleCompareLevel(sun_map, sun_cmp, uv + (vec2<f32>(f32(x), f32(y)) - h) * ts, layer, z);
		}
	}
	return 1.0 - lit / (u.sun_q.x * u.sun_q.x);
}

// [PC] b104 KN (Damosel's overhead pipes laid long hard stripes over the plaza): under R&C2's raised light (u.sun_texel.w = 2) a
// receiver blocked only by something at least SUN_THIN_H m above it takes no shadow where that blocker is thin: lit on both sides
// within SUN_THIN_R m along a map axis (a pipe, cable, beam, pole top: narrower than about 2 x SUN_THIN_R). A wide blocker (a building's
// roof, a canopy, an arch's deck) keeps its whole shadow, a low one (Ratchet, crates, a pillar's foot) too. Returns the part to drop.
const SUN_THIN_H: f32 = 3.0;
// Damosel 18 [C] (b104/KN runs dam_*): the plaza stripes were 4 pipe-arch ties (r 9.2 m, box z 109.8..122.4 over a floor at 110: their
// bottom passes the roof rule) whose overhead spans are ~0.4 m thick; 0.6 drops them; Barlow 0188, Endako 0145 / 0152, Notak 0270,
// Oozla 0014, Grelbin keep their pictures (mean luma within 0.1). A constant: sun_q.w belongs to texfilter.
const SUN_THIN_R: f32 = 0.6;
// `mm`: the tile's (min, max) (`sun_tile_at`), or (-1, 2) = no tile test: the centre tap's exact value where the tile decides it.
fn sun_thin(uv: vec2<f32>, k: i32, z: f32, mm: vec2<f32>) -> f32 {
	let zh = z - SUN_THIN_H * u.sun_bias[k] / u.sun_texel[k];
	let o = SUN_THIN_R / (u.sun_texel[k] * u.sun_bias.w);
	if (max(zh, 0.0) <= mm.x) { return 0.0; }
	var c = 1.0;
	if (zh <= mm.y) { c = 1.0 - textureSampleCompareLevel(sun_map, sun_cmp, uv, k, zh); }
	if (c <= 0.0) { return 0.0; }
	let lx = min(textureSampleCompareLevel(sun_map, sun_cmp, uv + vec2<f32>(o, 0.0), k, zh), textureSampleCompareLevel(sun_map, sun_cmp, uv - vec2<f32>(o, 0.0), k, zh));
	let ly = min(textureSampleCompareLevel(sun_map, sun_cmp, uv + vec2<f32>(0.0, o), k, zh), textureSampleCompareLevel(sun_map, sun_cmp, uv - vec2<f32>(0.0, o), k, zh));
	return c * max(lx, ly);
}

// The first cascade whose map holds p answers, every caster at full strength however far it stands (no fade by blocker
// distance: a fade cut shadows off halfway, stacked half shadows under whole ones and lit odd patches of rooms; a roof darkens
// what it covers, indoors are dark). p moves 2 texels towards the light first (no acne under the 4x4 kernel); the last
// cascade fades out at its rim.
fn sun_occ(p: vec3<f32>) -> f32 {
	let nc = i32(u.sun_q.z);
	for (var k = 0; k < nc; k++) {
		let q = u.sun_vp[k] * vec4<f32>(p - u.sun.xyz * (u.sun_texel[k] * 2.0), 1.0);
		let e = max(abs(q.x), abs(q.y));
		if (e < 0.98 && q.z > 0.0 && q.z < 1.0) {
			let uv = vec2<f32>(q.x * 0.5 + 0.5, 0.5 - q.y * 0.5) * u.sun_q.y;
			let z = q.z - u.sun_bias[k];
			// [PC] build 118 C3: all texels the taps touch pass (exactly 0) / fail (exactly 1): no taps (sunshadow/tiles.rs).
			var mm = vec2<f32>(-1.0, 2.0);
			// (|uv| < 1e6 as a bit test, so no-NaN compilers cannot fold it: a NaN / Inf uv takes the full PCF path; review b118 B n2, RV120 n1)
			if (fract(u.sun_q.z) > 0.25 && all((bitcast<vec2<u32>>(uv) & vec2<u32>(0x7fffffffu)) < vec2<u32>(0x49742400u))) { mm = sun_tile_at(uv, k); }
			var occ = 1.0;
			if (max(z, 0.0) <= mm.x) { occ = 0.0; } else if (z <= mm.y) { occ = sun_pcf(uv, k, z); }
			if (occ > 0.0 && u.sun_texel.w >= 1.5) { occ *= 1.0 - sun_thin(uv, k, z, mm); }
			if (k == nc - 1) { occ *= 1.0 - smoothstep(0.8, 0.98, e); }
			return occ;
		}
	}
	return 0.0;
}

// [PC] b103 W4: how much of the cast shadow a world face takes (u.sun_texel.w = 2, `Looks::sun_face_test`; else 1): its geometric
// normal (screen derivatives of p, turned towards the eye as flit.wgsl does) against the light, 0 at N.L <= 0, smooth to 1 at 0.25
// (a wall facing the 75 deg light square on has 0.26). A face turned away from the light is painted in its own shade already and,
// under a light the level was not painted from, stood in its own cast shadow (R&C2 Endako 0145, Barlow 0188).
// [b103 K] review A-m4: `n` = cross(dpdx(p), dpdy(p)), taken by the fragment ENTRY before any branch (WGSL derivative uniformity) and
// passed in; this function takes no derivative.
fn sun_face(p: vec3<f32>, n: vec3<f32>) -> f32 {
	let ln = length(n);
	if (u.sun_texel.w < 1.5 || ln <= 1e-12) { return 1.0; }
	var d = dot(n, -u.sun.xyz) / ln;
	if (dot(n, u.eye.xyz - p) < 0.0) { d = -d; }
	return smoothstep(0.0, 0.25, d);
}

// Baked world colour under a dynamic shadow: 2002's vertex colours already hold the painted shadows, so the shadow takes
// STRENGTH x how lit the colour is (a painted shadow takes none). [b103 W4] x `sun_face`; `gn` = the entry's geometric normal (K m4).
fn sun_baked(shade: vec3<f32>, p: vec3<f32>, gn: vec3<f32>) -> vec3<f32> {
	let face = sun_face(p, gn);
	if (u.sun.w <= 0.0 || face <= 0.0) { return shade; }
	let lum = dot(shade, vec3<f32>(0.2126, 0.7152, 0.0722));
	if (lum <= 0.3) { return shade; }
	return shade * (1.0 - sun_occ(p) * u.sun.w * face * smoothstep(0.3, 0.8, lum));
}

// [PC] b103 W6: `sun_baked` for a world texel of alpha `a` (`world_alpha`, 1 = 0x80): under the face test's flag (u.sun_texel.w = 2,
// R&C2's raised light) a see-through texel takes the cast shadow by how opaque it is: none up to 0.75 (the terrain's z-write cut
// 0x60), all at 1. Glass lets the light through: Aranos' teal glass floor went grey under casters above it (b103 W5 [C]). Flag 0 / 1
// (R&C1, painted-sun levels): `sun_baked` as it was (mix by 1 = the shadowed colour exactly).
fn sun_baked_a(shade: vec3<f32>, p: vec3<f32>, gn: vec3<f32>, a: f32) -> vec3<f32> {
	let k = select(1.0, smoothstep(0.75, 1.0, a), u.sun_texel.w >= 1.5);
	if (k <= 0.0) { return shade; }
	return mix(shade, sun_baked(shade, p, gn), k);
}

// `sun_baked` without the face test: the grass cards (vegfx/shader.rs), whose card normal says nothing about the ground's light.
fn sun_baked_flat(shade: vec3<f32>, p: vec3<f32>) -> vec3<f32> {
	if (u.sun.w <= 0.0) { return shade; }
	let lum = dot(shade, vec3<f32>(0.2126, 0.7152, 0.0722));
	// [PC] speed (exact): below luminance 0.3 the smoothstep is exactly 0, so the shadow term is x * 0 = 0 and the colour stays
	// `shade * 1.0`: the 4x4 PCF (up to 3 cascades) is not run for a painted-dark fragment.
	if (lum <= 0.3) { return shade; }
	return shade * (1.0 - sun_occ(p) * u.sun.w * smoothstep(0.3, 0.8, lum));
}

// Lit moby under a dynamic shadow: it keeps its ambient and loses its directional light.
fn sun_lit(i: VOut) -> vec3<f32> {
	if (u.sun.w <= 0.0) { return i.lit; }
	return i.amb + (i.lit - i.amb) * (1.0 - sun_occ(i.w) * min(u.sun.w * 1.4, 1.0));
}

