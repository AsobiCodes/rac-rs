//! [PC] build 118 C7: the packed-geometry gather is `fs_gi` with only its fetches moved.

use super::*;

fn validate(src: &str) {
	let m = naga::front::wgsl::parse_str(src).expect("wgsl parse");
	naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).expect("wgsl validate");
}

/// The post shader with both new passes parses and validates.
#[test]
fn the_c7_shader_validates() {
	validate(&shader_text().expect("gather text recognised"));
}

/// `fs_gi_p` is `fs_gi` line for line: undo the fetch changes and the two bodies are the same text.
#[test]
fn the_gather_is_fs_gi_but_its_fetches() {
	let text = gather_text(POST_SHADER).expect("gather text");
	let mine = body(&text, "@fragment fn fs_gi_p(v: VO)").expect("fs_gi_p");
	let back = mine
		.replace("fs_gi_p(", "fs_gi(")
		.replace("if (nr.x < 0.0)", "if (nr.a < 0.5)")
		.replace("nr.yzw", "nr.xyz")
		.replace("gi_pos(q * s, nr.x)", "view_pos(q * s)")
		.replace("if (ns.x < 0.0)", "if (ns.a < 0.5)")
		.replace("gi_pos(qs * s, ns.x)", "view_pos(qs * s)")
		.replace("ns.yzw", "ns.xyz");
	assert_eq!(back, body(POST_SHADER, "@fragment fn fs_gi(v: VO)").unwrap());
	// gi_pos is view_pos without its depth load.
	let gp = body(&text, "fn gi_pos(c: vec2<i32>, z: f32)").expect("gi_pos");
	let vp = body(POST_SHADER, "fn view_pos(c: vec2<i32>)").unwrap();
	assert_eq!(gp.lines().count() + 1, vp.lines().count());
	assert!(vp.lines().filter(|l| !l.contains("textureLoad(lin, q, 0)")).skip(1).eq(gp.lines().skip(1)));
}

/// The geometry pass reads the normal at the cell and the depth at the clamped texel `view_pos(q * s)` reads, and marks an empty
/// cell with a depth below 0 (a real linear depth never is).
#[test]
fn the_geometry_pass_stores_what_fs_gi_loads() {
	assert!(GEO_WGSL.contains("let nr = textureLoad(ao_in, q, 0);"));
	assert!(GEO_WGSL.contains("if (nr.a < 0.5) { return vec4<f32>(-1.0, 0.0, 0.0, 0.0); }"));
	assert!(GEO_WGSL.contains("let h = clamp(q * s, vec2<i32>(0), hs - vec2<i32>(1));"));
	assert!(GEO_WGSL.contains("return vec4<f32>(textureLoad(lin, h, 0).r, nr.xyz);"));
	let vp = body(POST_SHADER, "fn view_pos(c: vec2<i32>)").unwrap();
	assert!(vp.contains("let q = clamp(c, vec2<i32>(0), hs - vec2<i32>(1));") && vp.contains("let z = textureLoad(lin, q, 0).r;"));
	assert_eq!(GEO_FORMAT, wgpu::TextureFormat::Rgba32Float, "every f32 bit kept");
}

/// A changed `fs_gi` that the replacements do not fit is refused (the caller then keeps `fs_gi`), never half-converted.
#[test]
fn an_unknown_gather_text_is_refused() {
	assert!(gather_text(&POST_SHADER.replace("if (ns.a < 0.5) { continue; }", "if (ns.a < 0.25) { continue; }")).is_none());
	assert!(gather_text(&POST_SHADER.replace("@fragment fn fs_gi(v: VO)", "@fragment fn fs_gi2(v: VO)")).is_none());
	assert!(gather_text("").is_none());
}

/// [b120 F] `components_covered`: only `.x` / `.yzw` reads of nr / ns and the two known `ao_in` uses pass.
#[test]
fn components_covered_accepts_only_the_packed_reads() {
	let ok = "let a = nr.x; let b = ns.yzw; let d = textureDimensions(ao_in); let c = textureLoad(ao_in, q, 0); let e = textureLoad(ao_in, qs, 0);";
	assert!(components_covered(ok));
	assert!(components_covered("let a = xnr.a; let b = nr.x + ns.x;"), "a longer identifier is not nr");
	assert!(!components_covered("let a = nr.xyz;"));
	assert!(!components_covered("let a = ns.a;"));
	assert!(!components_covered("let c = textureLoad(ao_in, q + vec2<i32>(1), 0);"));
	assert!(!components_covered("let c = textureSample(ao_in, smp, uv);"));
}
