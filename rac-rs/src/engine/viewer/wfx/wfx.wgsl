// [PC] Weapon effects (b126 B0, wfx/gpu.rs): one instanced draw of camera-facing / stretched / segment / flat cards. Every card is placed
// at any time of its life in closed form (`motion`), so the CPU writes a card once. Premultiplied output: an additive card writes alpha 0.
// Group 0 the level shader's block (view_proj), group 1 this pass, group 2 the soft-particle block of partfx.rs (scene depth).
struct U { view_proj: mat4x4<f32>, sky_view_proj: mat4x4<f32> };
@group(0) @binding(0) var<uniform> u: U;

// eye.xyz; right.xyz / up.xyz: the view's axes; t: (kit time s, soft distance m, glow gain, -).
struct WU { eye: vec4<f32>, right: vec4<f32>, up: vec4<f32>, t: vec4<f32> };
// parts.rs `Card` (128 bytes).
struct Card { p0: vec4<f32>, v0: vec4<f32>, m: vec4<f32>, c0: vec4<f32>, c1: vec4<f32>, b: vec4<f32>, f: vec4<f32>, g: vec4<f32> };
@group(1) @binding(0) var<uniform> wu: WU;
@group(1) @binding(1) var<storage, read> cards: array<Card>;
@group(1) @binding(2) var atlas: texture_2d_array<f32>;
@group(1) @binding(3) var asamp: sampler;
// [b133 WA2] The explosion books (book.rs): RG8 layers of 8 x 8 frames, R = temperature (or light), G = opacity.
@group(1) @binding(4) var book: texture_2d_array<f32>;

struct SoftU { p: vec4<f32>, n: vec4<f32>, l: array<vec4<f32>, 16> };
@group(2) @binding(0) var<uniform> soft: SoftU;
@group(2) @binding(1) var soft_depth: texture_depth_multisampled_2d;

const K_SPARK: f32 = 1.0;
const K_SEG: f32 = 2.0;
const K_DECAL: f32 = 4.0;
// book.rs `BASE`: a card layer from here on is a book (BASE + 8 x palette + book).
const BOOK_BASE: f32 = 64.0;

// [b133 WA2] A card's own stable hash (its birth place / time and start speed): the mirror and turn of a book card.
fn card_hash(c: Card) -> u32 {
	var h = (bitcast<u32>(c.p0.x) * 0x9e3779b9u) ^ (bitcast<u32>(c.p0.y) * 0x85ebca6bu) ^ (bitcast<u32>(c.p0.z) * 0xc2b2ae35u);
	h = h ^ (bitcast<u32>(c.p0.w) * 0x27d4eb2fu) ^ (bitcast<u32>(c.v0.x) * 0x165667b1u) ^ (bitcast<u32>(c.v0.w) * 0xd3a2646cu);
	h = (h ^ (h >> 15u)) * 0x2c1b3c6du;
	h = (h ^ (h >> 12u)) * 0x297a2d39u;
	return h ^ (h >> 15u);
}

// The depth rebuilt from w (viewer.rs world_clip, as firebook.wgsl).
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

fn corner(i: u32) -> vec2<f32> {
	var c = array<vec2<f32>, 6>(vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0));
	return c[i];
}

// parts.rs `pos_at`: p0 + v0 (1 - e^(-d a)) / d (d -> 0: v0 a) + (0, 0, -g a^2 / 2), never below the floor.
fn motion(c: Card, age: f32) -> vec3<f32> {
	let d = c.m.y;
	var k = age;
	if (d > 1.0e-4) {
		k = (1.0 - exp(-d * age)) / d;
	}
	var p = c.p0.xyz + c.v0.xyz * k;
	p.z = max(p.z - 0.5 * c.m.x * age * age, c.g.y);
	return p;
}

fn speed(c: Card, age: f32) -> vec3<f32> {
	return c.v0.xyz * exp(-c.m.y * age) - vec3<f32>(0.0, 0.0, c.m.x * age);
}

fn unit_or(v: vec3<f32>, d: vec3<f32>) -> vec3<f32> {
	let l = length(v);
	if (l < 1.0e-5) {
		return d;
	}
	return v / l;
}

struct VOut {
	@builtin(position) pos: vec4<f32>,
	// The card's own 0..1 coordinates (x may run past 1: a scrolling segment).
	@location(0) uv: vec2<f32>,
	// The cell: (u0, v0, size), layer.
	@location(1) @interpolate(flat) cell: vec4<f32>,
	@location(2) col: vec4<f32>,
	// (additive, glow share, kind, soft distance m: [b134 WA3] 0 = the pass's own)
	@location(3) @interpolate(flat) k: vec4<f32>,
	// [b133 WA2] A book card's second frame: (u0, v0, blend, [b134 WA3] rim phase). [b134 SC] A ground mark: (reach down m, heat,
	// -, turn rad).
	@location(4) @interpolate(flat) fb: vec4<f32>,
	// [b134 SC] The card's world place (a ground mark rebuilds the scene point on its ray from it).
	@location(5) wp: vec4<f32>,
	// [b134 SC] A ground mark: its centre (the blast) and radius m. A book card: its rim (`RIM`) start and end.
	@location(6) @interpolate(flat) mk: vec4<f32>,
};

@vertex fn vs_wfx(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VOut {
	let c = cards[ii];
	var o: VOut;
	o.pos = vec4<f32>(0.0, 0.0, 0.0, 1.0);
	o.fb = vec4<f32>(0.0);
	o.wp = vec4<f32>(0.0);
	o.mk = vec4<f32>(RIM, 0.0, 0.0);
	let age = wu.t.x - c.p0.w;
	let life = c.v0.w;
	var a = 0.0;
	if (life > 0.0) {
		a = age / life;
		if (age < 0.0 || a >= 1.0) {
			return o;
		}
	}
	// [b134 SC] A ground mark (look_scorch.rs: glow share < 0).
	if (c.g.z < 0.0) {
		return vs_mark(c, vi, max(age, 0.0), a);
	}
	let kind = c.b.w % 16.0;
	let s = mix(c.m.z, c.m.w, a) * 0.5;
	var q = corner(vi);
	var uv = vec2<f32>(q.x * 0.5 + 0.5, 0.5 - q.y * 0.5);
	// [b133 WA2] A book card is mirrored by its hash; a smoke card (palette 2) also turns a little: no two puffs alike.
	let is_book = c.f.x >= BOOK_BASE;
	// [b134 WA3] A smoke-book card (palette 2): the cloud and puffs of a blast.
	let smoke = is_book && floor((c.f.x - BOOK_BASE) / 8.0) == 2.0;
	var rim = 0.0;
	if (is_book && kind != K_SEG) {
		let h = card_hash(c);
		if ((h & 1u) == 1u) {
			uv.x = 1.0 - uv.x;
		}
		rim = f32((h >> 20u) & 1023u) / 1023.0 * 6.2831853;
		if (smoke) {
			let r = (f32((h >> 8u) & 1023u) / 1023.0 - 0.5) * 0.8;
			q = vec2<f32>(q.x * cos(r) - q.y * sin(r), q.x * sin(r) + q.y * cos(r));
		}
	}
	let p = motion(c, max(age, 0.0));
	// [b134 WA3] A card the eye is in or right at (a blast at the camera) fades: a smoke card to nothing (the eye sees through the
	// cloud, no dark wall), any other card to `NEAR_KEEP` (a fireball / flash at the eye never whites out the picture). `ratio` =
	// half-size over eye distance (a card fills a 70 degree picture's height at ~0.7).
	// [b135 W1] RV134 B n5: a segment (beam) by the eye's distance to the segment, not to its start (a first-person view down a beam
	// sleeve was a bright full-screen band).
	var nd = distance(wu.eye.xyz, p);
	if (kind == K_SEG) {
		let pe = c.b.xyz - p;
		let st = clamp(dot(wu.eye.xyz - p, pe) / max(dot(pe, pe), 1.0e-6), 0.0, 1.0);
		nd = distance(wu.eye.xyz, p + pe * st);
	}
	let near = near_fade(s / max(nd, 1.0e-3), smoke, kind);
	var w = p + wu.right.xyz * (q.x * s) + wu.up.xyz * (q.y * s);
	if (kind == K_SPARK) {
		let v = speed(c, max(age, 0.0));
		let l = length(v);
		if (l > 1.0e-3) {
			let dir = v / l;
			let side = unit_or(cross(dir, wu.eye.xyz - p), wu.up.xyz);
			w = p + dir * (q.x * (s + 0.5 * l * c.g.x)) + side * (q.y * s);
		}
	} else if (kind == K_SEG) {
		let e = c.b.xyz;
		let along = q.x * 0.5 + 0.5;
		let side = unit_or(cross(e - p, wu.eye.xyz - 0.5 * (p + e)), wu.up.xyz);
		w = mix(p, e, along) + side * (q.y * s);
		// [b128 K] A Live card (life 0) is remade each frame (age ~0): its beam scrolls on the kit clock.
		uv.x = along + select(max(age, 0.0), wu.t.x, life <= 0.0) * c.f.w;
	} else if (kind == K_DECAL) {
		let n = unit_or(c.b.xyz, vec3<f32>(0.0, 0.0, 1.0));
		var r = vec3<f32>(0.0, 0.0, 1.0);
		if (abs(n.z) > 0.9) {
			r = vec3<f32>(1.0, 0.0, 0.0);
		}
		let t1 = normalize(cross(n, r));
		let t2 = cross(n, t1);
		w = p + n * 0.02 + t1 * (q.x * s) + t2 * (q.y * s);
	}
	// The flipbook frame: by fps, else over the life (a Live card: over each second of the kit clock). A segment keeps its first cell (it scrolls).
	let frames = max(c.f.z, 1.0);
	var fr = 0.0;
	if (kind != K_SEG) {
		if (c.f.w > 0.0) {
			fr = floor(select(max(age, 0.0), wu.t.x, life <= 0.0) * c.f.w) % frames;
		} else if (life > 0.0) {
			fr = min(floor(a * frames), frames - 1.0);
		} else {
			// [b127 RE] A Live card (life 0) is remade every display frame with born = this frame's kit time, so its age is ~0: the
			// frames run over each second of the kit clock instead (review A2 n1).
			fr = floor(fract(wu.t.x) * frames);
		}
	}
	let grid = max(floor(c.g.w / 2.0), 1.0);
	// [b133 WA2] A book plays its frames over the life (or by fps) and blends the two nearest: smooth at any life.
	var fb = 0.0;
	var blend = 0.0;
	if (is_book && kind != K_SEG) {
		var fp = fract(wu.t.x) * frames;
		// [b134 F1] RV133 B n3: a Live book card (fps 0) loops each second of the kit clock: its last frame blends into frame 0.
		var wrap = true;
		if (c.f.w > 0.0) {
			fp = min(max(age, 0.0) * c.f.w, frames - 1.0);
			wrap = false;
		} else if (life > 0.0) {
			fp = a * (frames - 1.0);
			wrap = false;
		}
		fr = floor(fp);
		fb = select(min(fr + 1.0, frames - 1.0), (fr + 1.0) % frames, wrap);
		blend = fp - fr;
	}
	let idx = c.f.y + fr;
	let col = idx % grid;
	let row = floor(idx / grid) % grid;
	o.cell = vec4<f32>(col / grid, row / grid, 1.0 / grid, c.f.x);
	let idb = c.f.y + fb;
	o.fb = vec4<f32>((idb % grid) / grid, (floor(idb / grid) % grid) / grid, blend, 0.0);
	o.pos = world_clip(u.view_proj, w);
	o.wp = vec4<f32>(w, 1.0);
	// [b134 SC] WC2's ask (tour 133 B: a small fireball's edge read hard): a small book card starts its rim further in (`rim_of`).
	o.mk = vec4<f32>(rim_of(s), 0.0, 0.0);
	// [b135 W1] Tour 134 B (R&C1 Bomb Glove: the ball's edge hard on its first frames): a young fire-book card's rim starts further in.
	if (is_book && !smoke && life > 0.0) {
		o.mk.x = o.mk.x * mix(RIM_YOUNG.x, 1.0, smoothstep(0.0, RIM_YOUNG.y, a));
	}
	o.uv = uv;
	o.col = mix(c.c0, c.c1, a);
	o.col.a = o.col.a * near;
	o.fb.w = rim;
	// [b134 WA3] A book card fades into the scene over a share of its size (a 10 m cloud meeting the ground over 0.3 m was a hard
	// flat edge).
	o.k = vec4<f32>(c.g.w % 2.0, c.g.z, kind, select(0.0, s * select(SOFT_BOOK, SOFT_SMOKE, smoke), is_book));
	return o;
}

// [b134 WA3] Near-eye fade (`vs_wfx`): a smoke card fades out from `NEAR_SMOKE.x` to `.y` (half-size over eye distance), any other
// camera-facing card down to `NEAR_KEEP` from `NEAR_ANY.x` to `.y`. Decals (on a surface) never fade. [b135 W1] Segments (beams) fade
// as any card by their half-width over the eye's distance to the segment (n5).
const NEAR_SMOKE: vec2<f32> = vec2<f32>(0.45, 1.0);
const NEAR_ANY: vec2<f32> = vec2<f32>(0.9, 2.2);
const NEAR_KEEP: f32 = 0.3;
// [b134 WA3] Soft-particle distance of a book card, share of its half-size (smoke softer than fire).
const SOFT_SMOKE: f32 = 0.45;
const SOFT_BOOK: f32 = 0.35;
// [b134 WA3] A book card's rim: its opacity goes to zero between these radii (share of the half-size; 1 = the card's edge midpoint),
// the radius wobbled by `RIM_WOB` (two sines round the card, phase from its hash): no straight card edge, no cookie-cutter lobes.
const RIM: vec2<f32> = vec2<f32>(0.62, 0.97);
const RIM_WOB: f32 = 0.05;

// [b134 WA3] Fire-book shading: opacity of the coldest texels (share), the temperatures over which it comes back to full, the ramp's
// temperature gamma (< 1 = hotter).
const FIRE_SOOT_A: f32 = 0.35;
const FIRE_CLEAR: vec2<f32> = vec2<f32>(0.1, 0.45);
const FIRE_GAMMA: f32 = 0.8;

fn near_fade(ratio: f32, smoke: bool, kind: f32) -> f32 {
	if (kind == K_DECAL) {
		return 1.0;
	}
	if (smoke) {
		return 1.0 - smoothstep(NEAR_SMOKE.x, NEAR_SMOKE.y, ratio);
	}
	return mix(1.0, NEAR_KEEP, smoothstep(NEAR_ANY.x, NEAR_ANY.y, ratio));
}

// [b134 WA3] A book card's rim mask at its own 0..1 coordinates (`RIM`). [b134 SC] `rim` = its start and end (`rim_of`).
fn rim_mask(local: vec2<f32>, phase: f32, rim: vec2<f32>) -> f32 {
	let d = local - vec2<f32>(0.5);
	let ang = atan2(d.y, d.x);
	let r = 2.0 * length(d) + RIM_WOB * (sin(5.0 * ang + phase) + 0.6 * sin(9.0 * ang - 1.7 * phase));
	return 1.0 - smoothstep(rim.x, rim.y, r);
}

// [b134 SC] A book card's rim for its half-size `s` (m): `RIM` from `RIM_SMALL.y` m up, starting at `RIM_SMALL.x` at or under
// `RIM_SMALL.z` m (a 1.2 m mine's ball is a ~1.3 m half-size card: few pixels over its edge read as a hard sphere).
const RIM_SMALL: vec3<f32> = vec3<f32>(0.42, 4.0, 1.0);
// [b135 W1] A fire-book card's rim start x `RIM_YOUNG.x` at its birth, back to 1 over the first `RIM_YOUNG.y` of its life (the ignition
// frames fill the card to the rim: the young ball's edge read hard in tour 134 B).
const RIM_YOUNG: vec2<f32> = vec2<f32>(0.6, 0.3);
fn rim_of(s: f32) -> vec2<f32> {
	return vec2<f32>(mix(RIM_SMALL.x, RIM.x, smoothstep(RIM_SMALL.z, RIM_SMALL.y, s)), RIM.y);
}

fn soft_fade(pos: vec4<f32>, dist: f32) -> f32 {
	let n = soft.p.x;
	let f = soft.p.y;
	let dfull = vec2<i32>(textureDimensions(soft_depth)) - vec2<i32>(1);
	let zs = textureLoad(soft_depth, clamp(vec2<i32>(pos.xy), vec2<i32>(0), dfull), 0);
	let ls = n * f / (f - zs * (f - n));
	let lf = n * f / (f - pos.z * (f - n));
	return clamp((ls - lf) / max(max(wu.t.y, dist), 1.0e-3), 0.0, 1.0);
}

// [b133 WA2] A book texel's colour. Palette 0: the fire ramp (firebook.wgsl `ramp`, HDR lift on the hottest part) over a dark soot
// floor where it has cooled; 1: the same ramp in blue-white (a plasma blast from the same book); 2: smoke, R = its light from above.
// gen_blastbook.py `shade_fire` / `sheet` draw the same for the contact sheets.
fn book_rgb(t: f32, pal: i32) -> vec3<f32> {
	if (pal == 2) {
		return vec3<f32>(0.3 + 1.4 * t);
	}
	var k = array<f32, 8>(0.0, 0.15, 0.3, 0.5, 0.65, 0.8, 0.9, 1.0);
	var c = array<vec3<f32>, 8>(vec3<f32>(0.0, 0.0, 0.0), vec3<f32>(0.12, 0.01, 0.002), vec3<f32>(0.45, 0.035, 0.005), vec3<f32>(1.0, 0.24, 0.016), vec3<f32>(1.0, 0.42, 0.045), vec3<f32>(1.0, 0.62, 0.12), vec3<f32>(1.0, 0.82, 0.35), vec3<f32>(1.0, 0.96, 0.78));
	if (pal == 1) {
		c = array<vec3<f32>, 8>(vec3<f32>(0.0, 0.0, 0.0), vec3<f32>(0.004, 0.01, 0.1), vec3<f32>(0.01, 0.05, 0.42), vec3<f32>(0.05, 0.25, 1.0), vec3<f32>(0.12, 0.45, 1.0), vec3<f32>(0.3, 0.68, 1.0), vec3<f32>(0.6, 0.86, 1.0), vec3<f32>(0.9, 0.97, 1.0));
	}
	let x = clamp(t, 0.0, 1.0);
	var o = c[7];
	for (var i = 0; i < 7; i++) {
		if (x <= k[i + 1]) {
			o = mix(c[i], c[i + 1], (x - k[i]) / (k[i + 1] - k[i]));
			break;
		}
	}
	let lift = clamp((x - 0.75) / 0.25, 0.0, 1.0);
	return max(o * (1.0 + lift * lift), vec3<f32>(0.05, 0.045, 0.04) * (1.0 - clamp(x / 0.3, 0.0, 1.0)));
}

struct FxOut { @location(0) c: vec4<f32>, @location(1) glow: vec4<f32> };

// [b134 SC] Ground marks (look_scorch.rs): the kind handed to the fragment stage, the volume over / under the blast (m: `MARK_UP`
// over it, `MARK_DOWN.x + MARK_DOWN.y` x the radius under it), the soft band at its top and bottom (m), the up-facing gate (|normal z|
// from .x to .y: ground and floors, not walls or a body's sides), the nearest the card comes to the eye (m), the fade in (s) and the
// share of the life it holds before fading, the hot centre's life (s) and gain, the soot colour, the soot halo's opacity.
const K_MARK: f32 = 5.0;
const MARK_UP: f32 = 0.3;
const MARK_DOWN: vec2<f32> = vec2<f32>(1.2, 0.4);
const MARK_FEATHER: f32 = 0.2;
// [b135 W1] RV134 B n3: the top of the window over the blast: full up to `MARK_RISE.x + MARK_RISE.y` x the distance from the centre
// (m; at most `MARK_UP - MARK_TOP_F`), gone `MARK_TOP_F` m above that: a shoe top or a low crate at the centre takes no soot, the
// ground of an up-slope keeps it toward the rim.
const MARK_RISE: vec2<f32> = vec2<f32>(0.1, 0.15);
const MARK_TOP_F: f32 = 0.08;
const MARK_FACE: vec2<f32> = vec2<f32>(0.7, 0.9);
const MARK_NEAR: f32 = 0.5;
const MARK_IN: f32 = 0.3;
const MARK_HOLD: f32 = 0.45;
const MARK_HEAT: vec2<f32> = vec2<f32>(1.5, 1.6);
const MARK_SOOT: vec3<f32> = vec3<f32>(0.045, 0.036, 0.03);
const MARK_HALO: f32 = 0.55;
// [b134 SC] The piece's drawing fills ~0.7 of its cell: scaled by this it fills the mark's disc.
const MARK_FILL: f32 = 0.72;

// [b134 SC] A ground mark's card: a camera-facing card on the near side of the sphere round the mark's volume, as big as the
// sphere looks from the eye (the eye inside: a card that fills the picture), so every pixel whose scene point can lie in the
// volume runs `fs_mark`. The birth place (`p0`) is the blast; the card's own path (far away, for the draw order) is not used.
fn vs_mark(c: Card, vi: u32, age: f32, a: f32) -> VOut {
	var o: VOut;
	let rad = max(mix(c.m.z, c.m.w, a) * 0.5, 0.05);
	let down = MARK_DOWN.x + MARK_DOWN.y * rad;
	let hh = 0.5 * (MARK_UP + down);
	let ctr = vec3<f32>(c.p0.xy, c.p0.z + MARK_UP - hh);
	let rs = sqrt(rad * rad + hh * hh);
	let to = ctr - wu.eye.xyz;
	let d = max(length(to), 1.0e-4);
	var dir = to / d;
	let dn = max(d - rs, MARK_NEAR);
	var half = 8.0 * dn;
	if (d > 1.02 * rs) {
		let x = rs / d;
		half = min(1.05 * dn * x / sqrt(max(1.0 - x * x, 1.0e-4)), half);
	} else {
		// [b135 W1] RV134 B n2: the eye in (or at) the volume: the card faces the view (forward = up x right), not the centre, so it
		// fills the picture wherever the camera looks (looking down at the feet in a big crater cut the mark by a straight edge).
		dir = unit_or(cross(wu.up.xyz, wu.right.xyz), dir);
	}
	let t1 = unit_or(cross(dir, wu.up.xyz), wu.right.xyz);
	let t2 = cross(t1, dir);
	let q = corner(vi);
	let w = wu.eye.xyz + dir * dn + t1 * (q.x * half) + t2 * (q.y * half);
	o.pos = world_clip(u.view_proj, w);
	o.wp = vec4<f32>(w, 1.0);
	o.uv = vec2<f32>(0.0);
	let grid = max(floor(c.g.w / 2.0), 1.0);
	let idx = c.f.y;
	o.cell = vec4<f32>((idx % grid) / grid, (floor(idx / grid) % grid) / grid, 1.0 / grid, c.f.x);
	let fade = smoothstep(0.0, MARK_IN, age) * (1.0 - smoothstep(MARK_HOLD, 1.0, a));
	o.col = vec4<f32>(c.c0.rgb, mix(c.c0.a, c.c1.a, a) * fade);
	o.k = vec4<f32>(0.0, 0.0, K_MARK, 0.0);
	let turn = f32((card_hash(c) >> 12u) & 1023u) / 1023.0 * 6.2831853;
	o.fb = vec4<f32>(down, 1.0 - smoothstep(0.0, MARK_HEAT.x, age), 0.0, turn);
	o.mk = vec4<f32>(c.p0.xyz, rad);
	return o;
}

// [b134 SC] The scene point under a fragment: on the ray from the eye through the card's own place `wp`, at the scene depth's
// distance (linear depths along one ray scale with the distance). Its screen derivatives give the surface's normal (`fs_mark`).
fn scene_point(pos: vec4<f32>, wp: vec3<f32>) -> vec3<f32> {
	let n = soft.p.x;
	let f = soft.p.y;
	let dfull = vec2<i32>(textureDimensions(soft_depth)) - vec2<i32>(1);
	let zs = textureLoad(soft_depth, clamp(vec2<i32>(pos.xy), vec2<i32>(0), dfull), 0);
	let ls = n * f / (f - zs * (f - n));
	let lf = n * f / (f - pos.z * (f - n));
	return wu.eye.xyz + (wp - wu.eye.xyz) * (ls / max(lf, 1.0e-4));
}

// [b134 SC] A ground mark's pixel: the scene point `sp` (its derivatives `sx`, `sy`) inside the mark's volume on an up-facing surface
// gets the piece's shape (its opacity, turned by the card hash) over a soft soot halo, in soot; the hot centre glows in the blast's
// colour over the first `MARK_HEAT.x` s.
fn fs_mark(i: VOut, sp: vec3<f32>, sx: vec3<f32>, sy: vec3<f32>) -> FxOut {
	let rel = sp - i.mk.xyz;
	let rad = i.mk.w;
	let top = min(MARK_UP - MARK_TOP_F, MARK_RISE.x + MARK_RISE.y * length(rel.xy));
	let vz = smoothstep(-i.fb.x, -i.fb.x + MARK_FEATHER, rel.z) * (1.0 - smoothstep(top, top + MARK_TOP_F, rel.z));
	let nrm = cross(sx, sy);
	let ln = length(nrm);
	let face = select(1.0, smoothstep(MARK_FACE.x, MARK_FACE.y, abs(nrm.z) / ln), ln > 1.0e-10);
	let ca = cos(i.fb.w);
	let sa = sin(i.fb.w);
	let q = vec2<f32>(rel.x * ca - rel.y * sa, rel.x * sa + rel.y * ca) / rad;
	let r2 = dot(q, q);
	if (r2 >= 1.0 || vz * face <= 0.0) {
		discard;
	}
	let uv = vec2<f32>(0.5 + 0.5 * MARK_FILL * q.x, 0.5 - 0.5 * MARK_FILL * q.y);
	// The piece's gradients from the scene point's (clamped: a depth edge would pick the smallest mip).
	let k = 0.5 * MARK_FILL * i.cell.z / rad;
	let gx = vec2<f32>(sx.x * ca - sx.y * sa, -(sx.x * sa + sx.y * ca)) * k;
	let gy = vec2<f32>(sy.x * ca - sy.y * sa, -(sy.x * sa + sy.y * ca)) * k;
	let lim = 0.25 * i.cell.z;
	let shape = textureSampleGrad(atlas, asamp, i.cell.xy + uv * i.cell.z, i32(i.cell.w), gx * min(1.0, lim / max(length(gx), 1.0e-6)), gy * min(1.0, lim / max(length(gy), 1.0e-6))).a;
	let halo = MARK_HALO * (1.0 - smoothstep(0.2, 1.0, sqrt(r2)));
	let a = clamp((1.0 - (1.0 - shape) * (1.0 - halo)) * i.col.a * vz * face, 0.0, 1.0);
	if (a < 0.002) {
		discard;
	}
	let heat = i.fb.y * i.fb.y * shape * shape * (1.0 - smoothstep(0.0, 0.6, sqrt(r2)));
	let ember = i.col.rgb * (MARK_HEAT.y * heat * i.col.a);
	var o: FxOut;
	o.c = vec4<f32>(MARK_SOOT * a + ember, a);
	o.glow = vec4<f32>(clamp(ember * wu.t.z * soft.p.w, vec3<f32>(0.0), vec3<f32>(1.0)), 0.0);
	return o;
}

// [b135 W1] The ground marks' own entry point (gpu.rs `mark` pipeline, drawn first in the particle pass: RV134 B M1). The scene point
// and its derivatives here, at the top (uniform control flow); the other cards no longer load the scene depth for it (RV134 B n4).
@fragment fn fs_wfx_mark(i: VOut) -> FxOut {
	let sp = scene_point(i.pos, i.wp.xyz);
	let sx = dpdx(sp);
	let sy = dpdy(sp);
	if (i.k.z != K_MARK) {
		discard;
	}
	return fs_mark(i, sp, sx, sy);
}

@fragment fn fs_wfx(i: VOut) -> FxOut {
	// The gradients of the unwrapped coordinates: no mip seam where a scrolling segment wraps.
	let gx = dpdx(i.uv) * i.cell.z;
	let gy = dpdy(i.uv) * i.cell.z;
	// [b135 W1] A ground mark draws only through `fs_wfx_mark`.
	if (i.k.z == K_MARK) {
		discard;
	}
	let local = vec2<f32>(fract(i.uv.x), clamp(i.uv.y, 0.0, 1.0));
	var tex = vec4<f32>(0.0);
	if (i.cell.w >= BOOK_BASE) {
		let bl = i32(i.cell.w - BOOK_BASE);
		let sa = textureSampleGrad(book, asamp, i.cell.xy + local * i.cell.z, bl % 8, gx, gy).rg;
		let sb = textureSampleGrad(book, asamp, i.fb.xy + local * i.cell.z, bl % 8, gx, gy).rg;
		let s = mix(sa, sb, i.fb.z);
		let pal = bl / 8;
		var op = s.g * rim_mask(local, i.fb.w, i.mk.xy);
		var temp = s.r;
		if (pal != 2) {
			// [b134 WA3] Fire: the burnt-out (cold, sooty) parts thin out (the cloud carries the soot) and the ramp runs hotter, so
			// the ball reads as flames, not a dull red ball (tour 133: weaker than the retail fireball).
			op = op * mix(FIRE_SOOT_A, 1.0, smoothstep(FIRE_CLEAR.x, FIRE_CLEAR.y, temp));
			temp = pow(temp, FIRE_GAMMA);
		}
		tex = vec4<f32>(book_rgb(temp, pal), op);
	} else {
		tex = textureSampleGrad(atlas, asamp, i.cell.xy + local * i.cell.z, i32(i.cell.w), gx, gy);
	}
	var a = clamp(tex.a * i.col.a, 0.0, 1.0);
	if (i.k.z != K_DECAL) {
		a = a * soft_fade(i.pos, i.k.w);
	}
	if (a < 0.002) {
		discard;
	}
	let rgb = tex.rgb * i.col.rgb * a;
	var o: FxOut;
	o.c = vec4<f32>(rgb, a * (1.0 - i.k.x));
	o.glow = vec4<f32>(clamp(rgb * i.k.y * wu.t.z * soft.p.w, vec3<f32>(0.0), vec3<f32>(1.0)), a * i.k.y);
	return o;
}
