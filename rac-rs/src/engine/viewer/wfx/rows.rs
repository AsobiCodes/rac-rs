//! [PC] Weapon effects (b126 B0): the rows a game pack hands the kit (`Pack::wfx_rows`) and the looks they name. Game-neutral: the
//! pack says WHICH retail effect (a pool sprite by effect type / texture / colour, or a point it feeds) gets WHICH look; the look says
//! what the kit draws (flipbook sprites, particle bursts, trails, beams, flashes, decals, short lights). No rows = nothing happens.

/// A colour gate for effect types that several things share (R&C2 type 11: the energy ball and the Gravity Bomb's flames).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hue {
	Any,
	/// Warm and saturated (`fire_option::is_hot`).
	Hot,
	/// Not hot (blue, white, grey, green).
	Cold,
	/// Every channel inside `lo..=hi` (1.0 = a GS byte of 0x80).
	Box { lo: [f32; 3], hi: [f32; 3] },
}

impl Hue {
	pub fn admits(self, rgb: [f32; 3]) -> bool {
		match self {
			Hue::Any => true,
			Hue::Hot => crate::fire_option::is_hot(rgb),
			Hue::Cold => !crate::fire_option::is_hot(rgb),
			Hue::Box { lo, hi } => (0..3).all(|k| rgb[k] >= lo[k] && rgb[k] <= hi[k]),
		}
	}
}

/// What a row follows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Src {
	/// The effect-pool sprites of this effect type (slot byte +0, `fxpool::PoolFx::sprite_types`), optionally only those of this
	/// particle texture (byte +2, `PoolFx::sprite_texs`) and colour.
	Sprite { ty: u8, tex: Option<u8>, hue: Hue },
	/// The points the pack feeds with this tag (`wfx::feed::push`: a moby, a beam's ends).
	Point(u8),
}

/// When a part is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
	/// Every display frame while the source is there (drawn at its smoothed place).
	Live,
	/// Once, on the field the source appears (muzzle flash, launch sparks).
	Birth,
	/// Once, on the field it is gone, at its last place along its last motion (impact burst, decal, light).
	Death,
}

/// The budget class of a part: which goes first when a frame is over its budget (`budget::fit`; low first).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
	Debris = 0,
	Smoke = 1,
	Spark = 2,
	Trail = 3,
	Sprite = 4,
	Flash = 5,
}

/// A cell range of an atlas (`atlas.rs`): layer (0 = the kit's code-drawn layer), first cell, frame count, cells per row and column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
	pub layer: u8,
	pub first: u16,
	pub frames: u16,
	pub grid: u8,
}

/// What a part draws.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
	/// A camera-facing flipbook card on the source: `fps` frames a second, 0 = the frames spread over `Part::life` (or over one second
	/// for a `Live` part).
	Sprite { fps: f32 },
	/// Particles: `count` at High (Low / Medium scale it), speed range (m/s), cone half-angle (rad) about the source's motion (Birth:
	/// forward, Death: backward off the hit; no motion = up), gravity (m/s^2, + = down), drag (1/s), stretch along the speed (s; 0 = round
	/// cards), and whether they stop on the source's height minus `floor` (m; negative = no floor).
	Burst { count: u16, speed: [f32; 2], cone: f32, gravity: f32, drag: f32, stretch: f32, floor: f32 },
	/// A ribbon through the source's last `points` places (one per field; the head is this frame's smoothed place).
	Trail { points: u8 },
	/// A card from a point to its `to` end, the atlas scrolling `scroll` cells a second along it.
	Beam { scroll: f32 },
	/// A short bright card (muzzle flash), into the glow too.
	Flash,
	/// A flat card on the hit surface (the point's normal, default up).
	Decal,
	/// A short point light: reach (m) and brightness; ranked in with the weapon lights. [b133 WL] On a source with a far end (`to`:
	/// beams, arcs) it is a SEGMENT light from the source to that end (it lights the world along the whole beam).
	Light { reach: f32, gain: f32 },
	/// [b133 WL] A light along the effect: a segment from the source to its far end (`to`), else back along its last `back` places
	/// (a trail: rockets, streams; 0 = none), else a point. `flick` = how much it flickers (0 none, 1 down to black): > 0 a smooth
	/// flame flicker (a few Hz), < 0 a jitter new every field (electric). A `Live` one lights for as long as its source lives and
	/// follows it every frame; a Birth / Death one fades over the part's life, `tail` > 0 shaping it as a flash that drops within
	/// ~0.1 s to a glow of `tail` x its brightness, which then fades out (explosions); 0 = a straight fade.
	LineLight { reach: f32, gain: f32, flick: f32, back: u8, tail: f32 },
}

/// One part of a look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
	pub when: When,
	pub kind: Kind,
	pub class: Class,
	pub cell: Cell,
	/// Colour at birth and at the end of the life (linear, 1.0 = full); the source's own colour multiplies it when `tinted`.
	pub colour: [[f32; 4]; 2],
	pub tinted: bool,
	/// Size (m) at birth and at the end.
	pub size: [f32; 2],
	/// Life (s) of a made part (Birth / Death); a `Live` part lives one frame.
	pub life: f32,
	/// Additive (true) or alpha-over; both draw in the same premultiplied pipeline.
	pub additive: bool,
	/// Share of the colour that also goes into the glow (bloom) target.
	pub glow: f32,
}

/// A look: the parts drawn for a row's source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
	pub name: &'static str,
	pub parts: &'static [Part],
}

/// One row of the pack's table (`Pack::wfx_rows`): the source, the look, and whether the retail sprite is taken out (`hide`; false = the
/// look is drawn on top of it). Point rows have nothing to hide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WfxRow {
	pub src: Src,
	pub look: &'static Look,
	pub hide: bool,
}

/// The first row that takes a pool sprite of effect type `ty`, texture `tex` and colour `rgb`.
pub fn find_sprite(rows: &[WfxRow], ty: u8, tex: Option<u8>, rgb: [f32; 3]) -> Option<usize> {
	rows.iter().position(|r| match r.src {
		Src::Sprite { ty: t, tex: want, hue } => t == ty && want.is_none_or(|w| Some(w) == tex) && hue.admits(rgb) && sprite_gate_open(ty, tex),
		Src::Point(_) => false,
	})
}

/// The first row of the pack's points with tag `tag`.
pub fn find_point(rows: &[WfxRow], tag: u8) -> Option<usize> {
	rows.iter().position(|r| r.src == Src::Point(tag))
}

/// Whether any row follows pool sprites (the sprite walk is skipped otherwise).
pub fn has_sprites(rows: &[WfxRow]) -> bool {
	rows.iter().any(|r| matches!(r.src, Src::Sprite { .. }))
}

/// Whether any row follows the pack's points (the feed is asked for them only then, `feed::set_wanted`).
pub fn has_points(rows: &[WfxRow]) -> bool {
	rows.iter().any(|r| matches!(r.src, Src::Point(_)))
}

// [b134 EN] Sprite gates: a pack can close the sprite rows of one (type, texture) pair while the weapon that makes it is not there (R&C2's
// energy sparkle, type 53 tex 0x32, is shared with non-weapon users). Default: no gate = every row open (R&C1 and every pair nobody gated).
static GATES: std::sync::Mutex<Vec<(u8, Option<u8>, bool)>> = std::sync::Mutex::new(Vec::new());

/// Opens (`open`) or closes the sprite rows of effect type `ty` / texture `tex` (the pair `find_sprite` is asked about).
pub fn set_sprite_gate(ty: u8, tex: Option<u8>, open: bool) {
	let mut g = GATES.lock().unwrap_or_else(|e| e.into_inner());
	g.retain(|e| !(e.0 == ty && e.1 == tex));
	if !open {
		g.push((ty, tex, false));
	}
}

/// Whether the pair's rows are open (true when nobody gated it).
pub fn sprite_gate_open(ty: u8, tex: Option<u8>) -> bool {
	let g = GATES.lock().unwrap_or_else(|e| e.into_inner());
	g.is_empty() || !g.iter().any(|e| e.0 == ty && e.1 == tex && !e.2)
}

#[cfg(test)]
mod gate_tests {
	use super::*;

	#[test]
	fn a_closed_pair_finds_no_row_and_reopens() {
		assert!(sprite_gate_open(201, Some(7)), "no gate: open");
		set_sprite_gate(201, Some(7), false);
		assert!(!sprite_gate_open(201, Some(7)) && sprite_gate_open(201, Some(8)) && sprite_gate_open(202, Some(7)), "only that pair closes");
		set_sprite_gate(201, Some(7), true);
		assert!(sprite_gate_open(201, Some(7)), "reopened");
	}
}
