//! [PC] Snow & sand frame facts (build 88, b88\D\DESIGN.md sections 3..5): what the game packs hand the engine's ground effect
//! (viewer\groundfx) besides the hero, from whichever thread reads them (R&C1 frame upload, R&C2 host frame, a game-thread source).
//! `publish` replaces the per-frame lists (objects that clear the snow layer, other walkers, the sand craters to show); `stamp` queues
//! one-shot marks (slides, melt, blast pits in snow). The renderer takes them at its next field step (`take`). Game-neutral: positions are
//! world metres, z up. Nothing here touches game RAM; with Snow & sand Off the renderer never reads them (the lists stay small: capped).
use crate::ground_crater::Crater;
use crate::ground_rows::GroundKind;
use std::sync::Mutex;

/// The most objects that clear the snow layer per frame.
pub const MAX_CLEAR: usize = 256;
/// The most other walkers per frame.
pub const MAX_WALKERS: usize = 32;
/// The most queued stamps between two field steps (the oldest go).
pub const MAX_STAMPS: usize = 256;
/// [b89] The most queued blast bursts between two field steps (the oldest go).
pub const MAX_BURSTS: usize = 16;

/// [b89] A blast that hit listed ground (ground_src.rs `field`): the renderer throws its snow or sand (groundfx burst.rs). `at` = the
/// ground point under the blast, `r` = the crater / pit radius (m, `cratersize` applied), `kind` = the ground it hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Burst {
	pub at: [f32; 3],
	pub r: f32,
	pub kind: GroundKind,
}

/// An object standing in the snow (crate, bolt, ammo, vendor, door, pickup): the raised layer is lowered to nothing inside `r` with a
/// 0.4 m taper outside, so nothing the player needs is buried. `at` = its base.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clear {
	pub at: [f32; 3],
	pub r: f32,
}

/// A walker other than the hero (enemy, NPC) on listed ground: its feet carve prints / a trench like the hero's (DESIGN.md section 5).
/// `vel` = metres per game field (the stride direction), `r` = its body radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walker {
	pub at: [f32; 3],
	pub vel: [f32; 3],
	pub r: f32,
}

/// A one-shot mark into the deformation field: an ellipse (half axes `half` m, long axis along `heading` radians from +x) at `at`,
/// soft over `soft` m at its edge, with a rim ring of `rim_w` m outside it. `value` = (R carve, G melt, B compaction, A rim), 0..1;
/// each channel keeps the larger of the old and the new value (a mark never undoes another). [b89] `bowl` > 0: inside the mark the
/// value follows a bowl, min(1, bowl x (1 - s^2)) with s = the distance to the mark's path over its half width (a blast pit: full at
/// the centre, a smooth wall up to the rim), instead of the flat inside with a `soft` edge (0 = the flat mark).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stamp {
	pub at: [f32; 3],
	pub half: [f32; 2],
	pub heading: f32,
	pub soft: f32,
	pub rim_w: f32,
	pub value: [f32; 4],
	pub bowl: f32,
}

impl Stamp {
	/// A round mark of radius `r`.
	pub fn disc(at: [f32; 3], r: f32, value: [f32; 4]) -> Stamp {
		Stamp { at, half: [r, r], heading: 0.0, soft: (r * 0.25).max(0.02), rim_w: 0.0, value, bowl: 0.0 }
	}

	/// [b89] A round bowl of radius `r` (`gain` = `bowl`) with a rim ring of `rim_w` m outside it.
	pub fn bowl(at: [f32; 3], r: f32, rim_w: f32, gain: f32, value: [f32; 4]) -> Stamp {
		Stamp { at, half: [r, r], heading: 0.0, soft: (r * 0.25).max(0.02), rim_w, value, bowl: gain.max(0.0) }
	}

	/// The square (x0, y0, x1, y1) the stamp can change.
	pub fn reach(&self) -> [f32; 4] {
		let e = self.half[0].max(self.half[1]) + self.rim_w;
		[self.at[0] - e, self.at[1] - e, self.at[0] + e, self.at[1] + e]
	}
}

/// One frame's lists.
#[derive(Clone, Debug, Default)]
pub struct Facts {
	pub clear: Vec<Clear>,
	pub walkers: Vec<Walker>,
	/// The sand craters to show (the collision table's + visual-only ones), at most `ground_crater::MAX_VISUAL` are drawn.
	pub craters: Vec<Crater>,
}

struct Feed {
	facts: Facts,
	stamps: Vec<Stamp>,
	bursts: Vec<Burst>,
	/// Bumped by every `publish` (the renderer rebuilds its clear map / crater mesh only on a change).
	serial: u64,
	/// [b103] R51: the hero's body radius in the snow (m; 0 = the hero alone), `set_hero_r`.
	hero_r: f32,
}

static FEED: Mutex<Feed> = Mutex::new(Feed { facts: Facts { clear: Vec::new(), walkers: Vec::new(), craters: Vec::new() }, stamps: Vec::new(), bursts: Vec::new(), serial: 0, hero_r: 0.0 });

/// The pack's lists for this frame (replaces the last ones; over-long lists are cut to their caps).
pub fn publish(mut f: Facts) {
	f.clear.truncate(MAX_CLEAR);
	f.walkers.truncate(MAX_WALKERS);
	f.craters.truncate(crate::ground_crater::MAX_VISUAL);
	let Ok(mut g) = FEED.lock() else { return };
	if g.facts.clear != f.clear || g.facts.walkers != f.walkers || g.facts.craters != f.craters {
		g.serial = g.serial.wrapping_add(1);
	}
	g.facts = f;
}

/// Queues a one-shot mark (taken at the renderer's next field step).
pub fn stamp(s: Stamp) {
	let Ok(mut g) = FEED.lock() else { return };
	if g.stamps.len() >= MAX_STAMPS {
		g.stamps.remove(0);
	}
	g.stamps.push(s);
}

/// [b89] Queues a blast burst (taken at the renderer's next field step, `take_bursts`).
pub fn burst(b: Burst) {
	let Ok(mut g) = FEED.lock() else { return };
	if g.bursts.len() >= MAX_BURSTS {
		g.bursts.remove(0);
	}
	g.bursts.push(b);
}

/// [b89] The queued blast bursts (drained into `out`).
pub fn take_bursts(out: &mut Vec<Burst>) {
	if let Ok(mut g) = FEED.lock() {
		out.append(&mut g.bursts);
	}
}

/// The renderer's read: the current lists (copied), their serial, and the queued stamps (drained into `stamps`).
pub fn take(stamps: &mut Vec<Stamp>) -> (Facts, u64) {
	let Ok(mut g) = FEED.lock() else { return (Facts::default(), 0) };
	stamps.append(&mut g.stamps);
	(g.facts.clone(), g.serial)
}

/// [b103] R51: the pack's body radius around the hero this field (the R&C2 Shield Charger bubble, m; 0 = none): the hero's trench
/// is that wide (deform.rs `trench_r`). Kept until the next call or `clear`.
pub fn set_hero_r(r: f32) {
	if let Ok(mut g) = FEED.lock() {
		g.hero_r = if r.is_finite() { r.clamp(0.0, 3.0) } else { 0.0 };
	}
}

/// [b103] R51: the last `set_hero_r` value (0 = the hero alone).
pub fn hero_r() -> f32 {
	FEED.lock().map_or(0.0, |g| g.hero_r)
}

/// Drops everything (a new scene, Off).
pub fn clear() {
	if let Ok(mut g) = FEED.lock() {
		g.facts = Facts::default();
		g.stamps.clear();
		g.bursts.clear();
		g.hero_r = 0.0;
		g.serial = g.serial.wrapping_add(1);
	}
}

/// [b96] n2: every test that writes the process-global FEED takes this lock (the guard is held for the whole test).
#[cfg(test)]
pub(crate) fn test_lock() -> std::sync::MutexGuard<'static, ()> {
	static LOCK: Mutex<()> = Mutex::new(());
	LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn publish_caps_and_take_drains_the_stamps() {
		let _lock = test_lock();
		clear();
		publish(Facts { clear: vec![Clear { at: [0.0; 3], r: 1.0 }; 300], ..Facts::default() });
		for i in 0..(MAX_STAMPS + 5) {
			stamp(Stamp::disc([i as f32, 0.0, 0.0], 0.5, [1.0, 0.0, 0.0, 0.0]));
		}
		let mut s = Vec::new();
		let (f, serial) = take(&mut s);
		assert_eq!(f.clear.len(), MAX_CLEAR);
		assert_eq!(s.len(), MAX_STAMPS);
		assert_eq!(s[0].at[0], 5.0, "the oldest went");
		let mut s2 = Vec::new();
		let (_, serial2) = take(&mut s2);
		assert!(s2.is_empty() && serial2 == serial, "drained; same lists = same serial");
		assert_eq!(Stamp::disc([1.0, 2.0, 0.0], 0.5, [0.0; 4]).reach(), [0.5, 1.5, 1.5, 2.5]);
		assert_eq!(Stamp::bowl([1.0, 2.0, 0.0], 0.5, 0.2, 1.2, [0.0; 4]).reach(), [0.3, 1.3, 1.7, 2.7]);
		let mut b = Vec::new();
		for i in 0..(MAX_BURSTS + 2) {
			burst(Burst { at: [i as f32, 0.0, 0.0], r: 1.0, kind: GroundKind::Snow });
		}
		take_bursts(&mut b);
		assert_eq!((b.len(), b[0].at[0]), (MAX_BURSTS, 2.0), "capped, the oldest went");
		take_bursts(&mut b);
		assert_eq!(b.len(), MAX_BURSTS, "drained");
		set_hero_r(1.1);
		assert_eq!(hero_r(), 1.1);
		set_hero_r(f32::NAN);
		assert_eq!(hero_r(), 0.0);
		set_hero_r(9.0);
		clear();
		assert_eq!(hero_r(), 0.0, "a new scene drops the bubble");
	}
}
