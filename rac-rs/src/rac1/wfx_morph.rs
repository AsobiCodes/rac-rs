//! [PC] [b133 WD2] The Morph-o-Ray's Enhanced look (engine wfx kit, `look_wave`): the beam's two retail centre paths as twisted
//! double strands scrolling down the ray (smoothed through their 12 points), the retail ring tube as thin glowing rings, a twinkle
//! burst on each live end sparkle a few times a second, and a muzzle glow with a light. Drawn OVER the retail beam (queue-B quads).
//! Facts [C]: two 12-point paths, rings 1..=11 of 20 vertices (ring 11 = the faded mouth), three end sparkle slots with a live flag,
//! the muzzle glow centre, the tube colour gold ? gp-0x5518 : gp-0x551c (gold byte 0x13e535) (retail/queue_b.rs `morph`, read by
//! `queue_b/wfx_pts2.rs`). The look takes the retail tube colour, so the gold Morph-o-Ray changes colour by itself.
//! Point tags 0x64..0x67.

use crate::retail::queue_b::wfx_pts2::Morph;
use crate::wfx_feed::Field;
use rac_engine::viewer::wfx::feed::WfxPoint;
use rac_engine::viewer::wfx::look_wave::{self, WaveTint};
use rac_engine::viewer::wfx::rows::{Src, WfxRow};
use std::sync::OnceLock;

pub const TAG_HELIX: u8 = 0x64;
pub const TAG_RING: u8 = 0x65;
pub const TAG_SPARKLE: u8 = 0x66;
pub const TAG_MUZZLE: u8 = 0x67;

/// White-ish: the retail colour (per point) gives the hue.
const TINT: WaveTint = WaveTint { core: [1.0, 1.0, 1.0], glow: [0.9, 0.9, 0.9], spark: [1.0, 1.0, 1.0] };

/// Smoothing steps per path span; a new sparkle burst every this many fields.
const PER: u32 = 2;
const TWINKLE: u32 = 5;

/// The rows (built once; knob prefixes `morph*`).
pub fn rows() -> &'static [WfxRow] {
	static ROWS: OnceLock<Vec<WfxRow>> = OnceLock::new();
	ROWS.get_or_init(|| {
		let row = |tag, look| WfxRow { src: Src::Point(tag), look, hide: false };
		vec![
			row(TAG_HELIX, look_wave::helix("morph", "morph-o-ray ray", TINT, 0.22)),
			row(TAG_RING, look_wave::ring("morphr", "morph-o-ray ring", TINT, [0.18, 0.04])),
			row(TAG_SPARKLE, look_wave::sparkle("morphs", "morph-o-ray sparkle", TINT)),
			row(TAG_MUZZLE, look_wave::glow("morphm", "morph-o-ray muzzle", TINT, 0.7)),
		]
	})
}

/// The retail colour with its brightest channel at 1 (a dark or missing colour = white).
fn hue(rgb: [f32; 3]) -> [f32; 3] {
	let m = rgb.iter().cloned().fold(0.0f32, f32::max);
	if m <= 1e-4 { [1.0; 3] } else { rgb.map(|c| c / m) }
}

/// The points of the beam `b` at field `frames` (pure: the tests feed it).
pub fn beam_points(b: &Morph, frames: u32, out: &mut Vec<WfxPoint>) {
	let h = hue(b.rgb);
	let pt = |tag, id, (a, e): ([f32; 3], [f32; 3]), k: f32| WfxPoint { tag, id, pos: a, to: Some(e), rgb: Some(h.map(|c| c * k)), normal: None };
	for (p, path) in b.paths.iter().enumerate() {
		let s = look_wave::smooth(path, PER);
		out.extend(look_wave::spans(&s).take(63).enumerate().map(|(k, sp)| pt(TAG_HELIX, (p * 64 + k) as u32, sp, 1.0)));
	}
	let n = b.rings.len();
	for (i, r) in b.rings.iter().enumerate() {
		let k = if i + 1 == n { 0.2 } else { 0.6 };
		for j in 0..10 {
			out.push(pt(TAG_RING, (128 + i * 16 + j) as u32, (r[2 * j], r[(2 * j + 2) % 20]), k));
		}
	}
	for &(slot, pos) in &b.ends {
		out.push(WfxPoint { tag: TAG_SPARKLE, id: (slot as u32) << 24 | frames / TWINKLE, pos, to: None, rgb: Some(h), normal: None });
	}
	if let Some(pos) = b.muzzle {
		out.push(WfxPoint { tag: TAG_MUZZLE, id: 0, pos, to: None, rgb: Some(h), normal: None });
	}
}

/// wfx_feed.rs `gather`: the live Morph-o-Ray beam of the field.
pub fn points(f: &Field<'_>, out: &mut Vec<WfxPoint>) {
	if let Some(b) = crate::retail::queue_b::wfx_pts2::caps().morph {
		beam_points(&b, f.frames, out);
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use rac_engine::viewer::wfx::rows::find_point;

	fn beam() -> Morph {
		let path = |y: f32| (0..12).map(|i| [i as f32, y, 1.0]).collect::<Vec<_>>();
		let rings = (1..12)
			.map(|i| std::array::from_fn(|j| {
				let a = j as f32 / 20.0 * std::f32::consts::TAU;
				[i as f32, 0.3 * a.cos(), 1.0 + 0.3 * a.sin()]
			}))
			.collect();
		Morph { paths: [path(0.1), path(-0.1)], rings, rgb: [0.5, 0.25, 0.5], ends: vec![(0, [11.0, 0.0, 1.0]), (2, [11.0, 0.2, 1.0])], muzzle: Some([0.0, 0.0, 1.0]) }
	}

	#[test]
	fn morph_rows_name_every_tag() {
		for t in [TAG_HELIX, TAG_RING, TAG_SPARKLE, TAG_MUZZLE] {
			assert!(find_point(rows(), t).is_some(), "tag {t:#x}");
		}
		assert!(rows().iter().all(|w| !w.hide && matches!(w.src, Src::Point(0x60..=0x6f))));
	}

	#[test]
	fn a_beam_makes_two_smooth_rays_eleven_rings_sparkles_and_a_muzzle() {
		let mut out = Vec::new();
		beam_points(&beam(), 50, &mut out);
		let ray: Vec<_> = out.iter().filter(|p| p.tag == TAG_HELIX && p.id < 64).collect();
		assert_eq!(ray.len(), 11 * PER as usize);
		assert!(ray.windows(2).all(|w| w[0].to == Some(w[1].pos)), "joined");
		assert_eq!((ray[0].pos, ray.last().unwrap().to), ([0.0, 0.1, 1.0], Some([11.0, 0.1, 1.0])), "the ends kept");
		assert_eq!(out.iter().filter(|p| p.tag == TAG_RING).count(), 11 * 10);
		assert_eq!(out.iter().filter(|p| p.tag == TAG_SPARKLE).count(), 2);
		assert_eq!(out.iter().filter(|p| p.tag == TAG_MUZZLE).count(), 1);
		assert_eq!(ray[0].rgb, Some([1.0, 0.5, 1.0]), "the retail colour, brightest channel 1");
		// sparkles get a new id every TWINKLE fields, the rest keeps its ids
		let mut later = Vec::new();
		beam_points(&beam(), 50 + TWINKLE, &mut later);
		let ids = |v: &[WfxPoint], t: u8| v.iter().filter(|p| p.tag == t).map(|p| p.id).collect::<Vec<_>>();
		assert_ne!(ids(&out, TAG_SPARKLE), ids(&later, TAG_SPARKLE));
		assert_eq!(ids(&out, TAG_HELIX), ids(&later, TAG_HELIX));
	}
}
