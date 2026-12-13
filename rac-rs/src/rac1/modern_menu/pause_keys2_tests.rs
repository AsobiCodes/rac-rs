//! Tests of the Modern 2.0 Controls table (`pause_keys2.rs`): its own geometry under the 2.0 pause shell's header (draw, `cell_rect`
//! and `hit` read the same `geo()`; Modern 1.0 keeps `GEO_V1`), keys are keycaps, no 1.0 colours.
use super::*;
use crate::kbm_actions::TABLE;
use rac_engine::input::kbm::{Binds, Cap};
use rac_engine::ui::skin::{scoped, Skin};

#[test]
fn the_2_0_table_draws_keycaps_a_gold_row_and_the_hint_chips() {
	let rows = rows_of(&TABLE, &Binds::defaults(&TABLE), 0, false, false);
	let k = KeysBuilt { caption: "Controls".into(), cols: ["a".into(), "b".into(), "c".into()], rows, lang: 0, device: Device::Keyboard, glyphs: GlyphSet::Letters };
	let mut ui = Ui::default();
	ui.follow(&k.rows);
	let v1 = draw(&k, &ui, Cap::Idle, 0, Vec::new());
	let v2 = scoped(Skin::V2, || draw(&k, &ui, Cap::Idle, 0, Vec::new()));
	assert_ne!(v1, v2);
	let texts = |l: &[Prim]| l.iter().filter(|p| matches!(p, Prim::Text(t) if t.text == "Tab" || t.text == "Del")).count();
	assert_eq!(texts(&v2), 2, "Tab and Del as keycaps");
	assert!(v2.iter().any(|p| matches!(p, Prim::Text(t) if t.colour == rac_engine::ui::kit::skin2::col::GOLD_LIGHT)), "the focused row is gold");
	ui.notice = Some((Clear::Refused, 100));
	assert!(scoped(Skin::V2, || draw(&k, &ui, Cap::Idle, 200, Vec::new())).len() > v2.len());
}

/// A prim's left x and top edge (a text run: its centre line less half its size); None for markers without a place.
fn left_top(p: &Prim) -> Option<(f32, f32)> {
	match p {
		Prim::RRect { rect, .. } | Prim::Chamfer { rect, .. } | Prim::Glyph { rect, .. } | Prim::Chevron { rect, .. } | Prim::Image { rect, .. } | Prim::Art { rect, .. } | Prim::ClipPush { rect, .. } => Some((rect.x, rect.y)),
		Prim::Text(t) => Some((t.x, t.y - t.px * 0.5)),
		_ => None,
	}
}

/// [JP b18 A2] (review B17 P1, M1, N1) The 2.0 Controls page read from its own draw list, in every language, with the list at the top
/// and scrolled to the end: the panel, everything on it and the refusal notice stay under the pause shell's header bar (and under its
/// badge where they share x), the panel ends above the hint caps, the 13 rows fit with the notice under them inside the panel, and
/// every drawn cell is `cell_rect` and hits its own row and slot (draw and hit read one geometry).
#[test]
fn the_2_0_table_sits_under_the_header_and_its_cells_hit_their_rows() {
	use rac_engine::ui::kit::shell::shell2;
	use rac_engine::ui::kit::skin2::{self, grid};
	let g = scoped(Skin::V2, geo);
	assert_eq!(g, keys2::GEO);
	let head = shell2::BAR_Y + shell2::BAR_H;
	let badge = shell2::BADGE;
	let hint_top = grid::HINT_Y - skin2::HINT_CAP_H.max(skin2::KEYCAP_H) * 0.5;
	let list_end = g.list_y + VISIBLE as f32 * g.rh;
	for lang in 0..5 {
		let rows = rows_of(&TABLE, &Binds::defaults(&TABLE), lang, false, false);
		assert!(rows.len() > VISIBLE, "lang {lang}: the table scrolls");
		let k = KeysBuilt { caption: "Controls".into(), cols: ["a".into(), "b".into(), "c".into()], rows, lang, device: Device::Keyboard, glyphs: GlyphSet::Letters };
		for last in [false, true] {
			let mut ui = Ui { row: if last { k.rows.len() - 1 } else { 0 }, ..Ui::default() };
			ui.follow(&k.rows);
			ui.notice = Some((Clear::Refused, 0));
			let what = format!("lang {lang} top {}", ui.top);
			scoped(Skin::V2, || {
				let list = draw(&k, &ui, Cap::Idle, 0, Vec::new());
				let panel = list.iter().find_map(|p| match p { Prim::Chamfer { rect, .. } => Some(*rect), _ => None }).unwrap();
				assert_eq!(panel, Rect::new(g.px, g.py, g.pw, g.ph), "{what}");
				for p in &list {
					if let Some((x, y)) = left_top(p) {
						assert!(y >= head, "{what}: {p:?} reaches into the header bar (bottom {head})");
						assert!(x >= badge.right() || y >= badge.bottom(), "{what}: {p:?} reaches into the badge");
					}
				}
				assert!(panel.bottom() <= hint_top, "{what}: panel bottom {} vs the hint caps' top {hint_top}", panel.bottom());
				// the refusal notice: under the 13 rows, inside the panel
				let msg = rac_engine::ui::inline::modern2(REFUSED[lang]);
				let at = list.iter().find_map(|p| match p { Prim::Text(t) if t.text == msg => Some((t.x, t.y)), _ => None }).expect("the notice text");
				let notice = list.iter().find_map(|p| match p { Prim::Chamfer { rect, .. } if *rect != panel && rect.contains(at.0, at.1) => Some(*rect), _ => None }).expect("the notice box");
				assert!(notice.y >= list_end, "{what}: notice top {} under the list end {list_end}", notice.y);
				assert!(notice.bottom() <= panel.bottom() - skin2::LINE, "{what}: notice bottom {} inside the panel", notice.bottom());
				// 13 rows: every visible selectable row has its row box
				let vis = &k.rows[ui.top..ui.top + VISIBLE];
				let boxes = list.iter().filter(|p| matches!(p, Prim::Chamfer { rect, .. } if rect.x == g.px + 12.0 && rect.w == g.pw - 34.0)).count();
				assert_eq!(boxes, vis.iter().filter(|r| r.selectable()).count(), "{what}");
				// draw and hit agree: a row's label hits the row, each drawn cell is `cell_rect` and hits its slot
				for (kk, row) in vis.iter().enumerate() {
					let y = g.list_y + (kk as f32 + 0.5) * g.rh;
					assert_eq!(hit(&k.rows, ui.top, g.label_x, y), row.selectable().then_some((ui.top + kk, 0)), "{what} row {kk}");
					let slots = match row {
						Row::Action { .. } => 2,
						Row::Device { .. } | Row::Mouse { .. } => 1,
						_ => 0,
					};
					for s in 0..slots {
						let r = cell_rect(kk, s);
						assert!(list.iter().any(|p| matches!(p, Prim::Chamfer { rect, .. } if *rect == r)), "{what} row {kk} slot {s}: drawn at cell_rect {r:?}");
						assert_eq!(hit(&k.rows, ui.top, r.cx(), r.cy()), Some((ui.top + kk, s)), "{what} row {kk} slot {s}");
					}
				}
				assert_eq!(hit(&k.rows, ui.top, g.label_x, list_end), None, "{what}: under the list");
				assert_eq!(hit(&k.rows, ui.top, g.label_x, head - 1.0), None, "{what}: the header bar");
			});
		}
	}
	// the kit's grid pages share the hint row: side panel and grid area end above its caps too
	assert!(grid::SIDE_PANEL.bottom() <= hint_top);
	assert!(grid::GRID_AREA.bottom() <= hint_top);
	// the chips sit on the same baseline as the shell's caps
	let k = KeysBuilt { caption: "Controls".into(), cols: ["a".into(), "b".into(), "c".into()], rows: Vec::new(), lang: 0, device: Device::Keyboard, glyphs: GlyphSet::Letters };
	let v2 = scoped(Skin::V2, || draw(&k, &Ui::default(), Cap::Idle, 0, Vec::new()));
	let tab = v2.iter().find_map(|p| match p { Prim::Text(t) if t.text == "Tab" => Some(t.y), _ => None }).unwrap();
	assert_eq!(tab, grid::HINT_Y);
}

/// [JP b18 A2] Modern 1.0 keeps its geometry: `geo`, `cell_rect` and the panel as before the 2.0 geometry existed.
#[test]
fn modern_1_0_keeps_its_geometry() {
	scoped(Skin::V1, || {
		assert_eq!(geo(), GEO_V1);
		assert_eq!(cell_rect(0, 0), Rect::new(324.0, 185.0, 232.0, 28.0));
		assert_eq!(cell_rect(1, 1), Rect::new(564.0, 219.0, 232.0, 28.0));
		let k = KeysBuilt { caption: "Controls".into(), cols: ["a".into(), "b".into(), "c".into()], rows: Vec::new(), lang: 0, device: Device::Keyboard, glyphs: GlyphSet::Letters };
		let v1 = draw(&k, &Ui::default(), Cap::Idle, 0, Vec::new());
		let panel = v1.iter().find_map(|p| match p { Prim::RRect { rect, .. } => Some(*rect), _ => None }).unwrap();
		assert_eq!(panel, Rect::new(48.0, 116.0, 776.0, 540.0));
	});
}

/// [b20 P1] (review B19 B M1) The list clip holds the selected row's gold marker (+ its glow), and no row text starts left of the panel.
#[test]
fn the_list_clip_holds_the_marker_and_no_row_text_leaves_the_panel() {
	use rac_engine::ui::kit::skin2;
	let g = scoped(Skin::V2, geo);
	for lang in 0..5 {
		let rows = rows_of(&TABLE, &Binds::defaults(&TABLE), lang, false, false);
		let k = KeysBuilt { caption: "Controls".into(), cols: ["a".into(), "b".into(), "c".into()], rows, lang, device: Device::Keyboard, glyphs: GlyphSet::Letters };
		for first in [true, false] {
			let mut ui = Ui { row: if first { 1 } else { k.rows.len() - 1 }, ..Ui::default() };
			ui.follow(&k.rows);
			let list = scoped(Skin::V2, || draw(&k, &ui, Cap::Idle, 0, Vec::new()));
			let at = list.iter().position(|p| matches!(p, Prim::ClipPush { .. })).expect("the list clip");
			let clip = match &list[at] { Prim::ClipPush { rect, .. } => *rect, _ => unreachable!() };
			// the marker: the drawn gold marker prim (15 left of the row box at px + 12) and its glow [b21 L, review B20 A-n3: read from the
			// draw list, not hard-coded]
			let marker = list.iter().find_map(|p| match p {
				Prim::Chamfer { rect, glow: Some(gl), .. } if rect.w == skin2::MARKER_W => Some((rect.x, gl.radius)),
				_ => None,
			}).expect("the focused row's marker");
			assert_eq!(marker.0, g.px + 12.0 - skin2::MARKER_DX, "lang {lang}: the marker sits where the test assumes");
			assert!(clip.x <= marker.0 - marker.1, "lang {lang}: clip x {} vs marker + glow {}", clip.x, marker.0 - marker.1);
			assert!(clip.right() >= g.px + g.pw, "lang {lang}: right edge kept");
			let pop = at + list[at..].iter().position(|p| matches!(p, Prim::ClipPop)).expect("pop");
			let mut texts = 0;
			for p in &list[at + 1..pop] {
				if let Prim::Text(t) = p {
					texts += 1;
					// the run's whole extent by its alignment (the anchor is the left edge, the centre or the right edge)
					let w = rac_engine::ui::font::raw_width(t.role, t.px, &t.text) + t.track * t.px * t.text.chars().count() as f32;
					let left = match t.align {
						Align::Left => t.x,
						Align::Center => t.x - w * 0.5,
						Align::Right => t.x - w,
					};
					assert!(left >= g.px, "lang {lang}: row text {:?} (anchor {}, width {w}) starts at {left} left of the panel {}", t.text, t.x, g.px);
					assert!(left + w <= g.px + g.pw, "lang {lang}: row text {:?} ends at {} right of the panel {}", t.text, left + w, g.px + g.pw);
				}
			}
			assert!(texts > 0, "lang {lang}: the walk saw row texts");
		}
	}
}
