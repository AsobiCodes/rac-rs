//! [PC] Value texts known only at run time (lane nups2): a Choice row's value can show a text the engine found out while running
//! (the Upscaler row's FidelityFX value: "FSR 3.1" / "FSR 4.1", whatever the PC's runtime offers) in place of its static name
//! (model_edit.rs `text_of`). A row id can be watched (`watch`): the first time the menu asks for one of its texts, `seen` says
//! so once, so the engine can find the text out then (the upscaler probes its runtime once, right after the window's device is
//! made, and names its values again when the menu shows the row or the player picks it). Game-neutral: ids are the rows' own (`UiRow::id`); a game whose rows nobody labels sees no change.
//! A value can also be withdrawn (`offer`, lane nfsr1: an upscaler this PC cannot run): the menu skips it when stepping and a
//! row holding it reads as its default (model.rs `value`, model_edit.rs `valid` / `step_row`, screen.rs).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// (row id, value, text) of every value with a run-time text.
static LABELS: Mutex<Vec<(&'static str, i32, String)>> = Mutex::new(Vec::new());
/// (row id, asked since the last `seen`) of every watched row.
static WATCHED: Mutex<Vec<(&'static str, bool)>> = Mutex::new(Vec::new());
/// (row id, value) of every withdrawn value, and whether there is one (the menu asks `offered` per row and frame: no lock while
/// nothing is withdrawn).
static WITHDRAWN: Mutex<Vec<(&'static str, i32)>> = Mutex::new(Vec::new());
static ANY_WITHDRAWN: AtomicBool = AtomicBool::new(false);
/// Row notes found out at run time (`set_note`).
static NOTES: Mutex<Vec<(&'static str, &'static super::T5)>> = Mutex::new(Vec::new());

/// [b59 M] Rows shown dimmed: they have no effect right now, keep their value and cannot be changed (`set_dim`).
static DIM: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

/// Row `id` is dimmed from now on (`on`) or normal again. Default: no row is dim (R&C1's pictures stay as they are).
pub fn set_dim(id: &'static str, on: bool) {
	let mut d = DIM.lock().unwrap_or_else(|e| e.into_inner());
	d.retain(|e| *e != id);
	if on {
		d.push(id);
	}
}

/// [b134 EN] Settings whose key the options file does not hold yet (a file from before the row existed): the Preset row counts them as
/// matching whatever the preset says, so an update that adds rows does not turn a player's Low / Medium preset into Custom.
/// [b134 coord] Per thread under `cargo test`: the engine's tests run in parallel and one test's unset row must not reach another
/// test's preset check (it did: 4 ui tests failed in the build 134 engine run).
#[cfg(not(test))]
static UNSET: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
#[cfg(test)]
thread_local! { static UNSET_T: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) }; }

fn with_unset<R>(f: impl FnOnce(&mut Vec<&'static str>) -> R) -> R {
	#[cfg(not(test))]
	return f(&mut UNSET.lock().unwrap_or_else(|e| e.into_inner()));
	#[cfg(test)]
	return UNSET_T.with(|d| f(&mut d.borrow_mut()));
}

/// Row `id` has no key in the options file (`on`) or has one now (a menu row wrote it). Default: none is unset (R&C1's menus as they were).
pub fn set_unset(id: &'static str, on: bool) {
	with_unset(|d| {
		d.retain(|e| *e != id);
		if on {
			d.push(id);
		}
	})
}

/// Whether row `id` has no key in the options file (model_edit.rs `preset_index`; the R&C1 retail preset check).
pub fn unset(id: &str) -> bool {
	with_unset(|d| !d.is_empty() && d.contains(&id))
}

/// Whether row `id` is dimmed (ui/screen.rs draws its label dim; model_edit.rs `put` refuses to change it).
pub fn dim(id: &str) -> bool {
	let d = DIM.lock().unwrap_or_else(|e| e.into_inner());
	!d.is_empty() && d.contains(&id)
}

/// Value `v` of row `id` is offered from now on (`on`) or withdrawn (not offered: skipped, read as the row's default).
pub fn offer(id: &'static str, v: i32, on: bool) {
	let mut w = WITHDRAWN.lock().unwrap_or_else(|e| e.into_inner());
	w.retain(|e| !(e.0 == id && e.1 == v));
	if !on {
		w.push((id, v));
	}
	ANY_WITHDRAWN.store(!w.is_empty(), Ordering::Relaxed);
}

/// (row id, probe) of every row whose value the engine can answer "what really runs" for (J4: the Upscaler row; a chosen upscaler
/// the driver refused at run time is Off in the picture while the row still holds the choice).
static RUNNING: Mutex<Vec<(&'static str, fn() -> Option<i32>)>> = Mutex::new(Vec::new());

/// Row `id` has a probe that answers what really runs (None: the row's own value is what runs). Once per row.
pub fn probe_running(id: &'static str, f: fn() -> Option<i32>) {
	let mut p = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
	if !p.iter().any(|e| e.0 == id) {
		p.push((id, f));
	}
}

/// What really runs for row `id` when it differs from the row's value (None: the row's value). The dead-row rules read this
/// (`Dead.by`), so a row that is only dead under a running upscaler stays live while the upscaler is refused.
pub fn running(id: &str) -> Option<i32> {
	let f = RUNNING.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|e| e.0 == id).map(|e| e.1)?;
	f()
}

/// Row `id`'s note reads `note` from now on (None: its static note again; fgen choice.rs: "Not supported on this graphics card").
pub fn set_note(id: &'static str, note: Option<&'static super::T5>) {
	let mut n = NOTES.lock().unwrap_or_else(|e| e.into_inner());
	n.retain(|e| e.0 != id);
	if let Some(t) = note {
		n.push((id, t));
	}
}

/// The run-time note of row `id` (None: the row's static note).
pub fn note(id: &str) -> Option<&'static super::T5> {
	NOTES.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|e| e.0 == id).map(|e| e.1)
}

/// Whether value `v` of row `id` is offered (every value is, until `offer` withdraws it).
pub fn offered(id: &str, v: i32) -> bool {
	!ANY_WITHDRAWN.load(Ordering::Relaxed) || !WITHDRAWN.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|e| e.0 == id && e.1 == v)
}

/// Value `v` of row `id` shows `text` from now on.
pub fn set(id: &'static str, v: i32, text: String) {
	let mut l = LABELS.lock().unwrap_or_else(|e| e.into_inner());
	match l.iter_mut().find(|e| e.0 == id && e.1 == v) {
		Some(e) => e.2 = text,
		None => l.push((id, v, text)),
	}
}

/// Value `v` of row `id` shows its static name again.
pub fn clear(id: &str, v: i32) {
	LABELS.lock().unwrap_or_else(|e| e.into_inner()).retain(|e| !(e.0 == id && e.1 == v));
}

/// The run-time text of value `v` of row `id` (None: the row's static name). Marks a watched row as asked for.
pub fn get(id: &str, v: i32) -> Option<String> {
	if let Some(w) = WATCHED.lock().unwrap_or_else(|e| e.into_inner()).iter_mut().find(|w| w.0 == id) {
		w.1 = true;
	}
	LABELS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|e| e.0 == id && e.1 == v).map(|e| e.2.clone())
}

/// Watch row `id` (`seen`).
pub fn watch(id: &'static str) {
	let mut w = WATCHED.lock().unwrap_or_else(|e| e.into_inner());
	if !w.iter().any(|e| e.0 == id) {
		w.push((id, false));
	}
}

/// Whether the menu asked for a text of watched row `id` since the last call (cleared by this call).
pub fn seen(id: &str) -> bool {
	WATCHED.lock().unwrap_or_else(|e| e.into_inner()).iter_mut().find(|w| w.0 == id).is_some_and(|w| std::mem::take(&mut w.1))
}

/// Tests: whether row `id` is watched, and dropping the watch (a test that called `watch` puts things back as they were).
#[cfg(test)]
pub(crate) fn watching(id: &str) -> bool {
	WATCHED.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|e| e.0 == id)
}

#[cfg(test)]
pub(crate) fn unwatch(id: &str) {
	WATCHED.lock().unwrap_or_else(|e| e.into_inner()).retain(|e| e.0 != id);
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn texts_and_watching() {
		assert_eq!(get("live test row", 2), None);
		set("live test row", 2, "FSR 3.1".into());
		assert_eq!(get("live test row", 2).as_deref(), Some("FSR 3.1"));
		assert_eq!(get("live test row", 1), None);
		set("live test row", 2, "FSR 4.1".into());
		assert_eq!(get("live test row", 2).as_deref(), Some("FSR 4.1"));
		set("live test row", 1, "DLAA".into());
		clear("live test row", 2);
		assert_eq!(get("live test row", 2), None, "cleared: the static name again");
		assert_eq!(get("live test row", 1).as_deref(), Some("DLAA"), "only that value");
		clear("live test row", 2);
		assert!(!seen("live watched row"), "not watched");
		watch("live watched row");
		assert!(!seen("live watched row"), "not asked yet");
		let _ = get("live watched row", 0);
		assert!(seen("live watched row"));
		assert!(!seen("live watched row"), "cleared by the first call");
	}

	#[test]
	fn a_row_can_be_dimmed_and_normal_again() {
		assert!(!dim("live dim row"));
		set_dim("live dim row", true);
		set_dim("live dim row", true);
		assert!(dim("live dim row") && !dim("live other row"));
		set_dim("live dim row", false);
		assert!(!dim("live dim row"));
	}

	#[test]
	fn values_can_be_withdrawn_and_offered_again() {
		assert!(offered("live offer row", 1), "every value is offered at first");
		offer("live offer row", 1, false);
		assert!(!offered("live offer row", 1));
		assert!(offered("live offer row", 2) && offered("live other row", 1), "only that value of that row");
		offer("live offer row", 1, false);
		offer("live offer row", 1, true);
		assert!(offered("live offer row", 1), "offered again (twice withdrawn = one entry)");
	}
}
