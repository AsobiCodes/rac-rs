//! The menu on screen as a modern screen reads it: the page, its items with the rows' texts decoded in the player's language, the
//! keys of the screen. Pure functions of a `MenuSnap` and a `Strings`; nothing here draws or sends.
use super::pages::{route, Page};
use super::text::{Btn, RichText, Strings};
use crate::modern_menu::hide::Screen;
use crate::retail::menu_keys;
use crate::retail::mouse_menu::{Item, Kind, MenuSnap};
use crate::retail::FrontRam;

/// One row of a list item: the text id of the record, its text, a second text (the Galactic Map's planet name) and whether the row
/// can be chosen.
#[derive(Clone, Debug, PartialEq)]
pub struct RowView {
	pub text_id: u16,
	pub text: RichText,
	pub name: Option<RichText>,
	pub enabled: bool,
}

/// What an item is, with its texts.
#[derive(Clone, Debug, PartialEq)]
pub enum Body {
	Rows { rows: Vec<RowView>, cursor: usize },
	/// A value page's rows (Subtitles, Camera, Sound, HelpDesk, the PC Graphics rows); their texts are the page's own.
	Values { n: u32, cursor: u32 },
	Grid { rows: u32, cols: u32, cursor: u32 },
	Ring { cursor: u32 },
	Panel,
	/// A button-hint line: the pad button it names and its text.
	Hint { button: Btn, text: RichText },
	Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ItemView {
	pub addr: u32,
	pub slot: usize,
	pub rect: [i32; 4],
	pub body: Body,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PageView {
	pub screen: Screen,
	pub page: Page,
	pub id: u32,
	/// The page has settled.
	pub ready: bool,
	pub front: bool,
	/// What the keys press on this page.
	pub keys: menu_keys::Screen,
	/// Index in `items` of the page's current item.
	pub cur: Option<usize>,
	pub items: Vec<ItemView>,
}

fn body(it: &Item, s: &Strings) -> Body {
	match &it.kind {
		Kind::Label { rows, cursor, .. } => {
			let rows = rows
				.iter()
				.enumerate()
				.map(|(i, &(_, enabled))| {
					let text_id = it.texts.get(i).copied().unwrap_or(0);
					let name = it.planet_texts.get(i).copied().filter(|&t| t != 0).map(|t| s.rich(t as u32));
					RowView { text_id, text: s.rich(text_id as u32), name, enabled }
				})
				.collect();
			Body::Rows { rows, cursor: *cursor as usize }
		}
		Kind::Value { n, cursor } => Body::Values { n: *n, cursor: *cursor },
		Kind::Grid { rows, cols, cursor } => Body::Grid { rows: *rows, cols: *cols, cursor: *cursor },
		Kind::Ring { cursor } => Body::Ring { cursor: *cursor },
		Kind::Panel => Body::Panel,
		// [b20 P1, review B19 B n2] JP's two-button "[CIRCLE]/[CROSS] Select" 0x4f28 is no Cross hint, also as a ONE-record item.
		Kind::Hint(_) if it.texts.first().is_some_and(|&t| t as u32 == crate::retail::text_ids_jp::JP_ONLY + 0x28) => Body::Other,
		Kind::Hint(bits) => match Btn::from_pad(*bits) {
			Some(button) => Body::Hint { button, text: it.texts.first().map_or_else(RichText::default, |&t| s.rich(t as u32)) },
			None => Body::Other,
		},
		Kind::Other => Body::Other,
	}
}

/// [b18 U] The button-hint lines of the page, in item order: a one-line hint item (`Body::Hint`) and every line of a LEGEND item.
/// [C] A legend is one item with no update (word 0) whose records are all hint texts, drawn one per line by the list draw
/// (Veldin FUN_002787a0, flags 0x4002): the Weapons, Gadgets and Quick Select pages share item 0x1b31d0 = "\x10 Equip" 0x4eec +
/// "\x12 Exit" 0x4ee0 (JP: 0x1b3350, same ids; decomp/notes/ingame_pause_menu.md). The snapshot reads it as a 2-row `Body::Rows`,
/// so a search for `Body::Hint` alone never found the Weapons page's Equip line (no Equip / Upgrade button on either disc).
/// The addresses are Veldin's: every level overlay has its own copy of the item, so nothing may key on them; a page is told by its
/// legend ids (0x4eec + 0x4ee0, 0x4ee0 alone, 0x4f05 + 0x4ee0), not by an address.
/// [C, JP b19 N] JP's own two-record legend 0x4f28 ("[CIRCLE]/[CROSS] Select") + 0x4ee0 (JP Veldin 0x1b5b00, the item at 0x1b5b28 in
/// the lists of the Save / Load pages at 0x1b589c / 0x1b5924 and of the title's New Game / Load pages at 0x1b8ed4) names TWO buttons
/// in one record, so it is no Cross line: `legend_line` skips it and `hint_lines` returns nothing for that page (no Equip / Upgrade
/// button can come out of it; `cross_hint` runs only on Weapons / Gadgets / Items / Help anyway).
pub fn hint_lines(v: &PageView) -> Vec<(Btn, &RichText)> {
	let line = legend_line;
	let mut out = Vec::new();
	for it in &v.items {
		match &it.body {
			Body::Hint { button, text } => out.push((*button, text)),
			Body::Rows { rows, .. } if rows.len() > 1 && rows.iter().all(|r| line(r.text_id).is_some()) => {
				out.extend(rows.iter().filter_map(|r| Some((line(r.text_id)?, &r.text))));
			}
			_ => {}
		}
	}
	out
}

/// The one button a legend record names; None for a text that is no hint and for JP's two-button "[CIRCLE]/[CROSS] Select" 0x4f28.
fn legend_line(id: u16) -> Option<Btn> {
	if id as u32 == crate::retail::text_ids_jp::JP_ONLY + 0x28 {
		return None;
	}
	crate::retail::mouse_menu::hint_button(id).and_then(Btn::from_pad)
}

/// The page on screen as the modern screens read it; None when no item of it is on screen.
pub fn view(m: &MenuSnap, s: &Strings) -> Option<PageView> {
	if m.items.is_empty() {
		return None;
	}
	let r = route(m);
	let items: Vec<ItemView> = m.items.iter().map(|i| ItemView { addr: i.addr, slot: i.slot, rect: i.rect, body: body(i, s) }).collect();
	let cur = m.items.iter().position(|i| i.addr == m.cur);
	Some(PageView { screen: r.screen, page: r.page, id: m.id, ready: r.ready, front: m.front, keys: menu_keys::screen(m), cur, items })
}

/// One save slot of the Load / New Game pages as the list shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct SlotView {
	pub level: u32,
	pub name: &'static str,
	pub bolts: u32,
	pub hours: u32,
	pub minutes: u32,
	pub date: String,
}

/// The pack's English name of level `level` (`toc::LEVEL_NAMES`; "?" for a level it does not know).
pub fn table_name(level: u32) -> &'static str {
	crate::toc::LEVEL_NAMES.get(level as usize).copied().unwrap_or("?")
}

/// The game's own name of level `level` (`ship_marks::name_text`: 0x4ecc + planet, 0x4ede for Veldin's two levels) from a text
/// bank in the pack's PAL id space (Japan's bank is re-keyed by `to_pal`; these ids are below 0x4f28, the same on both discs,
/// text_ids_jp.rs). None = not a level, or the bank has no such text (not loaded). The pause header and the save slots read it.
pub fn game_planet_name(level: u32, text: &dyn Fn(u32) -> String) -> Option<String> {
	crate::modern_menu::ship_marks::name_text(level).map(text).filter(|s| !s.trim().is_empty())
}

/// The slot lists keep the pack's English table in English (PAL and USA): the game's English texts differ ("Veldin" for
/// "Veldin (return)", "Nebula G34" for "Blarg Station (Nebula G34)", "Oltanis Orbit" / "Veldin Orbit" for Gemlik Base /
/// Drek's Fleet; all_text 0x4ed2, 0x4ed9, 0x4edd, 0x4ede). `lang` = the UI index (`text::lang_index`); Japan's is 0 too.
pub fn english_names(lang: usize) -> bool {
	lang == 0 && !crate::retail::disc::jp()
}

/// A save slot's planet name: the English table when `english`, else the game's own text, else (bank not loaded) the table.
pub fn slot_planet_name(level: u32, english: bool, text: &dyn Fn(u32) -> String) -> String {
	let own = (!english).then(|| game_planet_name(level, text)).flatten();
	own.unwrap_or_else(|| table_name(level).to_string())
}

/// A slot name as `SlotView` keeps it: a table name as it is, a game text kept once (the names are 19 levels x the text banks of
/// one run, so the store stays small; past `KEEP_MAX` the table name is shown).
fn kept(name: String, level: u32) -> &'static str {
	const KEEP_MAX: usize = 256;
	static KEPT: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
	if let Some(&t) = crate::toc::LEVEL_NAMES.iter().find(|t| **t == name) {
		return t;
	}
	let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
	if let Some(&t) = kept.iter().find(|t| **t == name) {
		return t;
	}
	if kept.len() >= KEEP_MAX {
		return table_name(level);
	}
	let t: &'static str = Box::leak(name.into_boxed_str());
	kept.push(t);
	t
}

/// The five slots from the front end's RAM (None = empty slot), named in the language of `text` (`slot_planet_name`).
pub fn slot_views(f: &FrontRam, english: bool, text: &dyn Fn(u32) -> String) -> Vec<Option<SlotView>> {
	slot_views_of(&f.slots, english, text)
}

/// The same from the raw slot summaries (the pause menu's Save / Load pages read them on the worker, `extra::read_slots`).
pub fn slot_views_of(slots: &[Option<super::extra::Slot>], english: bool, text: &dyn Fn(u32) -> String) -> Vec<Option<SlotView>> {
	slots
		.iter()
		.map(|s| {
			let &(level, bolts, frames, d) = s.as_ref()?;
			Some(SlotView {
				level,
				name: kept(slot_planet_name(level, english, text), level),
				bolts,
				hours: (frames / 216_000).min(99), // as the list caps it (frontend.rs slot rows)
				minutes: frames / 3600 % 60,
				date: crate::save::card_date(d), // retail's order: month/day/year (the bytes are day, month, year); zero clock: a dash
			})
		})
		.collect()
}

/// One line of the Galactic Map's planet list.
#[derive(Clone, Debug, PartialEq)]
pub struct GalaxyRow {
	pub location: RichText,
	pub planet: Option<RichText>,
	pub enabled: bool,
	pub selected: bool,
}

/// The planet list of the Galactic Map page (empty on any other page).
pub fn galaxy_rows(v: &PageView) -> Vec<GalaxyRow> {
	if v.page != Page::GalaxyMap {
		return Vec::new();
	}
	let Some(Body::Rows { rows, cursor }) = v.items.iter().map(|i| &i.body).find(|b| matches!(b, Body::Rows { rows, .. } if rows.len() > 1)) else { return Vec::new() };
	rows.iter().enumerate().map(|(i, r)| GalaxyRow { location: r.text.clone(), planet: r.name.clone(), enabled: r.enabled, selected: i == *cursor }).collect()
}
