//! [b84 C] ABI 1.7 `hud_text_set`: lines of text a mod shows in the game's HUD (`openrac_hud_text`, OpenRAC SDK 1.12). The host keeps each owner's
//! last lines (`owner` = the loader's mod index; every call replaces that owner's lines, `count` 0 clears them), at most 16 over all owners.
//! They are drawn by the mods' draw path (draw.rs `submit_hud`, draw_quads.rs text) on the game's 512 x 448 (4:3) space after the HUD, only
//! while the play phase is PLAYING (host_play.rs: scenes, menus, the front end and loads hide them), and dropped at a level change.
//!
//! Text: characters 32..126 are kept, everything else (the button tokens 0x10..0x19 too: not drawn yet, they are left out) is dropped. `#`, `%`
//! and `@` are the font's own glyphs here (the game's Square / Cross / Circle icons are not drawn yet). Colour: `rgba` is the game's HUD
//! colour (128 = the font's own shade), so each colour channel is doubled and capped at 255 on the white font; alpha is /255 as given.

use super::cabi::{Host, OmniDrawCmd, OmniHudText};
use super::draw_map::{GAME_H, GAME_W};
use super::draw_quads::{KIND_TEXT, LINE};
use std::ffi::c_void;
use std::sync::Mutex;

/// `OPENRAC_HUD_TEXTS_MAX`.
pub const MAX_LINES: usize = 16;
/// `OPENRAC_HUD_SHADOW`.
pub const FLAG_SHADOW: u32 = 0x2;

/// One accepted line (text already filtered).
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
	pub text: String,
	pub x: f32,
	pub y: f32,
	pub scale: f32,
	pub rgba: [u8; 4],
	pub flags: u32,
}

/// Why a call is refused (logged once per kind).
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
	NoLevel,
	BadCount,
	NoEnd,
	OutOfRange,
	TooMany,
}

/// The lines of every owner.
#[derive(Default)]
pub struct Store {
	owners: Vec<(u32, Vec<Line>)>,
}

/// The text of a wire line: the bytes up to the NUL, only 32..=126; None when there is no NUL in the 64 bytes.
pub fn filtered_text(raw: &[u8; 64]) -> Option<String> {
	let end = raw.iter().position(|&b| b == 0)?;
	Some(raw[..end].iter().filter(|b| (32..=126).contains(*b)).map(|&b| b as char).collect())
}

/// `line` as an accepted line, or why not (place 0..1 and scale 0.25..4, no NaN).
pub fn check_line(l: &OmniHudText) -> Result<Line, Refusal> {
	let text = filtered_text(&l.text).ok_or(Refusal::NoEnd)?;
	let ok = |v: f32, lo: f32, hi: f32| v.is_finite() && (lo..=hi).contains(&v);
	if !(ok(l.x, 0.0, 1.0) && ok(l.y, 0.0, 1.0) && ok(l.scale, 0.25, 4.0)) {
		return Err(Refusal::OutOfRange);
	}
	Ok(Line { text, x: l.x, y: l.y, scale: l.scale, rgba: l.rgba, flags: l.flags })
}

impl Store {
	/// The header's rules; `in_level` = the game is in a level. `count` 0 always clears. On a refusal nothing changes.
	pub fn set(&mut self, owner: u32, lines: &[OmniHudText], count: i32, in_level: bool) -> Result<(), Refusal> {
		if count < 0 {
			return Err(Refusal::BadCount);
		}
		if count == 0 {
			self.owners.retain(|o| o.0 != owner);
			return Ok(());
		}
		if !in_level {
			return Err(Refusal::NoLevel);
		}
		if lines.len() < count as usize {
			return Err(Refusal::BadCount);
		}
		let new = lines[..count as usize].iter().map(check_line).collect::<Result<Vec<_>, _>>()?;
		let others: usize = self.owners.iter().filter(|o| o.0 != owner).map(|o| o.1.len()).sum();
		if others + new.len() > MAX_LINES {
			return Err(Refusal::TooMany);
		}
		match self.owners.iter_mut().find(|o| o.0 == owner) {
			Some(o) => o.1 = new,
			None => self.owners.push((owner, new)),
		}
		Ok(())
	}

	pub fn clear(&mut self) {
		self.owners.clear();
	}

	pub fn is_empty(&self) -> bool {
		self.owners.is_empty()
	}

	pub fn len(&self) -> usize {
		self.owners.iter().map(|o| o.1.len()).sum()
	}

	/// The draw commands and the text pool of all lines (centred text with its centre at (x, y) of the 512 x 448 space).
	pub fn commands(&self) -> (Vec<OmniDrawCmd>, Vec<u8>) {
		let (mut cmds, mut pool) = (Vec::new(), Vec::new());
		for l in self.owners.iter().flat_map(|o| o.1.iter()).filter(|l| !l.text.is_empty()) {
			let col = |c: u8| (u32::from(c) * 2).min(255);
			let colour = (col(l.rgba[0]) << 24) | (col(l.rgba[1]) << 16) | (col(l.rgba[2]) << 8) | u32::from(l.rgba[3]);
			cmds.push(OmniDrawCmd {
				kind: KIND_TEXT,
				align: 1,
				x: l.x * GAME_W,
				y: l.y * GAME_H - LINE * l.scale / 2.0,
				w: l.scale,
				color: colour,
				color2: if l.flags & FLAG_SHADOW != 0 { u32::from(l.rgba[3]) } else { 0 },
				text_off: pool.len() as u32,
				text_len: l.text.len() as u32,
				..Default::default()
			});
			pool.extend_from_slice(l.text.as_bytes());
		}
		(cmds, pool)
	}
}

static STORE: Mutex<Store> = Mutex::new(Store { owners: Vec::new() });

fn store() -> std::sync::MutexGuard<'static, Store> {
	STORE.lock().unwrap_or_else(|e| e.into_inner())
}

/// A level changed (host_play.rs): every line goes.
pub fn clear_all() {
	store().clear();
	super::draw::submit_hud(&[], &[]);
}

/// Once per tick (host_play.rs): the lines go to the draw slot while the phase is PLAYING, else the slot is emptied.
pub fn refresh(playing: bool) {
	let s = store();
	if playing && !s.is_empty() {
		let (cmds, pool) = s.commands();
		drop(s);
		super::draw::submit_hud(&cmds, &pool);
	} else {
		drop(s);
		super::draw::submit_hud(&[], &[]);
	}
}

unsafe extern "C" fn hud_text_set_cb(_user: *mut c_void, owner: u32, lines: *const OmniHudText, count: i32) -> i32 {
	let given: &[OmniHudText] = if lines.is_null() || count <= 0 {
		&[]
	} else {
		// SAFETY: the loader passes `count` lines valid for the call; they are copied below.
		unsafe { std::slice::from_raw_parts(lines, count as usize) }
	};
	let count = if count > 0 && lines.is_null() { -1 } else { count };
	let in_level = super::host_play::phase() >= super::host_play::PLAY_PLAYING;
	let r = store().set(owner, given, count, in_level);
	match r {
		Ok(()) => 0,
		Err(why) => {
			super::native_host::say_once(&format!("hud_text {why:?}"), &format!("hud_text_set refused: {why:?}"));
			-1
		}
	}
}

/// Sets the ABI 1.7 `hud_text_set` entry.
pub fn fill(h: &mut Host) {
	h.hud_text_set = Some(hud_text_set_cb);
}

#[cfg(test)]
mod tests {
	use super::*;

	fn line(text: &str, x: f32, y: f32, scale: f32) -> OmniHudText {
		let mut t = [0u8; 64];
		t[..text.len()].copy_from_slice(text.as_bytes());
		OmniHudText { text: t, x, y, scale, rgba: [128, 128, 128, 255], flags: 0 }
	}

	#[test]
	fn text_is_cut_at_the_nul_and_filtered() {
		let mut t = [0u8; 64];
		t[..6].copy_from_slice(&[b'a', 0x10, b'B', 0x7f, 0xe9, b'!']);
		assert_eq!(filtered_text(&t).as_deref(), Some("aB!"));
		assert_eq!(filtered_text(&[b'x'; 64]), None, "no end");
	}

	#[test]
	fn place_and_scale_are_range_checked() {
		assert!(check_line(&line("a", 0.0, 1.0, 0.25)).is_ok());
		assert_eq!(check_line(&line("a", 1.1, 0.5, 1.0)), Err(Refusal::OutOfRange));
		assert_eq!(check_line(&line("a", 0.5, 0.5, 4.5)), Err(Refusal::OutOfRange));
		assert_eq!(check_line(&line("a", 0.5, 0.5, 0.2)), Err(Refusal::OutOfRange));
		assert_eq!(check_line(&line("a", f32::NAN, 0.5, 1.0)), Err(Refusal::OutOfRange));
		assert_eq!(check_line(&line("a", 0.5, f32::INFINITY, 1.0)), Err(Refusal::OutOfRange));
	}

	#[test]
	fn an_owner_replaces_its_lines_and_count_zero_clears() {
		let mut s = Store::default();
		s.set(1, &[line("a", 0.5, 0.5, 1.0), line("b", 0.5, 0.6, 1.0)], 2, true).unwrap();
		s.set(2, &[line("c", 0.1, 0.1, 1.0)], 1, true).unwrap();
		assert_eq!(s.len(), 3);
		s.set(1, &[line("z", 0.5, 0.5, 1.0)], 1, true).unwrap();
		assert_eq!(s.len(), 2);
		s.set(2, &[], 0, true).unwrap();
		assert_eq!(s.len(), 1);
		s.set(1, &[], 0, false).unwrap(); // a clear needs no level
		assert!(s.is_empty());
	}

	#[test]
	fn at_most_16_lines_over_all_owners_and_a_refusal_changes_nothing() {
		let mut s = Store::default();
		let many: Vec<_> = (0..10).map(|_| line("x", 0.5, 0.5, 1.0)).collect();
		s.set(1, &many, 10, true).unwrap();
		assert_eq!(s.set(2, &many, 10, true), Err(Refusal::TooMany));
		assert_eq!(s.len(), 10);
		s.set(2, &many[..6], 6, true).unwrap();
		assert_eq!(s.len(), 16);
		// Owner 1 may swap its 10 for 10 (its own lines do not count against it) but not grow.
		s.set(1, &many, 10, true).unwrap();
		assert_eq!(s.set(1, &many[..].iter().cloned().chain([line("y", 0.5, 0.5, 1.0)]).collect::<Vec<_>>(), 11, true), Err(Refusal::TooMany));
		assert_eq!(s.len(), 16);
	}

	#[test]
	fn refusals_outside_a_level_bad_count_and_a_bad_line() {
		let mut s = Store::default();
		assert_eq!(s.set(1, &[line("a", 0.5, 0.5, 1.0)], 1, false), Err(Refusal::NoLevel));
		assert_eq!(s.set(1, &[], -1, true), Err(Refusal::BadCount));
		assert_eq!(s.set(1, &[line("a", 0.5, 0.5, 1.0)], 2, true), Err(Refusal::BadCount));
		let mut bad = line("a", 0.5, 0.5, 1.0);
		bad.text = [b'q'; 64];
		assert_eq!(s.set(1, &[line("ok", 0.5, 0.5, 1.0), bad], 2, true), Err(Refusal::NoEnd));
		assert!(s.is_empty());
	}

	#[test]
	fn commands_centre_on_the_place_and_double_the_colour() {
		let mut s = Store::default();
		let mut l = line("HI", 0.5, 0.5, 2.0);
		l.rgba = [100, 200, 0, 128];
		l.flags = FLAG_SHADOW;
		s.set(1, &[l, line("", 0.5, 0.5, 1.0)], 2, true).unwrap();
		let (c, pool) = s.commands();
		assert_eq!(c.len(), 1, "an empty line draws nothing");
		assert_eq!(pool, b"HI");
		assert_eq!((c[0].x, c[0].y, c[0].w, c[0].align), (256.0, 224.0 - 16.0, 2.0, 1));
		assert_eq!(c[0].color, 0xC8FF0080);
		assert_eq!(c[0].color2, 0x80);
	}
}
