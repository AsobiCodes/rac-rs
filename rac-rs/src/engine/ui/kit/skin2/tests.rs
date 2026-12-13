//! [b100 E2a2] Tests of the Modern 2.0 grid geometry and the 2.0 pause shell (`skin::scoped(Skin::V2, ..)`), and that Modern 1.0's
//! shell is unchanged.
use super::grid::*;
use crate::ui::prim::Rect;

fn near(a: f32, b: f32) -> bool {
	(a - b).abs() < 0.01
}

fn near_rect(r: Rect, x: f32, y: f32, w: f32, h: f32) -> bool {
	near(r.x, x) && near(r.y, y) && near(r.w, w) && near(r.h, h)
}

#[test]
fn honeycomb_cells_follow_the_mockup() {
	let c = cells(6, 4, HEX_ORIGIN, false, 24);
	assert_eq!(c.len(), 24);
	assert!(near_rect(c[0], 400.0 / 3.0, 260.0, 91.0, 91.0), "{:?}", c[0]);
	assert!(near_rect(c[1], 400.0 / 3.0 + 248.0 / 3.0, 260.0, 91.0, 91.0), "{:?}", c[1]);
	// Row 1 is shifted half a column step right and one row step down.
	assert!(near_rect(c[6], 400.0 / 3.0 + 124.0 / 3.0, 332.0, 91.0, 91.0), "{:?}", c[6]);
	assert!(near_rect(c[12], 400.0 / 3.0, 404.0, 91.0, 91.0), "{:?}", c[12]);
	// The full default honeycomb stays inside the grid area.
	for r in cells(HEX_COLS, HEX_ROWS, HEX_ORIGIN, false, 99) {
		assert!(r.x >= GRID_AREA.x && r.y >= GRID_AREA.y && r.right() <= GRID_AREA.right() && r.bottom() <= GRID_AREA.bottom(), "{r:?}");
	}
}

#[test]
fn cells_are_capped_and_row_major() {
	assert_eq!(cells(5, 3, HEX_ORIGIN, false, 99).len(), 15);
	assert_eq!(cells(3, 3, (0.0, 0.0), true, 4).len(), 4);
	assert!(cells(0, 3, (0.0, 0.0), true, 4).is_empty());
	let c = cells(3, 3, (10.0, 20.0), false, 9);
	assert!(near(c[3].y, 20.0 + HEX_STEP_Y) && near(c[3].x, 10.0 + HEX_ODD));
	assert!(near(c[6].y, 20.0 + 2.0 * HEX_STEP_Y) && near(c[6].x, 10.0));
}

#[test]
fn card_cells_fill_the_grid_width() {
	let c = cells(CARD_COLS, 6, CARD_ORIGIN, true, 24);
	assert_eq!(c.len(), 24);
	assert!(near_rect(c[0], 107.0, 195.0, 146.75, 68.0), "{:?}", c[0]);
	assert!(near(c[1].x, 107.0 + 146.75 + 8.0));
	assert!(near(c[3].right(), GRID_AREA.right()));
	// No shift on odd rows; rows CARD_H + CARD_GAP apart.
	assert!(near_rect(c[4], 107.0, 195.0 + 76.0, 146.75, 68.0), "{:?}", c[4]);
	let p = card_pitch(3);
	assert!(near(3.0 * p.w + 2.0 * CARD_GAP, GRID_AREA.w));
}

#[test]
fn hex_hit_follows_the_plate_shape() {
	let c = cells(6, 4, HEX_ORIGIN, false, 24);
	let r = c[7];
	assert!(in_hex(r, r.cx(), r.cy()));
	assert!(in_hex(r, r.cx(), r.y + 0.5), "top point");
	assert!(in_hex(r, r.cx() + 39.0, r.cy()), "flat side");
	assert!(!in_hex(r, r.cx() + 40.0, r.cy()), "past the flat side");
	assert!(!in_hex(r, r.x + 2.0, r.y + 2.0), "box corner");
	assert_eq!(hit(&c, false, r.cx(), r.cy()), Some(7));
	assert_eq!(hit(&c, false, c[0].x + 2.0, c[0].y + 2.0), None);
	assert_eq!(hit(&c, false, 5.0, 5.0), None);
	// Cards hit on the whole rect, corners included.
	let k = cells(CARD_COLS, 6, CARD_ORIGIN, true, 24);
	assert_eq!(hit(&k, true, k[5].x + 1.0, k[5].y + 1.0), Some(5));
	assert_eq!(hit(&k, true, k[0].right() + CARD_GAP * 0.5, k[0].cy()), None);
}

#[test]
fn ring_span_and_centring() {
	let c = cells(6, 4, HEX_ORIGIN, false, 1)[0];
	let ring = ring_rect(c);
	let s = 91.0 * 164.0 / 136.0;
	assert!(near_rect(ring, c.cx() - s * 0.5, c.cy() - s * 0.5, s, s), "{ring:?}");
	let (w, h) = span(6, 5, HEX_PITCH);
	assert!(near(w, 5.0 * HEX_STEP_X + HEX_ODD + HEX_SIZE) && near(h, 4.0 * HEX_STEP_Y + HEX_SIZE));
	assert_eq!(span(4, 1, HEX_PITCH).0, 3.0 * HEX_STEP_X + HEX_SIZE);
	let area = Rect::new(100.0, 100.0, 400.0, 300.0);
	let o = centred(3, 2, HEX_PITCH.scaled(0.5), area);
	let g = cells_with(3, 2, o, HEX_PITCH.scaled(0.5), 6);
	let (l, r) = (g.iter().map(|r| r.x).fold(f32::MAX, f32::min), g.iter().map(|r| r.right()).fold(f32::MIN, f32::max));
	assert!(near((l + r) * 0.5, area.cx()), "{l} {r}");
}

// ---- the pause shell ----

use super::{cap_w, col, DESIGN_RECT, EST, KEYCAP_H, PLANE};
use crate::ui::input::{Device, GlyphSet};
use crate::ui::kit::layout::{leads, LeadWhat};
use crate::ui::kit::page::{self, MenuBox, MenuButton, PageScreen};
use crate::ui::kit::page_draw;
use crate::ui::kit::shell::{self, shell2, Shell, ShellBox, SHELL_SCRIM, SHELL_SCRIM_V2, TAB_H, TAB_Y};
use crate::ui::kit::HintKind;
use crate::ui::prim::Prim;
use crate::ui::skin::{scoped, Skin};

fn shell_screen(tabs: &[&str], sel: usize, device: Device) -> PageScreen {
	PageScreen {
		menu: tabs.iter().enumerate().map(|(i, t)| MenuButton { text: t.to_string(), selected: i == sel, live: true }).collect(),
		shell: Some(Shell { label: "Paused".into(), site_label: "Logging site".into(), site: "Eudora".into(), bolts: "1,185".into(), ..Default::default() }),
		device,
		..Default::default()
	}
}

const TABS: [&str; 5] = ["Weapons", "Gadgets", "Items", "Options", "Help"];

fn place(s: &PageScreen, skin: Skin, win: Rect) -> (Vec<MenuBox>, ShellBox) {
	let s = PageScreen { window: Some(win), ..s.clone() };
	scoped(skin, || shell::place(&s, s.shell.as_ref().unwrap(), &EST))
}

fn key_w(w: &LeadWhat) -> f32 {
	match w {
		LeadWhat::Key(k) => cap_w(&EST, k, KEYCAP_H),
		LeadWhat::Pad(_) => KEYCAP_H,
	}
}

/// The fill of the first RRect over the whole plane (the one the packs cut holes in).
fn first_big_fill(prims: &[Prim]) -> Option<crate::ui::prim::Rgba> {
	prims.iter().find_map(|p| if let Prim::RRect { rect, fill, .. } = p { (rect.w >= 10000.0).then_some(*fill) } else { None })
}

#[test]
fn shell_scrim_per_skin() {
	assert_eq!(scoped(Skin::V1, shell::scrim), SHELL_SCRIM);
	assert_eq!(scoped(Skin::V2, shell::scrim), SHELL_SCRIM_V2);
	assert_eq!(SHELL_SCRIM_V2, col::NAVY_SCRIM);
	assert_ne!(SHELL_SCRIM_V2, SHELL_SCRIM);
}

#[test]
fn v2_tabs_sit_in_the_header_bar_between_the_tab_keys() {
	for device in [Device::Keyboard, Device::Pad] {
		let s = shell_screen(&TABS, 1, device);
		let (menu, sb) = place(&s, Skin::V2, DESIGN_RECT);
		let h = sb.v2.as_ref().expect("2.0 head");
		assert!(near_rect(h.bar, 80.0, 100.0, 1120.0, 56.0), "{:?}", h.bar);
		assert!(near_rect(h.badge, 47.0, 88.0, 80.0, 80.0), "{:?}", h.badge);
		assert!(near(h.badge.cy(), h.bar.cy()));
		let ws = leads(HintKind::Tabs, device, GlyphSet::PlayStation);
		assert_eq!(h.caps.len(), 2);
		assert!(near_rect(h.caps[0].rect, 137.0, h.bar.cy() - KEYCAP_H * 0.5, key_w(&ws[0]), KEYCAP_H), "{:?}", h.caps[0]);
		assert_eq!(sb.tab_px, shell2::TAB_PX);
		assert_eq!(menu.len(), TABS.len());
		let mut x = h.caps[0].rect.right();
		for (b, t) in menu.iter().zip(TABS) {
			// The hit rect is the drawn tab: the bar's height, the text and its padding, side by side.
			assert!(near(b.rect.x, x) && near(b.rect.y, h.bar.y) && near(b.rect.h, h.bar.h), "{t}: {:?}", b.rect);
			assert!(near_rect(b.bar, b.rect.x + shell2::TAB_PAD, h.bar.bottom() - 12.0, b.rect.w - 2.0 * shell2::TAB_PAD, 3.0), "{:?}", b.bar);
			assert_eq!(b.text.text, t.to_uppercase());
			assert!(near(b.text.x, b.rect.x + shell2::TAB_PAD) && near(b.text.y, h.bar.cy()));
			x = b.rect.right();
		}
		assert!(near(h.caps[1].rect.x, x), "next key right after the last tab");
		// Bolts: the figure right-aligned at 1149 on the bar's middle line, the icon left of it, the chip = icon .. figure.
		assert!(near(sb.bolts.x, 1149.0) && near(sb.bolts.y, h.bar.cy()));
		assert!(near(sb.chip.right(), 1149.0) && near(sb.chip.x, h.icon.x) && near(h.icon.w, 21.0));
		assert!(h.caps[1].rect.right() <= sb.chip.x - shell2::BOLTS_GAP);
		assert!(near(sb.label.x, 164.0) && near(sb.label.y, 77.0) && sb.label.text == "PAUSED");
		assert!(near(sb.site.x, 1173.0) && near(sb.site.y, 88.0) && near(sb.site_label.x, 1173.0) && near(sb.site_label.y, 72.0));
	}
}

#[test]
fn v2_header_follows_the_window() {
	let s = shell_screen(&TABS, 0, Device::Keyboard);
	let win = Rect::new(-320.0, -40.0, 1920.0, 800.0);
	let (menu, sb) = place(&s, Skin::V2, win);
	let h = sb.v2.as_ref().unwrap();
	assert_eq!(h.win, win);
	assert!(near_rect(h.bar, -240.0, 60.0, 1760.0, 56.0), "{:?}", h.bar);
	assert!(near(h.caps[0].rect.x, -320.0 + 137.0));
	assert!(near(menu[0].rect.y, 60.0));
	assert!(near(sb.chip.right(), 1600.0 - 131.0) && near(sb.site.x, 1600.0 - 107.0) && near(sb.label.x, -156.0));
}

#[test]
fn v2_tabs_shrink_to_fit_before_the_bolts() {
	let long = ["Weapons and gadgets", "Items and treasures", "Quick select", "Options and controls", "Achievements", "Help"];
	let s = shell_screen(&long, 0, Device::Keyboard);
	let (menu, sb) = place(&s, Skin::V2, DESIGN_RECT);
	let h = sb.v2.as_ref().unwrap();
	assert!(sb.tab_px < shell2::TAB_PX && sb.tab_px >= shell2::TAB_MIN_PX, "{}", sb.tab_px);
	if sb.tab_px > shell2::TAB_MIN_PX {
		assert!(h.caps[1].rect.right() <= sb.chip.x - shell2::BOLTS_GAP + 0.5, "{:?} {:?}", h.caps[1].rect, sb.chip);
	}
	assert!(near(menu.last().unwrap().rect.right(), h.caps[1].rect.x));
}

#[test]
fn v2_shell_draws_scrim_first_then_frame_and_gold_tab() {
	let s = shell_screen(&TABS, 2, Device::Keyboard);
	let mut l = scoped(Skin::V1, || page::layout(&s, &EST));
	let (menu, sb) = place(&s, Skin::V2, DESIGN_RECT);
	l.menu = menu;
	l.shell = Some(sb.clone());
	let mut out = Vec::new();
	scoped(Skin::V2, || shell::draw(&mut out, &s, &l, &sb));
	assert!(matches!(&out[0], Prim::RRect { rect, radius, fill, border: None } if *rect == PLANE && *radius == 0.0 && *fill == SHELL_SCRIM_V2));
	assert!(out.iter().any(|p| matches!(p, Prim::Art { .. })), "frame / header / badge art");
	// The active tab: gold text and the glowing underline exactly on its bar rect; idle tabs grey.
	let gold_tab = |t: &str| out.iter().any(|p| matches!(p, Prim::Text(r) if r.text == t && r.colour == col::GOLD));
	assert!(gold_tab("ITEMS") && !gold_tab("WEAPONS"));
	assert!(out.iter().any(|p| matches!(p, Prim::Text(r) if r.text == "WEAPONS" && r.colour == col::LABEL)));
	assert!(out.iter().any(|p| matches!(p, Prim::Chamfer { rect, glow: Some(_), .. } if *rect == l.menu[2].bar)));
	assert!(out.iter().any(|p| matches!(p, Prim::Text(r) if r.text == "1,185")));
	// Only one whole-plane RRect (the packs cut their holes in the first).
	assert_eq!(out.iter().filter(|p| matches!(p, Prim::RRect { rect, .. } if rect.w >= 10000.0)).count(), 1);
}

#[test]
fn v2_page_starts_with_the_navy_scrim() {
	let s = shell_screen(&TABS, 0, Device::Keyboard);
	let (l, prims) = scoped(Skin::V2, || page_draw::frame(&s, &EST));
	assert!(l.shell.as_ref().is_some_and(|b| b.v2.is_some()), "a 2.0 page places its shell with `shell::place`");
	assert_eq!(first_big_fill(&prims), Some(col::NAVY_SCRIM));
	assert!(prims.iter().any(|p| matches!(p, Prim::Art { .. })));
}

#[test]
fn v1_shell_is_unchanged() {
	let s = shell_screen(&TABS, 1, Device::Keyboard);
	// `place` in Modern 1.0 = `tab_boxes` + `shell_box`, whatever the window.
	let (menu, sb) = place(&s, Skin::V1, Rect::new(-320.0, 0.0, 1920.0, 720.0));
	let sh = s.shell.as_ref().unwrap();
	let (tabs, px) = shell::tab_boxes(&s, sh, &EST);
	assert_eq!(menu, tabs);
	assert_eq!(sb, shell::shell_box(sh, &EST, px));
	assert!(sb.v2.is_none());
	assert!(near(menu[0].rect.x, 48.0) && near(menu[0].rect.y, TAB_Y) && near(menu[0].rect.h, TAB_H));
	let (l, prims) = scoped(Skin::V1, || page_draw::frame(&s, &EST));
	assert!(l.shell.as_ref().is_some_and(|b| b.v2.is_none()));
	assert_eq!(first_big_fill(&prims), Some(SHELL_SCRIM));
	assert!(!prims.iter().any(|p| matches!(p, Prim::Art { .. } | Prim::Chamfer { .. })), "Modern 1.0 draws no 2.0 prims");
	let mut out = Vec::new();
	scoped(Skin::V1, || shell::draw(&mut out, &s, &l, l.shell.as_ref().unwrap()));
	assert!(matches!(&out[0], Prim::RRect { fill, .. } if *fill == SHELL_SCRIM));
	assert!(out.iter().any(|p| matches!(p, Prim::Text(r) if r.text == "GADGETS" && r.colour == crate::ui::theme::WHITE)));
}

// ---- [b101] the shell follows the real window; one skin read per page ----

#[test]
fn v2_shell_page_without_a_window_follows_the_last_drawn_window() {
	use super::{scoped_window, window, window_rect};
	use crate::ui::kit::Scale;
	let s = shell_screen(&TABS, 0, Device::Keyboard);
	assert_eq!(window(), DESIGN_RECT, "no override: the design rect in the engine's tests");
	for (w, h) in [(2560u32, 1080u32), (1280, 800)] {
		let win = window_rect(&Scale::fit(w, h));
		assert!(win != DESIGN_RECT, "{w}x{h}");
		let (l, prims) = scoped_window(win, || scoped(Skin::V2, || page_draw::frame(&s, &EST)));
		let hd = l.shell.as_ref().and_then(|b| b.v2.as_ref()).expect("2.0 header");
		assert_eq!(hd.win, win, "{w}x{h}: the frame is drawn at the window edges");
		assert!(near(hd.bar.x, win.x + shell2::BAR_X) && near(hd.bar.right(), win.right() - shell2::BAR_X), "{w}x{h}: {:?}", hd.bar);
		assert!(near(hd.bar.y, win.y + shell2::BAR_Y));
		// Hits share the layout: each tab is hit where it is drawn.
		for (i, b) in l.menu.iter().enumerate() {
			assert_eq!(l.hit(&s, b.rect.cx(), b.rect.cy()), page::PageHit::Menu(i));
		}
		assert_eq!(first_big_fill(&prims), Some(col::NAVY_SCRIM));
	}
	// An explicit `PageScreen::window` wins over the last drawn one.
	let own = Rect::new(-100.0, 0.0, 1480.0, 720.0);
	let (_, sb) = scoped_window(window_rect(&Scale::fit(1280, 800)), || place(&s, Skin::V2, own));
	assert_eq!(sb.v2.unwrap().win, own);
	assert_eq!(window(), DESIGN_RECT, "the override is gone after its scope");
}

#[test]
fn a_page_draws_and_names_its_scrim_in_the_skin_it_was_laid_out_in() {
	let s = shell_screen(&TABS, 1, Device::Keyboard);
	for (skin, other, fill) in [(Skin::V1, Skin::V2, SHELL_SCRIM), (Skin::V2, Skin::V1, SHELL_SCRIM_V2)] {
		let l = scoped(skin, || page::layout(&s, &EST));
		assert_eq!(l.skin, skin);
		assert_eq!(l.scrim(), fill);
		// The global flips between layout and draw: the prims still follow the layout (no mixed frame).
		let p = scoped(other, || page_draw::prims(&s, &l));
		assert_eq!(first_big_fill(&p), Some(fill), "{skin:?}");
		assert_eq!(p.iter().any(|q| matches!(q, Prim::Art { .. })), skin == Skin::V2, "{skin:?}");
		assert_eq!(l, scoped(other, || page::layout_in(&s, &EST, skin)), "layout_in = layout in that skin");
	}
	assert_eq!(shell::scrim_of(Skin::V1), SHELL_SCRIM);
	assert_eq!(shell::scrim_of(Skin::V2), SHELL_SCRIM_V2);
}

#[test]
fn the_window_set_by_the_renderer_is_what_a_page_without_a_scale_draws_at() {
	// [b102 F6] The production path: `ui::gpu` calls `set_window(window_rect(&scale))` each frame; a pack page then lays out
	// at `window()` with no override. (In tests `set_window` is thread-local, so other threads' renderer tests do not leak.)
	use super::{set_window, window, window_rect};
	use crate::ui::kit::Scale;
	let s = shell_screen(&TABS, 0, Device::Keyboard);
	for (w, h) in [(2560u32, 1080u32), (1280, 800)] {
		let win = window_rect(&Scale::fit(w, h));
		set_window(win);
		assert_eq!(window(), win, "{w}x{h}");
		let (l, _) = scoped(Skin::V2, || page_draw::frame(&s, &EST));
		let hd = l.shell.as_ref().and_then(|b| b.v2.as_ref()).expect("2.0 header");
		assert_eq!(hd.win, win, "{w}x{h}: the page follows the window the renderer set");
	}
}

#[test]
fn v2_shell_without_tab_keys_draws_none() {
	// [b127] Quick Select (its L1 / R1 turn the ring): the shell asks for no LB / RB tab keys; the tabs start where the prev key stood.
	for device in [Device::Keyboard, Device::Pad] {
		let mut s = shell_screen(&TABS, 1, device);
		let (with, _) = place(&s, Skin::V2, DESIGN_RECT);
		s.shell.as_mut().unwrap().no_tab_keys = true;
		let (menu, sb) = place(&s, Skin::V2, DESIGN_RECT);
		let h = sb.v2.as_ref().expect("2.0 head");
		assert!(h.caps.is_empty(), "{:?}", h.caps);
		assert_eq!(menu.len(), TABS.len());
		assert!(menu[0].rect.x < with[0].rect.x, "{:?} vs {:?}", menu[0].rect, with[0].rect);
	}
}
