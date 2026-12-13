//! [PC] [b133 WC] R&C1's ONE point feed of the weapon-effect kit (engine viewer/wfx/feed.rs; model rac2/wfx_meteor.rs `note` / `shown`).
//! Game thread, once a field (retail/snapshot.rs `moby_fx`, after the effect pool and the player's shots are read): `note` gathers every
//! R&C1 weapon file's points of the field (`gather`) and keeps the last `KEEP` fields by the pool's frame counter (`RetailFx::frames`,
//! the same counter the kit's sprite rows run on). Render thread, every redraw (host/handler/frame_upload.rs, before `set_particles`):
//! `shown` hands the kit the points of the SHOWN field and the kept ones before it (a second push for the same field replaces the first), so
//! the frame smoothing blends between the two fields the picture shows. Nothing is read or kept while the kit wants no points.
//! Read only: no RAM write (game RAM unchanged).
//!
//! For a weapon file (agent WD and later): write `pub fn points(f: &Field<'_>, out: &mut Vec<WfxPoint>)` and add ONE line to `gather`;
//! point tags: 0x40..0x5f are wfx_explosives.rs's, use another range (0x20..0x3f / 0x60..0x7f).

use rac_engine::fxpool::{BlastPoint, ShotZone};
use rac_engine::viewer::wfx::feed::{self, WfxPoint};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

/// What a weapon file sees of one field.
pub struct Field<'a> {
	/// The effect pool's frame counter (0x15f5ac, `RetailFx::frames`).
	pub frames: u32,
	/// The hero's place (0x13f3d0), when retail shows the level.
	pub hero: Option<[f32; 3]>,
	/// Every moby of the field: (class, address, place).
	pub mobys: &'a [(u32, u32, [f32; 3])],
	/// The pool sprites of the field: (effect type = slot byte +0, place).
	pub sprites: &'a [(u8, [f32; 3])],
	/// The player's explosive shots (retail/blast_gate.rs) and the Bomb Glove's bombs going off (retail/bomb_blast.rs).
	pub gate: &'a [ShotZone],
	pub bombs: &'a [BlastPoint],
	/// [b134 F2] The Blaster bolts (class 305: (class, address, place)): the bolt has no model, so `mobys` never holds it.
	pub bolts: &'a [(u32, u32, [f32; 3])],
	/// A RAM word at a RAW address (heap records, which are the same on every disc). A core or overlay address of retail's own
	/// variables must go through `retail::disc::va` first (the Japanese disc moves the core by +0x100 too): use `gold`.
	pub rd32: &'a dyn Fn(u32) -> u32,
}

/// The gold upgrade bytes (core variables): 0x13e520 + item id, on the disc that runs.
const GOLD_BASE: u32 = 0x13e520;

impl Field<'_> {
	/// Whether item `item`'s gold upgrade byte is set (mapped through `disc::va`, as trophies.rs reads the same table).
	pub fn gold(&self, item: u32) -> bool {
		self.rd8(crate::retail::disc::va(GOLD_BASE) + item) != 0
	}

	/// The RAM byte at raw address `a`.
	pub fn rd8(&self, a: u32) -> u8 {
		let w = (self.rd32)(a & !3);
		(w >> (8 * (a & 3))) as u8
	}

	/// The RAM word at raw address `a` (word aligned).
	pub fn rd32_at(&self, a: u32) -> u32 {
		(self.rd32)(a)
	}
}

/// Every source of R&C1 points (one push per field holds them all).
fn gather(f: &Field<'_>, out: &mut Vec<WfxPoint>) {
	crate::wfx_explosives::points(f, out); // [b133 WC]
	crate::wfx_tesla::points(f, out); // [b133 WD]
	crate::wfx_blaster::points(f, out); // [b133 WD]
	crate::wfx_suck::points(f, out); // [b133 WD2]
	crate::wfx_morph::points(f, out); // [b133 WD2]
	crate::wfx_taunter::points(f, out); // [b133 WD2]
	crate::wfx_walloper::points(f, out); // [b133 WD2]
}

const KEEP: usize = 8;
/// Kept fields: (the pool's frame counter, its points, the kit-counter offset of its world).
type Kept = (u32, Arc<Vec<WfxPoint>>, u32);
static FIELDS: Mutex<VecDeque<Kept>> = Mutex::new(VecDeque::new());
/// [b134 F2] The last noted field's counter and hero, and the world offset (see `is_reset`).
static LAST: Mutex<Option<(u32, Option<[f32; 3]>)>> = Mutex::new(None);
static WORLD: AtomicU32 = AtomicU32::new(0);
/// Added to the counter handed to the kit at every swapped world: far past the kit's `MAX_FORWARD`, so the kit starts over with no events.
const WORLD_STEP: u32 = 100_000;
/// The hero moving this far (m) between two fields is a respawn / load, not a step.
const JUMP: f32 = 40.0;

/// [b134 F2] A swapped world (F9 quick load, death respawn, level change): the counter went back or far forward, the hero was not shown
/// and now is, or it jumped. The kit tells a Death by a point that stops being fed; after a swap every old explosive record goes at once
/// and must not blast, so the kit gets a counter in a new world (`WORLD_STEP`) and starts over without events.
fn is_reset(last: Option<(u32, Option<[f32; 3]>)>, frames: u32, hero: Option<[f32; 3]>) -> bool {
	let Some((lf, lh)) = last else { return false };
	if frames < lf || frames - lf > 64 {
		return true;
	}
	match (lh, hero) {
		(None, Some(_)) => true,
		(Some(a), Some(b)) => (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>() > JUMP * JUMP,
		_ => false,
	}
}

/// Game thread, after a field (retail/snapshot.rs `moby_fx`): `fx` = the field's effects layer, `mobys` = (class, address, place),
/// `rd32` reads a word of the game's RAM at a raw address.
pub(crate) fn note(fx: &crate::retail::RetailFx, mobys: impl Iterator<Item = (u32, u32, [f32; 3])>, rd32: &dyn Fn(u32) -> u32) {
	if !feed::wanted() {
		if let Ok(mut q) = FIELDS.lock() {
			q.clear();
		}
		return;
	}
	let mobys: Vec<_> = mobys.collect();
	let sprites: Vec<(u8, [f32; 3])> = fx.sprite_types.iter().zip(fx.sprites.iter()).map(|(&t, s)| (t, s.pos)).collect();
	let f = Field { frames: fx.frames, hero: fx.hero, mobys: &mobys, sprites: &sprites, gate: &fx.blast_gate, bombs: &fx.blasts, bolts: &fx.bolts, rd32 };
	let mut v = Vec::new();
	gather(&f, &mut v);
	let world = {
		let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
		if is_reset(*last, fx.frames, fx.hero) {
			WORLD.fetch_add(WORLD_STEP, Ordering::Relaxed);
		}
		*last = Some((fx.frames, fx.hero));
		WORLD.load(Ordering::Relaxed)
	};
	keep(&mut FIELDS.lock().unwrap_or_else(|e| e.into_inner()), fx.frames, v, world);
}

fn keep(q: &mut VecDeque<Kept>, frames: u32, v: Vec<WfxPoint>, world: u32) {
	// A counter that went back (a level load, a savestate) drops the older fields.
	q.retain(|e| e.0 < frames && frames - e.0 <= 64);
	q.push_back((frames, Arc::new(v), world));
	while q.len() > KEEP {
		q.pop_front();
	}
}

/// The newest kept field at or before `frames` (at most `KEEP` frames before it).
fn pick(q: &VecDeque<Kept>, frames: u32) -> Option<&Kept> {
	q.iter().rev().find(|e| e.0 <= frames && frames - e.0 <= KEEP as u32)
}

/// Render thread, every redraw before the particle pass: the points of the shown field `frames` (None = retail shows no level) and of
/// the kept field before it.
pub fn shown(frames: Option<u32>) {
	let Some(frames) = frames.filter(|_| feed::wanted()) else { return };
	let q = FIELDS.lock().unwrap_or_else(|e| e.into_inner());
	let Some(cur) = pick(&q, frames) else { return };
	// [b137 G] RV136 n5: every kept field of the same world up to `LOST` before the shown one, oldest first (was: only the one before),
	// so the kit hands a field the render passed over once (engine feed.rs `Feed::take`) and its one-field points still draw; the last
	// push before the shown field is the older field of the smoothing's pair.
	for e in before(&q, cur) {
		feed::push(e.0.wrapping_add(e.2), &e.1);
	}
	feed::push(cur.0.wrapping_add(cur.2), &cur.1);
}

/// The kit's lost-field reach (engine feed.rs `GAP`).
const LOST: u32 = 4;

/// The kept fields of `cur`'s world at most `LOST` fields before it, oldest first.
fn before<'a>(q: &'a VecDeque<Kept>, cur: &'a Kept) -> impl Iterator<Item = &'a Kept> + 'a {
	q.iter().filter(move |e| e.0 < cur.0 && cur.0 - e.0 <= LOST && e.2 == cur.2)
}

#[cfg(test)]
#[path = "wfx_feed_tests.rs"]
mod tests;
