//! #109, the END of the strafe aim: the upper body eases back to retail's facing instead of turning in one field. While aiming,
//! modcam draws Ratchet toward the camera (moby yaw +0x48, `face`); the field the aim ends, retail rebuilds +0x48 from its own
//! yaw (the path), so the drawn yaw jumps (90 degrees in one field for a sideways strafe, walking or in the air: runs\H\r1,
//! runs\H\s2_a; about 180 for a backpedal; 0 standing, where `face` also turns the logic yaw). The legs already keep their
//! world heading (the twist takes the jump back, strafe.rs `post_field`); the upper body takes none of the twist
//! (`twist_share`), so it turned with the jump. `Draw::upper` is the upper body's offset from the drawn yaw: the exit takes the
//! jump back and the offset eases to 0 at `BLEND_RATE`, the rate the entry's legs ease at (one rate for both ends). Draw only.
//!
//! Hard cuts (offset 0 at once), only where retail cuts the pose itself: a cutscene or menu (game mode != 0), a level switch or
//! a new hero moby, a teleport or respawn (the hero moves over `TELEPORT` in one field), another body (Clank, Giant Clank, the
//! Hologuise), and any hero state outside `FREE_STATES` (ledge, swim, hoverboard, hurt, ...: retail owns the whole pose there,
//! so no offset is left on it).

use super::*;

/// A move this long in one field is a teleport / respawn, not a step (run speed 0.114 u per field).
pub(super) const TELEPORT: f32 = 2.0;
/// The hero states the offset may ease in: stand 0, run / walk 2 and 0x73, skid 3, strafe flip 0xb, the air states (fall 6,
/// jump 7, running jump 9, double jump 0xe). The states the aim runs in and the ones it ends into.
pub(super) const FREE_STATES: [u32; 9] = [0, 2, 0x73, 3, 0xb, 6, 7, 9, 0xe];

/// The upper body's offset and what the cut rules compare with the last field.
#[derive(Clone, Copy)]
pub(super) struct Exit {
	pub upper: f32,
	moby: u32,
	level: u32,
	pos: [f32; 3],
	have: bool,
}

impl Exit {
	pub const NEW: Exit = Exit { upper: 0.0, moby: 0, level: u32::MAX, pos: [0.0; 3], have: false };
}

/// One field of the upper body's offset `u` (radians): `dd` = the drawn yaw's jump this field, `aim` / `was_aim` = the strafe
/// aim in force now / last field, `cut` = a hard cut. The field the aim ends takes the jump back (the torso keeps its world
/// heading); an entry does too while an exit is still easing (a re-entry continues from the drawn torso), while a fresh entry
/// turns the torso to the aim at once (the aim's own response, no lag; stage 1). Then the offset moves toward 0 by at most
/// `BLEND_RATE`: monotone, no overshoot, the short way round (|u| <= 180 degrees).
pub(super) fn upper_step(u: f32, dd: f32, aim: bool, was_aim: bool, cut: bool) -> f32 {
	if cut {
		return 0.0;
	}
	let u = if (was_aim && !aim) || (aim && !was_aim && u != 0.0) { wrap(u - dd) } else { u };
	u - u.clamp(-BLEND_RATE, BLEND_RATE)
}

/// Worker, each field (after modcam's): the hero moby, its drawn yaw and the drawn yaw's jump since the last field (`dd`, 0
/// without one); keeps `s.drawn` current and steps the offset. `aim` = the strafe aim is in force this field; `s.was_aim` must
/// still hold last field's.
pub(super) fn field(s: &mut S, m: &ee_oracle::Machine, aim: bool) -> (u32, f32, f32) {
	let moby = m.rd32(crate::retail::disc::va(HERO_MOBY)) & 0x01ff_ffff;
	let drawn = if moby != 0 { m.rdf(moby + 0x48) } else { 0.0 };
	let dd = if s.have_drawn && moby != 0 { wrap(drawn - s.drawn) } else { 0.0 };
	(s.drawn, s.have_drawn) = (drawn, moby != 0);
	let pos = [m.rdf(crate::retail::disc::va(HERO_POS)), m.rdf(crate::retail::disc::va(HERO_POS) + 4), m.rdf(crate::retail::disc::va(HERO_POS) + 8)];
	let level = m.level() as u32;
	let e = s.ex;
	let jump = e.have && (0..3).map(|k| (pos[k] - e.pos[k]).powi(2)).sum::<f32>() > TELEPORT * TELEPORT;
	let cut = !e.have
		|| moby == 0
		|| moby != e.moby
		|| level != e.level
		|| jump
		|| m.rd8(crate::retail::disc::va(BODY_FORM)) != 0
		|| m.rd32(va(GAME_MODE)) != 0
		|| !FREE_STATES.contains(&m.rd32(crate::retail::disc::va(HERO_STATE)));
	s.ex = Exit { upper: upper_step(e.upper, dd, aim, s.was_aim, cut), moby, level, pos, have: true };
	(moby, drawn, dd)
}
