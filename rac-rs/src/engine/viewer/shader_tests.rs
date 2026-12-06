//! Tests of the moby alpha encoding shared by the CPU and the shader (moved out of viewer.rs to keep it under its size limit).

#[test]
fn moby_alpha_encodes_vertices_and_depth_split() {
	for (alpha, texel, expected, write_z) in [(64u8, 128u8, 64u8, false), (100, 128, 100, true), (127, 64, 63, false), (0, 128, 0, false)] {
		let (encoded, transparent) = super::moby_alpha_encoding(3.0, alpha);
		let decoded = 128.0 - ((encoded - (encoded + 0.5).floor()) * 512.0).round();
		assert_eq!(decoded, alpha as f32);
		let a = ((texel as f32 * decoded / 128.0).floor()) as u8;
		assert_eq!(a, expected);
		assert_eq!(a >= 96, write_z);
		assert!(transparent);
	}
	let (encoded, props_alpha) = super::moby_alpha_encoding(3.0, 64);
	let mut vertex = <super::Vertex as bytemuck::Zeroable>::zeroed();
	vertex.colour[3] = encoded;
	assert_eq!(vertex.colour[3] - 3.0, 0.125);
	assert!(props_alpha);
	assert_eq!(super::moby_alpha_encoding(3.0, 128), (3.0, false));
}

/// REN-5c / REN-5d arithmetic as the vertex shader writes it (f32 mirror of `vs` / `slot_blend`; the WGSL itself is
/// checked by `shader_validates`).
fn lit_byte(amb: f32, col: f32, q: f32, wrap: f32) -> f32 {
	(amb + (128.0 * (col * q.max(q * -wrap.abs())).max(0.0)).floor() / 128.0).min(255.0 / 128.0)
}

#[test]
fn vertex_lighting_grid_and_wrap() {
	let r = lit_byte(55.0 / 128.0, 0.835, 0.5, 0.0);
	assert_eq!(r, 108.0 / 128.0);
	assert_eq!(lit_byte(0.5, 1.6, 1.0, 0.0), 255.0 / 128.0);
	assert_eq!(lit_byte(0.5, 1.0, -0.5, 0.3), 83.0 / 128.0);
	assert_eq!(lit_byte(0.5, 1.0, -0.5, -0.3), 83.0 / 128.0);
}

#[test]
fn light_pair_blends_before_shading() {
	let norm = |d: [f32; 3]| {
		let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
		d.map(|x| x / l)
	};
	let (da, db) = ([-0.397f32, 0.852, -0.342], [0.884f32, 0.359, -0.3]);
	let t = 0.5f32;
	let d = norm(std::array::from_fn(|k| da[k] * (1.0 - t) + db[k] * t));
	assert!((d[1] - 0.83253264).abs() < 1e-6);
	let (ca, cb) = ([0.835f32, 0.8, 0.627], [0.627f32, 0.573, 0.49]);
	let r: [f32; 3] = std::array::from_fn(|k| (ca[k] * (1.0 - t) + cb[k] * t) * d[1]);
	for (x, e) in r.iter().zip([0.6085813, 0.5715337, 0.4649695]) {
		assert!((x - e).abs() < 1e-5, "{x} {e}");
	}
}

// MOBY-GS tests 1 and 2.
#[test]
fn moby_gs_test_register_and_texel_split() {
	let v = 0x5360bu64;
	assert_eq!((v & 1, (v >> 1) & 7, (v >> 4) & 0xff, (v >> 12) & 3, (v >> 16) & 1, (v >> 17) & 3), (1, 5, 0x60, 3, 1, 2));
	assert_eq!((0x103e4000u32 >> 15) & 0x7ff, 0x7c);
	// (opaque pass keeps it, blended pass draws it with Z write, blended pass without Z)
	let classify = |texel: f32, alpha: f32| {
		let a = (texel * alpha / 128.0).floor();
		(texel >= 128.0 && alpha == 128.0, a >= 96.0, a < 96.0 && !(texel >= 128.0 && alpha == 128.0))
	};
	assert_eq!(classify(64.0, 128.0), (false, false, true));
	assert_eq!(classify(112.0, 128.0), (false, true, false));
	assert_eq!(classify(128.0, 128.0), (true, true, false));
	assert_eq!(classify(128.0, 64.0), (false, false, true));
}

/// The main WGSL shader parses and validates (pipeline creation would fail at startup otherwise).
#[test]
fn shader_validates() {
	let m = naga::front::wgsl::parse_str(&super::volfog::soft::level_source(super::SHADER, false)).expect("wgsl parse");
	naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).expect("wgsl validate");
}

/// [b104 BM-E] Surface detail (detailfx.wgsl): every lit world entry and `moby_shade` call `dfx_prep` right after the normal
/// (derivatives first), the six shade lines take `dfx_f`, the Off path leaves `dfx_f` at its 1.0 (no derivative after the early
/// return, one store at the end), and the plain + bindless level modules validate with the block (both fog variants).
#[test]
fn surface_detail_block_is_called_first_and_off_is_constant() {
	let s = super::SHADER;
	let g = "\tlet gn = cross(dpdx(i.w), dpdy(i.w));";
	for (e, amt) in [("fs", "select(1.0, u.detail.z, i.c.a >= 0.0)"), ("fs_tfrag", "1.0"), ("fs_tfrag_lt96", "1.0"), ("fs_tie", "1.0"), ("fs_tie_lt64", "1.0")] {
		let h = format!("@fragment fn {e}(i: VOut) -> @location(0) vec4<f32> {{\n{g} dfx_prep(i, {amt});");
		assert!(s.contains(&h), "{e}: dfx_prep after the normal");
	}
	assert!(s.contains(&format!("fn moby_shade(i: VOut, c: vec4<f32>, lit_by_fire: bool) -> vec3<f32> {{\n{g} dfx_prep(i, select(0.0, u.detail.z, lit_by_fire));")), "moby_shade: none for the additive / fire passes");
	assert_eq!(s.matches(" * dfx_f").count(), 6, "fs world + moby, tfrag_rgb, tie_rgb, moby_shade lit + tail");
	assert_eq!(s.matches("dfx_prep(i, ").count(), 6);
	assert!(s.contains("var<private> dfx_f: f32 = 1.0;") && s.matches("dfx_f = ").count() == 1, "one store, at the end of dfx_prep");
	let p = &s[s.find("fn dfx_prep(").unwrap()..];
	let p = &p[..p.find("\n}\n").unwrap()];
	let ret = p.find("if (u.detail.x <= 0.0 || amt <= 0.0) { return; }").expect("the Off return");
	let tail = &p[ret..];
	assert!(!tail.contains("dpdx") && !tail.contains("dpdy") && !tail.contains("fwidth"), "no derivative after a branch");
	assert!(p[..ret].matches("dpdx(").count() == 2 && p[..ret].matches("dpdy(").count() == 2);
	assert!(tail.trim_end().ends_with("dfx_f = f;"));
	for early in [false, true] {
		let level = super::metalfx::with_override(super::volfog::soft::level_source(super::SHADER, early));
		let bl = super::bindless::shader_source(&level);
		assert!(bl.contains("textureDimensions(texs[i.ti & 0x0fffu])") && !bl.contains("textureDimensions(tex)"), "bindless: the slot's size");
		for src in [level, bl] {
			let m = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("wgsl parse: {}", e.emit_to_string(&src)));
			naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).unwrap_or_else(|e| panic!("wgsl validate: {e:?}"));
		}
	}
}
