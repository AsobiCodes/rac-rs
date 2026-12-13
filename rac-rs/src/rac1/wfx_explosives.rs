//! [PC] [b133 WC] R&C1's explosive weapons on the weapon-effect kit (engine viewer/wfx; looks = engine wfx/look_blast.rs, shared
//! with R&C2: rocket / bomb / mine in flight + the blast with the generated fireball and smoke flipbooks). Point rows only, nothing
//! retail is hidden: the looks draw over retail's own sprites (the type-8 fireball, sparks, spark mobys 122, glow rings).
//! A shot is one point while it lives (id = its moby address); the field it is gone = its Death parts = the blast at its last place.
//! Retail facts [C unless marked; decomp/notes/omni_weapons.md "Classes", bomb_glove.md, retail/blast_gate.rs, bomb_blast.rs]:
//! - Devastator rocket 153; a gold rocket explodes at each bounce and flies on (bounce count = pvar +0x40, i32): its id takes the
//!   count, so each bounce is a blast + a new rocket (as blast_gate.rs). R.Y.N.O. rocket 457. Visibomb missile 172 (the shared
//!   explosion FUN_00272ea8: fireball 4.0, wfx\INVENTORY_RC1.md).
//! - Bomb Glove bomb 121: state byte +0x20 = 0 in the glove (no point), 1 thrown, 2 going off (blast 13 ticks, then deleted): the
//!   point lives while the state is 1, so its Death is the field the blast starts, at the bomb's place. Blast reach 0.5 -> 3L - 0.5
//!   m, L = 1 normal / 2 gold (2.5 / 5.5 m).
//! - Mine Glove mine 74: no state read [?]; a mine within `HAND_R` of the hero is the one in the glove and gets no point [I].
//! - Glove of Doom capsule 230 (opens, no explosion: a small violet burst), within `HAND_R` of the hero = in the hand [I]. Its agents
//!   (186) die in the shared explosion: no row (retail).
//! - Gold upgrade byte = 0x13e520 + item id (core, same on PAL and USA; game.rs `gold`): Bomb Glove 10, Devastator 11, Mine Glove 17.
//! Every look number is a `RAC_TUNE` knob `<prefix>_<name>` (look_blast.rs): prefixes r1dev, r1devg, r1ryno, r1visi, r1bomb,
//! r1bombg, r1mine, r1mineg, r1doom (e.g. `RAC_TUNE=r1bomb_r=3,r1dev_ball_on=0`).

use crate::wfx_feed::Field;
use rac_engine::viewer::wfx::feed::WfxPoint;
use rac_engine::viewer::wfx::look_blast::{self, Blast, Tint, FIRE};
use rac_engine::viewer::wfx::rows::{Src, WfxRow};
use std::sync::OnceLock;

#[path = "wfx_reshape.rs"]
pub(crate) mod reshape; // [b134 WC2]
use reshape::Reshape;

pub const DEVASTATOR: u32 = 153;
pub const RYNO: u32 = 457;
pub const VISIBOMB: u32 = 172;
pub const BOMB: u32 = 121;
pub const MINE: u32 = 74;
pub const DOOM_CAPSULE: u32 = 230;

/// Point tags (0x40..0x5f are this file's).
pub const T_DEV: u8 = 0x40;
pub const T_DEV_GOLD: u8 = 0x41;
pub const T_RYNO: u8 = 0x42;
pub const T_VISI: u8 = 0x43;
pub const T_BOMB: u8 = 0x44;
pub const T_BOMB_GOLD: u8 = 0x45;
pub const T_MINE: u8 = 0x46;
pub const T_MINE_GOLD: u8 = 0x47;
pub const T_DOOM: u8 = 0x48;

/// The gold upgrade bytes: 0x13e520 + item id (`Field::gold`): the item ids. [b135 W1] (was a dangling doc line)
const ITEM_BOMB: u32 = 10;
const ITEM_DEVASTATOR: u32 = 11;
const ITEM_MINE: u32 = 17;
/// A mine or capsule this near the hero (m) is the one held in the glove [I].
const HAND_R: f32 = 1.2;

const GOLD: Tint = Tint { core: [1.0, 0.95, 0.7], glow: [1.0, 0.78, 0.25], spark: [1.0, 0.85, 0.4], smoke: [0.24, 0.21, 0.16] };
/// [b134 WC2] Saturated violet (build 133's pale lavender core and grey-violet smoke read as a murky grey cloud in the tour); the
/// smoke tint is unused (the capsule's burst has no smoke, `doom_blast`).
const DOOM: Tint = Tint { core: [0.9, 0.6, 1.0], glow: [0.6, 0.15, 1.0], spark: [0.75, 0.35, 1.0], smoke: [0.2, 0.1, 0.3] };
const MINE_CORE: [f32; 3] = [1.0, 0.25, 0.15];
const MINE_CORE_GOLD: [f32; 3] = [1.0, 0.75, 0.2];

const fn blast(r: f32, ground: bool, smoke: f32) -> Blast {
	Blast { r, fireball: true, ground, smoke }
}

/// [b134 WC2] The mine's blast (tour 133 B: a fireball as big as a room hid the hero ~25 fields and its smoke filled the picture 50+
/// fields). Retail draws a small burst (the type-8 fireball about 1.5 x the hero's height, its own soot types 16 / 22: wfx\INVENTORY_RC1.md)
/// while it damages within 2 m (gold 3 m, decomp/notes/omni_balance.md) [C]: the kit's ball now has the retail burst's size, gold
/// keeps the damage ratio 3 / 2, and the kit adds only a little short smoke over retail's own soot (`MINE_SMOKE`).
const MINE_R: f32 = 1.2;
const MINE_R_GOLD: f32 = 1.8;
const MINE_SMOKE: f32 = 0.35;
const MINE_SHAPE: Reshape = Reshape { smoke_life: 0.45, smoke_alpha: 0.8, no_debris: false };

/// [b134 WC2] The Doom capsule opens (no explosion): a violet flash, ring, dome, sparks and embers and a violet light; no smoke and no
/// dark debris (build 133: a grey cloud with dark fragments that stayed ~4 s). Retail's own violet puff (pool type 5) and blue sparks
/// (type 32) stay under it.
const fn doom_blast() -> Blast {
	Blast { r: 1.5, fireball: false, ground: true, smoke: 0.0 }
}
const DOOM_SHAPE: Reshape = Reshape { smoke_life: 1.0, smoke_alpha: 1.0, no_debris: true };

/// The rows (built once).
pub fn rows() -> &'static [WfxRow] {
	static ROWS: OnceLock<Vec<WfxRow>> = OnceLock::new();
	ROWS.get_or_init(|| {
		let row = |tag, look| WfxRow { src: Src::Point(tag), look, hide: false };
		vec![
			// Retail leaves its own smoke trail behind the Devastator / R.Y.N.O. rockets (pool types 0x2c / 22): no kit smoke.
			row(T_DEV, look_blast::rocket("r1dev", "r1 devastator rocket", FIRE, blast(3.0, false, 1.0), false)),
			row(T_DEV_GOLD, look_blast::rocket("r1devg", "r1 gold devastator rocket", GOLD, blast(3.5, false, 1.0), false)),
			row(T_RYNO, look_blast::rocket("r1ryno", "r1 ryno rocket", FIRE, blast(2.5, false, 0.7), false)),
			row(T_VISI, look_blast::rocket("r1visi", "r1 visibomb missile", FIRE, blast(4.0, false, 1.0), true)),
			row(T_BOMB, look_blast::bomb("r1bomb", "r1 bomb", FIRE, blast(2.5, true, 1.0), true)),
			row(T_BOMB_GOLD, look_blast::bomb("r1bombg", "r1 gold bomb", GOLD, blast(5.5, true, 1.2), true)),
			row(T_MINE, reshape::look(look_blast::mine("r1mine", "r1 mine", MINE_CORE, FIRE, blast(MINE_R, true, MINE_SMOKE), 0.0), MINE_SHAPE)),
			row(T_MINE_GOLD, reshape::look(look_blast::mine("r1mineg", "r1 gold mine", MINE_CORE_GOLD, GOLD, blast(MINE_R_GOLD, true, MINE_SMOKE), 0.0), MINE_SHAPE)),
			row(T_DOOM, reshape::look(look_blast::bomb("r1doom", "r1 doom capsule", DOOM, doom_blast(), true), DOOM_SHAPE)),
		]
	})
}

fn finite(p: [f32; 3]) -> bool {
	p.iter().all(|v| v.is_finite() && v.abs() < 1.0e6)
}

fn near(a: [f32; 3], b: [f32; 3], r: f32) -> bool {
	(0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>() <= r * r
}

/// The tag and id of moby (`class`, `addr`, `pos`) of field `f`, None = no point.
pub(crate) fn classify(f: &Field<'_>, class: u32, addr: u32, pos: [f32; 3]) -> Option<(u8, u32)> {
	let gold = |item: u32| f.gold(item);
	let held = || f.hero.is_some_and(|h| near(h, pos, HAND_R));
	let tag = match class {
		DEVASTATOR => {
			let pvar = f.rd32_at(addr + 0x78) & 0x01ff_ffff;
			let bounce = if pvar >= 0x10_0000 { f.rd32_at(pvar + 0x40) & 7 } else { 0 };
			return Some((if gold(ITEM_DEVASTATOR) { T_DEV_GOLD } else { T_DEV }, addr ^ (bounce << 25)));
		}
		RYNO => T_RYNO,
		VISIBOMB => T_VISI,
		BOMB if f.rd8(addr + 0x20) == 1 => {
			if gold(ITEM_BOMB) {
				T_BOMB_GOLD
			} else {
				T_BOMB
			}
		}
		MINE if !held() => {
			if gold(ITEM_MINE) {
				T_MINE_GOLD
			} else {
				T_MINE
			}
		}
		DOOM_CAPSULE if !held() => T_DOOM,
		_ => return None,
	};
	Some((tag, addr))
}

/// This file's points of a field (wfx_feed.rs `gather`).
pub fn points(f: &Field<'_>, out: &mut Vec<WfxPoint>) {
	for &(class, addr, pos) in f.mobys.iter().filter(|m| finite(m.2)) {
		if let Some((tag, id)) = classify(f, class, addr, pos) {
			out.push(WfxPoint { tag, id, pos, to: None, rgb: None, normal: None });
		}
	}
}

#[cfg(test)]
#[path = "wfx_explosives_tests.rs"]
mod tests;
