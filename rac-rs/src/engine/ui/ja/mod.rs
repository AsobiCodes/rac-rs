//! Japanese for the PC-added UI words on a Japanese disc. The packs pick their words in the five PAL languages (`T5`, index 0 =
//! English on the JP disc); this layer swaps an English text for its Japanese at the points every engine-drawn UI text passes
//! BEFORE it is measured, wrapped or drawn, so layout widths and line breaks are the Japanese ones:
//! - `FontMeasure::width` (every kit / page layout measure),
//! - `kit::text::wrap_with` / `two_lines_with` / `ellipsize` (the text is translated before it is split or cut),
//! - `instances::build_with` (every `Prim::Text` the renderer draws: `apply_prims`).
//! A text without an entry (already Japanese disc text, numbers, key caps, names) passes unchanged; translating twice is
//! harmless (a Japanese text has no entry). Off (PAL / USA, the default) every call returns its input as is after one relaxed
//! atomic load: those discs draw byte-identical pictures.
//!
//! Tables: the engine's own words (`engine.tsv`, this folder) plus one table per pack (`set_pack_table`, the pack's own TSV through
//! `include_str!`: game words stay in the packs). Format and template syntax: `table.rs`. Nothing here names a game.
pub mod table;

use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use super::prim::Prim;
pub use table::Table;

/// The engine's words (UI kit, Options chrome, achievements list).
pub const ENGINE_TSV: &str = include_str!("engine.tsv");

static ON: AtomicBool = AtomicBool::new(false);
static PACK: RwLock<Option<&'static str>> = RwLock::new(None);
static LIVE: RwLock<Option<Arc<Table>>> = RwLock::new(None);

/// The running disc is Japanese (the pack, at session start). Off = every lookup returns its input.
pub fn set_on(on: bool) {
	ON.store(on, Ordering::Relaxed);
}

pub fn on() -> bool {
	ON.load(Ordering::Relaxed) || (TEST_SCOPES.load(Ordering::Relaxed) > 0 && TEST_TABLE.with(|t| t.borrow().is_some()))
}

/// Number of `scoped_table` scopes alive on any thread (0 in the game: `on` then costs the one atomic load).
static TEST_SCOPES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

thread_local! {
	/// Test-only: the table `scoped_table` puts in force on this thread (the switch counts as on there).
	static TEST_TABLE: std::cell::RefCell<Option<Arc<Table>>> = const { std::cell::RefCell::new(None) };
}

/// Runs `f` with the Japanese switch on and `table` as the live table on THIS thread only (the previous state comes back afterwards,
/// also after a panic). The fit checks (`fit::overflows_ja`) use it to measure and wrap through exactly the path the Japanese disc
/// takes (`FontMeasure::width` -> `tr`), without touching the process-wide switch other tests read.
pub fn scoped_table<R>(table: Arc<Table>, f: impl FnOnce() -> R) -> R {
	struct Restore(Option<Arc<Table>>);
	impl Drop for Restore {
		fn drop(&mut self) {
			TEST_TABLE.with(|t| *t.borrow_mut() = self.0.take());
			TEST_SCOPES.fetch_sub(1, Ordering::Relaxed);
		}
	}
	TEST_SCOPES.fetch_add(1, Ordering::Relaxed);
	let _restore = Restore(TEST_TABLE.with(|t| t.borrow_mut().replace(table)));
	f()
}

/// The pack's table (TSV text, `table.rs` format), merged after the engine's (a pack entry wins). Rebuilds the live table.
pub fn set_pack_table(tsv: &'static str) {
	*PACK.write().unwrap_or_else(|e| e.into_inner()) = Some(tsv);
	*LIVE.write().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The live table, built on first use after a change.
fn live() -> Arc<Table> {
	if let Some(t) = TEST_TABLE.with(|t| t.borrow().clone()) {
		return t;
	}
	if let Some(t) = LIVE.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
		return t.clone();
	}
	let pack = *PACK.read().unwrap_or_else(|e| e.into_inner());
	let mut w = LIVE.write().unwrap_or_else(|e| e.into_inner());
	w.get_or_insert_with(|| Arc::new(match pack {
		Some(p) => Table::from_tsvs(&[ENGINE_TSV, p]),
		None => Table::from_tsvs(&[ENGINE_TSV]),
	}))
	.clone()
}

/// Leads a text that must never be translated (review JP2 #3: a button / key NAME such as "Back" or "Square" in a binding cell,
/// which the tables would read as the UI word). A private-use character like the chips (`ui::inline`); `tr` / `Table::get` keep
/// such a text as it is, the measure (`font::FontMeasure`) skips the marker and the renderer's pass (`apply_prims`) drops it.
pub const KEEP: char = '\u{E0F0}';

/// `s` marked untranslatable while the switch is on (`KEEP`); off (PAL / USA) `s` itself, unmarked.
pub fn keep(s: String) -> String {
	keep_on(s, on())
}

/// `keep` for a borrowed text: off JP the text itself (no allocation, review JP4 #4), on JP the marked copy.
pub fn keep_str(s: &str) -> Cow<'_, str> {
	if on() && !s.starts_with(KEEP) {
		Cow::Owned(keep_on(s.to_string(), true))
	} else {
		Cow::Borrowed(s)
	}
}

/// `keep` with the switch given (pure).
pub fn keep_on(s: String, on: bool) -> String {
	if !on || s.starts_with(KEEP) {
		return s;
	}
	let mut out = String::with_capacity(s.len() + KEEP.len_utf8());
	out.push(KEEP);
	out.push_str(&s);
	out
}

/// `s` without its `KEEP` marker, wherever it stands (review JP4 #6: a kept value inside a joined text, e.g. a detail eyebrow).
pub fn unkept(s: &str) -> Cow<'_, str> {
	if s.contains(KEEP) {
		Cow::Owned(s.replace(KEEP, ""))
	} else {
		Cow::Borrowed(s)
	}
}

/// The Japanese of a UI text while the switch is on, else `s` itself.
pub fn tr(s: &str) -> Cow<'_, str> {
	if !on() || table::hopeless(s) {
		return Cow::Borrowed(s);
	}
	tr_in(&live(), s) // a hit borrows the table's 'static text: no copy
}

/// `tr` under `table` (pure): a `KEEP` text comes back as it is, marker and all (so a wrap / cut of it stays untranslated).
pub fn tr_in<'a>(table: &Table, s: &'a str) -> Cow<'a, str> {
	if s.contains(KEEP) {
		return Cow::Borrowed(s); // a kept run, or one with a kept value inside: never translated
	}
	match table.get(s) {
		Cow::Borrowed(j) => Cow::Borrowed(j),
		Cow::Owned(j) => Cow::Owned(j),
	}
}

/// The Japanese of `s` under `table` when it differs from `s`; a `KEEP` text without its marker, untranslated.
fn changed(table: &Table, s: &str) -> Option<String> {
	if s.contains(KEEP) {
		return Some(s.replace(KEEP, ""));
	}
	match table.get(s) {
		Cow::Borrowed(j) if j == s => None,
		j => Some(j.into_owned()),
	}
}

/// `prims` with every text run translated by `table` (Borrowed when nothing changed).
pub fn apply_with<'a>(prims: &'a [Prim], table: &Table) -> Cow<'a, [Prim]> {
	let mut out: Option<Vec<Prim>> = None;
	for (i, p) in prims.iter().enumerate() {
		let Prim::Text(t) = p else { continue };
		let Some(s) = changed(table, &t.text) else { continue };
		let v = out.get_or_insert_with(|| prims.to_vec());
		if let Prim::Text(t) = &mut v[i] {
			t.text = s;
		}
	}
	out.map_or(Cow::Borrowed(prims), Cow::Owned)
}

/// `prims` with their texts in Japanese while the switch is on (the renderer's pass, `instances::build_with`).
pub fn apply_prims(prims: &[Prim]) -> Cow<'_, [Prim]> {
	if !on() {
		return Cow::Borrowed(prims);
	}
	apply_with(prims, &live())
}

#[cfg(test)]
mod tests;
