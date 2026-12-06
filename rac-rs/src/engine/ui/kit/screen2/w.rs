//! [b100] Small helpers of the Modern 2.0 options screen: keycap sizes as the skin's widgets draw them (so the layout places what
//! the drawer paints), the dim fade of a greyed row, text runs moved with the window's edges.
use crate::ui::kit::layout::Line;
use crate::ui::kit::skin2::{self, col};
use crate::ui::kit::text::TextMeasure;
use crate::ui::prim::{Align, FontRole, Prim, Rgba};

/// Height of a keycap (tab keys, hint keys, leads).
pub const CAP_H: f32 = skin2::KEYCAP_H;

/// Width of the keycap `skin2::keycap_h` draws for `key` at `CAP_H`.
pub fn cap_w(m: &dyn TextMeasure, key: &str) -> f32 {
	skin2::cap_w(m, key, CAP_H)
}

/// `c` faded as a greyed row's colours are (`on` = the row is dim).
pub fn dim(c: Rgba, on: bool) -> Rgba {
	if on {
		col::fade(c, col::DIM_ALPHA)
	} else {
		c
	}
}

/// A text run of `line` moved right by `dx`.
#[allow(clippy::too_many_arguments)]
pub fn line(out: &mut Vec<Prim>, l: &Line, dx: f32, role: FontRole, px: f32, colour: Rgba, align: Align, max_w: f32, track: f32) {
	if l.text.is_empty() {
		return;
	}
	skin2::text(out, l.x + dx, l.y, role, px, colour, align, max_w, track, &l.text);
}
