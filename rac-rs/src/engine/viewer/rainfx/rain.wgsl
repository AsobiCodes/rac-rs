// [PC] b137 R: the Enhanced rain (rainfx/mod.rs). Three instanced draws without vertex buffers in the particle pass:
// vs_streak / fs_streak: thin motion-blurred streaks in three depth layers (near big and fast, far fine and dense), each layer a box
//   of drops wrapped around the eye in WORLD space (a drop stays put while the camera moves), falling along the game's own rain
//   direction (wind slant), lit by the game's rain colour and the frame's effect lights, faded near the eye and at the box edge,
//   hidden under the level's roof map (roof.rs); per drop a length and a brightness, a few catch the light (highlights);
// vs_curtain / fs_curtain (b137 R3): the far rain sheet, two rings of tall panels round the eye (fixed in world angle) carrying a
//   procedural pattern of falling streaks plus a thin haze, soft against the scene depth, hidden under the roof map;
// vs_splash / fs_splash: splashes at random world points around the eye: on a flat water plane of the frame = expanding ripple
//   rings; else the surface the camera sees in that column (a short march down the scene depth from the column's roof top) = a
//   crown with bounce droplets, never narrower than a share of the picture height.
// Gusts (b137 R3): bands of denser rain with a stronger lean drift slowly along a fixed world wind (`gust_at`), for streaks,
//   curtain and splashes alike. Premultiplied output (colour target; the glow target is not written).
// Group 0 the level shader's block (view_proj), group 1 this pass (uniform + roof map), group 2 the soft-particle block of partfx.rs.
struct U { view_proj: mat4x4<f32>, sky_view_proj: mat4x4<f32> };
@group(0) @binding(0) var<uniform> u: U;

// rainfx/mod.rs `RU`.
// eye: (xyz, time s); fall: (unit fall direction, intensity 0..1.5); col: (rgb, alpha) of the game's rain;
// scr: (water planes, far sheet gain, 1 / tan(half vertical fov), roof on); roof: (origin x, origin y, cell m, splash area side m);
// lay[k]: (box side m, first instance, count, fall speed m/s); knob: (streak gain, splash gain, streak width m, blur s);
// gust: (strength 0..1, band frequency 1/m, band speed m/s, lean gain); sheet: (ring 0 radius m, ring 1 radius m, panels a ring,
// curtain alpha); look: (crown size m, crown least width in 1/1000 of the picture height, highlight share 0..1, haze); wbox[i] / wz: the frame's flat water planes
// (x0 y0 x1 y1, height).
struct RU { eye: vec4<f32>, fall: vec4<f32>, col: vec4<f32>, scr: vec4<f32>, roof: vec4<f32>, lay: array<vec4<f32>, 3>, knob: vec4<f32>, gust: vec4<f32>, sheet: vec4<f32>, look: vec4<f32>, wbox: array<vec4<f32>, 8>, wz: array<vec4<f32>, 2> };
@group(1) @binding(0) var<uniform> ru: RU;
@group(1) @binding(1) var roof_tex: texture_2d<f32>;

struct SoftU { p: vec4<f32>, n: vec4<f32>, l: array<vec4<f32>, 16> };
@group(2) @binding(0) var<uniform> soft: SoftU;
@group(2) @binding(1) var soft_depth: texture_depth_multisampled_2d;

const RING_LIFE: f32 = 0.62;
const CROWN_LIFE: f32 = 0.4;
const TAU: f32 = 6.2831853;
// The world wind the gust bands drift along (a fixed direction: the bands must not turn with the camera).
const WIND: vec2<f32> = vec2<f32>(0.8, 0.6);

// The depth rebuilt from w (viewer.rs world_clip, as shieldfx.wgsl).
fn world_clip(m: mat4x4<f32>, p: vec3<f32>) -> vec4<f32> {
	var c = m * vec4<f32>(p, 1.0);
	let wr = vec4<f32>(m[0][3], m[1][3], m[2][3], m[3][3]);
	let zr = vec4<f32>(m[0][2], m[1][2], m[2][2], m[3][2]);
	let ww = dot(wr.xyz, wr.xyz);
	if (ww > 1.0e-6) {
		let a = dot(zr.xyz, wr.xyz) / ww;
		let d = zr.xyz - a * wr.xyz;
		if (dot(d, d) <= 1.0e-10 * ww) {
			c.z = a * c.w + (zr.w - a * wr.w);
		}
	}
	return c;
}

fn hash3(p: vec3<f32>) -> vec3<f32> {
	var q = fract(p * vec3<f32>(0.1031, 0.1030, 0.0973));
	q = q + dot(q, q.yxz + 33.33);
	return fract((q.xxy + q.yxx) * q.zyx);
}

// The gust at world (x, y): 0 calm .. 1 the band's peak; slow bands moving along WIND.
fn gust_at(xy: vec2<f32>) -> f32 {
	let f = ru.gust.y;
	let t = ru.eye.w;
	let a = (dot(xy, WIND) - t * ru.gust.z) * f;
	let b = dot(xy, vec2<f32>(-WIND.y, WIND.x)) * f * 0.6;
	return clamp(0.5 + 0.36 * sin(a + 1.3 * sin(b + t * 0.21)) + 0.14 * sin(a * 2.3 + b * 1.7 + t * 0.5), 0.0, 1.0);
}

// The rain's density factor at a gust value (mean 1 over the bands).
fn gust_density(g: f32) -> f32 {
	let s = clamp(ru.gust.x, 0.0, 1.0);
	return 1.0 - s + 2.0 * s * g;
}

// The fall direction leaned by the gust (along WIND).
fn gust_fall(g: f32) -> vec3<f32> {
	let f = ru.fall.xyz + vec3<f32>(WIND * ru.gust.w * (g - 0.35), 0.0);
	return normalize(f);
}

// The top of the level geometry over world (x, y); -1e9 = open (no map, outside it, an empty column).
fn roof_top(xy: vec2<f32>) -> f32 {
	if (ru.scr.w < 0.5) {
		return -1.0e9;
	}
	let c = floor((xy - ru.roof.xy) / ru.roof.z);
	let d = vec2<f32>(textureDimensions(roof_tex));
	if (c.x < 0.0 || c.y < 0.0 || c.x >= d.x || c.y >= d.y) {
		return -1.0e9;
	}
	return textureLoad(roof_tex, vec2<i32>(c), 0).r;
}

// The highest flat water plane of the frame over world (x, y) (a small margin inside its box); -1e9 = none.
fn water_at(xy: vec2<f32>) -> f32 {
	var z = -1.0e9;
	let n = min(u32(ru.scr.x), 8u);
	for (var i = 0u; i < n; i = i + 1u) {
		let b = ru.wbox[i];
		if (xy.x > b.x + 0.2 && xy.y > b.y + 0.2 && xy.x < b.z - 0.2 && xy.y < b.w - 0.2) {
			z = max(z, ru.wz[i / 4u][i % 4u]);
		}
	}
	return z;
}

fn lin(z: f32) -> f32 {
	let n = soft.p.x;
	let f = soft.p.y;
	return n * f / (f - z * (f - n));
}

// (point depth - scene depth) in metres at the pixel of world point p; x = 1e9 when p is off screen or behind the eye.
fn behind(p: vec3<f32>) -> f32 {
	let c = world_clip(u.view_proj, p);
	if (c.w <= 0.05) {
		return 1.0e9;
	}
	let ndc = c.xyz / c.w;
	if (abs(ndc.x) > 1.0 || abs(ndc.y) > 1.0) {
		return 1.0e9;
	}
	let dims = vec2<i32>(textureDimensions(soft_depth));
	let px = clamp(vec2<i32>(vec2<f32>((ndc.x * 0.5 + 0.5) * f32(dims.x), (0.5 - ndc.y * 0.5) * f32(dims.y))), vec2<i32>(0), dims - vec2<i32>(1));
	let zs = textureLoad(soft_depth, px, 0);
	return lin(ndc.z) - lin(zs);
}

// The rain's light at p: the game's colour, plus the frame's effect lights (partfx.rs rows: (pos, reach), (rgb, 0)).
fn lit(p: vec3<f32>) -> vec3<f32> {
	var c = ru.col.rgb;
	let n = min(u32(soft.n.x), 8u);
	for (var i = 0u; i < n; i = i + 1u) {
		let l = soft.l[2u * i];
		let f = clamp(1.0 - distance(l.xyz, p) / max(l.w * 1.6, 0.1), 0.0, 1.0);
		c = c + soft.l[2u * i + 1u].rgb * f * f * 0.9;
	}
	return c;
}

struct SOut {
	@builtin(position) pos: vec4<f32>,
	// x across (-1..1), y along (0 tail .. 1 head)
	@location(0) uv: vec2<f32>,
	@location(1) @interpolate(flat) c: vec4<f32>,
};

fn cull_s() -> SOut {
	var o: SOut;
	o.pos = vec4<f32>(2.0, 2.0, 2.0, 1.0);
	o.uv = vec2<f32>(0.0);
	o.c = vec4<f32>(0.0);
	return o;
}

@vertex
fn vs_streak(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> SOut {
	var l = 0u;
	if (f32(ii) >= ru.lay[1].y && ru.lay[1].z > 0.0) { l = 1u; }
	if (f32(ii) >= ru.lay[2].y && ru.lay[2].z > 0.0) { l = 2u; }
	let ly = ru.lay[l];
	let j = f32(ii) - ly.y;
	let h = hash3(vec3<f32>(j, f32(l) * 17.0 + 3.0, 5.0));
	let hb = hash3(vec3<f32>(j, f32(l) * 13.0 + 1.0, 9.0));
	let bv = vec3<f32>(ly.x, ly.x, ly.x * 0.75);
	let lift = vec3<f32>(0.0, 0.0, bv.z * 0.2);
	let sp = ly.w * (0.85 + 0.3 * h.x);
	let q = h * bv * 7.0 + ru.fall.xyz * sp * ru.eye.w;
	let rel = (fract((q - ru.eye.xyz - lift) / bv) - 0.5) * bv;
	let head = ru.eye.xyz + lift + rel;
	// Density: the rain's intensity times the gust band the drop is in.
	let g = gust_at(head.xy);
	if (h.y > clamp(ru.fall.w, 0.0, 1.0) * gust_density(g)) {
		return cull_s();
	}
	// Fades: the box's edge (no pop where a drop wraps), the eye, the layer before this one (a near drop is drawn once).
	let hd = length(rel.xy);
	let dist = length(head - ru.eye.xyz);
	var a = 1.0 - smoothstep(bv.x * 0.32, bv.x * 0.48, hd);
	a = a * (1.0 - smoothstep(bv.z * 0.3, bv.z * 0.5, abs(rel.z)));
	a = a * smoothstep(0.8, 2.6, dist);
	if (l > 0u) {
		let inner = ru.lay[l - 1u].x * 0.3;
		a = a * smoothstep(inner * 0.8, inner * 1.2, hd);
	}
	// (under a roof, or under a water plane of the frame: the swamp surface is not in the scene depth, a drop below it would be
	// drawn down to the bed and the water's refraction would bend it into bright squiggles)
	if (a <= 0.003 || head.z < roof_top(head.xy) + 0.05 || head.z < water_at(head.xy) + 0.03) {
		return cull_s();
	}
	// Near drops short and fine, the far layer long and soft: a sheet of rain, not single lines. Each drop its own length.
	var lens = array<f32, 3>(1.0, 1.35, 2.4);
	let len = sp * ru.knob.w * lens[l] * (0.7 + 0.6 * hb.z);
	let tail = head - gust_fall(g) * len;
	let ch = world_clip(u.view_proj, head);
	let ct = world_clip(u.view_proj, tail);
	if (ch.w <= 0.05 || ct.w <= 0.05) {
		return cull_s();
	}
	let half = vec2<f32>(textureDimensions(soft_depth)) * 0.5;
	var d = (ch.xy / ch.w - ct.xy / ct.w) * half;
	if (dot(d, d) < 1.0e-6) {
		d = vec2<f32>(0.0, 1.0);
	}
	let nrm = normalize(vec2<f32>(-d.y, d.x));
	let wpx = ru.knob.z * ru.scr.z * half.y / ch.w;
	// Thinner than a pixel: drawn one pixel wide (far: 1.6, a soft blur) and fainter by what it lacks, the far sheet less so.
	let wdraw = max(wpx, select(0.9, 1.6, l == 2u));
	var gains = array<f32, 3>(0.95, 0.85, 0.75 * ru.scr.y);
	let gain = gains[l];
	a = a * gain * min(wpx / wdraw * select(1.6, 3.0, l == 2u), 1.0);
	// Brightness per drop; a few catch the light (bright, whiter).
	let hi = step(1.0 - ru.look.z, hb.x);
	let bright = 0.6 + 0.5 * hb.y + hi * 0.9;
	let col = mix(lit(head), vec3<f32>(0.92, 0.96, 1.0), 0.25 + 0.35 * hi) * bright;
	let corner = array<vec2<f32>, 6>(vec2<f32>(-1.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(-1.0, 1.0), vec2<f32>(-1.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0));
	let k = corner[vi % 6u];
	var c = select(ct, ch, k.y > 0.5);
	let off = nrm * k.x * (wdraw * 0.5 + 0.75) / half;
	c = vec4<f32>(c.xy + off * c.w, c.zw);
	var o: SOut;
	o.pos = c;
	o.uv = vec2<f32>(k.x * (wdraw * 0.5 + 0.75) / (wdraw * 0.5), k.y);
	o.c = vec4<f32>(col * ru.knob.x, min(a * ru.col.a, 1.0));
	return o;
}

struct FxOut { @location(0) c: vec4<f32>, @location(1) glow: vec4<f32> };

fn body_streak(i: SOut) -> FxOut {
	var o: FxOut;
	let across = 1.0 - smoothstep(0.45, 1.0, abs(i.uv.x));
	let along = smoothstep(0.0, 0.65, i.uv.y) * (1.0 - smoothstep(0.93, 1.0, i.uv.y));
	let a = clamp(across * along * i.c.a, 0.0, 1.0);
	// Mostly additive: a drop brightens what is behind it more than it covers it.
	o.c = vec4<f32>(i.c.rgb * a, a * 0.3);
	o.glow = vec4<f32>(0.0);
	return o;
}

struct COut {
	@builtin(position) pos: vec4<f32>,
	@location(0) w: vec3<f32>,
	// ring radius, ring index
	@location(1) @interpolate(flat) r: vec2<f32>,
};

@vertex
fn vs_curtain(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> COut {
	var o: COut;
	let n = max(u32(ru.sheet.z), 1u);
	let ring = ii / n;
	let rad = select(ru.sheet.x, ru.sheet.y, ring == 1u);
	if (rad <= 0.0 || ru.sheet.w <= 0.0) {
		o.pos = vec4<f32>(2.0, 2.0, 2.0, 1.0);
		o.w = vec3<f32>(0.0);
		o.r = vec2<f32>(0.0);
		return o;
	}
	let corner = array<vec2<f32>, 6>(vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0), vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0));
	let k = corner[vi % 6u];
	// (the two rings' panels are offset by half a panel: their seams do not line up)
	let ang = (f32(ii % n) + k.x + 0.5 * f32(ring)) * TAU / f32(n);
	let z = ru.eye.z + mix(-9.0, 16.0, k.y);
	o.w = vec3<f32>(ru.eye.xy + rad * vec2<f32>(cos(ang), sin(ang)), z);
	o.pos = world_clip(u.view_proj, o.w);
	o.r = vec2<f32>(rad, f32(ring));
	return o;
}

// One octave of the curtain's falling streaks at (u around, v up) metres: column width cw, period p, fall speed sp.
fn curtain_octave(uu: f32, fwu: f32, v: f32, cw: f32, p: f32, sp: f32, seed: f32, dens: f32) -> f32 {
	let x = uu / cw;
	let col = floor(x);
	let h = hash3(vec3<f32>(col, seed, 3.0));
	let y = (v + ru.eye.w * sp * (0.85 + 0.3 * h.y)) / p + h.z * 7.0;
	let cell = floor(y);
	let hp = hash3(vec3<f32>(col, cell, seed + 1.0));
	if (hp.x > dens) {
		return 0.0;
	}
	// across: a line at a random place in its column, never thinner than about a pixel (then fainter by what it lacks)
	let fw = max(fwu / cw, 1.0e-4);
	let lw = max(0.1, fw * 0.7);
	let dx = fract(x) - 0.5 - (h.x - 0.5) * 0.6;
	let across = exp(-(dx * dx) / (lw * lw)) * min(0.1 / lw, 1.0);
	// along: the head at the bottom of the streak, a long fading tail above it
	let ph = fract(y);
	let lf = 0.3 + 0.3 * hp.y;
	let along = smoothstep(0.0, 0.03, ph) * (1.0 - smoothstep(lf * 0.3, lf, ph));
	return across * along * (0.6 + 0.6 * hp.z);
}

fn body_curtain(i: COut) -> FxOut {
	var o: FxOut;
	o.glow = vec4<f32>(0.0);
	let p = i.w;
	let d = p.xy - ru.eye.xy;
	let ang = atan2(d.y, d.x);
	let rad = i.r.x;
	let g = gust_at(p.xy);
	// the streaks lean as the 3D rain does: along the panel's tangent per metre of fall
	let fa = gust_fall(g);
	let tn = vec2<f32>(-sin(ang), cos(ang));
	let lean = dot(fa.xy, tn) / max(-fa.z, 0.3);
	// [b156 R] the lean offset from the EYE's height: with the absolute world z (~40 m) a gust-dependent lean moved the streak
	// columns by metres across the panel and the pattern became wavy arcs hanging in the sky
	let uu = ang * rad + lean * (p.z - ru.eye.z);
	// (the pixel's width in u, before any branch: derivatives need uniform control flow; the atan2 seam is skipped)
	let fwu = min(fwidth(uu), 0.5);
	// vertical fades round the eye's height (looking up, the sheet fades: no lines converging overhead), hidden under the level's
	// roof there; the near ring fainter (a fine sheet, not single lines)
	var f = smoothstep(ru.eye.z - 9.0, ru.eye.z - 5.0, p.z) * (1.0 - smoothstep(ru.eye.z + 2.5, ru.eye.z + 9.0, p.z)) * select(0.7, 1.0, i.r.y > 0.5);
	if (f <= 0.0 || p.z < roof_top(p.xy) || p.z < water_at(p.xy)) {
		o.c = vec4<f32>(0.0);
		return o;
	}
	// soft against the scene: fades out where the level is just behind the sheet
	let zs = textureLoad(soft_depth, vec2<i32>(i.pos.xy), 0);
	f = f * clamp((lin(zs) - lin(i.pos.z)) / 4.0, 0.0, 1.0);
	let dens = clamp(ru.fall.w, 0.0, 1.0) * gust_density(g) * 0.55;
	var s = 0.0;
	if (i.r.y < 0.5) {
		s = curtain_octave(uu, fwu, p.z, 0.05, 2.6, 12.0, 21.0, dens) + curtain_octave(uu + 0.37, fwu, p.z, 0.083, 3.7, 10.5, 37.0, dens);
	} else {
		s = curtain_octave(uu, fwu, p.z, 0.11, 4.0, 12.0, 53.0, dens) + curtain_octave(uu + 0.61, fwu, p.z, 0.17, 5.3, 10.5, 71.0, dens);
	}
	let haze = ru.look.w * select(0.5, 1.0, i.r.y > 0.5) * clamp(ru.fall.w, 0.0, 1.0) * mix(0.7, 1.3, g);
	let a = clamp((s * ru.sheet.w + haze) * f * ru.col.a, 0.0, 1.0);
	let c = mix(ru.col.rgb, vec3<f32>(0.85, 0.9, 0.95), 0.3) * ru.knob.x;
	o.c = vec4<f32>(c * a, a * 0.55);
	return o;
}

struct POut {
	@builtin(position) pos: vec4<f32>,
	@location(0) uv: vec2<f32>,
	// rgb lit, alpha
	@location(1) @interpolate(flat) c: vec4<f32>,
	// kind (0 ring, 1 crown), age 0..1, seed, -
	@location(2) @interpolate(flat) k: vec4<f32>,
};

fn cull_p() -> POut {
	var o: POut;
	o.pos = vec4<f32>(2.0, 2.0, 2.0, 1.0);
	o.uv = vec2<f32>(0.0);
	o.c = vec4<f32>(0.0);
	o.k = vec4<f32>(0.0);
	return o;
}

// The ground the picture shows in the column over world (x, y), found by a short march down the scene depth from the column's roof
// top; -1e9 = none or not flat (the hero, a pole, a wall face).
fn ground_hit(xy: vec2<f32>, top: f32) -> f32 {
	let start = select(ru.eye.z + 1.0, top + 0.3, top > -1.0e8);
	// The march: the first step down the column that lies behind the picture's surface.
	var prev = behind(vec3<f32>(xy, start));
	if (prev > 0.0) {
		return -1.0e9;
	}
	var z = start;
	var hit = -1.0e9;
	for (var s = 1; s <= 12; s = s + 1) {
		let zc = start - f32(s) * 0.28;
		let b = behind(vec3<f32>(xy, zc));
		if (b > 1.0e8) {
			break;
		}
		if (b >= 0.0) {
			hit = mix(z, zc, clamp(-prev / max(b - prev, 1.0e-4), 0.0, 1.0));
			break;
		}
		prev = b;
		z = zc;
	}
	if (hit < -1.0e8) {
		return -1.0e9;
	}
	// A flat surface: beside the hit, a point a little above lies in front of the picture and a point a little below behind it.
	for (var q = 0; q < 2; q = q + 1) {
		let o2 = select(vec2<f32>(0.0, 0.3), vec2<f32>(0.3, 0.0), q == 0);
		let up = behind(vec3<f32>(xy + o2, hit + 0.12));
		let dn = behind(vec3<f32>(xy + o2, hit - 0.12));
		if (up > 0.03 || dn < -0.03 || dn > 1.0e8) {
			return -1.0e9;
		}
	}
	return hit;
}

@vertex
fn vs_splash(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> POut {
	let side = ru.roof.w;
	let h0 = hash3(vec3<f32>(f32(ii), 11.0, 2.0));
	let period = 0.55 + 0.35 * h0.x;
	let ph = (ru.eye.w + h0.y * period) / period;
	let cyc = floor(ph);
	let age_s = fract(ph) * period;
	let h = hash3(vec3<f32>(f32(ii), cyc, 7.0));
	if (age_s > RING_LIFE) {
		return cull_p();
	}
	let xy = ru.eye.xy + (fract((h.xy * side * 7.0 - ru.eye.xy) / side) - 0.5) * side;
	if (h.z > clamp(ru.fall.w, 0.0, 1.0) * 0.9 * gust_density(gust_at(xy))) {
		return cull_p();
	}
	let hd = length(xy - ru.eye.xy);
	var a = (1.0 - smoothstep(side * 0.33, side * 0.5, hd)) * smoothstep(0.4, 1.2, hd);
	let top = roof_top(xy);
	// Water first: a flat water plane of the frame over this column, above the level's top there (no dock over it), below the eye
	// (a ring at or above the eye's height would show edge-on in the air) and seen.
	let wz = water_at(xy);
	var hit = -1.0e9;
	var water = false;
	if (wz > -1.0e8 && wz > top - 0.05 && wz < ru.eye.z - 0.6 && behind(vec3<f32>(xy, wz + 0.05)) < 0.0) {
		hit = wz;
		water = true;
	} else {
		hit = ground_hit(xy, top);
		if (hit < -1.0e8) {
			return cull_p();
		}
		water = ru.scr.w > 0.5 && hit > top + 0.08;
	}
	let life = select(CROWN_LIFE, RING_LIFE, water);
	if (age_s > life) {
		return cull_p();
	}
	let p = vec3<f32>(xy, hit + 0.015);
	let corner = array<vec2<f32>, 6>(vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(-1.0, 1.0), vec2<f32>(-1.0, 1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0));
	let k = corner[vi % 6u];
	var w: vec3<f32>;
	if (water) {
		let r = 0.22 + 0.2 * h0.z;
		w = p + vec3<f32>(k.x * r, k.y * r, 0.0);
	} else {
		// A crown of the look's size, grown to at least `look.y` pixels wide far away (seen at play distance).
		let cp = world_clip(u.view_proj, p);
		let half_y = f32(textureDimensions(soft_depth).y) * 0.5;
		let r = ru.look.x * (0.55 + 0.9 * h.y) * (0.9 + 0.2 * h0.z); // [b138 RN] size varies per drop
		let px = r * 2.0 * ru.scr.z * half_y / max(cp.w, 0.05);
		let grow = clamp(ru.look.y * half_y * 0.002 / max(px, 1.0e-3), 1.0, 2.5);
		let v = p - ru.eye.xyz;
		let right = normalize(vec3<f32>(-v.y, v.x, 0.0) + vec3<f32>(1.0e-5, 0.0, 0.0));
		w = p + right * k.x * r * grow + vec3<f32>(0.0, 0.0, (k.y * 0.5 + 0.5) * r * 1.3 * grow);
	}
	var o: POut;
	o.pos = world_clip(u.view_proj, w);
	o.uv = select(vec2<f32>(k.x, k.y * 0.5 + 0.5), k, water);
	let lc = select(mix(lit(p), vec3<f32>(0.95, 0.97, 1.0), 0.35), lit(p), water);
	o.c = vec4<f32>(lc * ru.knob.y, a * ru.col.a);
	o.k = vec4<f32>(select(1.0, 0.0, water), age_s / life, h.x, 0.0);
	return o;
}

fn body_splash(i: POut) -> FxOut {
	var o: FxOut;
	let t = i.k.y;
	var a = 0.0;
	if (i.k.x < 0.5) {
		// Ripple rings: the first races out and thins, a second follows inside.
		let r = length(i.uv);
		let r1 = 0.12 + 0.86 * (1.0 - (1.0 - t) * (1.0 - t));
		let w1 = 0.05 + 0.06 * t;
		a = exp(-pow((r - r1) / w1, 2.0)) * pow(1.0 - t, 1.4);
		let r2 = r1 * 0.55;
		a = a + exp(-pow((r - r2) / w1, 2.0)) * pow(1.0 - t, 2.0) * smoothstep(0.1, 0.3, t) * 0.6;
		a = a + exp(-r * r / 0.004) * (1.0 - smoothstep(0.0, 0.12, t)) * 0.8;
		a = a * 0.7;
	} else {
		// Crown: an impact flash, a thin cup that rises and opens (its walls and the rim seen in perspective), then droplets that fly
		// out and fall back.
		// [b138 RN] every crown its own: the cup's opening, height, lean and the number of droplets come from the drop's seed
		let sd = i.k.z;
		let y = i.uv.y;
		let x = i.uv.x - (fract(sd * 3.9 + 0.5) - 0.5) * 0.5 * y;
		let open = (0.22 + 0.6 * sqrt(t)) * (0.78 + 0.37 * fract(sd * 13.7));
		let hc = 0.42 * sqrt(t) * (1.0 - 0.6 * t) * (0.65 + 0.8 * fract(sd * 7.3 + 0.21));
		let ndrops = 3 + i32(fract(sd * 5.3) * 4.0);
		let fade = 1.0 - smoothstep(0.3, 0.65, t);
		let wall = exp(-pow((abs(x) - open * (0.7 + 0.3 * clamp(y / max(hc, 0.01), 0.0, 1.0))) / 0.08, 2.0)) * (1.0 - smoothstep(hc * 0.8, hc + 0.04, y));
		let e = length(vec2<f32>(x / open, (y - hc) / (open * 0.28)));
		let rim = exp(-pow((e - 1.0) / 0.14, 2.0)) * smoothstep(0.0, 0.08, t);
		let sheet = (wall * 0.8 + rim * 0.55) * fade;
		let flash = exp(-(x * x * 6.0 + y * y * 40.0)) * (1.0 - smoothstep(0.0, 0.18, t));
		var drops = 0.0;
		for (var j = 0; j < 6; j = j + 1) {
			if (j >= ndrops) {
				break;
			}
			let s = fract(i.k.z * 7.3 + f32(j) * 0.618);
			let dir = select(-1.0, 1.0, (j & 1) == 0) * (0.3 + 0.7 * s);
			let px = dir * t * 0.95;
			let py = (2.6 * (0.6 + 0.4 * s) * t - 3.2 * t * t) * 0.5;
			let dd = vec2<f32>((x - px) * 0.9, y - py);
			drops = drops + exp(-dot(dd, dd) / 0.0035) * 0.8;
		}
		a = (sheet + flash * 1.2 + drops) * (1.0 - t * t);
	}
	let al = clamp(a * i.c.a, 0.0, 1.0);
	o.c = vec4<f32>(i.c.rgb * al, al * 0.5);
	o.glow = vec4<f32>(0.0);
	return o;
}

// [b139 RW] Entry points: the two-target ones of the particle pass and the one-colour-target ones of the late pass (draw_late).
@fragment
fn fs_streak(i: SOut) -> FxOut {
	return body_streak(i);
}

@fragment
fn fs_curtain(i: COut) -> FxOut {
	return body_curtain(i);
}

@fragment
fn fs_splash(i: POut) -> FxOut {
	return body_splash(i);
}

@fragment
fn fs_streak1(i: SOut) -> @location(0) vec4<f32> {
	return body_streak(i).c;
}

@fragment
fn fs_curtain1(i: COut) -> @location(0) vec4<f32> {
	return body_curtain(i).c;
}

@fragment
fn fs_splash1(i: POut) -> @location(0) vec4<f32> {
	return body_splash(i).c;
}

// [b139 RW] Wet ground (late pass only): a full-screen triangle that rebuilds each pixel's world point from the scene depth (the view
// block's rows solved for the pixel's ray and linear depth), its normal from the neighbours, and, where that is up-facing ground
// under open sky (roof map) and not water, darkens it (alpha = the share of the picture kept away) and adds a soft sky sheen that
// grows towards grazing views, in patches. Strength = the rain's smoothed intensity (`fall.w`): it fades in and out with the rain.
@vertex
fn vs_wet(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
	let p = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
	return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

fn view_row(i: u32) -> vec4<f32> {
	return vec4<f32>(u.view_proj[0][i], u.view_proj[1][i], u.view_proj[2][i], u.view_proj[3][i]);
}

// The world point at pixel `px` (integer) with linear depth w.
fn unproject(px: vec2<i32>, dims: vec2<f32>, w: f32) -> vec3<f32> {
	let ndc = vec2<f32>((f32(px.x) + 0.5) / dims.x * 2.0 - 1.0, 1.0 - (f32(px.y) + 0.5) / dims.y * 2.0);
	let r0 = view_row(0u);
	let r1 = view_row(1u);
	let r3 = view_row(3u);
	let a0 = r0.xyz - ndc.x * r3.xyz;
	let a1 = r1.xyz - ndc.y * r3.xyz;
	let b0 = -(r0.w - ndc.x * r3.w);
	let b1 = -(r1.w - ndc.y * r3.w);
	let b2 = w - r3.w;
	let c12 = cross(a1, r3.xyz);
	let det = dot(a0, c12);
	return (b0 * c12 + b1 * cross(r3.xyz, a0) + b2 * cross(a0, a1)) / select(det, 1.0e-6, abs(det) < 1.0e-9);
}

fn vnoise(p: vec2<f32>) -> f32 {
	let i = floor(p);
	let f = fract(p);
	let s = f * f * (3.0 - 2.0 * f);
	let a = hash3(vec3<f32>(i, 1.0)).x;
	let b = hash3(vec3<f32>(i + vec2<f32>(1.0, 0.0), 1.0)).x;
	let c = hash3(vec3<f32>(i + vec2<f32>(0.0, 1.0), 1.0)).x;
	let d = hash3(vec3<f32>(i + vec2<f32>(1.0, 1.0), 1.0)).x;
	return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}

@fragment
fn fs_wet(@builtin(position) fp: vec4<f32>) -> @location(0) vec4<f32> {
	let k = clamp(ru.fall.w, 0.0, 1.0);
	let dims_i = vec2<i32>(textureDimensions(soft_depth));
	let dims = vec2<f32>(dims_i);
	let px = vec2<i32>(fp.xy);
	let z0 = textureLoad(soft_depth, px, 0);
	let w0 = lin(z0);
	let far = soft.p.y;
	if (k <= 0.01 || z0 >= 0.99999 || w0 > far * 0.9 || w0 > 120.0) {
		return vec4<f32>(0.0);
	}
	let pe = clamp(px + vec2<i32>(1, 0), vec2<i32>(0), dims_i - vec2<i32>(1));
	let ps = clamp(px + vec2<i32>(0, 1), vec2<i32>(0), dims_i - vec2<i32>(1));
	let w1 = lin(textureLoad(soft_depth, pe, 0));
	let w2 = lin(textureLoad(soft_depth, ps, 0));
	// a depth edge (object outline) has no normal worth wetting
	if (abs(w1 - w0) > 0.06 * w0 + 0.1 || abs(w2 - w0) > 0.06 * w0 + 0.1) {
		return vec4<f32>(0.0);
	}
	let p0 = unproject(px, dims, w0);
	var n = normalize(cross(unproject(pe, dims, w1) - p0, unproject(ps, dims, w2) - p0));
	let v = normalize(ru.eye.xyz - p0);
	if (dot(n, v) < 0.0) {
		n = -n;
	}
	let up = smoothstep(0.78, 0.94, n.z);
	// open sky: the roof map's top over this column is the ground itself (a roof / bridge / overhang above it covers it)
	let top = roof_top(p0.xy);
	let open = 1.0 - smoothstep(p0.z + 0.6, p0.z + 1.6, top);
	let dry = smoothstep(0.0, 0.3, p0.z - water_at(p0.xy) - 0.1); // (water has its own look)
	let m = up * open * dry * (1.0 - smoothstep(60.0, 120.0, w0));
	if (m <= 0.0) {
		return vec4<f32>(0.0);
	}
	let patch_n = 0.55 + 0.45 * vnoise(p0.xy * 0.45) * (0.7 + 0.3 * vnoise(p0.xy * 1.7 + 11.0));
	let wetness = k * m * patch_n;
	let graze = pow(1.0 - clamp(dot(n, v), 0.0, 1.0), 3.0);
	let sky = mix(ru.col.rgb, vec3<f32>(0.62, 0.7, 0.8), 0.6);
	let sheen = sky * (0.05 + 0.34 * graze) * wetness;
	let dark = 0.30 * wetness;
	return vec4<f32>(sheen, dark);
}
