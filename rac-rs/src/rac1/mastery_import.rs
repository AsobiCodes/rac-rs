//! Read-only compatibility for Arsenal Mastery's original R1 namespace.
//! No save file writes. Only recognised XP counters from the just-loaded slot
//! are exposed, as f32 words indexed by retail item. Existing loader DLLs work.
use rac_engine::omni::json::{parse, Json};
use std::cell::Cell;
use std::io::Read;

const BASE: u32 = super::COMPUTED + 0x100;
type Snapshot = [u32; 26];
const EMPTY: Snapshot = [0; 26];
thread_local! { static CURRENT: Cell<Snapshot> = const { Cell::new(EMPTY) }; }

pub(super) fn read(reference: u32, out: &mut [u8]) -> bool {
	let Some(offset) = reference.checked_sub(BASE) else { return false };
	if offset % 4 != 0 || out.len() != 4 || offset / 4 >= EMPTY.len() as u32 {
		return false;
	}
	out.copy_from_slice(&CURRENT.with(|c| c.get()[(offset / 4) as usize]).to_le_bytes());
	true
}

pub(crate) fn load(slot: i32) {
	let value = read_slot(slot).unwrap_or(EMPTY);
	CURRENT.with(|c| c.set(value));
}

fn read_slot(slot: i32) -> Option<Snapshot> {
	let path = rac_engine::pcopts::player_dir().join("omni").join(format!("slot{slot}.json"));
	let mut buf = String::new();
	let max = 2 * 1024 * 1024;
	std::fs::File::open(path).ok()?.take(max + 1).read_to_string(&mut buf).ok()?;
	if buf.len() as u64 > max {
		return None;
	}
	decode(&buf, slot)
}

fn decode(text: &str, slot: i32) -> Option<Snapshot> {
	let doc = parse(text).ok()?;
	if slot < 0 || doc.get("format")?.as_num()? != 1.0 || doc.get("game")?.str()? != "rac1" || doc.get("slot")?.as_num()? != slot as f64 {
		return None;
	}
	let data = doc.get("mods")?.get("arsenal-mastery")?.get("data")?;
	let format = match data.get("format") {
		None => 0.0,
		Some(v) => v.as_num()?,
	};
	let xp = match format {
		0.0 => data.get("xp").unwrap_or(data),
		1.0 | 2.0 => data.get("xp")?,
		_ => return None,
	};
	let mut out = EMPTY;
	out[0] = 0x414d0000u32.checked_add(slot as u32)?;
	for (idx, key) in [
		(8, "wrench"), (9, "suck_cannon"), (10, "bomb_glove"), (11, "devastator"),
		(13, "visibomb"), (14, "taunter"), (15, "blaster"), (16, "pyrocitor"),
		(17, "mine_glove"), (18, "walloper"), (19, "tesla_claw"), (20, "glove_of_doom"),
		(21, "morph_o_ray"), (23, "ryno"), (24, "drone_device"), (25, "decoy"),
	] {
		let Some(n) = xp.get(key).and_then(Json::as_num) else { continue };
		if n.is_finite() && n > 0.0 {
			let value = if format < 2.0 { from_grades(n, idx) } else { n };
			out[idx] = (value.min(10_000_000.0) as f32).to_bits();
		}
	}
	Some(out)
}

// The original v1 -> v2 grade conversion, including per-item scaling.
fn from_grades(n: f64, idx: usize) -> f64 {
	let old = [0., 100., 300., 700., 1500.];
	let new = [0., 750., 2250., 5000., 10000.];
	let scale = match idx {
		11 | 13 | 17..=19 => 0.75,
		20..=25 => 0.5,
		_ => 1.,
	};
	for i in 1..old.len() {
		if n < old[i] {
			let t = (n - old[i - 1]) / (old[i] - old[i - 1]);
			return scale * (new[i - 1] + t * (new[i] - new[i - 1]));
		}
	}
	scale * new[4]
}

#[test]
fn mastery149_slot_isolation() {
	let t = r#"{"format":1,"game":"rac1","slot":4,"mods":{"arsenal-mastery":{"data":{"format":2,"xp":{"ryno":1500,"wrench":123.5,"blaster":-1}}}}}"#;
	let s = decode(t, 4).unwrap();
	assert_eq!(s[0], 0x414d0004);
	assert_eq!(f32::from_bits(s[8]), 123.5);
	assert_eq!(s[15], 0);
	assert_eq!(f32::from_bits(s[23]), 1500.);
	assert_eq!(from_grades(1500., 23), 5000.);
	assert_eq!(from_grades(200., 15), 1500.);
	assert!(decode(t, 3).is_none());
	assert!(decode(&t.replace("rac1", "rac2"), 4).is_none());
	assert!(decode(&t.replace("arsenal-mastery", "arsenal-mastery-2016"), 4).is_none());
	assert!(decode("{}", 4).is_none());
}
