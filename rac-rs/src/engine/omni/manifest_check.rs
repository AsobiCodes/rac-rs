//! [b21 L, review B20 A-m1 / A-m2] Would OmniLoader file a mod folder under its manifest id, or under its FOLDER name? The loader keys a folder
//! by the manifest's id only when `check_manifest` passes (a format 2 mod: every rule of omniloader `manifest.rs`) or the manifest is a format 1
//! data pack with a text id; any other fault files it under the folder name. The first folder per key in folder-name order is the pick, so the
//! old-loader refusal (`old_loader::native_ids`) must know, for each folder, which key the loader gives it.
//!
//! This mirrors every CHEAP rule (JSON shapes, id / version / game / platform / path syntax, listed script files and `touch` file on disk). What
//! it cannot mirror cheaply (the content of `settings` and `presets`) gives `Verdict::Unsure`, and `key_of` then answers on the SAFE side
//! for the refusal [b22 A, review B21 A m1 / n3]: an unsure SCRIPT folder claims NO key (`Key::Unclaimed`): whichever of the two keys the loader
//! really gives it (its id or its folder name) it must not hide a native mod, and a script folder never needs a refusal itself. An unsure
//! NATIVE folder claims its id (`Key::Id`), so a native twin after it is refused. COST of that side: if the loader really rejects the unsure
//! native folder (a bad `settings` entry), a later valid script mod with the same id is the loader's pick, but its id is refused in the
//! binding as "needs a newer mod loader". That is this safe side, not a loader bug. Keep in step with omniloader `manifest.rs`.

use super::json::Json;
use std::path::Path;

/// How a manifest fares against the loader's checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
	/// The loader accepts it (a format 2 mod, or a format 1 data pack with a text id): the folder is keyed by the id.
	Valid,
	/// The loader rejects it: the folder is keyed by its folder name.
	Invalid,
	/// Passes every mirrored rule, but has `settings` / `presets` entries whose rules are not mirrored.
	Unsure,
}

const PLATFORMS: [&str; 6] = ["macos-arm64", "macos-x86_64", "linux-x86_64", "linux-aarch64", "windows-x86_64", "windows-arm64"];

fn is_mod_id(s: &str) -> bool {
	!s.is_empty()
		&& s.len() <= 64
		&& s.split('-').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()))
}

fn is_game_id(s: &str) -> bool {
	!s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

fn safe_relative_path(p: &str) -> bool {
	let p = p.strip_prefix("./").unwrap_or(p);
	!p.is_empty() && !p.starts_with('/') && !p.contains('\\') && !p.contains(':') && !p.contains('\0') && !p.contains("..") && p.split('/').all(|c| !c.is_empty() && c != ".")
}

fn safe_file_with_ext(p: &str, ext: &str) -> bool {
	safe_relative_path(p) && p.rsplit('/').next().is_some_and(|f| f.len() > ext.len() && f.ends_with(ext))
}

/// `0` or a number without leading zeros.
fn num(s: &str) -> Option<u64> {
	if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) || (s.len() > 1 && s.starts_with('0')) {
		return None;
	}
	s.parse().ok()
}

fn suffix_ok(s: &str) -> bool {
	!s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

/// `MAJOR.MINOR.PATCH`, an optional `-suffix`, an optional `+build` (omniloader `Version::parse`); `Some(has_suffix)`.
fn version(text: &str) -> Option<bool> {
	let text = match text.split_once('+') {
		Some((v, build)) => suffix_ok(build).then_some(v)?,
		None => text,
	};
	let (core, suffix) = match text.split_once('-') {
		Some((c, s)) => (c, Some(s)),
		None => (text, None),
	};
	let mut it = core.split('.');
	let (a, b, c) = (it.next()?, it.next()?, it.next()?);
	if it.next().is_some() || suffix.is_some_and(|s| !suffix_ok(s)) {
		return None;
	}
	num(a)?;
	num(b)?;
	num(c)?;
	Some(suffix.is_some())
}

/// `MAJOR.MINOR` (omniloader `Api::parse`).
fn api(text: &str) -> Option<(u64, u64)> {
	let (a, b) = text.split_once('.')?;
	let (a, b) = (num(a)?, num(b)?);
	(u32::try_from(a).is_ok() && u32::try_from(b).is_ok()).then_some((a, b))
}

/// `>=X.Y.Z` or `=X.Y.Z`, no suffix.
fn requirement(text: &str) -> bool {
	let rest = text.strip_prefix(">=").or_else(|| text.strip_prefix('='));
	rest.and_then(version) == Some(false)
}

fn is_text(j: &Json) -> bool {
	matches!(j, Json::Str(_))
}

fn hooks_ok(j: Option<&Json>) -> bool {
	match j {
		None => true,
		Some(Json::Arr(a)) => a.iter().all(|h| h.str().is_some_and(|s| !s.is_empty())),
		Some(_) => false,
	}
}

fn games_ok(j: Option<&Json>) -> bool {
	let Some(Json::Obj(o)) = j.filter(|j| !j.entries().is_empty()) else { return false };
	o.iter().all(|(g, v)| {
		is_game_id(&g.to_ascii_lowercase())
			&& matches!(v, Json::Arr(a) if !a.is_empty() && a.iter().all(|d| d.str().is_some_and(|s| is_game_id(&s.to_ascii_lowercase()))))
	})
}

/// `type`: Some(true) = native (the default), Some(false) = script, None = a fault.
fn kind_of(m: &Json) -> Option<bool> {
	match m.get("type") {
		None | Some(Json::Null) => Some(true),
		Some(Json::Str(s)) if s == "native" => Some(true),
		Some(Json::Str(s)) if s == "script" => Some(false),
		Some(_) => None,
	}
}

/// omniloader `check_code`: the `api`, `scripts` and `plugin` rules (listed script files must exist under `root`).
fn code_ok(m: &Json, native: bool, root: &Path) -> bool {
	let api_v = m.get("api").and_then(Json::str).and_then(api);
	if !native {
		if m.get("plugin").is_some() || !matches!(api_v, Some(_)) {
			return false;
		}
		if let Some((1, minor)) = api_v {
			if minor < 1 {
				return false;
			}
		}
		let Some(Json::Arr(list)) = m.get("scripts").filter(|s| !s.arr().is_empty()) else { return false };
		return list.iter().all(|p| p.str().is_some_and(|s| safe_file_with_ext(s, ".luau") && root.join(s).is_file()));
	}
	if m.get("scripts").is_some() {
		return false;
	}
	match m.get("plugin") {
		Some(plugin) => {
			api_v.is_some()
				&& matches!(plugin, Json::Obj(o) if !o.is_empty()
					&& o.iter().all(|(k, v)| PLATFORMS.contains(&k.as_str()) && v.str().is_some_and(safe_relative_path)))
		}
		None => !(m.get("api").and_then(Json::str).is_some() && api_v.is_none()),
	}
}

fn id_entries_ok(j: Option<&Json>, with_version: bool) -> bool {
	match j {
		None => true,
		Some(Json::Arr(a)) => a.iter().all(|r| {
			r.get("id").and_then(Json::str).is_some_and(is_mod_id)
				&& (!with_version || r.get("version").is_none_or(|v| v.str().is_some_and(requirement)))
		}),
		Some(_) => false,
	}
}

/// How the loader's checks take the manifest `j` of the folder `root`.
pub fn verdict(j: &Json, root: &Path) -> Verdict {
	if !matches!(j, Json::Obj(_)) {
		return Verdict::Invalid;
	}
	match j.get("format").and_then(Json::as_num).filter(|f| f.fract() == 0.0).map(|f| f as i64) {
		Some(2) => {}
		// a format 1 data pack: keyed by its id when it has a text one
		Some(1) => return if j.get("id").is_some_and(is_text) { Verdict::Valid } else { Verdict::Invalid },
		_ => return Verdict::Invalid,
	}
	let Some(native) = kind_of(j) else { return Verdict::Invalid };
	let id_ok = j.get("id").and_then(Json::str).is_some_and(is_mod_id);
	let name_ok = j.get("name").and_then(Json::str).is_some_and(|s| !s.is_empty());
	let version_ok = j.get("version").and_then(Json::str).is_some_and(|v| version(v).is_some());
	let texts_ok = ["author", "description", "license"].iter().all(|k| j.get(k).is_none_or(is_text));
	let homepage_ok = j.get("homepage").is_none_or(|h| h.str().is_some_and(|s| s.is_empty() || s.starts_with("https://")));
	let load_ok = j.get("load").is_none_or(|l| matches!(l, Json::Obj(_)));
	let touch_ok = match j.get("touch") {
		None | Some(Json::Null) => true,
		Some(t) => t.str().is_some_and(|s| safe_file_with_ext(s, ".json") && root.join(s).is_file()),
	};
	let ok = id_ok
		&& name_ok
		&& version_ok
		&& texts_ok
		&& homepage_ok
		&& games_ok(j.get("games"))
		&& code_ok(j, native, root)
		&& hooks_ok(j.get("hooks"))
		&& hooks_ok(j.get("optional_hooks"))
		&& id_entries_ok(j.get("requires"), true)
		&& id_entries_ok(j.get("conflicts"), false)
		&& load_ok
		&& touch_ok;
	if !ok {
		return Verdict::Invalid;
	}
	// `settings` / `presets`: a wrong shape is a fault; entries are not mirrored.
	let mut unsure = false;
	for k in ["settings", "presets"] {
		match j.get(k) {
			None => {}
			Some(Json::Arr(a)) => unsure |= !a.is_empty(),
			Some(_) => return Verdict::Invalid,
		}
	}
	if unsure { Verdict::Unsure } else { Verdict::Valid }
}

/// The key a folder claims in the loader's per-key pick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
	/// Filed under the manifest id.
	Id,
	/// Filed under the folder name (the manifest is rejected).
	Folder,
	/// Claims nothing (an unsure script folder, see the module doc); named so it is not read as `Option::None`.
	Unclaimed,
}

/// Which key does the loader file this folder under, answered on the safe side for the old-loader refusal (see the module doc): `Unsure`
/// counts as the id for a native mod and as no key for a script mod.
pub fn key_of(j: &Json, root: &Path) -> Key {
	match verdict(j, root) {
		Verdict::Valid => Key::Id,
		Verdict::Invalid => Key::Folder,
		Verdict::Unsure if kind_of(j) == Some(true) => Key::Id,
		Verdict::Unsure => Key::Unclaimed,
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::omni::json;
	use crate::omni::load::find_mods_checked;
	use crate::omni::old_loader::native_ids;

	const GAMES: &str = r#""games":{"rac1":["pal"]}"#;

	fn script(id: &str, extra: &str) -> String {
		format!(r#"{{"format":2,"id":"{id}","name":"N","version":"1.0.0","type":"script","api":"1.1",{GAMES},"scripts":["main.luau"]{extra}}}"#)
	}

	fn native(id: &str, extra: &str) -> String {
		format!(r#"{{"format":2,"id":"{id}","name":"N","version":"1.0.0","api":"1.20",{GAMES},"plugin":{{"windows-x86_64":"mod.dll"}}{extra}}}"#)
	}

	/// A fresh mods folder with the given (folder, manifest, files) entries.
	struct Mods(std::path::PathBuf);

	impl Mods {
		fn new(name: &str, mods: &[(&str, &str, &[&str])]) -> Mods {
			let d = std::env::temp_dir().join(format!("rac_manifest_check_{name}_{}", std::process::id()));
			let _ = std::fs::remove_dir_all(&d);
			for (folder, manifest, files) in mods {
				let f = d.join(folder);
				std::fs::create_dir_all(&f).unwrap();
				std::fs::write(f.join("omni-mod.json"), manifest).unwrap();
				for file in *files {
					std::fs::write(f.join(file), "-- x").unwrap();
				}
			}
			Mods(d)
		}
	}

	impl Drop for Mods {
		fn drop(&mut self) {
			let _ = std::fs::remove_dir_all(&self.0);
		}
	}

	/// The verdict for one manifest text, in a folder holding `main.luau`.
	fn one(text: &str) -> Verdict {
		let m = Mods::new(&format!("one{}", text.len()), &[("a", text, &["main.luau"])]);
		verdict(&json::parse(text).unwrap(), &m.0.join("a"))
	}

	#[test]
	fn a_good_manifest_is_valid_and_each_fault_is_not() {
		assert_eq!(one(&script("good-mod", "")), Verdict::Valid);
		assert_eq!(one(&native("good-mod", "")), Verdict::Valid);
		assert_eq!(one(r#"{"format":1,"id":"a-pack"}"#), Verdict::Valid, "a data pack with an id");
		assert_eq!(one(r#"{"format":2.0,"id":"x1","name":"N","version":"1.0.0-beta+7","type":"script","api":"1.1","games":{"RAC1":["PAL"]},"scripts":["./main.luau"]}"#), Verdict::Valid);
		let bad: &[(&str, String)] = &[
			("upper case id", script("Bad-Id", "")),
			("underscore id", script("bad_id", "")),
			("double hyphen", script("a--b", "")),
			("format as text", r#"{"format":"2","id":"a","name":"N","version":"1.0.0"}"#.into()),
			("format 3", r#"{"format":3,"id":"a"}"#.into()),
			("format 1 without id", r#"{"format":1,"name":"x"}"#.into()),
			("not an object", "[1]".into()),
			("no name", script("a", "").replace(r#""name":"N","#, "")),
			("empty name", script("a", "").replace(r#""name":"N""#, r#""name":"""#)),
			("no version", script("a", "").replace(r#""version":"1.0.0","#, "")),
			("bad version", script("a", "").replace("1.0.0", "1.0")),
			("leading zero version", script("a", "").replace("1.0.0", "1.00.0")),
			("missing script file", script("a", "").replace("main.luau", "gone.luau")),
			("script outside", script("a", "").replace("main.luau", "../main.luau")),
			("script not luau", script("a", "").replace("main.luau", "main.lua")),
			("no scripts", script("a", "").replace(r#","scripts":["main.luau"]"#, "")),
			("empty scripts", script("a", "").replace(r#"["main.luau"]"#, "[]")),
			("script mod with plugin", script("a", r#","plugin":{"windows-x86_64":"m.dll"}"#)),
			("script api 1.0", script("a", "").replace("1.1", "1.0")),
			("script without api", script("a", "").replace(r#""api":"1.1","#, "")),
			("native scripts", native("a", r#","scripts":["main.luau"]"#)),
			("native unknown platform", native("a", "").replace("windows-x86_64", "amiga")),
			("native plugin path", native("a", "").replace("mod.dll", "/mod.dll")),
			("native plugin without api", native("a", "").replace(r#""api":"1.20","#, "")),
			("native bad api text", native("a", "").replace("1.20", "one")),
			("type unknown", script("a", "").replace("script", "lua")),
			("no games", script("a", "").replace(GAMES, r#""x":1"#)),
			("empty games", script("a", "").replace(GAMES, r#""games":{}"#)),
			("games disc empty", script("a", "").replace(r#"["pal"]"#, "[]")),
			("games upper-case id with space", script("a", "").replace("rac1", "r c")),
			("author not text", script("a", r#","author":3"#)),
			("homepage http", script("a", r#","homepage":"http://x""#)),
			("hooks not a list", script("a", r#","hooks":"a""#)),
			("hooks empty entry", script("a", r#","hooks":[""]"#)),
			("optional hooks null", script("a", r#","optional_hooks":null"#)),
			("settings object", script("a", r#","settings":{}"#)),
			("presets text", script("a", r#","presets":"x""#)),
			("requires bad id", script("a", r#","requires":[{"id":"Bad"}]"#)),
			("requires bad version", script("a", r#","requires":[{"id":"b","version":"1.0.0"}]"#)),
			("requires suffix", script("a", r#","requires":[{"id":"b","version":">=1.0.0-x"}]"#)),
			("conflicts not a list", script("a", r#","conflicts":{}"#)),
			("load not an object", script("a", r#","load":[]"#)),
			("touch missing file", script("a", r#","touch":"t.json""#)),
		];
		for (what, text) in bad {
			assert_eq!(one(text), Verdict::Invalid, "{what}: {text}");
		}
		// optional things that pass
		let good = script("a", r#","author":"me","homepage":"","hooks":["rac1.x.y"],"requires":[{"id":"b","version":">=1.0.0"}],"conflicts":[{"id":"c"}],"load":{"after":["b"],"zzz":1},"settings":[],"presets":[]"#);
		assert_eq!(one(&good), Verdict::Valid);
	}

	#[test]
	fn settings_and_presets_entries_are_unsure_and_the_safe_side_decides() {
		let s = script("a", r#","settings":[{"key":"k"}]"#);
		let n = native("a", r#","presets":[{"id":"p"}]"#);
		assert_eq!(one(&s), Verdict::Unsure);
		assert_eq!(one(&n), Verdict::Unsure);
		let m = Mods::new("unsure", &[("a", &s, &["main.luau"]), ("b", &n, &[])]);
		let found = find_mods_checked(&m.0);
		assert_eq!(found[0].1, Key::Unclaimed, "an unsure script mod claims no key");
		assert_eq!(found[1].1, Key::Id, "an unsure native mod is taken as valid (counted under its id)");
	}

	/// Review B21 A m1: script folder `difficulty` (id `difficulty-lua`, settings = unsure) must not claim the key `difficulty`.
	#[test]
	fn an_unsure_script_folder_does_not_hide_a_later_native_mod() {
		let s = script("difficulty-lua", r#","settings":[{"key":"k"}]"#);
		let n = native("difficulty", "");
		let m = Mods::new("unsure_hide", &[("difficulty", &s, &["main.luau"]), ("difficulty2", &n, &[])]);
		let found = find_mods_checked(&m.0);
		assert_eq!(found[0].1, Key::Unclaimed);
		assert_eq!(native_ids(&found, None), vec!["difficulty".to_string()], "the native mod is still refused on a pre-1.9 loader");
		// the same without the unsure settings: the script mod is keyed `difficulty-lua`, the native one is the pick too
		let m = Mods::new("unsure_hide2", &[("difficulty", &script("difficulty-lua", ""), &["main.luau"]), ("difficulty2", &n, &[])]);
		assert_eq!(native_ids(&find_mods_checked(&m.0), None), vec!["difficulty".to_string()]);
	}

	/// The folder the loader picks per key decides, for each deeper fault of a script twin that sorts before the native one.
	#[test]
	fn a_script_twin_with_a_deeper_fault_does_not_hide_the_native_mod() {
		let nat = native("difficulty", "");
		let faults: &[(&str, String, &[&str])] = &[
			("script file missing", script("difficulty", ""), &[]),
			("id with upper case", script("Difficulty", ""), &["main.luau"]),
			("no name", script("difficulty", "").replace(r#""name":"N","#, ""), &["main.luau"]),
			("no version", script("difficulty", "").replace(r#""version":"1.0.0","#, ""), &["main.luau"]),
			("no games", script("difficulty", "").replace(GAMES, r#""x":1"#), &["main.luau"]),
			("bad type", script("difficulty", "").replace("script", "lua"), &["main.luau"]),
			("bad hooks", script("difficulty", r#","hooks":5"#), &["main.luau"]),
			("bad requires", script("difficulty", r#","requires":[{"id":"X"}]"#), &["main.luau"]),
			("not a list", script("difficulty", r#","conflicts":3"#), &["main.luau"]),
		];
		for (what, bad, files) in faults {
			let m = Mods::new(&format!("twin{}", what.len()), &[("a-difficulty", bad, files), ("difficulty", &nat, &[])]);
			let found = find_mods_checked(&m.0);
			assert_eq!(native_ids(&found, None), vec!["difficulty".to_string()], "{what}: the native folder is the loader's pick");
		}
		// a fully valid script twin first IS the pick: nothing is refused
		let m = Mods::new("twin_ok", &[("a-difficulty", &script("difficulty", ""), &["main.luau"]), ("difficulty", &nat, &[])]);
		assert!(native_ids(&find_mods_checked(&m.0), None).is_empty());
		// a native folder first stays the pick
		let m = Mods::new("twin_first", &[("difficulty", &nat, &[]), ("z-difficulty", &script("difficulty", ""), &["main.luau"])]);
		assert_eq!(native_ids(&find_mods_checked(&m.0), None), vec!["difficulty".to_string()]);
	}

	#[test]
	fn find_mods_checked_flags_match_the_verdicts() {
		let m = Mods::new(
			"flags",
			&[
				("a", &script("a", ""), &["main.luau"]),
				("b", &script("b", ""), &[]),
				("c", r#"{"format":1,"id":"c"}"#, &[]),
				("d", "not json", &[]),
			],
		);
		let flags: Vec<(String, Key)> = find_mods_checked(&m.0).into_iter().map(|(d, v)| (d.folder, v)).collect();
		assert_eq!(flags, vec![("a".into(), Key::Id), ("b".into(), Key::Folder), ("c".into(), Key::Id), ("d".into(), Key::Folder)]);
	}
}
