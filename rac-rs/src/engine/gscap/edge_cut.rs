//! Rows where a GS primitive crosses the scissor edge of the overlay, for the widescreen presenter.
//!
//! The GS scissor only discards pixels: a HUD piece that reaches past the 4:3 picture's right (or left) edge is cut there.
//! The viewer fills a wider window's side margins with the picture's stretched edge columns (fades, black bars and flat
//! panels need that); on a row where a piece is cut, that stretch would repeat the cut column over the margin (the
//! Pokitaru breath tank sliding in drew as a huge block). The capture notes the rows of every primitive that crosses an
//! edge here; a later primitive that spans the whole width on those rows (a fill over them) clears them again.
//!
//! The same pass finds the HUD pieces that would be torn by the HUD position's top corner cells (viewer/handler/hud_place.rs): `guard`
//! (the top help prompts, the Gadgetron title letters, the hoverboard race's bars). Each published picture carries its own `Guard`.

pub mod guard;
pub use guard::Guard;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// Row space of the marks: the most rows a frame has (PAL front-end screens: 512; gameplay and the USA disc: 448, see `publish`).
pub const ROWS: usize = 512;
/// Row flag: a primitive crosses the right scissor edge.
pub const RIGHT: u8 = 1;
/// Row flag: a primitive crosses the left scissor edge.
pub const LEFT: u8 = 2;
/// Columns the cover bits keep (the overlay is 512 wide; scissors reach 2047, pixels past this count as covered).
const COLS: usize = 1024;
const WORDS: usize = COLS / 64;

struct Marks {
	cur: [u8; ROWS],
	any: bool,
	done: [u8; ROWS],
	/// Rows of the frame `done` belongs to (what `published` cuts it to).
	done_rows: usize,
	/// [b126 Q5g] Rows that visible primitives covered from edge to edge in this picture (one fill, or a fade drawn in strips / tiles):
	/// a piece that only touches the edge there keeps the stretch (the margin must stay faded / dimmed).
	fill: [bool; ROWS],
	/// [b126 Q5g] Per row, the pixels that visible primitives covered at the row's centre this picture (bit x of the row = pixel x, while
	/// some edge-touching primitive started a cover, `RUNS`): the row is covered edge to edge once every pixel of the scissor is, in any
	/// order (strips left to right, right to left, triangle pairs).
	cov: [[u64; WORDS]; ROWS],
}

static MARKS: Mutex<Marks> = Mutex::new(Marks {
	cur: [0; ROWS],
	any: false,
	done: [0; ROWS],
	done_rows: 0,
	fill: [false; ROWS],
	cov: [[0; WORDS]; ROWS],
});

/// `Marks::any` outside the lock: a full-width primitive (most fills and fades) only has rows to clear when something is marked, so it
/// does not take the lock at all while nothing is (the common case). Set and cleared under the lock, with `any`.
static ANY: AtomicBool = AtomicBool::new(false);

/// [b126 Q5g] A visible primitive touching an edge started a cover this picture (`Marks::cov`): a visible primitive away from the edges
/// can then complete it (the next strip of a fade), so it takes the lock. Set under the lock, cleared by `publish`.
static RUNS: AtomicBool = AtomicBool::new(false);

/// [b127 RE] Rows (bit r of word r / 64) where a visible primitive touching an edge started a cover this picture; set under the lock,
/// read without it, cleared by `publish` with `RUNS`.
static STARTED: [std::sync::atomic::AtomicU64; ROWS / 64] = [const { std::sync::atomic::AtomicU64::new(0) }; ROWS / 64];

/// Whether any row `r0 ..= r1` has a started cover.
fn started(r0: i32, r1: i32) -> bool {
	r0 <= r1 && row_words(r0 as usize, r1 as usize).any(|(w, mask)| STARTED[w].load(Ordering::Acquire) & mask != 0)
}

fn mark_started(r0: i32, r1: i32) {
	if r0 <= r1 {
		for (w, mask) in row_words(r0 as usize, r1 as usize) {
			STARTED[w].fetch_or(mask, Ordering::Release);
		}
	}
}

/// The words and masks of the rows `r0 ..= r1` (both inside `ROWS`).
fn row_words(r0: usize, r1: usize) -> impl Iterator<Item = (usize, u64)> {
	masks(r0, r1 + 1)
}

/// What a primitive with the screen-space vertices `v` (x, y in pixels) does to the rows of a scissor `sc`
/// (x0, x1, y0, y1, inclusive): `Some((y0, y1, flags))` when it crosses an edge, and `None` otherwise.
pub fn crossing(sc: [i32; 4], v: &[(f32, f32)]) -> Option<(i32, i32, u8)> {
	let (mut lx, mut hx, mut ly, mut hy) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
	for p in v {
		lx = lx.min(p.0);
		hx = hx.max(p.0);
		ly = ly.min(p.1);
		hy = hy.max(p.1);
	}
	let (sx0, sx1) = (sc[0] as f32, sc[1] as f32 + 1.0);
	// Cut: more than a pixel past an edge (a sprite at -0.5 still covers pixel 0 whole) AND some of it visible (a
	// prim wholly outside the scissor draws nothing; the retail HUD parks such sprites off screen).
	let right = hx > sx1 + 1.0 && lx < sx1 && hx > sx0 && lx > sx0;
	let left = lx < sx0 - 1.0 && hx > sx0 && hx < sx1;
	let (y0, y1) = ((ly.ceil() as i32).max(sc[2]).max(0), (hy.floor() as i32).min(sc[3]).min(ROWS as i32 - 1));
	if y1 < y0 || !(right || left) {
		return None;
	}
	Some((y0, y1, if right { RIGHT } else { 0 } | if left { LEFT } else { 0 }))
}

/// Whether a primitive can draw anything: not when it is textured by TFX 0 (modulate) or untextured, blends (ABE) and every vertex alpha is 0
/// (the blend then keeps the destination). The prompt bar is drawn every field with alpha 0 while no prompt shows, so only visible
/// primitives count for the guard. `tme` / `abe`: the PRIM register's TME and ABE bits. Not exact: ALPHA.C = FIX / Ad with TFX 0 or
/// untextured can draw at alpha 0 and is skipped here; not seen in the HUD (the prompt bar is modulated, alpha from the vertices).
pub fn visible(tme: bool, abe: bool, tex0: u64, mut alphas: impl Iterator<Item = u8>) -> bool {
	let tfx = (tex0 >> 35) & 3;
	(tme && tfx != 0) || !abe || alphas.any(|a| a != 0)
}

/// Notes a visible primitive drawn into the overlay (the tests; the capture calls `note_vis`).
pub fn note(sc: [i32; 4], v: &[(f32, f32)]) {
	note_vis(sc, v, true);
}

/// Notes a primitive drawn into the overlay; `vis` = it can draw anything (`visible`).
///
/// - A primitive that crosses an edge (`crossing`) marks its rows, visible or not (as before build 126).
/// - [b126 Q5g, rac-rs#132] A visible primitive that only TOUCHES an edge column (a fighter-mission marker ring flush at column 0, retail's
///   clamped off-screen marker sprite) marks the rows it reaches, `floor(ly) ..`: its edge pixels are not a fade, and with the sharp HUD
///   even a part row shows as a coloured streak over the margin. Not on rows that visible primitives covered from edge to edge earlier in
///   the picture (`Marks::fill`): the margin there must keep the fade / dimming.
/// - A visible primitive that covers a row from edge to edge by itself, or completes such a cover (the last strip of a fade drawn in
///   strips), clears the row's marks. An invisible one (the alpha-0 prompt bar) clears nothing.
pub fn note_vis(sc: [i32; 4], v: &[(f32, f32)], vis: bool) {
	if v.is_empty() || !v.iter().all(|p| p.0.is_finite() && p.1.is_finite()) {
		return;
	}
	let b = Bbox::of(v);
	let (sx0, sx1) = (sc[0] as f32, sc[1] as f32 + 1.0);
	let cross = crossing(sc, v);
	let edge = (b.lx < sx0 + 1.0 && b.hx > sx0) || (b.hx > sx1 - 1.0 && b.lx < sx1);
	let r0 = (b.ly.floor() as i32).max(sc[2]).max(0);
	let r1 = (b.hy.ceil() as i32 - 1).min(sc[3]).min(ROWS as i32 - 1);
	// [b127 RE] A primitive away from the edges only takes the lock on rows where a visible edge-touching primitive started a cover
	// (the next strip of a fade): the HUD's glyph sprites after an edge-flush panel / fade used to take it on every row of every one
	// (measured 185 ns instead of 8.5 ns per glyph sprite, 3000 glyphs = 0.55 ms per field on the capture thread).
	if cross.is_none() && !(vis && (edge || started(r0, r1))) {
		return;
	}
	let mut m = MARKS.lock().unwrap_or_else(|e| e.into_inner());
	if vis {
		for y in r0..=r1 {
			row(&mut m, v, y as usize, sx0, sx1);
		}
		if edge || cross.is_some() {
			mark_started(r0, r1);
		}
	}
	if let Some((y0, y1, f)) = cross {
		m.any = true;
		ANY.store(true, Ordering::Release);
		for y in y0..=y1 {
			m.cur[y as usize] |= f;
		}
	}
}

/// One row `y` of a visible primitive `v` (`note_vis`): the cover, the clear and the touch marks.
fn row(m: &mut Marks, v: &[(f32, f32)], y: usize, sx0: f32, sx1: f32) {
	let was = m.fill[y];
	let mut own = false;
	if let Some((a, b)) = span_at(v, y as f32 + 0.5) {
		own = a <= sx0 && b >= sx1;
		cover(&mut m.cov[y], a, b);
		RUNS.store(true, Ordering::Release);
	}
	let full = !was && covered(&m.cov[y], sx0, sx1);
	if own || full {
		m.fill[y] = true;
		m.cur[y] = 0;
		return;
	}
	if was {
		return;
	}
	let Some((lx, hx)) = reach(v, y as f32) else { return };
	let f = if lx < sx0 + 1.0 && hx > sx0 { LEFT } else { 0 } | if hx > sx1 - 1.0 && lx < sx1 { RIGHT } else { 0 };
	if f != 0 {
		m.cur[y] |= f;
		m.any = true;
		ANY.store(true, Ordering::Release);
	}
}

/// Sets the bits of the pixels whose centre lies in `a .. b` (GS-like: a pixel is drawn when its centre is inside).
fn cover(bits: &mut [u64; WORDS], a: f32, b: f32) {
	let x0 = (a - 0.5).ceil().clamp(0.0, COLS as f32) as usize;
	let x1 = (b - 0.5).ceil().clamp(0.0, COLS as f32) as usize;
	for (w, mask) in masks(x0, x1) {
		bits[w] |= mask;
	}
}

/// Whether every pixel of the scissor columns `sx0 .. sx1` is covered (pixels past `COLS` count as covered).
fn covered(bits: &[u64; WORDS], sx0: f32, sx1: f32) -> bool {
	let (x0, x1) = (sx0.clamp(0.0, COLS as f32) as usize, sx1.clamp(0.0, COLS as f32) as usize);
	x1 > x0 && masks(x0, x1).all(|(w, mask)| bits[w] & mask == mask)
}

/// The words and bit masks of the pixels `x0 .. x1` (none when empty).
fn masks(x0: usize, x1: usize) -> impl Iterator<Item = (usize, u64)> {
	let n = if x1 > x0 { (x1 - 1) / 64 + 1 - x0 / 64 } else { 0 };
	(x0 / 64..x0 / 64 + n).map(move |w| {
		let lo = if w == x0 / 64 { x0 % 64 } else { 0 };
		let hi = if w == (x1 - 1) / 64 { (x1 - 1) % 64 } else { 63 };
		(w, (u64::MAX >> (63 - hi)) & (u64::MAX << lo))
	})
}

/// The bounding box of a primitive's points.
struct Bbox {
	lx: f32,
	hx: f32,
	ly: f32,
	hy: f32,
}

impl Bbox {
	fn of(v: &[(f32, f32)]) -> Bbox {
		v.iter().fold(Bbox { lx: f32::MAX, hx: f32::MIN, ly: f32::MAX, hy: f32::MIN }, |b, p| Bbox {
			lx: b.lx.min(p.0),
			hx: b.hx.max(p.0),
			ly: b.ly.min(p.1),
			hy: b.hy.max(p.1),
		})
	}
}

/// The x span a primitive covers on the line `t`: a sprite (2 points) is its rectangle (`ly <= t < hy`), a triangle (3 points) is cut by
/// the line; anything else is its bounding box. None when the line misses it.
fn span_at(v: &[(f32, f32)], t: f32) -> Option<(f32, f32)> {
	if v.len() != 3 {
		let b = Bbox::of(v);
		return (b.ly <= t && t < b.hy).then_some((b.lx, b.hx));
	}
	let (mut lo, mut hi) = (f32::MAX, f32::MIN);
	for i in 0..3 {
		// The lower vertex first: an edge two triangles share gives both the same x (no pixel gap between the halves of a quad).
		let (a, c) = if v[i].1 <= v[(i + 1) % 3].1 { (v[i], v[(i + 1) % 3]) } else { (v[(i + 1) % 3], v[i]) };
		if t < a.1.min(c.1) || t > a.1.max(c.1) {
			continue;
		}
		let xs = if a.1 == c.1 { [a.0, c.0] } else { [a.0 + (t - a.1) * (c.0 - a.0) / (c.1 - a.1); 2] };
		for x in xs {
			lo = lo.min(x);
			hi = hi.max(x);
		}
	}
	(lo <= hi).then_some((lo, hi))
}

/// The x span a primitive reaches anywhere in the row band `y .. y + 1` (any part of a pixel row: the sharp HUD draws part rows), None
/// when it misses the band.
fn reach(v: &[(f32, f32)], y: f32) -> Option<(f32, f32)> {
	let b = Bbox::of(v);
	if !(b.ly < y + 1.0 && b.hy > y) {
		return None;
	}
	if v.len() != 3 {
		return Some((b.lx, b.hx));
	}
	// A triangle is convex: its widest reach in the band is at the band's ends (cut to the triangle) or at a vertex inside the band.
	let (t0, t1) = (y.max(b.ly), (y + 1.0).min(b.hy));
	let ends = [t0, t1].into_iter().filter_map(|t| span_at(v, t));
	let verts = v.iter().filter(|p| p.1 >= t0 && p.1 <= t1).map(|p| (p.0, p.0));
	ends.chain(verts).fold(None, |a: Option<(f32, f32)>, s| Some(a.map_or(s, |a| (a.0.min(s.0), a.1.max(s.1)))))
}

/// The overlay was published with `rows` rows: its marks become what the presenter reads, cut to that row count so the presenter maps row
/// r to r / rows of the picture, the next picture starts clean. Returns the picture's guard (to travel with it, `gscap::Overlay::guard`).
pub fn publish(rows: usize) -> Guard {
	let g = guard::finish(rows);
	let mut m = MARKS.lock().unwrap_or_else(|e| e.into_inner());
	if m.any || m.done.iter().any(|b| *b != 0) {
		m.done = m.cur;
		m.done_rows = rows.clamp(1, ROWS);
		m.cur = [0; ROWS];
		m.any = false;
		ANY.store(false, Ordering::Release);
	}
	if RUNS.load(Ordering::Acquire) {
		m.fill = [false; ROWS];
		m.cov = [[0; WORDS]; ROWS];
		RUNS.store(false, Ordering::Release);
	}
	for w in &STARTED {
		w.store(0, Ordering::Release);
	}
	g
}

/// The rows of the last published picture (flags `RIGHT` / `LEFT`; one entry per row of that picture), `None` when no row is marked.
pub fn published() -> Option<Vec<u8>> {
	let m = MARKS.lock().unwrap_or_else(|e| e.into_inner());
	m.done[..m.done_rows].iter().any(|b| *b != 0).then(|| m.done[..m.done_rows].to_vec())
}

/// The tests (also draw/guard_tests.rs) share the process-wide marks and pieces: they take this lock.
#[cfg(test)]
pub(crate) static TEST_SERIAL: Mutex<()> = Mutex::new(());

#[cfg(test)]
mod tests {
	use super::*;

	const SC: [i32; 4] = [0, 511, 0, 447];
	use super::TEST_SERIAL as SERIAL;

	#[test]
	fn tank_strip_crossing_the_right_edge_marks_its_rows() {
		// The breath tank's strip, partly slid in: x 478..520, y 111..303.
		let tri = [(478.5, 111.5), (520.5, 111.5), (478.5, 303.5)];
		assert_eq!(crossing(SC, &tri), Some((112, 303, RIGHT)));
	}

	#[test]
	fn pieces_inside_flush_or_full_width_do_not_mark() {
		assert_eq!(crossing(SC, &[(450.0, 112.0), (492.0, 304.0)]), None);
		// Ends exactly at the edge (x = 512 covers pixel 511).
		assert_eq!(crossing(SC, &[(480.0, 0.0), (512.0, 100.0)]), None);
		// A fade over the whole width and beyond.
		assert_eq!(crossing(SC, &[(-1.0, 0.0), (513.0, 447.0)]), None);
		// Wholly outside the scissor (retail parks sprites off screen): draws nothing, marks nothing.
		assert_eq!(crossing(SC, &[(520.0, 0.0), (544.0, 100.0)]), None);
		assert_eq!(crossing(SC, &[(-99.0, 275.0), (-42.0, 341.0)]), None);
		// A sprite from -0.5 covers pixel 0 whole: not cut.
		assert_eq!(crossing(SC, &[(-0.5, -0.5), (31.5, 447.5)]), None);
	}

	#[test]
	fn left_edge_and_a_later_fill() {
		let _one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
		assert_eq!(crossing(SC, &[(-20.0, 10.0), (30.0, 20.0)]), Some((10, 20, LEFT)));
		note(SC, &[(478.5, 111.5), (520.5, 303.5)]);
		note(SC, &[(-1.0, 100.0), (513.0, 150.0)]);
		publish(448);
		let rows = published().unwrap();
		assert_eq!(rows.len(), 448);
		assert_eq!(rows[111], 0);
		assert_eq!(rows[120], 0, "the fill over rows 100..150 cleared them");
		assert_eq!(rows[200], RIGHT);
		assert_eq!(rows[303], RIGHT);
	}

	/// The prompt bar is drawn every field with vertex alpha 0 while no prompt shows (modulated: draws nothing): not a guard. Alpha 0 with
	/// the blend off draws, an untextured primitive ignores a stale TEX0's TFX.
	#[test]
	fn an_invisible_prompt_bar_is_not_a_guard() {
		let modulate = 0x8006f845_553077c6u64;
		assert!(!visible(true, true, modulate, [0u8, 0].into_iter()));
		assert!(visible(true, true, modulate, [16u8, 16].into_iter()), "a fading-in prompt counts");
		assert!(visible(true, true, modulate | (1 << 35), [0u8, 0].into_iter()), "decal textures take their alpha from the texture");
		assert!(!visible(false, true, modulate | (1 << 35), [0u8, 0].into_iter()), "TME off: the stale TEX0 does not count");
		assert!(visible(true, false, modulate, [0u8, 0].into_iter()), "no blend: alpha 0 draws");
		assert!(visible(false, false, modulate, std::iter::empty()));
	}

	/// A full-width fill with nothing marked changes nothing (and `ANY` mirrors `any`); with rows marked it clears the ones it covers.
	#[test]
	fn a_fill_with_nothing_marked_takes_no_rows_and_any_follows_the_marks() {
		let _one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
		publish(448);
		assert!(!ANY.load(Ordering::Acquire));
		note(SC, &[(-1.0, 10.0), (513.0, 50.0)]);
		assert!(!ANY.load(Ordering::Acquire), "a fill alone marks nothing");
		publish(448);
		assert_eq!(published(), None);
		note(SC, &[(478.5, 111.5), (520.5, 303.5)]);
		assert!(ANY.load(Ordering::Acquire));
		note(SC, &[(-1.0, 200.0), (513.0, 250.0)]);
		publish(448);
		assert!(!ANY.load(Ordering::Acquire), "publish clears it");
		let rows = published().unwrap();
		assert_eq!((rows[150], rows[220], rows[280]), (RIGHT, 0, RIGHT));
		publish(448);
		assert_eq!(published(), None, "the next picture starts clean");
	}

	/// [b126 Q5g, rac-rs#132] The fighter-mission marker ring touches column 0 only (no `crossing`): its rows are marked, so its edge pixels
	/// are not stretched over the left margin. Measured on R&C1 PAL build 125 (fg2 17_0201 frame 72): window rows 313..319 at 2560x1080.
	#[test]
	fn a_marker_touching_the_left_edge_marks_its_rows() {
		let _one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
		publish(448);
		let ring = [(0.3, 131.2), (20.0, 118.0), (15.0, 148.0)];
		assert_eq!(crossing(SC, &ring), None, "the old rule saw nothing");
		note(SC, &ring);
		// Retail's clamped off-screen marker: a sprite flush at column 0.
		note(SC, &[(0.0, 300.0), (16.0, 307.0)]);
		// A piece flush at the right edge (x 512 covers pixel 511).
		note(SC, &[(496.0, 40.0), (512.0, 47.5)]);
		publish(448);
		let rows = published().unwrap();
		assert_eq!(rows[131], LEFT);
		assert_eq!((rows[120], rows[140]), (0, 0), "rows where the ring is away from column 0 keep the stretch");
		assert!(rows[300..307].iter().all(|r| *r == LEFT) && rows[299] == 0 && rows[307] == 0, "{:?}", &rows[298..309]);
		assert!(rows[40..48].iter().all(|r| *r == RIGHT) && rows[39] == 0 && rows[48] == 0, "the part row 47 counts: {:?}", &rows[38..50]);
		// Wholly off screen or a pixel inside: nothing.
		note(SC, &[(-40.0, 10.0), (0.0, 20.0)]);
		note(SC, &[(1.0, 30.0), (20.0, 40.0)]);
		publish(448);
		assert_eq!(published(), None);
	}

	/// A fade / dimming drawn before the piece covers its rows from edge to edge: the margin keeps the stretch there (it must stay faded).
	#[test]
	fn a_flush_sprite_after_a_fill_keeps_the_stretch() {
		let _one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
		publish(448);
		note(SC, &[(-1.0, 0.0), (513.0, 200.0)]);
		note(SC, &[(0.0, 100.0), (16.0, 107.0)]);
		note(SC, &[(0.0, 300.0), (16.0, 307.0)]);
		publish(448);
		let rows = published().unwrap();
		assert_eq!(rows[103], 0, "under the fill");
		assert_eq!(rows[303], LEFT, "below it");
		// A piece that CROSSES the edge over a fade still marks (as before build 126).
		note(SC, &[(-1.0, 0.0), (513.0, 448.0)]);
		note(SC, &[(478.5, 111.5), (520.5, 303.5)]);
		publish(448);
		assert_eq!(published().unwrap()[200], RIGHT);
	}

	/// The prompt bar drawn with alpha 0 (draws nothing) neither clears marks nor marks rows.
	#[test]
	fn an_invisible_full_width_bar_clears_nothing() {
		let _one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
		publish(448);
		note(SC, &[(478.5, 111.5), (520.5, 303.5)]);
		note(SC, &[(0.0, 300.0), (16.0, 307.0)]);
		note_vis(SC, &[(-1.0, 100.0), (513.0, 310.0)], false);
		note_vis(SC, &[(0.0, 10.0), (16.0, 20.0)], false);
		publish(448);
		let rows = published().unwrap();
		assert_eq!((rows[200], rows[304], rows[15]), (RIGHT, LEFT, 0)); // [b126] row 303 = the first piece's partial last row: both sides
		// A visible one clears both kinds; a second fill clears what was marked after the first.
		note(SC, &[(-1.0, 0.0), (513.0, 448.0)]);
		note(SC, &[(478.5, 111.5), (520.5, 303.5)]);
		note(SC, &[(-1.0, 0.0), (513.0, 448.0)]);
		publish(448);
		assert_eq!(published(), None);
	}

	/// A fade drawn as 16 strips (sprites, or triangle pairs) covers the rows edge to edge: its first and last strips touch the edges but
	/// mark nothing, and it clears a marker drawn before it.
	#[test]
	fn a_fade_in_strips_is_a_fill() {
		let _one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
		publish(448);
		note(SC, &[(0.0, 50.0), (16.0, 57.0)]);
		for i in 0..16 {
			let x = i as f32 * 32.0;
			note(SC, &[(x, -1.0), (x + 32.0, 448.0)]);
		}
		note(SC, &[(0.0, 300.0), (16.0, 307.0)]);
		publish(448);
		assert_eq!(published(), None, "the marker before the fade is cleared, the one after it keeps the stretch");
		// Right to left, as triangle pairs, over the top half only.
		for i in (0..16).rev() {
			let (x0, x1) = (i as f32 * 32.0, i as f32 * 32.0 + 32.0);
			note(SC, &[(x0, 0.0), (x1, 0.0), (x0, 224.0)]);
			note(SC, &[(x1, 0.0), (x1, 224.0), (x0, 224.0)]);
		}
		note(SC, &[(0.0, 100.0), (16.0, 107.0)]);
		note(SC, &[(0.0, 300.0), (16.0, 307.0)]);
		publish(448);
		let rows = published().unwrap();
		assert_eq!((rows[103], rows[303]), (0, LEFT));
		// Strips with a gap are no fill: the edge strips mark their rows.
		note(SC, &[(0.0, 0.0), (32.0, 448.0)]);
		note(SC, &[(64.0, 0.0), (512.0, 448.0)]);
		publish(448);
		let rows = published().unwrap();
		assert_eq!((rows[0], rows[447]), (LEFT | RIGHT, LEFT | RIGHT));
	}

	/// [b127 RE] A primitive away from the edges only takes the lock on rows where an edge-touching visible primitive started a cover.
	#[test]
	fn glyphs_on_rows_without_a_started_cover_skip_the_lock() {
		let _one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
		publish(448);
		assert!(!started(0, 447));
		note(SC, &[(0.0, 50.0), (32.0, 58.0)]);
		assert!(started(50, 57) && started(0, 447) && !started(58, 447) && !started(0, 49));
		// A strip fade starting at the edge still completes over its rows; a glyph beside it on other rows does not take the lock.
		note(SC, &[(100.0, 300.0), (108.0, 316.0)]);
		assert!(!started(300, 315));
		for i in 1..16 {
			note(SC, &[(i as f32 * 32.0, 50.0), (i as f32 * 32.0 + 32.0, 58.0)]);
		}
		publish(448);
		assert_eq!(published(), None, "the fade over rows 50..58 is a fill");
		assert!(!started(0, 447), "publish clears the started rows");
	}

	/// A 512-row frame (PAL front end) keeps its marks in 512 rows, a 448-row frame in 448: the presenter divides by the length.
	#[test]
	fn the_published_marks_have_the_frames_row_count() {
		let _one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
		let sc = [0, 511, 0, 511];
		note(sc, &[(478.5, 480.5), (520.5, 500.5)]);
		publish(512);
		let rows = published().unwrap();
		assert_eq!(rows.len(), 512);
		assert_eq!((rows[481], rows[500], rows[400]), (RIGHT, RIGHT, 0), "rows past 448 can be marked");
		note(SC, &[(478.5, 111.5), (520.5, 303.5)]);
		publish(448);
		assert_eq!(published().unwrap().len(), 448);
		publish(448);
		assert_eq!(published(), None);
	}

	/// A picture's guard is the one computed from that picture's pieces, returned by its own `publish`: a piece that shows for one picture is
	/// in that picture's guard only, and the rows are normalised by the picture's row count.
	#[test]
	fn the_guard_goes_with_the_picture_it_was_measured_on() {
		let _one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
		publish(448);
		let bar = |y: f32| [[(107.0, y), (139.0, y + 32.0)], [(139.0, y), (373.0, y + 32.0)], [(373.0, y), (405.0, y + 32.0)]];
		for v in bar(41.5) {
			guard::note(SC, &v);
		}
		let first = publish(448);
		assert!((first.centre.unwrap() * 448.0 - 43.4).abs() < 1e-3, "{first:?}");
		// The next picture has the race bar instead: no leftover of the prompt (a one-picture piece), and the first guard is unchanged.
		guard::note(SC, &[(19.5, 14.5), (275.5, 78.5)]);
		let second = publish(448);
		assert_eq!(second.centre, None);
		assert!(second.left.is_some());
		assert!((first.centre.unwrap() * 448.0 - 43.4).abs() < 1e-3);
		assert_eq!(publish(448), Guard::default(), "the next picture starts clean");
		// Rows are divided by the published row count, not by the scissor.
		for v in bar(41.5) {
			guard::note([0, 511, 0, 511], &v);
		}
		assert!((publish(512).centre.unwrap() * 512.0 - 43.4).abs() < 1e-3);
		assert_eq!(guard::GUARD_COL, 0.34);
	}
}
