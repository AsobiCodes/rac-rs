//! [PC] [b133 LV1] Shared, live player setting "Lava" (Graphics page, both games): Enhanced = the lava look of viewer/lavafx (crust
//! plates on molten lava with glowing cracks, the lava's light on the rock round it, embers, smoke wisps; Lighting Enhanced only, the
//! post chain), Original = no lavafx pass: the picture is exactly the one before b133. Key `lavalook=original|enhanced` in
//! pc_options.txt (an extra key: the launcher writes it, the Graphics rows set it through `set_from_ui`); no key = Enhanced.
//! `RAC_LAVALOOK=original|enhanced|0|1` overrides it (tests and pictures).
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

static ENHANCED: AtomicBool = AtomicBool::new(DEFAULT);

/// The default with no key (or an unknown value): Enhanced.
pub const DEFAULT: bool = true;

/// The options-file key.
pub const KEY: &str = "lavalook";

/// The value names in the options file, by row value (0 Original, 1 Enhanced).
pub const NAMES: [&str; 2] = ["original", "enhanced"];

/// Sets the player's choice.
pub fn set(enhanced: bool) {
	ENHANCED.store(enhanced, Ordering::Relaxed);
}

/// A value name (`original`, `enhanced`, `0`, `1`, `off`, `on`; case and spaces ignored); None when it is not one.
pub fn parse(s: &str) -> Option<bool> {
	match s.trim().to_ascii_lowercase().as_str() {
		"original" | "0" | "off" => Some(false),
		"enhanced" | "1" | "on" => Some(true),
		_ => None,
	}
}

fn env() -> Option<bool> {
	static E: OnceLock<Option<bool>> = OnceLock::new();
	*E.get_or_init(|| std::env::var("RAC_LAVALOOK").ok().and_then(|v| parse(&v)))
}

/// The look in force: `RAC_LAVALOOK` when set, else the player's choice.
pub fn enhanced() -> bool {
	env().unwrap_or_else(|| ENHANCED.load(Ordering::Relaxed))
}

/// The player's setting as a row value (the menu row shows it; `RAC_LAVALOOK` only changes what the renderer uses).
pub fn setting() -> i32 {
	ENHANCED.load(Ordering::Relaxed) as i32
}

/// The choice the options file holds (no key or an unknown value = `DEFAULT`, Enhanced).
pub fn from_opts(o: &crate::pcopts::PcOptions) -> bool {
	o.extra_get(KEY).and_then(parse).unwrap_or(DEFAULT)
}

/// Startup: the choice from the options file.
pub fn init(o: &crate::pcopts::PcOptions) {
	crate::ui::live::set_unset(KEY, o.extra_get(KEY).and_then(parse).is_none()); // [b134 EN] no key = a preset does not count this row
	set(from_opts(o));
}

/// A menu row set the choice: applied at once and written into `o`. True = the file changed (the caller saves).
pub fn set_from_ui(o: &mut crate::pcopts::PcOptions, v: i32) -> bool {
	let on = v != 0;
	crate::ui::live::set_unset(KEY, false);
	set(on);
	let name = NAMES[on as usize];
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
	fn names_parse_default_enhanced_and_round_trip() {
		assert_eq!((parse("Original"), parse(" enhanced "), parse("0"), parse("ON"), parse("x")), (Some(false), Some(true), Some(false), Some(true), None));
		let mut o = crate::pcopts::PcOptions::parse("");
		assert!(from_opts(&o), "no key = Enhanced");
		assert!(set_from_ui(&mut o, 0), "Original is written");
		assert_eq!((o.extra_get(KEY), setting()), (Some("original"), 0));
		assert!(!set_from_ui(&mut o, 0), "the same value changes nothing");
		assert!(o.to_text().contains("lavalook=original"), "the key reaches the file: {}", o.to_text());
		assert!(!from_opts(&crate::pcopts::PcOptions::parse(&o.to_text())));
		assert!(from_opts(&crate::pcopts::PcOptions::parse("lavalook=bogus\n")), "an unknown value = Enhanced");
		assert!(set_from_ui(&mut o, 1));
		assert_eq!(setting(), 1);
	}
}
