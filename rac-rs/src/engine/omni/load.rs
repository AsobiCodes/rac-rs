//! Finding the mods and the DLL, and starting the loader: the mods folder `<player dir>/mods/`, `omniloader.dll` next to the exe, the
//! binding (`omni/rac1.json` next to the exe, else the copy built into the exe), the plugins list, and the run-log lines.
//!
//! Nothing is loaded unless a mod folder (one with `omni-mod.json`) exists: no DLL, no hooks, no cost.

use super::binding::Binding;
use super::cabi::{Dll, Loader};
use super::host::{self, HostState};
use super::layout;
use super::old_loader;
use super::json::{self, Json};
use super::Omni;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;

/// The ONE mods folder (texture packs, script and native mods, `active.txt`, `settings.json`): `RAC_MODS_DIR`, else `<install root>/mods`
/// (`texpack::mods::mods_root`), else, outside an install (dev lanes, tests), `<player dir>/mods`.
pub fn mods_dir() -> PathBuf {
	crate::texpack::mods::mods_root().unwrap_or_else(|| crate::pcopts::player_dir().join("mods"))
}

pub(super) fn exe_dir() -> Option<PathBuf> {
	std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}

/// The loader library's file name on this platform (the messages name it, the player looks for it next to the exe).
pub(super) fn lib_name() -> &'static str {
	if cfg!(windows) { "omniloader.dll" } else { "libomniloader.so" }
}

/// RAC_OMNI_DLL=path, else the loader library next to the exe.
pub(super) fn dll_path() -> Option<PathBuf> {
	if let Some(p) = std::env::var_os("RAC_OMNI_DLL") {
		return Some(PathBuf::from(p));
	}
	Some(exe_dir()?.join(lib_name()))
}

/// Linux: whether a mod loader can run: not switched off (`RAC_OMNI=0`) and its library next to the exe (or `RAC_OMNI_DLL`). The Mods
/// pages offer script / native mods only then; texture packs never need it. (Upstream publishes the loader for Windows only.)
#[cfg(target_os = "linux")]
pub fn loader_present() -> bool {
	if std::env::var("RAC_OMNI").is_ok_and(|v| v == "0") {
		return false;
	}
	dll_path().is_some_and(|p| p.is_file())
}

/// `omni/<game>.json` next to the exe, else the binding built into the exe (`Game::binding`).
fn binding_text() -> String {
	let g = super::game::get();
	exe_dir().map(|d| d.join("omni").join(format!("{}.json", g.id()))).and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_else(|| g.binding.to_string())
}

/// One mod folder: its name, the manifest's id (the folder name when it has none) and whether it is a native mod (a `plugin` library table or
/// `"type": "native"`).
#[derive(Clone, Debug, PartialEq)]
pub struct ModDir {
	pub folder: String,
	pub id: String,
	pub native: bool,
}

/// Is this manifest text a native mod's?
pub fn is_native_manifest(j: &Json) -> bool {
	j.get("plugin").is_some() || j.get("type").and_then(Json::str) == Some("native")
}

/// Under which key would OmniLoader file this folder? Every cheap rule of its `check_manifest` is mirrored in `manifest_check.rs` [b21 L];
/// what cannot be mirrored is answered on the safe side for the old-loader refusal (`Key::Unclaimed` for an unsure script folder, [b22 A]).
fn loader_key(j: &Json, root: &Path) -> super::manifest_check::Key {
	super::manifest_check::key_of(j, root)
}

/// The mod folders under `dir`, in folder-name order.
pub fn find_mods(dir: &Path) -> Vec<ModDir> {
	find_mods_checked(dir).into_iter().map(|(m, _)| m).collect()
}

/// `find_mods` with, per folder, the key the loader files it under (`loader_key`).
pub fn find_mods_checked(dir: &Path) -> Vec<(ModDir, super::manifest_check::Key)> {
	let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
	let mut out = Vec::new();
	for e in rd.flatten() {
		let Some(manifest) = super::modset::manifest_file(&e.path()) else { continue };
		let Ok(text) = std::fs::read_to_string(&manifest) else { continue };
		let folder = e.file_name().to_string_lossy().into_owned();
		let parsed = json::parse(&text).ok();
		let id = parsed.as_ref().and_then(|j| j.get("id").and_then(Json::str).map(str::to_string)).unwrap_or_else(|| folder.clone());
		let key = parsed.as_ref().map_or(super::manifest_check::Key::Folder, |j| loader_key(j, &e.path()));
		out.push((ModDir { folder, id, native: parsed.as_ref().is_some_and(is_native_manifest) }, key));
	}
	out.sort_by(|a, b| a.0.folder.cmp(&b.0.folder));
	out
}

fn esc(s: &str) -> String {
	s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// plugins.json for these ids, in this order, all enabled, no settings (the defaults of each mod's manifest).
pub fn plugins_json(ids: &[String]) -> String {
	let list: Vec<String> = ids.iter().map(|i| format!("{{\"id\":\"{}\",\"enabled\":true}}", esc(i))).collect();
	format!("{{\"format\":1,\"mods\":[{}]}}", list.join(","))
}

/// The run-log lines for a status.json text: `omni: N mods loaded (ids)`, then one line per mod that did not load.
pub fn status_lines(status: &str) -> Vec<String> {
	let Ok(j) = json::parse(status) else { return vec!["omni: status.json did not parse".to_string()] };
	let (mut loaded, mut other) = (Vec::new(), Vec::new());
	for m in j.get("mods").map_or(&[][..], Json::arr) {
		let id = m.get("id").and_then(Json::str).unwrap_or("?");
		match m.get("state").and_then(Json::str).unwrap_or("?") {
			"loaded" => loaded.push(id.to_string()),
			st => other.push(format!("omni: mod {id} {st}: {}", m.get("reason").and_then(Json::str).unwrap_or("no reason given"))),
		}
	}
	let mut out = vec![format!("omni: {} mods loaded ({})", loaded.len(), loaded.join(", "))];
	out.extend(other);
	out
}

/// How many mods status.json says are loaded.
pub fn loaded_count(status: &str) -> usize {
	let Ok(j) = json::parse(status) else { return 0 };
	j.get("mods").map_or(&[][..], Json::arr).iter().filter(|m| m.get("state").and_then(Json::str) == Some("loaded")).count()
}

/// Starts OmniLoader for this disc, or None (no mods, RAC_OMNI=0, no DLL, DLL or binding trouble: each said in the run log
/// except the first two, which are the normal case).
pub fn start(ntsc: bool, c: &mut ee_oracle::cpu::Cpu) -> Option<Omni> {
	if std::env::var("RAC_OMNI").is_ok_and(|v| v == "0") {
		return None;
	}
	let dir = mods_dir();
	let checked = find_mods_checked(&dir);
	let found: Vec<ModDir> = checked.iter().map(|(m, _)| m.clone()).collect();
	if found.is_empty() {
		return None;
	}
	let Some(path) = dll_path().filter(|p| p.is_file()) else {
		eprintln!("omni: {} mod folder(s) in {} but {} is not next to the exe: mods are off", found.len(), dir.display(), lib_name());
		return None;
	};
	// What to load (omni/plugins.rs): the mods `active.txt` switches on (or an explicit plugins.json), with the values of settings.json.
	for d in super::plugins::duplicates(&found) {
		eprintln!("omni: folder {} has the mod id {} of an earlier folder: ignored", d.folder, d.id);
	}
	let plan = super::plugins::plan(&dir, &found);
	if plan.explicit {
		eprintln!("omni: {} is used as it is: it overrides mods/active.txt and the Load mods tick", dir.join("plugins.json").display());
	}
	if plan.enabled.is_empty() && !plan.explicit {
		eprintln!("omni: {} mod folder(s) in {}, none switched on (mods/active.txt): mods are off", found.len(), dir.display());
		return None;
	}
	let native = found.iter().any(|m| m.native && plan.enabled.contains(&m.id));
	let (disc, note) = layout::disc_string(&super::game::get().discs, ntsc, std::env::var("RAC_OMNI_DISC").ok().as_deref(), native);
	if let Some(n) = layout::note_for(super::game_ext::data_disc(ntsc), note) {
		eprintln!("omni: {n}");
	}
	let _held = super::lock::enter();
	let result = (|| -> Result<Omni, String> {
		let dll = Dll::open(&path)?;
		let text = binding_text();
		// [J2E3] A disc whose native mods cannot run (R&C1 JP: no JP data map): every switched-on native mod is refused with the reason
		// (the binding's `refuse_mods`, which the host and the loader both read); script mods load as usual.
		let text = match super::game_ext::native_refusal().filter(|_| native) {
			Some(why) => {
				let ids: Vec<&str> = found.iter().filter(|m| m.native && plan.enabled.contains(&m.id)).map(|m| m.id.as_str()).collect();
				ids.iter().for_each(|id| eprintln!("omni: native mod {id} {why}")); // the binding's wording: "<id> <reason>"
				refuse_in_binding(&text, &ids, why)?
			}
			None => text,
		};
		// [b17 L, review b16 M1] A loader before ABI 1.9 serves native thunks / handles only on its loading thread: every switched-on native
		// mod (hooking or not) would skip the game's code on the game thread and fault. Those are refused with the reason (old_loader.rs
		// [b18 B m1]); script mods load. A 1.9 loader refuses nothing. (An id refused above keeps its first reason.)
		old_loader::record(dll.minor(), &checked);
		let old = old_loader::refused_ids(dll.minor(), &checked, &plan.enabled);
		let text = if old.is_empty() {
			text
		} else {
			eprintln!("{}", old_loader::log_line(dll.minor(), &dll.version(), &old));
			let ids: Vec<&str> = old.iter().map(String::as_str).collect();
			refuse_in_binding(&text, &ids, &old_loader::reason(dll.minor(), &dll.version()))?
		};
		// [JP gaps] a disc whose core data moves (R&C1 Japan): the pack maps the binding's absolute addresses once (game_ext::set_abs_map)
		let text = match super::game_ext::abs_map() {
			Some(f) => layout::map_abs(&text, f)?,
			None => text,
		};
		let binding = Binding::parse(&text)?;
		let state: &'static HostState = Box::leak(Box::new(HostState { binding, ntsc, disc }));
		let h = host::make(state);
		let cfg = host::config(&dir.join("status.json"));
		// The loader picks absolute field addresses by the disc string; our data layout is the "ntsc" column on both discs (layout.rs; R&C2's
		// PAL binding has the same address in both columns). [b84 I] A loader told "ntsc2" (R&C2 USA) finds the "ntsc" column under that name.
		let for_loader = match disc {
			"pal" => layout::pal_as_ntsc(&text)?,
			"ntsc2" => layout::ntsc2_as_ntsc(&text)?,
			_ => text,
		};
		super::native_host::set_ram(c);
		let loader = Loader::create(dll, &for_loader, &h, &cfg)?;
		// The mods' main scripts run now (the format: "at the game's start"): the machine exists, so `omni.read` / `write` in a main script see its RAM.
		// ABI 1.2: the folder of the per-save slot files, set BEFORE omni_load (a DLL without the export has no per-save store).
		loader.storage_dir(&crate::pcopts::player_dir().join("omni"));
		super::input::begin_load();
		let loaded = super::host::scope(c, || loader.load(&dir, &plan.text));
		super::input::end_load(loaded.is_ok());
		if let Err(e) = loaded {
			// `omni_load` may have installed hook points and started native plugins before it failed: nothing of the DLL is unloaded under
			// them. The loader stays (like a loaded one) and its hooks go back to the game's code.
			super::hooks::deactivate_all();
			std::mem::forget(loader);
			return Err(e);
		}
		let mods = loaded_count(&loader.status());
		Ok(Omni { loader, state, ticks: AtomicU64::new(0), native, mods, events: Default::default() })
	})();
	match result {
		Ok(o) => {
			eprintln!("omni: OmniLoader {} from {}, {} disc, mods are told \"{disc}\"", o.loader.version(), path.display(), if ntsc { "NTSC" } else { "PAL" });
			let status = o.loader.status();
			for l in status_lines(&status) {
				eprintln!("{l}");
			}
			super::hooks::installed(&o);
			super::newgame::install(&o);
			super::clash::after_load(&dir, &found, &status, &dir.join("status.json"));
			Some(o)
		}
		Err(e) => {
			eprintln!("omni: mods are off: {e}");
			None
		}
	}
}

/// [J2E3] The binding text with `ids` added to its top-level `refuse_mods` (id -> reason; created when missing). An id the binding already
/// refuses keeps its own reason.
pub fn refuse_in_binding(text: &str, ids: &[&str], why: &str) -> Result<String, String> {
	let mut j = json::parse(text)?;
	let Json::Obj(top) = &mut j else { return Err("the binding is not an object".into()) };
	if !top.iter().any(|(k, _)| k == "refuse_mods") {
		top.push(("refuse_mods".into(), Json::Obj(Vec::new())));
	}
	for (k, v) in top.iter_mut() {
		if let ("refuse_mods", Json::Obj(r)) = (k.as_str(), v) {
			for id in ids {
				if !r.iter().any(|(k, _)| k == id) {
					r.push((id.to_string(), Json::Str(why.to_string())));
				}
			}
		}
	}
	Ok(j.to_text())
}

#[cfg(test)]
mod refuse_tests {
	use super::*;

	/// [J2E3] The refused ids land in `refuse_mods` (created when missing), an existing reason stays, the rest of the text is kept.
	#[test]
	fn native_refusal_lands_in_refuse_mods() {
		let t = refuse_in_binding(r#"{"game":"rac1"}"#, &["xbox-icons", "lock-strafe"], "no JP map").unwrap();
		let j = json::parse(&t).unwrap();
		let r = j.get("refuse_mods").expect("refuse_mods");
		assert_eq!(r.get("xbox-icons").and_then(Json::str), Some("no JP map"));
		assert_eq!(r.get("lock-strafe").and_then(Json::str), Some("no JP map"));
		assert_eq!(j.get("game").and_then(Json::str), Some("rac1"));
		let t2 = refuse_in_binding(r#"{"refuse_mods":{"difficulty":"own"}}"#, &["difficulty", "ammo-max"], "no JP map").unwrap();
		let j2 = json::parse(&t2).unwrap();
		let r2 = j2.get("refuse_mods").unwrap();
		assert_eq!(r2.get("difficulty").and_then(Json::str), Some("own"));
		assert_eq!(r2.get("ammo-max").and_then(Json::str), Some("no JP map"));
	}
}
