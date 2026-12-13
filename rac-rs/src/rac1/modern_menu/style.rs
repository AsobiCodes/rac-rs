//! The menu style: Modern (the engine's pages; default when the key is missing), Original ([b87 N] the retail screens, the PC
//! options still on the engine's pages: the Options list's Graphics / Camera rows open them, `door`) or Classic (the retail-style
//! option pages). The player's key is `menustyle=modern|original|classic` in pc_options.txt (`PcOptions::extra_*`);
//! `RAC_MENU_STYLE=classic|original|modern` wins (scripted menu runs pin `classic`, ENV.md). The classic "Menu style" row and the
//! modern one both end in `set_from_ui`.
use rac_engine::pcopts::PcOptions;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::OnceLock;

/// The values (the modern row's order).
pub const MODERN: u8 = 0;
pub const ORIGINAL: u8 = 1;
pub const CLASSIC: u8 = 2;
/// [b100] Modern 1.0 (the old look; launcher only: the key `menustyle=modern1`). Acts as `MODERN` for every `modern()` gate.
pub const MODERN1: u8 = 3;

/// The file's choice (`MODERN` / `ORIGINAL` / `CLASSIC`).
static FILE: AtomicU8 = AtomicU8::new(MODERN);
/// The file held `modern1` at start: a later in-game "Modern" keeps it.
static PREFER1: AtomicBool = AtomicBool::new(false);
static ENV: OnceLock<Option<String>> = OnceLock::new();

fn parse(v: &str) -> Option<u8> {
	match v.trim().to_ascii_lowercase().as_str() {
		"modern" => Some(MODERN),
		"modern1" => Some(MODERN1),
		"original" => Some(ORIGINAL),
		"classic" => Some(CLASSIC),
		_ => None,
	}
}

/// Pure core: the env value (if any, and valid) beats the file; otherwise the file.
pub fn resolve(env: Option<&str>, file: u8) -> u8 {
	env.and_then(parse).unwrap_or(file.min(MODERN1))
}

fn now() -> u8 {
	// Japan: every style as on PAL (the engine draws kana since JT2; the pages decode through menu_model::text_jp).
	let env = ENV.get_or_init(|| std::env::var("RAC_MENU_STYLE").ok());
	resolve(env.as_deref(), FILE.load(Ordering::Relaxed))
}

/// Modern menus on (the default)? Gates every redrawn screen (title, pause, map, ship, vendor, the PC rows in the retail lists).
pub fn modern() -> bool {
	matches!(now(), MODERN | MODERN1)
}

/// [b100] Modern 2.0 skin in force (Modern, Original and Classic keep the engine's Options pages in the 2.0 look).
pub fn skin_v2() -> bool {
	now() != MODERN1
}

/// Sets the engine skin from the style in force (called at start and when the row changes the style).
pub fn apply_skin() {
	// Unit tests share one process with many 1.0 page tests that read the global skin: they never switch it here.
	#[cfg(not(test))]
	rac_engine::ui::skin::set(if skin_v2() { rac_engine::ui::skin::Skin::V2 } else { rac_engine::ui::skin::Skin::V1 });
}

/// [b87 N] The modern Options page's door on the retail Options list (modern_swallow.rs): Modern and Original.
pub fn door() -> bool {
	now() != CLASSIC
}

/// The player's choice as the file holds it (what both Menu style rows show; `RAC_MENU_STYLE` is not part of it): true = Classic.
pub fn file_classic() -> bool {
	FILE.load(Ordering::Relaxed) == CLASSIC
}

/// [b87 N] The file's value for the modern row (0 Modern, 1 Original, 2 Classic).
pub fn file_value() -> u8 {
	match FILE.load(Ordering::Relaxed) {
		MODERN1 => MODERN, // the row's value 0 (labelled "Modern 1.0" by `init`); Modern 1.0 is chosen in the launcher only
		v => v,
	}
}

/// `pcext::init`: the file's key.
pub fn init(opts: &PcOptions) {
	let v = opts.extra_get("menustyle").and_then(parse).unwrap_or(MODERN);
	FILE.store(v, Ordering::Relaxed);
	// [b102 F7] ONE expression for the label and for what `set_from_ui` writes back: the file's `modern1` or an env `modern1`.
	let one = v == MODERN1 || now() == MODERN1;
	PREFER1.store(one, Ordering::Relaxed);
	// [b100] The modern row's value 0 reads "Modern 1.0" for the whole session when the file held `modern1` (picking Modern keeps it).
	#[cfg(not(test))]
	if one {
		// [b101 D4] also with RAC_MENU_STYLE=modern1 and no file key: the label follows the style in force, not the file.
		rac_engine::ui::live::set("menustyle", 0, "Modern 1.0".to_string());
	} else {
		rac_engine::ui::live::clear("menustyle", 0);
	}
	#[cfg(not(test))]
	rac_engine::ui::skin::set_cards(opts.extra_get("menugrid").map(|g| g.trim().eq_ignore_ascii_case("cards")).unwrap_or(false));
	apply_skin();
}

/// The player chose the style `v` (the modern row's value; the classic row gives Modern or Classic): remembered in the file's key
/// (Modern = no key).
pub fn set_from_ui(opts: &mut PcOptions, v: u8) {
	let v = if v == MODERN && PREFER1.load(Ordering::Relaxed) { MODERN1 } else { v.min(CLASSIC) };
	FILE.store(v, Ordering::Relaxed);
	let key = match v {
		ORIGINAL => Some("original"),
		CLASSIC => Some("classic"),
		MODERN1 => Some("modern1"),
		_ => None,
	};
	opts.extra_set("menustyle", key.map(str::to_string));
	apply_skin();
}

#[path = "lead2.rs"]
pub mod lead2;

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn menustyle_file_roundtrip_and_env_wins() {
		let _g = crate::retail::pcopts::globals_guard();
		assert_eq!(resolve(None, MODERN), MODERN, "default: Modern");
		assert_eq!(resolve(None, CLASSIC), CLASSIC, "the file says Classic");
		assert_eq!(resolve(None, ORIGINAL), ORIGINAL, "the file says Original");
		assert_eq!(resolve(Some("classic"), MODERN), CLASSIC, "env Classic beats a Modern file");
		assert_eq!(resolve(Some("MODERN"), CLASSIC), MODERN, "env Modern beats a Classic file");
		assert_eq!(resolve(Some(" Original "), CLASSIC), ORIGINAL, "env Original beats a Classic file");
		assert_eq!(resolve(Some("nonsense"), ORIGINAL), ORIGINAL, "an invalid env value is ignored");
		assert_eq!(resolve(None, 9), MODERN1, "out of range clamps");
		let mut o = PcOptions::new();
		set_from_ui(&mut o, CLASSIC);
		assert_eq!(o.extra_get("menustyle"), Some("classic"));
		init(&o);
		assert!(file_classic() && file_value() == CLASSIC);
		set_from_ui(&mut o, ORIGINAL);
		assert_eq!(o.extra_get("menustyle"), Some("original"));
		init(&o);
		assert!(!file_classic() && file_value() == ORIGINAL);
		set_from_ui(&mut o, MODERN);
		assert_eq!(o.extra_get("menustyle"), None);
		init(&o);
		assert_eq!(file_value(), MODERN);
	}
}
