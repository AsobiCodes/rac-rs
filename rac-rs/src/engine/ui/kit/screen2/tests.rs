//! [b100] Modern 2.0 options screen: rows, controls, pills, hints, detail and peek pill are laid out where the 2.0 board puts them
//! and are hit where they are drawn; Modern 1.0 (no skin scope) is untouched.
use super::{Extra, CONTENT_Y, HINT_CY, LIST, PANEL, PILL_RIGHT, ROW_H, ROW_STEP, VIEW};
use crate::ui::kit::data::{BoxData, Chip, Control, Detail, Footer, Hint, HintKind, Item, Meter, RowData, Screen};
use crate::ui::kit::hit::{hit, Hit};
use crate::ui::kit::layout::{self, CtrlBox, ItemBox, Layout};
use crate::ui::kit::text::FixedAdvance;
use crate::ui::kit::{draw, frame};
use crate::ui::prim::{Prim, Rect};
use crate::ui::skin::{scoped, Skin};

const M: FixedAdvance = FixedAdvance(0.5);

fn row(label: &str, control: Control) -> Item {
	Item::Row(RowData { label: label.to_string(), dim: false, control })
}

fn chip(t: &str, selected: bool) -> Chip {
	Chip { text: t.to_string(), selected, disabled: false }
}

fn detail() -> Detail {
	Detail {
		path: "Options / Display".to_string(),
		title: "Upscaler".to_string(),
		now: Some(("Now:".to_string(), "DLSS".to_string())),
		default: Some(("Default:".to_string(), "Off".to_string())),
		body: "Renders fewer pixels and fills the rest in. ".repeat(4),
		note: Some("Needs a restart.".to_string()),
		boxed: Some(BoxData { text: "A driver update is needed for this.".to_string(), button: "Open".to_string() }),
		meter: Some(Meter { label: "Speed cost".to_string(), level: 2, max: 3, text: "Medium".to_string() }),
		footer: Some(Footer { note: "Look at the game behind the menu.".to_string(), button: "View game".to_string(), lead: HintKind::Peek }),
	}
}

fn screen() -> Screen {
	let hint = |kind, t: &str| Hint { kind, text: t.to_string() };
	Screen {
		title: "Paused \u{b7} Options".to_string(),
		status: "Changes save at once".to_string(),
		tabs: ["Display", "Graphics", "Camera", "Sound"].iter().map(|t| t.to_string()).collect(),
		tab: 1,
		items: vec![
			Item::Section("Picture".to_string()),
			row("Upscaler", Control::Choice { value: "DLSS".to_string(), index: 1, count: 3 }),
			row("Frame smoothing", Control::Toggle { value: "On".to_string(), on: true }),
			row("Brightness", Control::Slider { value: "50".to_string(), t: 0.5 }),
			row("Quality", Control::Chips(vec![chip("Low", false), chip("High", true)])),
			Item::Row(RowData { label: "Sharpness".to_string(), dim: true, control: Control::Toggle { value: "Off".to_string(), on: false } }),
		],
		focus: Some(1),
		detail: Some(detail()),
		hints: vec![hint(HintKind::Change, "Change"), hint(HintKind::Back, "Back"), hint(HintKind::Reset, "Reset"), hint(HintKind::Peek, "View game")],
		peek_text: "Back to the menu".to_string(),
		tags: vec![(5, "Needs Upscaler".to_string())],
		values: vec![chip("Off", false), chip("DLSS", true), chip("FSR", false)],
		..Screen::default()
	}
}

fn v2(s: &Screen) -> (Layout, Vec<Prim>) {
	scoped(Skin::V2, || frame(s, &M))
}

fn rows(l: &Layout) -> Vec<(usize, Rect)> {
	l.items.iter().enumerate().filter_map(|(i, it)| matches!(it, ItemBox::Row { .. }).then(|| (i, it.rect()))).collect()
}

fn centre(r: Rect) -> (f32, f32) {
	(r.cx(), r.cy())
}

#[test]
fn rows_sit_in_the_list_at_their_pitch() {
	let (l, _) = v2(&screen());
	assert_eq!((l.list, l.viewport), (LIST, VIEW));
	let rs = rows(&l);
	assert_eq!(rs.len(), 5);
	for (_, r) in &rs {
		assert_eq!((r.x, r.w, r.h), (LIST.x, LIST.w, ROW_H));
		assert!(r.y >= CONTENT_Y && r.bottom() <= LIST.bottom(), "{r:?}");
	}
	for p in rs.windows(2) {
		assert_eq!(p[1].1.y - p[0].1.y, ROW_STEP);
	}
}

#[test]
fn controls_hit_where_they_are() {
	let (l, _) = v2(&screen());
	for (i, it) in l.items.iter().enumerate() {
		let ItemBox::Row { label_hit, ctrl, .. } = it else { continue };
		let (x, y) = centre(*label_hit);
		assert_eq!(hit(&l, false, x, y), Hit::Row(i), "label of {i}");
		match ctrl {
			CtrlBox::Choice { prev, next, .. } => {
				assert_eq!(hit(&l, false, prev.cx(), prev.cy()), Hit::Prev(i));
				assert_eq!(hit(&l, false, next.cx(), next.cy()), Hit::Next(i));
			}
			CtrlBox::Toggle { switch, .. } => assert_eq!(hit(&l, false, switch.cx(), switch.cy()), Hit::Switch(i)),
			CtrlBox::Slider { track, .. } => assert_eq!(hit(&l, false, track.cx(), track.cy()), Hit::Slider(i)),
			CtrlBox::Chips(cs) => {
				for (k, c) in cs.iter().enumerate() {
					assert_eq!(hit(&l, false, c.cx(), c.cy()), Hit::Chip(i, k));
				}
			}
			CtrlBox::None => {}
		}
	}
}

#[test]
fn reason_tag_sits_on_its_dim_row() {
	let (l, _) = v2(&screen());
	assert_eq!(l.extra.tags.len(), 1);
	let (i, tag, text) = &l.extra.tags[0];
	assert_eq!((*i, text.as_str()), (5, "NEEDS UPSCALER"));
	let r = l.items[5].rect();
	assert!((tag.cy() - r.cy()).abs() < 0.01 && tag.x > r.x + 120.0 && tag.right() < r.right());
	let ItemBox::Row { label_hit, ctrl: CtrlBox::Toggle { value, .. }, .. } = &l.items[5] else { panic!("row 5") };
	assert!(label_hit.right() <= tag.x && tag.right() <= value.x);
}

#[test]
fn pills_hit_and_stay_left_of_the_panel() {
	let mut s = screen();
	s.tabs = (0..7).map(|i| format!("A rather long tab name {i}")).collect();
	let (l, _) = v2(&s);
	let h = &l.head;
	assert_eq!(h.tabs.len(), 7);
	assert!(h.tab_prev.rect.right() <= h.tabs[0].rect.x);
	assert!(h.tab_next.rect.right() <= PILL_RIGHT + 0.01, "{:?}", h.tab_next.rect);
	for (i, t) in h.tabs.iter().enumerate() {
		assert!(t.rect.right() <= h.tab_next.rect.x);
		assert_eq!(hit(&l, false, t.rect.cx(), t.rect.cy()), Hit::Tab(i));
	}
	assert_eq!(hit(&l, false, h.tab_prev.rect.cx(), h.tab_prev.rect.cy()), Hit::TabPrev);
	assert_eq!(hit(&l, false, h.tab_next.rect.cx(), h.tab_next.rect.cy()), Hit::TabNext);
}

#[test]
fn hints_are_centred_and_reset_peek_hit() {
	let (l, _) = v2(&screen());
	assert_eq!(l.hints.len(), 4);
	let (a, b) = (l.hints[0].rect.x + 6.0, l.hints[3].rect.right() - 6.0);
	assert!(((a + b) * 0.5 - 640.0).abs() < 0.5, "{a} {b}");
	for h in &l.hints {
		assert_eq!(h.text.y, HINT_CY);
	}
	for k in [HintKind::Reset, HintKind::Peek] {
		let r = l.hints.iter().find(|h| h.kind == k).unwrap().rect;
		assert_eq!(hit(&l, false, r.cx(), r.cy()), Hit::Hint(k));
	}
}

#[test]
fn detail_buttons_hit_inside_the_panel() {
	let s = screen();
	let (l, p) = v2(&s);
	let d = l.detail.as_ref().unwrap();
	assert_eq!(d.panel, PANEL);
	assert!(d.now.is_none() && d.default.is_none());
	assert_eq!(d.path.text, "OPTIONS / DISPLAY \u{b7} DEFAULT OFF");
	let f = d.footer.as_ref().unwrap();
	let b = d.boxed.as_ref().unwrap();
	for r in [f.button, b.button, b.rect] {
		assert!(r.x >= PANEL.x && r.right() <= PANEL.right() && r.y >= PANEL.y && r.bottom() <= PANEL.bottom(), "{r:?}");
	}
	assert_eq!(hit(&l, false, f.button.cx(), f.button.cy()), Hit::DetailFooter);
	assert_eq!(hit(&l, false, b.button.cx(), b.button.cy()), Hit::DetailBox);
	let mt = d.meter.as_ref().unwrap();
	assert!(b.rect.bottom() <= mt.sep.y && mt.sep.y < f.sep.y);
	assert!(d.text_bottom().unwrap() <= d.floor() + 0.5, "{:?} {}", d.text_bottom(), d.floor());
	assert_eq!(l.extra.chips.len(), 3);
	assert!(l.extra.chips[1].2 && l.extra.chips.iter().all(|(r, ..)| r.x >= 792.0 && r.right() <= 792.0 + 369.0 + 0.01));
	assert!(p.iter().any(|x| matches!(x, Prim::Art { .. })), "frame / panel art drawn");
}

#[test]
fn clips_balance_and_rows_are_chamfers() {
	let (_, p) = v2(&screen());
	let push = p.iter().filter(|x| matches!(x, Prim::ClipPush { .. })).count();
	let pop = p.iter().filter(|x| matches!(x, Prim::ClipPop)).count();
	assert_eq!((push, pop), (1, 1));
	assert!(matches!(p[0], Prim::Backdrop { .. }));
	assert!(p.iter().filter(|x| matches!(x, Prim::Chamfer { .. })).count() >= 5);
}

#[test]
fn peek_shows_only_the_pill_and_it_hits() {
	let mut s = screen();
	s.peek = true;
	let (l, p) = v2(&s);
	assert_eq!(hit(&l, true, l.pill.cx(), l.pill.cy()), Hit::PeekPill);
	assert_eq!(hit(&l, true, 5.0, 5.0), Hit::None);
	assert!(matches!(p[0], Prim::Backdrop { .. }));
	assert!(!p.iter().any(|x| matches!(x, Prim::Art { .. } | Prim::ClipPush { .. })));
}

#[test]
fn scroll_clamps_and_keeps_the_last_row_inside() {
	let mut s = screen();
	s.items = (0..40).map(|i| row(&format!("Row {i}"), Control::Toggle { value: "On".to_string(), on: true })).collect();
	s.tags.clear();
	s.scroll = 1.0e6;
	let (l, _) = v2(&s);
	assert!(l.max_scroll > 0.0 && l.scroll == l.max_scroll);
	let last = l.items.last().unwrap().rect();
	assert!(last.bottom() <= VIEW.bottom() && last.bottom() > VIEW.bottom() - ROW_STEP, "{last:?}");
	let first = l.items[0].rect();
	assert_eq!(first.y, CONTENT_Y - l.scroll);
}

#[test]
fn modern_1_0_is_untouched() {
	let s = screen();
	let (l, p) = scoped(Skin::V1, || frame(&s, &M));
	assert_eq!(l.extra, Extra::default());
	assert_eq!(l.list, layout::LIST);
	assert_eq!(p, scoped(Skin::V1, || draw::prims(&s, &l)));
	assert!(!p.iter().any(|x| matches!(x, Prim::Chamfer { .. } | Prim::Art { .. })));
	// the 2.0 layout of the same screen is a different one
	assert_ne!(v2(&s).0.list, l.list);
}

#[test]
fn host_frame_takes_the_2_0_path() {
	let mut ui = crate::ui::testkit::new_ui();
	ui.set_window(2560, 1080);
	let (l, p) = scoped(Skin::V2, || ui.frame());
	assert_eq!(l.list, LIST);
	// the header bar reaches the wide window's edges (left of design 0)
	assert!(p.iter().any(|x| matches!(x, Prim::Art { rect, .. } if rect.x < 0.0)));
}

#[test]
fn a_tall_box_text_is_cut_so_the_box_never_passes_the_floor() {
	let mut s = screen();
	if let Some(d) = s.detail.as_mut() {
		d.boxed = Some(BoxData { text: "A very long language text for the box that wraps over many lines. ".repeat(12), button: "Open".to_string() });
		d.title = "A long title that wraps over two lines of the panel".to_string();
	}
	let (l, _) = v2(&s);
	let d = l.detail.as_ref().unwrap();
	let b = d.boxed.as_ref().unwrap();
	assert!(b.rect.bottom() <= d.floor() + 0.5, "box bottom {} floor {}", b.rect.bottom(), d.floor());
	assert!(b.lines.last().is_some_and(|x| x.text.ends_with('\u{2026}')), "the cut box text ends with an ellipsis");
	assert!(!d.body.is_empty());
	assert!(d.text_bottom().unwrap() <= d.floor() + 0.5);
}
