//! Japan's title route to the PC pages (`jp_route`, `build_title_on` with `jp`): the JP disc's own front-end records
//! (scope 19 = the boot ELF and 20 = frontbin hold the same words; scratch_jp rc1\tools\jpimg.py).

use super::tests::SERIAL;
use super::*;

const ROOT: u32 = 0x1d4748;
const OPTIONS: u32 = 0x1d4908;
const SOUND: u32 = 0x1d4a38;
const VIDEO: u32 = 0x1d4c38;
const LANGUAGE: u32 = 0x1d4ac0;
const REC: u32 = 0x1d4800;

fn route() -> JpRoute {
	JpRoute { rec: REC, root: ROOT, options: OPTIONS, sound: SOUND }
}

/// The JP page words `jp_route` reads, as the disc holds them: root (parent 0, id 0x2e), the hidden Options page (parent root,
/// id 0x2f), Sound (sequences 0xd8..0xda, parent root, id 0x20), Video (parent Options, id 0x31), the root's third record.
fn jp_disc() -> Mem {
	let mut m = Mem::new();
	for (page, seqs, parent, id) in [(ROOT, [0x10, 0x11, 0x12], 0, 0x2e), (OPTIONS, [0xbe, 0xbf, 0xc0], ROOT, 0x2f), (SOUND, [0xd8, 0xd9, 0xda], ROOT, 0x20), (VIDEO, [0xca, 0xcb, 0xc3], OPTIONS, 0x31), (LANGUAGE, [0xc1, 0xc2, 0xc3], OPTIONS, 0x30)] {
		m.wr32(page + 4, 1);
		for (k, s) in seqs.iter().enumerate() {
			m.wr32(page + 8 + 4 * k as u32, *s);
		}
		m.wr32(page + 0x38, parent);
		m.wr32(page + 0x3c, id);
	}
	m.wr32(REC, 0x34f22);
	m.wr32(REC + 4, SOUND);
	m.wr32(REC + 8, 0x77);
	m
}

/// The PAL addresses `JpRoute::of_disc` maps are JP + 0x200 in both front-end scopes (the disc's records above).
#[test]
fn jp_route_addresses() {
	use crate::retail::disc::map_in;
	use crate::retail::disc_map_jp::{BOOTOV, FRONT};
	use crate::retail::menu_model::addrs::{P_OPTIONS, P_ROOT, P_SOUND};
	for (pal, jp) in [(0x1d4600, REC), (P_ROOT, ROOT), (P_OPTIONS[0], OPTIONS), (P_SOUND, SOUND)] {
		assert_eq!(map_in(FRONT, pal).0, jp, "FRONT {pal:#x}");
		assert_eq!(map_in(BOOTOV, pal).0, jp, "BOOTOV {pal:#x}");
	}
}

/// The root's third record opens Options with the disc's Options text (JP numbers 0x4ee7 as PAL), Sound becomes Options' child
/// with PAL's sequences, the record's runtime word stays; a second call (frontbin after Quit Game, or the same RAM) is a no-op;
/// data that is neither retail JP nor the route is left alone.
#[test]
fn jp_route_gives_the_root_options() {
	assert_eq!(crate::retail::text_ids_jp::to_jp(ID_TITLE_OPTIONS), Some(0x4ee7));
	let mut m = jp_disc();
	assert!(jp_route(&mut m, route()));
	assert_eq!((m.rd32(REC), m.rd32(REC + 4), m.rd32(REC + 8)), (0x34ee7, OPTIONS, 0x77));
	assert_eq!(m.rd32(SOUND + 0x38), OPTIONS);
	assert_eq!((m.rd32(SOUND + 8), m.rd32(SOUND + 0xc), m.rd32(SOUND + 0x10)), (0xca, 0xd2, 0xd7));
	assert!(jp_route(&mut m, route()), "set already");
	assert_eq!((m.rd32(REC), m.rd32(REC + 4), m.rd32(SOUND + 0x38)), (0x34ee7, OPTIONS, OPTIONS));
	for bad in 0..4 {
		let mut m = jp_disc();
		match bad {
			0 => m.wr32(REC, 0x34f21),
			1 => m.wr32(OPTIONS + 0x38, 0),
			2 => m.wr32(OPTIONS + 0x3c, 0x30),
			_ => m.wr32(SOUND + 0x38, OPTIONS),
		}
		let before: Vec<u32> = [REC, REC + 4, SOUND + 0xc, SOUND + 0x38].iter().map(|&a| m.rd32(a)).collect();
		assert!(!jp_route(&mut m, route()), "case {bad}");
		let after: Vec<u32> = [REC, REC + 4, SOUND + 0xc, SOUND + 0x38].iter().map(|&a| m.rd32(a)).collect();
		assert_eq!(before, after, "case {bad}");
	}
}

/// The JP list set-up (0x21bff0: region word 0x15ef90 = 0, lists 0x1d4990 / 0x1d49c0 with JP's raw ids: Language 0x4f2c, Video
/// header / row 0x4f3b / 0x4f3c = PAL + 1) after `jp_route`: Sound and Graphics, no Language; the value panel plays Sound's 0xd2.
/// Without the route (Sound under root) or read as PAL numbers (`jp` false) retail's list stays.
#[test]
fn jp_title_options_after_the_route() {
	let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
	let (pc, region, hdr, val, vtab, item) = (0x21bff0, 0x15ef90, 0x1d4cc0, 0x1d4d40, 0x1d4d18, 0x1d49e8);
	let fresh = |routed: bool| -> Mem {
		let mut m = jp_disc();
		let code = [0x3c02_0016, 0x8c42_ef90, 0x5040_0004, 0x3c02_001d, 0x3c02_001d, 0x1000_0002, 0x2442_4990, 0x2442_49c0, 0xac82_0034, 0x03e0_0008, 0x0000_102d];
		for (k, w) in code.iter().enumerate() {
			m.wr32(pc + 4 * k as u32, *w);
		}
		m.wr32(region, 0);
		for (list, recs) in [(0x1d4990, &[(0x4f2c, LANGUAGE), (FRONT_VIDEO, VIDEO), (FRONT_SOUND, SOUND)][..]), (0x1d49c0, &[(0x4f2c, LANGUAGE), (FRONT_SOUND, SOUND)][..])] {
			for (i, &(id, page)) in recs.iter().enumerate() {
				m.wr32(list + 12 * i as u32, id | 3 << 16);
				m.wr32(list + 12 * i as u32 + 4, page);
			}
		}
		m.wr32(VIDEO + 0x40, val);
		for (k, it) in [hdr, 0x1d4c00, 0x1d4c10, val].iter().enumerate() {
			m.wr32(VIDEO + 0x44 + 4 * k as u32, *it);
		}
		m.wr32(hdr + 0x34, 0x4f3b);
		m.wr32(val + 0x34, vtab);
		m.wr32(vtab, 0x4f3c);
		if routed {
			assert!(jp_route(&mut m, route()));
		}
		m
	};
	let code_at = |m: &mut Mem| TITLE_CODE.iter().enumerate().all(|(k, &(v, mask))| m.rd32(pc + 4 * k as u32) & mask == v);
	let ids = |m: &mut Mem| -> Vec<u32> { (0..4).map(|i| m.rd32(TRECS + 12 * i)).collect() };
	let dirp = std::env::temp_dir().join(format!("pcext_test_{}_jp_title", std::process::id()));
	let _ = std::fs::remove_dir_all(&dirp);
	let mut s = St { opts: PcOptions::default(), path: Some(dirp.join("pc_options.txt")), last: None, glast: None, lang_seen: None, warned: false };
	let mut m = fresh(true);
	assert!(code_at(&mut m));
	assert_eq!(build_title_on(&mut m, pc, item, &mut s, true), Some(8));
	assert_eq!(m.rd32(item + 0x34), TRECS);
	assert_eq!(ids(&mut m), [0x34f22, ID_GRAPHICS | 3 << 16, 0, 0]);
	assert_eq!((m.rd32(TRECS + 4), m.rd32(TRECS + 16)), (SOUND, TGPAGE));
	assert_eq!((m.rd32(TGPAGE + 8), m.rd32(TGPAGE + 0xc), m.rd32(TGPAGE + 0x10)), (0xca, 0xd2, 0xc3));
	assert_eq!((m.rd32(TGPAGE + 0x38), m.rd32(TGPAGE + 0x3c)), (OPTIONS, 0x31));
	assert_eq!(m.rd32(TGHDR + 0x34), ID_GRAPHICS_HDR);
	for (routed, jp) in [(false, true), (true, false)] {
		let mut m = fresh(routed);
		m.wr32(item + 0x34, 0x1d49c0);
		assert_eq!(build_title_on(&mut m, pc, item, &mut s, jp), None, "routed {routed}, jp {jp}");
		assert_eq!(m.rd32(item + 0x34), 0x1d49c0);
	}
	let _ = std::fs::remove_dir_all(&dirp);
	GFX.store(pack_gfx(DEFAULT_ROWS), Ordering::Relaxed);
	FULLSCREEN.store(false, Ordering::Relaxed);
}

/// `TABLES_JP`: the JP Camera Options records carry the text ids PAL + 1 (0x4fa2 -> 0x4fa3, rc1 out\twincheck.tsv) and the
/// core words + 0x100 (0x15ede0 -> 0x15eee0), as the JP disc holds them in every level (jpimg scopes 0..18). The signature
/// through `to_jp` and the JP core map patches every level; the PC rows' retail On / Off ids come out JP-numbered; the PAL
/// signature does not match JP data.
#[test]
fn camera_rows_of_every_level_jp() {
	use crate::retail::disc::map_in;
	use crate::retail::disc_map_jp::CORE;
	use crate::retail::text_ids_jp::to_jp;
	let tid = |id: u32| to_jp(id).unwrap_or(id);
	let core = |a: u32| map_in(CORE, a).0;
	let sig = sig_with(tid, core);
	assert_eq!(sig, [0x4fa3, 0x15eee0]);
	let recs: [[u32; 6]; 3] = [[0x4fa3, 0x15eee0, 0x4fa6, 0x4fa5, 0, 0], [0x4fa4, 0x15eedc, 0x4fa6, 0x4fa5, 0, 0], [0x5271, 0x15eee4, 0x5270, 0x526f, 0x526e, 0]];
	for (lv, &t) in TABLES_JP.iter().enumerate() {
		let mut mem = Mem::new();
		for (i, r) in recs.iter().enumerate() {
			for (k, w) in r.iter().enumerate() {
				mem.wr32(t + 24 * i as u32 + 4 * k as u32, *w);
			}
		}
		mem.wr32(t + PTR_OFF, t);
		assert!(!patch_rows_on(&mut mem, t, [SIG[0], SIG[1]], |x| x), "level {lv}: PAL signature on JP data");
		assert!(patch_rows_on(&mut mem, t, sig, tid), "level {lv}");
		assert_eq!(mem.rd32(t + PTR_OFF), TAB, "level {lv}");
		let rec = |mem: &mut Mem, i: u32| -> [u32; 6] { std::array::from_fn(|k| mem.rd32(TAB + 24 * i + 4 * k as u32)) };
		assert_eq!(rec(&mut mem, 0), recs[0], "level {lv}: retail records as read");
		assert_eq!(rec(&mut mem, 2)[0], 0x5271, "level {lv}: camera speed keeps retail's JP label");
		assert_eq!(rec(&mut mem, 6), [ID_BUYALL, BUYALL, tid(ID_OFF), tid(ID_ON), 0, 0], "level {lv}: On / Off as JP numbers them");
		assert_eq!((tid(ID_OFF), tid(ID_ON)), (ID_OFF + 1, ID_ON + 1));
	}
}
