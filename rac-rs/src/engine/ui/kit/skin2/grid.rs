//! [b100 E2a2] The Modern 2.0 weapon grid geometry in the 1280x720 design space (the build 100 mockup, mockup px x 2/3): the
//! honeycomb (pointy-top hex plates, odd rows shifted half a step right) or the card grid (chamfered cards in columns, launcher key
//! `menugrid=cards`), the side panel beside it and the hint row under it. Plain numbers and rectangles: a page asks `cells` (or
//! `cells_with` for its own groups and pitch) for the plate / card rects, draws them with `widgets::plate` / `widgets::boxed` and
//! hit-tests a point with `hit`. Nothing here knows a game.
use crate::ui::prim::Rect;

use super::RING_SCALE;

/// The side panel right of the grid (mockup (1140, 280, 650, 680)).
pub const SIDE_PANEL: Rect = Rect::new(760.0, 187.0, 433.0, 453.0);
/// Height of the art box at the top of the side panel.
pub const ART_BOX_H: f32 = 143.0;
/// The area the grid may fill (left of the side panel, under the header).
pub const GRID_AREA: Rect = Rect::new(107.0, 195.0, 611.0, 445.0);
/// The grid's section line ("WEAPONS ... 12 / 24").
pub const SECTION_Y: f32 = 219.0;
/// The centre line of the hint row under the grid.
pub const HINT_Y: f32 = 656.0;
/// The hint row under the 540-high side panels of the vendor / Galactic Map / Ship Shack pages (they end at 656, the frame's bottom
/// bar starts near 692): between the two.
pub const HINT_Y_LOW: f32 = 674.0;

/// A hex plate's box (square; the plate art is a pointy-top hex inscribed in it).
pub const HEX_SIZE: f32 = 91.0;
/// Column step of the honeycomb (mockup 124).
pub const HEX_STEP_X: f32 = 248.0 / 3.0;
/// Row step of the honeycomb (mockup 108).
pub const HEX_STEP_Y: f32 = 72.0;
/// The shift of an odd row (half a column step; mockup 62).
pub const HEX_ODD: f32 = 124.0 / 3.0;
/// Top-left of plate 0 (mockup (200, 390)).
pub const HEX_ORIGIN: (f32, f32) = (400.0 / 3.0, 260.0);
/// The most plates the area holds with the default pitch.
pub const HEX_COLS: usize = 6;
pub const HEX_ROWS: usize = 5;

/// The card grid: columns, card height, the gap both ways, top-left of card 0.
pub const CARD_COLS: usize = 4;
pub const CARD_H: f32 = 68.0;
pub const CARD_GAP: f32 = 8.0;
pub const CARD_ORIGIN: (f32, f32) = (107.0, 195.0);

/// How cells are laid out: each cell `w` x `h`, columns `step_x` apart, rows `step_y` apart, odd rows shifted right by `odd`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pitch {
	pub w: f32,
	pub h: f32,
	pub step_x: f32,
	pub step_y: f32,
	pub odd: f32,
}

/// The honeycomb's pitch at the mockup size.
pub const HEX_PITCH: Pitch = Pitch { w: HEX_SIZE, h: HEX_SIZE, step_x: HEX_STEP_X, step_y: HEX_STEP_Y, odd: HEX_ODD };

impl Pitch {
	/// The pitch scaled by `k` (a smaller group, e.g. the gadgets or items beside a label).
	pub fn scaled(self, k: f32) -> Pitch {
		Pitch { w: self.w * k, h: self.h * k, step_x: self.step_x * k, step_y: self.step_y * k, odd: self.odd * k }
	}
}

/// The card pitch for `cols` columns: the cards share `GRID_AREA`'s width with `CARD_GAP` between them, `CARD_H` tall.
pub fn card_pitch(cols: usize) -> Pitch {
	let cols = cols.max(1) as f32;
	let w = (GRID_AREA.w - (cols - 1.0) * CARD_GAP) / cols;
	Pitch { w, h: CARD_H, step_x: w + CARD_GAP, step_y: CARD_H + CARD_GAP, odd: 0.0 }
}

/// The pitch a grid gets: the honeycomb's or the cards' for `cols` columns.
pub fn pitch(cols: usize, cards: bool) -> Pitch {
	if cards {
		card_pitch(cols)
	} else {
		HEX_PITCH
	}
}

/// The first `n` cells (at most `cols * rows`), row-major, of a grid whose cell 0 has its top-left at `origin`: hex plates
/// (`cards` false, `HEX_PITCH`) or cards (`card_pitch(cols)`). The page passes the origin (`HEX_ORIGIN` / `CARD_ORIGIN` for the main
/// grid, its own for a group).
pub fn cells(cols: usize, rows: usize, origin: (f32, f32), cards: bool, n: usize) -> Vec<Rect> {
	cells_with(cols, rows, origin, pitch(cols, cards), n)
}

/// `cells` with any pitch.
pub fn cells_with(cols: usize, rows: usize, origin: (f32, f32), p: Pitch, n: usize) -> Vec<Rect> {
	let n = n.min(cols * rows);
	(0..n)
		.map(|i| {
			let (r, c) = (i / cols.max(1), i % cols.max(1));
			let shift = if r % 2 == 1 { p.odd } else { 0.0 };
			Rect::new(origin.0 + c as f32 * p.step_x + shift, origin.1 + r as f32 * p.step_y, p.w, p.h)
		})
		.collect()
}

/// The size of a `cols` x `rows` grid with pitch `p` (an odd row's shift counts when there are two rows or more).
pub fn span(cols: usize, rows: usize, p: Pitch) -> (f32, f32) {
	if cols == 0 || rows == 0 {
		return (0.0, 0.0);
	}
	let shift = if rows > 1 { p.odd } else { 0.0 };
	((cols - 1) as f32 * p.step_x + shift + p.w, (rows - 1) as f32 * p.step_y + p.h)
}

/// The origin that centres a `cols` x `rows` grid of pitch `p` in `area`.
pub fn centred(cols: usize, rows: usize, p: Pitch, area: Rect) -> (f32, f32) {
	let (w, h) = span(cols, rows, p);
	(area.cx() - w * 0.5, area.cy() - h * 0.5)
}

/// Whether (`x`, `y`) lies on the pointy-top hex inscribed in `r` (radius `r.h / 2`: points at the top and bottom, flat sides at
/// `cx -+ R * sqrt3 / 2`).
pub fn in_hex(r: Rect, x: f32, y: f32) -> bool {
	let rad = r.h * 0.5;
	let (dx, dy) = ((x - r.cx()).abs(), (y - r.cy()).abs());
	let s3 = 3f32.sqrt();
	dx <= rad * s3 * 0.5 && dy <= rad - dx / s3
}

/// The cell under (`x`, `y`): the card's rect, or the hex plate's shape (the corners of a plate's box between two plates miss).
pub fn hit(cells: &[Rect], cards: bool, x: f32, y: f32) -> Option<usize> {
	cells.iter().position(|r| if cards { r.contains(x, y) } else { in_hex(*r, x, y) })
}

/// The cursor ring's rect round a hex plate cell (`widgets::cursor_ring`'s square: the plate's size x `RING_SCALE`, same centre).
pub fn ring_rect(cell: Rect) -> Rect {
	let s = cell.w.max(cell.h) * RING_SCALE;
	Rect::new(cell.cx() - s * 0.5, cell.cy() - s * 0.5, s, s)
}
