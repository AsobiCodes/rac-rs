
// [PC] Surface detail (detailfx.rs; setting detail_option.rs; rac-rs2#10, build 104; from the b86 preview): a fine detail grain
// and a bump relief on world surfaces (terrain, ties, world meshes; mobys at the share u.detail.z). Each lit entry calls `dfx_prep`
// right after its normal (uniform control flow: every derivative is taken before any branch); the shade lines then take `dfx_f`.
// u.detail.x = grain on, u.detail.y = bump on (both 0 when Off or Classic: `dfx_f` stays exactly 1.0, the old picture).
const DFX_DETAIL: f32 = 0.14;   // grain amplitude (+- share of the colour)
const DFX_TILE: f32 = 512.0;    // grain cells per UV unit (a 64 x 64 detail texture tiled 8 x)
const DFX_BUMP: f32 = 6.0;      // bump height in texels per unit of texel luminance
const DFX_BMAX: f32 = 0.45;     // the bump's light ratio stays within 1 +- this
var<private> dfx_f: f32 = 1.0;

fn dfx_hash(p: vec2<f32>) -> f32 {
	let m = p - 4096.0 * floor(p / 4096.0);
	var p3 = fract(vec3<f32>(m.x, m.y, m.x) * 0.1031);
	p3 = p3 + dot(p3, p3.yzx + 33.33);
	return fract((p3.x + p3.y) * p3.z);
}

fn dfx_vnoise(p: vec2<f32>) -> f32 {
	let c = floor(p);
	let f = p - c;
	let w = f * f * (3.0 - 2.0 * f);
	let a = dfx_hash(c);
	let b = dfx_hash(c + vec2<f32>(1.0, 0.0));
	let d = dfx_hash(c + vec2<f32>(0.0, 1.0));
	let e = dfx_hash(c + vec2<f32>(1.0, 1.0));
	return mix(mix(a, b, w.x), mix(d, e, w.x), w.y);
}

// The draw's texture size (bindless.rs rewrites the binding to the array slot).
fn dfx_dims(i: VOut) -> vec2<f32> {
	return vec2<f32>(textureDimensions(tex));
}

// Texel luminance at `uv`, level `lod` (no derivatives: fine inside a branch).
fn dfx_lum(i: VOut, uv: vec2<f32>, lod: f32) -> f32 {
	return dot(textureSampleLevel(tex, samp, uv, lod).rgb, vec3<f32>(0.299, 0.587, 0.114));
}

fn dfx_prep(i: VOut, amt: f32) {
	let p = i.w;
	let dpx = dpdx(p);
	let dpy = dpdy(p);
	let duvx = dpdx(i.uv);
	let duvy = dpdy(i.uv);
	if (u.detail.x <= 0.0 || amt <= 0.0) { return; }
	let dist = distance(p, u.eye.xyz);
	var f = 1.0;
	// Detail grain: two octaves of value noise at the texture's UV, gone before a grain cell is smaller than ~2 pixels.
	let q = i.uv * DFX_TILE;
	let cpp = max(length(duvx), length(duvy)) * DFX_TILE;
	let fd = u.detail.x * amt * (1.0 - smoothstep(0.45, 1.1, cpp)) * (1.0 - smoothstep(10.0, 30.0, dist));
	if (fd > 0.0) {
		let q2 = vec2<f32>(q.x * 0.8 - q.y * 0.6, q.x * 0.6 + q.y * 0.8) * 2.31 + vec2<f32>(17.0, 5.0);
		let g = dfx_vnoise(q) * 0.6 + dfx_vnoise(q2) * 0.4;
		f = 1.0 + DFX_DETAIL * fd * (g - 0.5) * 2.0;
	}
	// Bump: height = texel luminance (DFX_BUMP texels per unit), its slope from 4 taps one step (>= 1 texel, at the mip the
	// footprint picks) either side, so the slope is continuous across texels (no blocky steps of a per-pixel derivative of the
	// filtered texel); the screen-space surface gradient (Mikkelsen) bends the face normal; lit by the sun (u.sun, travel
	// direction) or a fixed overhead light plus a small eye light; only the ratio to the flat face scales the colour. Fades:
	// magnified past 8..16 pixels a texel (the slope's linear ramps would show), minified past 1.5..3 texels a pixel, 15..45 m.
	let tsz = max(dfx_dims(i), vec2<f32>(1.0));
	let tpp = max(length(duvx * tsz), length(duvy * tsz));
	let fb = u.detail.y * amt * smoothstep(0.0625, 0.125, tpp) * (1.0 - smoothstep(1.5, 3.0, tpp)) * (1.0 - smoothstep(15.0, 45.0, dist));
	var ng = cross(dpx, dpy);
	let la = length(ng);
	let uva = abs(duvx.x * duvy.y - duvx.y * duvy.x);
	// [b104 review A-m3] The sine of the angle between the two UV gradients: near 0 the mapping is 1-D (strip-mapped faces), the
	// texel size `twu` below grows without bound and the bump would sit at its clamp; it fades out from 0.1 to 0.02.
	let usn = uva / max(length(duvx) * length(duvy), 1e-30);
	if (fb > 0.0 && la > 1e-14 && uva > 1e-24 && usn > 0.02) {
		let lod = max(log2(max(tpp, 1e-6)), 0.0);
		let s = max(exp2(lod) * 0.5, 1.0);
		let st = vec2<f32>(s) / tsz;
		let hu = (dfx_lum(i, i.uv + vec2<f32>(st.x, 0.0), lod) - dfx_lum(i, i.uv - vec2<f32>(st.x, 0.0), lod)) / (2.0 * s);
		let hv = (dfx_lum(i, i.uv + vec2<f32>(0.0, st.y), lod) - dfx_lum(i, i.uv - vec2<f32>(0.0, st.y), lod)) / (2.0 * s);
		let dlx = hu * duvx.x * tsz.x + hv * duvx.y * tsz.y;
		let dly = hu * duvy.x * tsz.x + hv * duvy.y * tsz.y;
		ng = ng / la;
		let v = normalize(u.eye.xyz - p);
		if (dot(ng, v) < 0.0) { ng = -ng; }
		let twu = sqrt(la / uva) / sqrt(max(tsz.x * tsz.y, 1.0));
		let k = DFX_BUMP * twu;
		let r1 = cross(dpy, ng);
		let r2 = cross(ng, dpx);
		let det = dot(dpx, r1);
		let sg = sign(det) * (k * dlx * r1 + k * dly * r2);
		let nb = normalize(abs(det) * ng - sg);
		var l = normalize(vec3<f32>(0.35, 0.25, 0.9));
		if (u.sun.w > 0.0) { l = -normalize(u.sun.xyz); }
		let flat_l = 0.5 + 0.75 * max(dot(ng, l), 0.0) + 0.35 * max(dot(ng, v), 0.0);
		let bump_l = 0.5 + 0.75 * max(dot(nb, l), 0.0) + 0.35 * max(dot(nb, v), 0.0);
		let r = clamp(bump_l / flat_l, 1.0 - DFX_BMAX, 1.0 + DFX_BMAX);
		f = f * mix(1.0, r, fb * smoothstep(0.02, 0.1, usn));
	}
	dfx_f = f;
}
