//! [b156] Which displaced picture reads of the water shader may use the picture (`pic_ok`: the refraction in `wet`, lava, mud,
//! sludge, liquid_hq), and the MSAA edge flag `fs_pos` (shader.rs) writes for it. WGSL appended to the water shader (`setup::new`).

pub(super) const PIC_OK_WGSL: &str = r#"
// Set in the position target's alpha (a = 1 + flow slot + flags) where something nearer covers only some of the pixel's MSAA
// samples (a character's anti-aliased rim over the water): sample 0 still decides that the pixel is water (its shading as before),
// but its resolved colour mixes in what stands in front. `slope` = half the water's view-depth change per pixel (`fs_pos`): a
// sample off the pixel centre lies up to that much nearer on a surface seen at a grazing angle, with nothing in front (review M2:
// without it the far mud, lava and sludge surfaces that write depth were flagged everywhere). One sample: no edge texels.
const EDGE_BIT: u32 = 1024u;
fn edge_flag(q: vec2<i32>, zw: f32, slope: f32) -> f32 {
	for (var s = 1u; s < textureNumSamples(depth_ms); s++) {
		if (zw > linear_depth(textureLoad(depth_ms, q, s)) * 1.004 + 0.03 + slope) { return f32(EDGE_BIT); }
	}
	return 0.0;
}

// May the picture at uv be read (bilinear) as the water's own picture? All four texels the read blends are water and none is an
// MSAA edge texel. One texel of what stands in front in the blend (a hand, a wrench, a rock or a wall at the waterline) drew a
// displaced copy of its outline as a dotted dark line on Hoven's frozen floor (v0.7 video, R1-V07-OUTLINE; checked one texel).
fn pic_ok(uv: vec2<f32>) -> bool {
	let q0 = vec2<i32>(floor(uv * w.size.xy - 0.5));
	for (var k = 0; k < 4; k++) {
		let a = wpos_at(q0 + vec2<i32>(k & 1, k >> 1)).a;
		if (a < 0.5 || (u32(a - 0.5) & EDGE_BIT) != 0u) { return false; }
	}
	return true;
}
"#;
