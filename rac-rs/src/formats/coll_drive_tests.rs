//! Tests of `coll_drive.rs` on the synthetic floor of `coll_dent_tests`: new craters wait for the res address and are forgotten on a
//! level change, the collided list comes back only when it changed (an empty one when the table went away), RAM is untouched while
//! nothing is queued and byte for byte as before after the switch goes off; `Picture` keeps a crater that was not taken visible.

use super::*;
use crate::coll_dent::tests::{floor, prof, ram_with, TREE};

const RES: u32 = 0x1F_0000;
const Z: f32 = 8.0;

fn world() -> Vec<u8> {
	let mut ram = ram_with(&floor(Z, 0..6, 0..6, &|_, _| 7));
	ram[RES as usize..RES as usize + 4].copy_from_slice(&TREE.to_le_bytes());
	ram
}

fn pf(ds: &[Dent], x: f32, y: f32) -> f32 {
	let l: Vec<(f32, f32, f32, f32)> = ds.iter().map(|d| (d.at[0], d.at[1], d.r, d.d)).collect();
	prof(&l, x, y)
}

fn facts(active: bool, key: u32, res: Option<u32>) -> Facts {
	Facts { active, key, res, hero: None, fields_per_s: 60.0, settle_s: 4.0 }
}

fn dent() -> Dent {
	Dent { at: [10.0, 10.0, Z], r: 1.2, d: 0.3 }
}

/// Fields until the queued build lands (its field's answer).
fn until_built(d: &mut Driver, ram: &mut [u8], k: &Facts) -> Out {
	for _ in 0..=cr::DELAY + 1 {
		let o = d.field(ram, k, Vec::new(), pf);
		if matches!(o.step, Some(Step::Rebuilt { .. })) {
			return o;
		}
		assert!(o.live.is_none(), "live before the build: {o:?}");
	}
	panic!("no build within the delay");
}

#[test]
fn coll_drive_waits_for_res_then_builds_and_restores() {
	let orig = world();
	let mut ram = orig.clone();
	let mut d = Driver::default();
	// No res yet: the crater waits, RAM untouched.
	let o = d.field(&mut ram, &facts(true, 7, None), vec![dent()], pf);
	assert_eq!((o.step, o.live), (Some(Step::Idle), None));
	assert!(ram == orig, "RAM touched without a res address");
	// The res address arrives: the waiting crater is queued, applied DELAY fields later, the live list handed back once.
	let k = facts(true, 7, Some(RES));
	let o = d.field(&mut ram, &k, Vec::new(), pf);
	assert_eq!(o.step, Some(Step::Queued(1)), "{:?}", o.lines);
	assert!(o.lines.iter().any(|l| l.starts_with("Queued(1)")), "{:?}", o.lines);
	let o = until_built(&mut d, &mut ram, &k);
	assert_eq!(o.live, Some(vec![dent()]));
	assert!(o.lines.iter().any(|l| l.starts_with("Rebuilt")), "{:?}", o.lines);
	let o = d.field(&mut ram, &k, Vec::new(), pf);
	assert_eq!((o.step, o.live), (Some(Step::Kept), None));
	// Switched off: restored byte for byte, an empty list once.
	let o = d.field(&mut ram, &facts(false, 7, Some(RES)), Vec::new(), pf);
	assert_eq!((o.step, o.live), (Some(Step::Restored("off")), Some(Vec::new())));
	assert!(ram == orig, "RAM not restored");
	let o = d.field(&mut ram, &facts(false, 7, Some(RES)), vec![dent()], pf);
	assert_eq!((o.step, o.live), (Some(Step::Idle), None));
}

#[test]
fn coll_drive_forgets_waiting_craters_on_a_level_change() {
	let orig = world();
	let mut ram = orig.clone();
	let mut d = Driver::default();
	assert_eq!(d.field(&mut ram, &facts(true, 7, None), vec![dent()], pf).step, Some(Step::Idle));
	let o = d.field(&mut ram, &facts(true, 8, Some(RES)), Vec::new(), pf);
	assert_eq!((o.step, o.live), (Some(Step::Idle), None));
	// Off drops new craters too.
	assert_eq!(d.field(&mut ram, &facts(false, 8, Some(RES)), vec![dent()], pf).step, Some(Step::Idle));
	assert_eq!(d.field(&mut ram, &facts(true, 8, Some(RES)), Vec::new(), pf).step, Some(Step::Idle));
	assert!(ram == orig);
}

#[test]
fn coll_drive_picture_keeps_untaken_craters_visible() {
	let mut p = Picture::default();
	let out = |step: Step, live: Option<Vec<Dent>>| Out { step: Some(step), live, ..Out::default() };
	// First field of a level: back to the sources' own list.
	assert_eq!(p.show(7, &mut out(Step::Idle, None)), Show::Clear);
	assert_eq!(p.show(7, &mut out(Step::Kept, None)), Show::Same);
	let built = Step::Rebuilt { dents: 1, cells: 4, bytes: 64, dropped: 0 };
	assert_eq!(p.show(7, &mut out(built.clone(), Some(vec![dent()]))), Show::Set(vec![dent()]));
	assert_eq!(p.show(7, &mut out(Step::Restored("empty"), Some(Vec::new()))), Show::Clear);
	// A crater not taken: own list for the rest of the level, also when the collided list changes later.
	let mut o = out(Step::Rebuilt { dents: 1, cells: 4, bytes: 64, dropped: 1 }, Some(vec![dent()]));
	assert_eq!(p.show(7, &mut o), Show::Clear);
	assert_eq!(o.lines.len(), 1);
	assert_eq!(p.show(7, &mut out(built.clone(), Some(vec![dent(), dent()]))), Show::Same);
	assert_eq!(p.show(7, &mut out(Step::Refused("region in use"), None)), Show::Same);
	// The next level starts with the collided list again.
	assert_eq!(p.show(8, &mut out(Step::Idle, None)), Show::Clear);
	assert_eq!(p.show(8, &mut out(built, Some(vec![dent()]))), Show::Set(vec![dent()]));
	assert_eq!(p.show(8, &mut out(Step::Failed("Full region".into()), None)), Show::Clear);
}
