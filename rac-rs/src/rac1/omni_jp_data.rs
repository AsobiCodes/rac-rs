//! [OR1] R&C1 Japan (SCPS-15037 v1.02): the data map of the native (OpenRAC) mods' `relocate_data` / `relocate_level_data`.
//!
//! Native mods are told "ntsc" on Japan as on PAL (engine layout.rs), so they name a global by its NTSC-U level-0 address (the reference
//! numbering of rac1_data.txt). The `jp L` sections are COMPOSED at start-up from two proven maps, nothing new is guessed:
//! - rac1_data.txt's `pal L` runs (reference -> PAL level L; tools/make_data_map.py), then
//! - retail/disc_map_jp.rs (PAL -> JP per scope; rc1/tools/jpmap.py + the ADDR audit), only its kind-0 segments (runs of aligned words
//!   matched on both discs). Kinds 1..4 (gap, extension, tail, ambiguous insertion) are left out: an address there stays unmapped and the
//!   mod gets 0 with a log line, as on PAL for an address outside every run.
//!
//! The executable's own data moves on Japan too (`CORE`: +0x100 / +0x108 / +0x140 / ...), so the map says `exe jp 0x15ef00` and every
//! `jp L` section also holds CORE's kind-0 runs (reference core = PAL core: PAL and USA share it) and the low range below 0x100000 (the
//! kernel / scratch area, where nothing moves: disc.rs `jp_core`). Level -1 (no level loaded) is the boot ELF's overlay head: there only
//! where the boot ELF (`BOOTOV`) and the front end (`FRONT`) agree.

use crate::retail::disc_map::Seg;
use crate::retail::disc_map_jp as jp;
use std::sync::OnceLock;

/// The executable's data end in the reference numbering (PAL / USA `Game::exe_data_end`).
pub const REF_EXE_END: u32 = 0x15_EF00;
/// Below the executable nothing moves on Japan (disc.rs `jp_core`).
const LOW_END: u32 = 0x10_0000;
/// disc_map_jp.rs kind 0: a run of words matched on both discs.
const PROVEN: u8 = 0;

/// A run `[lo, hi)` that moves by `d`.
pub type Span = (u32, u32, i64);

fn proven(segs: &[Seg]) -> Vec<Span> {
	segs.iter().filter(|s| s.kind == PROVEN && s.hi > s.lo).map(|s| (s.lo, s.hi, i64::from(s.d))).collect()
}

/// The parts of `a` and `b` that overlap with the same delta.
fn agree(a: &[Span], b: &[Span]) -> Vec<Span> {
	let mut out = Vec::new();
	for &(lo, hi, d) in a {
		for &(l2, h2, d2) in b {
			let (l, h) = (lo.max(l2), hi.min(h2));
			if l < h && d == d2 {
				out.push((l, h, d));
			}
		}
	}
	out
}

/// The proven PAL -> JP runs of a level's program (`level` 0..18; else the boot ELF's head where the front end agrees), core included.
pub fn scope_runs(level: i32) -> Vec<Span> {
	let mut s = match usize::try_from(level).ok().and_then(|l| jp::LEVELS.get(l)) {
		Some(segs) => proven(segs),
		None => agree(&proven(jp::BOOTOV), &proven(jp::FRONT)),
	};
	s.extend(proven(jp::CORE));
	s
}

/// Reference runs (reference -> PAL: `lo hi delta`) followed by the PAL -> JP runs `segs`: the reference -> JP runs, sorted, adjacent runs
/// of one delta joined.
pub fn compose(runs: &[Span], segs: &[Span]) -> Vec<Span> {
	let mut out: Vec<Span> = Vec::new();
	for &(lo, hi, delta) in runs {
		let (pl, ph) = (i64::from(lo) + delta, i64::from(hi) + delta);
		for &(sl, sh, d) in segs {
			let (l, h) = (pl.max(i64::from(sl)), ph.min(i64::from(sh)));
			if l < h {
				out.push(((l - delta) as u32, (h - delta) as u32, delta + d));
			}
		}
	}
	join(out)
}

fn join(mut v: Vec<Span>) -> Vec<Span> {
	v.sort_unstable();
	let mut out: Vec<Span> = Vec::with_capacity(v.len());
	for r in v {
		match out.last_mut() {
			Some(last) if last.1 == r.0 && last.2 == r.2 => last.1 = r.1,
			_ => out.push(r),
		}
	}
	out
}

fn num(t: &str) -> Option<i64> {
	match t.strip_prefix("0x") {
		Some(h) => i64::from_str_radix(h, 16).ok(),
		None => t.parse().ok(),
	}
}

/// The `pal L` sections of a data-map text: (level, runs).
pub fn pal_sections(text: &str) -> Vec<(i32, Vec<Span>)> {
	let mut out: Vec<(i32, Vec<Span>)> = Vec::new();
	let mut open = false;
	for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
		let f: Vec<&str> = line.split_whitespace().collect();
		match f.as_slice() {
			["pal", l] => {
				open = num(l).and_then(|l| i32::try_from(l).ok()).map(|l| out.push((l, Vec::new()))).is_some();
			}
			[_, _] => open = false,
			[lo, hi, d] if open => {
				if let (Some(lo), Some(hi), Some(d), Some(last)) = (num(lo), num(hi), num(d), out.last_mut()) {
					last.1.push((lo as u32, hi as u32, d));
				}
			}
			_ => {}
		}
	}
	out
}

/// The `exe jp` line and the `jp L` sections for the PAL sections of `text` (rac1_data.txt).
pub fn jp_sections(text: &str) -> String {
	use std::fmt::Write;
	let mut s = String::from("# [OR1] R&C1 Japan (SCPS-15037): composed at start-up by rac1/omni_jp_data.rs from the `pal L` runs above and the\n# proven (kind 0) runs of retail/disc_map_jp.rs; the executable's data moves too (`exe jp`).\n");
	let _ = writeln!(s, "exe jp 0x{REF_EXE_END:x}");
	for (level, runs) in pal_sections(text) {
		let _ = writeln!(s, "jp {level}");
		let mut all = vec![(0, LOW_END, 0)];
		all.extend(proven(jp::CORE).into_iter().filter(|r| r.0 < REF_EXE_END).map(|(lo, hi, d)| (lo, hi.min(REF_EXE_END), d))); // clip, never drop a straddling run (JP4 #5)
		all.extend(compose(&runs, &scope_runs(level)));
		for (lo, hi, d) in join(all) {
			let _ = writeln!(s, "0x{lo:x} 0x{hi:x} {d}");
		}
	}
	s
}

/// R&C1's data map with the Japan sections (the JP `Game::data_map`, omni_bind.rs `game`).
pub fn text() -> &'static str {
	static TEXT: OnceLock<String> = OnceLock::new();
	TEXT.get_or_init(|| {
		let base = crate::omni_bind::DATA_MAP;
		format!("{base}{}{}", if base.ends_with('\n') { "" } else { "\n" }, jp_sections(base))
	})
}
