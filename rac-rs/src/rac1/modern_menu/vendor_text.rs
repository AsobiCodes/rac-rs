//! The words of the modern vendor shop page (v0.5 screens stage E) in the game's five languages (English, French, German, Spanish,
//! Italian). New PC words, so they are plain `T5` tables like `title.rs`'s (no text ids): retail's own words (item names) come from
//! the disc's text bank. Native-speaker review is open [I]. A `{}` in a word is where a name or a number goes (`fill`).
//! [JP b21 V] On the JP disc `word` / `fill` give the Japanese WORDS (the engine's table) before a line is composed, so the line
//! that is measured, cut (`refill_lines`) and drawn is the same Japanese text; names and numbers never go through the table. The
//! composed lines of the page (`ammo_sub`, `buyall_sub`, `rounds_label`, `cost_line`) are built here once for the 1.0 and 2.0 skins.
use super::title::BOLTS;
use rac_engine::ui::T5;
use std::borrow::Cow;

pub const HEADER: T5 = ["Gadgetron Vendor", "Vendeur Gadgetron", "Gadgetron-H\u{e4}ndler", "Vendedor Gadgetron", "Venditore Gadgetron"];
pub const TITLE: T5 = ["Weapons and ammo", "Armes et munitions", "Waffen und Munition", "Armas y munici\u{f3}n", "Armi e munizioni"];
pub const NEW: T5 = ["New", "Nouveau", "Neu", "Nuevo", "Nuovo"];
pub const OWNED: T5 = ["Owned", "Poss\u{e9}d\u{e9}", "Im Besitz", "Tienes", "Posseduto"];
pub const FULL: T5 = ["Full", "Plein", "Voll", "Lleno", "Pieno"];
pub const NEED_BOLTS: T5 = ["Need bolts", "Boulons requis", "Zu wenig Bolzen", "Faltan tuercas", "Servono bulloni"];
/// "Ammo 22 / 40 . 5 Bolts each" is `AMMO` + counts + `EACH` (the bolts word is `title::BOLTS`).
pub const AMMO: T5 = ["Ammo", "Munitions", "Munition", "Munici\u{f3}n", "Munizioni"];
/// The singular of `title::BOLTS` ("1 Bolt each", user 2026-11-02 F5).
pub const BOLT: T5 = ["Bolt", "Boulon", "Bolzen", "Tuerca", "Bullone"];
pub const EACH: T5 = ["each", "pi\u{e8}ce", "pro St\u{fc}ck", "c/u", "cadauna"];
pub const PRICE: T5 = ["Price", "Prix", "Preis", "Precio", "Prezzo"];
pub const FILL_UP: T5 = ["Fill up {} ammo", "Remplir {} munitions", "{} Munition auff\u{fc}llen", "Rellenar {} de munici\u{f3}n", "Riempi {} munizioni"];
pub const AMMO_FULL: T5 = ["Ammo is full", "Munitions pleines", "Munition voll", "Munici\u{f3}n llena", "Munizioni piene"];
pub const BUY_AMMO: T5 = ["Buy ammo", "Acheter des munitions", "Munition kaufen", "Comprar munici\u{f3}n", "Compra munizioni"];
pub const BUY_WEAPON: T5 = ["Buy weapon", "Acheter l'arme", "Waffe kaufen", "Comprar arma", "Compra arma"];
pub const NOT_ENOUGH: T5 = ["Not enough bolts", "Pas assez de boulons", "Nicht genug Bolzen", "Faltan tuercas", "Bulloni insufficienti"];
pub const ASK_WEAPON: T5 = ["Buy {}?", "Acheter {} ?", "{} kaufen?", "\u{bf}Comprar {}?", "Comprare {}?"];
pub const ASK_AMMO: T5 = ["Buy {} ammo", "Acheter munitions {}", "Munition f\u{fc}r {} kaufen", "Comprar munici\u{f3}n de {}", "Compra munizioni {}"];
pub const HOW_MANY: T5 = ["How many", "Combien", "Wie viele", "Cu\u{e1}ntas", "Quante"];
pub const TOTAL: T5 = ["Total", "Total", "Gesamt", "Total", "Totale"];
pub const BUY: T5 = ["Buy", "Acheter", "Kaufen", "Comprar", "Acquista"];
pub const CANCEL: T5 = ["Cancel", "Annuler", "Abbrechen", "Cancelar", "Annulla"];
pub const LEAVE: T5 = ["Leave", "Quitter", "Verlassen", "Salir", "Esci"];
pub const BUY_ALL: T5 = ["Buy all ammo", "Acheter toutes les munitions", "Alle Munition kaufen", "Comprar toda la munici\u{f3}n", "Compra tutte le munizioni"];
pub const FEWER: T5 = ["Fewer", "Moins", "Weniger", "Menos", "Meno"];
pub const MORE: T5 = ["More", "Plus", "Mehr", "M\u{e1}s", "Di pi\u{f9}"];
/// The Buy all ammo card: the ammo it fills ("Refills: Blaster, Pyrocitor").
pub const REFILLS: T5 = ["Refills: {}", "Recharge : {}", "F\u{fc}llt auf: {}", "Recarga: {}", "Ricarica: {}"];
/// The names `REFILLS` has no room for, counted ("Refills: Blaster, Pyrocitor, +4 more").
pub const REFILLS_MORE: T5 = ["+{} more", "+{} autres", "+{} weitere", "+{} m\u{e1}s", "+{} altri"];

/// The word in language `lang` (0..4, clamped); on the JP disc its Japanese when the table has an exact entry (a template word stays
/// English here and is put in by `fill`).
pub fn word(t: &T5, lang: usize) -> &'static str {
	let w = t[lang.min(4)];
	match ja(w) {
		Cow::Borrowed(j) => j,
		Cow::Owned(_) => w,
	}
}

/// The stand-in a `{}` holds while a word is looked up on JP: fits a template's generic and `num` hole, has no entry of its own.
const STAND: &str = "0123456789";

/// The word with its `{}` replaced by `x`. On the JP disc the WORD is translated with `STAND` in its hole and `x` goes in after, so a
/// name or a number is never looked up ("Platinum Bolts" stays as it is).
pub fn fill(t: &T5, lang: usize, x: &str) -> String {
	let w = t[lang.min(4)];
	if !ja_on() {
		return w.replace("{}", x);
	}
	ja(&w.replace("{}", STAND)).replace(STAND, x)
}

/// "Bolts", or "Bolt" for exactly one.
pub fn bolts(lang: usize, n: u32) -> &'static str {
	if n == 1 { word(&BOLT, lang) } else { word(&BOLTS, lang) }
}

/// A price or total: "1,500 Bolts" ("1 Bolt").
pub fn cost_line(lang: usize, n: u32) -> String {
	format!("{} {}", commas(n), bolts(lang, n))
}

/// A stock ammo row's line: "Ammo 22 / 40 . 5 Bolts each".
pub fn ammo_sub(lang: usize, owned: u32, max: u32, price: u32) -> String {
	format!("{} {owned} / {max} \u{b7} {} {}", word(&AMMO, lang), cost_line(lang, price), word(&EACH, lang))
}

/// The Buy all ammo price label: "Ammo +120".
pub fn rounds_label(lang: usize, rounds: u32) -> String {
	format!("{} +{rounds}", word(&AMMO, lang))
}

/// The Buy all ammo row's line while it would buy: "Ammo +120 . 1,500 Bolts".
pub fn buyall_sub(lang: usize, rounds: u32, cost: u32) -> String {
	format!("{} \u{b7} {}", rounds_label(lang, rounds), cost_line(lang, cost))
}

/// The separator of a name list ("Refills: A, B, +2 more"): ", " on PAL / USA, the Japanese comma with no space on the Japan disc.
pub fn list_sep() -> &'static str {
	if ja_on() {
		"\u{3001}"
	} else {
		", "
	}
}

/// [JP] `s` in Japanese while the JP disc runs (the engine's live table), else `s` itself.
#[cfg(not(test))]
fn ja(s: &str) -> Cow<'_, str> {
	rac_engine::ui::ja::tr(s)
}

#[cfg(not(test))]
fn ja_on() -> bool {
	rac_engine::ui::ja::on()
}

/// Tests: the JP table of this thread's `JaScope` (the engine's switch is never set in a test binary), else the live `tr`.
#[cfg(test)]
fn ja(s: &str) -> Cow<'_, str> {
	match ja_scope::table() {
		Some(t) => rac_engine::ui::ja::tr_in(t, s),
		None => rac_engine::ui::ja::tr(s),
	}
}

#[cfg(test)]
fn ja_on() -> bool {
	ja_scope::table().is_some() || rac_engine::ui::ja::on()
}

/// Tests: `JaScope::new()` switches this thread's vendor words to the JP table (engine + R&C1 rows) until it is dropped, so tests
/// running in parallel stay PAL.
#[cfg(test)]
pub(super) mod ja_scope {
	use rac_engine::ui::ja::{Table, ENGINE_TSV};
	use std::cell::Cell;
	use std::sync::OnceLock;

	thread_local! { static ON: Cell<bool> = const { Cell::new(false) }; }
	static TABLE: OnceLock<Table> = OnceLock::new();

	/// The JP table the game builds (`ui::ja::set_pack_table`: the engine's rows, then R&C1's).
	pub fn jp_table() -> &'static Table {
		TABLE.get_or_init(|| Table::from_tsvs(&[ENGINE_TSV, crate::ja_ui::TSV]))
	}

	pub fn table() -> Option<&'static Table> {
		ON.with(|c| c.get()).then(jp_table)
	}

	pub struct JaScope(());

	impl JaScope {
		pub fn new() -> JaScope {
			ON.with(|c| c.set(true));
			JaScope(())
		}
	}

	impl Drop for JaScope {
		fn drop(&mut self) {
			ON.with(|c| c.set(false));
		}
	}
}

/// A number with thousands commas (retail's "%d,%03d", and on for the bolts past a million).
pub fn commas(n: u32) -> String {
	let s = n.to_string();
	let mut out = String::new();
	for (i, c) in s.chars().enumerate() {
		if i > 0 && (s.len() - i) % 3 == 0 {
			out.push(',');
		}
		out.push(c);
	}
	out
}

/// Every table, for the font-coverage test.
pub fn all() -> [&'static T5; 27] {
	[&HEADER, &TITLE, &NEW, &OWNED, &FULL, &NEED_BOLTS, &AMMO, &BOLT, &EACH, &PRICE, &FILL_UP, &AMMO_FULL, &BUY_AMMO, &BUY_WEAPON, &NOT_ENOUGH, &ASK_WEAPON, &ASK_AMMO, &HOW_MANY, &TOTAL, &BUY, &CANCEL, &LEAVE, &BUY_ALL, &FEWER, &MORE, &REFILLS, &REFILLS_MORE]
}

#[cfg(test)]
mod tests {
	use super::*;

	/// [JP20 X3] No vendor word is the English word in all five languages (a missing translation). (The Japanese of the words and of
	/// every composed vendor line: `vendor_ja_tests.rs`.)
	#[test]
	fn no_vendor_word_is_english_in_every_language() {
		let bad: Vec<&str> = all().iter().filter(|w| w.iter().all(|x| *x == w[0])).map(|w| w[0]).collect();
		assert!(bad.is_empty(), "same in all 5 languages: {bad:?}");
		assert!(all().len() > 20);
	}
}
