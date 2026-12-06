//! Script-mod settings changed from the game's Mods pages while the game runs (retail/pcmods.rs): the rows ask for the mods the loader
//! has running (`loaded`) and queue a change (`queue`); the next logic tick applies it (`apply`, with the machine in scope as every call
//! into the DLL has), so `omni.setting(key)` returns the new value at once and the mod's `"setting"` callbacks run.
use super::json::{self, Json};
use super::{host, lock, Omni};
use ee_oracle::cpu::Cpu;
use std::sync::Mutex;

/// (mod id, key, new value as JSON text).
static PENDING: Mutex<Vec<(String, String, String)>> = Mutex::new(Vec::new());

/// A mod the loader runs: its settings declarations, each with its current `"value"`.
#[derive(Clone, Debug)]
pub struct Loaded {
	pub id: String,
	pub settings: Vec<Json>,
}

/// The mods that are running now, in load order (empty without a loader, or with a DLL that has no `omni_settings_json`).
pub fn loaded() -> Vec<Loaded> {
	let Some(o) = super::get() else { return Vec::new() };
	let text = {
		let _held = lock::enter();
		o.loader.settings_json()
	};
	let Some(j) = text.and_then(|t| json::parse(&t).ok()) else { return Vec::new() };
	j.get("mods")
		.map_or(&[][..], Json::arr)
		.iter()
		.filter(|m| m.get("loaded").is_some_and(Json::bool))
		.filter_map(|m| {
			let id = m.get("id").and_then(Json::str)?.to_string();
			Some(Loaded { id, settings: m.get("settings").map_or(Vec::new(), |s| s.arr().to_vec()) })
		})
		.collect()
}

/// [b104 FO RV4b-F2] `!loaded().is_empty()` without building the list: the settings text is parsed only when it differs from the last one
/// asked about (a pack asks every ~50 ticks; the text changes only on a mod load / reload / setting change).
pub fn any_loaded() -> bool {
	static LAST: Mutex<Option<(String, bool)>> = Mutex::new(None);
	let Some(o) = super::get() else { return false };
	let text = {
		let _held = lock::enter();
		o.loader.settings_json()
	};
	let Some(t) = text else { return false };
	let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
	if let Some((lt, b)) = last.as_ref() {
		if *lt == t {
			return *b;
		}
	}
	let b = json::parse(&t).ok().is_some_and(|j| any_loaded_in(&j));
	*last = Some((t, b));
	b
}

/// Does the settings JSON hold a mod that `loaded` would list (`"loaded": true` and a string `"id"`)?
fn any_loaded_in(j: &Json) -> bool {
	j.get("mods")
		.map_or(&[][..], Json::arr)
		.iter()
		.any(|m| m.get("loaded").is_some_and(Json::bool) && m.get("id").and_then(Json::str).is_some())
}

/// Asks for setting `key` of mod `id` to become `value` (JSON text) at the next tick.
pub fn queue(id: &str, key: &str, value: &str) {
	if super::get().is_some() {
		PENDING.lock().unwrap_or_else(|e| e.into_inner()).push((id.to_string(), key.to_string(), value.to_string()));
	}
}

/// Applies the queued changes (worker thread, `omni::tick`).
pub(super) fn apply(o: &Omni, c: &mut Cpu) {
	let list = std::mem::take(&mut *PENDING.lock().unwrap_or_else(|e| e.into_inner()));
	for (id, key, value) in list {
		let _held = lock::enter();
		match host::scope(c, || o.loader.set_setting(&id, &key, &value)) {
			Ok(()) => super::logq::line(&format!("omni: setting {id}.{key} = {value}")),
			Err(e) => super::logq::line(&format!("omni: setting {id}.{key} = {value} refused: {e}")),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// [b104 FO RV4b-F2] `any_loaded_in` answers as `!loaded().is_empty()` does: a loaded mod with a string id.
	#[test]
	fn any_loaded_matches_the_list_test() {
		let t = |s: &str| any_loaded_in(&json::parse(s).expect("json"));
		assert!(t(r#"{"mods":[{"id":"a","loaded":false},{"id":"b","loaded":true,"settings":[]}]}"#));
		assert!(!t(r#"{"mods":[{"id":"a","loaded":false}]}"#));
		assert!(!t(r#"{"mods":[{"loaded":true}]}"#));
		assert!(!t(r#"{"mods":[]}"#));
		assert!(!t(r#"{}"#));
	}
}
