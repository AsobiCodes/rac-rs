// [PC] b134 MV: FSR 3 reactive marks of a post-chain effect (fx_marks.rs). Per scene pixel: the scene before the effect (`before`,
// a copy) against the scene after it, both tonemapped c / (1 + max(c)) as ffx_reactive.wgsl, the largest channel difference; from
// LOW the mark ramps to the kind's strength at CUT (ffx_reactive.wgsl's own cut-off), written with a Max blend into the marks.

@group(0) @binding(0) var before: texture_2d<f32>;
@group(0) @binding(1) var scene: texture_2d<f32>;

const LOW: f32 = 0.02;
const CUT: f32 = 0.2;
// The effect's surface (the lava crust, its light and rocks: animated shading with no motion of its own): less history, not none.
const SURFACE: f32 = 0.5;
// Particles (embers, smoke wisps: they move with no motion vectors): FFX's value for alpha-blended particles.
const PARTS: f32 = 0.9;

@vertex fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
	let x = f32((i << 1u) & 2u);
	let y = f32(i & 2u);
	return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

fn tonemap(c: vec3<f32>) -> vec3<f32> {
	return c / (1.0 + max(max(c.r, c.g), c.b));
}

fn changed(pos: vec4<f32>) -> f32 {
	let p = vec2<i32>(pos.xy);
	let d = abs(tonemap(textureLoad(before, p, 0).rgb) - tonemap(textureLoad(scene, p, 0).rgb));
	return smoothstep(LOW, CUT, max(max(d.r, d.g), d.b));
}

@fragment fn fs_surface(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
	return vec4<f32>(SURFACE * changed(pos), 0.0, 0.0, 1.0);
}

@fragment fn fs_parts(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
	return vec4<f32>(PARTS * changed(pos), 0.0, 0.0, 1.0);
}
