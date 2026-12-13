// [PC] Upscaler inputs (upscale.rs, lane ndlss): per-pixel motion vectors and a single-sample depth from the level's 4x MSAA
// depth (sample 0), and a debug picture of the vectors. Motion = previous UV - current UV of the same world point (UV of the
// render picture, y down), the current one WITHOUT this frame's jitter.

struct U {
	inv_cur: mat4x4<f32>,
	cur: mat4x4<f32>,
	prev: mat4x4<f32>,
	sky_inv_cur: mat4x4<f32>,
	sky_cur: mat4x4<f32>,
	sky_prev: mat4x4<f32>,
	size: vec4<f32>,
	misc: vec4<f32>,
	// [b134 MV] the Enhanced lava boxes (lava_mv.rs `rows`): per box (min x, min y, max x, max y), (top, -, -, -); lava_n.x = count
	lava: array<vec4<f32>, 12>,
	lava_n: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var depth_ms: texture_depth_multisampled_2d;
@group(1) @binding(0) var motion: texture_2d<f32>;

@vertex fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
	let x = f32((i << 1u) & 2u);
	let y = f32(i & 2u);
	return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

fn uv_of(c: vec4<f32>) -> vec2<f32> {
	let n = c.xy / c.w;
	return vec2<f32>(0.5 + 0.5 * n.x, 0.5 - 0.5 * n.y);
}

// The motion of the world point under pixel centre `uv` at depth `d` (`sky`: nothing drawn there, the sky's eye-at-origin matrices).
fn motion_of(uv: vec2<f32>, d: f32, sky: bool) -> vec2<f32> {
	var inv = u.inv_cur;
	var cur = u.cur;
	var prev = u.prev;
	if (sky) {
		inv = u.sky_inv_cur;
		cur = u.sky_cur;
		prev = u.sky_prev;
	}
	let h = inv * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
	let p = vec4<f32>(h.xyz / h.w, 1.0);
	let c = cur * p;
	let q = prev * p;
	// Behind last frame's eye (or degenerate): no usable history position, no motion.
	if (q.w <= 1e-6 || c.w <= 1e-6) {
		return vec2<f32>(0.0, 0.0);
	}
	return uv_of(q) - uv_of(c);
}

// [b134 MV] The depth of the surface this pixel shows (lava_mv.rs `lava_depth` is its CPU twin): where the view ray meets a lava
// box's top inside the box in front of the scene depth `d` (the bed under lava that wrote no depth), the plane's; else `d`.
fn lava_depth(uv: vec2<f32>, d: f32) -> f32 {
	let n = u32(u.lava_n.x);
	if (n == 0u) {
		return d;
	}
	let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
	let a = u.inv_cur * vec4<f32>(ndc, 0.0, 1.0);
	let b = u.inv_cur * vec4<f32>(ndc, 1.0, 1.0);
	let p0 = a.xyz / a.w;
	let p1 = b.xyz / b.w;
	let dz = p1.z - p0.z;
	var best = d;
	for (var i = 0u; i < min(n, 6u); i++) {
		let lo = u.lava[2u * i];
		let top = u.lava[2u * i + 1u].x;
		if (p0.z <= top || dz >= -1e-6) {
			continue;
		}
		let t = (top - p0.z) / dz;
		if (t < 0.0 || t > 1.0) {
			continue;
		}
		let p = vec3<f32>(p0.xy + t * (p1.xy - p0.xy), top);
		if (p.x < lo.x || p.x > lo.z || p.y < lo.y || p.y > lo.w) {
			continue;
		}
		let c = u.cur * vec4<f32>(p, 1.0);
		if (c.w <= 1e-6) {
			continue;
		}
		best = min(best, c.z / c.w);
	}
	return best;
}

struct Out {
	@location(0) mv: vec2<f32>,
	@location(1) depth: f32,
};

@fragment fn fs_motion(@builtin(position) pos: vec4<f32>) -> Out {
	let uv = pos.xy * u.size.zw;
	let d = lava_depth(uv, textureLoad(depth_ms, vec2<i32>(pos.xy), 0));
	var o: Out;
	o.mv = motion_of(uv, d, d >= 1.0);
	o.depth = d;
	return o;
}

// Debug picture (RAC_UPSCALE_PREP=show): grey = still, red / green = motion along x / y (0.5 + px / 32), saturated at 16 render pixels.
@fragment fn fs_show(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
	let mv = textureLoad(motion, vec2<i32>(pos.xy), 0).xy;
	let c = clamp(vec2<f32>(0.5) + mv * u.misc.x * vec2<f32>(1.0, u.size.y * u.size.z), vec2<f32>(0.0), vec2<f32>(1.0));
	return vec4<f32>(c.x, c.y, 0.5 - 0.5 * u.misc.y, 1.0);
}
