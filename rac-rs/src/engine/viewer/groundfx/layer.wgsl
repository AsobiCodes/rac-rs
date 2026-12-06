// [PC] Snow & sand, build 88 (groundfx/layer.rs, b88\D\DESIGN.md sections 3-4): the knee-deep snow layer and the sand crater mesh,
// drawn in the level pass after the prints (depth write on: mobies and the hero drawn before are hidden where the layer is in front).
// Layer vertex: two anchors on the ground (xyz + their edge factor) and the lerp t between them (layer_mesh.rs: crack-free); each
// anchor is raised by the thickness x edge x object clear x far fade + the puff noise, + the rim (A), then bent under a low camera
// (the shell). D2f: the ground's own texture x its vertex light on the shell; the carve / melt per pixel by a short ray march from
// the shell (a soft trench, its floor 1.5 cm over the ground, slightly darker), frag_depth at the hit. The GS fog of the world.
// Build 89 (R35): the sand crater mesh (crater_mesh.rs) has its own entries `vs_crater` / `fs_crater` (layer.rs: a blended pipeline):
// the ground's own sand texture x its vertex light, smooth light from the crater profile's slope relative to flat ground (untouched
// sand = the terrain), slightly darker with the depth, the outer rim fading out into the untouched sand.

struct LU {
	vp: mat4x4<f32>,
	// xyz the camera, w the clock (game s)
	eye: vec4<f32>,
	fog_colour: vec4<f32>,
	// (near, far, coefficient at near, at far), as the world's u.fog
	fog: vec4<f32>,
	// xyz the unit direction towards the light, w the shading strength
	light: vec4<f32>,
	// x thickness (m), y draw range (m), zw the clear map's origin (world xy)
	depth: vec4<f32>,
	// x sparkle, y carve tint, z rim height (m at A = 1), w puff noise (m)
	look: vec4<f32>,
	ring: array<vec4<i32>, 256>,
	crater: array<vec4<f32>, 65>,
};

@group(0) @binding(0) var<uniform> g: LU;
@group(0) @binding(1) var tiles: texture_2d_array<f32>;
@group(0) @binding(2) var clearmap: texture_2d<f32>;
@group(0) @binding(3) var samp: sampler;
// The ground's own texture under the run being drawn (the level's texture bind group, viewer.rs `tex_layout`).
@group(1) @binding(0) var ltex: texture_2d<f32>;
@group(1) @binding(1) var lsamp: sampler;

const TILE_M: f32 = 8.0;
const RING: i32 = 16;
const CLEAR_M: f32 = 128.0;

// The deformation field at world point p (tiles.rs ring table): R carve, G melt, B compaction, A rim; zero in a tile without a layer.
fn field(p: vec2<f32>) -> vec4<f32> {
	let c = vec2<i32>(floor(p / TILE_M));
	let r = ((c % RING) + RING) % RING;
	let row = g.ring[r.y * RING + r.x];
	if (row.w == 0 || row.x != c.x || row.y != c.y) {
		return vec4<f32>(0.0);
	}
	let uv = (p - vec2<f32>(c) * TILE_M) / TILE_M;
	return textureSampleLevel(tiles, samp, uv, row.z, 0.0);
}

fn hash2(p: vec2<f32>) -> f32 {
	return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

// Value noise 0..1, world anchored.
fn noise(p: vec2<f32>) -> f32 {
	let i = floor(p);
	let f = fract(p);
	let s = f * f * (3.0 - 2.0 * f);
	let a = mix(hash2(i), hash2(i + vec2<f32>(1.0, 0.0)), s.x);
	let b = mix(hash2(i + vec2<f32>(0.0, 1.0)), hash2(i + vec2<f32>(1.0, 1.0)), s.x);
	return mix(a, b, s.y);
}

// The shell height over ground anchor a (xyz, edge factor): the thickness x edge x object clear x far fade + the puff noise, + the
// rim (A), bent under a low camera. The carve and the melt are not in the shell: fs_layer traces them per pixel (D2f).
fn lift(a: vec4<f32>) -> f32 {
	let p = a.xyz;
	let f = field(p.xy);
	let m = (p.xy - g.depth.zw) / CLEAR_M;
	var clear = 0.0;
	if (all(m >= vec2<f32>(0.0)) && all(m < vec2<f32>(1.0))) {
		clear = textureSampleLevel(clearmap, samp, m, 0.0).r;
	}
	let d = distance(p, g.eye.xyz);
	let far = 1.0 - smoothstep(0.75 * g.depth.y, g.depth.y, d);
	let keep = a.w * (1.0 - clear) * far;
	// The lip (A) only where nothing is carved: a mark's rim ring that falls inside the next mark's wall would ridge it (D2g).
	var h = keep * (g.depth.x + g.look.w * (1.0 + noise(p.xy / 1.5))) + keep * f.a * g.look.z * (1.0 - smoothstep(0.0, 0.08, max(f.r, f.g)));
	// A low camera never sits inside snow: within 1.2 m the layer bends down to 25 cm under it.
	let hd = distance(p.xy, g.eye.xy);
	let bend = 1.0 - smoothstep(0.6, 1.2, hd);
	if (bend > 0.0 && g.eye.z < p.z + h + 0.25) {
		h = mix(h, min(h, max(g.eye.z - 0.25 - p.z, 0.0)), bend);
	}
	return h;
}

struct LOut {
	@builtin(position) pos: vec4<f32>,
	// the shell point (a crater vertex: its point)
	@location(0) w: vec3<f32>,
	// textured: the vertex light (1 = the texture as is); else the colour
	@location(1) col: vec3<f32>,
	// the shell height over the ground
	@location(2) h: f32,
	// 1 = textured
	@location(4) @interpolate(flat) tx: f32,
	// the ground point under w
	@location(5) gw: vec3<f32>,
	// the ground's texture coordinates
	@location(6) uv: vec2<f32>,
};

@vertex
fn vs_layer(@location(0) a: vec4<f32>, @location(1) b: vec4<f32>, @location(2) c: vec4<f32>, @location(3) d: vec4<f32>) -> LOut {
	var o: LOut;
	o.col = c.rgb;
	o.uv = d.xy;
	let ha = lift(a);
	var hb = ha;
	if (any(a.xyz != b.xyz)) {
		hb = lift(b);
	}
	let gw = mix(a.xyz, b.xyz, c.w);
	let h = mix(ha, hb, c.w);
	let q = gw + vec3<f32>(0.0, 0.0, h);
	o.pos = g.vp * vec4<f32>(q, 1.0);
	o.w = q;
	o.gw = gw;
	o.h = h;
	o.tx = step(0.5, d.z);
	return o;
}

// The trench floor's height over the ground (m): the layer is never opened to the bare ground.
const FLOOR: f32 = 0.03;
// The march's height tolerance (m).
const EPS: f32 = 0.001;

// The snow height over the ground at p for a shell of height h: the carve and the melt open it down to the floor.
fn snow_at(p: vec2<f32>, h: f32) -> f32 {
	let f = field(p);
	return max(h * (1.0 - max(f.r, f.g)), FLOOR);
}

// The world's GS fog over distance fd: 0 = all fog, 1 = none.
fn fog_k(fd: f32) -> f32 {
	return clamp(g.fog.z + (fd - g.fog.x) * (g.fog.w - g.fog.z) / max(g.fog.y - g.fog.x, 0.001), min(g.fog.z, g.fog.w), 255.0) / 255.0;
}

struct FOut {
	@location(0) c: vec4<f32>,
	@builtin(frag_depth) z: f32,
};

// The eye ray enters the shell at w. Where the field opens the layer (a trench, a melt) it marches on through the air until it
// meets the snow surface `snow_at` (20 steps + 5 halvings), at the latest the floor. Returns the hit (w = 0: no march).
fn trace(w: vec3<f32>, h: f32, gn: vec3<f32>) -> vec4<f32> {
	let f0 = field(w.xy);
	if (1.0 - max(f0.r, f0.g) > 0.999) {
		return vec4<f32>(w, 0.0);
	}
	let d = normalize(w - g.eye.xyz);
	// Height over the ground plane lost per metre along the ray.
	let rate = -dot(gn, d) / gn.z;
	// The opened surface straight under w: the stand-in when the ray does not descend over the local ground (a slope turned away from
	// the eye, a ledge's rounded edge) or is still in the air after 3 m; never a hole into the scene behind (D2g).
	let under = vec4<f32>(w.xy, w.z - (h - snow_at(w.xy, h)), 1.0);
	if (rate <= 1e-4) {
		return under;
	}
	let tmax = max(min((h - FLOOR) / rate, 3.0), 0.01);
	let stp = tmax / 20.0;
	var s0 = 0.0;
	var s1 = -1.0;
	// EPS: the last step lands on the floor exactly (a full print opens to FLOOR); without it rounding missed it = a hole (D2g).
	for (var k = 1; k <= 20; k = k + 1) {
		let s = stp * f32(k);
		if (h - rate * s <= snow_at((w + d * s).xy, h) + EPS) {
			s0 = s - stp;
			s1 = s;
			break;
		}
	}
	if (s1 < 0.0) {
		return under;
	}
	for (var k = 0; k < 5; k = k + 1) {
		let s = 0.5 * (s0 + s1);
		if (h - rate * s <= snow_at((w + d * s).xy, h) + EPS) {
			s1 = s;
		} else {
			s0 = s;
		}
	}
	return vec4<f32>(w + d * s1, 1.0);
}

@fragment
fn fs_layer(i: LOut) -> FOut {
	// Derivatives first (before any branch or discard).
	let dwx = dpdx(i.w);
	let dwy = dpdy(i.w);
	let dux = dpdx(i.uv);
	let duy = dpdy(i.uv);
	let cg = cross(dpdx(i.gw), dpdy(i.gw));
	var gn = vec3<f32>(0.0, 0.0, 1.0);
	if (dot(cg, cg) > 1e-20) {
		gn = normalize(cg);
		if (gn.z < 0.0) {
			gn = -gn;
		}
	}
	gn = normalize(vec3<f32>(gn.xy, max(gn.z, 0.2)));
	let l = g.light.xyz;
	var o: FOut;
	var rgb = i.col;
	var hit = i.w;
	{
		if (i.h < 0.01) {
			discard;
		}
		let t = trace(i.w, i.h, gn);
		if (t.w < 0.0) {
			discard;
		}
		hit = t.xyz;
		var n = gn;
		if (t.w > 0.5) {
			// The normal of ground + snow by differences (5 cm) over the ground slope.
			let e = 0.05;
			let sx = (snow_at(hit.xy + vec2<f32>(e, 0.0), i.h) - snow_at(hit.xy - vec2<f32>(e, 0.0), i.h)) / (2.0 * e);
			let sy = (snow_at(hit.xy + vec2<f32>(0.0, e), i.h) - snow_at(hit.xy - vec2<f32>(0.0, e), i.h)) / (2.0 * e);
			n = normalize(vec3<f32>(gn.x / gn.z - sx, gn.y / gn.z - sy, 1.0));
		}
		// The ground's texture at the hit: uv moved by the hit's xy offset through the screen Jacobian.
		var uv = i.uv;
		let det = dwx.x * dwy.y - dwy.x * dwx.y;
		if (abs(det) > 1e-14) {
			let dp = hit.xy - i.w.xy;
			uv = uv + ((dp.x * dwy.y - dwy.x * dp.y) / det) * dux + ((dwx.x * dp.y - dp.x * dwx.y) / det) * duy;
		}
		let texel = textureSampleGrad(ltex, lsamp, uv, dux, duy).rgb;
		if (i.tx > 0.5) {
			rgb = texel * i.col;
		}
		// Lit relative to the ground: the untouched layer is the ground raised; walls by their slope, never black.
		let lit = clamp(1.0 + g.light.w * (dot(n, l) - dot(gn, l)) / max(l.z, 0.2), 0.65, 1.5);
		let fh = field(hit.xy);
		let open = 1.0 - max(fh.r, fh.g);
		rgb = rgb * lit * (1.0 - 0.18 * clamp(max(1.0 - open, fh.b), 0.0, 1.0));
		// Sparse glints on the untouched top.
		let v = normalize(g.eye.xyz - hit);
		let cell = floor(hit * 22.0);
		let k = step(0.996, hash2(cell.xy + vec2<f32>(cell.z * 7.31, cell.z * 3.17))) * open;
		rgb = rgb + vec3<f32>(k * g.look.x * pow(max(dot(normalize(l + v), n), 0.0), 24.0));
		// The depth 2 cm nearer the eye (no speckled fight, D2g). A low surface (an opened print floor, the layer bent flat under a low
		// camera) takes its depth from the eye-ray point 8 cm HIGHER (vertical, at most half the way to the eye): the level's own ground
		// or an ice piece up to ~11 cm over the plane stays under the darkened floor (D2h: the bright oval + spike in a Siberius print).
		let hs = select(i.h, snow_at(hit.xy, i.h), t.w > 0.5);
		let toe = g.eye.xyz - hit;
		let up = max(normalize(toe).z, 0.1);
		let low = 1.0 - smoothstep(FLOOR + 0.02, FLOOR + 0.10, hs);
		let pull = max(0.02, low * min(0.08 / up, 0.5 * length(toe)));
		let cp = g.vp * vec4<f32>(hit + normalize(toe) * pull, 1.0);
		o.z = clamp(cp.z / cp.w, 0.0, 1.0);
	}
	o.c = vec4<f32>(mix(g.fog_colour.rgb, rgb, fog_k(distance(hit, g.eye.xyz))), 1.0);
	return o;
}

// ---- Build 89 (R35): the sand crater mesh (crater_mesh.rs vertices: a = (x, y, z moved, dz), b = (profile slope dz/dx, dz/dy,
// LOD dz mid, LOD dz far), c = (vertex light or colour, -1), d = (u, v, textured, far only)).

// [b104 KN2] The drawn terrain's height change at this crater-mesh vertex: retail's geomorph (formats terrain.rs `pose`) moves the
// stage-1 vertices to the mid shape between view depth 2 B and 4 B, then stage 0 to the far shape until 6 B; a fragment with the
// far mesh forced (d.w) is at the far shape at any depth. s = 2 B (crater row 0 z, set only under Draw distance Low; 0 = the terrain
// is drawn at its near LOD: no change). The view depth is the clip w of the unmoved vertex (projection.rs: w = view depth in m).
fn crater_lod_dz(a: vec4<f32>, b: vec4<f32>, d: vec4<f32>) -> f32 {
	if (d.w > 0.5) {
		return b.w;
	}
	let s = g.crater[0].z;
	if (s <= 0.0) {
		return 0.0;
	}
	let z = (g.vp * vec4<f32>(a.xyz, 1.0)).w;
	return b.z * clamp((z - s) / s, 0.0, 1.0) + (b.w - b.z) * clamp((z - 2.0 * s) / s, 0.0, 1.0);
}
struct COut {
	@builtin(position) pos: vec4<f32>,
	@location(0) w: vec3<f32>,
	// textured: the vertex light (1 = the texture as is); else the colour
	@location(1) col: vec3<f32>,
	// the crater profile's slope (dz/dx, dz/dy)
	@location(2) slope: vec2<f32>,
	// the profile's height change here (m, < 0 in the bowl)
	@location(3) dz: f32,
	@location(4) uv: vec2<f32>,
	@location(5) @interpolate(flat) tx: f32,
};

@vertex
fn vs_crater(@location(0) a: vec4<f32>, @location(1) b: vec4<f32>, @location(2) c: vec4<f32>, @location(3) d: vec4<f32>) -> COut {
	var o: COut;
	// Pulled 2 cm to the eye so the bowl's flat edge and its rim win against the terrain around the hole; [b104 KN2] on the drawn LOD.
	let p = vec3<f32>(a.xy, a.z + crater_lod_dz(a, b, d));
	let w = p + normalize(g.eye.xyz - p) * 0.02;
	o.pos = g.vp * vec4<f32>(w, 1.0);
	o.w = a.xyz;
	o.col = c.rgb;
	o.slope = b.xy;
	o.dz = a.w;
	o.uv = d.xy;
	o.tx = step(0.5, d.z);
	return o;
}

@fragment
fn fs_crater(i: COut) -> @location(0) vec4<f32> {
	// The texel first (uniform control flow), then the rest.
	let texel = textureSample(ltex, lsamp, i.uv).rgb;
	var rgb = i.col;
	if (i.tx > 0.5) {
		rgb = texel * i.col;
	}
	// The nearest crater in radii (the rows of the craters this mesh shows, crater_mesh.rs `rows`): past 1.08 R the rim fades into
	// the untouched sand under it (alpha); outside the rim nothing.
	var s = 1e9;
	let n = min(u32(g.crater[0].x), 32u);
	for (var k = 0u; k < n; k = k + 1u) {
		let a = g.crater[1u + 2u * k];
		s = min(s, length(i.w.xy - a.xy) / max(a.w, 0.01));
	}
	let alpha = 1.0 - smoothstep(1.08, CRATER_RIM_OUT, s);
	if (alpha <= 0.004) {
		discard;
	}
	// Smooth light from the profile's slope, relative to flat ground (untouched sand = the terrain's own light); darker with the depth
	// (full from CRATER_SHADE_DEPTH down: the deep bowls since 2026-12-04 read as deep, not a lit ring).
	let l = g.light.xyz;
	let nrm = normalize(vec3<f32>(-i.slope, 1.0));
	let lit = clamp(1.0 + g.light.w * (dot(nrm, l) - l.z) / max(l.z, 0.2), 0.45, 1.6);
	rgb = rgb * lit * (1.0 - 0.3 * g.look.y * clamp(-i.dz / CRATER_SHADE_DEPTH, 0.0, 1.0));
	return vec4<f32>(mix(g.fog_colour.rgb, rgb, fog_k(distance(i.w, g.eye.xyz))), alpha);
}
