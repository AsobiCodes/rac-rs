//! [PC] The fine knobs of Snow & sand (build 88 package D, DESIGN.md section 1): one parsed `GroundTune` read from pc_options.txt keys,
//! live like `snow_option` (read once per options load by `init`, then a copy through `get`). The main row (`snow` = Off / Low /
//! Medium / High) stays in `snow_option`; every key here is an extra key without an in-game row except `cratercoll` (Game tab row
//! "Sand craters"). The launcher writes the rest. Never a game-RAM input: all of it is look, except `cratercoll` (the crater collision,
//! the one part that changes the game on purpose; see `crater_coll_active`).
//!
//! | key | values (default) | what |
//! |---|---|---|
//! | `snowdepth` | 0..60 cm (30) | raised snow layer thickness; 0 = prints only |
//! | `snowrefill` | 20..600 s (90) | a trench / print in snow refills fully |
//! | `snowmelt` | on / off (on) | fire melts snow |
//! | `meltrefill` | 30..900 s (180) | melted ground snows over again |
//! | `craters` | on / off (on) | explosions dig craters (sand) / blast pits (snow), visual |
//! | `cratersize` | 50..200 % (100) | crater radius scale |
//! | `cratersettle` | 30..900 s (120) | a sand crater flattens out |
//! | `sandsettle` | 3..60 s (12) | sand prints slide back |
//! | `groundwalkers` | on / off (on) | enemies leave prints / trenches |
//! | `groundpuffs` | on / off (on) | kicked-up powder / sand puffs |
//! | `snowrange` | 16..64 m (0 = by level) | layer draw range |
//! | `cratercoll` | on / off (on) | real crater collision (greyed while `snow=off` or `craters=off`) |
//! | `groundbursts` | on / off (on) | [b89] a blast on snow / sand throws clumps, grains and a powder / dust cloud |
//! | `burstamount` | 25..200 % (100) | [b89] how much a blast throws (on top of the Snow & sand row's budget) |
//! | `burstcloud` | 50..200 % (100) | [b89] how long the powder / dust cloud hangs |
//!
//! `RAC_CRATERCOLL=0|1` overrides `cratercoll` (tests). An unknown or unparsable value reads as the default; a number outside the range
//! is clamped.
use crate::pcopts::PcOptions;
use std::sync::{OnceLock, RwLock};

/// The options-file keys, in the table's order.
pub const KEYS: [&str; 15] = [
	"snowdepth", "snowrefill", "snowmelt", "meltrefill", "craters", "cratersize", "cratersettle", "sandsettle", "groundwalkers", "groundpuffs", "snowrange", "cratercoll",
	"groundbursts", "burstamount", "burstcloud",
];

/// The key of the Game tab row.
pub const KEY_COLL: &str = "cratercoll";

pub const DEPTH_CM: (u32, u32, u32) = (0, 60, 30);
pub const REFILL_S: (u32, u32, u32) = (20, 600, 90);
pub const MELT_REFILL_S: (u32, u32, u32) = (30, 900, 180);
pub const CRATER_SIZE_PCT: (u32, u32, u32) = (50, 200, 100);
pub const CRATER_SETTLE_S: (u32, u32, u32) = (30, 900, 120);
pub const SAND_SETTLE_S: (u32, u32, u32) = (3, 60, 12);
/// [b89] `burstamount` / `burstcloud` (%).
pub const BURST_AMOUNT_PCT: (u32, u32, u32) = (25, 200, 100);
pub const BURST_CLOUD_PCT: (u32, u32, u32) = (50, 200, 100);
/// `snowrange` 0 = by level (the renderer's own 24 / 36 / 48 m).
pub const RANGE_M: (u32, u32) = (16, 64);

/// All fine knobs, parsed and clamped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroundTune {
	pub snow_depth_cm: u32,
	pub snow_refill_s: u32,
	pub snow_melt: bool,
	pub melt_refill_s: u32,
	pub craters: bool,
	pub crater_size_pct: u32,
	pub crater_settle_s: u32,
	pub sand_settle_s: u32,
	pub walkers: bool,
	pub puffs: bool,
	/// 0 = by level.
	pub snow_range_m: u32,
	pub crater_coll: bool,
	/// [b89] blast particles (groundfx burst.rs), their amount and cloud life (%).
	pub bursts: bool,
	pub burst_amount_pct: u32,
	pub burst_cloud_pct: u32,
}

impl Default for GroundTune {
	fn default() -> Self {
		GroundTune {
			snow_depth_cm: DEPTH_CM.2,
			snow_refill_s: REFILL_S.2,
			snow_melt: true,
			melt_refill_s: MELT_REFILL_S.2,
			craters: true,
			crater_size_pct: CRATER_SIZE_PCT.2,
			crater_settle_s: CRATER_SETTLE_S.2,
			sand_settle_s: SAND_SETTLE_S.2,
			walkers: true,
			puffs: true,
			snow_range_m: 0,
			crater_coll: true,
			bursts: true,
			burst_amount_pct: BURST_AMOUNT_PCT.2,
			burst_cloud_pct: BURST_CLOUD_PCT.2,
		}
	}
}

/// `on` / `1` / `true` / `yes` = true, `off` / `0` / `false` / `no` = false; anything else None.
pub fn parse_bool(s: &str) -> Option<bool> {
	match s.trim().to_ascii_lowercase().as_str() {
		"on" | "1" | "true" | "yes" => Some(true),
		"off" | "0" | "false" | "no" => Some(false),
		_ => None,
	}
}

/// A number (a trailing `%`, `s`, `m` or `cm` is ignored) clamped into `lo..=hi`; None when it is not a number.
fn parse_num(s: &str, lo: u32, hi: u32) -> Option<u32> {
	let t = s.trim().to_ascii_lowercase();
	let t = t.trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%').trim();
	let n: f64 = t.parse().ok()?;
	if !n.is_finite() {
		return None;
	}
	Some((n.round().max(0.0) as u32).clamp(lo, hi))
}

impl GroundTune {
	/// The knobs of an options file (no key / an unreadable value = the default).
	pub fn from_opts(o: &PcOptions) -> GroundTune {
		let d = GroundTune::default();
		let num = |key: &str, r: (u32, u32, u32)| o.extra_get(key).and_then(|v| parse_num(v, r.0, r.1)).unwrap_or(r.2);
		let flag = |key: &str, def: bool| o.extra_get(key).and_then(parse_bool).unwrap_or(def);
		GroundTune {
			snow_depth_cm: num("snowdepth", DEPTH_CM),
			snow_refill_s: num("snowrefill", REFILL_S),
			snow_melt: flag("snowmelt", d.snow_melt),
			melt_refill_s: num("meltrefill", MELT_REFILL_S),
			craters: flag("craters", d.craters),
			crater_size_pct: num("cratersize", CRATER_SIZE_PCT),
			crater_settle_s: num("cratersettle", CRATER_SETTLE_S),
			sand_settle_s: num("sandsettle", SAND_SETTLE_S),
			walkers: flag("groundwalkers", d.walkers),
			puffs: flag("groundpuffs", d.puffs),
			// 0 = by level; "auto" and unreadable values too
			snow_range_m: o.extra_get("snowrange").and_then(|v| parse_num(v, 0, RANGE_M.1)).map_or(0, |n| if n == 0 { 0 } else { n.max(RANGE_M.0) }),
			crater_coll: flag(KEY_COLL, d.crater_coll),
			bursts: flag("groundbursts", d.bursts),
			burst_amount_pct: num("burstamount", BURST_AMOUNT_PCT),
			burst_cloud_pct: num("burstcloud", BURST_CLOUD_PCT),
		}
	}

	/// Layer thickness in metres (0 = no raised layer, prints only).
	pub fn snow_depth_m(&self) -> f32 {
		self.snow_depth_cm as f32 / 100.0
	}

	/// Crater radius scale (1.0 = the design's sizes).
	pub fn crater_scale(&self) -> f32 {
		self.crater_size_pct as f32 / 100.0
	}

	/// The layer draw range in metres: the player's `snowrange`, else the renderer's own value for the level.
	pub fn snow_range(&self, level_default_m: f32) -> f32 {
		if self.snow_range_m == 0 {
			level_default_m
		} else {
			self.snow_range_m as f32
		}
	}

	/// Whether the crater collision may act under this tune and the main row (`snow_level` = `snow_option::level()`): the main row is
	/// not Off, craters are on and the Game row is On, so a visible crater is always a real one and no hole is invisible.
	pub fn crater_coll_active(&self, snow_level: u8) -> bool {
		snow_level > 0 && self.craters && self.crater_coll
	}
}

fn cell() -> &'static RwLock<GroundTune> {
	static C: OnceLock<RwLock<GroundTune>> = OnceLock::new();
	C.get_or_init(|| RwLock::new(GroundTune::default()))
}

fn env_coll() -> Option<bool> {
	static E: OnceLock<Option<bool>> = OnceLock::new();
	*E.get_or_init(|| std::env::var("RAC_CRATERCOLL").ok().and_then(|v| parse_bool(&v)))
}

/// The tune in force (a copy; `RAC_CRATERCOLL` overrides `cratercoll`). Cheap: one uncontended read lock.
pub fn get() -> GroundTune {
	let mut t = *cell().read().unwrap_or_else(|e| e.into_inner());
	if let Some(c) = env_coll() {
		t.crater_coll = c;
	}
	t
}

/// Startup / options load: reads every key of the file.
pub fn init(o: &PcOptions) {
	*cell().write().unwrap_or_else(|e| e.into_inner()) = GroundTune::from_opts(o);
}

/// The crater-collision switch as the Game row shows it (the file's setting; `RAC_CRATERCOLL` only changes what the game uses).
pub fn coll_setting(o: &PcOptions) -> bool {
	o.extra_get(KEY_COLL).and_then(parse_bool).unwrap_or(true)
}

/// Whether the crater collision acts right now: `get()` + the main row. This is the one question the pack's collision hook asks.
pub fn crater_coll_active() -> bool {
	get().crater_coll_active(crate::snow_option::level())
}

/// The Game row set the switch: applied at once and written into `o` (On is the default, so On removes the key). True = the file
/// changed (the caller saves).
pub fn set_coll_from_ui(o: &mut PcOptions, on: bool) -> bool {
	{
		let mut w = cell().write().unwrap_or_else(|e| e.into_inner());
		w.crater_coll = on;
	}
	let want = if on { None } else { Some("off") };
	if o.extra_get(KEY_COLL) == want {
		return false;
	}
	o.extra_set(KEY_COLL, want.map(str::to_string));
	true
}

/// Why the Game row "Sand craters" is greyed (None = it applies): the main row is Off, or `craters=off` in the file.
pub fn coll_dim(o: &PcOptions) -> bool {
	crate::snow_option::from_opts(o) == 0 || !GroundTune::from_opts(o).craters
}

#[cfg(test)]
mod tests {
	use super::*;

	fn tune(text: &str) -> GroundTune {
		GroundTune::from_opts(&PcOptions::parse(text))
	}

	#[test]
	fn no_keys_is_the_design_default() {
		let t = tune("");
		assert_eq!(t, GroundTune::default());
		assert_eq!((t.snow_depth_cm, t.snow_refill_s, t.melt_refill_s, t.crater_size_pct, t.crater_settle_s, t.sand_settle_s), (30, 90, 180, 100, 120, 12));
		assert!(t.snow_melt && t.craters && t.walkers && t.puffs && t.crater_coll);
		assert_eq!((t.snow_range_m, t.snow_range(36.0), t.snow_depth_m(), t.crater_scale()), (0, 36.0, 0.30, 1.0));
	}

	#[test]
	fn values_parse_and_clamp() {
		let t = tune("snowdepth=45\nsnowrefill=5\nmeltrefill=9999\ncratersize=150%\ncratersettle=60s\nsandsettle=0\nsnowrange=40\n");
		assert_eq!((t.snow_depth_cm, t.snow_refill_s, t.melt_refill_s, t.crater_size_pct, t.crater_settle_s, t.sand_settle_s, t.snow_range_m), (45, 20, 900, 150, 60, 3, 40));
		assert_eq!(t.snow_range(24.0), 40.0);
		assert_eq!(tune("snowdepth=0\n").snow_depth_cm, 0, "0 = prints only");
		assert_eq!(tune("snowdepth=999\n").snow_depth_cm, 60);
		assert_eq!(tune("snowrange=4\n").snow_range_m, 16, "below the range = the smallest");
		assert_eq!(tune("snowrange=auto\n").snow_range_m, 0, "auto = by level");
		assert_eq!(tune("snowrange=0\n").snow_range_m, 0);
		assert_eq!(tune("snowdepth=abc\ncratersize=\n").snow_depth_cm, 30, "unreadable = default");
		assert_eq!(tune("cratersize=nan\n").crater_size_pct, 100);
	}

	#[test]
	fn switches_parse_in_every_spelling() {
		let t = tune("snowmelt=off\ncraters=0\ngroundwalkers=No\ngroundpuffs=FALSE\ncratercoll=off\n");
		assert!(!t.snow_melt && !t.craters && !t.walkers && !t.puffs && !t.crater_coll);
		let u = tune("snowmelt=ON\ncraters=1\ngroundwalkers=yes\ngroundpuffs=true\ncratercoll=on\n");
		assert!(u.snow_melt && u.craters && u.walkers && u.puffs && u.crater_coll);
		assert!(tune("snowmelt=maybe\n").snow_melt, "unreadable = the default (on)");
	}

	#[test]
	fn crater_collision_needs_the_main_row_and_craters() {
		let on = GroundTune::default();
		assert!(on.crater_coll_active(1) && on.crater_coll_active(3));
		assert!(!on.crater_coll_active(0), "snow=off: no hole the picture does not show");
		assert!(!GroundTune { craters: false, ..on }.crater_coll_active(3));
		assert!(!GroundTune { crater_coll: false, ..on }.crater_coll_active(3));
	}

	#[test]
	fn the_game_row_round_trips_and_greys() {
		let mut o = PcOptions::parse("");
		assert!(coll_setting(&o) && !coll_dim(&o));
		assert!(set_coll_from_ui(&mut o, false));
		assert_eq!(o.extra_get(KEY_COLL), Some("off"));
		assert!(!coll_setting(&o));
		assert!(!set_coll_from_ui(&mut o, false), "the same value changes nothing");
		assert!(set_coll_from_ui(&mut o, true) && o.extra_get(KEY_COLL).is_none(), "On is the default: the key goes");
		let back = PcOptions::parse(&{
			set_coll_from_ui(&mut o, false);
			o.to_text()
		});
		assert!(!coll_setting(&back));
		assert!(coll_dim(&PcOptions::parse("snow=off\n")), "main row off greys the row");
		assert!(coll_dim(&PcOptions::parse("craters=off\n")), "craters off greys the row");
		assert!(!coll_dim(&PcOptions::parse("snow=low\n")));
		// the cell follows init
		init(&PcOptions::parse("snowdepth=10\n"));
		assert_eq!(get().snow_depth_cm, 10);
		init(&PcOptions::parse(""));
		assert_eq!(get(), GroundTune::default());
	}

	#[test]
	fn burst_keys_parse_and_clamp() {
		let d = tune("");
		assert!(d.bursts && d.burst_amount_pct == 100 && d.burst_cloud_pct == 100);
		let t = tune("groundbursts=off
burstamount=10
burstcloud=150%
");
		assert!(!t.bursts);
		assert_eq!((t.burst_amount_pct, t.burst_cloud_pct), (25, 150));
		assert_eq!(tune("burstamount=999
burstcloud=x
").burst_amount_pct, 200);
		assert_eq!(tune("burstcloud=x
").burst_cloud_pct, 100);
	}

	#[test]
	fn every_key_is_listed_once() {
		for (i, k) in KEYS.iter().enumerate() {
			assert!(KEYS[i + 1..].iter().all(|o| o != k), "{k} twice");
		}
		assert!(KEYS.contains(&KEY_COLL));
	}
}
