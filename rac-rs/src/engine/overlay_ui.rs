//! [JA3a] Japanese disc: the PC words of the overlay pass (the achievement pop-up, the F6 list, the split view's labels) in the
//! modern UI's font instead of the 5x7 ASCII font (`overlay::text`, upper-case Latin only: no glyph for kana).
//!
//! How: the producers keep building their panels, badges and rectangles as overlay quads (HUD pass, unchanged); only their text goes
//! through a `Texts` sink. Off (`active()` false) the sink makes exactly the old `overlay::text` / `overlay::text_width` calls with the
//! same arguments, so PAL / USA draw byte-identical quads (tests `overlay_ui_tests.rs`, achievements `toast_ja_tests.rs`). On, it keeps
//! the lines (window pixels, English) and `commit` stores them in this frame's slot; the modern UI pass (`ui::gpu` `take_prims`) asks
//! `take` for them and draws them as `Prim::Text` after the page's own scene, over the HUD pass, so the words run through the
//! `ui::ja` choke point (`instances::build_with`) and the Japanese fallback face like every modern menu.
//!
//! `active()` = `ui::ja::on()` AND the UI pass has asked `take` at least once (`LINKED`): a UI pass that never asks (refused shader,
//! or a tree without the consumer line) keeps the English overlay font instead of losing the text.
//! A slot is replaced by its producer every frame (empty = nothing to draw) and dropped `STALE` after its last `set`, so a producer
//! that stops being called (a mode without the HUD) leaves nothing behind. Display only: nothing touches the game's RAM.
use crate::overlay::{self, Quad};
use crate::ui::font::FontMeasure;
use crate::ui::kit::{Scale, TextMeasure};
use crate::ui::prim::{Align, FontRole, Prim, Rgba, TextRun};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The face: SemiBold reads like the bold overlay font.
pub const ROLE: FontRole = FontRole::SemiBold;
/// UI-font em per overlay cell height (`size`): the overlay's capitals are 7/8 of the cell, Barlow's 0.7 em (1.25 would match
/// them); kana fill most of the em, so a little less keeps a Japanese line inside the panel rows sized for the overlay font.
pub const EM_PER_CELL: f32 = 1.1;
/// A slot not set again for this long is dropped.
pub const STALE: Duration = Duration::from_millis(250);

/// The producers (one slot each).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
	/// achievements/screen.rs + toast.rs (pop-up, hint, F6 list).
	Ach = 0,
	/// splitview.rs labels.
	Split = 1,
	/// achievements/screen.rs hint badge: its dark plate and its text, together, so the plate stays under the text on top of a page.
	Hint = 2,
}
const SLOTS: usize = 3;

/// One line in window pixels as the overlay font has it: top-left (`x`, `y`), cell height `size`; `max_w` > 0 = the width the
/// renderer shrinks the line into (0 = unlimited).
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
	pub text: String,
	pub x: f32,
	pub y: f32,
	pub size: f32,
	pub colour: [f32; 4],
	pub max_w: f32,
}

/// A filled box in window pixels (x, y, w, h) drawn by the UI pass under the slot's lines (a plate behind text that has to stay
/// above a page's own pictures: the HUD pass is drawn BEFORE the UI pass, so a plate there sits under the page's chrome).
#[derive(Clone, Debug, PartialEq)]
pub struct Plate {
	pub rect: [f32; 4],
	pub colour: [f32; 4],
}

struct Set {
	at: Instant,
	/// The window size the producer laid out for.
	win: [f32; 2],
	lines: Vec<Line>,
	plates: Vec<Plate>,
}

static LINKED: AtomicBool = AtomicBool::new(false);
/// A page scene is queued for this display frame's UI pass (`note_scene`: set by `UiGpu::set_scene`, cleared when `take_prims`
/// drains the queue or `release` drops it), so the page flag and `PAUSE_PAGE` describe the same frame.
static SCENE: AtomicBool = AtomicBool::new(false);
static STORE: Mutex<[Option<Set>; SLOTS]> = Mutex::new([None, None, None]);
/// The game says a PAUSE page (Options, ...) is the picture: the only page the hint badge goes over (`badge_over_page`).
static PAUSE_PAGE: AtomicBool = AtomicBool::new(false);
/// Tests: the one lock behind `test_lock` (never taken by hand: the guard also marks the thread and starts from a clean state).
#[cfg(test)]
static TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
thread_local! {
	/// This test thread holds `test_lock` (every writer of the process-wide slots and flags asserts it: `assert_locked`).
	static LOCKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// [b25 P m2] Held by every test that writes a slot, calls `take` / `note_scene` / `note_pause_page`, or drives the UI pass
/// (`UiGpu::set_scene` / `draw` / `release`). Taking it empties the 3 slots, puts the page flags down and links the UI pass (`LINKED`), so no test sees a slot or
/// flag another test left (a slot lives 250 ms); a writer without it panics (`assert_locked`), so an unlocked writer anywhere in
/// the suite fails at once instead of making another test flaky.
#[cfg(test)]
pub(crate) fn test_lock() -> TestGuard {
	let g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
	LOCKED.with(|l| l.set(true));
	*STORE.lock().unwrap_or_else(|e| e.into_inner()) = [None, None, None];
	SCENE.store(false, Ordering::Relaxed);
	PAUSE_PAGE.store(false, Ordering::Relaxed);
	LINKED.store(true, Ordering::Relaxed); // the UI pass has asked once: a locked test does not depend on which test linked it before
	TestGuard { _lock: g }
}

/// `test_lock`'s guard: the thread mark goes before the lock is let go.
#[cfg(test)]
pub(crate) struct TestGuard {
	_lock: std::sync::MutexGuard<'static, ()>,
}

#[cfg(test)]
impl Drop for TestGuard {
	fn drop(&mut self) {
		LOCKED.with(|l| l.set(false));
	}
}

/// Tests: the writer runs under `test_lock` on this thread. Release builds: nothing.
#[inline]
fn assert_locked() {
	#[cfg(test)]
	assert!(LOCKED.with(|l| l.get()), "ui_text: a test writes the process-wide UI text slots / page flags without `ui_text::test_lock()`");
}

/// Text goes to the UI font: a Japanese disc and a UI pass that takes the lines.
pub fn active() -> bool {
	crate::ui::ja::on() && LINKED.load(Ordering::Relaxed)
}

/// A page scene is queued for this frame's UI pass (the game set it before its HUD producers run): HUD-pass quads then sit UNDER
/// that page.
pub fn scene_up() -> bool {
	LINKED.load(Ordering::Relaxed) && SCENE.load(Ordering::Relaxed)
}

/// The game tells whether a pause page (not the vendor, the Galactic Map or another UI page) is its picture this frame. Until a game
/// calls it the badge keeps the HUD-pass look.
pub fn note_pause_page(on: bool) {
	assert_locked();
	PAUSE_PAGE.store(on, Ordering::Relaxed);
}

/// The hint badge goes through the UI pass (over the page's chrome) only on the Modern 2.0 skin, with a pause page up. Modern 1.0,
/// Original and Classic (and every other UI page) keep the HUD-pass look of batch 22.
pub fn badge_over_page() -> bool {
	scene_up() && PAUSE_PAGE.load(Ordering::Relaxed) && crate::ui::skin::v2()
}

/// The UI pass tells whether a page scene is queued (`ui::gpu`: true from `set_scene`, false from `take_prims` / `release`).
pub fn note_scene(up: bool) {
	assert_locked();
	SCENE.store(up, Ordering::Relaxed);
}

/// Replaces `slot`'s lines (laid out for a `w` x `h` window).
pub fn set(slot: Slot, w: f32, h: f32, lines: Vec<Line>) {
	set_with(slot, w, h, lines, Vec::new());
}

/// `set` with plates drawn under the lines.
pub fn set_with(slot: Slot, w: f32, h: f32, lines: Vec<Line>, plates: Vec<Plate>) {
	assert_locked();
	let mut st = STORE.lock().unwrap_or_else(|e| e.into_inner());
	st[slot as usize] = Some(Set { at: Instant::now(), win: [w, h], lines, plates });
}

/// Nothing in `slot` (Hide HUD, a producer that turned off). Free while nothing was ever set.
pub fn clear(slot: Slot) {
	assert_locked(); // before the LINKED test: a writer fails whatever ran before it
	if !LINKED.load(Ordering::Relaxed) {
		return;
	}
	STORE.lock().unwrap_or_else(|e| e.into_inner())[slot as usize] = None;
}

/// The UI pass (`ui::gpu` `take_prims`, every display frame, also without a scene): this frame's lines as prims for a window of
/// `win`, in slot order. Marks the pass as linked. Empty when no slot holds a line.
pub fn take(win: (u32, u32)) -> Vec<Prim> {
	assert_locked();
	LINKED.store(true, Ordering::Relaxed);
	take_at(win, Instant::now())
}

fn take_at(win: (u32, u32), now: Instant) -> Vec<Prim> {
	let mut st = STORE.lock().unwrap_or_else(|e| e.into_inner());
	let mut out = Vec::new();
	for s in st.iter_mut() {
		if s.as_ref().is_some_and(|s| now.saturating_duration_since(s.at) > STALE) {
			*s = None;
		}
		if let Some(s) = s.as_ref() {
			out.extend(s.plates.iter().map(|p| plate_prim(p, s.win, win)));
			out.extend(s.lines.iter().map(|l| prim(l, s.win, win)));
		}
	}
	out
}

/// `l` (window pixels of a `from` window) as a UI text run in design units of a `win` window.
pub fn prim(l: &Line, from: [f32; 2], win: (u32, u32)) -> Prim {
	let sc = Scale::fit(win.0, win.1);
	let (fx, fy) = (win.0.max(1) as f32 / from[0].max(1.0), win.1.max(1) as f32 / from[1].max(1.0));
	let (x, y) = sc.to_design(l.x * fx, (l.y + l.size * 0.5) * fy);
	let max_w = if l.max_w > 0.0 { l.max_w * fx / sc.s } else { 0.0 };
	Prim::Text(TextRun { x, y, role: ROLE, px: l.size * EM_PER_CELL * fy / sc.s, colour: rgba(l.colour), align: Align::Left, max_w, track: 0.0, text: l.text.clone() })
}

/// `p` (window pixels of a `from` window) as a square-cornered UI box in design units of a `win` window.
pub fn plate_prim(p: &Plate, from: [f32; 2], win: (u32, u32)) -> Prim {
	let sc = Scale::fit(win.0, win.1);
	let (fx, fy) = (win.0.max(1) as f32 / from[0].max(1.0), win.1.max(1) as f32 / from[1].max(1.0));
	let (x, y) = sc.to_design(p.rect[0] * fx, p.rect[1] * fy);
	let rect = crate::ui::prim::Rect::new(x, y, p.rect[2] * fx / sc.s, p.rect[3] * fy / sc.s);
	Prim::RRect { rect, radius: 0.0, fill: rgba(p.colour), border: None }
}

fn rgba(c: [f32; 4]) -> Rgba {
	let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
	Rgba { r: b(c[0]), g: b(c[1]), b: b(c[2]), a: b(c[3]) }
}

/// Width in window pixels of `s` (translated by `ui::ja`) at overlay cell height `size` in the UI font.
pub fn width_px(s: &str, size: f32) -> f32 {
	FontMeasure.width(ROLE, size * EM_PER_CELL, s)
}

/// A producer's text for one frame: the overlay font (off) or lines for the UI pass (on).
pub struct Texts {
	on: bool,
	win: [f32; 2],
	lines: Vec<Line>,
	plates: Vec<Plate>,
	/// `plate` goes to the UI pass (above a page's chrome) instead of the HUD pass.
	ui_plates: bool,
	/// The badge sits at the left of the bottom row (a page's footer hint runs along the right of it).
	left: bool,
}

impl Texts {
	/// For a `w` x `h` window, on when `active()`.
	pub fn new(w: f32, h: f32) -> Texts {
		Texts::with(active(), w, h)
	}

	/// Forced on / off (tests).
	pub fn with(on: bool, w: f32, h: f32) -> Texts {
		Texts { on, win: [w, h], lines: Vec::new(), plates: Vec::new(), ui_plates: false, left: false }
	}

	/// For a badge that must read ON TOP of a page: with a Modern 2.0 pause page up (`badge_over_page`) its text AND its plate go
	/// through the UI pass in every language (the HUD pass lies under the page's chrome); else as `new` (the overlay font on PAL /
	/// USA, so the quads there are unchanged).
	pub fn on_top(w: f32, h: f32) -> Texts {
		Texts::on_top_with(badge_over_page(), w, h)
	}

	/// `on_top` with the page given (the test seam: no test has to write the process-wide scene flag).
	pub fn on_top_with(up: bool, w: f32, h: f32) -> Texts {
		let mut t = Texts::with(active() || up, w, h);
		t.ui_plates = up;
		t
	}

	/// A filled box under the text: `overlay::rect(out, rect, colour)` (HUD pass), or a plate of the UI pass (`on_top` with a page up).
	pub fn plate(&mut self, out: &mut Vec<Quad>, rect: [f32; 4], colour: [f32; 4]) {
		if self.ui_plates {
			self.plates.push(Plate { rect, colour });
		} else {
			overlay::rect(out, rect, colour);
		}
	}

	/// The plates kept so far (UI pass).
	pub fn plates(&self) -> &[Plate] {
		&self.plates
	}

	/// Badge at the left end of the bottom row (a UI page other than Modern 2.0's pause page is up: its footer hint is centred / right).
	pub fn set_left(&mut self, on: bool) {
		self.left = on;
	}

	pub fn left(&self) -> bool {
		self.left
	}

	pub fn on(&self) -> bool {
		self.on
	}

	/// The lines kept so far (on).
	pub fn lines(&self) -> &[Line] {
		&self.lines
	}

	/// Off: `overlay::text(out, s, x, y, size, colour)`. On: a UI line at the same place.
	pub fn text(&mut self, out: &mut Vec<Quad>, s: &str, x: f32, y: f32, size: f32, colour: [f32; 4]) {
		self.text_fit(out, s, x, y, [size, size], 0.0, colour);
	}

	/// Off: `overlay::text(out, s, x, y, size[0], colour)` (the caller's fitted size). On: a UI line of cell height `size[1]`
	/// that the renderer shrinks into `max_w` (0 = unlimited).
	#[allow(clippy::too_many_arguments)]
	pub fn text_fit(&mut self, out: &mut Vec<Quad>, s: &str, x: f32, y: f32, size: [f32; 2], max_w: f32, colour: [f32; 4]) {
		if self.on {
			self.lines.push(Line { text: s.to_string(), x, y, size: size[1], colour, max_w });
		} else {
			overlay::text(out, s, x, y, size[0], colour);
		}
	}

	/// Off: `overlay::text_width`. On: the UI font's width of the translated text.
	pub fn width(&self, s: &str, size: f32) -> f32 {
		if self.on { width_px(s, size) } else { overlay::text_width(s, size) }
	}

	/// On: this frame's lines into `slot` (also none). Off: nothing.
	pub fn commit(self, slot: Slot) {
		if self.on {
			set_with(slot, self.win[0], self.win[1], self.lines, self.plates);
		}
	}

	/// `commit` for a sink that may be off while its slot still holds the last frame's lines (the badge: a page that ended while the
	/// game stays paused): off clears the slot, so the badge is never drawn twice (HUD quads and a stale UI line).
	pub fn commit_or_clear(self, slot: Slot) {
		if self.on {
			self.commit(slot);
		} else {
			clear(slot);
		}
	}
}

/// On: `s` (already translated) in one line at up to `one_max` when it fits `avail`, else split at the space that leaves the
/// narrower longest part, at up to `two_max`; a line still too wide is shrunk by the renderer (`max_w`). `width` = width at size 1.
pub fn two_lines(s: &str, avail: f32, one_max: f32, two_max: f32, width: impl Fn(&str) -> f32) -> (Vec<String>, f32) {
	let w1 = width(s).max(1e-3);
	if w1 * one_max <= avail {
		return (vec![s.to_string()], one_max);
	}
	let best = s.char_indices().filter(|&(_, c)| c == ' ').map(|(i, _)| (width(&s[..i]).max(width(&s[i + 1..])), i)).min_by(|a, b| a.0.total_cmp(&b.0));
	match best {
		Some((_, i)) if i > 0 && i + 1 < s.len() => (vec![s[..i].to_string(), s[i + 1..].to_string()], two_max),
		_ => (vec![s.to_string()], one_max),
	}
}

#[cfg(test)]
#[path = "overlay_ui_tests.rs"]
mod tests;
