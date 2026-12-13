// [PC] b126 Q8d (pre_depth.rs): the level depth before the snow layer, copied by a full-screen triangle writing frag_depth.
// The fragment shader (single-sampled or per sample) is appended by pre_depth.rs `source`.

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
	let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
	return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

