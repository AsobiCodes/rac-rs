//! [PC] [b133 WD2] The Walloper's Enhanced look (engine wfx kit, `look_wave`): each retail swing ribbon as a smooth swoosh (sharp
//! leading edge, speed lines, glow band) through a curve over its 5 points, a spark flick where a swing starts and a burst star +
//! sparks + expanding ring where it ends, and the glove's charge flash as a glow with a light. Drawn OVER the retail ribbons and flash
//! (queue-B quads: nothing taken out).
//! Facts [C]: ten ribbon channels of 5 points, live while the channel's i16 count != 0, alpha = channel alpha x the intensity word;
//! the glove flash at moby +0x10 + moby +0xd0 x push, alpha = the flash colour's alpha x the second intensity (retail/queue_b.rs
//! `walloper`, read by `queue_b/wfx_pts2.rs`). [I] Point 0 of a ribbon is its leading end; a swing ends where its ribbon stops (the
//! hit). [?] The victims' own spark burst (FUN_00236820, pool types 5 / 9) is not followed (type 5 is the Fire option's; type 9 is
//! shared with crates). The warm tint is ours (the retail ribbon colours are not read).
//! Point tags 0x6a..0x6c.

use crate::retail::queue_b::wfx_pts2::Wallop;
use crate::wfx_feed::Field;
use rac_engine::viewer::wfx::feed::WfxPoint;
use rac_engine::viewer::wfx::look_wave::{self, WaveTint};
use rac_engine::viewer::wfx::rows::{Src, WfxRow};
use std::sync::OnceLock;

pub const TAG_SWOOSH: u8 = 0x6a;
pub const TAG_HEAD: u8 = 0x6b;
pub const TAG_GLOVE: u8 = 0x6c;

const TINT: WaveTint = WaveTint { core: [1.0, 0.85, 0.6], glow: [1.0, 0.55, 0.2], spark: [1.0, 0.8, 0.45] };

/// Smoothing steps per ribbon span.
const PER: u32 = 3;

/// The rows (built once; knob prefixes `wallop*`).
pub fn rows() -> &'static [WfxRow] {
	static ROWS: OnceLock<Vec<WfxRow>> = OnceLock::new();
	ROWS.get_or_init(|| {
		let row = |tag, look| WfxRow { src: Src::Point(tag), look, hide: false };
		vec![
			row(TAG_SWOOSH, look_wave::swoosh("wallop", "walloper swoosh", TINT, 0.3)),
			row(TAG_HEAD, look_wave::impact("wallopi", "walloper hit", TINT)),
			row(TAG_GLOVE, look_wave::glow("wallopg", "walloper glove", TINT, 0.8)),
		]
	})
}

/// The points of the Walloper `w` (pure: the tests feed it).
pub fn wallop_points(w: &Wallop, out: &mut Vec<WfxPoint>) {
	for (ch, pts, a) in &w.ribbons {
		let ch = *ch as u32;
		let s = look_wave::smooth(pts, PER);
		out.extend(look_wave::spans(&s).enumerate().map(|(k, (p, e))| WfxPoint { tag: TAG_SWOOSH, id: ch * 16 + k as u32, pos: p, to: Some(e), rgb: Some([*a; 3]), normal: None }));
		if let Some(&head) = pts.first() {
			out.push(WfxPoint { tag: TAG_HEAD, id: ch, pos: head, to: None, rgb: Some([1.0; 3]), normal: None });
		}
	}
	if let Some((pos, a)) = w.flash {
		out.push(WfxPoint { tag: TAG_GLOVE, id: 0, pos, to: None, rgb: Some([a; 3]), normal: None });
	}
}

/// wfx_feed.rs `gather`: the Walloper's swings of the field.
pub fn points(_f: &Field<'_>, out: &mut Vec<WfxPoint>) {
	if let Some(w) = crate::retail::queue_b::wfx_pts2::caps().wallop {
		wallop_points(&w, out);
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use rac_engine::viewer::wfx::rows::find_point;

	#[test]
	fn walloper_rows_name_every_tag() {
		for t in [TAG_SWOOSH, TAG_HEAD, TAG_GLOVE] {
			assert!(find_point(rows(), t).is_some(), "tag {t:#x}");
		}
		assert!(rows().iter().all(|w| !w.hide && matches!(w.src, Src::Point(0x60..=0x6f))));
	}

	#[test]
	fn a_swing_makes_a_smooth_swoosh_a_head_and_the_glove_glow() {
		let pts: Vec<[f32; 3]> = (0..5).map(|i| [i as f32 * 0.3, (i as f32 * 0.5).sin(), 1.0]).collect();
		let w = Wallop { ribbons: vec![(4, pts.clone(), 0.5)], flash: Some(([0.0, 0.0, 1.2], 0.8)) };
		let mut out = Vec::new();
		wallop_points(&w, &mut out);
		let sw: Vec<_> = out.iter().filter(|p| p.tag == TAG_SWOOSH).collect();
		assert_eq!(sw.len(), 4 * PER as usize);
		assert!(sw.windows(2).all(|x| x[0].to == Some(x[1].pos)), "joined");
		assert!(sw.iter().all(|p| p.id / 16 == 4 && p.rgb == Some([0.5; 3])));
		let head: Vec<_> = out.iter().filter(|p| p.tag == TAG_HEAD).collect();
		assert_eq!((head.len(), head[0].pos, head[0].id), (1, pts[0], 4));
		assert_eq!(out.iter().filter(|p| p.tag == TAG_GLOVE).map(|p| p.rgb).collect::<Vec<_>>(), vec![Some([0.8; 3])]);
		let mut none = Vec::new();
		wallop_points(&Wallop { ribbons: vec![], flash: None }, &mut none);
		assert!(none.is_empty());
	}
}
