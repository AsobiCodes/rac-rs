//! Native pause achievement cards, focus, pointer handling and both skins.
//! Every game supplies its list and, when available, an icon ID resolver.
use super::pause_tabs::{self, Extra};
use crate::achievements::{Grade, ListView, RowView};
use crate::ui::kit::data::{HintKind};
use crate::ui::kit::page::{PageLayout, PageRow, PageScreen, Panel, PanelBox, Stat, PANEL_PAD};
use crate::ui::prim::{Align, Border, FontRole, Prim, Rect, Rgba, TextRun};
use crate::ui::theme::{ACCENT, HAIRLINE, SCROLLBAR, TEXT_BODY, TEXT_DISABLED, TEXT_MUTED, WHITE};
use crate::ui::T5;

fn word(t: &T5, lang: usize) -> &'static str { t[lang.min(4)] }

pub use super::pause_tabs::ACHIEVEMENTS as CAPTION;
pub const BANNER: T5 = [
	"Achievements are off for this session: Debug mode was on",
	"Succ\u{e8}s d\u{e9}sactiv\u{e9}s pour cette session : le mode Debug \u{e9}tait activ\u{e9}",
	"Erfolge sind in dieser Sitzung aus: Der Debug-Modus war an",
	"Logros desactivados en esta sesi\u{f3}n: el modo Debug estaba activado",
	"Obiettivi disattivati in questa sessione: la modalit\u{e0} Debug era attiva",
];
/// [b59 S] Review R2: the banner when the F9 quick save has no own-play marker (written before build 58 or in a cheated session).
pub const BANNER_OLD_SAVE: T5 = [
	"Achievements are off for this session: this quick save has no own-play mark (older version or cheats)",
	"Succ\u{e8}s d\u{e9}sactiv\u{e9}s pour cette session : cette sauvegarde rapide n'a pas de marque de jeu propre (ancienne version ou triche)",
	"Erfolge sind in dieser Sitzung aus: Dieser Schnellspeicher hat keine Eigenspiel-Markierung (\u{e4}ltere Version oder Cheats)",
	"Logros desactivados en esta sesi\u{f3}n: esta partida r\u{e1}pida no tiene marca de juego propio (versi\u{f3}n anterior o trucos)",
	"Obiettivi disattivati in questa sessione: questo salvataggio rapido non ha il segno di gioco proprio (versione precedente o trucchi)",
];
/// [b60 S] Review R7: the banner when the session started from a saved state that is not the player's own quick save.
pub const BANNER_STATE: T5 = [
	"Achievements are off for this session: it started from a saved state",
	"Succ\u{e8}s d\u{e9}sactiv\u{e9}s pour cette session : elle a d\u{e9}marr\u{e9} depuis un \u{e9}tat sauvegard\u{e9}",
	"Erfolge sind in dieser Sitzung aus: Sie wurde aus einem gespeicherten Stand gestartet",
	"Logros desactivados en esta sesi\u{f3}n: empez\u{f3} desde un estado guardado",
	"Obiettivi disattivati in questa sessione: \u{e8} partita da uno stato salvato",
];
/// [b60 S] The banner text for a cheat cause (one value for the page; the classic overlay reads the same cause).
pub fn banner_for(cause: crate::achievements::CheatCause) -> &'static T5 {
	use crate::achievements::CheatCause as C;
	match cause {
		C::OldSave => &BANNER_OLD_SAVE,
		C::Other => &BANNER_STATE,
		_ => &BANNER,
	}
}
pub const LOCKED: T5 = ["Locked", "Verrouill\u{e9}", "Gesperrt", "Bloqueado", "Bloccato"];
pub const UNLOCKED: T5 = ["Unlocked", "D\u{e9}bloqu\u{e9}", "Freigeschaltet", "Desbloqueado", "Sbloccato"];
pub const HIDDEN_NAME: T5 = ["Hidden achievement", "Succ\u{e8}s cach\u{e9}", "Verborgener Erfolg", "Logro oculto", "Obiettivo nascosto"];
pub const HIDDEN_DESC: T5 = ["Keep playing to find out", "Continuez \u{e0} jouer pour le d\u{e9}couvrir", "Spiel weiter, um es herauszufinden", "Sigue jugando para descubrirlo", "Continua a giocare per scoprirlo"];
pub const GRADES: [T5; 4] = [
	["Bronze", "Bronze", "Bronze", "Bronce", "Bronzo"],
	["Silver", "Argent", "Silber", "Plata", "Argento"],
	["Gold", "Or", "Gold", "Oro", "Oro"],
	["Platinum", "Platine", "Platin", "Platino", "Platino"],
];
/// The extra tab button under the game's rows that opens the list (a mouse click; the keyboard has F6).
pub const TAB: T5 = CAPTION;

/// Cards the panel holds (the kit's 80 px cards); the banner takes one of them.
pub const CARDS: usize = 5;
pub mod pad;

/// One visible card's own texts (drawn over the kit's card by `with_ach`).
#[derive(Clone, Debug, PartialEq)]
pub struct AchCard {
	pub index: usize,
	pub name: String,
	pub desc: String,
	pub grade: [f32; 3],
	pub unlocked: bool,
	/// [b100 R2b] counter fraction of a locked entry (Modern 2.0 draws a bar).
	pub progress: Option<f32>,
}

/// The page's state as built: what the host scrolls and what it draws over the kit's cards.
#[derive(Clone, Debug, PartialEq)]
pub struct AchBuilt {
	/// All rows of the list.
	pub n: usize,
	pub first: usize,
	pub focus: usize,
	/// Achievement cards the panel shows (CARDS less the banner).
	pub page: usize,
	pub banner: Option<String>,
	pub cards: Vec<AchCard>,
}

impl AchBuilt {
	/// The panel item (kit card index) of list row `i`, if it is visible.
	pub fn item_of(&self, i: usize) -> Option<usize> {
		let k = self.cards.iter().position(|c| c.index == i)?;
		Some(k + usize::from(self.banner.is_some()))
	}
}

fn grade_index(g: Grade) -> usize {
	match g {
		Grade::Bronze => 0,
		Grade::Silver => 1,
		Grade::Gold => 2,
		Grade::Platinum => 3,
	}
}

/// The status column: the unlock date, the counter, or Unlocked / Locked.
pub fn status(r: &RowView, lang: usize) -> String {
	if r.unlocked {
		if r.at > 0 {
			crate::achievements::unix_to_iso(r.at)[..10].to_string()
		} else {
			word(&UNLOCKED, lang).to_string()
		}
	} else if r.max > 0 {
		format!("{} / {}", r.progress, r.max)
	} else {
		word(&LOCKED, lang).to_string()
	}
}

/// The card texts of row `i`: a hidden locked entry keeps its secret.
fn card_of(i: usize, r: &RowView, lang: usize) -> AchCard {
	let w = |t: &T5| word(t, lang).to_string();
	let (name, desc) = if r.masked { (w(&HIDDEN_NAME), w(&HIDDEN_DESC)) } else { (r.name.to_string(), r.desc.to_string()) };
	AchCard { index: i, name, desc, grade: r.grade.colour(), unlocked: r.unlocked, progress: (!r.unlocked && r.max > 0).then(|| r.progress as f32 / r.max as f32) }
}


/// A pause shell whose menu includes the shared host destinations.
pub fn screen(mut s: PageScreen, lang: usize, view: &ListView, focus: usize, first: usize) -> (PageScreen, AchBuilt) {
	let base = s.menu.len().saturating_sub(pause_tabs::ORDER.len());
	for (i, tab) in s.menu.iter_mut().enumerate() {
		tab.live = false;
		tab.selected = Extra::at(i, base) == Some(Extra::Achievements);
	}
	let banner = view.cheated.then(|| word(banner_for(crate::achievements::cheat_cause()), lang).to_string()); // [b59 S] R2
	let shown = CARDS - usize::from(banner.is_some());
	let n = view.rows.len();
	let focus = focus.min(n.saturating_sub(1));
	let first = crate::achievements::window(first, focus, shown, n);
	let mut rows: Vec<PageRow> = banner.iter().map(|_| PageRow::default()).collect();
	let mut cards = Vec::new();
	for i in first..n.min(first + shown) {
		let r = &view.rows[i];
		let stat = Stat { label: word(&GRADES[grade_index(r.grade)], lang).to_string(), value: status(r, lang) };
		rows.push(PageRow { stats: vec![stat], selected: i == focus, dim: !r.unlocked, ..Default::default() });
		cards.push(card_of(i, r, lang));
	}
	let pct = if view.all > 0 { view.got * 100 / view.all } else { 0 };
	s.panel = Panel::Cards { caption: word(&CAPTION, lang).to_string(), side: format!("{} / {}  \u{b7}  {pct}%", view.got, view.all), cards: rows, extra: None };
	s.hints.retain(|hint| matches!(hint.kind, HintKind::Back | HintKind::Peek));
	let built = AchBuilt { n, first, focus, page: shown, banner, cards };
	(s, built)
}

/// Use the actual card count for keyboard focus and the mouse wheel.
pub fn key(k: winit::keyboard::KeyCode, pressed: bool, repeat: bool, paused: bool) -> bool {
	use winit::keyboard::KeyCode as K;
	use crate::achievements as a;
	if !a::is_open() || !a::hosted() || k == K::F6 {
		return a::ui_key(k, pressed, repeat, paused);
	}
	let Some((_, n, page, _)) = up() else {
		// Escape must still work before the first presented frame.
		if k != K::Escape { return false; }
		if pressed && !repeat { a::close(); }
		return true;
	};
	let delta = match k {
		K::ArrowUp => -1,
		K::ArrowDown => 1,
		K::PageUp | K::ArrowLeft => -(page as isize),
		K::PageDown | K::ArrowRight => page as isize,
		K::Home => isize::MIN,
		K::End => isize::MAX,
		K::Escape => {
			if pressed && !repeat { a::close(); }
			return true;
		}
		_ => return false,
	};
	if pressed { a::move_focus(delta, page, n); }
	true
}

/// [b56 Q1] What the page showed last (for the mouse in `host/screens.rs`): rows in the window and the banner card in front.
static SHOWN: std::sync::Mutex<Option<(usize, usize, usize, bool)>> = std::sync::Mutex::new(None);

pub fn note_built(b: &AchBuilt) {
	*SHOWN.lock().unwrap_or_else(|e| e.into_inner()) = Some((b.first, b.n, b.page, b.banner.is_some()));
}

pub fn note_built_none() {
	*SHOWN.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The open list is the page now (the mouse belongs to it).
fn up() -> Option<(usize, usize, usize, bool)> {
	let s = *SHOWN.lock().unwrap_or_else(|e| e.into_inner());
	s.filter(|_| crate::achievements::is_open())
}

/// The list row a panel item (kit card index) is, if it is an achievement card.
pub fn row_of(item: usize, first: usize, n: usize, banner: bool) -> Option<usize> {
	let k = item.checked_sub(usize::from(banner))?;
	(first + k < n).then_some(first + k)
}

/// The mouse moved over `hit` while the page is up: the card under it takes the focus. True = the page is up (the tab bar's own hover
/// is inert then).
pub fn hover(hit: crate::ui::kit::page::PageHit) -> bool {
	let Some((first, n, page, banner)) = up() else { return false };
	if let crate::ui::kit::page::PageHit::Item(k) = hit {
		if let Some(i) = row_of(k, first, n, banner) {
			crate::achievements::focus_on(i, page, n);
		}
	}
	true
}

/// A press while the page is up: left on a card focuses it, right closes the list (the game never sees it). True = taken.
pub fn click(left: bool, right: bool, hit: crate::ui::kit::page::PageHit) -> bool {
	if up().is_none() {
		return false;
	}
	if right || left && matches!(hit, crate::ui::kit::page::PageHit::Hint(HintKind::Back | HintKind::Peek)) {
		crate::achievements::close();
	} else if left {
		hover(hit);
	}
	true
}

/// The wheel while the page is up: three-card steps as notches, `y` > 0 scrolls up. True = taken.
pub fn wheel(y: f32) -> bool {
	let Some((_, n, page, _)) = up() else { return false };
	let d = if y > 0.0 { -1 } else if y < 0.0 { 1 } else { 0 };
	if d != 0 {
		crate::achievements::move_focus(d, page, n);
	}
	true
}

fn rgba(c: [f32; 3], a: f32) -> Rgba {
	let u = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
	Rgba::rgba(u(c[0]), u(c[1]), u(c[2]), a)
}

fn text(x: f32, y: f32, role: FontRole, px: f32, colour: Rgba, max_w: f32, s: &str) -> Prim {
	Prim::Text(TextRun { x, y, role, px, colour, align: Align::Left, max_w, track: 0.0, text: if crate::ui::skin::v2() { crate::ui::inline::modern2(s) } else { s.to_string() } })
}

#[path = "ach_page/v2.rs"]
mod ach2;

/// The width the stat column (grade over status) keeps free at a card's right.
const STAT_W: f32 = 170.0;

/// The page's own prims over the kit's cards: the banner, per card the grade strip and the name over the description, the scroll bar.
pub fn with_ach(mut prims: Vec<Prim>, layout: &PageLayout, a: &AchBuilt, icon: Option<fn(usize) -> u32>) -> Vec<Prim> {
	let Some(panel) = layout.panel.as_ref() else { return prims };
	if crate::ui::skin::v2() {
		return ach2::with_ach(prims, panel, a, icon);
	}
	if let (Some(words), Some(item)) = (&a.banner, panel.items.first()) {
		let r = item.rect;
		prims.push(Prim::RRect { rect: r, radius: 12.0, fill: ACCENT.tint(0.10), border: Some(Border { width: 1.5, colour: ACCENT }) });
		prims.push(text(r.x + PANEL_PAD, r.cy(), FontRole::SemiBold, 17.0, ACCENT, r.w - 2.0 * PANEL_PAD, words));
	}
	for c in &a.cards {
		let Some(item) = a.item_of(c.index).and_then(|k| panel.items.get(k)) else { continue };
		let r = item.rect;
		let (alpha, name, desc) = if c.unlocked { (1.0, WHITE, TEXT_BODY) } else { (0.35, TEXT_MUTED, TEXT_DISABLED) };
		prims.push(Prim::RRect { rect: Rect::new(r.x + 10.0, r.y + 14.0, 4.0, r.h - 28.0), radius: 2.0, fill: rgba(c.grade, alpha), border: None });
		let (mut x, mut w) = (r.x + PANEL_PAD + 8.0, r.w - 2.0 * PANEL_PAD - 8.0 - STAT_W);
		// [b56 Q1] The entry's icon (a circle, dimmed while locked) when the UI atlas holds it; the texts move right of it.
		if let Some(pic) = icon.map(|id| id(c.index)).filter(|&id| crate::ui::images::has(id)) {
			let side = r.h - 24.0;
			prims.push(Prim::Image { rect: Rect::new(x, r.y + 12.0, side, side), id: pic, radius: side, tint: WHITE.tint(if c.unlocked { 1.0 } else { 0.4 }) });
			(x, w) = (x + side + 14.0, w - side - 14.0);
		}
		prims.push(text(x, r.cy() - 12.0, FontRole::Condensed, 22.0, name, w, &c.name));
		prims.push(text(x, r.cy() + 14.0, FontRole::Regular, 14.0, desc, w, &c.desc));
	}
	scroll_bar(&mut prims, panel, a);
	prims
}

fn scroll_bar(prims: &mut Vec<Prim>, panel: &PanelBox, a: &AchBuilt) {
	if a.n <= a.page {
		return;
	}
	let skip = usize::from(a.banner.is_some());
	let (Some(top), Some(last)) = (panel.items.get(skip), panel.items.last()) else { return };
	let (x, y0) = (top.rect.right() + 6.0, top.rect.y);
	let track = last.rect.bottom() - y0;
	let thumb = (track * a.page as f32 / a.n as f32).max(24.0).min(track);
	let y = y0 + (track - thumb) * a.first as f32 / (a.n - a.page) as f32;
	prims.push(Prim::RRect { rect: Rect::new(x, y0, 4.0, track), radius: 2.0, fill: HAIRLINE, border: None });
	prims.push(Prim::RRect { rect: Rect::new(x, y, 4.0, thumb), radius: 2.0, fill: SCROLLBAR, border: None });
}
