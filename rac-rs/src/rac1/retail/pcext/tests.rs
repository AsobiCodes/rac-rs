//! Unit tests of the PC extension rows and hooks (moved out of pcext.rs to keep it under its size limit).

use super::*;

fn state_dir(name: &str) -> Option<String> {
	[concat!(env!("CARGO_MANIFEST_DIR"), "/../../../oracle/states/")].iter().map(|b| format!("{b}{name}")).find(|p| std::path::Path::new(p).join("eeMemory.bin").exists())
}

fn scratch(name: &str) -> PathBuf {
	let d = std::env::temp_dir().join(format!("pcext_test_{}_{name}", std::process::id()));
	let _ = std::fs::remove_dir_all(&d);
	d
}

pub(super) use crate::pcopts::TEST_LOCK as SERIAL; // the same lock as `pcopts::globals_guard` (m7)

/// The hashes and table addresses against the extracted overlays: the text lookup of every level and the Camera Options row table.
#[test]
fn tables_match_the_overlays() {
	let dir = [concat!(env!("CARGO_MANIFEST_DIR"), "/../../../extracted/levels")].into_iter().find(|d| std::path::Path::new(d).is_dir());
	let Some(dir) = dir else { return };
	let mut names: Vec<_> = std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()).filter(|e| e.path().join("overlay.elf").exists()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
	names.sort_by_key(|n| n.split('_').next().and_then(|x| x.parse::<u32>().ok()).unwrap_or(99));
	assert_eq!(names.len(), 19);
	for (lv, name) in names.iter().enumerate() {
		let elf = std::fs::read(format!("{dir}/{name}/overlay.elf")).unwrap();
		let word = |a: u32| -> Option<u32> {
			let u = |o: usize| u32::from_le_bytes(elf[o..o + 4].try_into().unwrap()) as usize;
			let (phoff, phn) = (u(0x1c), u16::from_le_bytes([elf[0x2c], elf[0x2d]]) as usize);
			(0..phn).find_map(|i| {
				let p = phoff + 32 * i;
				let (ty, off, va, fs) = (u(p), u(p + 4), u(p + 8) as u32, u(p + 16));
				(ty == 1 && a >= va && (a - va) as usize + 4 <= fs).then(|| u(off + (a - va) as usize) as u32)
			})
		};
		let h = &HANDS[lv];
		let mut hash = 0xcbf2_9ce4_8422_2325u64;
		for a in (h.entry..h.end).step_by(4) {
			hash = (hash ^ word(a).unwrap() as u64).wrapping_mul(0x100_0000_01b3);
		}
		assert_eq!(hash, h.hash, "text lookup hash, level {lv} {name}");
		assert_eq!(h.end - h.entry, 0x40);
		// The row table: signature, and the item (table + 0x60) points back at it.
		let t = TABLES[lv];
		assert_eq!((word(t), word(t + 4), word(t + 8), word(t + 12), word(t + 16), word(t + 20)), (Some(0x4fa2), Some(0x15ede0), Some(0x4fa5), Some(0x4fa4), Some(0), Some(0)), "table signature, level {lv}");
		assert_eq!(word(t + PTR_OFF), Some(t), "item pointer, level {lv}");
	}
}

/// The value text the title Graphics page shows for `label` in section `sec` (what the front end's mirror draws).
fn title_value(sec: usize, label: u32) -> Option<u32> {
	titlegfx::test_section(sec);
	let got = title_rows().into_iter().find(|r| r.0 == label).map(|r| r.1);
	titlegfx::test_section(0);
	got
}

/// On a loaded Eudora state: the lookup answers the new ids in all five languages, declines the retail ones, the row table is
/// patched once, and a byte change is applied and remembered.
#[test]
fn eudora_text_rows_and_persistence() {
	// The renderer flags (GFX, FULLSCREEN) are global: the tests that sync take turns.
	let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner()); super::ui_bridge::ui_bridge_tests::reset_globals(); let _ = crate::retail::binds::take_changes_kbm(); // the one test lock (also `pcopts::globals_guard`); then no option or key-binding change an earlier test left (a left-over one makes `sync` write the file)
	let Some(dir) = state_dir("fg1/4_0159") else { return };
	let mut m = ee_oracle::Machine::load(&dir);
	ee_game::register();
	register_hand(crate::retail::disc::hands(&HANDS));
	m.enable_rec();
	let level = m.level();
	assert_eq!(level, 4);
	// Text lookup: the new ids in every language, via the real call path.
	let pool = |m: &mut ee_oracle::Machine, id: u32, word: u32| -> String {
		m.cpu.mem.wr32(LANG_WORD, word);
		m.cpu.s(4, id as u64);
		m.cpu.call(0x1f6b80);
		let p = m.cpu.g(2) as u32;
		let mut out = Vec::new();
		let mut a = p;
		while m.cpu.mem.rd8(a) != 0 {
			out.push(m.cpu.mem.rd8(a));
			a += 1;
		}
		assert!((POOL..POOL + 0x140).contains(&p) || (POOL2..POOL2 + 0x100).contains(&p) || (POOL3..POOL3 + 0x140).contains(&p) || id < 0x7f00, "pool pointer for {id:#x}: {p:#x}");
		out.iter().map(|&b| b as char).collect()
	};
	for (word, expect) in [(0u32, "Modern"), (2, "Moderne"), (3, "Modern"), (4, "Moderna"), (5, "Moderna")] {
		assert_eq!(pool(&mut m, ID_MODERN, word), expect, "language word {word}");
	}
	assert_eq!(pool(&mut m, ID_STRAFE, 3), "Strafe-Zielen");
	assert_eq!(pool(&mut m, ID_CLASSIC, 0), "Classic");
	// A retail id declines: the retail lookup runs and finds the German 'Kamera' (the state is German).
	m.cpu.mem.wr32(LANG_WORD, 3);
	assert_eq!(pool(&mut m, ID_CAMERA, 3), "Kamera");
	assert_eq!(pool(&mut m, ID_ON, 3), "ein");
	assert_eq!(pool(&mut m, ID_OFF, 3), "aus");
	// Rows: the retail table is patched once, then idempotently.
	let t = TABLES[4];
	assert_eq!(m.cpu.mem.rd32(t + PTR_OFF), t);
	let dirp = scratch("eudora");
	let mut s = St { opts: PcOptions::default(), path: Some(dirp.join("pc_options.txt")), last: None, glast: None, lang_seen: None, warned: false };
	assert!(!sync(&mut m.cpu.mem, 4, false, &mut s));
	assert_eq!(m.cpu.mem.rd32(t + PTR_OFF), TAB);
	assert_eq!((m.cpu.mem.rd8(CAM), m.cpu.mem.rd8(STRAFE), m.cpu.mem.rd8(BUYALL)), (2, 0, 1), "new player: Modern Smooth, strafe Raised, buy all On");
	let rec = |mem: &mut Mem, i: u32| -> Vec<u32> { (0..6).map(|k| mem.rd32(TAB + 24 * i + 4 * k)).collect() };
	assert_eq!(rec(&mut m.cpu.mem, 0), [0x4fa2, 0x15ede0, 0x4fa5, 0x4fa4, 0, 0]);
	assert_eq!(rec(&mut m.cpu.mem, 4), [ID_CAMERA, CAM, ID_CLASSIC, ID_STATIC, ID_SMOOTH, 0]);
	assert_eq!(rec(&mut m.cpu.mem, 5), [ID_STRAFE, STRAFE, crate::retail::pcinput::ID_RAISED, crate::retail::pcinput::ID_SHOULDER, ID_OFF, 0]);
	assert_eq!(rec(&mut m.cpu.mem, 2), [0x521b, CAMSEL, ID_PCT, ID_PCT, 0, 0], "camera speed row in place of Slow / Medium / Fast");
	assert_eq!(rec(&mut m.cpu.mem, 3), [ID_MOUSE, MOUSESEL, ID_MPCT, ID_MPCT, 0, 0], "mouse speed row right below camera speed");
	assert_eq!(rec(&mut m.cpu.mem, 6), [ID_BUYALL, BUYALL, ID_OFF, ID_ON, 0, 0]);
	assert_eq!(rec(&mut m.cpu.mem, 7), [ID_LOCKON, LOCKON, ID_AUTO, ID_ON, ID_OFF, 0]);
	assert_eq!([rec(&mut m.cpu.mem, 8), rec(&mut m.cpu.mem, 9)], [[ID_LOCKSTR, LOCKSTRSEL, ID_LPCT, ID_LPCT, 0, 0], [0; 6]]);
	sync(&mut m.cpu.mem, 4, false, &mut s);
	assert_eq!(m.cpu.mem.rd32(t + PTR_OFF), TAB);
	assert!(!dirp.join("pc_options.txt").exists(), "nothing is written until the player changes something");
	// The player flips Camera to Classic in the menu (the retail update writes the byte): applied, remembered, strafe follows.
	m.cpu.mem.wr8(CAM, 0);
	sync(&mut m.cpu.mem, 4, false, &mut s);
	assert!(!CAM_MODERN.load(Ordering::Relaxed));
	assert_eq!(PcOptions::load(&dirp.join("pc_options.txt")).camera, Some(false));
	// F7 flips it back (to the remembered feel, Smooth for a new player) and is consumed.
	assert!(sync(&mut m.cpu.mem, 4, true, &mut s));
	assert_eq!(m.cpu.mem.rd8(CAM), 2);
	assert!(CAM_MODERN.load(Ordering::Relaxed));
	// Static in the menu (the retail update cycles Classic -> Static -> Smooth): still Modern for every other gate, remembered.
	m.cpu.mem.wr8(CAM, 1);
	sync(&mut m.cpu.mem, 4, false, &mut s);
	assert!(CAM_MODERN.load(Ordering::Relaxed) && strafe_on());
	let o = PcOptions::load(&dirp.join("pc_options.txt"));
	assert_eq!((o.camera, o.camfeel), (Some(true), Some(false)));
	assert!(std::fs::read_to_string(dirp.join("pc_options.txt")).unwrap().contains("camfeel=static"));
	// Classic, then F7 returns to the remembered Static, not to Smooth.
	m.cpu.mem.wr8(CAM, 0);
	sync(&mut m.cpu.mem, 4, false, &mut s);
	assert!(!CAM_MODERN.load(Ordering::Relaxed));
	assert!(sync(&mut m.cpu.mem, 4, true, &mut s));
	assert_eq!(m.cpu.mem.rd8(CAM), 1, "F7 goes back to Static");
	// Smooth again: the file has no feel key (the default), Modern.
	m.cpu.mem.wr8(CAM, 2);
	sync(&mut m.cpu.mem, 4, false, &mut s);
	let o = PcOptions::load(&dirp.join("pc_options.txt"));
	assert_eq!((o.camera, o.camfeel), (Some(true), None));
	assert!(!std::fs::read_to_string(dirp.join("pc_options.txt")).unwrap().contains("camfeel"));
	// Strafe Off in the menu.
	m.cpu.mem.wr8(STRAFE, 2);
	sync(&mut m.cpu.mem, 4, false, &mut s);
	assert!(!STRAFE_ON.load(Ordering::Relaxed));
	assert_eq!(PcOptions::load(&dirp.join("pc_options.txt")).strafe, Some(false));
	// A level reload re-initialises the overlay data: the next look patches again, the bytes stay.
	m.cpu.mem.wr32(t + PTR_OFF, t);
	sync(&mut m.cpu.mem, 4, false, &mut s);
	assert_eq!(m.cpu.mem.rd32(t + PTR_OFF), TAB);
	assert_eq!(m.cpu.mem.rd8(STRAFE), 2);
	// Another level's guard: never touches a wrong overlay.
	assert!(!patch_rows(&mut m.cpu.mem, 5));
	assert!(!patch_rows(&mut m.cpu.mem, 99));
	let _ = std::fs::remove_dir_all(&dirp);
	// Leave the process-wide state as a fresh run has it.
	CAM_MODERN.store(true, Ordering::Relaxed);
	STRAFE_ON.store(true, Ordering::Relaxed);
	modcam::set_active(true);
	modcam::set_smooth(true);
}

/// Debug mode (Controls -> Debug) on the Eudora state: the row's byte opens the dev tools and the debug keys live (the menu, or the
/// environment variables), the file keeps `debug=on` only while it is On, the notice goes up only for the player's own switch, Off
/// takes every key and the drawing away again, and a file that says On starts On without the notice.
#[test]
fn eudora_debug_mode_row() {
	use super::super::{debugkeys, devtools, pcctl};
	use winit::keyboard::KeyCode as K;
	let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner()); super::ui_bridge::ui_bridge_tests::reset_globals(); let _ = crate::retail::binds::take_changes_kbm(); // the one test lock (also `pcopts::globals_guard`); then no option or key-binding change an earlier test left (a left-over one makes `sync` write the file)
	let Some(dir) = state_dir("fg1/4_0159") else { return };
	let env = ["RAC_DEV_TOOLS", "RAC_DEBUG_KEYS"].iter().any(|n| std::env::var(n).is_ok_and(|v| v == "1"));
	let quads = || {
		let mut q = Vec::new();
		devtools::draw(&mut q, 1920.0, 1080.0, 4, [0.0; 3]);
		q.len()
	};
	devtools::set_menu(false, false);
	let mut m = ee_oracle::Machine::load(&dir);
	let mem = &mut m.cpu.mem;
	let dirp = scratch("debug");
	let file = dirp.join("pc_options.txt");
	let mut s = St { opts: PcOptions::default(), path: Some(file.clone()), last: None, glast: None, lang_seen: None, warned: false };
	sync(mem, 4, false, &mut s);
	assert_eq!(pcctl::debug_on(mem), Some(false), "a new player: Off");
	assert_eq!((devtools::menu(), s.opts.debug), (false, None));
	let text = |f: &std::path::Path| std::fs::read_to_string(f).unwrap_or_default();
	assert!(!text(&file).contains("debug"), "Off writes no key");
	if !env {
		assert!(!devtools::enabled() && !debugkeys::enabled());
		assert!(!devtools::ui_key(K::F1, true, false) && !devtools::ui_key(K::F2, true, false), "Off: no key is taken");
		assert_eq!((debugkeys::title_suffix(), devtools::title_suffix(4, [0.0; 3])), (String::new(), String::new()));
		assert_eq!(quads(), 0, "Off: nothing is drawn");
		assert!(!devtools::free_on() && devtools::take_warp(true, 4).is_none() && devtools::pad_mask() == 0);
	}
	// The player switches the row On.
	mem.wr8(pcctl::DBGB, 1);
	sync(mem, 4, false, &mut s);
	assert!(devtools::menu() && devtools::enabled() && debugkeys::enabled());
	assert_eq!(s.opts.debug, Some(true));
	assert!(text(&file).contains("debug=on\n"), "{}", text(&file));
	assert!(quads() > 100, "the notice (keys and warning) is drawn");
	assert!(devtools::NOTICE.iter().any(|l| l.contains("WARNING") && l.contains("STORY")) && devtools::NOTICE.iter().any(|l| l.contains("SAVE")));
	assert!(devtools::ui_key(K::F1, true, false), "F1 opens the planet list");
	assert!(devtools::ui_key(K::Escape, true, false), "Esc closes it");
	assert!(devtools::ui_key(K::F2, true, false) && devtools::free_on(), "F2: free camera");
	sync(mem, 4, false, &mut s);
	assert!(devtools::menu(), "an unchanged byte changes nothing");
	// Off again: the free camera and the tools are put away, the key leaves the file.
	mem.wr8(pcctl::DBGB, 0);
	sync(mem, 4, false, &mut s);
	assert_eq!((devtools::menu(), s.opts.debug), (false, None));
	assert!(!text(&file).contains("debug"), "{}", text(&file));
	if !env {
		assert!(!devtools::enabled() && !debugkeys::enabled() && !devtools::free_on());
		assert!(!devtools::ui_key(K::F1, true, false) && !devtools::ui_key(K::F2, true, false));
		assert_eq!(quads(), 0);
	}
	// On again later: the free camera does not come back by itself.
	mem.wr8(pcctl::DBGB, 1);
	sync(mem, 4, false, &mut s);
	assert!(devtools::menu() && !devtools::free_on());
	// A file that says On (`init`: set_menu(true, false)): fresh RAM shows On, nothing is rewritten, no notice.
	assert!(devtools::set_menu(false, false));
	assert!(devtools::set_menu(true, false));
	let mut m2 = ee_oracle::Machine::load(&dir);
	let mem2 = &mut m2.cpu.mem;
	let mut s2 = St { opts: PcOptions::parse("debug=on\n"), path: Some(dirp.join("pc_options2.txt")), last: None, glast: None, lang_seen: None, warned: false };
	sync(mem2, 4, false, &mut s2);
	assert_eq!((pcctl::debug_on(mem2), s2.opts.debug, devtools::menu()), (Some(true), Some(true), true));
	assert!(!dirp.join("pc_options2.txt").exists(), "no change, no write");
	assert_eq!(quads(), 0, "no notice for a file's On");
	devtools::set_menu(false, false);
}

/// On a loaded Eudora state: the Options list gains Graphics before Quit Game (record, description, picture), the row opens a
/// copy of Camera Options that reads the Graphics rows, the patch is idempotent and redone after a level reload, and a value byte
/// change reaches the renderer's verdict and the file.
#[test]
fn eudora_graphics_page() {
	// The renderer flags (GFX, FULLSCREEN) are global: the tests that sync take turns.
	let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner()); super::ui_bridge::ui_bridge_tests::reset_globals(); // the one test lock (also `pcopts::globals_guard`); then a new player's option globals, whatever an earlier test left
	let Some(dir) = state_dir("fg1/4_0159") else { return };
	let mut m = ee_oracle::Machine::load(&dir);
	let mem = &mut m.cpu.mem;
	let t = TABLES[4];
	let (cp, opt) = (t - 0xe0, mem.rd32(t - 0xe0 + 0x38));
	let list = opt + 0x1a8; // Eudora 0x1b4bf8: the page's list item
	assert_eq!((opt, mem.rd32(list + 0x34)), (0x1b4a50, 0x1b4b98), "Eudora Options page and its list records");
	let (text, pic) = (0x1b4c68, 0x1b4b30);
	let (descs, pics) = (mem.rd32(text + 0x34), mem.rd32(pic + 0x30));
	let dirp = scratch("graphics");
	let mut s = St { opts: PcOptions::default(), path: Some(dirp.join("pc_options.txt")), last: None, glast: None, lang_seen: None, warned: false };
	sync(mem, 4, false, &mut s);
	assert_eq!(mem.rd32(list + 0x34), OPT_RECS);
	assert_eq!(mem.rd32(text + 0x34), OPT_DESC);
	assert_eq!(mem.rd32(pic + 0x30), OPT_PICS);
	camopts_tests::options_records_hold_the_new_rows(mem, false);
	// The page: id 0x1d, parent Options, current item = our value item, items = ours where Camera Options has its own.
	assert_eq!((mem.rd32(GPAGE + 0x38), mem.rd32(GPAGE + 0x3c), mem.rd32(GPAGE + 0x40)), (opt, 0x1d, GVAL));
	// Panel sequences: Camera Options' except the value panel, which plays the Sound page's (Options row 3) taller one.
	let sound = mem.rd32(OPT_RECS + 12 * 3 + 4);
	assert_eq!((mem.rd32(OPT_RECS + 12 * 3), mem.rd32(sound + 0x38)), (0x4f22 | 3 << 16, opt));
	let seqs = |mem: &mut Mem, p: u32| -> Vec<u32> { (0..14).map(|k| mem.rd32(p + 4 * k)).collect() };
	let (mut want, got) = (seqs(mem, cp), seqs(mem, GPAGE));
	want[3] = mem.rd32(sound + 0xc);
	assert_eq!(mem.rd32(cp + 0xc), want[3], "Camera Options (7 rows) plays the taller panel too");
	assert_eq!(got, want);
	let items: Vec<u32> = (0..6).map(|k| mem.rd32(GPAGE + 0x44 + 4 * k)).collect();
	let cam: Vec<u32> = (0..6).map(|k| mem.rd32(cp + 0x44 + 4 * k)).collect();
	assert_eq!(items, [GHDR, cam[1], cam[2], GVAL, cam[4], 0]);
	// The Controls page (pcctl.rs): the same shape with its own header and value items and the 13-row table.
	let pc = super::super::pcctl::PAGE_AT;
	assert_eq!((mem.rd32(pc + 0x38), mem.rd32(pc + 0x3c)), (opt, 0x1d));
	let citems: Vec<u32> = (0..6).map(|k| mem.rd32(pc + 0x44 + 4 * k)).collect();
	assert_eq!((citems[1], citems[2], citems[4], citems[5]), (cam[1], cam[2], cam[4], 0));
	assert!(citems[0] != cam[0] && citems[0] != GHDR && citems[3] != cam[3] && citems[3] != GVAL);
	let ctab = mem.rd32(citems[3] + 0x34);
	let crow = |mem: &mut Mem, i: u32| -> Vec<u32> { (0..6).map(|k| mem.rd32(ctab + 24 * i + 4 * k)).collect() };
	let cb = super::super::pcctl::CBASE;
	assert_eq!(crow(mem, 0), [0x7f73, cb, 0x7f74, 0x7f74, 0, 0]);
	assert_eq!(crow(mem, 1), [0x7f41, cb + 1, 0x7f51, 0x7f61, 0, 0]);
	assert_eq!(crow(mem, 6), [0x7f46, cb + 6, 0x7f56, 0x7f66, 0, 0]);
	assert_eq!(crow(mem, 7), [0; 6], "at most 7 rows per page");
	assert_eq!(mem.rd32(citems[0] + 0x34), 0x7f71);
	assert_eq!((mem.rd32(GHDR + 0x34), mem.rd32(GVAL + 0x34), mem.rd32(GVAL)), (ID_GRAPHICS_HDR, GTAB, mem.rd32(t + 0x60)));
	let row = |mem: &mut Mem, i: u32| -> Vec<u32> { (0..6).map(|k| mem.rd32(GTAB + 24 * i + 4 * k)).collect() };
	// Section 0 (Picture): the selector, Preset, Lighting, Ambient occlusion, Dynamic shadows, Global illumination, Sun rays.
	let gb = cb + 0x10;
	assert_eq!(row(mem, 0), [0x7f73, gb, 0x7f75, 0x7f75, 0, 0]);
	assert_eq!(row(mem, 1), [0x7f7c, gb + 4, ID_LOW, ID_MEDIUM, ID_HIGH, 0], "a new player reads High, so no Custom choice");
	assert_eq!(mem.rd8(gb + 4), 2, "the Preset row reads High for the default picture");
	assert_eq!(row(mem, 2), [ID_LIGHTING, LIGHT, ID_LIGHT_CLASSIC, ID_ENHANCED, 0, 0]);
	assert_eq!(row(mem, 3), [ID_AO, AO, ID_OFF, ID_HIGH, ID_MEDIUM, ID_LOW]);
	assert_eq!(row(mem, 4), [ID_SHADOWS, SHADOWS, ID_OFF, ID_HIGH, ID_MEDIUM, ID_LOW]);
	assert_eq!(row(mem, 5), [ID_GI, GI, ID_OFF, ID_HIGH, ID_MEDIUM, ID_LOW]);
	assert_eq!(row(mem, 6), [ID_SUNRAYS, SUNRAYS, ID_OFF, ID_HIGH, ID_MEDIUM, ID_LOW]);
	assert_eq!(row(mem, 7), [0; 6]);
	super::super::pcctl::test_gfx_section(mem, 2, &ROWS, GTAB); assert_eq!([1, 2, 3, 4, 5, 6, 7].map(|i| row(mem, i)), [vec![0x7fb9, super::super::pcmrefl::REFL_B, 0x7fbe, 0x7fbe, 0, 0]].into_iter().chain([15, 16, 17, 18].map(|i| ROWS[i].to_vec())).chain([super::super::pcctl::gfx_row(super::super::pcctl::SUPP_ROW, false).to_vec()]).chain([vec![0; 6]]).collect::<Vec<_>>()[..], "section 2 (More effects): Metal reflections, Fur, Fur style, Fire, Smoke, Supporter drawings, then the zero record"); // section 1 (Effects): Water, Waves, Particles, Vegetation, Metal, Volumetric fog, Volumetric clouds; section 3 (Screen): Display mode, Draw distance, Culling, Renderer, HUD
	super::super::pcctl::test_gfx_section(mem, 1, &ROWS, GTAB);
	assert_eq!(row(mem, 0), [0x7f73, gb, 0x7f75, 0x7f75, 0, 0]);
	assert_eq!(row(mem, 1), [ID_WATER, WATER, ID_CLASSIC, ID_HIGH, ID_MEDIUM, ID_LOW]);
	assert_eq!(row(mem, 2), [ID_WAVES, WAVES, ID_ON, ID_OFF, 0, 0]);
	assert_eq!(row(mem, 3), [ID_PARTICLES, PARTICLES, ID_PART_CLASSIC, ID_HIGH, ID_MEDIUM, ID_LOW]);
	assert_eq!(row(mem, 4), [ID_VEGETATION, VEG, ID_OFF, ID_VEG_MODERATE, ID_VEG_LUSH, 0]);
	assert_eq!((row(mem, 5), row(mem, 6), row(mem, 7), row(mem, 8)), (vec![0x7faf, super::super::pcctl::METAL_B, ID_OFF, ID_HIGH, ID_MEDIUM, ID_LOW], vec![ID_FOG, fogopt::FOG, ID_CLASSIC, ID_HIGH, ID_MEDIUM, ID_LOW], vec![ID_CLOUDS, cloudopt::CLOUDS, ID_CLASSIC, ID_HIGH, ID_MEDIUM, ID_LOW], vec![0; 6]));
	super::super::pcctl::test_gfx_section(mem, 3, &ROWS, GTAB);
	assert_eq!(row(mem, 1), [ID_DISPLAY, DISPLAY, ID_WINDOWED, ID_FULLSCREEN, 0, 0]);
	assert_eq!(row(mem, 2), [ID_DRAW, DRAW, ID_MEDIUM, ID_HIGH, ID_LOW, 0]);
	assert_eq!(row(mem, 3), [ID_CULLING, CULL, ID_ON, ID_OFF, 0, 0]);
	let rend = row(mem, 4); assert_eq!((rend[0], rend[2], rend[3], rend[4], rend[5], row(mem, 5) == [0; 6]), (0x7f79, 0x7f7a, 0x7f7b, 0, 0, false)); // Renderer (pcrender.rs): label, menu byte, Vulkan, DirectX 12
	assert_eq!(row(mem, 5), [0x7f9e, gb + 0x1e, 0x7f9f, 0x7f9f, 0, 0], "Frame Generation (pcfgen.rs) follows Renderer");
	assert_eq!(row(mem, 6), [0x7f76, gb + 1, 0x7f77, 0x7f78, 0, 0], "the HUD row closes the Screen page");
	assert_eq!(row(mem, 7), [0; 6]);
	super::super::pcctl::test_gfx_section(mem, 0, &ROWS, GTAB);
	assert_eq!(GROWS.map(|a| mem.rd8(a)), DEFAULT_ROWS, "new player: Classic, the effect rows at High, Windowed, smoothing On, Moderate, culling On, GI Off, waves On, draw distance Medium");
	assert_eq!(DEFAULT_ROWS, [0, 1, 1, 0, 1, 1, 1, 1, 1, 0, 0, 0, 0, 1, 1, 1, 0, 1, 1], "today's menu bytes (culling On = 0, global illumination Off = 0, waves On = 0, draw distance Medium = 0, fog, clouds and fur High = 1, fur style Soft = 0)");
	assert!(!fullscreen());
	assert_eq!(
		graphics(),
		Graphics { lighting: 0, ao: true, shadows: true, water: true, particles: true, sun_rays: true, smoothing: true, veg: 1, culling: true, ao_q: 3, shadows_q: 3, water_q: 3, particles_q: 3, sun_q: 3, gi_q: 0, waves: true, draw: 1 , fog_q: 3, clouds_q: 3, fur_q: 3, fur_long: false }
	);
	// Idempotent; a level reload (fresh overlay data) patches again.
	assert!(!patch_graphics(mem, 4));
	mem.wr32(list + 0x34, 0x1b4b98);
	mem.wr32(text + 0x34, descs);
	mem.wr32(pic + 0x30, pics);
	assert!(patch_graphics(mem, 4));
	assert!(!patch_graphics(mem, 5), "another level's guard");
	// The player picks Enhanced (the retail update cycles the byte): the renderer follows and the file remembers it.
	mem.wr8(LIGHT, 1);
	sync(mem, 4, false, &mut s);
	assert!(graphics().enhanced());
	let o = PcOptions::load(&dirp.join("pc_options.txt"));
	assert_eq!((o.lighting, o.ao, o.shadows), (Some(1), Some(3), Some(3)));
	assert_eq!(o.camera, None, "a Graphics change writes the Graphics keys only");
	// The HUD row (pcctl.rs byte): Original -> the flag and the file follow; Sharp again.
	assert!(hud_sharp_now());
	mem.wr8(gb + 1, 1);
	sync(mem, 4, false, &mut s);
	assert!(!hud_sharp_now());
	assert_eq!(s.opts.hud, Some(false));
	assert!(std::fs::read_to_string(dirp.join("pc_options.txt")).unwrap().contains("hud=original
"));
	mem.wr8(gb + 1, 0);
	sync(mem, 4, false, &mut s);
	assert!(hud_sharp_now());
	assert_eq!(s.opts.hud, Some(true));
	// Water Classic, Sun rays Off: the renderer and the file follow.
	// (High -> Medium -> Low -> Off is three presses; the byte is written 0 each time, the row steps on from its last value.)
	for _ in 0..3 {
		mem.wr8(WATER, 0);
		mem.wr8(SUNRAYS, 0);
		sync(mem, 4, false, &mut s);
	}
	let g = graphics();
	assert!(!g.water && g.particles && !g.sun_rays);
	assert_eq!((g.water_q, g.particles_q, g.sun_q), (0, 3, 0));
	let o = PcOptions::load(&dirp.join("pc_options.txt"));
	assert_eq!((o.water, o.particles, o.sun_rays), (Some(0), Some(3), Some(0)));
	// The four-value rows: the pause page cycles a row +1 mod 4 (Off -> Low -> Medium -> High -> Off); the title's flip (any other
	// byte) steps the row on from its last value too. The renderer's levels and the file follow every press.
	// A press always steps +1 from the last value, whatever the byte now says (a title flip may write 0 from 2).
	for (write, want) in [(2u8, 2u8), (3, 3), (0, 0), (1, 1), (2, 2), (3, 3), (0, 0), (1, 1), (0, 2), (0, 3), (0, 0)] {
		mem.wr8(AO, write);
		sync(mem, 4, false, &mut s);
		assert_eq!((mem.rd8(AO), graphics().ao_q, graphics().ao), (want, swap_level(want), want != 0), "AO byte {write}");
	}
	assert_eq!(PcOptions::load(&dirp.join("pc_options.txt")).ao, Some(0));
	for (row, seq) in [(SHADOWS, [(2u8, 2u8), (2, 2), (2, 2)]), (WATER, [(1, 1), (2, 2), (3, 3)]), (PARTICLES, [(2, 2), (2, 2), (2, 2)]), (SUNRAYS, [(1, 1), (2, 2), (1, 3)])] {
		for (write, want) in seq {
			mem.wr8(row, write);
			sync(mem, 4, false, &mut s);
			assert_eq!(mem.rd8(row), want);
		}
	}
	mem.wr8(WATER, 0);
	sync(mem, 4, false, &mut s);
	assert_eq!(mem.rd8(WATER), 0);
	mem.wr8(WATER, 1);
	sync(mem, 4, false, &mut s);
	let (g, o) = (graphics(), PcOptions::load(&dirp.join("pc_options.txt")));
	assert_eq!((g.shadows_q, g.water_q, g.particles_q, g.sun_q), (2, 3, 2, 1), "byte 1 = High, 2 = Medium, 3 = Low");
	assert_eq!((o.shadows, o.water, o.particles, o.sun_rays), (Some(2), Some(3), Some(2), Some(1)));
	assert!(std::fs::read_to_string(dirp.join("pc_options.txt")).unwrap().contains("shadows=medium\ndisplay=windowed\nwater=high\nparticles=medium\nsunrays=low\n"));
	// The title's rows show the level text of each row.
	assert_eq!([(0, ID_SHADOWS), (1, ID_WATER), (0, ID_SUNRAYS), (0, ID_AO)].map(|(sec, l)| title_value(sec, l)), [Some(ID_MEDIUM), Some(ID_HIGH), Some(ID_LOW), Some(ID_OFF)]);
	// Vegetation: the pause page cycles Moderate -> Lush -> Off -> Moderate; the title's flip (2 -> 0 or 3, 1 -> 0) steps on too.
	for (write, want) in [(2u8, 2u8), (0, 0), (1, 1), (0, 2), (3, 0)] {
		mem.wr8(VEG, write);
		sync(mem, 4, false, &mut s);
		assert_eq!((mem.rd8(VEG), graphics().veg), (want, want), "veg byte {write}");
	}
	assert_eq!(PcOptions::load(&dirp.join("pc_options.txt")).vegetation, Some(0));
	// Culling: byte 0 On (the default), 1 Off; the renderer follows and the file remembers it.
	assert!(graphics().culling);
	mem.wr8(CULL, 1);
	sync(mem, 4, false, &mut s);
	assert!(!graphics().culling);
	assert_eq!(PcOptions::load(&dirp.join("pc_options.txt")).culling, Some(false));
	assert!(std::fs::read_to_string(dirp.join("pc_options.txt")).unwrap().contains("culling=off\n"));
	mem.wr8(CULL, 0);
	sync(mem, 4, false, &mut s);
	assert!(graphics().culling);
	// Global illumination: Off -> High -> Medium -> Low -> Off (bytes 0, 1, 2, 3 = levels 0, 3, 2, 1); the file remembers it.
	assert_eq!(graphics().gi_q, 0);
	for (write, want) in [(1u8, 3u8), (2, 2), (3, 1), (0, 0), (1, 3)] {
		mem.wr8(GI, write);
		sync(mem, 4, false, &mut s);
		assert_eq!((mem.rd8(GI), graphics().gi_q), (write, want), "GI byte {write}");
	}
	assert_eq!(PcOptions::load(&dirp.join("pc_options.txt")).gi, Some(3));
	assert!(std::fs::read_to_string(dirp.join("pc_options.txt")).unwrap().contains("gi=high\n"));
	assert_eq!(title_value(0, ID_GI), Some(ID_HIGH), "Picture: GI is in the first section");
	// Back to Off: every change is one press (High -> Medium -> Low -> Off).
	for b in [2u8, 3, 0] {
		mem.wr8(GI, b);
		sync(mem, 4, false, &mut s);
	}
	assert_eq!(graphics().gi_q, 0);
	// Waves: On (byte 0) by default, Off (1) is remembered.
	assert!(graphics().waves);
	mem.wr8(WAVES, 1);
	sync(mem, 4, false, &mut s);
	assert!(!graphics().waves);
	assert!(std::fs::read_to_string(dirp.join("pc_options.txt")).unwrap().contains("waves=off\n"));
	mem.wr8(WAVES, 0);
	sync(mem, 4, false, &mut s);
	assert!(graphics().waves);
	// Draw distance: Medium (byte 0) by default; the pause page cycles Medium -> High -> Low -> Medium (bytes 0, 1, 2 = levels
	// 1, 2, 0), every change is one press, with either Lighting; the file names the level.
	assert_eq!(graphics().draw_q(), 1);
	for (write, want, level, name) in [(1u8, 1u8, 2u8, "high"), (2, 2, 0, "low"), (0, 0, 1, "medium"), (1, 1, 2, "high")] {
		mem.wr8(DRAW, write);
		sync(mem, 4, false, &mut s);
		assert_eq!((mem.rd8(DRAW), graphics().draw_q()), (want, level), "draw byte {write}");
		assert_eq!(PcOptions::load(&dirp.join("pc_options.txt")).draw, Some(level));
		assert!(std::fs::read_to_string(dirp.join("pc_options.txt")).unwrap().contains(&format!("draw={name}\n")));
	}
	assert_eq!(title_value(3, ID_DRAW), Some(ID_HIGH), "Screen: Draw distance is in the fourth section");
	// The title's flip (High 1 -> 0, Low 2 -> 3 or 0) steps the row on too: High -> Low -> Medium.
	for (write, want) in [(0u8, 2u8), (3, 0)] {
		mem.wr8(DRAW, write);
		sync(mem, 4, false, &mut s);
		assert_eq!(mem.rd8(DRAW), want, "title flip to {write}");
	}
	assert_eq!(graphics().draw_q(), 1);
	// A fresh start reads the remembered level back (bytes 0..2 through `pcopts::draw_byte`).
	assert_eq!(swap_rows(PcOptions::load(&dirp.join("pc_options.txt")).graphics_rows())[12], 0);
	// Display mode Fullscreen: the window follows (`fullscreen`) and the file remembers it; a fresh start reads it back.
	mem.wr8(DISPLAY, 1);
	sync(mem, 4, false, &mut s);
	assert!(fullscreen());
	let o = PcOptions::load(&dirp.join("pc_options.txt"));
	assert_eq!(o.fullscreen, Some(true));
	assert!(std::fs::read_to_string(dirp.join("pc_options.txt")).unwrap().contains("display=fullscreen\n"));
	mem.wr32(BASE, 0);
	FULLSCREEN.store(false, Ordering::Relaxed);
	sync(mem, 4, false, &mut s);
	assert_eq!(mem.rd8(DISPLAY), 1, "fresh RAM takes the remembered display mode");
	assert!(fullscreen());
	let _ = std::fs::remove_dir_all(&dirp);
	GFX.store(pack_gfx(DEFAULT_ROWS), Ordering::Relaxed);
	FULLSCREEN.store(false, Ordering::Relaxed);
}

/// The title's Options list set-up as the PAL boot ELF holds it (0x219ca8, region word 0x15ee90, lists 0x1d4790 / 0x1d47c0) with
/// its Options, Video and Sound pages: the hook pattern matches it, PAL gains Graphics after Language, Video, Sound and USA after
/// Language, Sound; the Graphics page is Video Options' with our items and Sound's value panel; the menu's word survives a
/// re-entry; a page that is not the retail one leaves retail's list.
#[test]
fn title_graphics_page() {
	let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
	let (pc, region, opt, video, sound, hdr, val, vtab) = (0x219ca8, 0x15ee90, 0x1d4708, 0x1d4a38, 0x1d4838, 0x1d4ac0, 0x1d4b40, 0x1d4b18);
	let fresh = |pal: bool| -> Mem {
		let mut m = Mem::new();
		let code = [0x3c02_0016, 0x8c42_ee90, 0x5040_0004, 0x3c02_001d, 0x3c02_001d, 0x1000_0002, 0x2442_4790, 0x2442_47c0, 0xac82_0034, 0x03e0_0008, 0x0000_102d];
		for (k, w) in code.iter().enumerate() {
			m.wr32(pc + 4 * k as u32, *w);
		}
		m.wr32(region, pal as u32);
		for (list, recs) in [(0x1d4790, &[(0x4f2b, 0x1d48c0), (FRONT_VIDEO, video), (FRONT_SOUND, sound)][..]), (0x1d47c0, &[(0x4f2b, 0x1d48c0), (FRONT_SOUND, sound)][..])] {
			for (i, &(id, page)) in recs.iter().enumerate() {
				m.wr32(list + 12 * i as u32, id | 3 << 16);
				m.wr32(list + 12 * i as u32 + 4, page);
			}
		}
		for (k, s) in [0, 1, 0xca, 0xcb, 0xc3].iter().enumerate() {
			m.wr32(video + 4 * k as u32, *s);
		}
		m.wr32(sound + 0xc, 0xd2);
		for (page, id) in [(video, 0x31), (sound, 0x32)] {
			m.wr32(page + 0x38, opt);
			m.wr32(page + 0x3c, id);
		}
		m.wr32(video + 0x40, val);
		for (k, it) in [hdr, 0x1d4a00, 0x1d4a10, val].iter().enumerate() {
			m.wr32(video + 0x44 + 4 * k as u32, *it);
		}
		m.wr32(hdr + 0x34, FRONT_VIDEO_HDR);
		m.wr32(val, 0x1234);
		m.wr32(val + 0x34, vtab);
		m.wr32(val + 0x38, 1);
		m.wr32(vtab, FRONT_VIDEO_ROW);
		m
	};
	let code_at = |m: &mut Mem| TITLE_CODE.iter().enumerate().all(|(k, &(v, mask))| m.rd32(pc + 4 * k as u32) & mask == v);
	let ids = |m: &mut Mem| -> Vec<u32> { (0..5).map(|i| m.rd32(TRECS + 12 * i)).collect() };
	let dirp = scratch("title");
	let mut s = St { opts: PcOptions::default(), path: Some(dirp.join("pc_options.txt")), last: None, glast: None, lang_seen: None, warned: false };
	let item = 0x1d47e8;
	let mut m = fresh(true);
	assert!(code_at(&mut m));
	assert_eq!(build_title(&mut m, pc, item, &mut s), Some(9));
	assert_eq!((m.rd32(item + 0x34), m.rd32(BASE)), (TRECS, MAGIC));
	assert_eq!(ids(&mut m), [0x34f2b, 0x34f21, 0x34f22, ID_GRAPHICS | 3 << 16, 0]);
	assert_eq!((m.rd32(TRECS + 4), m.rd32(TRECS + 16), m.rd32(TRECS + 28), m.rd32(TRECS + 40)), (0x1d48c0, video, sound, TGPAGE));
	// The page: Video's sequences with Sound's value panel, parent Options, id, current item and items ours.
	let seqs: Vec<u32> = (0..6).map(|k| m.rd32(TGPAGE + 4 * k)).collect();
	assert_eq!(seqs, [0, 1, 0xca, 0xd2, 0xc3, 0]);
	assert_eq!((m.rd32(TGPAGE + 0x38), m.rd32(TGPAGE + 0x3c), m.rd32(TGPAGE + 0x40)), (opt, 0x31, TGVAL));
	let items: Vec<u32> = (0..5).map(|k| m.rd32(TGPAGE + 0x44 + 4 * k)).collect();
	assert_eq!(items, [TGHDR, 0x1d4a00, 0x1d4a10, TGVAL, 0]);
	assert_eq!((m.rd32(TGHDR + 0x34), m.rd32(TGVAL), m.rd32(TGVAL + 0x34), m.rd32(TGVAL + 0x38)), (ID_GRAPHICS_HDR, 0x1234, TGTAB, 0));
	let row = |m: &mut Mem, i: u32| -> Vec<u32> { (0..5).map(|k| m.rd32(TGTAB + 20 * i + 4 * k)).collect() };
	assert_eq!(row(&mut m, 0), [crate::retail::pcctl::ID_PAGE, titlegfx::STEP, crate::retail::pcctl::ID_SELG, crate::retail::pcctl::ID_SELG, 0]);
	for (k, &i) in crate::retail::pcctl::gfx_section(0).iter().enumerate() {
		let r = crate::retail::pcctl::gfx_row(i, false);
		assert_eq!(row(&mut m, 1 + k as u32), [r[0], r[1], r[2], r[3], 0], "row {i}: the title's value item flips between the first two values");
	}
	assert_eq!(row(&mut m, 1 + crate::retail::pcctl::gfx_section(0).len() as u32), [0; 5]);
	// Re-entry: the list's runtime word stays, the page is rebuilt (the cursor back on the first row).
	m.wr32(TRECS + 8, 0x77);
	m.wr32(TGVAL + 0x38, 3);
	assert_eq!(build_title(&mut m, pc, item, &mut s), Some(9));
	assert_eq!((m.rd32(TRECS + 8), m.rd32(TGVAL + 0x38)), (0x77, 0));

	// USA (region word 0): Language, Sound, Graphics.
	let mut m = fresh(false);
	assert_eq!(build_title(&mut m, pc, item, &mut s), Some(8));
	assert_eq!(ids(&mut m), [0x34f2b, 0x34f22, ID_GRAPHICS | 3 << 16, 0, 0]);
	assert_eq!(m.rd32(TGPAGE + 0xc), 0xd2);

	// Not the retail Video page (header text), a fourth row, or a row that is not a page: retail's list stays.
	for bad in 0..3 {
		let mut m = fresh(true);
		match bad {
			0 => m.wr32(hdr + 0x34, 0x4f3b),
			1 => m.wr32(0x1d4790 + 36, 0x34f2c),
			_ => m.wr32(0x1d4790, 0x14f2b),
		}
		m.wr32(item + 0x34, 0x1d4790);
		assert_eq!(build_title(&mut m, pc, item, &mut s), None, "case {bad}");
		assert_eq!((m.rd32(item + 0x34), m.rd32(TRECS)), (0x1d4790, 0), "case {bad}");
	}
	let _ = std::fs::remove_dir_all(&dirp);
	GFX.store(pack_gfx(DEFAULT_ROWS), Ordering::Relaxed);
	FULLSCREEN.store(false, Ordering::Relaxed);
}
