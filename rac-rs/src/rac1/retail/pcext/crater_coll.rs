//! [PC] Sand-crater collision of R&C1 (build 88 D4f): the game glue of `rac_formats::coll_drive` (same shape as R&C2's
//! `crater_coll.rs`). Once per field, first in `pcext::pre_field`: the craters the sources made (`ground_src::take_new`, always
//! drained), the switch (`ground_tune` "cratercoll" under the main snow row), the res address (the word that holds the collision
//! tree) found BY CODE, so on any level and disc: the collision lookup function (`LOOK`, 40 words, the same on every level; Veldin
//! PAL 0x1efb50), every `jal` to it, and per call site the nearest `lui $t7 / addiu $t7` pair before it (all sites must agree;
//! Veldin PAL res 0x173e40). Rescanned on a level change or when the function's first words changed under it. The hero's
//! position is the PAL hero record (none on USA: settling is then never held back). Off: no RAM written; a table a savestate
//! carried is restored.

#[allow(unused_imports)]
use crate::retail::disc::va;
use rac_engine::ground_crater::{self, Crater};
use rac_engine::{ground_src, ground_tune, snow_option};
use rac_formats::coll_drive::{Driver, Facts, Picture, Show};
use rac_formats::coll_ram::{self as cr, Dent};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

/// The lookup function's words as (high, low) halves (halves keep every literal out of the disc guard's address range).
const LOOK: [(u16, u16); 40] = [
	(0x9704, 0x0000), (0x9705, 0x0002), (0x0064, 0x1822), (0x0000, 0x0000), (0x0460, 0x0021), (0x00a3, 0x2822), (0x18a0, 0x001f),
	(0x0003, 0x1840), (0x0078, 0x1820), (0x9463, 0x0004), (0x0003, 0x1880), (0x0000, 0x0000), (0x1060, 0x0019), (0x0078, 0x1820),
	(0x9464, 0x0000), (0x9465, 0x0002), (0x0044, 0x1022), (0x0000, 0x0000), (0x0440, 0x0013), (0x00a2, 0x2822), (0x18a0, 0x0011),
	(0x0002, 0x1080), (0x0043, 0x1020), (0x8c42, 0x0004), (0x1040, 0x000d), (0x0058, 0x1020), (0x9444, 0x0000), (0x9445, 0x0002),
	(0x0024, 0x0822), (0x0000, 0x0000), (0x0420, 0x0007), (0x00a1, 0x2822), (0x18a0, 0x0005), (0x0001, 0x0880), (0x0022, 0x0820),
	(0x8c21, 0x0004), (0x03e0, 0x0008), (0x0000, 0x0000), (0x03e0, 0x0008), (0x2001, 0x0000),
];
/// The scanned code range (function, call sites).
const LO: usize = 0x10_0000;
const HI: usize = 0x80_0000;
/// Words scanned back from a call site for the `lui $t7 / addiu $t7, $t7` pair.
const BACK: usize = 400;
/// Fields between two scans while none was found, and how many such scans follow a level change or a table rebuild (the code can
/// change only then; the window covers code that lands after the last rebuild). Then no scan until the next level change / rebuild
/// (RV6-F1: a scan reads the 7 MB twice, 2-5 ms on the `ee` thread, which ran every 0.6 s wherever no res was found).
const RETRY_EVERY: u32 = 30;
const RETRIES: u32 = 10;
/// Recompiled-table builds so far (`code_rebuilt`, from `disc::rebuilt` = every overlay load).
static REBUILDS: AtomicU32 = AtomicU32::new(0);
/// The PAL hero position (strafe.rs `HERO_POS`).
const HERO_POS: u32 = 0x13_f3d0;

#[derive(Default)]
struct St {
	drv: Driver,
	pic: Picture,
	level: Option<u32>,
	/// (entry, res, the entry's first 4 words) of the last scan.
	found: Option<(u32, u32, [u32; 4])>,
	misses: u32,
	/// Timer scans left in this window (`RETRIES` after a level change or a rebuild).
	tries: u32,
	/// `REBUILDS` at the last scan.
	builds: u32,
	/// (entry, res, head) found by code whose res does not hold a collision tree yet: only the tree is checked each field.
	cand: Option<(u32, u32, [u32; 4])>,
	said: Option<String>,
}

/// The oracle rebuilt its recompiled table (an overlay load): the code may have changed, so a missing res is searched again.
pub fn code_rebuilt() {
	REBUILDS.fetch_add(1, Ordering::Relaxed);
}

static ST: Mutex<Option<St>> = Mutex::new(None);

fn w32(ram: &[u8], a: usize) -> Option<u32> {
	Some(u32::from_le_bytes(ram.get(a..a + 4)?.try_into().ok()?))
}

fn head(ram: &[u8], e: u32) -> Option<[u32; 4]> {
	Some([w32(ram, e as usize)?, w32(ram, e as usize + 4)?, w32(ram, e as usize + 8)?, w32(ram, e as usize + 12)?])
}

fn look(i: usize) -> u32 {
	(LOOK[i].0 as u32) << 16 | LOOK[i].1 as u32
}

/// The word-aligned places in `LO..HI` holding `w` (compared as u32 words).
fn places(ram: &[u8], w: u32, mut keep: impl FnMut(usize) -> bool) -> Vec<usize> {
	let hi = HI.min(ram.len() & !3);
	let Some(span) = ram.get(LO..hi) else { return Vec::new() };
	let mut out = Vec::new();
	for (i, c) in span.chunks_exact(4).enumerate() {
		if u32::from_le_bytes([c[0], c[1], c[2], c[3]]) == w && keep(LO + 4 * i) {
			out.push(LO + 4 * i);
		}
	}
	out
}

/// The res address by code: (entry, res) or why not.
pub fn find_res(ram: &[u8]) -> Result<(u32, u32), String> {
	let (entry, res) = find_code(ram)?;
	tree_at(ram, res)?;
	Ok((entry, res))
}

/// `res` holds a collision tree (or the crater region).
fn tree_at(ram: &[u8], res: u32) -> Result<(), String> {
	let tree = w32(ram, (res & 0x01ff_ffff) as usize).ok_or("res out of RAM")?;
	if tree != cr::REGION && !cr::tree_reads(ram, tree) {
		return Err(format!("res {res:#x} holds {tree:#x}, no collision tree"));
	}
	Ok(())
}

/// The lookup function and its res by code alone (the 7 MB scans; no tree check).
fn find_code(ram: &[u8]) -> Result<(u32, u32), String> {
	let entries = places(ram, look(0), |a| (1..LOOK.len()).all(|i| w32(ram, a + 4 * i) == Some(look(i))));
	let [entry] = entries[..] else { return Err(format!("{} lookup functions", entries.len())) };
	let sites = places(ram, 0x0c00_0000 | (entry as u32 >> 2 & 0x03ff_ffff), |_| true);
	let mut res = None;
	for s in &sites {
		let pair = (1..=BACK.min(s / 4)).map(|k| s - 4 * k).find_map(|a| {
			let (hi, lo) = (w32(ram, a)?, w32(ram, a + 4)?);
			(hi >> 16 == 0x3c0f && lo >> 16 == 0x25ef).then(|| (hi << 16).wrapping_add(lo as u16 as i16 as i32 as u32))
		});
		match (pair, res) {
			(None, _) => return Err(format!("call site {s:#x} without its lui / addiu $t7 pair")),
			(Some(p), Some(r)) if p != r => return Err(format!("call sites disagree: {r:#x} / {p:#x}")),
			(p, _) => res = p,
		}
	}
	let res = res.ok_or_else(|| format!("lookup function {entry:#x} without call sites"))?;
	Ok((entry as u32, res))
}

/// The ground offset of `ds` at (x, y): the engine's crater profile (no allocation: the worker calls it per cell vertex).
pub fn profile(ds: &[Dent], x: f32, y: f32) -> f32 {
	let mut c = [Crater { at: [0.0; 3], r: 0.0, d: 0.0 }; cr::MAX];
	for (o, d) in c.iter_mut().zip(ds) {
		*o = Crater { at: d.at, r: d.r, d: d.d };
	}
	ground_crater::dz(&c[..ds.len().min(cr::MAX)], x, y)
}

/// (entry, res) of this level: kept while the entry's head words stay, else scanned: at a level change or a table rebuild, then
/// every `RETRY_EVERY` fields for `RETRIES` scans while none. Code found whose res holds no tree yet: only the tree is checked, each
/// field, until a table rebuild (`builds` = `REBUILDS` now; a parameter so the tests drive it, b104 review m3).
fn entry_res(st: &mut St, ram: &[u8], level: u32, builds: u32) -> Option<(u32, u32)> {
	if st.level == Some(level) {
		match st.found {
			Some((e, r, h)) if head(ram, e) == Some(h) => return Some((e, r)),
			Some(_) => (st.found, st.tries) = (None, RETRIES),
			None => match st.cand.take() {
				// A rebuild since the scan drops it (b104 review m2): a res taken from a mixed old / new load is searched again.
				Some((e, r, h)) if head(ram, e) == Some(h) && st.builds == builds => {
					if let Err(why) = tree_at(ram, r) {
						st.cand = Some((e, r, h));
						// At most one line per `RETRY_EVERY` fields while the word at the res changes (the scan said the first).
						st.misses = st.misses.wrapping_add(1);
						if st.misses % RETRY_EVERY == 0 {
							say(st, why);
						}
						return None;
					}
					return Some(take(st, e, r, h));
				}
				Some(_) => st.tries = RETRIES,
				None if st.builds != builds => st.tries = RETRIES,
				None => {
					st.misses = st.misses.wrapping_add(1);
					if st.misses % RETRY_EVERY != 0 || st.tries == 0 {
						return None;
					}
					st.tries -= 1;
				}
			},
		}
	} else {
		// A new level: the old level's (entry, res) never carries over (RV2b-B1).
		(st.found, st.cand, st.tries) = (None, None, RETRIES);
	}
	(st.level, st.misses, st.builds) = (Some(level), 0, builds);
	match find_code(ram) {
		Ok((e, r)) => match (head(ram, e), tree_at(ram, r)) {
			(Some(h), Ok(())) => {
				take(st, e, r, h);
			}
			(h, Err(why)) => {
				st.cand = h.map(|h| (e, r, h));
				say(st, why);
			}
			(None, Ok(())) => {}
		},
		Err(why) => say(st, why),
	}
	st.found.map(|(e, r, _)| (e, r))
}

/// Keep (entry, res) found.
fn take(st: &mut St, e: u32, r: u32, h: [u32; 4]) -> (u32, u32) {
	(st.found, st.cand) = (Some((e, r, h)), None);
	let usa = crate::retail::disc::usa();
	eprintln!("rac1 crater coll: lookup {e:#x}, res {r:#x}{}", if usa { " (USA: no hero position, settling never held back)" } else { "" });
	(e, r)
}

/// Log why no res, once per distinct reason.
fn say(st: &mut St, why: String) {
	let line = if crate::retail::disc::usa() { format!("USA: off ({why})") } else { why };
	if st.said.as_deref() != Some(&line) {
		eprintln!("rac1 crater coll: no res: {line}");
		st.said = Some(line);
	}
}

/// One game field (first line of `pcext::pre_field`).
pub fn field(m: &mut ee_oracle::Machine) {
	let new: Vec<Dent> = ground_src::take_new().into_iter().map(|c| Dent { at: c.at, r: c.r, d: c.d }).collect();
	let tune = ground_tune::get();
	let active = tune.crater_coll_active(snow_option::level());
	let level = m.level();
	let usa = crate::retail::disc::usa();
	let hero = (!usa).then(|| [m.rdf(va(HERO_POS)), m.rdf(va(HERO_POS) + 4), m.rdf(va(HERO_POS) + 8)]).filter(|h| h.iter().all(|v| v.is_finite()));
	let Ok(mut g) = ST.lock() else { return };
	let st = g.get_or_insert_with(St::default);
	let ram = &mut m.cpu.mem.ram[..];
	let found = if active { entry_res(st, ram, level, REBUILDS.load(Ordering::Relaxed)) } else { None };
	let key = found.map_or(0, |(e, _)| e) ^ level.rotate_left(25);
	let fields_per_s = 1.0 / rac_engine::field::field_dt().max(1e-3);
	let k = Facts { active, key, res: found.map(|(_, r)| r), hero, fields_per_s, settle_s: tune.crater_settle_s as f32 };
	let mut out = st.drv.field(ram, &k, new, profile);
	match st.pic.show(key, &mut out) {
		Show::Same => {}
		Show::Clear => ground_src::clear_live(),
		Show::Set(l) => ground_src::set_live(&l.iter().map(|d| Crater { at: d.at, r: d.r, d: d.d }).collect::<Vec<_>>()),
	}
	for l in &out.lines {
		eprintln!("rac1 crater coll: {l}");
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// RV6-F1 / RV2b-B1: with no res in RAM the scans stop after the `RETRIES` window, a rebuild or a level change opens a new
	/// window, and a level change drops the old level's (entry, res).
	#[test]
	fn crater_coll_scan_window() {
		// The build count is the test's own (b104 review m3: the process-global `REBUILDS` is bumped by tests running in parallel).
		let ram = vec![0u8; HI];
		let mut st = St::default();
		assert_eq!(entry_res(&mut st, &ram, 3, 7), None);
		assert_eq!((st.tries, st.misses), (RETRIES, 0));
		for _ in 0..RETRY_EVERY * RETRIES {
			assert_eq!(entry_res(&mut st, &ram, 3, 7), None);
		}
		assert_eq!(st.tries, 0, "window used up");
		for _ in 0..RETRY_EVERY * 3 {
			entry_res(&mut st, &ram, 3, 7);
		}
		assert_eq!(st.tries, 0, "no timer scan after the window");
		entry_res(&mut st, &ram, 3, 8);
		assert_eq!((st.tries, st.misses, st.builds), (RETRIES, 0, 8), "a rebuild scans at once");
		st.found = Some((0x1e_fb50, 0x17_3e40, [0; 4]));
		assert_eq!(entry_res(&mut st, &ram, 4, 8), None, "a new level never keeps the old res");
		assert_eq!(st.found, None);
	}

	/// b104 review m2: a candidate (code found, no tree at its res) is dropped at a table rebuild and searched again, and its
	/// per-field tree check logs at most one line per `RETRY_EVERY` fields however the word at the res changes.
	#[test]
	fn crater_coll_cand_rescans_after_a_rebuild() {
		fn put(ram: &mut [u8], a: usize, w: u32) {
			ram[a..a + 4].copy_from_slice(&w.to_le_bytes());
		}
		let mut ram = vec![0u8; HI];
		let (entry, site) = (0x20_0000usize, 0x21_0000usize);
		for i in 0..LOOK.len() {
			put(&mut ram, entry + 4 * i, look(i));
		}
		put(&mut ram, site, 0x0c00_0000 | (entry as u32 >> 2));
		let res_pair = |ram: &mut [u8], res: u32| {
			put(ram, site - 8, 0x3c0f_0000 | res >> 16);
			put(ram, site - 4, 0x25ef_0000 | (res & 0xffff));
		};
		// A word past the 8 MB test RAM: no collision tree.
		let (r1, r2, no_tree) = (0x17_3e40u32, 0x18_1000u32, 0x0100_0000u32);
		res_pair(&mut ram[..], r1);
		put(&mut ram, r1 as usize, no_tree);
		put(&mut ram, r2 as usize, no_tree);
		let mut st = St::default();
		assert_eq!(entry_res(&mut st, &ram, 3, 1), None);
		assert_eq!(st.cand.map(|(e, r, _)| (e, r)), Some((entry as u32, r1)));
		// The code now points elsewhere: without a rebuild only the candidate's tree is checked.
		res_pair(&mut ram[..], r2);
		let mut lines = 0;
		for n in 0..RETRY_EVERY * 2 {
			put(&mut ram, r1 as usize, no_tree + 4 * n);
			let said = st.said.clone();
			assert_eq!(entry_res(&mut st, &ram, 3, 1), None);
			lines += usize::from(st.said != said);
		}
		assert_eq!(st.cand.map(|(_, r, _)| r), Some(r1), "no rescan without a rebuild");
		assert!(lines <= 2, "{lines} log lines in {} fields", RETRY_EVERY * 2);
		// A rebuild: searched again, the new res taken once it holds a tree (zeroed RAM reads as an empty tree).
		assert_eq!(entry_res(&mut st, &ram, 3, 2), None);
		assert_eq!((st.cand.map(|(_, r, _)| r), st.builds), (Some(r2), 2));
		put(&mut ram, r2 as usize, 0x10);
		assert_eq!(entry_res(&mut st, &ram, 3, 2), Some((entry as u32, r2)));
	}

	#[test]
	fn crater_coll_engine_profile_pinned() {
		let pin = [(0.0, -0.624), (0.6, -0.23293073), (1.1, 0.042820144), (2.3, 0.025853323), (3.0, -0.416), (3.38, -0.1713544)];
		let cs = [Crater { at: [0.0; 3], r: 1.2, d: 0.624 }, Crater { at: [3.0, 0.0, 0.0], r: 0.8, d: 0.416 }];
		let ds: Vec<Dent> = cs.iter().map(|c| Dent { at: c.at, r: c.r, d: c.d }).collect();
		for (x, want) in pin {
			assert!((ground_crater::dz(&cs, x, 0.0) - want).abs() <= 2e-5, "engine dz({x})");
			assert!((profile(&ds, x, 0.0) - want).abs() <= 2e-5, "pack profile({x})");
		}
	}

	/// Veldin PAL (fg1/0_0001): lookup 0x1efb50, res 0x173e40 holding the tree 0x906800.
	#[test]
	fn crater_coll_finds_veldin_res() {
		let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
		let ram = ["../oracle", "../../oracle"].iter().find_map(|o| std::fs::read(base.join(o).join("states/fg1/0_0001/eeMemory.bin")).ok());
		let Some(ram) = ram.filter(|r| r.len() >= 0x200_0000) else {
			eprintln!("skipped: savestate oracle/states/fg1/0_0001 not found");
			return;
		};
		assert_eq!(find_res(&ram), Ok((0x1e_fb50, 0x17_3e40)));
		assert_eq!(w32(&ram, 0x17_3e40), Some(0x90_6800));
		assert!(find_res(&vec![0u8; 0x200_0000]).is_err());
	}

	/// The Aridia crater of the D2h proof (fg1/2_0091, r 2 at the standing hero), built offline: before D4g the hero's cell held 375
	/// faces and the game (which reads the face count's low byte, `cc::MAX_FACES`) tested 119 of them, so the hero fell through. Every
	/// rebuilt cell must keep the limit and the bowl floor must be under the hero.
	#[test]
	fn crater_coll_aridia_cells_fit() {
		use rac_formats::{coll_cells as cc, coll_dent as cd, coll_job as cj};
		let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
		let ram = ["../oracle", "../../oracle"].iter().find_map(|o| std::fs::read(base.join(o).join("states/fg1/2_0091/eeMemory.bin")).ok());
		let Some(ram) = ram.filter(|r| r.len() >= 0x200_0000) else {
			eprintln!("skipped: savestate oracle/states/fg1/2_0091 not found");
			return;
		};
		let (_, res) = find_res(&ram).expect("res");
		let tree = w32(&ram, (res & 0x01ff_ffff) as usize).expect("tree") as usize;
		let len = cj::tree_len(&ram[tree..]).expect("tree len");
		let e = cr::Entry { at: [210.39, 170.09, 25.38], r: 2.0, full: 0.4, age: 0, applied: 0.4, kind: 0 };
		let out = cj::build_list(&ram[tree..tree + len], tree as u32, vec![e], 1, profile);
		eprintln!("cells {} dropped {} err {:?} region {}", out.cells, out.dropped, out.err, out.region.len());
		let mut m = ram.clone();
		cr::install(&mut m, tree as u32, &out.region);
		let idx = cc::read_index(&m[cr::REGION as usize..]).expect("index");
		for (i, w) in idx {
			let a = cr::REGION as usize + (w >> 8) as usize;
			if a >= cr::END as usize {
				continue;
			}
			let c = cc::Cell::decode(&m[a..]).expect("cell");
			eprintln!("cell {i:?}: vc {} fc {} qc {} qwc {} word {:#x}", c.verts.len(), c.faces.len(), c.quads(), c.qwc(), w & 0xff);
			assert!(c.faces.len() <= cc::MAX_FACES && c.qwc() == (w & 0xff) as usize, "{i:?}");
		}
		assert_eq!((out.cells > 0, out.dropped), (true, 0));
		let z = cd::probe_down(&m, 0, cr::REGION, 210.39, 170.09, 26.0, 23.0).map(|p| p.0);
		eprintln!("bowl floor under the hero: {z:?}");
		assert!(z.is_some_and(|z| (z - 24.98).abs() < 0.03), "{z:?}");
	}
}
