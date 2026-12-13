//! Tests of worldz.rs (build 118 C1): the pre-pass module validates on every plain level text and keeps it as its prefix, the
//! pipeline states the exactness argument rests on, the gate (build 120 W: unset on a pack whose default is on = AUTO).

#[test]
fn the_prepass_module_validates_and_keeps_the_level_text() {
	use naga::valid::Capabilities as C;
	for early in [false, true] {
		for dx in [false, true] {
			let level = crate::viewer::texfilter::frag_w_for(crate::viewer::metalfx::with_override(crate::viewer::volfog::soft::level_source(crate::viewer::SHADER, early)), dx);
			let t = super::text(&level);
			assert!(t.starts_with(&level) && &t[level.len()..] == super::WGSL, "early={early} dx12={dx}");
			assert!(!level.contains("fs_worldz") && !level.contains("fs_tfragz_"), "the main level text carries nothing of the pre-pass");
			let m = naga::front::wgsl::parse_str(&t).unwrap_or_else(|e| panic!("early={early} dx12={dx}: {}", e.emit_to_string(&t)));
			let caps = C::all().difference(C::SUBGROUP).difference(C::SUBGROUP_BARRIER).difference(C::SUBGROUP_VERTEX_STAGE);
			naga::valid::Validator::new(naga::valid::ValidationFlags::all(), caps).validate(&m).unwrap_or_else(|e| panic!("early={early} dx12={dx}: {e:?}"));
			for e in ["vs", "vs_tfrag", "fs_worldz", "fs_tfragz_mark", "fs_tfragz_z"] {
				assert!(m.entry_points.iter().any(|p| p.name == e), "{e}");
			}
		}
	}
}

#[test]
fn pipeline_states_hold_the_exactness_argument() {
	use wgpu::{CompareFunction as C, StencilOperation as S};
	let [w, m, z] = super::states(16);
	// World Z: `fs`'s vertex entry, Z written biased farther, stencil untouched.
	assert_eq!((w.vs, w.fs, w.depth_write, w.bias, w.stencil_write_mask, w.stencil_compare), ("vs", "fs_worldz", true, 16, 0, C::Always));
	// tfrag mark: `fs_tfrag`'s vertex entry, no Z, every passing sample stencilled.
	assert_eq!((m.vs, m.fs, m.depth_write, m.bias, m.stencil_compare, m.stencil_pass, m.stencil_write_mask), ("vs_tfrag", "fs_tfragz_mark", false, 0, C::Always, S::Replace, 0xff));
	// tfrag Z: only on the unmarked samples, biased, stencil untouched.
	assert_eq!((z.vs, z.fs, z.depth_write, z.bias, z.stencil_compare, z.stencil_pass, z.stencil_write_mask), ("vs_tfrag", "fs_tfragz_z", true, 16, C::Equal, S::Keep, 0));
}

#[test]
fn the_gate_reads_zero_one_and_ties() {
	use super::{parse, AUTO, FULL, OFF, TIES};
	assert_eq!(parse(Some("0"), true), OFF);
	assert_eq!(parse(Some("1"), false), FULL);
	assert_eq!(parse(Some("ties"), false), TIES);
	assert_eq!(parse(Some("ties"), true), TIES);
	assert_eq!(parse(None, true), AUTO, "unset on a pack whose default is on = AUTO (build 120 W)");
	assert_eq!(parse(None, false), OFF);
	assert_eq!(parse(Some("x"), true), AUTO);
	assert_eq!(parse(Some("x"), false), OFF);
	assert_eq!(parse(Some("Ties"), false), OFF, "case-sensitive like the other values");
}
