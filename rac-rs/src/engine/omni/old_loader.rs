//! [b17 L, b18 B, b20 B3] A new game beside an OLD loader library. A loader before ABI 1.9 serves native thunks (a hook's `original`, a game
//! function) and handles only on the thread that loaded the mods; this game runs them on its game thread, where such a loader gives 0 for
//! every thunk and fails every handle lookup: a native mod that hooks skips the game's own code under its hooks and the game faults (seen:
//! R&C1 lock-strafe + difficulty, R&C2 difficulty / ng-plus-plus). A hook the manifest does not list is only warned about by the loader
//! and installed all the same, and a hook-less native mod's game-thread calls do nothing there, so with such a loader EVERY switched-on
//! native mod is refused with a reason (the binding's `refuse_mods`, load.rs `start`); script mods load as usual. A 1.9 loader changes
//! nothing.
//!
//! The menus ask `refuses(id)` to show the reason on a mod's row: the answer `start` recorded, else (no load yet) a probe. The probe reads
//! the mods folder FIRST and opens the library only when the folder holds a native mod (a Mods tab with no native mod never loads the
//! DLL). The answer is refreshed every few seconds (a mod copied in while the game runs, a library file replaced on disk while the game runs: a module this process
//! already loaded stays loaded, so the same minor is read again; the stamp re-probe matters for a library not loaded yet).

use super::load::ModDir;
use super::manifest_check::Key;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

/// The first loader ABI minor that serves native thunks and handles on the calling (game) thread.
pub const THUNKS_ON_CALLER_MINOR: u32 = 9;

/// A loader of this minor ABI step breaks native mods.
pub fn too_old(minor: u32) -> bool {
	minor < THUNKS_ON_CALLER_MINOR
}

/// A mod folder and the key OmniLoader files it under (`load::find_mods_checked`).
pub type Found = (ModDir, Key);

/// The ids of the native mods in `found` (folder order, each id once), all of them when `enabled` is None, else only those in `enabled`.
/// The loader keys each folder by its manifest id when the manifest is valid, else by the FOLDER name, and keeps the FIRST folder per key
/// in folder-name order (omniloader registry.rs `Discovered::id`, loader.rs `or_insert`). So an id counts as native only when the folder
/// the loader would pick for it is native [b20 B3, review B19 A m1]: a valid script mod ahead of a native folder with the same id wins and
/// loads (not refused), a broken script manifest ahead of it is filed under its folder name and the native folder stays the pick (refused).
pub fn native_ids(found: &[Found], enabled: Option<&[String]>) -> Vec<String> {
	let mut picked: Vec<(String, bool)> = Vec::new();
	for (m, k) in found {
		// An unsure script folder claims no key [b22 A, review B21 A m1]: it cannot hide a native mod whichever key the loader gives it.
		let key = match k {
			Key::Id => &m.id,
			Key::Folder => &m.folder,
			Key::Unclaimed => continue,
		};
		if !picked.iter().any(|(k, _)| k == key) {
			picked.push((key.clone(), m.native));
		}
	}
	picked.into_iter().filter(|(k, native)| *native && enabled.is_none_or(|e| e.contains(k))).map(|(k, _)| k).collect()
}

/// The ids a loader of `minor` must refuse among the enabled mods (none from a 1.9 or newer loader): every native mod.
pub fn refused_ids(minor: u32, found: &[Found], enabled: &[String]) -> Vec<String> {
	if !too_old(minor) {
		return Vec::new();
	}
	native_ids(found, Some(enabled))
}

/// The refusal reason, in the binding's wording "<id> <reason>" (the loader's status and the run log put the id in front).
pub fn reason(minor: u32, version: &str) -> String {
	format!(
		"needs a newer mod loader: the {} next to the game ({version}, interface 1.{minor}) serves native mods on the wrong thread, which breaks the game's own code; update it with the launcher (interface 1.{THUNKS_ON_CALLER_MINOR} or newer)",
		super::load::lib_name()
	)
}

/// The one log line `start` writes when it refuses mods for this reason.
pub fn log_line(minor: u32, version: &str, ids: &[String]) -> String {
	format!(
		"omni: {} {version} speaks interface 1.{minor} (older than 1.{THUNKS_ON_CALLER_MINOR}): native mods refused: {}",
		super::load::lib_name(),
		ids.join(", ")
	)
}

/// A library file's identity for the cache: its size and modification time.
type Stamp = (u64, Option<SystemTime>);

fn stamp_of(path: &Path) -> Option<Stamp> {
	let m = std::fs::metadata(path).ok()?;
	Some((m.len(), m.modified().ok()))
}

/// What is known about the library next to the exe: its minor (None = not read yet, no native mod needed it, or `failed`) and the native mods in the
/// mods folder (all, switched on or not, so a row shows the note before the player switches the mod on). `ids` is empty for a 1.9 or
/// newer loader.
#[derive(Clone, Debug, Default, PartialEq)]
struct Known {
	minor: Option<u32>,
	stamp: Option<Stamp>,
	/// The probe of the file with this `stamp` did not load: it is NOT retried for the session while the file's size AND modification time stay
	/// the same (`refresh_from`); a replaced library (other size or mtime) is probed again [b19 B2, review m2].
	failed: bool,
	ids: Vec<String>,
}

/// The cache and when it was made.
static KNOWN: Mutex<Option<(Known, Instant)>> = Mutex::new(None);

/// How long the menus' answer is reused before the folder and the library are looked at again.
const REFRESH: Duration = Duration::from_secs(3);

/// `start` records what it found (the DLL it opened, every native mod of the folder).
pub fn record(minor: u32, found: &[Found]) {
	let all = native_ids(found, None);
	let stamp = super::load::dll_path().and_then(|p| stamp_of(&p));
	let ids = refused_ids(minor, found, &all);
	*KNOWN.lock().unwrap_or_else(|e| e.into_inner()) = Some((Known { minor: Some(minor), stamp, failed: false, ids }, Instant::now()));
}

/// The minor ABI step of the loader library at `path`, read without starting it (0 when it has no `omni_abi_minor`, None when it does
/// not load).
fn probe_minor(path: &Path) -> Option<u32> {
	// SAFETY: loading OmniLoader's library; its initialisers only set up Rust statics (as cabi.rs `Dll::open`).
	let lib = unsafe { libloading::Library::new(path) }.ok()?;
	// SAFETY: the declared type is the signature in omniloader.h; an ABI 1.0 library does not export it.
	let f = unsafe { lib.get::<unsafe extern "C" fn() -> u32>(b"omni_abi_minor\0") }.ok();
	// SAFETY: plain function without arguments.
	let minor = f.map_or(0, |f| unsafe { f() });
	// Kept loaded, never unloaded under its own statics (`start` opens the same library anyway when a mod is switched on).
	std::mem::forget(lib);
	Some(minor)
}

/// The answer from the mods folder `found` and the library `dll` (None = no library file), starting from the earlier answer `prev`.
/// The library is opened (`probe`) only when some native mod is installed and its minor is not known for this very file.
fn refresh_from(prev: Option<&Known>, found: &[Found], dll: Option<&Path>, probe: &dyn Fn(&Path) -> Option<u32>) -> Known {
	let all = native_ids(found, None);
	let none = Known { minor: None, stamp: None, failed: false, ids: Vec::new() };
	let Some(path) = dll else { return none };
	if all.is_empty() {
		return Known { stamp: stamp_of(path), ..none };
	}
	let stamp = stamp_of(path);
	let minor = match prev {
		Some(p) if p.minor.is_some() && p.stamp == stamp => p.minor,
		Some(p) if p.failed && p.stamp == stamp => None,
		_ => probe(path),
	};
	let Some(minor) = minor else { return Known { stamp, failed: true, ..none } };
	Known { minor: Some(minor), stamp, failed: false, ids: refused_ids(minor, found, &all) }
}

fn probe_now(prev: Option<&Known>) -> Known {
	if std::env::var("RAC_OMNI").is_ok_and(|v| v == "0") {
		return Known::default();
	}
	let found = super::load::find_mods_checked(&super::load::mods_dir());
	let dll: Option<PathBuf> = super::load::dll_path().filter(|p| p.is_file());
	refresh_from(prev, &found, dll.as_deref(), &probe_minor)
}

/// Is the mod `id` refused because the loader library next to the exe is too old? (For the Mods rows; answered from the cache, which is
/// made again after a few seconds. No library, `RAC_OMNI=0` or no native mod = nothing refused.)
pub fn refuses(id: &str) -> bool {
	let mut k = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
	if k.as_ref().is_none_or(|(_, at)| at.elapsed() >= REFRESH) {
		let fresh = probe_now(k.as_ref().map(|(known, _)| known));
		*k = Some((fresh, Instant::now()));
	}
	k.as_ref().is_some_and(|(known, _)| known.ids.iter().any(|i| i == id))
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::cell::Cell;

	fn md(folder: &str, id: &str, native: bool) -> Found {
		(ModDir { folder: folder.into(), id: id.into(), native }, Key::Id)
	}

	/// A folder whose manifest the loader does not take as valid (it files the folder under its folder name).
	fn bad(folder: &str, id: &str, native: bool) -> Found {
		(ModDir { folder: folder.into(), id: id.into(), native }, Key::Folder)
	}

	fn tmp_dll(name: &str, body: &[u8]) -> PathBuf {
		let d = std::env::temp_dir().join(format!("rac_old_loader_{name}_{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&d);
		std::fs::create_dir_all(&d).unwrap();
		let p = d.join("omniloader.dll");
		std::fs::write(&p, body).unwrap();
		p
	}

	#[test]
	fn an_old_loader_refuses_every_enabled_native_mod() {
		let found = vec![
			md("lock-strafe", "lock-strafe", true),
			md("diff", "difficulty", true),
			md("xbox-icons", "xbox-icons", true), // hook-less: refused too (review A m1)
			md("button-swap", "button-swap", false),
			md("off-mod", "off-mod", true),
		];
		let enabled: Vec<String> = ["lock-strafe", "difficulty", "xbox-icons", "button-swap"].iter().map(|s| s.to_string()).collect();
		let want = vec!["lock-strafe".to_string(), "difficulty".to_string(), "xbox-icons".to_string()];
		assert_eq!(refused_ids(8, &found, &enabled), want, "found order; script and switched-off mods stay");
		assert_eq!(refused_ids(0, &found, &enabled).len(), 3, "an ABI 1.0 loader too");
		assert!(refused_ids(9, &found, &enabled).is_empty(), "a 1.9 loader refuses nothing");
		assert!(refused_ids(10, &found, &enabled).is_empty());
		assert!(refused_ids(8, &[md("s", "s", false)], &["s".to_string()]).is_empty(), "script mods never");
	}

	#[test]
	fn a_duplicate_id_folder_counts_once() {
		let found = vec![md("a", "difficulty", true), md("b", "difficulty", true), md("c", "ammo-max", true)];
		assert_eq!(native_ids(&found, None), vec!["difficulty".to_string(), "ammo-max".to_string()]);
	}

	#[test]
	fn the_folder_the_loader_picks_decides() {
		let on = |id: &str| vec![id.to_string()];
		// valid script first, native second: the loader loads the script one (batch 19 tour D6): nothing refused
		let found = vec![md("a-script", "difficulty", false), md("difficulty", "difficulty", true)];
		assert!(native_ids(&found, None).is_empty());
		assert!(refused_ids(8, &found, &on("difficulty")).is_empty());
		// broken script first (filed under its folder name), native second: the native one is the pick
		let found = vec![bad("a-old", "difficulty", false), md("difficulty", "difficulty", true)];
		assert_eq!(native_ids(&found, None), on("difficulty"));
		assert_eq!(refused_ids(8, &found, &on("difficulty")), on("difficulty"));
		assert!(refused_ids(9, &found, &on("difficulty")).is_empty(), "a 1.9 loader refuses nothing");
		assert!(refused_ids(8, &found, &on("other")).is_empty());
		// native first, valid script second: native wins
		let found = vec![md("a-native", "difficulty", true), md("b-script", "difficulty", false)];
		assert_eq!(refused_ids(8, &found, &on("difficulty")), on("difficulty"));
		// two scripts only
		assert!(refused_ids(8, &[md("a", "x", false), md("b", "x", false)], &on("x")).is_empty());
		// a broken native folder is filed under its folder name, not under its manifest id
		let found = vec![bad("n", "difficulty", true)];
		assert_eq!(native_ids(&found, None), on("n"));
	}

	#[test]
	fn a_failed_probe_is_not_repeated_for_the_same_file() {
		// review m2
		let dll = tmp_dll("failed", b"broken");
		let opened = Cell::new(0);
		let probe = |_: &Path| {
			opened.set(opened.get() + 1);
			None
		};
		let native = vec![md("n", "difficulty", true)];
		let k = refresh_from(None, &native, Some(&dll), &probe);
		assert!(k.ids.is_empty() && k.failed && opened.get() == 1);
		let k = refresh_from(Some(&k), &native, Some(&dll), &probe);
		assert!(k.ids.is_empty() && k.failed);
		assert_eq!(opened.get(), 1, "same size + mtime: no second LoadLibrary");
		std::fs::write(&dll, b"a longer, replaced file").unwrap();
		let k = refresh_from(Some(&k), &native, Some(&dll), &probe);
		assert_eq!(opened.get(), 2, "file changed: probed again");
		assert!(k.failed);
		let _ = std::fs::remove_dir_all(dll.parent().unwrap());
	}

	#[test]
	fn the_reason_and_the_log_line_name_the_interface() {
		let r = reason(8, "0.2.2");
		assert!(r.starts_with("needs a newer mod loader"));
		assert!(r.contains("interface 1.8") && r.contains("1.9 or newer") && r.contains("0.2.2"));
		let l = log_line(8, "0.2.2", &["lock-strafe".into(), "difficulty".into()]);
		assert!(l.starts_with("omni: ") && l.contains("1.8") && l.ends_with("lock-strafe, difficulty"));
		assert!(!l.contains('\n'));
	}

	#[test]
	fn the_library_is_not_opened_without_a_native_mod() {
		let dll = tmp_dll("nonative", b"x");
		let opened = Cell::new(0);
		let probe = |_: &Path| {
			opened.set(opened.get() + 1);
			Some(8)
		};
		let scripts = vec![md("s", "s", false)];
		let k = refresh_from(None, &scripts, Some(&dll), &probe);
		assert!(k.ids.is_empty());
		assert_eq!(opened.get(), 0, "Mods tab with only script mods: the DLL stays untouched");
		let k = refresh_from(None, &[], Some(&dll), &probe);
		assert!(k.ids.is_empty() && opened.get() == 0, "empty folder");
		let native = vec![md("n", "ng-plus-plus", true), md("x", "xbox-icons", true)];
		let k = refresh_from(None, &native, Some(&dll), &probe);
		assert_eq!(opened.get(), 1);
		assert_eq!(k.ids, vec!["ng-plus-plus".to_string(), "xbox-icons".to_string()], "hook-less too");
		// a new mod in the folder: same file, no second open, the ids follow the folder
		let more = vec![md("n", "ng-plus-plus", true), md("x", "xbox-icons", true), md("l", "lock-strafe", true)];
		let k2 = refresh_from(Some(&k), &more, Some(&dll), &probe);
		assert_eq!(opened.get(), 1, "the minor of the same file is reused");
		assert_eq!(k2.ids.len(), 3);
		// a library that is gone or unreadable: nothing refused
		assert!(refresh_from(None, &native, None, &probe).ids.is_empty());
		assert!(refresh_from(None, &native, Some(&dll), &|_| None).ids.is_empty());
		let _ = std::fs::remove_dir_all(dll.parent().unwrap());
	}

	#[test]
	fn a_swapped_library_is_probed_again() {
		let dll = tmp_dll("swap", b"old");
		let minor = Cell::new(8);
		let opened = Cell::new(0);
		let probe = |_: &Path| {
			opened.set(opened.get() + 1);
			Some(minor.get())
		};
		let native = vec![md("n", "difficulty", true)];
		let k = refresh_from(None, &native, Some(&dll), &probe);
		assert_eq!(k.ids, vec!["difficulty".to_string()]);
		std::fs::write(&dll, b"a newer, longer library").unwrap();
		minor.set(9);
		let k = refresh_from(Some(&k), &native, Some(&dll), &probe);
		assert_eq!(opened.get(), 2, "size changed: read again");
		assert!(k.ids.is_empty(), "the 1.9 library refuses nothing");
		let _ = std::fs::remove_dir_all(dll.parent().unwrap());
	}

	#[test]
	fn the_recorded_answer_serves_the_menus() {
		let found = vec![md("ng", "ng-plus-plus", true), md("xi", "xbox-icons", true), md("sc", "script", false)];
		record(8, &found);
		assert!(refuses("ng-plus-plus"), "switched on or not, the row shows the note");
		assert!(refuses("xbox-icons"), "hook-less native mods too");
		assert!(!refuses("script"));
		record(9, &found);
		assert!(!refuses("ng-plus-plus"));
	}
}
