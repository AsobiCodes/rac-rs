// [PC] b89 Snow & sand blast particles (groundfx/burst.rs, burst_gpu.rs): one instanced quad per particle, premultiplied blend, depth
// test against the level (the snow layer included) without writing. Kinds: 0 a clump / clod (lumpy lit chunk, spins), 1 a cloud of
// powder / dust (soft billows of value noise, lit top, darker underside), 2 a fleck / grain (a speck stretched along its screen motion
// = motion blur; snow flecks glint), 3 a hero's puff (soft disc). No hard edges: every shape ends in a smooth falloff, the part of a
// quad near or under the ground fades (`gz` = the visible ground top under the particle: a depth fade against the ground without a
// depth copy), and particles close to the eye fade out.

struct BU {
	vp: mat4x4<f32>,
	// xyz the eye, w the particles' clock (s; stands while paused)
	eye: vec4<f32>,
	// xyz the camera right, w the motion-blur time (s)
	right: vec4<f32>,
	// xyz the camera up, w unused
	up: vec4<f32>,
	// xyz the unit direction towards the light, w the shading strength (0 = flat)
	light: vec4<f32>,
	// x the brightness, y the snow glint strength, z the clump spin (rad/s), w the cloud spin (rad/s)
	look: vec4<f32>,
};

@group(0) @binding(0) var<uniform> g: BU;

struct VOut {
	@builtin(position) pos: vec4<f32>,
	@location(0) uv: vec2<f32>,
	@location(1) world: vec3<f32>,
	// rgb the colour, a the opacity
	@location(2) @interpolate(flat) ca: vec4<f32>,
	// x the kind, y the seed, z the ground top, w the size
	@location(3) @interpolate(flat) info: vec4<f32>,
	// xyz the quad's world x axis, w 1 = sand
	@location(4) @interpolate(flat) ax: vec4<f32>,
	// xyz the quad's world y axis, w unused
	@location(5) @interpolate(flat) ay: vec4<f32>,
};

fn hash1(x: f32) -> f32 {
	return fract(sin(x * 91.3458) * 47453.5453);
}

fn hash2(p: vec2<f32>) -> f32 {
	return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.547);
}

fn vnoise(p: vec2<f32>) -> f32 {
	let i = floor(p);
	let f = fract(p);
	let u = f * f * (3.0 - 2.0 * f);
	let a = hash2(i);
	let b = hash2(i + vec2<f32>(1.0, 0.0));
	let c = hash2(i + vec2<f32>(0.0, 1.0));
	let d = hash2(i + vec2<f32>(1.0, 1.0));
	return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

@vertex
fn vs_burst(@builtin(vertex_index) vi: u32, @location(0) a: vec4<f32>, @location(1) b: vec4<f32>, @location(2) c: vec4<f32>, @location(3) d: vec4<f32>) -> VOut {
	var corners = array<vec2<f32>, 6>(vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0));
	let cc = corners[vi % 6u];
	let kind = d.x;
	let s = a.w;
	let to = a.xyz - g.eye.xyz;
	let dist = max(length(to), 1e-3);
	let fwd = to / dist;
	var ax = g.right.xyz;
	var ay = g.up.xyz;
	var hx = s;
	var centre = a.xyz;
	var thin = 1.0;
	if (kind > 1.5 && kind < 2.5) {
		// A speck: stretched along its motion across the screen over the blur time, trailing behind.
		let v = c.xyz - fwd * dot(c.xyz, fwd);
		let vl = length(v);
		let len = vl * g.right.w;
		if (len > 0.5 * s) {
			ax = v / vl;
			ay = normalize(cross(fwd, ax));
			hx = s + 0.5 * len;
			centre = a.xyz - ax * (0.5 * len);
			thin = s / hx;
		}
	} else {
		// Clumps tumble; clouds turn slowly; each starts at its own angle.
		let spin = select(g.look.w, g.look.z, kind < 0.5) * (d.y - 0.5) * 2.0;
		let ang = d.y * 6.2832 + g.eye.w * spin;
		let cs = cos(ang);
		let sn = sin(ang);
		let rx = ax * cs + ay * sn;
		let ry = ay * cs - ax * sn;
		ax = rx;
		ay = ry;
	}
	let p = centre + ax * (cc.x * hx) + ay * (cc.y * s);
	var o: VOut;
	o.pos = g.vp * vec4<f32>(p, 1.0);
	o.uv = cc;
	o.world = p;
	let soft_kind = kind > 0.5 && kind < 1.5 || kind > 2.5;
	let near = select(smoothstep(0.12, 0.45, dist), smoothstep(0.5, 2.4, dist), soft_kind);
	o.ca = vec4<f32>(b.xyz * g.look.x, b.w * near * mix(1.0, thin, 0.6));
	o.info = vec4<f32>(kind, d.y, c.w, s);
	o.ax = vec4<f32>(ax, d.z);
	o.ay = vec4<f32>(ay, 0.0);
	return o;
}

@fragment
fn fs_burst(i: VOut) -> @location(0) vec4<f32> {
	let kind = i.info.x;
	let seed = i.info.y;
	let s = i.info.w;
	let r = length(i.uv);
	let v = normalize(g.eye.xyz - i.world);
	let l = g.light.xyz;
	var a = 0.0;
	var col = i.ca.rgb;
	var soft = max(s, 0.03);
	if (kind < 0.5) {
		// A clump: a lumpy outline, shaded as a rough ball by the scene light with a little wrap (snow lets light through).
		let ang = atan2(i.uv.y, i.uv.x + 1e-6);
		let lump = 0.9 - 0.10 * sin(3.0 * ang + seed * 20.0) - 0.07 * sin(5.0 * ang + seed * 37.0) - 0.04 * sin(9.0 * ang + seed * 11.0);
		let q = r / lump;
		a = 1.0 - smoothstep(0.7, 1.0, q);
		let qq = i.uv / lump;
		let nz = sqrt(max(1.0 - dot(qq, qq), 0.0));
		let n = normalize(i.ax.xyz * qq.x + i.ay.xyz * qq.y + v * (nz + 0.05));
		let wrap = clamp((dot(n, l) + 0.35) / 1.35, 0.0, 1.0);
		let grain = 0.88 + 0.24 * vnoise(i.uv * 5.0 + seed * 31.0);
		col = col * mix(1.0, 0.42 + 0.78 * wrap, g.light.w) * grain;
	} else if (kind < 1.5) {
		// A cloud: billows that roll slowly, a ragged soft edge, lit on the side toward the light and underneath darker.
		let p = i.uv * 1.6 + vec2<f32>(seed * 13.1, seed * 7.7) + g.eye.w * vec2<f32>(0.05, 0.03);
		let n1 = vnoise(p);
		let n2 = vnoise(p * 2.3 + 5.2);
		let edge = 1.0 - smoothstep(0.3, 1.0, r + (n1 - 0.5) * 0.4);
		a = edge * (0.5 + 0.35 * n1 + 0.15 * n2);
		let nrm = normalize(i.ax.xyz * (i.uv.x * 0.8) + i.ay.xyz * (i.uv.y * 0.8) + v * sqrt(max(1.0 - 0.64 * r * r, 0.05)));
		let lit = 0.62 + 0.48 * clamp(dot(nrm, l) * 0.5 + 0.5, 0.0, 1.0);
		col = col * mix(1.0, lit, g.light.w) * mix(0.86, 1.06, n2);
		soft = 0.6 * s;
	} else if (kind < 2.5) {
		// A speck (the quad is stretched along the motion: an ellipse = its motion-blurred streak).
		a = 1.0 - smoothstep(0.35, 1.0, r);
		col = col * (0.85 + 0.3 * hash1(seed * 17.0));
		if (i.ax.w < 0.5 && g.look.y > 0.0) {
			let tw = hash1(seed * 53.0 + floor(g.eye.w * 12.0));
			col = col + vec3<f32>(pow(tw, 14.0) * g.look.y);
		}
	} else {
		// A hero's puff: the step's soft disc, a little lighter on top.
		let r2 = r * r;
		a = (1.0 - r2) * (1.0 - r2) * select(0.0, 1.0, r2 < 1.0);
		col = col * (0.9 + 0.2 * i.uv.y);
		soft = 0.6 * s;
	}
	// The part of the quad at or below the visible ground fades (no hard cut where it meets the snow or the sand).
	a = a * smoothstep(0.0, soft, i.world.z - i.info.z) * i.ca.a;
	if (a <= 0.003) {
		discard;
	}
	return vec4<f32>(col * a, a);
}
