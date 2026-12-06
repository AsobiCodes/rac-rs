// [PC] Snow & sand (groundfx/gpu.rs): the footprint decal and the kicked-up puffs, drawn in the level pass after the world.
// The decal is a mesh of the listed ground triangles near live prints; its fragment rebuilds the print height from the field texture
// (ring-addressed texels tagged with their world cell, field.rs) and shades it with a modulate-2x blend (out = 2 * src * dst): below
// 0.5 darkens the floor (pressed, compacted, the shadowed wall), above brightens it (the lit rim, snow glints). No lighting input, so it
// works on every target and with every lighting setting. Puffs: soft premultiplied discs.

struct GU {
	vp: mat4x4<f32>,
	// xyz the eye, w the clock (game seconds: the prints' stamp times are on it)
	eye: vec4<f32>,
	// x the cell (m), y the field side (texels), z the quality (1..3), w unused
	win: vec4<f32>,
	// xyz the unit direction towards the light, w the shading strength
	light: vec4<f32>,
	right: vec4<f32>,
	up: vec4<f32>,
	// rgb the puff colour, w the depth (m) of a full print
	snow: vec4<f32>,
	sand: vec4<f32>,
	// x the fade start (m), y the fade end, z the sparkle strength, w the darkening of the pressed floor
	look: vec4<f32>,
	// [b97] the crater rows of the layer's uniform (layer.wgsl `crater`: the shown craters, zero = none)
	crater: array<vec4<f32>, 65>,
};

@group(0) @binding(0) var<uniform> g: GU;
@group(0) @binding(1) var field: texture_2d<f32>;

// ---- the field (field.rs `recover` and `Field::value`) ----
fn recover(kind: f32, age: f32) -> f32 {
	let snow = kind < 0.5;
	let hold = select(1.5, 20.0, snow);
	let gone = select(12.0, 60.0, snow);
	return 1.0 - smoothstep(hold, gone, age);
}

fn texel_h(gx: i32, gy: i32, kind: f32) -> f32 {
	let n = i32(g.win.y);
	let t = textureLoad(field, vec2<i32>(((gx % n) + n) % n, ((gy % n) + n) % n), 0);
	if (t.z != f32(gx) || t.w != f32(gy)) {
		return 0.0;
	}
	return t.x * recover(kind, g.eye.w - t.y);
}

// The print height at world point p (bilinear between the 4 texel centres around it).
fn height(p: vec2<f32>, kind: f32) -> f32 {
	let c = p / g.win.x - 0.5;
	let b = floor(c);
	let f = c - b;
	let i = vec2<i32>(b);
	let h00 = texel_h(i.x, i.y, kind);
	let h10 = texel_h(i.x + 1, i.y, kind);
	let h01 = texel_h(i.x, i.y + 1, kind);
	let h11 = texel_h(i.x + 1, i.y + 1, kind);
	return mix(mix(h00, h10, f.x), mix(h01, h11, f.x), f.y);
}

fn hash2(p: vec2<f32>) -> f32 {
	return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.547);
}

// ---- the decal ----
struct DOut {
	@builtin(position) pos: vec4<f32>,
	@location(0) world: vec3<f32>,
	@location(1) @interpolate(flat) kind: f32,
};

@vertex
fn vs_decal(@location(0) v: vec4<f32>) -> DOut {
	// Pulled a little toward the eye (more far away) so the decal wins the depth test against its own triangle.
	let to_eye = g.eye.xyz - v.xyz;
	let d = length(to_eye);
	let p = v.xyz + to_eye / max(d, 1e-3) * (0.02 + 0.002 * d);
	var o: DOut;
	o.pos = g.vp * vec4<f32>(p, 1.0);
	o.world = v.xyz;
	o.kind = v.w;
	return o;
}

// [b97] The sand crater mesh's opacity at world point p: layer.wgsl `fs_crater`'s alpha, from the same rows and with the same formula (a test
// in gpu.rs reads both sources). 1 inside 1.08 R of the nearest crater, 0 from CRATER_RIM_OUT R and with no crater.
// [b98] m1 (review 97): `windowed` (the terrain decal) counts crater k only when p lies inside the height window of the crater's mesh
// (crater_mesh.rs `clusters`: |p.z - plane z| <= rise = (|gx| + |gy|) R RIM_OUT + 2 BAND + MAX_DEPTH, row 2k+2 = (D, hole r, gx, gy)); sand
// on a shelf above / below the bowl has no mesh and no terrain hole there, so its prints stay at full strength. The mesh's own fragments
// (`fs_decal_crater`) are not windowed: they match `fs_crater`, which takes every crater.
fn crater_alpha(p: vec3<f32>, windowed: bool) -> f32 {
	var s = 1e9;
	let n = min(u32(g.crater[0].x), 32u);
	for (var k = 0u; k < n; k = k + 1u) {
		let a = g.crater[1u + 2u * k];
		if (windowed) {
			let b = g.crater[2u + 2u * k];
			let rise = (abs(b.z) + abs(b.w)) * a.w * CRATER_RIM_OUT + 0.3 + g.crater[0].y;
			if (abs(p.z - a.z) > rise) {
				continue;
			}
		}
		s = min(s, length(p.xy - a.xy) / max(a.w, 0.01));
	}
	return 1.0 - smoothstep(1.08, CRATER_RIM_OUT, s);
}

// [b96] The same decal over the sand crater mesh (crater_mesh.rs `Vert`: a = x, y, z already moved by the profile, so the floor height is
// the mesh's own). Pulled further to the eye than the mesh's 2 cm (layer.wgsl `vs_crater`) so the print wins its depth test; sand (kind 1).
// [b97] Position only (location 0): the strength is computed per pixel by `crater_alpha`, not carried by a vertex.
struct CDOut {
	@builtin(position) pos: vec4<f32>,
	@location(0) world: vec3<f32>,
};

// [b105 M, review A-m1] The bowl moves with the drawn terrain LOD (layer.wgsl `crater_lod_dz`, the same text: crater_mesh.rs pins it); the
// print quad follows it, else a raised bowl hides the prints and a lowered one floats above them. Row 0 z = 2 B (gpu.rs `draw`).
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

@vertex
fn vs_decal_crater(@location(0) v: vec4<f32>, @location(1) b: vec4<f32>, @location(3) d: vec4<f32>) -> CDOut {
	let m = vec3<f32>(v.xy, v.z + crater_lod_dz(v, b, d));
	let to_eye = g.eye.xyz - m;
	let dd = length(to_eye);
	let p = m + to_eye / max(dd, 1e-3) * (0.03 + 0.002 * dd);
	var o: CDOut;
	o.pos = g.vp * vec4<f32>(p, 1.0);
	o.world = v.xyz;
	return o;
}

// The terrain decal under the mesh shows through by (1 - a): the crater decal's strength is a (the neutral shade is 0.5 of the modulate blend).
@fragment
fn fs_decal_crater(i: CDOut) -> @location(0) vec4<f32> {
	let a = crater_alpha(i.world, false);
	if (a <= 0.004) {
		discard;
	}
	let c = decal_rgb(i.world, 1.0);
	return vec4<f32>(mix(vec3<f32>(0.5), c, a), 1.0);
}

@fragment
fn fs_decal(i: DOut) -> @location(0) vec4<f32> {
	// [b97] Over a shown crater the terrain is cut (viewer.rs `crater_hole`) and this decal sits at the LISTED height: nothing is drawn
	// there (it would shade the hero's legs and enemies in the bowl); the print is the crater decal's, on the bowl. The mesh's rim ring
	// shows it by (1 - a). No crater rows (snow, no craters shown): the old output, bit for bit.
	var keep = 1.0;
	if (g.crater[0].x > 0.5 && i.kind > 0.5) {
		keep = 1.0 - crater_alpha(i.world, true);
		if (keep <= 0.004) {
			discard;
		}
	}
	let c = decal_rgb(i.world, i.kind);
	if (keep >= 1.0) {
		return vec4<f32>(c, 1.0);
	}
	return vec4<f32>(mix(vec3<f32>(0.5), c, keep), 1.0);
}

// [b96] The print's shade (alpha 1 = a full print). Shared by the terrain decal and the crater decal.
fn decal_rgb(world: vec3<f32>, kind: f32) -> vec3<f32> {
	let dist = distance(g.eye.xyz, world);
	let fade = 1.0 - smoothstep(g.look.x, g.look.y, dist);
	let p = world.xy;
	let cell = g.win.x;
	let h = height(p, kind);
	let hx = height(p + vec2<f32>(cell, 0.0), kind);
	let hy = height(p + vec2<f32>(0.0, cell), kind);
	let hxm = height(p - vec2<f32>(cell, 0.0), kind);
	let hym = height(p - vec2<f32>(0.0, cell), kind);
	if (fade <= 0.0 || max(max(abs(h), abs(hx)), max(max(abs(hy), abs(hxm)), abs(hym))) < 0.002) {
		discard;
	}
	let snow = kind < 0.5;
	let depth = select(g.sand.w, g.snow.w, snow);
	// The slope of the pressed surface (central differences) -> its normal; the light from the side makes the walls and rims.
	let grad = vec2<f32>(hx - hxm, hy - hym) * depth / (2.0 * cell);
	let n = normalize(vec3<f32>(-grad, 1.0));
	let l = g.light.xyz;
	let lit = clamp(1.0 + g.light.w * (dot(n, l) - l.z) / max(l.z, 0.2), 0.35, 1.8);
	// A cavity is darker (less sky reaches the floor of a deep print); compacted snow turns grey-blue, pressed sand darker and warmer.
	let press = clamp(-h, 0.0, 1.5);
	let rim = clamp(h, 0.0, 1.0);
	var tint = vec3<f32>(1.0);
	if (snow) {
		tint = mix(vec3<f32>(1.0), vec3<f32>(0.78, 0.85, 0.98), min(press, 1.0) * g.look.w) * (1.0 - 0.10 * press) * (1.0 + 0.18 * rim);
	} else {
		tint = mix(vec3<f32>(1.0), vec3<f32>(0.84, 0.79, 0.73), min(press, 1.0) * g.look.w) * (1.0 - 0.06 * press) * (1.0 + 0.10 * rim);
	}
	var f = tint * lit;
	// High: kicked-up snow sparkles: a few ice facets per 8 mm cell catch the light toward the eye.
	if (snow && g.win.z > 2.5 && g.look.z > 0.0 && (rim > 0.02 || press > 0.05)) {
		let c = floor(p / 0.008);
		let r = hash2(c);
		if (r > 0.82) {
			let facet = normalize(n + vec3<f32>(hash2(c + 17.0) - 0.5, hash2(c + 41.0) - 0.5, 0.0) * 0.9);
			let v = normalize(g.eye.xyz - world);
			let hv = normalize(v + l);
			let s = pow(max(dot(facet, hv), 0.0), 90.0) * g.look.z * select(0.5, 1.0, rim > 0.02);
			f = f + vec3<f32>(s);
		}
	}
	let out = mix(vec3<f32>(1.0), f, fade);
	return clamp(out * 0.5, vec3<f32>(0.0), vec3<f32>(1.0));
}

// ---- the puffs ----
struct POut {
	@builtin(position) pos: vec4<f32>,
	@location(0) uv: vec2<f32>,
	@location(1) @interpolate(flat) ca: vec4<f32>,
};

@vertex
fn vs_puff(@builtin(vertex_index) vi: u32, @location(0) a: vec4<f32>, @location(1) b: vec4<f32>) -> POut {
	var corners = array<vec2<f32>, 6>(vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0));
	let c = corners[vi % 6u];
	let p = a.xyz + (g.right.xyz * c.x + g.up.xyz * c.y) * a.w;
	var o: POut;
	o.pos = g.vp * vec4<f32>(p, 1.0);
	o.uv = c;
	// b = the ground's colour and the puff's opacity; a puff close to the eye fades out (never a screen-sized smear).
	let near = smoothstep(0.8, 2.6, distance(g.eye.xyz, a.xyz));
	o.ca = vec4<f32>(b.xyz, b.w * near);
	return o;
}

@fragment
fn fs_puff(i: POut) -> @location(0) vec4<f32> {
	let r2 = dot(i.uv, i.uv);
	if (r2 >= 1.0) {
		discard;
	}
	let a = (1.0 - r2) * (1.0 - r2) * i.ca.w;
	// The ground's own colour, a little lighter on top (sky), darker underneath.
	let col = i.ca.xyz * (0.9 + 0.2 * i.uv.y);
	return vec4<f32>(col * a, a);
}
