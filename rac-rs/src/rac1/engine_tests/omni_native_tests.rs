//! Tests of engine/omni/native_tests.rs (engine split stage E2, 2026-10-26): they run with R&C1's part of the mod host (rac1/omni_bind.rs: binding, spec
//! files, RAM words), so they live in the R&C1 pack; moved from the engine file with paths adjusted, each test hands that part over first.
//!
//! Unit tests of the native-mod host (ABI 1.1): the pure helpers, the disc rule, the function table. Neither the DLL nor a machine is needed.
#![allow(unused_imports)]

use crate::omni::binding::Binding;
use crate::omni::cabi::{Host, Value, HOST_SIZE_V1, HOST_SIZE_V1_1, HOST_SIZE_V1_2, HOST_SIZE_V1_3};
use crate::omni::funcs::{candidates, find_in, find_spec, parse_funcs, CODE_LO};
use crate::omni::json::parse;
use crate::omni::layout::{disc_string, pal_as_ntsc};
use crate::omni::load::{find_mods, is_native_manifest};
use crate::omni::native_host::{loaded_level_of, place_args, relocate_from, relocate_in, stack_alloc, Placement};
use ee_oracle::hs_reloc::Reloc;

const BINDING: &str = crate::omni_bind::BINDING;

#[test]
fn the_abi_1_1_host_has_the_seven_native_entries_after_capture_mouse() {
	crate::omni_bind::for_tests();
	assert_eq!(std::mem::size_of::<Host>(), crate::omni::cabi::HOST_SIZE_V1_8);
	assert_eq!(std::mem::offset_of!(Host, moby_spawn_like), crate::omni::cabi::HOST_SIZE_V1_7);
	assert_eq!(HOST_SIZE_V1_1, 256);
	assert_eq!(HOST_SIZE_V1_2, 296);
	assert_eq!(HOST_SIZE_V1_3, 312);
	assert_eq!(std::mem::offset_of!(Host, draw_submit), HOST_SIZE_V1_1);
	assert_eq!(std::mem::offset_of!(Host, ram_ptr), HOST_SIZE_V1);
	assert_eq!(std::mem::offset_of!(Host, stack_pop), HOST_SIZE_V1_1 - 8);
}

#[test]
fn stack_room_is_16_aligned_below_sp_and_refused_when_there_is_none() {
	crate::omni_bind::for_tests();
	let (new, old) = stack_alloc(0x01ff_ff00, 100).unwrap();
	assert_eq!((new, old), (0x01ff_fe90, 0x01ff_ff00));
	assert_eq!(new % 16, 0);
	assert!(new + 100 <= old);
	assert_eq!(stack_alloc(0x01ff_ff00, 0), None);
	assert_eq!(stack_alloc(0x0010_0010, 0x100), None);
	assert_eq!(stack_alloc(0x0010_0010, 0x20_0000), None);
	assert_eq!(stack_alloc(0x0400_0000, 16), None);
}

#[test]
fn call_arguments_go_to_the_integer_and_float_registers_each_in_order() {
	crate::omni_bind::for_tests();
	let p = place_args(&[Value::int(-5), Value::float(1.5), Value::int(0xffff_fff0), Value::float(-2.0), Value::int(0x1_0000_0000)]).unwrap();
	assert_eq!(p, Placement { ints: vec![0xffff_ffff_ffff_fffb, 0xffff_ffff_ffff_fff0, 0x1_0000_0000], floats: vec![0x3fc0_0000, 0xc000_0000] });
	assert!(place_args(&[Value::int(1); 8]).is_some());
	assert!(place_args(&[Value::int(1); 9]).is_none());
	assert!(place_args(&[Value::float(1.0); 9]).is_none());
	assert_eq!(place_args(&[]).unwrap(), Placement { ints: vec![], floats: vec![] });
}

#[test]
fn the_loaded_level_is_the_level_word_or_minus_one() {
	crate::omni_bind::for_tests();
	assert_eq!((loaded_level_of(0), loaded_level_of(3), loaded_level_of(18)), (0, 3, 18));
	assert_eq!((loaded_level_of(-1), loaded_level_of(19), loaded_level_of(0x100000)), (-1, -1, -1));
}

#[test]
fn executable_globals_stay_and_overlay_data_goes_through_the_level_map() {
	crate::omni_bind::for_tests();
	assert_eq!(relocate_in(false, 3, 0x13_C940), Some(0x13_C940));
	assert_eq!(relocate_in(false, -1, 0x15_ED64), Some(0x15_ED64));
	// lock-strafe's three globals (reference NTSC-U level-0 numbers): level mode, camera yaw, camera pan.
	assert_eq!(relocate_in(false, 3, 0x15_F5C4), Some(0x15_F5A4));
	assert_eq!(relocate_in(false, 3, 0x16_6DD8), Some(0x16_6E58));
	assert_eq!(relocate_in(false, 3, 0x15_EF40), Some(0x15_EF40));
	assert_eq!(relocate_in(false, -1, 0x16_6DD8), None);
	assert!(relocate_in(true, 3, 0x16_6DD8).is_some());
}

#[test]
fn a_level_program_global_is_answered_for_the_level_loaded_now() {
	crate::omni_bind::for_tests();
	// [b84] lock-strafe asks relocate_level(0, a): `a` is level 0's program's global (NTSC numbers), wanted in the program loaded now.
	assert_eq!(relocate_from(false, 0, 3, 0x16_6DD8), Some(0x16_6E58));
	assert_eq!(relocate_from(false, 0, 3, 0x15_F5C4), relocate_in(false, 3, 0x15_F5C4));
	assert_eq!(relocate_from(false, 0, 3, 0x13_C940), Some(0x13_C940));
	assert_eq!(relocate_from(false, 0, -1, 0x16_6DD8), None);
	// another level's number goes back to the reference through that level's USA runs, then to the loaded program
	let in3 = relocate_in(true, 3, 0x16_6DD8).expect("mapped");
	assert_eq!(relocate_from(false, 3, 3, in3), Some(0x16_6E58));
}

#[test]
fn the_pal_disc_tells_native_mods_ntsc_and_script_mods_pal() {
	crate::omni_bind::for_tests();
	let n = &crate::omni_bind::RAC1.discs;
	assert_eq!(disc_string(n, false, None, false), ("pal", None));
	let (d, note) = disc_string(n, false, None, true);
	assert_eq!(d, "ntsc");
	assert_eq!(note, Some("PAL v1.00 disc: native mods get the ntsc address layout (same data layout)"));
	// the Japan disc says its own line (PARITY_JP / tour b15 row 3); PAL and USA keep theirs
	use rac_engine::omni::data_map::MapDisc;
	assert_eq!(rac_engine::omni::layout::note_for(MapDisc::Pal, note), note);
	assert!(rac_engine::omni::layout::note_for(MapDisc::Jp, note).unwrap().starts_with("Japanese disc"));
	assert_eq!(rac_engine::omni::layout::note_for(MapDisc::Jp, None), None);
	assert_eq!(disc_string(n, true, None, false), ("ntsc", None));
	assert_eq!(disc_string(n, true, None, true).0, "ntsc");
	// The override wins, any case; anything else is ignored.
	assert_eq!(disc_string(n, false, Some("NTSC"), false).0, "ntsc");
	assert_eq!(disc_string(n, false, Some("pal"), true).0, "pal");
	assert_eq!(disc_string(n, true, Some("pal"), false).0, "pal");
	assert_eq!(disc_string(n, false, Some(" Ntsc2 "), false).0, "ntsc2");
	assert_eq!(disc_string(n, false, Some("bogus"), true).0, "ntsc");
}

/// [b84 I] R&C2's names (OpenRAC: rac2 "pal" = our PAL disc, "ntsc2" = our USA v2.00 disc): PAL stays "pal" with a native mod.
#[test]
fn rac2_disc_names_are_pal_and_ntsc2() {
	let n = crate::omni::game::DiscNames { pal: "pal", pal_native: "pal", usa: "ntsc2" };
	assert_eq!(disc_string(&n, false, None, false), ("pal", None));
	assert_eq!(disc_string(&n, false, None, true), ("pal", None));
	assert_eq!(disc_string(&n, true, None, false), ("ntsc2", None));
	assert_eq!(disc_string(&n, true, None, true), ("ntsc2", None));
	assert_eq!(disc_string(&n, true, Some("ntsc"), true).0, "ntsc");
}

/// [b84 I] A loader told "ntsc2" finds every "ntsc" value under that name too; "discs" gains it; other values stay.
#[test]
fn the_ntsc2_binding_copies_the_ntsc_column() {
	let t = r#"{"discs":["pal","ntsc"],"bases":{"b":{"pal":"0x10","ntsc":"0x20"}},"fields":[{"name":"f","address":{"pal":"0x30","ntsc":"0x40"}},{"name":"g","address":{"pal":"0x50","ntsc":"0x60","ntsc2":"0x70"}}],"hooks":[{"id":"h","symbols":{"pal":"a","ntsc":"b"}}]}"#;
	let j = crate::omni::json::parse(&crate::omni::layout::ntsc2_as_ntsc(t).unwrap()).unwrap();
	let s = |v: Option<&crate::omni::json::Json>| v.and_then(|x| x.str()).map(str::to_string);
	assert_eq!(s(j.get("bases").and_then(|b| b.get("b")).and_then(|b| b.get("ntsc2"))), Some("0x20".into()));
	let f = j.get("fields").unwrap().arr();
	assert_eq!(s(f[0].get("address").unwrap().get("ntsc2")), Some("0x40".into()));
	assert_eq!(s(f[0].get("address").unwrap().get("pal")), Some("0x30".into()));
	assert_eq!(s(f[1].get("address").unwrap().get("ntsc2")), Some("0x70".into()), "an own ntsc2 value is kept");
	assert_eq!(s(j.get("hooks").unwrap().arr()[0].get("symbols").unwrap().get("ntsc2")), Some("b".into()));
	let d: Vec<_> = j.get("discs").unwrap().arr().iter().filter_map(|x| x.str()).collect();
	assert_eq!(d, ["pal", "ntsc", "ntsc2"]);
	// The loader's binding parser sees the field on "ntsc2".
	let b = Binding::parse(&crate::omni::layout::ntsc2_as_ntsc(BINDING).unwrap()).unwrap();
	assert!(!b.fields.is_empty());
}

#[test]
fn the_binding_for_a_pal_v1_disc_has_the_ntsc_addresses_in_its_pal_column() {
	crate::omni_bind::for_tests();
	let b = Binding::parse(&pal_as_ntsc(BINDING).unwrap()).unwrap();
	let orig = Binding::parse(BINDING).unwrap();
	assert_eq!((b.base("hero", false), b.base("hero", true)), (Some(0x13F350), Some(0x13F350)));
	let bolts = |b: &Binding| b.fields.iter().find(|f| f.name == "bolts").map(|f| (f.pal, f.ntsc));
	assert_eq!(bolts(&orig), Some((0x15EE98, 0x15ED98)));
	assert_eq!(bolts(&b), Some((0x15ED98, 0x15ED98)));
	// The hook symbols and everything else are untouched.
	assert_eq!(b.hooks.len(), orig.hooks.len());
	assert!(b.hooks.iter().zip(&orig.hooks).all(|(x, y)| x.id == y.id && x.pal == y.pal && x.ntsc == y.ntsc && x.signature == y.signature));
	assert_eq!(b.fields.len(), orig.fields.len());
}

#[test]
fn json_text_reads_back_equal() {
	crate::omni_bind::for_tests();
	let j = parse(r#"{"a":[1,2.5,true,null,"q\"\\\n\u0001x"],"b":{"c":"d"}}"#).unwrap();
	assert_eq!(parse(&j.to_text()).unwrap(), j);
	let b = parse(BINDING).unwrap();
	assert_eq!(parse(&b.to_text()).unwrap(), b);
}

#[test]
fn a_manifest_with_a_library_table_or_type_native_is_a_native_mod() {
	crate::omni_bind::for_tests();
	assert!(is_native_manifest(&parse(r#"{"id":"x","plugin":{"windows-x86_64":"lib/x.dll"}}"#).unwrap()));
	assert!(is_native_manifest(&parse(r#"{"id":"x","type":"native"}"#).unwrap()));
	assert!(!is_native_manifest(&parse(r#"{"id":"x","type":"script","scripts":["main.luau"]}"#).unwrap()));
}

#[test]
fn mod_folders_are_listed_with_their_ids_and_kind() {
	crate::omni_bind::for_tests();
	let dir = std::env::temp_dir().join(format!("omni_find_mods_{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&dir);
	for (folder, manifest) in [("b-script", r#"{"id":"bee"}"#), ("a-native", r#"{"id":"ay","plugin":{"windows-x86_64":"x.dll"}}"#), ("c-broken", "{")] {
		std::fs::create_dir_all(dir.join(folder)).unwrap();
		std::fs::write(dir.join(folder).join("omni-mod.json"), manifest).unwrap();
	}
	let found = find_mods(&dir);
	let _ = std::fs::remove_dir_all(&dir);
	let got: Vec<(&str, &str, bool)> = found.iter().map(|m| (m.folder.as_str(), m.id.as_str(), m.native)).collect();
	assert_eq!(got, [("a-native", "ay", true), ("b-script", "bee", false), ("c-broken", "c-broken", false)]);
}

#[test]
fn a_folder_with_only_an_openrac_manifest_is_listed_and_omni_mod_json_wins() {
	crate::omni_bind::for_tests();
	let dir = std::env::temp_dir().join(format!("omni_find_compat_{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&dir);
	// compat: OpenRAC's manifest file name
	for (folder, file, manifest) in [("old", "openrac-mod.json", r#"{"id":"old"}"#), ("both", "openrac-mod.json", r#"{"id":"compat"}"#), ("both", "omni-mod.json", r#"{"id":"new"}"#)] {
		std::fs::create_dir_all(dir.join(folder)).unwrap();
		std::fs::write(dir.join(folder).join(file), manifest).unwrap();
	}
	let found = find_mods(&dir);
	let _ = std::fs::remove_dir_all(&dir);
	let got: Vec<(&str, &str)> = found.iter().map(|m| (m.folder.as_str(), m.id.as_str())).collect();
	assert_eq!(got, [("both", "new"), ("old", "old")]);
}

#[test]
fn the_built_in_function_table_has_lock_strafes_six_functions_on_both_numberings() {
	crate::omni_bind::for_tests();
	let specs = parse_funcs(crate::omni_bind::FUNCS);
	// Lock-strafe's six, the seven overlay functions of the big-mod binding (stage B2), the seven of stage P2a and moby_attach_to_joint (P2a2).
	assert_eq!(specs.len(), 21);
	assert!(specs.iter().all(|s| s.reloc.len > 0 && s.reloc.mhash != 0));
	for (ntsc, pal, name) in [(0x1f9dc8, 0x1f9f90, "fast_cos"), (0x1f9de0, 0x1f9fa8, "fast_sin"), (0x2e8568, 0x2e9a18, "camera_slide"), (0x2e8590, 0x2e9a40, "camera_spring"), (0x2e8648, 0x2e9af8, "camera_pan_off"), (0x2e8918, 0x2e9dc8, "camera_look_along")] {
		assert_eq!(find_spec(ntsc, true).map(|s| s.name.as_str()), Some(name));
		assert_eq!(find_spec(pal, false).map(|s| s.name.as_str()), Some(name));
	}
	assert!(find_spec(0x2e9a18, true).is_none(), "a PAL number is not an NTSC number");
	assert!(find_spec(0x1234, true).is_none());
}

#[test]
fn a_function_is_found_by_its_code_wherever_the_level_put_it() {
	crate::omni_bind::for_tests();
	const JR_RA: u32 = 0x03e0_0008;
	// addiu sp,sp,-16 ; addiu a0,a0,<imm> ; jr ra ; addiu sp,sp,16 (the immediate of word 1 is masked)
	let func = |imm: u32| [0x27bd_fff0, 0x2484_0000 | imm, JR_RA, 0x27bd_0010];
	let mut r = Reloc::parse("reloc t entry 0x100 len 0x10\nmhash 0x0\nmask 0x4 0xffff\n").unwrap();
	let f0 = func(0x1234);
	r.mhash = r.masked_hash_by(0, |a| f0[(a / 4) as usize]);
	let mut words = vec![0, 0, JR_RA, 0];
	let first = CODE_LO + 4 * words.len() as u32;
	words.extend(func(0x1234));
	words.extend([0, 0, 0, 0]);
	assert_eq!(find_in(&words, CODE_LO, &r), Some(first));
	// Another level: the same code with another immediate, somewhere else, with padding after the previous function's return.
	let mut other = vec![0, JR_RA, 0, 0, 0, 0];
	let second = CODE_LO + 4 * other.len() as u32;
	other.extend(func(0x5678));
	assert_eq!(find_in(&other, CODE_LO, &r), Some(second));
	// A different function of the same length does not match; neither does a function cut off by the end.
	let different = [0x27bd_fff0, 0x2484_0000, JR_RA, 0x27bd_0020];
	assert_eq!(find_in(&different, CODE_LO, &r), None);
	assert_eq!(find_in(&func(1)[..3], CODE_LO, &r), None);
	// Not after a `jr ra`: found by the second pass.
	let mut bare = vec![7, 7, 7, 7];
	bare.extend(func(0x42));
	assert_eq!(find_in(&bare, CODE_LO, &r), Some(CODE_LO + 16));
}

#[test]
fn start_candidates_follow_a_return_with_up_to_three_padding_words() {
	crate::omni_bind::for_tests();
	const JR_RA: u32 = 0x03e0_0008;
	let words = [JR_RA, 0, 5, 6, JR_RA, 0, 0, 0, 0, 9, 9];
	let strict = candidates(&words, 0x100, true);
	assert!(strict.contains(&(0x100 + 8)), "right after the delay slot");
	assert!(strict.contains(&(0x100 + 4 * 9)), "after three padding words");
	assert!(!strict.contains(&(0x100 + 4 * 10)), "too far after the return");
	assert!(!strict.contains(&0x100), "the first word has nothing before it");
	assert_eq!(candidates(&words, 0x100, false).len(), words.len());
}

#[test]
fn a_call_between_fields_gives_the_field_timer_back_armed() {
	use crate::omni::native_host::run_at;
	const ENTRY: u32 = 0x10_0000;
	let mut c = ee_oracle::cpu::Cpu::new(ee_oracle::mem::Mem::new());
	c.mem.wr32(ENTRY, 0x03e0_0008); // jr ra
	c.mem.wr32(ENTRY + 4, 0);
	c.mem.tick = 5000;
	c.mem.set_due(5000);
	// A VIF1 stop matures while the timer is held off (tick = MAX): the oracle sets `due` from that tick.
	let r = run_at(&mut c, ENTRY, |c| c.mem.mature(0), |_| ());
	assert!(r.is_ok(), "{r:?}");
	assert_eq!(c.mem.tick, 5000, "the timer value comes back");
	assert_eq!(c.mem.due, 5000, "and the forced vblank is due at it again, not never");
	assert!(c.mem.limit_ok());
	// A pending VIF1 stop keeps its earlier deadline.
	c.mem.vif1_pend = Some([0; 5]);
	c.mem.dma_due = 3000;
	let r = run_at(&mut c, ENTRY, |_| (), |_| ());
	assert!(r.is_ok(), "{r:?}");
	assert_eq!(c.mem.due, 3000);
}
