//! The Achievements page's card texts in the "Modern 2.0" skin (build 100, package R1b). The engine's 2.0 page already drew the
//! chamfer cards (gold when focused, dim when locked) with the grade / status columns; this draws what the page adds: the cheated
//! banner, per card the grade strip, the name over the description, a bar for a counter that is running, and the scroll bar.
//! Same item rects as the 1.0 page, so the hit tests of `pause_host/ach.rs` stay. Pure.
use super::{AchBuilt, AchCard};
use rac_engine::ui::kit::page::{PanelBox, PANEL_PAD};
use rac_engine::ui::kit::skin2::{self, col};
use rac_engine::ui::prim::{Align, FontRole, Prim, Rect, Rgba};

/// The width the stat column (grade over status) keeps free at a card's right.
const STAT_W: f32 = 170.0;

fn rgba(c: [f32; 3], a: f32) -> Rgba {
	let u = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
	Rgba::rgba(u(c[0]), u(c[1]), u(c[2]), a)
}

/// One card's own prims over the kit's box `r`; `focus` = the card holds the focus.
pub(super) fn card(out: &mut Vec<Prim>, r: Rect, c: &AchCard, focus: bool) {
	let k = col::DIM_ALPHA + 0.2;
	let (name, desc) = if focus {
		(col::GOLD_LIGHT, col::WHITE)
	} else if c.unlocked {
		(col::WHITE, col::BODY)
	} else {
		(col::fade(col::TEXT2, k), col::fade(col::BODY, k))
	};
	let strip = rgba(c.grade, if c.unlocked { 1.0 } else { 0.35 });
	out.push(Prim::RRect { rect: Rect::new(r.x + 12.0, r.y + 14.0, 3.0, r.h - 28.0), radius: 1.5, fill: strip, border: None });
	let (x, w) = (r.x + PANEL_PAD + 10.0, r.w - 2.0 * PANEL_PAD - 10.0 - STAT_W);
	let (ny, dy) = if c.prog.is_some() { (r.cy() - 15.0, r.cy() + 4.0) } else { (r.cy() - 11.0, r.cy() + 12.0) };
	skin2::text(out, x, ny, FontRole::Condensed, 20.0, name, Align::Left, w, 0.02, &c.name);
	skin2::text(out, x, dy, FontRole::Regular, 13.0, desc, Align::Left, w, 0.0, &c.desc);
	if let Some(f) = c.prog {
		skin2::bar(out, Rect::new(x, r.bottom() - 15.0, (w * 0.6).min(260.0), 5.0), f, focus);
	}
}

/// The page's own prims over the 2.0 cards (see the module doc).
pub fn with_ach(mut prims: Vec<Prim>, panel: &PanelBox, a: &AchBuilt) -> Vec<Prim> {
	if let (Some(words), Some(item)) = (&a.banner, panel.items.first()) {
		let r = item.rect;
		skin2::chamfer(&mut prims, r, skin2::CUT_CARD, col::fade(col::GOLD_DEEP, 0.18), col::fade(col::GOLD_DEEP, 0.08), Some((skin2::LINE_SEL, col::GOLD_DIM)), None);
		skin2::text(&mut prims, r.x + PANEL_PAD, r.cy(), FontRole::SemiBold, 14.0, col::GOLD, Align::Left, r.w - 2.0 * PANEL_PAD, 0.0, words);
	}
	for c in &a.cards {
		let Some(item) = a.item_of(c.index).and_then(|k| panel.items.get(k)) else { continue };
		card(&mut prims, item.rect, c, c.index == a.focus);
	}
	scroll_bar(&mut prims, panel, a);
	prims
}

/// The thin bar right of the cards (only when the list is longer than the window).
fn scroll_bar(prims: &mut Vec<Prim>, panel: &PanelBox, a: &AchBuilt) {
	if a.n <= a.page {
		return;
	}
	let skip = usize::from(a.banner.is_some());
	let (Some(top), Some(last)) = (panel.items.get(skip), panel.items.last()) else { return };
	let (x, y0) = (top.rect.right() + 8.0, top.rect.y);
	let track = last.rect.bottom() - y0;
	let thumb = (track * a.page as f32 / a.n as f32).max(24.0).min(track);
	let y = y0 + (track - thumb) * a.first as f32 / (a.n - a.page) as f32;
	prims.push(Prim::RRect { rect: Rect::new(x, y0, 3.0, track), radius: 1.5, fill: col::TRACK, border: None });
	prims.push(Prim::RRect { rect: Rect::new(x, y, 3.0, thumb), radius: 1.5, fill: col::GOLD, border: None });
}

#[cfg(test)]
#[path = "pause_ach2_tests.rs"]
mod tests;
