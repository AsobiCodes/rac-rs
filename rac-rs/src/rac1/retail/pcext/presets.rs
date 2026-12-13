//! The Graphics page's Preset row (Pause -> Options -> Graphics -> Picture): Low, Medium, High and Custom.
//!
//! The values are ONE data file, `rac-rs/assets/gfx_presets.txt` (`<preset>.<key>=<value>` lines, built in with `include_str!`; the
//! RAC-RS Launcher shows the same three presets from the same table). A preset sets the picture options (lighting, draw distance, frame
//! smoothing, HUD, ambient occlusion, dynamic shadows, water, particles, sun rays, vegetation, global illumination, waves, fog, clouds, fur, fire, smoke); it never
//! touches the camera, controls, language, display mode or renderer. Every preset sets Culling On (v0.4.1: Off gives no gameplay benefit and
//! only costs speed); Culling Off with the other rows at a preset reads as Custom. High is the game's default picture.
//!
//! Choosing a preset (the player cycles the row) writes its values into the Graphics rows' bytes and the HUD row; the sync code then
//! sees them as any other change (renderer verdict, `pc_options.txt`). The row always shows the preset that matches the current
//! values, High first, then Medium, then Low, else Custom, so touching any other row turns it to Custom. Custom is a choice of the row
//! only while the state is Custom (`pcctl::preset_show`).
use super::*;
use crate::retail::pcctl;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

/// The table: the file's text.
const TABLE: &str = include_str!("../../../../assets/gfx_presets.txt");

/// The names in row order (the row byte is the index; 3 = Custom).
const NAMES: [&str; 4] = ["Low", "Medium", "High", "Custom"];
const PRESETS: [&str; 3] = ["low", "medium", "high"];
/// The keys of a preset, in the file's order.
#[cfg(test)]
const KEYS: [&str; 22] = ["lighting", "draw", "smoothing", "hud", "ao", "shadows", "water", "particles", "sunrays", "vegetation", "gi", "waves", "fog", "clouds", "texfilter", "fur", "fire", "smoke", "snow", "surfdetail", "lavalook", "weaponfx"];

/// The values of one preset as levels (`pcopts` numbering: 0 Off / Classic .. 3 High; draw 0 Low .. 2 High).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Vals {
	lighting: u8,
	draw: u8,
	smoothing: bool,
	hud_sharp: bool,
	ao: u8,
	shadows: u8,
	water: u8,
	particles: u8,
	sun: u8,
	veg: u8,
	gi: u8,
	waves: bool,
	fog: u8,
	clouds: u8,
	texfilter: bool,
	/// The Fur level (0 Off .. 3 High). The Fur STYLE is not part of a preset.
	fur: u8,
	/// The Fire level (0 Off .. 3 High) and the Smoke level.
	fire: u8,
	smoke: u8,
	/// Culling On. Not in the table file: every preset has it On.
	culling: bool,
}

fn pos(list: &[&str], v: &str) -> Option<u8> {
	list.iter().position(|x| x.eq_ignore_ascii_case(v)).map(|p| p as u8)
}

fn flag(v: &str, yes: &str, no: &str) -> Option<bool> {
	pos(&[no, yes], v).map(|p| p == 1)
}

/// One level word: `off` and `classic` are 0.
fn level(v: &str) -> Option<u8> {
	pos(&pcopts::LEVELS, v).or_else(|| pos(&pcopts::LEVELS_CLASSIC, v))
}

/// The three presets of a table text (Low, Medium, High); every key of every preset must be there.
fn parse(text: &str) -> Result<[Vals; 3], String> {
	let mut vals = Vec::new();
	for name in PRESETS {
		let get = |key: &str| -> Result<&str, String> {
			let want = format!("{name}.{key}");
			text.lines().filter_map(|l| l.trim().split_once('=')).find(|(k, _)| k.trim() == want).map(|(_, v)| v.trim()).ok_or(format!("{want} is missing"))
		};
		let bad = |key: &str| format!("{name}.{key} has no valid value");
		let lv = |key: &str| get(key).and_then(|v| level(v).ok_or(bad(key)));
		vals.push(Vals {
			lighting: get("lighting").and_then(|v| pos(&pcopts::LIGHTING, v).ok_or(bad("lighting")))?,
			draw: get("draw").and_then(|v| pos(&pcopts::DRAW, v).ok_or(bad("draw")))?,
			smoothing: get("smoothing").and_then(|v| flag(v, "on", "off").ok_or(bad("smoothing")))?,
			hud_sharp: get("hud").and_then(|v| flag(v, "sharp", "original").ok_or(bad("hud")))?,
			ao: lv("ao")?,
			shadows: lv("shadows")?,
			water: lv("water")?,
			particles: lv("particles")?,
			sun: lv("sunrays")?,
			veg: get("vegetation").and_then(|v| pos(&["off", "moderate", "lush"], v).ok_or(bad("vegetation")))?,
			gi: lv("gi")?,
			waves: get("waves").and_then(|v| flag(v, "on", "off").ok_or(bad("waves")))?,
			fog: lv("fog")?,
			clouds: lv("clouds")?,
			fur: lv("fur")?,
			fire: lv("fire")?,
			smoke: lv("smoke")?,
			texfilter: get("texfilter").and_then(|v| flag(v, "smooth", "classic").ok_or(bad("texfilter")))?,
				culling: true,
		});
	}
	Ok([vals[0], vals[1], vals[2]])
}

/// The Snow & sand level (0 Off .. 3 High) of Low, Medium, High: the `snow` lines of the table. Not in `Vals`: the level is the engine's
/// live setting (`snow_option`), not a Graphics row byte; `detect_now` compares it and `apply_preset` sets it. A missing line = High.
fn snow_levels() -> [u8; 3] {
	static L: OnceLock<[u8; 3]> = OnceLock::new();
	*L.get_or_init(|| PRESETS.map(|name| snow_level_in(TABLE, name)))
}

/// `name.snow` in a preset table text (a missing or broken line = High).
fn snow_level_in(table: &str, name: &str) -> u8 {
	let key = format!("{name}.snow");
	table.lines().filter_map(|l| l.trim().split_once('=')).find(|(k, _)| k.trim() == key).and_then(|(_, v)| rac_engine::snow_option::parse(v.trim())).unwrap_or(rac_engine::snow_option::MAX)
}

/// `detect`'s verdict `p` with the Snow & sand level checked too (it is no Graphics row byte): a preset whose snow line differs from
/// the live setting is Custom. Shared by `detect_now` (title page) and `show` (pause page).
fn with_snow(p: u8, snow: u8) -> u8 {
	if p < 3 && snow_levels()[p as usize] != snow { 3 } else { p }
}

/// [b104 BM-1] The Surface detail level (0 Off, 1 Detail, 2 Detail + Bump) of Low, Medium, High: the `surfdetail` lines of the table.
/// Like Snow & sand it is no Graphics row byte but the engine's live setting (`detail_option`). A missing line = Detail + Bump.
fn detail_levels() -> [u8; 3] {
	static L: OnceLock<[u8; 3]> = OnceLock::new();
	*L.get_or_init(|| PRESETS.map(|name| detail_level_in(TABLE, name)))
}

/// `name.surfdetail` in a preset table text (a missing or broken line = Detail + Bump).
fn detail_level_in(table: &str, name: &str) -> u8 {
	let key = format!("{name}.{}", rac_engine::detail_option::KEY);
	table.lines().filter_map(|l| l.trim().split_once('=')).find(|(k, _)| k.trim() == key).and_then(|(_, v)| rac_engine::detail_option::parse(v.trim())).unwrap_or(rac_engine::detail_option::MAX)
}

/// [b133 LV2] The Lava level (0 Original, 1 Enhanced) of Low, Medium, High: the `lavalook` lines of the table (a live engine setting like
/// Snow & sand, no Graphics row byte). A missing or broken line = Enhanced.
fn lava_levels() -> [u8; 3] {
	static L: OnceLock<[u8; 3]> = OnceLock::new();
	*L.get_or_init(|| PRESETS.map(|name| lava_level_in(TABLE, name)))
}

/// `name.lavalook` in a preset table text (a missing or broken line = Enhanced).
fn lava_level_in(table: &str, name: &str) -> u8 {
	let key = format!("{name}.{}", rac_engine::lava_option::KEY);
	table.lines().filter_map(|l| l.trim().split_once('=')).find(|(k, _)| k.trim() == key).and_then(|(_, v)| rac_engine::lava_option::parse(v.trim())).unwrap_or(true) as u8
}

/// [b133 WD] The Weapon effects level (0 Original, 1 Enhanced) of Low, Medium, High: the `weaponfx` lines of the table (a live engine
/// setting, no Graphics row byte). A missing or broken line = Enhanced (`wfx_option::DEFAULT`).
fn wfx_levels() -> [u8; 3] {
	static L: OnceLock<[u8; 3]> = OnceLock::new();
	*L.get_or_init(|| PRESETS.map(|name| wfx_level_in(TABLE, name)))
}

/// `name.weaponfx` in a preset table text (a missing or broken line = Enhanced).
fn wfx_level_in(table: &str, name: &str) -> u8 {
	let key = format!("{name}.{}", rac_engine::wfx_option::KEY);
	table.lines().filter_map(|l| l.trim().split_once('=')).find(|(k, _)| k.trim() == key).and_then(|(_, v)| rac_engine::wfx_option::parse(v.trim())).unwrap_or(rac_engine::wfx_option::DEFAULT) as u8
}

/// `with_snow` with the Surface detail, Lava and Weapon effects levels checked too: a preset whose `surfdetail`, `lavalook` or `weaponfx` line differs from the live setting is Custom.
fn with_live(p: u8, snow: u8, detail: u8, lava: u8, wfx: u8) -> u8 {
	// [b134 EN] a key the options file does not hold yet (a file from before the row) matches any preset
	with_live_in(p, snow, detail, lava, wfx, rac_engine::ui::live::unset(rac_engine::lava_option::KEY), rac_engine::ui::live::unset(rac_engine::wfx_option::KEY))
}

/// `with_live` with the two "key missing from the file" answers given (they match any preset level).
fn with_live_in(p: u8, snow: u8, detail: u8, lava: u8, wfx: u8, lava_unset: bool, wfx_unset: bool) -> u8 {
	let p = with_snow(p, snow);
	if p < 3 && (detail_levels()[p as usize] != detail || (lava_levels()[p as usize] != lava && !lava_unset) || (wfx_levels()[p as usize] != wfx && !wfx_unset)) { 3 } else { p }
}

/// The built-in table, parsed once (a broken file cannot get past the unit test; the fallback is the default picture three times).
fn table() -> &'static [Vals; 3] {
	static T: OnceLock<[Vals; 3]> = OnceLock::new();
	T.get_or_init(|| {
		parse(TABLE).unwrap_or_else(|e| {
			eprintln!("retail: PC options: assets/gfx_presets.txt: {e}");
			let d = vals_of(swap_rows(PcOptions::new().graphics_rows()), PcOptions::new().hud_sharp());
			[d; 3]
		})
	})
}

/// The values the Graphics rows' bytes (`GROWS` order) and the HUD row stand for.
fn vals_of(g: [u8; 19], hud_sharp: bool) -> Vals {
	let l = swap_rows(g);
	Vals { lighting: l[0].min(1), draw: pcopts::draw_level(g[12]), smoothing: l[7] == 1, hud_sharp, ao: l[1], shadows: l[2], water: l[4], particles: l[5], sun: l[6], veg: l[8].min(2), gi: l[10], waves: l[11] == 0, fog: l[13], clouds: l[14], fur: l[15], fire: l[17], smoke: l[18], texfilter: true, culling: g[9] == 0 }
}

/// `vals_of`'s inverse on the bytes the preset sets (culling On); display mode stays as it is.
fn apply_to(g: &mut [u8; 19], v: Vals) {
	let mut l = swap_rows(*g);
	(l[0], l[1], l[2], l[4], l[5], l[6], l[7], l[8], l[10], l[11], l[13], l[14], l[15], l[17], l[18]) = (v.lighting, v.ao, v.shadows, v.water, v.particles, v.sun, v.smoothing as u8, v.veg, v.gi, !v.waves as u8, v.fog, v.clouds, v.fur, v.fire, v.smoke);
	*g = swap_rows(l);
	g[12] = pcopts::draw_byte(v.draw);
	g[9] = !v.culling as u8;
}

/// The Preset row's byte for these values: High first, then Medium, then Low, else 3 (Custom).
fn detect(g: [u8; 19], hud_sharp: bool, texfilter: bool) -> u8 {
	let v = Vals { texfilter, ..vals_of(g, hud_sharp) };
	[2usize, 1, 0].into_iter().find(|&p| table()[p] == v).map_or(3, |p| p as u8)
}

/// The Fur, Fire and Smoke levels of the preset that the rows `g` (bytes, `GROWS` order) match when those three are left out of the
/// comparison (High first, then Medium, then Low); all Off when they match none. For a `pc_options.txt` without one of the three keys
/// (furopt.rs `rows`): such a player keeps their Preset row instead of finding it turned to Custom. Lighting is left out too: the three
/// effects show only with Lighting Enhanced, which no preset sets, so an Enhanced v0.4 player still gets their preset's effects.
pub(super) fn effects_of_matching(g: [u8; 19], hud_sharp: bool, texfilter: bool) -> [u8; 3] {
	let v = Vals { texfilter, ..vals_of(g, hud_sharp) };
	let same = |p: usize| Vals { fur: table()[p].fur, fire: table()[p].fire, smoke: table()[p].smoke, lighting: table()[p].lighting, ..v } == table()[p];
	[2usize, 1, 0].into_iter().find(|&p| same(p)).map_or([0; 3], |p| [table()[p].fur, table()[p].fire, table()[p].smoke])
}

/// Applies preset `p`: its values go into the rows and the HUD row, and the renderer and the options file follow like for any
/// change. The pause page (`choose`) and the title's page (`choose_title`) share it.
pub(super) fn apply_preset(mem: &mut Mem, s: &mut St, p: u8) {
	let mut g = GROWS.map(|a| mem.rd8(a));
	let v = table()[p as usize];
	apply_to(&mut g, v);
	for (a, b) in GROWS.iter().zip(g) {
		if mem.rd8(*a) != b {
			mem.wr8(*a, b);
		}
	}
	s.opts.texfilter = Some(v.texfilter);
	s.glast = Some(g);
	// [b91 P] Snow & sand is set BEFORE apply_graphics: that call saves the options file at once, so the preset's `snow=` is in the same save.
	rac_engine::snow_option::set_from_ui(&mut s.opts, snow_levels()[p as usize] as i32);
	rac_engine::detail_option::set_from_ui(&mut s.opts, detail_levels()[p as usize] as i32); // [b104 BM-1] Surface detail, same save
	rac_engine::lava_option::set_from_ui(&mut s.opts, lava_levels()[p as usize] as i32); // [b133 LV2] Lava, same save
	rac_engine::wfx_option::set_from_ui(&mut s.opts, wfx_levels()[p as usize] as i32); // [b133 WD] Weapon effects, same save
	apply_graphics(s, g, true);
	pcctl::set_hud(mem, v.hud_sharp);
	eprintln!("retail: PC options: preset {}", NAMES[p as usize]);
}

/// Worker, every field in `pcext::sync` before the rows are stepped: when the player chose a preset on the pause page, its values
/// go in (the pause item sets the byte itself; `pcctl::preset_chosen` reads it).
pub(super) fn choose(mem: &mut Mem, s: &mut St) {
	let Some(p) = pcctl::preset_chosen(mem) else { return };
	apply_preset(mem, s, p);
}

/// The preset the applied rows match (High first, then Medium, then Low, else 3 = Custom). Fog, clouds, fur, fire and smoke are not in the packed
/// word (`unpack_gfx` leaves their rows 0), so their applied levels come from their own modules.
pub(super) fn detect_now() -> u8 {
	let mut g = unpack_gfx(GFX.load(Ordering::Relaxed));
	g[13] = swap_level(super::fogopt::level());
	g[14] = swap_level(super::cloudopt::level());
	g[15] = swap_level(super::furopt::level());
	g[16] = super::furopt::fluffy() as u8;
	g[17] = swap_level(super::fireopt::level());
	g[18] = swap_level(super::smokeopt::level());
	let p = detect(g, super::HUD_SHARP.load(Ordering::Relaxed), super::texfilter::get());
	// [b90 G] Snow & sand is part of a preset too (it is no Graphics row byte, so it is compared here)
	// [b104 BM-1] Surface detail too
	with_live(p, rac_engine::snow_option::setting(), rac_engine::detail_option::setting(), rac_engine::lava_option::setting() as u8, rac_engine::wfx_option::setting() as u8)
}

/// The Preset byte the title page last wrote (0xff = its page has not been opened): a press there is the value item changing that
/// byte, not the rows changing (touching a row turns the row to Custom without touching the Preset byte).
static TITLE_LAST: AtomicU8 = AtomicU8::new(0xff);

/// The title Graphics page opens: its Preset row shows the preset the rows match.
pub(super) fn title_open(mem: &mut Mem) {
	let b = detect_now();
	mem.wr8(pcctl::PRESETB, b);
	pcctl::preset_baseline(b);
	TITLE_LAST.store(b, Ordering::Relaxed);
}

/// The title Graphics page's Preset row: its item only flips the byte, so a press steps on from the preset the rows match
/// (Custom -> Low, Low -> Medium, Medium -> High, High -> Low). `pcext::sync` calls it only while the title page is on screen.
pub(super) fn choose_title(mem: &mut Mem, s: &mut St) {
	let last = TITLE_LAST.load(Ordering::Relaxed);
	if last > 3 || mem.rd8(pcctl::PRESETB).min(3) == last {
		return;
	}
	let now = detect_now();
	let next = if now >= 2 { 0 } else { now + 1 };
	apply_preset(mem, s, next);
	mem.wr8(pcctl::PRESETB, next);
	pcctl::preset_baseline(next);
	TITLE_LAST.store(next, Ordering::Relaxed);
}

/// Worker, the end of `pcext::sync`: the Preset row shows the preset that matches the rows now.
pub(super) fn show(mem: &mut Mem, s: &St) {
	let (Some(g), Some(sharp)) = (s.glast, pcctl::hud_sharp(mem)) else { return };
	pcctl::preset_show(mem, &ROWS, GTAB, with_live(detect(g, sharp, s.opts.texfilter.unwrap_or(true)), rac_engine::snow_option::setting(), rac_engine::detail_option::setting(), rac_engine::lava_option::setting() as u8, rac_engine::wfx_option::setting() as u8));
}

#[cfg(test)]
mod tests {
	use super::*;

	fn defaults() -> ([u8; 19], bool) {
		(swap_rows(PcOptions::new().graphics_rows()), PcOptions::new().hud_sharp())
	}

	/// The file has the 66 lines (the launcher's 45 plus each preset's `fur`, `fire`, `smoke`, `snow`, `surfdetail`, `lavalook`, `weaponfx`, last), preset by preset in the launcher's key order, and nothing else but comments.
	#[test]
	fn the_table_file_is_complete_and_in_the_launchers_order() {
		let lines: Vec<&str> = TABLE.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
		assert_eq!(lines.len(), 66);
		for (i, l) in lines.iter().enumerate() {
			let (k, v) = l.split_once('=').expect("key=value");
			assert_eq!(k, format!("{}.{}", PRESETS[i / 22], KEYS[i % 22]), "line {i}");
			assert!(!v.is_empty() && v == v.trim());
		}
		let t = parse(TABLE).expect("parses");
		assert!(t[0] != t[1] && t[1] != t[2] && t[0] != t[2]);
		assert!(parse("low.ao=low").is_err(), "a missing key is an error");
		assert!(parse(&TABLE.replace("high.waves=on", "high.waves=maybe")).is_err(), "a bad value is an error");
	}

	/// The same values as the launcher's table (`ui/presets.rs`: a first guess, no measurements).
	#[test]
	fn the_values_are_the_launchers() {
		let [low, medium, high] = *table();
		assert_eq!(low, Vals { lighting: 0, draw: 0, smoothing: false, hud_sharp: false, ao: 1, shadows: 1, water: 1, particles: 1, sun: 1, veg: 0, gi: 0, waves: false, fog: 0, clouds: 0, fur: 0, fire: 0, smoke: 0, texfilter: true, culling: true });
		assert_eq!(medium, Vals { lighting: 0, draw: 0, smoothing: true, hud_sharp: true, ao: 2, shadows: 2, water: 2, particles: 2, sun: 2, veg: 1, gi: 0, waves: true, fog: 1, clouds: 1, fur: 1, fire: 1, smoke: 1, texfilter: true, culling: true });
		assert_eq!(high, Vals { lighting: 0, draw: 1, smoothing: true, hud_sharp: true, ao: 3, shadows: 3, water: 3, particles: 3, sun: 3, veg: 1, gi: 0, waves: true, fog: 3, clouds: 3, fur: 3, fire: 3, smoke: 3, texfilter: true, culling: true });
	}

	/// The `<preset>.<key>=<value>` lines the launcher's `TABLE` (ui/presets.rs: `("key", ["low", "medium", "high"]),` rows) stands for.
	fn launcher_lines(src: &str) -> Vec<String> {
		let rows: Vec<Vec<&str>> = src
			.lines()
			.skip_while(|l| !l.contains("pub const TABLE"))
			.map(str::trim)
			.take_while(|l| *l != "];")
			.filter(|l| l.starts_with("(\""))
			.map(|l| l.split('"').skip(1).step_by(2).collect())
			.collect();
		PRESETS.iter().enumerate().flat_map(|(p, name)| rows.iter().map(move |r| format!("{name}.{}={}", r[0], r[1 + p]))).collect()
	}

	#[test]
	fn the_launcher_table_reader_reads_a_table() {
		let sample = "use x;\npub const TABLE: &[(&str, [&str; 3])] = &[\n    //  key  Low  Medium  High\n    (\"draw\", [\"low\", \"low\", \"medium\"]),\n    (\"waves\", [\"off\", \"on\", \"on\"]),\n];\nfn other() { (\"no\", [\"a\", \"b\", \"c\"]) }\n";
		assert_eq!(launcher_lines(sample), vec!["low.draw=low", "low.waves=off", "medium.draw=low", "medium.waves=on", "high.draw=medium", "high.waves=on"]);
	}

	/// The game's table file equals the launcher's `TABLE` value for value, in the same order. Needs the launcher sources
	/// (`scratch_launcher` next to the lane or the dev tree); without them the check is skipped.
	#[test]
	fn the_table_file_equals_the_launchers_table_value_for_value() {
		let m = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
		let near = ["../scratch_launcher", "../../scratch_launcher"].map(|r| std::path::Path::new(m).join(r).join("launcher/src/ui/presets.rs"));
		let Some(path) = near.into_iter().find(|p| p.is_file()) else {
			eprintln!("skipped: the launcher sources (scratch_launcher/launcher/src/ui/presets.rs) are not here");
			return;
		};
		let theirs = launcher_lines(&std::fs::read_to_string(&path).unwrap());
		let ours: Vec<String> = TABLE.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(str::to_string).collect();
		assert_eq!(theirs.len(), 66, "the launcher table at {} was read", path.display());
		assert_eq!(ours, theirs, "assets/gfx_presets.txt and the launcher's TABLE differ");
	}

	/// High is today's default picture (a new player's options), so the Preset row of a new player reads High.
	#[test]
	fn high_is_the_default_picture() {
		let (g, sharp) = defaults();
		assert_eq!(vals_of(g, sharp), table()[2]);
		assert_eq!(detect(g, sharp, true), 2);
	}

	#[test]
	fn applying_a_preset_reads_back_as_that_preset_sets_culling_on_and_leaves_display() {
		for start in [[0u8; 19], [1, 3, 2, 1, 3, 1, 2, 0, 2, 1, 3, 1, 2, 2, 2, 3, 1, 2, 1], defaults().0] {
			for (p, v) in table().iter().enumerate() {
				let mut g = start;
				apply_to(&mut g, *v);
				assert_eq!(detect(g, v.hud_sharp, v.texfilter), p as u8, "preset {p} from {start:?}");
				assert_eq!(vals_of(g, v.hud_sharp), *v);
				assert_eq!(g[3], start[3], "display mode stays");
				assert_eq!(g[9], 0, "every preset sets Culling On, also from Off");
			}
		}
	}

	/// One value changed away from a preset is Custom (unless the change lands on another preset); display mode alone is no change.
	#[test]
	fn any_other_value_is_custom() {
		let (g, sharp) = defaults();
		assert_eq!(detect(g, !sharp, true), 3, "HUD Original with the High picture");
		for row in [0usize, 1, 2, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 17, 18] {
			for to in 0..4u8 {
				let mut c = g;
				c[row] = to;
				let v = vals_of(c, sharp);
				let want = [2usize, 1, 0].into_iter().find(|&p| table()[p] == v).map_or(3, |p| p as u8);
				assert_eq!(detect(c, sharp, true), want, "row {row} byte {to}");
			}
		}
		let mut c = g;
		c[1] = 2;
		assert_eq!(detect(c, sharp, true), 3, "ambient occlusion Medium with the rest High");
		let mut off = g;
		off[9] = 1;
		assert_eq!(detect(off, sharp, true), 3, "High with Culling Off is Custom, so the row never claims a preset it would not apply");
		let mut w = g;
		w[3] = 1;
		assert_eq!(detect(w, sharp, true), 2, "fullscreen alone does not make it Custom");
	}

	/// Fur, Fire and Smoke are part of a preset (Low off, Medium low, High high), the Fur STYLE is not: it changes no preset, Fur alone does.
	#[test]
	fn fur_is_in_the_presets_and_the_style_is_not() {
		assert_eq!(table().map(|v| v.fur), [0, 1, 3], "Low off, Medium low, High high");
		assert_eq!(table().map(|v| (v.fire, v.smoke)), [(0, 0), (1, 1), (3, 3)], "Fire and Smoke follow the same ladder");
		let (g, sharp) = defaults();
		let mut long = g;
		long[16] = 1;
		assert_eq!(detect(long, sharp, true), 2, "High with Fur style Long is still High");
		for (row, byte) in [(15usize, 0u8), (15, 2), (15, 3), (17, 0), (17, 2), (17, 3), (18, 0), (18, 2), (18, 3)] {
			let mut c = g;
			c[row] = byte;
			assert_eq!(detect(c, sharp, true), 3, "High with row {row} byte {byte} is Custom");
		}
		for (p, v) in table().iter().enumerate() {
			let mut c = long;
			apply_to(&mut c, *v);
			assert_eq!((c[16], detect(c, v.hud_sharp, true)), (1, p as u8), "preset {p} leaves the style");
			assert_eq!(effects_of_matching(c, v.hud_sharp, true), [v.fur, v.fire, v.smoke], "preset {p}: the key-less file's fur, fire and smoke");
		}
		let mut custom = g;
		custom[1] = 2;
		assert_eq!(effects_of_matching(custom, sharp, true), [0; 3], "rows of no preset: Off");
	}

	/// B12 (fix round 3): the cases the launcher's Preset row also answers for a `pc_options.txt` without `fur` / `fire` / `smoke` (a file of
	/// v0.4 or older). The game's answer = the Preset row `show` computes from the rows `init` stores (`furopt::rows` -> `detect`) and the
	/// Fur / Fire / Smoke levels (0 Off, 1 Low, 2 Medium, 3 High) those rows hold. The table is in HANDOFF_FIX3.md "B12 cases".
	#[test]
	fn the_launcher_cases_for_a_file_without_the_effect_keys() {
		let v04 = |preset: &str| -> String { TABLE.lines().filter_map(|l| l.trim().strip_prefix(&format!("{preset}."))).filter(|l| !["fur=", "fire=", "smoke=", "snow=", "surfdetail=", "lavalook=", "weaponfx="].iter().any(|k| l.starts_with(k))).map(|l| format!("{l}\n")).collect() };
		let shown = |text: &str| {
			let o = PcOptions::parse(text);
			let g = furopt::rows(&o);
			(NAMES[detect(swap_rows(g), o.hud_sharp(), o.texfilter.unwrap_or(true)) as usize], [g[15], g[17], g[18]])
		};
		for p in PRESETS {
			let t = v04(p);
			assert_eq!(t.lines().count(), 15, "{p}: the v0.4 file has the 15 keys of that time");
			assert!(!t.contains("fur") && !t.contains("fire") && !t.contains("smoke"), "{p}: none of the three effect keys");
		}
		assert_eq!(shown(""), ("High", [3; 3]), "no file");
		assert_eq!(shown(&v04("low")), ("Low", [0; 3]), "v0.4 Low file");
		assert_eq!(shown(&v04("medium")), ("Medium", [1; 3]), "v0.4 Medium file");
		assert_eq!(shown(&v04("high")), ("High", [3; 3]), "v0.4 High file");
		let enhanced = |p: &str| v04(p).replace("lighting=classic", "lighting=enhanced");
		assert!(enhanced("high").contains("lighting=enhanced"), "the table's presets say lighting=classic");
		assert_eq!(shown(&enhanced("high")), ("Custom", [3; 3]), "v0.4 High file with Lighting Enhanced: Custom as in v0.4, effects High");
		assert_eq!(shown(&enhanced("medium")), ("Custom", [1; 3]), "v0.4 Medium file with Lighting Enhanced");
		assert_eq!(shown(&enhanced("low")), ("Custom", [0; 3]), "v0.4 Low file with Lighting Enhanced");
		assert_eq!(shown("water=low\nshadows=high\nsunrays=medium\n"), ("Custom", [0; 3]), "custom file");
		assert_eq!(shown("culling=off\nculling_off=kept\n"), ("Custom", [0; 3]), "Culling Off with the marker");
		assert_eq!(shown("culling=off\n"), ("High", [3; 3]), "culling=off WITHOUT the marker is a v0.4.0 leftover: reads On");
	}

	/// The host side: the player cycles the row, the rows and the HUD take the preset, the row shows what matches.
	#[test]
	fn choosing_sets_the_rows_and_a_changed_row_shows_custom() {
		let _g = crate::retail::pcopts::globals_guard();
		let (g, sharp) = defaults();
		let mut mem = Mem::new();
		for (a, b) in GROWS.iter().zip(g) {
			mem.wr8(*a, b);
		}
		let mut s = St { opts: PcOptions::new(), path: None, last: None, glast: Some(g), lang_seen: None, warned: false };
		pcctl::build_gfx(&mut mem, GTAB, &ROWS, sharp, false);
		choose(&mut mem, &mut s);
		show(&mut mem, &s);
		assert_eq!(mem.rd8(pcctl::PRESETB), 2, "a new player reads High");
		mem.wr8(pcctl::PRESETB, 0); // the player cycles to Low
		choose(&mut mem, &mut s);
		let got = GROWS.map(|a| mem.rd8(a));
		assert_eq!(vals_of(got, false), table()[0]);
		assert_eq!(s.glast, Some(got), "the stepping code sees no change");
		assert_eq!(pcctl::hud_sharp(&mut mem), Some(false), "Low wants the Original HUD");
		show(&mut mem, &s);
		assert_eq!(mem.rd8(pcctl::PRESETB), 0);
		// a row changes: Custom, with its 4th choice in the table
		mem.wr8(GROWS[1], 2);
		s.glast = Some(GROWS.map(|a| mem.rd8(a)));
		show(&mut mem, &s);
		assert_eq!(mem.rd8(pcctl::PRESETB), 3);
		assert_eq!(mem.rd32(GTAB + 24 + 20), pcctl::ID_CUSTOM);
	}

	#[test]
	fn snow_line_and_custom_check() {
		assert_eq!(snow_level_in("low.snow=off
high.snow=high", "low"), 0);
		assert_eq!(snow_level_in("high.snow=high", "low"), rac_engine::snow_option::MAX);
		let l = snow_levels();
		assert_eq!(with_snow(0, l[0]), 0);
		assert_eq!(with_snow(2, l[2]), 2);
		assert_eq!(with_snow(3, 0), 3);
		let other = if l[2] == 0 { 1 } else { 0 };
		assert_eq!(with_snow(2, other), 3, "a differing Snow & sand level is Custom");
	}

	/// [b104 BM-1] Surface detail: Low Off, Medium Detail, High Detail + Bump (= the default of a file without the key); a differing level is Custom.
	#[test]
	fn surface_detail_lines_and_custom_check() {
		assert_eq!(detail_levels(), [0, 1, 2], "Low Off, Medium Detail, High Detail + Bump");
		assert_eq!(detail_levels()[2], rac_engine::detail_option::from_opts(&PcOptions::parse("")), "High = a new player's setting");
		assert_eq!(detail_level_in("low.surfdetail=detail", "low"), 1);
		assert_eq!(detail_level_in("low.surfdetail=nonsense", "low"), rac_engine::detail_option::MAX, "a broken line = Detail + Bump");
		assert_eq!(detail_level_in("high.surfdetail=off", "low"), rac_engine::detail_option::MAX, "a missing line = Detail + Bump");
		let (s, d) = (snow_levels(), detail_levels());
		for p in 0..3u8 {
			assert_eq!(live_set(p, s[p as usize], d[p as usize], lava_levels()[p as usize], wfx_levels()[p as usize]), p, "preset {p} with its own levels");
			assert_eq!(live_set(p, s[p as usize], (d[p as usize] + 1) % 3, lava_levels()[p as usize], wfx_levels()[p as usize]), 3, "preset {p} with another Surface detail is Custom");
		}
		assert_eq!(live_set(3, s[0], d[0], 0, 0), 3);
		assert_eq!(lava_levels(), [0, 1, 1], "Low Original, Medium and High Enhanced");
		assert_eq!(live_set(2, s[2], d[2], 0, 1), 3, "a differing Lava level is Custom");
		// [b133 WD] Weapon effects: Low Original, Medium / High Enhanced (= a new file); a differing level is Custom.
		assert_eq!(wfx_levels(), [0, 1, 1]);
		assert_eq!(wfx_levels()[2], rac_engine::wfx_option::from_opts(&PcOptions::parse("")) as u8, "High = a new player's setting");
		assert_eq!(wfx_level_in("high.weaponfx=bogus", "high"), 1, "a broken line = Enhanced");
		assert_eq!(live_set(2, s[2], d[2], 1, 0), 3, "a differing Weapon effects level is Custom");
		assert_eq!(live_set(0, s[0], d[0], 0, 0), 0, "Low with Original weapon effects stays Low");
	}

	/// The levels as the tests know them: both keys present in the file.
	fn live_set(p: u8, snow: u8, detail: u8, lava: u8, wfx: u8) -> u8 {
		with_live_in(p, snow, detail, lava, wfx, false, false)
	}

	/// [b134 EN] A file without the `lavalook` / `weaponfx` keys keeps its preset: a missing key matches any level.
	#[test]
	fn missing_keys_keep_the_low_preset() {
		let (s, d) = (snow_levels(), detail_levels());
		assert_eq!(live_set(0, s[0], d[0], 1, 1), 3, "Low with both new rows Enhanced and the keys present is Custom");
		assert_eq!(with_live_in(0, s[0], d[0], 1, 1, true, true), 0, "both keys missing: still Low");
		assert_eq!(with_live_in(0, s[0], d[0], 1, 1, true, false), 3, "only the lava key missing: the weapon row still differs");
		assert_eq!(with_live_in(0, s[0], (d[0] + 1) % 3, 1, 1, true, true), 3, "a differing Surface detail is Custom anyway");
	}
}
