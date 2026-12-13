//! [PC] [b133 WD] The Blaster's Enhanced look (engine wfx kit, `look_arc::plasma_bolt`): each bolt a tapering plasma streak with a
//! churning plasma head and a light that rides it, a muzzle flare + glints when it appears, an impact flare, sparks, a plasma puff and
//! a light where it ends. Drawn over the retail bolt (nothing retail is taken out).
//! Facts [C]: the bolt = moby class 305 (no model; one class-305 moby per bolt, weapon_lights.rs), its place = moby +0x10 (`Field::bolts`, read by retail/fx_queue.rs `bolt_mobys`: the feed's
//! moby list); the retail bolt and its light are warm orange-yellow (weapon_lights.rs row colour 1.0 0.72 0.28). Gold byte = 0x13e520 +
//! item id 15 = 0x13e52f [I: the `.gold` row of omni_weapons.md, the Blaster's own byte not read in a run]; [?] the gold Blaster's
//! colour is not read: gold = a whiter, bigger bolt.
//! Point tags 0x76 / 0x77 (wfx_feed.rs: 0x40..0x5f are wfx_explosives.rs's).

use crate::wfx_feed::Field;
use rac_engine::viewer::wfx::feed::WfxPoint;
use rac_engine::viewer::wfx::look_arc::{self, ArcTint};
use rac_engine::viewer::wfx::rows::{Src, WfxRow};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

pub const BLASTER_SHOT: u32 = 305;
pub const TAG_BOLT: u8 = 0x76;
pub const TAG_BOLT_GOLD: u8 = 0x77;
const GOLD_ITEM: u32 = 15;

const WARM: ArcTint = ArcTint { core: [1.0, 0.95, 0.78], glow: [1.0, 0.62, 0.18], spark: [1.0, 0.78, 0.35] };
const GOLDEN: ArcTint = ArcTint { core: [1.0, 1.0, 0.92], glow: [1.0, 0.84, 0.3], spark: [1.0, 0.92, 0.55] };

/// The rows (built once; every look number is a `RAC_TUNE` knob `blaster_*` / `gblaster_*`).
pub fn rows() -> &'static [WfxRow] {
	static ROWS: OnceLock<Vec<WfxRow>> = OnceLock::new();
	ROWS.get_or_init(|| {
		vec![
			WfxRow { src: Src::Point(TAG_BOLT), look: look_arc::plasma_bolt("blaster", "blaster bolt", WARM), hide: false },
			WfxRow { src: Src::Point(TAG_BOLT_GOLD), look: look_arc::plasma_bolt("gblaster", "gold blaster bolt", GOLDEN), hide: false },
		]
	})
}

/// The tail of a bolt at `head` first seen at `birth`: `len` m back along its flight (never behind its birth); None while it has not moved.
pub fn tail(birth: [f32; 3], head: [f32; 3], len: f32) -> Option<[f32; 3]> {
	let d: [f32; 3] = std::array::from_fn(|k| head[k] - birth[k]);
	let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
	(l > 0.05).then(|| {
		let s = len.min(l) / l;
		std::array::from_fn(|k| head[k] - d[k] * s)
	})
}

/// Where each live bolt (moby address) was first seen.
static BIRTH: Mutex<Option<HashMap<u32, [f32; 3]>>> = Mutex::new(None);

/// The bolts among `mobys` (class, address, place) with their tails; `birth` keeps the first place per address.
pub fn bolt_points(mobys: &[(u32, u32, [f32; 3])], gold: bool, len: f32, birth: &mut HashMap<u32, [f32; 3]>, out: &mut Vec<WfxPoint>) {
	let tag = if gold { TAG_BOLT_GOLD } else { TAG_BOLT };
	let mut live = Vec::new();
	for &(class, a, pos) in mobys {
		if class != BLASTER_SHOT || !pos.iter().all(|x| x.is_finite() && x.abs() < 1.0e6) {
			continue;
		}
		let b = *birth.entry(a).or_insert(pos);
		live.push(a);
		out.push(WfxPoint { tag, id: a >> 8, pos, to: tail(b, pos, len), rgb: None, normal: None });
	}
	birth.retain(|k, _| live.contains(k));
}

/// wfx_feed.rs `gather`: the field's Blaster bolts.
pub fn points(f: &Field<'_>, out: &mut Vec<WfxPoint>) {
	let mut g = BIRTH.lock().unwrap_or_else(|e| e.into_inner());
	let birth = g.get_or_insert_with(HashMap::new);
	if f.bolts.is_empty() {
		birth.clear();
		return;
	}
	let len = rac_engine::devtune::f32("blaster_len", 1.8);
	bolt_points(f.bolts, f.gold(GOLD_ITEM), len, birth, out);
}

#[cfg(test)]
mod tests {
	use super::*;
	use rac_engine::viewer::wfx::rows::find_point;

	#[test]
	fn blaster_rows_and_tags() {
		let r = rows();
		assert!(find_point(r, TAG_BOLT).is_some() && find_point(r, TAG_BOLT_GOLD).is_some());
		assert!(r.iter().all(|w| !w.hide && matches!(w.src, Src::Point(0x70..=0x7f))));
	}

	#[test]
	fn bolts_get_a_tail_that_grows_and_dead_bolts_are_forgotten() {
		let mut birth = HashMap::new();
		let mut out = Vec::new();
		bolt_points(&[(305, 0x40_0100, [0.0; 3]), (153, 0x40_0200, [9.0; 3])], false, 2.0, &mut birth, &mut out);
		assert_eq!(out.len(), 1, "only class 305");
		assert_eq!((out[0].tag, out[0].id, out[0].to), (TAG_BOLT, 0x4001, None), "not moved yet: no tail");
		out.clear();
		bolt_points(&[(305, 0x40_0100, [5.0, 0.0, 0.0])], true, 2.0, &mut birth, &mut out);
		assert_eq!((out[0].tag, out[0].to), (TAG_BOLT_GOLD, Some([3.0, 0.0, 0.0])));
		out.clear();
		bolt_points(&[], false, 2.0, &mut birth, &mut out);
		assert!(birth.is_empty() && out.is_empty());
	}

	#[test]
	fn the_tail_never_reaches_behind_the_birth() {
		assert_eq!(tail([0.0; 3], [1.0, 0.0, 0.0], 3.0), Some([0.0; 3]));
		assert_eq!(tail([0.0; 3], [0.01, 0.0, 0.0], 3.0), None);
	}
}
