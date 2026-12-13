//! The map of the overlay's global data for native mods (`relocate`, `relocate_level`).
//!
//! Mods name a global of a level's program by its address in the format's reference numbering: the NTSC-U disc's level-0 program. Level programs keep their
//! globals at other addresses (every level, and the PAL disc against the USA one), so the game's map (`Game::data_map`; R&C1's
//! rac1/omni_bind/rac1_data.txt, written by tools/make_data_map.py from pairs of
//! copies of the same function in two levels and from the PAL -> USA disc map; addresses only) lists, for each disc and each loaded level, the runs
//! `lo hi delta` of the reference address range that move by `delta`. The executable's globals (below 0x15EF00) do not move and are not in the table.
//! An address outside every run is unmapped: `relocate` says so (and the mod gets 0).

use std::sync::OnceLock;

/// One run: a reference address in `lo..hi` is `address + delta` in the loaded program.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Run {
	pub lo: u32,
	pub hi: u32,
	pub delta: i32,
}

/// [J2E3] The disc a section is for. `Jp` = R&C2's Japanese disc (SCPS-15056): its sections (`jp L`) are written in the USA disc's level-0
/// numbering (the mods are told "ntsc2" there), so a JP answer reverses in the USA sections and looks up in the JP ones (`numbering`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapDisc {
	Pal,
	Usa,
	Jp,
}

impl From<bool> for MapDisc {
	/// The old callers' `usa` flag: false PAL, true USA.
	fn from(usa: bool) -> MapDisc {
		if usa { MapDisc::Usa } else { MapDisc::Pal }
	}
}

impl MapDisc {
	/// The disc whose level-0 program numbers the mods' addresses on this disc (JP: USA's; PAL / USA: their own).
	pub fn numbering(self) -> MapDisc {
		if self == MapDisc::Jp { MapDisc::Usa } else { self }
	}
}

/// The runs of one disc and one loaded level (`level` -1: none loaded, only the head of the overlay data).
#[derive(Debug, Default)]
pub struct DataMap {
	/// [b85] `reference own`: the mods' reference numbering is the running disc's own level-0 program (R&C2), not NTSC-U's (R&C1).
	own_reference: bool,
	/// [OR1] `exe D END` lines: on disc D the executable's globals move too (R&C1 Japan: core data +0x100 / +0x108 / ...), so a reference
	/// address below END (the executable's data end in the reference numbering) is answered by D's sections, which hold the core runs too.
	exe_moves: Vec<(MapDisc, u32)>,
	sections: Vec<(MapDisc, i32, Vec<Run>)>,
}

fn disc_of(t: &str) -> MapDisc {
	match t {
		"usa" => MapDisc::Usa,
		"jp" => MapDisc::Jp,
		_ => MapDisc::Pal,
	}
}

fn num(t: &str) -> Result<i64, String> {
	let r = match t.strip_prefix("0x") {
		Some(h) => i64::from_str_radix(h, 16),
		None => t.parse::<i64>(),
	};
	r.map_err(|_| format!("`{t}` is not a number"))
}

impl DataMap {
	/// Parses the table text: `#` comment lines, section lines `pal L` / `usa L` / `jp L`, run lines `lo hi delta`.
	pub fn parse(text: &str) -> Result<DataMap, String> {
		let mut m = DataMap::default();
		for (n, line) in text.lines().enumerate() {
			let line = line.trim();
			if line.is_empty() || line.starts_with('#') {
				continue;
			}
			if line == "reference own" {
				m.own_reference = true;
				continue;
			}
			let at = |e: String| format!("line {}: {e}", n + 1);
			let f: Vec<&str> = line.split_whitespace().collect();
			match f.as_slice() {
				[disc @ ("pal" | "usa" | "jp"), level] => {
					let l = i32::try_from(num(level).map_err(at)?).map_err(|_| at("bad level".into()))?;
					m.sections.push((disc_of(disc), l, Vec::new()));
				}
				["exe", disc @ ("pal" | "usa" | "jp"), end] => {
					let end = u32::try_from(num(end).map_err(at)?).map_err(|_| at("bad exe end".into()))?;
					m.exe_moves.push((disc_of(disc), end));
				}
				[lo, hi, delta] => {
					let (lo, hi, delta) = (num(lo).map_err(at)?, num(hi).map_err(at)?, num(delta).map_err(at)?);
					let run = Run { lo: u32::try_from(lo).map_err(|_| at("bad lo".into()))?, hi: u32::try_from(hi).map_err(|_| at("bad hi".into()))?, delta: i32::try_from(delta).map_err(|_| at("bad delta".into()))? };
					if run.hi <= run.lo {
						return Err(at("hi is not above lo".into()));
					}
					m.sections.last_mut().ok_or_else(|| at("a run before any `pal L` / `usa L` / `jp L` line".into()))?.2.push(run);
				}
				_ => return Err(at(format!("cannot read `{line}`"))),
			}
		}
		Ok(m)
	}

	/// The address of the global at reference address `addr` in the program of `level` (-1 none) on the PAL (`usa` false) or USA disc.
	/// [b86 O, review b85 A2 m1] The maps are not one-to-one: runs with other deltas land on the same addresses (1039 overlaps in R&C2's
	/// sections, 304 in R&C1's), so two reference globals got one address and one of the answers was a wrong non-zero address. The answer is
	/// given only when every run that holds `addr` gives the same address AND that address goes back to `addr` (`reverse`), else None.
	/// Measured (`b86\o\strict_check.py`): none of the 177 R&C1 addresses in use (binding fields, difficulty / lock-strafe / xbox-icons
	/// globals, `seg_record`) and none of the R&C2 mods' globals change answer; 1.47 MB of R&C1's and 1.15 MB of R&C2's reference space
	/// is refused now instead of answered by the first run.
	pub fn lookup(&self, disc: impl Into<MapDisc>, level: i32, addr: u32) -> Option<u32> {
		let disc = disc.into();
		let (_, _, runs) = self.sections.iter().find(|(u, l, _)| *u == disc && *l == level)?;
		let a = i64::from(addr);
		let mut found: Option<i64> = None;
		for r in runs.iter().filter(|r| (r.lo..r.hi).contains(&addr)) {
			let t = a + i64::from(r.delta);
			if found.is_some_and(|f| f != t) {
				return None;
			}
			found = Some(t);
		}
		let t = u32::try_from(found?).ok()?;
		(self.reverse(disc, level, t) == Some(addr)).then_some(t)
	}

	/// The first run's answer, unchecked (build 85's `lookup`): only for the test that compares the two rules on the addresses mods use.
	pub fn lookup_first(&self, disc: impl Into<MapDisc>, level: i32, addr: u32) -> Option<u32> {
		let disc = disc.into();
		let (_, _, runs) = self.sections.iter().find(|(u, l, _)| *u == disc && *l == level)?;
		let r = runs.iter().find(|r| (r.lo..r.hi).contains(&addr))?;
		Some((i64::from(addr) + i64::from(r.delta)) as u32)
	}

	/// The PAL / USA sections of the map (disc is USA, level): tests walk every one. JP sections: `disc_sections`.
	pub fn sections(&self) -> impl Iterator<Item = (bool, i32)> + '_ {
		self.sections.iter().filter(|(d, _, _)| *d != MapDisc::Jp).map(|(d, l, _)| (*d == MapDisc::Usa, *l))
	}

	/// [J2E3] Every section (disc, level).
	pub fn disc_sections(&self) -> impl Iterator<Item = (MapDisc, i32)> + '_ {
		self.sections.iter().map(|(d, l, _)| (*d, *l))
	}

	/// [b84] The inverse of `lookup`: the reference address of the global that sits at `addr` in the program of `level` on the PAL / USA disc.
	/// [b85] The shifted ranges of different runs can overlap (R&C1's USA sections): the answer is given only when every run that holds
	/// `addr` gives the same reference address, else None (the first match was wrong for relocate_level_data(1, 0x1b00c6)).
	pub fn reverse(&self, disc: impl Into<MapDisc>, level: i32, addr: u32) -> Option<u32> {
		let disc = disc.into();
		let (_, _, runs) = self.sections.iter().find(|(u, l, _)| *u == disc && *l == level)?;
		let a = i64::from(addr);
		let mut found: Option<i64> = None;
		for r in runs.iter().filter(|r| (i64::from(r.lo) + i64::from(r.delta)..i64::from(r.hi) + i64::from(r.delta)).contains(&a)) {
			let reference = a - i64::from(r.delta);
			if found.is_some_and(|f| f != reference) {
				return None;
			}
			found = Some(reference);
		}
		found.map(|f| f as u32)
	}

	/// [b85] True when the reference numbering is the running disc's own level 0 (R&C2); false for NTSC-U's (R&C1).
	pub fn own_reference(&self) -> bool {
		self.own_reference
	}

	/// [OR1] The executable's data end (reference numbering) when the executable's globals move on `disc` (an `exe D END` line): the
	/// caller then answers addresses below it by the map, not unchanged. None = they stay where they are (PAL, USA, R&C2).
	pub fn exe_moves(&self, disc: impl Into<MapDisc>) -> Option<u32> {
		let disc = disc.into();
		self.exe_moves.iter().find(|(d, _)| *d == disc).map(|(_, e)| *e)
	}

	/// Number of runs of a section (tests, the run log).
	pub fn runs(&self, disc: impl Into<MapDisc>, level: i32) -> usize {
		let disc = disc.into();
		self.sections.iter().find(|(u, l, _)| *u == disc && *l == level).map_or(0, |s| s.2.len())
	}
}

/// The game's table built into the exe (`Game::data_map`).
pub fn builtin() -> &'static DataMap {
	static MAP: OnceLock<DataMap> = OnceLock::new();
	MAP.get_or_init(|| DataMap::parse(super::game::get().data_map).unwrap_or_else(|e| {
		eprintln!("omni: {}_data.txt is damaged ({e}); overlay data stays unmapped", super::game::get().id());
		DataMap::default()
	}))
}

#[cfg(test)]
mod tests {
	use super::*;

	/// [J2E3] `jp L` sections parse next to `pal` / `usa` ones; a bool caller still means PAL / USA; JP numbers by USA.
	#[test]
	fn jp_sections_parse_and_stay_apart() {
		let m = DataMap::parse("reference own
pal -1
0x100 0x200 0
usa -1
0x100 0x200 16
jp -1
0x100 0x200 -16
jp 1
0x100 0x200 32
").unwrap();
		assert_eq!((m.lookup(false, -1, 0x150), m.lookup(true, -1, 0x150), m.lookup(MapDisc::Jp, -1, 0x150)), (Some(0x150), Some(0x160), Some(0x140)));
		assert_eq!(m.lookup(MapDisc::Jp, 1, 0x150), Some(0x170));
		assert_eq!(m.reverse(MapDisc::Jp, 1, 0x170), Some(0x150));
		assert_eq!((m.runs(MapDisc::Jp, 1), m.runs(true, 1)), (1, 0));
		assert_eq!(m.sections().count(), 2, "sections() = PAL / USA only");
		assert_eq!(m.disc_sections().count(), 4);
		assert_eq!((MapDisc::from(false), MapDisc::from(true)), (MapDisc::Pal, MapDisc::Usa));
		assert_eq!((MapDisc::Jp.numbering(), MapDisc::Usa.numbering(), MapDisc::Pal.numbering()), (MapDisc::Usa, MapDisc::Usa, MapDisc::Pal));
		assert!(DataMap::parse("jpn 1
").is_err());
	}

	/// [OR1] `exe D END` names the disc whose executable's globals move; the other discs keep them.
	#[test]
	fn exe_line_names_the_disc_whose_core_moves() {
		let m = DataMap::parse("exe jp 0x15ef00
jp 0
0x100 0x200 16
").unwrap();
		assert_eq!((m.exe_moves(MapDisc::Jp), m.exe_moves(false), m.exe_moves(true)), (Some(0x15_EF00), None, None));
		assert_eq!(m.lookup(MapDisc::Jp, 0, 0x150), Some(0x160));
		assert!(DataMap::parse("exe jpn 0x10
").is_err());
		assert!(DataMap::parse("exe jp x
").is_err());
	}
}
