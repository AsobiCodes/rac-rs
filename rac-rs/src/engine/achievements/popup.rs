//! [PC] The player's switch for the unlock pop-up (pc_options.txt key `achpopup=on|off`, no key = on; both games). Off: the pop-up is not
//! drawn and the queue is dropped (nothing shows later when it is switched on); unlocks are still recorded and listed.
use std::sync::atomic::{AtomicBool, Ordering};

/// The options-file key.
pub const KEY: &str = "achpopup";

static ON: AtomicBool = AtomicBool::new(true);

/// `on` / `1` / `true` = Some(true), `off` / `0` / `false` = Some(false) (case and spaces ignored); None otherwise.
pub fn parse(s: &str) -> Option<bool> {
	match s.trim().to_ascii_lowercase().as_str() {
		"on" | "1" | "true" => Some(true),
		"off" | "0" | "false" => Some(false),
		_ => None,
	}
}

/// The setting the options file asks for (no key or an unknown value = on).
pub fn from_opts(o: &crate::pcopts::PcOptions) -> bool {
	o.extra_get(KEY).and_then(parse).unwrap_or(true)
}

/// Startup: the setting from the options file.
pub fn init(o: &crate::pcopts::PcOptions) {
	ON.store(from_opts(o), Ordering::Relaxed);
}

/// Whether the unlock pop-up may be drawn.
pub fn enabled() -> bool {
	ON.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn key_parses_default_on_and_off_sticks() {
		use crate::pcopts::PcOptions;
		assert_eq!((parse("off"), parse(" ON "), parse("0"), parse("x")), (Some(false), Some(true), Some(false), None));
		assert!(from_opts(&PcOptions::parse("")), "no key = on");
		assert!(from_opts(&PcOptions::parse("achpopup=bogus\n")), "unknown = on");
		assert!(!from_opts(&PcOptions::parse("achpopup=off\n")));
		init(&PcOptions::parse("achpopup=off\n"));
		assert!(!enabled());
		init(&PcOptions::parse(""));
		assert!(enabled());
	}
}
