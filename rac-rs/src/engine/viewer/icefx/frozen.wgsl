// [PC] build 137 I (ledger R73): the frozen-lake look of terrain textures the pack lists (`Pack::ice_textures`; R&C2 Siberius' blue
// frost ice floor, which read as flat murky water). The draw carries the mark `(i.metal & 3) == 2` (metalfx.rs `ice_flag`); the look
// runs while the ice gate is on (`u.eye.w` >= 1.5, icefx.rs `flag`: Lighting Enhanced, a level with ice) and only inside `tfrag_rgb`.
//
// Retail's texel x baked colour stays the base; it is cooled and given depth, and these are added:
//  - a refracted view into the ice (the pattern planes sit at depths below the surface and shift with the view direction: parallax),
//    holding long hairline cracks, a finer second crack set, and trapped air bubbles with a bright rim,
//  - hoarfrost patches and frost streaks on the surface,
//  - a Fresnel sky reflection (the level's fog / horizon colour toward a cool zenith), a glossy highlight that follows the camera,
//  - sparkling facets.
// Everything is fixed in world space (no time term): nothing moves or flickers by itself; the fine layers fade out by the pixel's
// footprint so they never shimmer when far away.

const FZ_TINT: vec3<f32> = vec3<f32>(0.80, 0.92, 1.0);
const FZ_DEEP: vec3<f32> = vec3<f32>(0.60, 0.80, 1.06);

fn fz_h2(p: vec2<f32>) -> vec2<f32> {
	let q = vec2<f32>(dot(p, vec2<f32>(127.1, 311.7)), dot(p, vec2<f32>(269.5, 183.3)));
	return fract(sin(q) * 43758.5453);
}

fn fz_h1(p: vec2<f32>) -> f32 {
	return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

fn fz_vn(p: vec2<f32>) -> f32 {
	let ip = floor(p);
	let f = fract(p);
	let u2 = f * f * (3.0 - 2.0 * f);
	let a = fz_h1(ip);
	let b = fz_h1(ip + vec2<f32>(1.0, 0.0));
	let c = fz_h1(ip + vec2<f32>(0.0, 1.0));
	let d = fz_h1(ip + vec2<f32>(1.0, 1.0));
	return mix(mix(a, b, u2.x), mix(c, d, u2.x), u2.y);
}

fn fz_fbm(p: vec2<f32>) -> f32 {
	return 0.5 * fz_vn(p) + 0.3 * fz_vn(p * 2.03 + 11.7) + 0.2 * fz_vn(p * 4.11 + 3.1);
}

// Cellular noise: x = distance to the nearest feature point, y = distance to the second nearest minus the first (0 on a cell border),
// z = the nearest cell's hash, w = the nearest cell's second hash.
fn fz_vor(p: vec2<f32>) -> vec4<f32> {
	let ip = floor(p);
	let fp = fract(p);
	var d1 = 8.0;
	var d2 = 8.0;
	var id = vec2<f32>(0.0);
	for (var y = -1; y <= 1; y = y + 1) {
		for (var x = -1; x <= 1; x = x + 1) {
			let g = vec2<f32>(f32(x), f32(y));
			let h = fz_h2(ip + g);
			let d = distance(g + h, fp);
			if (d < d1) { d2 = d1; d1 = d; id = h; } else if (d < d2) { d2 = d; }
		}
	}
	return vec4<f32>(d1, d2 - d1, id.x, id.y);
}

fn frozen_look(i: VOut, rgb: vec3<f32>, gn: vec3<f32>) -> vec3<f32> {
	if (u.eye.w < 1.5 || (i.metal & 3u) != 2u) { return rgb; }
	let ln = length(gn);
	let ev = u.eye.xyz - i.w;
	let dist = length(ev);
	if (ln < 1e-12 || dist < 1e-3) { return rgb; }
	let more = select(0.0, 1.0, u.eye.w > 2.5);
	let v = ev / dist;
	var n = gn / ln;
	if (dot(n, v) < 0.0) { n = -n; }
	let ndv = clamp(dot(n, v), 0.03, 1.0);
	// The pixel's footprint on the ice (world units): the fine layers fade out beyond what a pixel can resolve.
	let px = sqrt(ln / max(ndv, 0.1));
	// The view ray bent into the ice (index 1.31): the pattern planes are met a little to the side, deeper = further.
	let rr = refract(-v, n, 1.0 / 1.31);
	let rz = max(abs(dot(rr, n)), 0.25);
	let p0 = i.w.xy;
	let pa = p0 + rr.xy * (0.35 / rz);
	let pb = p0 + rr.xy * (0.9 / rz);
	let pc = p0 + rr.xy * (0.6 / rz);

	// Long hairline cracks (about 1.6 m cells), most borders hidden; a finer set deeper down.
	let s1 = 0.45;
	let c1 = fz_vor(pa * s1);
	let w1 = 0.03 + px * s1 * 0.8;
	let k1 = (1.0 - smoothstep(0.0, w1, c1.y)) * step(0.55, c1.z) * (1.0 - smoothstep(0.12, 0.45, px * s1));
	let s2 = 2.1;
	let c2 = fz_vor(pb * s2);
	let w2 = 0.045 + px * s2 * 0.8;
	let k2 = (1.0 - smoothstep(0.0, w2, c2.y)) * step(0.72, c2.z) * (1.0 - smoothstep(0.12, 0.45, px * s2));

	// Trapped air bubbles: a quarter of the cells of a 0.4 m grid, a bright rim round a faintly lighter disc.
	let s3 = 2.7;
	let c3 = fz_vor(pc * s3);
	let r3 = 0.07 + 0.14 * c3.w;
	let present = step(0.70, c3.z) * (1.0 - smoothstep(0.1, 0.4, px * s3));
	let disc = (1.0 - smoothstep(r3 * 0.85, r3, c3.x)) * present;
	let rim = disc * smoothstep(r3 * 0.40, r3 * 0.85, c3.x);

	// Depth: a broad slow pattern says how deep the ice is here (deeper = darker, bluer, clearer).
	let deep = fz_fbm(p0 * 0.17 + 5.3);
	// Hoarfrost on the surface: patches and fine streaks.
	let hoar = smoothstep(0.52, 0.78, fz_fbm(p0 * 0.45 + 40.0));
	let streak_p = vec2<f32>(p0.x * 0.8 + p0.y * 0.35, p0.y * 4.5 - p0.x * 0.5);
	let streak = smoothstep(0.58, 0.85, fz_fbm(streak_p)) * (1.0 - smoothstep(0.2, 0.9, px * 3.0));

	// Base: cooled toward clear ice, deeper = darker and bluer.
	let lum = dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
	var col = mix(rgb, vec3<f32>(lum) * FZ_TINT * 1.1, 0.25);
	col = col * mix(vec3<f32>(1.0), FZ_DEEP, clamp(deep * 1.3, 0.0, 1.0) * 0.7);
	// Frost whitens the surface where it settled (never past the base's own brightness range).
	let frost = clamp(hoar * 0.55 + streak * 0.45, 0.0, 0.8);
	col = mix(col, vec3<f32>(0.78, 0.88, 0.98) * (0.45 + 0.9 * lum), frost * 0.55);

	// Inner structure (added light scattering off the cracks, bubbles): less where frost covers the surface.
	let inner = (1.0 - frost * 0.7);
	let scatter = (0.20 * k1 + 0.09 * k2 + 0.10 * disc + 0.28 * rim) * inner;
	col = col + FZ_TINT * scatter * clamp(lum * 2.0 + 0.2, 0.25, 1.0) * (0.9 + 0.5 * more);

	// Glossy surface: a Fresnel sky reflection, a camera-following highlight and sparkles.
	let fres = 0.04 + 0.96 * pow(1.0 - ndv, 5.0);
	let rf = reflect(-v, n);
	let horizon = u.fog_colour.rgb;
	let zenith = mix(horizon, vec3<f32>(0.55, 0.72, 1.0), 0.6);
	let sky = mix(horizon, zenith, clamp(rf.z * 1.4, 0.0, 1.0));
	let gloss_k = 1.0 - frost * 0.8;
	col = col + sky * (fres * 0.6 + 0.03) * gloss_k;
	let lc = normalize(v + vec3<f32>(0.0, 0.0, 0.6));
	let spec = pow(max(dot(n, normalize(lc + v)), 0.0), 60.0);
	col = col + FZ_TINT * spec * 0.55 * gloss_k;
	let cell = floor(i.w * 3.2);
	let h = fract(sin(vec3<f32>(dot(cell, vec3<f32>(127.1, 311.7, 74.7)), dot(cell, vec3<f32>(269.5, 183.3, 246.1)), dot(cell, vec3<f32>(113.5, 271.9, 124.6)))) * 43758.5453);
	let fnrm = normalize(n + (h - 0.5) * 1.1);
	let spark = pow(max(dot(reflect(-v, fnrm), lc), 0.0), 260.0) * step(0.82, h.x) * (1.0 - smoothstep(0.2, 0.7, px * 3.2));
	col = col + FZ_TINT * spark * (1.2 + 1.2 * more);
	return max(col, vec3<f32>(0.0));
}
