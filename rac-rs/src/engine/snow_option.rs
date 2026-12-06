//! [PC] Shared, live player setting for Snow & sand (viewer/groundfx: footprints and kicked-up puffs on the pack's snow and sand
//! terrain, `Pack::ground`). Level 0 = Off (today's picture, no cost), 1 Low, 2 Medium, 3 High (default). `RAC_SNOW=off|low|medium|
//! high|0..3` overrides the setting (tests and the picture pass). The player's key is `snow=` in pc_options.txt (an extra key: the
//! launcher writes it, the modern menus of both games set it through `set_from_ui`); no key = High.
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

static LEVEL: AtomicU8 = AtomicU8::new(MAX);

/// The highest level (High).
pub const MAX: u8 = 3;

/// The options-file key.
pub const KEY: &str = "snow";

/// Sets the player's level (values above `MAX` count as High).
pub fn set(level: u8) {
	LEVEL.store(level.min(MAX), Ordering::Relaxed);
}

/// A level name (`off`, `low`, `medium`, `high`, `0`..`3`) as a level; None when it is not one.
pub fn parse(s: &str) -> Option<u8> {
	crate::smoke_option::parse(s)
}

fn env() -> Option<u8> {
	static E: OnceLock<Option<u8>> = OnceLock::new();
	*E.get_or_init(|| std::env::var("RAC_SNOW").ok().and_then(|v| parse(&v)))
}

/// The level in force: `RAC_SNOW` when set, else the player's setting.
pub fn level() -> u8 {
	env().unwrap_or_else(|| LEVEL.load(Ordering::Relaxed))
}

/// The player's setting (the menu row shows it; `RAC_SNOW` only changes what the renderer uses).
pub fn setting() -> u8 {
	LEVEL.load(Ordering::Relaxed)
}

/// The level the options file asks for (no key or an unknown value = High).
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
	let name = crate::pcopts::LEVELS[l as usize];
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
	fn names_parse_default_high_and_round_trip() {
		assert_eq!((parse("off"), parse("Low"), parse(" 2 "), parse("HIGH"), parse("x")), (Some(0), Some(1), Some(2), Some(3), None));
		let mut o = crate::pcopts::PcOptions::parse("");
		assert_eq!(from_opts(&o), 3, "no key = High");
		assert!(set_from_ui(&mut o, 1), "Low is written");
		assert_eq!((o.extra_get(KEY), setting()), (Some("low"), 1));
		assert!(!set_from_ui(&mut o, 1), "the same value changes nothing");
		assert!(o.to_text().contains("snow=low"), "the key reaches the file: {}", o.to_text());
		let back = crate::pcopts::PcOptions::parse(&o.to_text());
		assert_eq!(from_opts(&back), 1);
		assert_eq!(from_opts(&crate::pcopts::PcOptions::parse("snow=bogus\n")), 3, "an unknown value = High");
		set_from_ui(&mut o, 9);
		assert_eq!(setting(), MAX, "clamped");
	}
}
