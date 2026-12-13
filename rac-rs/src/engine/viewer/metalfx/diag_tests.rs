//! b119 M: the find-out text validates on the real level shader (plain, early, bindless) and the report reads a synthetic buffer.

fn validate(s: &str) {
	let m = naga::front::wgsl::parse_str(s).unwrap_or_else(|e| panic!("{}", e.emit_to_string(s)));
	naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).expect("diag wgsl validate");
}

#[test]
fn injected_level_shader_validates() {
	for early in [false, true] {
		let src = crate::viewer::volfog::soft::level_source(crate::viewer::SHADER, early);
		let s = super::inject_text(&src).expect("anchors");
		assert_eq!(s.matches("mdiag_surf(i, ").count(), 5);
		assert!(!s.contains("soft_mark(i, r.a);"));
		validate(&s);
		validate(&crate::viewer::bindless::shader_source(&s));
	}
}

#[test]
fn off_changes_nothing() {
	if !super::on() {
		assert_eq!(super::inject("abc".to_string()), "abc");
		assert_eq!(super::extra_bytes((640, 480)), 0);
		assert!(super::usage().is_empty());
	}
	assert_eq!(super::inject_text("no fog buffer"), None);
}

#[test]
fn report_reads_counters() {
	let (w, h) = (4u32, 2u32);
	let mut v = vec![0u32; 4 + 8 + super::TAIL as usize];
	v[0] = w;
	v[1] = h;
	v[4] = (100 << 8) | 1 | 2 | 4 | (2 << 3);
	v[5] = (90 << 8) | 1 | 4;
	let c = 4 + 8;
	v[c + 2] = 6;
	v[c + 3] = 2;
	v[c + 4] = 1;
	v[c + 8] = 10;
	v[c + 9] = 3;
	let s = super::report(30, (w, h), &v);
	assert!(s.contains("metal 1 metal_opaque 1"), "{s}");
	assert!(s.contains("noZ 6.00 early 2.00 prepass 1.00"), "{s}");
	assert!(s.contains("(30.0 %)"), "{s}");
	assert!(s.contains("tfrag: frags 0 metal 0 early 0 prepass 0 vis 1"), "{s}");
	assert!(super::report(1, (w, h), &v[..10]).contains("short read"));
}
