//! [PC] Shared, live player setting for Surface detail (viewer/detailfx: a fine grain and bump relief on world surfaces, both games;
//! rac-rs2#10, build 104). Level 0 = Off (the retail picture, no cost), 1 Detail (grain only), 2 Detail + Bump (default).
//! `RAC_SURFDETAIL=off|detail|bump|0..2` overrides the setting (tests and pictures). The player's key is `surfdetail=` in
//! pc_options.txt (an extra key: the launcher writes it, the Graphics rows of both games set it through `set_from_ui`); no key = Bump.
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

static LEVEL: AtomicU8 = AtomicU8::new(MAX);

/// The highest level (Detail + Bump).
pub const MAX: u8 = 2;

/// The options-file key.
pub const KEY: &str = "surfdetail";

/// The value names in the options file, by level.
pub const NAMES: [&str; 3] = ["off", "detail", "bump"];

/// Sets the player's level (values above `MAX` count as Detail + Bump).
pub fn set(level: u8) {
	LEVEL.store(level.min(MAX), Ordering::Relaxed);
}

/// A level name (`off`, `detail`, `bump`, `0`..`2`; case and spaces ignored) as a level; None when it is not one.
pub fn parse(s: &str) -> Option<u8> {
	let v = s.trim().to_ascii_lowercase();
	match v.as_str() {
		"off" | "0" => Some(0),
		"detail" | "1" => Some(1),
		"bump" | "2" | "on" => Some(2),
		_ => None,
	}
}

fn env() -> Option<u8> {
	static E: OnceLock<Option<u8>> = OnceLock::new();
	*E.get_or_init(|| std::env::var("RAC_SURFDETAIL").ok().and_then(|v| parse(&v)))
}

/// The level in force: `RAC_SURFDETAIL` when set, else the player's setting.
pub fn level() -> u8 {
	env().unwrap_or_else(|| LEVEL.load(Ordering::Relaxed))
}

/// The player's setting (the menu row shows it; `RAC_SURFDETAIL` only changes what the renderer uses).
pub fn setting() -> u8 {
	LEVEL.load(Ordering::Relaxed)
}

/// The level the options file asks for (no key or an unknown value = Detail + Bump).
pub fn from_opts(o: &crate::pcopts::PcOptions) -> u8 {
	o.extra_get(KEY).and_then(parse).unwrap_or(MAX)
}

/// Startup: the level from the options file.
pub fn init(o: &crate::pcopts::PcOptions) {
	set(from_opts(o));
}

/// A menu row set the level: applied at once and written into `o`. True = the file changed (the caller saves).
pub fn set_from_ui(o: &mut crate::pcopts::PcOptions, v: i32) -> bool {
	let l = v.clamp(0, MAX as i32) as u8;
	set(l);
	let name = NAMES[l as usize];
	if o.extra_get(KEY) == Some(name) {
		return false;
	}
	o.extra_set(KEY, Some(name.to_string()));
	true
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn names_parse_default_bump_and_round_trip() {
		assert_eq!((parse("off"), parse("Detail"), parse(" 2 "), parse("BUMP"), parse("x")), (Some(0), Some(1), Some(2), Some(2), None));
		let mut o = crate::pcopts::PcOptions::parse("");
		assert_eq!(from_opts(&o), 2, "no key = Detail + Bump");
		assert!(set_from_ui(&mut o, 1), "Detail is written");
		assert_eq!((o.extra_get(KEY), setting()), (Some("detail"), 1));
		assert!(!set_from_ui(&mut o, 1), "the same value changes nothing");
		assert!(o.to_text().contains("surfdetail=detail"), "the key reaches the file: {}", o.to_text());
		let back = crate::pcopts::PcOptions::parse(&o.to_text());
		assert_eq!(from_opts(&back), 1);
		assert_eq!(from_opts(&crate::pcopts::PcOptions::parse("surfdetail=bogus\n")), 2, "an unknown value = Detail + Bump");
		set_from_ui(&mut o, 9);
		assert_eq!(setting(), MAX, "clamped");
	}
}
