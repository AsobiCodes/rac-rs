//! The options screen as kit data: turns a `Model` into a `kit::Screen` (tabs, banner, sections and rows with their controls, the
//! detail panel of the focused row, hints, notice) plus a `ScreenMap` from item numbers to row numbers. Pure; called every frame.
use super::kit::{BannerData, BoxData, Chip, Control, Detail, Footer, Hint, HintKind, Item, Meter, RowData, Screen};
use super::model::Model;
use super::rows::{pick, RowKind, T5};
use super::theme;

/// Which `Screen::items` entry is which row of the model (None = banner or section title).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScreenMap {
	pub item_row: Vec<Option<usize>>,
}

impl ScreenMap {
	/// The global row index of item `item`.
	pub fn row(&self, item: usize) -> Option<usize> {
		self.item_row.get(item).copied().flatten()
	}

	/// The item number of global row `row`.
	pub fn row_item(&self, row: usize) -> Option<usize> {
		self.item_row.iter().position(|r| *r == Some(row))
	}
}

pub fn build(m: &Model) -> (Screen, ScreenMap) {
	let c = &m.menu.chrome;
	let t = |x: &T5| pick(x, m.lang).to_string();
	let mut items = Vec::new();
	let mut map = ScreenMap::default();
	if let Some(rule) = m.tab_rule() {
		// [PC] No button text (no button) when there is nothing to switch to (model_edit.rs `fix_value`).
		let button = m.fix_text(rule);
		items.push(Item::Banner(BannerData { text: t(&rule.banner), button }));
		map.item_row.push(None);
	}
	let v2 = super::skin::v2();
	let mut tags = Vec::new();
	let mut sec = usize::MAX;
	for i in m.cur_shown() {
		let r = m.rows[i];
		if r.sec != sec {
			sec = r.sec;
			items.push(Item::Section(t(&m.menu.tabs[r.tab].sections[r.sec].title)));
			map.item_row.push(None);
		}
		items.push(Item::Row(RowData { label: t(&r.row.label), dim: super::live::dim(r.row.id) || m.dead(i), control: control(m, i) })); // hidden rows are not here
		map.item_row.push(Some(i));
		if let Some(tag) = v2.then(|| dead_tag(m, i)).flatten() {
			tags.push((items.len() - 1, tag));
		}
	}
	let s = Screen {
		title: t(if m.front { &c.title_front } else { &c.title }),
		status: t(&c.autosave),
		notice: m.menu.notices.iter().find(|n| m.value_of(n.row) == Some(n.value)).map(|n| t(&n.text)),
		tabs: m.menu.tabs.iter().map(|x| t(&x.name)).collect(),
		tab: m.tab,
		focus: map.row_item(m.focus),
		items,
		scroll: m.scroll,
		detail: detail(m),
		hints: hints(m),
		device: m.device,
		glyphs: m.glyphs,
		peek: m.peek,
		peek_text: t(&c.back_to_menu),
		accent: theme::ACCENT,
		tags,
		values: if v2 { values(m) } else { Vec::new() },
	};
	(s, map)
}

/// [b100] Modern 2.0: the reason tag of a greyed row = the name of the row whose value greys it (rows.rs `Dead::by`).
fn dead_tag(m: &Model, i: usize) -> Option<String> {
	let by = m.dead_rule_of(i)?.by;
	let j = m.row_index(by)?;
	Some(pick(&m.rows.get(j)?.row.label, m.lang).to_string())
}

/// The most values the Modern 2.0 detail panel shows as chips (more = none: the row's own pips say where it is).
const MAX_VALUE_CHIPS: usize = 5;

/// [b100] Modern 2.0: the focused row's offered values as chips (Choice rows with 2..=5 of them, toggles Off / On), the current one
/// selected. Display only: the row's arrows and the keys change the value.
fn values(m: &Model) -> Vec<Chip> {
	let i = m.focus;
	let Some(r) = m.rows.get(i).map(|r| r.row) else { return Vec::new() };
	let cur = m.value(i);
	let chip = |v: i32| Chip { text: m.text_of(i, v), selected: v == cur, disabled: false };
	match r.kind {
		RowKind::Toggle => vec![chip(0), chip(1)],
		RowKind::Choice => {
			let offered: Vec<i32> = (0..r.values.len() as i32).filter(|&v| super::live::offered(r.id, v)).collect();
			if (2..=MAX_VALUE_CHIPS).contains(&offered.len()) {
				offered.into_iter().map(chip).collect()
			} else {
				Vec::new()
			}
		}
		_ => Vec::new(),
	}
}

fn control(m: &Model, i: usize) -> Control {
	let row = m.rows[i].row;
	let v = m.value(i);
	match row.kind {
		RowKind::Choice => {
			let (index, count) = m.offered_place(i, v); // [PC] only the values the engine offers (ui/live.rs `offer`)
			Control::Choice { value: m.value_text(i), index, count }
		}
		RowKind::Toggle => Control::Toggle { value: m.value_text(i), on: v != 0 },
		// [PC] A key-binding row: the binding as text, no arrows (one value).
		RowKind::Bind => Control::Choice { value: m.value_text(i), index: 0, count: 1 },
		RowKind::Slider { .. } => Control::Slider { value: m.value_text(i), t: m.slider_pos(i) },
		RowKind::Preset => {
			let cur = m.preset_index();
			let mut chips: Vec<Chip> = (0..m.menu.presets.len())
				.map(|p| Chip { text: m.preset_name(Some(p)), selected: cur == Some(p), disabled: false })
				.collect();
			chips.push(Chip { text: m.preset_name(None), selected: cur.is_none(), disabled: true });
			Control::Chips(chips)
		}
	}
}

fn detail(m: &Model) -> Option<Detail> {
	let i = m.focus;
	let r = m.rows.get(i)?;
	let c = &m.menu.chrome;
	let t = |x: &T5| pick(x, m.lang).to_string();
	let tab = &m.menu.tabs[r.tab];
	let boxed = m.rule(i).filter(|_| m.blocked(i)).map(|rule| {
		let cur = m.value_of(rule.row).map(|v| m.text_of(m.row_index(rule.row).unwrap_or(0), v)).unwrap_or_default();
		BoxData { text: t(&rule.detail).replace("{}", &cur), button: m.fix_text(rule) }
	});
	let meter = (r.row.cost.level() > 0).then(|| {
		let level = r.row.cost.level();
		Meter { label: t(&c.speed_impact), level, max: 3, text: t(&c.cost_names[level as usize - 1]) }
	});
	Some(Detail {
		// [JP] The path and Now / Default parts are translated one by one: the joined, upper-cased eyebrow ("DISPLAY · SCREEN ·
		// DEFAULT WINDOWED") has no table row. Off (PAL / USA): `ja::tr` hands each part back unchanged.
		path: format!("{} \u{b7} {}", ja(t(&tab.name)), ja(t(&tab.sections[r.sec].title))),
		title: t(&r.row.label),
		now: Some((ja(t(&c.now)), ja(m.value_text(i)))),
		default: Some((ja(t(&c.default)), ja(m.default_text(i)))),
		body: t(&r.row.desc),
		// [PC] A greyed row says why first (rows.rs `Dead`), then the run-time note, then the row's own.
		note: m.dead_rule_of(i).map(|d| &d.why).or_else(|| super::live::note(r.row.id)).or(r.row.note.as_ref()).map(t),
		boxed,
		meter,
		footer: Some(Footer { note: t(&c.peek_note), button: t(&c.view_game), lead: HintKind::Peek }),
	})
}

/// `s` in Japanese while `ui::ja` is on, else `s` itself (no copy).
fn ja(s: String) -> String {
	let j = match super::ja::tr(&s) {
		std::borrow::Cow::Borrowed(b) if std::ptr::eq(b, s.as_str()) => None,
		j => Some(j.into_owned()),
	};
	j.unwrap_or(s)
}

fn hints(m: &Model) -> Vec<Hint> {
	let c = &m.menu.chrome;
	let h = |kind, x: &T5| Hint { kind, text: pick(x, m.lang).to_string() };
	vec![
		h(HintKind::Change, &c.change),
		h(HintKind::Back, &c.back),
		h(HintKind::Reset, &c.reset),
		h(HintKind::Peek, &c.view_game),
		h(HintKind::Tabs, &c.switch_tab),
	]
}
