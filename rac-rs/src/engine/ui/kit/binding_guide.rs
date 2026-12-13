//! Read-only controls reference. Each game chooses its actions and captions.
//! Use gameplay slots even from a menu, where the bindings that actually
//! dismiss the page may deliberately differ.
use super::{skin2 as k, TextMeasure};
use crate::input::{binds::PHYS, kbm::{names, Binds, Table}};
use crate::ui::{
	input::{Device, GlyphSet},
	prim::{Align, Border, FontRole, Prim, Rect, Rgba, Symbol, TextRun},
	theme,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Button {
	Key(String),
	Face(Symbol),
	Stick(&'static str),
}

pub enum Line<'a> {
	Heading(&'a str, &'a str),
	Binding(&'a str, Vec<Button>),
}

// A pad binding is a physical slot. Face glyphs and shoulder names come from
// the same glyph family as the shell, including Nintendo letter positions.
fn physical(p: u8, glyphs: GlyphSet) -> Option<Button> {
	let (id, _, name, _) = *PHYS.get(usize::from(p))?;
	let label = match id {
		"a" => return Some(Button::Face(Symbol::Cross)),
		"b" => return Some(Button::Face(Symbol::Circle)),
		"x" => return Some(Button::Face(Symbol::Square)),
		"y" => return Some(Button::Face(Symbol::Triangle)),
		"lb" => glyphs.shoulders().0,
		"rb" => glyphs.shoulders().1,
		"lt" => glyphs.triggers().0,
		"rt" => glyphs.triggers().1,
		"back" => glyphs.select(),
		"start" if glyphs == GlyphSet::Switch => "+",
		_ => name,
	};
	Some(Button::Key(label.to_owned()))
}

pub struct Bindings<'a> {
	pub table: &'a Table,
	pub slots: &'a Binds,
	pub device: Device,
	pub glyphs: GlyphSet,
}

impl Bindings<'_> {
	/// Aliases with the same effect contribute their own slots. Cleared
	/// actions stay empty until the player assigns a new binding.
	pub fn buttons(&self, ids: &[&str]) -> Vec<Button> {
		let mut out = Vec::new();
		for id in ids {
			let Some(i) = self.table.index(id) else { continue };
			match self.device {
				Device::Keyboard => {
					for input in self.slots.0[i].into_iter().flatten() {
						out.push(Button::Key(names::short_name(input)));
					}
				}
				Device::Pad if self.table.actions[i].pad_ok => {
					out.extend(self.slots.1[i].into_iter().flatten().filter_map(|p| physical(p, self.glyphs)));
				}
				Device::Pad => {}
			}
		}
		let mut unique = Vec::with_capacity(out.len());
		for button in out {
			if !unique.contains(&button) { unique.push(button); }
		}
		unique
	}
}

fn text(out: &mut Vec<Prim>, rect: Rect, label: &str, size: f32, ink: Rgba, align: Align) {
	let x = match align { Align::Left => rect.x, Align::Right => rect.right(), Align::Center => rect.cx() };
	out.push(Prim::Text(TextRun {
		x, y: rect.cy(), role: FontRole::Medium, px: size, colour: ink, align, max_w: rect.w.max(1.0), track: 0.0, text: label.to_owned(),
	}));
}

fn round(out: &mut Vec<Prim>, rect: Rect, radius: f32, fill: Rgba, stroke: Rgba) {
	out.push(Prim::RRect { rect, radius, fill, border: Some(Border { width: 1.0, colour: stroke }) });
}

fn button(out: &mut Vec<Prim>, rect: Rect, item: &Button, glyphs: GlyphSet, v2: bool) {
	let ink = if v2 { k::col::TEXT } else { theme::WHITE };
	let border = if v2 { k::col::CYAN } else { theme::ACCENT };
	match item {
		Button::Face(sym) => out.push(Prim::Glyph { rect, kind: glyphs.glyph(*sym), colour: theme::symbol_colour(*sym) }),
		Button::Stick(side) => {
			round(out, rect, rect.h * 0.5, border.tint(0.10), border.tint(0.75));
			round(out, rect.inset(3.0), rect.h * 0.5 - 3.0, border.tint(0.15), border.tint(0.45));
			text(out, rect, &crate::ui::ja::keep_str(side), rect.h * 0.39, ink, Align::Center);
		}
		Button::Key(label) => {
			round(out, rect, rect.h * 0.18, ink.tint(0.08), ink.tint(0.55));
			let face = Rect::new(rect.x + 3.0, rect.y, rect.w - 6.0, rect.h);
			text(out, face, &crate::ui::ja::keep_str(label), rect.h * 0.58, ink, Align::Center);
		}
	}
}

fn binding(out: &mut Vec<Prim>, m: &dyn TextMeasure, row: Rect, label: &str, items: &[Button], glyphs: GlyphSet, v2: bool) {
	let ink = if v2 { k::col::TEXT } else { theme::TEXT_BODY };
	let h = (row.h - 8.0).clamp(19.0, 31.0);
	let px = (row.h * 0.52).clamp(15.0, 19.0);
	let mut end = row.right();
	if items.is_empty() {
		text(out, row, "-", px, ink.tint(0.65), Align::Right);
		end -= h;
	}
	// Keep the full label area even for two alternate keys on each alias.
	// Use a single shorter cap size for the entire row when the group is long.
	let max_width = row.w * 0.54;
	let gap = 7.0;
	let lengths: Vec<_> = items.iter().map(|item| match item {
		Button::Key(key) => k::cap_w(m, key, h),
		_ => h,
	}).collect();
	let scale = ((max_width - gap * items.len().saturating_sub(1) as f32) / lengths.iter().sum::<f32>().max(1.0)).clamp(0.0, 1.0);
	for (item, width) in items.iter().zip(lengths).rev() {
		let w = width * scale;
		let height = h.min(w);
		end -= w;
		button(out, Rect::new(end, row.cy() - height * 0.5, w, height), item, glyphs, v2);
		end -= gap;
	}
	text(out, Rect::new(row.x, row.y, end - row.x - 8.0, row.h), label, px, ink, Align::Left);
}

/// Two columns of inert reference rows. The caller retains the page's tabs,
/// title, hints and Back handling. No texture holes or interactive hit boxes.
pub fn draw(out: &mut Vec<Prim>, m: &dyn TextMeasure, area: Rect, columns: [&[Line<'_>]; 2], glyphs: GlyphSet) {
	let v2 = crate::ui::skin::v2();
	let gap = 24.0;
	let width = (area.w - gap) * 0.5;
	for (i, lines) in columns.into_iter().enumerate() {
		if lines.is_empty() { continue; }
		let panel = Rect::new(area.x + i as f32 * (width + gap), area.y, width, area.h);
		if v2 { k::boxed(out, panel, k::Look::Owned); }
		else { round(out, panel, 16.0, theme::PANEL, theme::HAIRLINE); }
		let pitch = (panel.h - 22.0) / lines.len() as f32;
		let accent = if v2 { k::col::GOLD } else { theme::ACCENT };
		for (j, line) in lines.iter().enumerate() {
			let row = Rect::new(panel.x + 23.0, panel.y + 11.0 + j as f32 * pitch, panel.w - 46.0, pitch);
			match line {
				Line::Heading(label, detail) => {
					text(out, Rect::new(row.x, row.y, row.w * 0.65, row.h), &label.to_uppercase(), 15.0, accent, Align::Left);
					if !detail.is_empty() { text(out, row, detail, 15.0, accent, Align::Right); }
				}
				Line::Binding(label, items) => binding(out, m, row, label, items, glyphs, v2),
			}
			if j + 1 < lines.len() {
				let colour = if matches!(line, Line::Heading(..)) { accent.tint(0.52) } else { theme::WHITE.tint(0.11) };
				out.push(Prim::RRect { rect: Rect::new(row.x, row.bottom() - 0.5, row.w, 1.0), radius: 0.0, fill: colour, border: None });
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::input::kbm::{generic::TABLE, Input, Mouse, Wheel};

	#[test]
	fn alternate_and_cleared_slots_never_pick_a_shipped_default() {
		let mut b = Binds::defaults(&TABLE);
		let cross = TABLE.index("cross").unwrap();
		b.0[cross] = [Some(Input::Mouse(Mouse::Back)), Some(Input::Wheel(Wheel::Down))];
		b.1[cross] = [None, None];
		let keyboard = Bindings { table: &TABLE, slots: &b, device: Device::Keyboard, glyphs: GlyphSet::Letters };
		assert_eq!(keyboard.buttons(&["absent", "cross", "cross"]), [Button::Key("Mouse 4".into()), Button::Key("Wheel down".into())]);
		let pad = Bindings { device: Device::Pad, ..keyboard };
		assert!(pad.buttons(&["cross"]).is_empty());
	}

	#[test]
	fn physical_slots_map_in_all_three_glyph_families() {
		for glyphs in [GlyphSet::PlayStation, GlyphSet::Letters, GlyphSet::Switch] {
			for i in 0..PHYS.len() { assert!(physical(i as u8, glyphs).is_some()); }
			assert_eq!(physical(255, glyphs), None);
			assert_eq!(physical(2, glyphs), Some(Button::Face(Symbol::Square)));
			assert_eq!(physical(7, glyphs), Some(Button::Key(glyphs.select().into())));
			assert_eq!(physical(15, glyphs), Some(Button::Key(glyphs.triggers().1.into())));
		}
	}

	#[test]
	fn multiple_long_aliases_keep_room_for_the_action() {
		let long = ["Wheel down", "Mouse 4", "Page Down", "Num Enter"].map(|s| Button::Key(s.into()));
		let mut out = Vec::new();
		let row = Rect::new(120.0, 293.0, 460.0, 34.0);
		binding(&mut out, &crate::ui::font::FontMeasure, row, "Action", &long, GlyphSet::Letters, true);
		let caps: Vec<_> = out.iter().filter_map(|p| if let Prim::RRect { rect, .. } = p { Some(*rect) } else { None }).collect();
		assert_eq!(caps.len(), 4);
		assert!(caps.windows(2).all(|pair| pair[0].x > pair[1].right()));
		let Some(Prim::Text(label)) = out.last() else { panic!("missing binding label") };
		assert!(label.max_w > 180.0 && label.x + label.max_w < caps[3].x);
	}
}
