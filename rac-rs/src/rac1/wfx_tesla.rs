//! [PC] [b133 WD] The Tesla Claw's Enhanced look (engine wfx kit, `look_arc`): the beam's main strand as a crawling, flickering
//! electric arc with forks, re-jittered every field, and a crackling contact glow at its far end. Drawn OVER the retail beam (the
//! retail ribbons are queue-B quads, not pool sprites: nothing is taken out).
//! Facts [C]: the strand = ribbon 1 of the Tesla draw (retail/queue_b.rs `tesla`, read by `queue_b/wfx_pts.rs`); the beam shows blue
//! (about (80, 80, 170) added, weapon_lights.rs); gold byte = 0x13e520 + item id 19 = 0x13e533 (omni_weapons.md `.gold`). [?] The gold
//! Tesla's own colour is not read: gold = a warmer white-gold arc.
//! Point tags 0x70..0x75 (wfx_feed.rs: 0x40..0x5f are wfx_explosives.rs's).

use crate::wfx_feed::Field;
use rac_engine::viewer::wfx::feed::WfxPoint;
use rac_engine::viewer::wfx::look_arc::{self, ArcTint};
use rac_engine::viewer::wfx::rows::{Src, WfxRow};
use std::sync::OnceLock;

pub const TAG_ARC: u8 = 0x70;
pub const TAG_FORK: u8 = 0x71;
pub const TAG_HIT: u8 = 0x72;
pub const TAG_ARC_GOLD: u8 = 0x73;
pub const TAG_FORK_GOLD: u8 = 0x74;
pub const TAG_HIT_GOLD: u8 = 0x75;

/// The gold flag byte of item 19 (`Field::gold` maps the address through `disc::va`).
const GOLD_ITEM: u32 = 19;

const BLUE: ArcTint = ArcTint { core: [0.85, 0.9, 1.0], glow: [0.4, 0.48, 1.0], spark: [0.7, 0.8, 1.0] };
const GOLDEN: ArcTint = ArcTint { core: [1.0, 0.97, 0.85], glow: [1.0, 0.72, 0.25], spark: [1.0, 0.85, 0.45] };

/// Each strand span is split into this many jagged spans; sideways jitter as a share of the span.
const PER: u32 = 2;
const SWAY: f32 = 0.16;
/// Forks per beam and their reach (m).
const FORKS: u32 = 3;
const FORK_REACH: f32 = 0.9;
/// A new contact crackle every this many fields.
const CRACKLE: u32 = 5;

/// The rows (built once; every look number is a `RAC_TUNE` knob `tesla_*` / `gtesla_*`).
pub fn rows() -> &'static [WfxRow] {
	static ROWS: OnceLock<Vec<WfxRow>> = OnceLock::new();
	ROWS.get_or_init(|| {
		let row = |tag, look| WfxRow { src: Src::Point(tag), look, hide: false };
		vec![
			row(TAG_ARC, look_arc::arc("tesla", "tesla arc", BLUE)),
			row(TAG_FORK, look_arc::fork("tesla", "tesla fork", BLUE)),
			row(TAG_HIT, look_arc::arc_hit("tesla", "tesla contact", BLUE)),
			row(TAG_ARC_GOLD, look_arc::arc("gtesla", "gold tesla arc", GOLDEN)),
			row(TAG_FORK_GOLD, look_arc::fork("gtesla", "gold tesla fork", GOLDEN)),
			row(TAG_HIT_GOLD, look_arc::arc_hit("gtesla", "gold tesla contact", GOLDEN)),
		]
	})
}

/// The points of the beams' `strands` of field `frames` (pure: the tests feed it).
pub fn strand_points(strands: &[Vec<[f32; 3]>], frames: u32, gold: bool, out: &mut Vec<WfxPoint>) {
	let (arc, fork, hit) = if gold { (TAG_ARC_GOLD, TAG_FORK_GOLD, TAG_HIT_GOLD) } else { (TAG_ARC, TAG_FORK, TAG_HIT) };
	let mut spans = Vec::new();
	let mut extra = Vec::new();
	for (b, strand) in strands.iter().enumerate().take(4) {
		let b = b as u32;
		let seed = frames.wrapping_mul(0x2545_f491) ^ b.wrapping_mul(0x9e37_79b9);
		spans.clear();
		extra.clear();
		look_arc::jag_path(strand, PER, SWAY, seed, &mut spans);
		look_arc::forks(&spans, FORKS, FORK_REACH, seed ^ 0xf0f0, &mut extra);
		let pt = |tag, id, (a, e): ([f32; 3], [f32; 3])| WfxPoint { tag, id, pos: a, to: Some(e), rgb: None, normal: None };
		out.extend(spans.iter().take(48).enumerate().map(|(k, &s)| pt(arc, b * 128 + k as u32, s)));
		out.extend(extra.iter().take(16).enumerate().map(|(k, &s)| pt(fork, b * 128 + 64 + k as u32, s)));
		if let Some(&end) = strand.last() {
			out.push(WfxPoint { tag: hit, id: b << 24 | frames / CRACKLE, pos: end, to: None, rgb: None, normal: None });
		}
	}
}

/// wfx_feed.rs `gather`: the live Tesla beams of the field.
pub fn points(f: &Field<'_>, out: &mut Vec<WfxPoint>) {
	let strands = crate::retail::queue_b::tesla_strands();
	if strands.is_empty() {
		return;
	}
	strand_points(&strands, f.frames, f.gold(GOLD_ITEM), out);
}

#[cfg(test)]
mod tests {
	use super::*;
	use rac_engine::viewer::wfx::rows::find_point;

	#[test]
	fn tesla_rows_name_every_tag_and_hide_nothing() {
		let r = rows();
		for t in [TAG_ARC, TAG_FORK, TAG_HIT, TAG_ARC_GOLD, TAG_FORK_GOLD, TAG_HIT_GOLD] {
			assert!(find_point(r, t).is_some(), "tag {t:#x}");
		}
		assert!(r.iter().all(|w| !w.hide));
		assert!(r.iter().all(|w| matches!(w.src, Src::Point(0x70..=0x7f))), "WD's tag range");
	}

	#[test]
	fn a_strand_becomes_joined_spans_forks_and_one_contact() {
		let strand = vec![[0.0, 0.0, 1.0], [2.0, 0.0, 1.0], [4.0, 0.0, 1.0], [6.0, 0.5, 1.0]];
		let mut out = Vec::new();
		strand_points(&[strand.clone()], 100, false, &mut out);
		let arcs: Vec<_> = out.iter().filter(|p| p.tag == TAG_ARC).collect();
		assert_eq!(arcs.len(), 3 * PER as usize);
		assert_eq!(arcs[0].pos, strand[0]);
		assert_eq!(arcs.last().unwrap().to, Some(strand[3]), "the arc ends on the strand's end");
		assert!(arcs.windows(2).all(|w| w[0].to == Some(w[1].pos)), "joined");
		assert_eq!(out.iter().filter(|p| p.tag == TAG_FORK).count(), 2 * FORKS as usize);
		let hits: Vec<_> = out.iter().filter(|p| p.tag == TAG_HIT).collect();
		assert_eq!((hits.len(), hits[0].pos), (1, strand[3]));
		// ids are stable within a field (smoothing pairs spans) and the contact gets a new id every CRACKLE fields
		let mut again = Vec::new();
		strand_points(&[strand.clone()], 101, false, &mut again);
		assert_eq!(again.iter().map(|p| p.id).collect::<Vec<_>>(), out.iter().map(|p| p.id).collect::<Vec<_>>());
		assert_ne!(again[1].pos, out[1].pos, "a new field = a new jitter");
		let mut later = Vec::new();
		strand_points(&[strand], 100 + CRACKLE, true, &mut later);
		assert!(later.iter().all(|p| p.tag >= TAG_ARC_GOLD), "gold tags");
		assert_ne!(later.iter().find(|p| p.tag == TAG_HIT_GOLD).unwrap().id, hits[0].id);
	}

	#[test]
	fn no_strand_no_points() {
		let mut out = Vec::new();
		strand_points(&[], 5, false, &mut out);
		assert!(out.is_empty());
	}
}
