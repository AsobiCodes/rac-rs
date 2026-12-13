//! [PC] [b126 O] Shared, live player setting "Weapon effects" (Graphics page, both games): Enhanced = the weapon-effect kit
//! (viewer/wfx) draws the pack's rows (default since b133 WD: the test builds show the looks; the release default is decided with the user), Original = the kit gets no rows and the game's own weapon effects stay. Key `weaponfx=original|enhanced`
//! in pc_options.txt (an extra key: the launcher writes it, the Graphics rows set it through `set_from_ui`). `RAC_WFX=0|1` overrides it
//! (tests and pictures; the kit's own switch, viewer/wfx/mod.rs `option`).
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

static ENHANCED: AtomicBool = AtomicBool::new(DEFAULT);

/// [b133 WD] The default with no key (or an unknown value): Enhanced for the v0.4 test builds.
pub const DEFAULT: bool = true;

/// The options-file key.
pub const KEY: &str = "weaponfx";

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
	*E.get_or_init(|| std::env::var("RAC_WFX").ok().map(|v| v.trim() != "0"))
}

/// Whether the kit may get rows: `RAC_WFX` when set, else the player's choice.
pub fn enabled() -> bool {
	env().unwrap_or_else(|| ENHANCED.load(Ordering::Relaxed))
}

/// The player's setting as a row value (the menu row shows it; `RAC_WFX` only changes what the renderer uses).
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
		assert!(from_opts(&o), "no key = Enhanced (b133 WD)");
		assert!(set_from_ui(&mut o, 1), "Enhanced is written");
		assert_eq!((o.extra_get(KEY), setting()), (Some("enhanced"), 1));
		assert!(!set_from_ui(&mut o, 1), "the same value changes nothing");
		assert!(o.to_text().contains("weaponfx=enhanced"), "the key reaches the file: {}", o.to_text());
		assert!(from_opts(&crate::pcopts::PcOptions::parse(&o.to_text())));
		assert!(from_opts(&crate::pcopts::PcOptions::parse("weaponfx=bogus\n")), "an unknown value = the default, Enhanced");
		assert!(!from_opts(&crate::pcopts::PcOptions::parse("weaponfx=original\n")), "Original is kept");
		set_from_ui(&mut o, 0);
		assert_eq!((o.extra_get(KEY), setting()), (Some("original"), 0));
	}
}
