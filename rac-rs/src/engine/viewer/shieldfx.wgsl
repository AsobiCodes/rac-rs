// [PC] b137 S: the Enhanced energy shield (shieldfx.rs). One instanced draw: every instance is one shield, its sphere is made here from
// the vertex index (SEG_U x SEG_V quads, no vertex buffer). Premultiplied output into the particle pass (colour + glow targets).
// Group 0 the level shader's block (view_proj), group 1 this pass, group 2 the soft-particle block of partfx.rs (scene depth).
struct U { view_proj: mat4x4<f32>, sky_view_proj: mat4x4<f32> };
@group(0) @binding(0) var<uniform> u: U;

// shieldfx.rs `Gpu1`: one shield = centre + radius, state, tint, four hits.
// s: (raise age s, drop 0..1 (0 = held), master alpha, seed); tint: (rgb, intensity); hit[k]: (unit direction from the centre, age s; < 0 none).
struct Shield { c: vec4<f32>, s: vec4<f32>, tint: vec4<f32>, hit: array<vec4<f32>, 4> };
// eye.xyz; t: (time s, -, -, -).
struct SU { eye: vec4<f32>, t: vec4<f32>, sh: array<Shield, 4> };
@group(1) @binding(0) var<uniform> su: SU;

struct SoftU { p: vec4<f32>, n: vec4<f32>, l: array<vec4<f32>, 16> };
@group(2) @binding(0) var<uniform> soft: SoftU;
@group(2) @binding(1) var soft_depth: texture_depth_multisampled_2d;

const SEG_U: u32 = 72u;
const SEG_V: u32 = 48u;
const PI: f32 = 3.14159265;
// Seconds the raise takes (the pop + the sweep) and the hit ripple's life.
const RAISE_S: f32 = 0.55;
const HIT_S: f32 = 1.0;

// The depth rebuilt from w (viewer.rs world_clip, as wfx.wgsl).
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

// The raise's scale: from 0.82 with a small overshoot to 1 over RAISE_S; the drop shrinks it a little.
fn shield_scale(s: vec4<f32>) -> f32 {
	let a = clamp(s.x / RAISE_S, 0.0, 1.0);
	let pop = 1.0 - 0.18 * exp(-6.0 * a) * cos(a * 7.5);
	return pop * (1.0 - 0.06 * s.y);
}

struct VOut {
	@builtin(position) pos: vec4<f32>,
	@location(0) n: vec3<f32>,
	@location(1) wp: vec3<f32>,
	@location(2) @interpolate(flat) id: u32,
};

@vertex
fn vs_shield(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VOut {
	var o: VOut;
	let sh = su.sh[ii];
	let q = vi / 6u;
	let k = vi % 6u;
	var du = array<u32, 6>(0u, 1u, 1u, 0u, 1u, 0u);
	var dv = array<u32, 6>(0u, 0u, 1u, 0u, 1u, 1u);
	let iu = q % SEG_U + du[k];
	let iv = q / SEG_U + dv[k];
	let ph = f32(iu) / f32(SEG_U) * 2.0 * PI;
	let th = f32(iv) / f32(SEG_V) * PI;
	let n = vec3<f32>(cos(ph) * sin(th), sin(ph) * sin(th), cos(th));
	// [b137 S2] A hit dents the shell at the impact and sends a small wave out over it.
	var bump = 0.0;
	for (var k = 0; k < 4; k = k + 1) {
		let h = sh.hit[k];
		if (h.w < 0.0 || h.w > HIT_S) {
			continue;
		}
		let ang = acos(clamp(dot(n, h.xyz), -1.0, 1.0));
		let a = h.w / HIT_S;
		let rz = (ang - a * 1.9) / 0.18;
		bump = bump - 0.09 * exp(-ang * 5.0) * exp(-h.w * 9.0) + 0.025 * exp(-rz * rz) * (1.0 - a);
	}
	let wp = sh.c.xyz + n * sh.c.w * (shield_scale(sh.s) + bump);
	o.n = n;
	o.wp = wp;
	o.id = ii;
	o.pos = world_clip(u.view_proj, wp);
	if (sh.s.z <= 0.0) {
		o.pos = vec4<f32>(0.0, 0.0, -1.0, 1.0);
	}
	return o;
}

fn hash3(p: vec3<f32>) -> f32 {
	let q = fract(p * vec3<f32>(0.1031, 0.1030, 0.0973));
	let r = q + dot(q, q.yxz + 33.33);
	return fract((r.x + r.y) * r.z);
}

fn hash2(p: vec2<f32>) -> f32 {
	return hash3(vec3<f32>(p, 17.0));
}

// Value noise in 3D (smooth), 0..1.
fn noise3(p: vec3<f32>) -> f32 {
	let i = floor(p);
	let f = fract(p);
	let w = f * f * (3.0 - 2.0 * f);
	let a = mix(mix(hash3(i), hash3(i + vec3<f32>(1.0, 0.0, 0.0)), w.x), mix(hash3(i + vec3<f32>(0.0, 1.0, 0.0)), hash3(i + vec3<f32>(1.0, 1.0, 0.0)), w.x), w.y);
	let b = mix(mix(hash3(i + vec3<f32>(0.0, 0.0, 1.0)), hash3(i + vec3<f32>(1.0, 0.0, 1.0)), w.x), mix(hash3(i + vec3<f32>(0.0, 1.0, 1.0)), hash3(i + vec3<f32>(1.0, 1.0, 1.0)), w.x), w.y);
	return mix(a, b, w.z);
}

fn fbm(p: vec3<f32>) -> f32 {
	return 0.55 * noise3(p) + 0.3 * noise3(p * 2.03 + 7.1) + 0.15 * noise3(p * 4.07 + 3.3);
}

// A hexagonal grid in the plane: (distance to the cell's edge, 0 = on the edge .. 0.5 = centre; the cell's id).
fn hex(p: vec2<f32>) -> vec3<f32> {
	let r = vec2<f32>(1.0, 1.7320508);
	let h = r * 0.5;
	let a = (p - r * floor(p / r)) - h;
	let b = (p - h - r * floor((p - h) / r)) - h;
	var g = b;
	if (dot(a, a) < dot(b, b)) {
		g = a;
	}
	let id = p - g;
	let e = abs(g);
	let d = 0.5 - max(dot(e, normalize(r)), e.x);
	return vec3<f32>(d, id);
}

// The hex pattern on the sphere: three planar grids blended by the normal (sharp weights), so no pole pinch.
// Returns (edge line 0..1, cell brightness hash 0..1).
fn hex_sphere(n: vec3<f32>, k: f32) -> vec2<f32> {
	var w = pow(abs(n), vec3<f32>(6.0));
	w = w / (w.x + w.y + w.z);
	let hx = hex(n.yz * k);
	let hy = hex(n.xz * k + 0.37);
	let hz = hex(n.xy * k + 0.71);
	let d = hx.x * w.x + hy.x * w.y + hz.x * w.z;
	let fw = max(fwidth(d), 1.0e-4);
	let line = 1.0 - smoothstep(0.02, 0.02 + 1.5 * fw, d);
	// The cell's own value from the grid that rules here (no blend: a blended value makes smooth bands, not cells).
	var cell = hash2(hz.yz + 23.0);
	if (w.x >= w.y && w.x >= w.z) {
		cell = hash2(hx.yz);
	} else if (w.y >= w.z) {
		cell = hash2(hy.yz + 11.0);
	}
	return vec2<f32>(line, cell);
}

// Linear scene depth minus this fragment's (m): small = the bubble meets the ground / a wall here.
fn contact(pos: vec4<f32>) -> f32 {
	let n = soft.p.x;
	let f = soft.p.y;
	let dfull = vec2<i32>(textureDimensions(soft_depth)) - vec2<i32>(1);
	let zs = textureLoad(soft_depth, clamp(vec2<i32>(pos.xy), vec2<i32>(0), dfull), 0);
	let ls = n * f / (f - zs * (f - n));
	let lf = n * f / (f - pos.z * (f - n));
	return ls - lf;
}

struct FxOut { @location(0) c: vec4<f32>, @location(1) glow: vec4<f32> };

@fragment
fn fs_shield(i: VOut, @builtin(front_facing) front: bool) -> FxOut {
	var o: FxOut;
	let sh = su.sh[i.id];
	let t = su.t.x + sh.s.w * 13.0;
	let n = normalize(i.n);
	let v = normalize(su.eye.xyz - i.wp);
	let ndv = abs(dot(n, v));
	let fres = pow(1.0 - ndv, 3.0);
	let r = sh.c.w;
	// About ten cells across the bubble at any radius.
	let hx = hex_sphere(n, r * 5.0);
	// Flowing energy: noise drifting up the sphere, with slow bright veins.
	let flow = fbm(n * 2.6 + vec3<f32>(0.0, 0.0, -t * 0.55));
	let vein = pow(1.0 - abs(fbm(n * 4.1 + vec3<f32>(t * 0.21, -t * 0.17, t * 0.35)) * 2.0 - 1.0), 8.0);
	// Cells that light up and fade, travelling as a slow wave over the dome.
	let wave = sin(n.z * 6.0 - t * 2.2 + hx.y * 6.283) * 0.5 + 0.5;
	let cellglow = smoothstep(0.82, 1.0, wave) * (0.25 + 0.75 * hx.y);

	// Raise: a bright band sweeps from the ground to the top while the cells switch on behind it.
	let ra = sh.s.x / RAISE_S;
	let band_h = mix(-1.15, 1.15, clamp(ra, 0.0, 1.0));
	let bz = (n.z - band_h) / 0.09; // [b137 S2] x * x, not pow(x, 2): pow of a negative base is undefined in WGSL
	let band = exp(-bz * bz) * (1.0 - smoothstep(0.9, 1.3, ra));
	let on = min(1.0 - smoothstep(band_h - 0.12, band_h + 0.05, n.z) + step(1.0, ra), 1.0);
	let flash = exp(-max(sh.s.x, 0.0) * 5.0);

	// Drop: cells dissolve in a random order, their edges flare before they go.
	let dropk = sh.s.y;
	let gone = smoothstep(dropk * 1.1 - 0.12, dropk * 1.1, hx.y);
	let flare = (1.0 - smoothstep(0.0, 0.12, abs(hx.y - dropk * 1.1 + 0.06))) * step(0.001, dropk);
	// [b137 S2] The real drop reads as the charge running out: a flash as it starts, then the shell sputters (whole-dome flicker)
	// while its cells dissolve.
	let dflash = exp(-dropk * 9.0) * step(0.001, dropk);
	let sput_on = smoothstep(0.02, 0.12, dropk) * (1.0 - smoothstep(0.55, 0.85, dropk));
	let sput = mix(1.0, 0.45 + 0.55 * step(0.4, hash2(vec2<f32>(floor(su.t.x * 28.0), sh.s.w))), sput_on);

	// Hits ADD (never take away): an expanding ripple ring, a white-hot spot, a crackle round it, the hex cells round the impact
	// flaring, and a short absorb flash over the whole shell (S2: brighter, the shell's glass a little stronger while it rings).
	var hitc = 0.0;
	var hitw = 0.0;
	var hall = 0.0;
	for (var k = 0; k < 4; k = k + 1) {
		let h = sh.hit[k];
		if (h.w < 0.0 || h.w > HIT_S) {
			continue;
		}
		let a = h.w / HIT_S;
		let ang = acos(clamp(dot(n, h.xyz), -1.0, 1.0));
		let rz = (ang - a * 1.9) / (0.06 + 0.1 * a);
		let ring = exp(-rz * rz) * (1.0 - a);
		let spot = exp(-ang * 13.0) * exp(-h.w * 12.0) * 2.6;
		let crack = pow(1.0 - abs(noise3(n * 18.0 + h.xyz * 5.0 + vec3<f32>(h.w * 7.0)) * 2.0 - 1.0), 14.0) * exp(-ang * 4.0) * (1.0 - a);
		let cells = exp(-ang * 4.5) * exp(-h.w * 4.0) * (0.4 + 0.6 * hx.y);
		// [b139 SR] R77 "i dont see the ripples": a broad bright wave that runs over the whole shell (the far side at a = 1) and lights
		// the hex lines and the cells it passes, a second weaker wave behind it, and a wide impact flash.
		let rw = (ang - a * 3.1) / (0.2 + 0.1 * a);
		let wave1 = exp(-rw * rw) * (1.0 - 0.6 * a);
		let rw2 = (ang - a * 3.1 + 0.55) / 0.16;
		let wave2 = exp(-rw2 * rw2) * (1.0 - a) * 0.6;
		let wv = wave1 + wave2;
		let big = exp(-ang * 5.0) * exp(-h.w * 8.0) * 1.6;
		hitc = hitc + ring * 1.8 + spot + crack * 2.6 + cells * 0.5 + wv * (0.55 + 0.9 * hx.y) + big;
		hitw = hitw + (1.0 - smoothstep(0.0, 0.35, ang - a * 1.9)) * (1.0 - a) * 0.6 + cells * 2.0 + wv * 3.2;
		hall = hall + exp(-h.w * 9.0);
	}
	hall = min(hall, 1.0);

	// The bubble meets the ground or a wall: a bright soft seam.
	let cd = contact(i.pos);
	let seam = exp(-max(cd, 0.0) / 0.12) * step(-0.05, cd);

	let face = select(0.45, 1.0, front);
	let lines = hx.x * (0.35 + 0.65 * fres + 1.2 * cellglow + hitw) * (0.6 + 0.4 * flow);
	let fill = 0.05 + 0.12 * flow + 0.22 * vein + 0.16 * cellglow;
	var e = (fill + lines * 0.9 + fres * 1.35 + hall * (0.06 + 0.35 * fres)) * face * on * gone * sput;
	e = e + band * 2.2 + flare * 1.6 * gone + hitc + seam * 1.1 * on * sput + flash * 0.6 * on + dflash * 1.3 * (0.4 + fres) * face;
	let master = clamp(sh.s.z, 0.0, 1.0) * sh.tint.w;
	let col = sh.tint.rgb;
	// Hot parts go towards white.
	let hot = clamp(e - 1.0, 0.0, 1.5) / 1.5;
	let rgb = mix(col, vec3<f32>(1.0, 1.0, 1.0), hot * 0.7) * e * master;
	// Tinted glass over the world behind (premultiplied: a darker shade of the tint, stronger at the rim) plus the light it gives off.
	let a = clamp((0.1 + 0.28 * fres + 0.08 * flow + 0.1 * hall + 0.1 * min(hitw, 1.0)) * face * on * gone * sput * master, 0.0, 0.5);
	o.c = vec4<f32>(rgb + col * 0.3 * a, a);
	o.glow = vec4<f32>(min(rgb, vec3<f32>(1.5)) * (0.28 + 0.35 * hot), 0.0); // [b137 S2] capped: hits bloomed the whole dome white
	return o;
}
