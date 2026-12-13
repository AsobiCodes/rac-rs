//! [b100 E2a3] Tests of the page screen in Modern 2.0 (`page2.rs`, `page2_draw.rs`) and that Modern 1.0 keeps its numbers and
//! draws no 2.0 prims: the title column's rectangles and hits, the 2.0 panel places, the dialog's buttons and hits, the centred hint
//! footer, the 2.0 keycap inside a sentence. Every test pins its skin with `skin::scoped` (the global may be either).
use super::data::{Hint, HintKind};
use super::page::*;
use super::page_draw::{frame, scrim_alpha};
use super::shell::Shell;
use super::skin2::col;
use super::text::FixedAdvance;
use crate::ui::input::Device;
use crate::ui::prim::{Align, FontRole, Prim, Rect, Symbol, TextRun};
use crate::ui::skin::{scoped, Skin};
use crate::ui::theme;

const M: FixedAdvance = FixedAdvance(0.5);

fn row(label: &str, selected: bool) -> PageRow {
	PageRow { label: label.to_string(), value: "On".into(), selected, ..Default::default() }
}

fn card(n: usize, selected: bool) -> PageRow {
	let st = |l: &str, v: &str| Stat { label: l.to_string(), value: v.to_string() };
	PageRow { label: format!("Slot {n}"), stats: vec![st("Bolts", "12345"), st("Play time", "1:02")], selected, dim: n == 4, ..Default::default() }
}

fn menu(sel: usize) -> Vec<MenuButton> {
	["New Game", "Load Game", "Options"].iter().enumerate().map(|(i, t)| MenuButton { text: t.to_string(), selected: i == sel, live: true }).collect()
}

fn hints() -> Vec<Hint> {
	vec![Hint { kind: HintKind::Tabs, text: "Switch tab".into() }, Hint { kind: HintKind::Change, text: "Select".into() }, Hint { kind: HintKind::Back, text: "Back".into() }]
}

fn title_page() -> PageScreen {
	PageScreen {
		menu: menu(0),
		panel: Panel::Cards { caption: "Select file".into(), side: "5 slots".into(), cards: (0..5).map(|i| card(i, i == 2)).collect(), extra: Some(row("Continue without saving", false)) },
		hints: hints(),
		footer: "v0.6".into(),
		..Default::default()
	}
}

fn shell_page(rows: usize) -> PageScreen {
	let mut rs: Vec<PageRow> = (0..rows).map(|i| row(&format!("Row {i}"), i == 0)).collect();
	rs[1].bar = Some(0.5);
	PageScreen {
		menu: menu(1),
		panel: Panel::Rows { caption: String::new(), rows: rs },
		hints: hints(),
		shell: Some(Shell { label: "Paused".into(), site_label: "Planet".into(), site: "Aranos".into(), bolts: "12345".into(), ..Default::default() }),
		..Default::default()
	}
}

fn dialog() -> Dialog {
	let b = |symbol, key: &str, text: &str| DialogButton { symbol, key: key.into(), text: text.into() };
	Dialog { lines: vec!["Overwrite this file?".into(), String::new(), "It cannot be undone.".into()], buttons: vec![b(Symbol::Cross, "Enter", "Yes"), b(Symbol::Circle, "Esc", "No")] }
}

fn v2(s: &PageScreen) -> (PageLayout, Vec<Prim>) {
	scoped(Skin::V2, || frame(s, &M))
}

fn v1(s: &PageScreen) -> (PageLayout, Vec<Prim>) {
	scoped(Skin::V1, || frame(s, &M))
}

/// The chamfer drawn exactly at `r` (the 2.0 box of a hit rect).
fn chamfer_at(p: &[Prim], r: Rect) -> Option<&Prim> {
	p.iter().find(|q| matches!(q, Prim::Chamfer { rect, .. } if *rect == r))
}

fn rect4(r: Rect) -> (f32, f32, f32, f32) {
	(r.x, r.y, r.w, r.h)
}

#[test]
fn v2_title_column_keeps_the_v1_rects_drawn_as_chamfer_bars_with_the_gold_selection() {
	let s = title_page();
	let (l, p) = v2(&s);
	assert_eq!(l.menu.len(), 3);
	assert_eq!(rect4(l.menu[0].rect), (48.0, 232.0, 360.0, 64.0));
	assert_eq!(l.menu[1].rect.y, 232.0 + 72.0, "gap 8");
	assert!(matches!(&p[0], Prim::RRect { rect, fill, .. } if rect.x == -5000.0 && *fill == col::NAVY.tint(scrim_alpha(3.0))), "the navy left scrim first");
	assert!(matches!(chamfer_at(&p, l.menu[0].rect), Some(Prim::Chamfer { border: Some(b), glow: Some(_), .. }) if b.colour == col::GOLD), "selected = gold");
	assert!(matches!(chamfer_at(&p, l.menu[1].rect), Some(Prim::Chamfer { border: None, glow: None, .. })), "idle bar");
	assert!(chamfer_at(&p, l.menu[2].rect).is_some());
	for (i, b) in l.menu.iter().enumerate() {
		assert_eq!(l.hit(&s, b.rect.cx(), b.rect.cy()), PageHit::Menu(i));
	}
	let mut inert = s.clone();
	inert.menu[1].live = false;
	assert_eq!(l.hit(&inert, l.menu[1].rect.cx(), l.menu[1].rect.cy()), PageHit::None, "an inert button stays inert");
}

#[test]
fn v2_title_cards_sit_in_a_side_panel_and_hit_where_drawn() {
	let s = title_page();
	let (l, p) = v2(&s);
	let pb = l.panel.as_ref().expect("panel");
	assert_eq!((pb.rect.x, pb.rect.y, pb.rect.w), (456.0, 116.0, 776.0));
	assert!(p.iter().any(|q| matches!(q, Prim::Art { .. })), "the 9-slice side panel");
	assert!(matches!(chamfer_at(&p, pb.items[2].rect), Some(Prim::Chamfer { border: Some(b), .. }) if b.colour == col::GOLD), "selected card gold");
	assert!(matches!(chamfer_at(&p, pb.items[4].rect), Some(Prim::Chamfer { top, .. }) if *top == col::EMPTY_FILL), "a dim card = the empty look");
	assert!(chamfer_at(&p, pb.items[5].rect).is_some(), "the extra row");
	for (i, it) in pb.items.iter().enumerate() {
		assert_eq!(l.hit(&s, it.rect.cx(), it.rect.cy()), PageHit::Item(i));
	}
	assert!(pb.rect.bottom() + 16.0 <= 646.0, "the side panel ends above the hint caps");
	assert_eq!(l.footer.as_ref().map(|f| (f.x, f.y)), Some((48.0, 688.0)));
}

#[test]
fn v2_rows_panels_take_the_2_0_places_and_stay_above_the_footer() {
	let (l, _) = v2(&shell_page(5));
	let pb = l.panel.as_ref().expect("panel");
	assert_eq!((pb.rect.x, pb.rect.y, pb.rect.w), (107.0, 187.0, 611.0), "the shell's grid area");
	assert_eq!(pb.items[0].rect.x, 127.0);
	assert!(pb.items[1].bar.is_some(), "a slider keeps its bar");
	let (l14, p14) = v2(&shell_page(14));
	let last = l14.panel.as_ref().unwrap().items.last().unwrap().rect;
	assert!(last.bottom() <= 632.0 + 1e-3, "14 rows end above the hint footer: {}", last.bottom());
	assert!(last.h >= 30.0, "and keep 30 units");
	// [b101 M2] With a caption (the pause Options lists) 14 rows shrink to the 2.0 floor and still end above the footer, clear of
	// every hint box (a hint wins a click).
	let mut cap14 = shell_page(14);
	if let Panel::Rows { caption, .. } = &mut cap14.panel {
		*caption = "Display".into();
	}
	let lc = v2(&cap14).0;
	let lastc = lc.panel.as_ref().unwrap().items.last().unwrap().rect;
	assert!(lastc.bottom() <= 632.0 + 1e-3, "captioned 14 rows end above the hint footer: {}", lastc.bottom());
	assert!(lastc.h >= 28.0, "{}", lastc.h);
	assert!(lc.hints.iter().all(|h| h.rect.y >= lastc.bottom()), "no hint box over the last row");
	assert_eq!(lc.hit(&cap14, lastc.cx(), lastc.bottom() - 1.0), PageHit::Item(13));
	let lc1 = v1(&cap14).0;
	assert!(lc1.panel.unwrap().items.iter().all(|it| it.rect.h >= 30.0), "Modern 1.0 keeps its 30 floor");
	let mut save = shell_page(5);
	save.panel = Panel::Cards { caption: "Save".into(), side: String::new(), cards: (0..5).map(|i| card(i, i == 0)).collect(), extra: None };
	let sp = v2(&save).0.panel.unwrap();
	assert!(sp.items.last().unwrap().rect.bottom() <= 632.0 + 1e-3, "cards shrink to fit under the shell");
	assert!(sp.items[0].rect.h >= CARD_MIN_H);
	let first = l14.panel.as_ref().unwrap().items[0].rect;
	assert!(matches!(chamfer_at(&p14, first), Some(Prim::Chamfer { border: Some(b), .. }) if b.colour == col::GOLD), "selected row gold");
	let mut title = title_page();
	title.panel = Panel::Rows { caption: "Options".into(), rows: (0..4).map(|i| row("R", i == 0)).collect() };
	assert_eq!(v2(&title).0.panel.unwrap().rect.y, 232.0, "a short list beside the column");
	title.panel = Panel::Rows { caption: "Options".into(), rows: (0..9).map(|i| row("R", i == 0)).collect() };
	assert_eq!(v2(&title).0.panel.unwrap().rect.y, 116.0, "a long list moves up");
}

#[test]
fn v2_hint_footer_is_centred_and_clickable() {
	for s in [title_page(), shell_page(5)] {
		let (l, _) = v2(&s);
		assert_eq!(l.hints.len(), 3);
		let (a, b) = (l.hints[0].rect.x, l.hints[2].rect.right());
		assert!(((a + b) * 0.5 - 640.0).abs() < 1e-3, "centred: {a} .. {b}");
		assert!(l.hints.iter().all(|h| h.text.y == 656.0));
		let at = |k: HintKind| l.hints.iter().find(|h| h.kind == k).expect("hint").rect;
		let (back, tabs) = (at(HintKind::Back), at(HintKind::Tabs));
		assert_eq!(l.hit(&s, back.cx(), back.cy()), PageHit::Hint(HintKind::Back));
		assert_eq!(l.hit(&s, tabs.cx(), tabs.cy()), PageHit::None, "the Tabs hint is plain text");
	}
}

#[test]
fn v2_dialog_is_a_side_panel_with_a_gold_primary_and_a_cyan_secondary_button() {
	let mut s = title_page();
	s.dialog = Some(dialog());
	let (l, p) = v2(&s);
	let d = l.dialog.as_ref().expect("dialog");
	assert_eq!((d.rect.x, d.rect.w), (380.0, 520.0));
	assert!((d.rect.cy() - 360.0).abs() < 1e-3, "centred");
	assert_eq!(d.buttons.len(), 2);
	for b in &d.buttons {
		assert_eq!(b.rect.h, 43.0);
		assert!(b.rect.w >= 132.0);
		assert_eq!((b.lead.rect.x, b.lead.rect.h), (b.rect.x + 14.0, 22.0));
		assert!(b.rect.bottom() <= d.rect.bottom() - 44.0 + 1e-3);
	}
	assert_eq!(d.buttons[0].text.text, "YES");
	assert!((d.buttons[1].rect.x - d.buttons[0].rect.right() - 16.0).abs() < 1e-3, "gap 16");
	assert!(((d.buttons[0].rect.x + d.buttons[1].rect.right()) * 0.5 - 640.0).abs() < 1e-3, "the row is centred");
	let at = p.iter().position(|q| matches!(q, Prim::RRect { fill, .. } if *fill == col::DIALOG_SCRIM)).expect("dialog scrim");
	assert!(p[at + 1..].iter().any(|q| matches!(q, Prim::Art { .. })), "the side panel over the scrim");
	assert!(matches!(chamfer_at(&p, d.buttons[0].rect), Some(Prim::Chamfer { top, .. }) if *top == col::GOLD_LIGHT), "primary gold");
	assert!(matches!(chamfer_at(&p, d.buttons[1].rect), Some(Prim::Chamfer { border: Some(b), .. }) if b.colour == col::CYAN), "secondary cyan");
	let (b0, b1) = (d.buttons[0].rect, d.buttons[1].rect);
	assert_eq!(l.hit(&s, b0.cx(), b0.cy()), PageHit::Button(0));
	assert_eq!(l.hit(&s, b1.cx(), b1.cy()), PageHit::Button(1));
	let mb = l.menu[0].rect;
	assert_eq!(l.hit(&s, mb.cx(), mb.cy()), PageHit::None, "the dialog swallows every other hit");
	s.device = Device::Pad;
	let (lp, _) = v2(&s);
	let lead = lp.dialog.unwrap().buttons[0].lead.rect;
	assert_eq!((lead.w, lead.h), (22.0, 22.0), "a pad disc");
}

#[test]
fn v1_page_keeps_its_numbers_and_draws_no_2_0_prims() {
	let mut s = title_page();
	s.dialog = Some(dialog());
	let (l, p) = v1(&s);
	assert!(!p.iter().any(|q| matches!(q, Prim::Chamfer { .. } | Prim::Art { .. })), "Modern 1.0 draws no chamfer or art");
	assert!(matches!(&p[0], Prim::RRect { fill, .. } if *fill == SCRIM_COLOUR.tint(scrim_alpha(3.0))));
	let pb = l.panel.as_ref().unwrap();
	assert_eq!((pb.rect.x, pb.rect.y, pb.rect.w), (456.0, 116.0, 776.0));
	assert_eq!(rect4(l.menu[0].rect), (48.0, 232.0, 360.0, 64.0));
	assert!(l.hints.iter().all(|h| h.text.y == HINT_Y), "hints on Modern 1.0's bar");
	assert!(l.hints.last().unwrap().rect.right() <= 1240.0 + 1.0, "right-aligned");
	let d = l.dialog.as_ref().unwrap();
	assert_eq!(d.buttons[0].rect.h, 44.0);
	assert_eq!(d.buttons[0].text.text, "Yes", "Modern 1.0 keeps the word as written");
	let (ls, _) = v1(&shell_page(5));
	let pb = ls.panel.unwrap();
	assert_eq!((pb.rect.x, pb.rect.y, pb.rect.w), (48.0, 116.0, 520.0), "the shell's list corner");
	assert_eq!(GEO_V1_TITLE, PanelGeo { x: PANEL_X, y: 116.0, cards_w: CARDS_W, rows_w: ROWS_W, low_y: MENU_Y, bottom: 656.0, fit_cards: false, min_row_h: 30.0 });
	let mut save = shell_page(5);
	save.panel = Panel::Cards { caption: "Save".into(), side: String::new(), cards: (0..5).map(|i| card(i, i == 0)).collect(), extra: None };
	assert!(v1(&save).0.panel.unwrap().items.iter().all(|it| it.rect.h == 80.0), "Modern 1.0 cards keep their size");
	let (a, b) = (v1(&s), v1(&s));
	assert_eq!(a.0, b.0, "pure");
}

#[test]
fn inline_keycap_takes_the_2_0_cap_only_in_2_0_widget_text_at_the_same_place() {
	use crate::ui::inline::{expand, modern2, CLOSE, OPEN};
	let plain = format!("Press {OPEN}KQ{CLOSE} now");
	let cap = |text: &str, skin: Skin| {
		let t = TextRun { x: 0.0, y: 100.0, role: FontRole::Medium, px: 20.0, colour: col::TEXT, align: Align::Left, max_w: 0.0, track: 0.0, text: text.to_string() };
		scoped(skin, || expand(&t, &M))
			.into_iter()
			.find_map(|q| if let Prim::RRect { rect, radius, fill, border } = q { Some((rect, radius, fill, border)) } else { None })
			.expect("keycap")
	};
	// A 2.0 widget's text (`modern2`): the 2.0 cap, whatever the global skin.
	let marked = modern2(&plain);
	assert_ne!(marked, plain);
	assert_eq!(modern2(&marked), marked, "idempotent");
	assert_eq!(modern2("no chips"), "no chips");
	for skin in [Skin::V1, Skin::V2] {
		let (r2, rad2, f2, b2) = cap(&marked, skin);
		assert_eq!(f2, col::CAP_FILL);
		assert_eq!(b2.expect("border").colour, col::CAP_BORDER);
		assert!((rad2 - r2.h / 6.0).abs() < 1e-4);
		// [b101 m1] Any other text (game prompts, message boxes, Classic / Original screens): build 99's cap under either skin.
		let (r1, rad1, f1, b1) = cap(&plain, skin);
		assert_eq!(f1, theme::CAP_BG);
		assert_eq!(b1.expect("border").colour, theme::CAP_BORDER);
		assert!((rad1 - r1.h * 0.25).abs() < 1e-4);
		assert_eq!(r1, r2, "same place and size");
	}
	assert_eq!(crate::ui::inline::plain(&marked), crate::ui::inline::plain(&plain), "same words");
	// A 2.0 page row holding a chip is drawn with the mark; Modern 1.0's is not.
	let mut s = shell_page(5);
	if let Panel::Rows { rows, .. } = &mut s.panel {
		rows[2].label = plain.clone();
	}
	let has = |p: &[Prim], t: &str| p.iter().any(|q| matches!(q, Prim::Text(r) if r.text == t));
	assert!(has(&v2(&s).1, &marked));
	assert!(has(&v1(&s).1, &plain));
}

#[test]
fn v2_selected_wins_over_dim_in_text_as_in_the_box() {
	assert_eq!(super::skin2::row_colours(true, true), super::skin2::row_colours(true, false));
	assert_eq!(super::skin2::row_colours(true, true).0, col::GOLD_LIGHT);
	assert_ne!(super::skin2::row_colours(false, true), super::skin2::row_colours(false, false));
}

/// [JP b21 K] A pause-shell page with no side panel (Save / Load slots, the Options list, Achievements: a `Panel` under the shell)
/// is placed by one rule: at 16:9, 16:10 and 4:3 it keeps today's rectangle (x 107, width 611); on a window wider than 16:9 it
/// moves toward the window's middle by the extra half width (at most to the centre). Layout, draw and hit share it.
#[test]
fn a_shell_panel_moves_toward_the_middle_only_on_wider_than_16_9() {
	use super::scale::Scale;
	use super::skin2::{scoped_window, window_rect};
	let shell = Shell { label: "Paused".into(), site_label: "Site".into(), site: "Veldin".into(), bolts: "10".into(), ..Default::default() };
	let rows: Vec<PageRow> = (0..5).map(|i| row(&format!("Row {i}"), i == 0)).collect();
	let screens = [
		PageScreen { menu: menu(0), shell: Some(shell.clone()), panel: Panel::Rows { caption: "Options".into(), rows: rows.clone() }, hints: hints(), ..Default::default() },
		PageScreen { menu: menu(0), shell: Some(shell), panel: Panel::Cards { caption: "Save".into(), side: String::new(), cards: (1..=5).map(|n| card(n, n == 1)).collect(), extra: None }, hints: hints(), ..Default::default() },
	];
	let x_of = |s: &PageScreen, w: u32, h: u32| {
		let win = window_rect(&Scale::fit(w, h));
		scoped_window(win, || {
			let l = scoped(Skin::V2, || super::page2::layout(s, &M));
			let p = l.panel.as_ref().expect("panel");
			// Hits share the layout: the first item is hit where it is placed.
			let r = p.items[0].rect;
			assert_eq!(l.hit(s, r.cx(), r.cy()), PageHit::Item(0), "{w}x{h}");
			(p.rect.x, p.rect.w)
		})
	};
	for s in &screens {
		// 16:9, 16:10, 4:3, Steam Deck: today's numbers.
		for (w, h) in [(1280, 720), (1920, 1080), (2560, 1440), (1920, 1200), (1280, 800), (1024, 768)] {
			assert_eq!(x_of(s, w, h), (107.0, 611.0), "{w}x{h}");
		}
		// 21:9: the extra half width (design units: 1280 x (2560 / 1920) = 1706.7 wide).
		let (x, w) = x_of(s, 2560, 1080);
		assert!((x - (107.0 + 213.33)).abs() < 0.1 && w == 611.0, "21:9 x {x}");
		let (x, _) = x_of(s, 3440, 1440);
		assert!((x - (107.0 + 220.0)).abs() < 0.1, "3440x1440 x {x}");
		// 32:9: centred on the design middle (and never past it).
		let (x, w) = x_of(s, 5120, 1440);
		assert!((x + w * 0.5 - 640.0).abs() < 0.1, "32:9 centre {}", x + w * 0.5);
	}
}
