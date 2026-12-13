//! [PC] [b133 WD2] The Suck Cannon's Enhanced look (engine wfx kit, `look_wave`): the retail suction tube's rings as glowing shock
//! bands, six flow lines spiralling down the tube into the muzzle, specks pulled along them, and a whirlpool glow on the muzzle. Drawn
//! OVER the retail tube (queue A / B quads, not pool sprites: nothing is taken out); the debris burst on release stays retail.
//! Facts [C]: the tube = 10 rings x 20 vertices and a retail alpha per ring 0..0x40, ring 9's outer edge drawn at alpha 0
//! (retail/queue_b.rs `suck_tube`, read by `queue_b/wfx_pts2.rs`); retail colour grey 0x404040. [I] The narrow end of the tube is the
//! muzzle (the end the specks run into); the look's cyan-white tint is ours (retail is grey).
//! Point tags 0x60..0x63 (WD's 0x70.., WC's 0x40..0x5f).

use crate::retail::queue_b::wfx_pts2::Tube;
use crate::wfx_feed::Field;
use rac_engine::viewer::wfx::feed::WfxPoint;
use rac_engine::viewer::wfx::look_wave::{self, WaveTint};
use rac_engine::viewer::wfx::rows::{Src, WfxRow};
use std::sync::OnceLock;

pub const TAG_RING: u8 = 0x60;
pub const TAG_FLOW: u8 = 0x61;
pub const TAG_MOTE: u8 = 0x62;
pub const TAG_VORTEX: u8 = 0x63;

const TINT: WaveTint = WaveTint { core: [0.85, 1.0, 1.0], glow: [0.35, 0.8, 1.0], spark: [0.7, 0.95, 1.0] };

/// Flow lines, pulled specks, and the share of the tube a speck runs per field.
const FLOWS: u32 = 6;
const MOTES: u32 = 14;
const RATE: f32 = 0.035;

/// The rows (built once; knobs `suck_*`).
pub fn rows() -> &'static [WfxRow] {
	static ROWS: OnceLock<Vec<WfxRow>> = OnceLock::new();
	ROWS.get_or_init(|| {
		let row = |tag, look| WfxRow { src: Src::Point(tag), look, hide: false };
		vec![
			row(TAG_RING, look_wave::ring("suck", "suck cannon ring", TINT, [0.5, 0.07])),
			row(TAG_FLOW, look_wave::swirl("suckf", "suck cannon flow", TINT, 0.2)),
			row(TAG_MOTE, look_wave::mote("suckm", "suck cannon speck", TINT)),
			row(TAG_VORTEX, look_wave::vortex("suckv", "suck cannon vortex", TINT, 0.9)),
		]
	})
}

fn hash(k: u32, salt: u32) -> f32 {
	let mut x = k.wrapping_mul(0x9e37_79b9) ^ salt.wrapping_mul(0x85eb_ca6b);
	x ^= x >> 15;
	x = x.wrapping_mul(0x2c1b_3c6d);
	x ^= x >> 12;
	(x >> 8) as f32 / (1u32 << 24) as f32
}

fn centre(r: &[[f32; 3]; 20]) -> [f32; 3] {
	std::array::from_fn(|k| r.iter().map(|p| p[k]).sum::<f32>() / 20.0)
}

fn radius(r: &[[f32; 3]; 20], c: [f32; 3]) -> f32 {
	r.iter().map(|p| ((p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2) + (p[2] - c[2]).powi(2)).sqrt()).sum::<f32>() / 20.0
}

fn pt(tag: u8, id: u32, (a, b): ([f32; 3], [f32; 3]), k: f32) -> WfxPoint {
	WfxPoint { tag, id, pos: a, to: Some(b), rgb: Some([k; 3]), normal: None }
}

/// The points of the tube `t` at field `frames` (pure: the tests feed it).
pub fn tube_points(t: &Tube, frames: u32, out: &mut Vec<WfxPoint>) {
	let n = t.rings.len().min(t.alpha.len());
	if n < 3 {
		return;
	}
	let cs: Vec<[f32; 3]> = t.rings[..n].iter().map(centre).collect();
	let rs: Vec<f32> = (0..n).map(|i| radius(&t.rings[i], cs[i])).collect();
	// wide end first, the muzzle (narrow end) last
	let order: Vec<usize> = if rs[0] <= rs[n - 1] { (0..n).rev().collect() } else { (0..n).collect() };
	let glow = t.alpha[1..n - 1].iter().cloned().fold(0.0f32, f32::max);
	if glow <= 0.02 {
		return;
	}
	// rings 1..n-1 (ring 0 sits in the muzzle, the outermost one is drawn at alpha 0 by retail)
	for i in 1..n - 1 {
		let k = 0.9 * t.alpha[i];
		if k > 0.02 {
			let r = &t.rings[i];
			for j in 0..10 {
				out.push(pt(TAG_RING, (i * 32 + j) as u32, (r[2 * j], r[(2 * j + 2) % 20]), k));
			}
		}
	}
	// flow lines spiralling from the wide end to the muzzle (the streaks scroll towards `to`)
	for s in 0..FLOWS {
		for step in 0..n - 1 {
			let j = |st: usize| (s as usize * 20 / FLOWS as usize + 2 * st) % 20;
			let (a, b) = (t.rings[order[step]][j(step)], t.rings[order[step + 1]][j(step + 1)]);
			out.push(pt(TAG_FLOW, 512 + s * 16 + step as u32, (a, b), 0.8 * glow));
		}
	}
	// pulled specks
	let axis: [f32; 3] = std::array::from_fn(|k| cs[order[n - 1]][k] - cs[order[0]][k]);
	let al = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt().max(1e-6);
	let d = axis.map(|x| x / al);
	let up = if d[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
	let c = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
	let s1 = c(d, up);
	let l1 = (s1[0] * s1[0] + s1[1] * s1[1] + s1[2] * s1[2]).sqrt().max(1e-6);
	let s1 = s1.map(|x| x / l1);
	let s2 = c(d, s1);
	for m in 0..MOTES {
		let run = hash(m, 1) + frames as f32 * RATE * (0.8 + 0.4 * hash(m, 2));
		let (lap, s) = (run.floor() as u32, run.fract());
		let f = s * (n - 1) as f32;
		let i0 = (f as usize).min(n - 2);
		let w = f - i0 as f32;
		let (ca, cb) = (cs[order[i0]], cs[order[i0 + 1]]);
		let r = (rs[order[i0]] * (1.0 - w) + rs[order[i0 + 1]] * w) * (0.25 + 0.6 * hash(m, 3));
		let ang = hash(m, 4) * std::f32::consts::TAU + s * 2.5 * std::f32::consts::TAU;
		let pos: [f32; 3] = std::array::from_fn(|k| ca[k] + (cb[k] - ca[k]) * w + (s1[k] * ang.cos() + s2[k] * ang.sin()) * r);
		let k = glow * (s / 0.15).min(1.0);
		out.push(WfxPoint { tag: TAG_MOTE, id: m | lap << 8, pos, to: None, rgb: Some([k; 3]), normal: None });
	}
	out.push(WfxPoint { tag: TAG_VORTEX, id: 0, pos: cs[order[n - 1]], to: None, rgb: Some([glow; 3]), normal: None });
}

/// wfx_feed.rs `gather`: the Suck Cannon tube of the field.
pub fn points(f: &Field<'_>, out: &mut Vec<WfxPoint>) {
	if let Some(t) = crate::retail::queue_b::wfx_pts2::caps().suck {
		tube_points(&t, f.frames, out);
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use rac_engine::viewer::wfx::rows::find_point;

	/// A cone along +x: ring i at x = i, radius 0.2 + 0.1 i (ring 0 = the narrow muzzle).
	fn cone() -> Tube {
		let rings = (0..10)
			.map(|i| {
				let r = 0.2 + 0.1 * i as f32;
				std::array::from_fn(|j| {
					let a = j as f32 / 20.0 * std::f32::consts::TAU;
					[i as f32, r * a.cos(), r * a.sin()]
				})
			})
			.collect();
		Tube { rings, alpha: vec![0.5, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0] }
	}

	#[test]
	fn suck_rows_name_every_tag() {
		for t in [TAG_RING, TAG_FLOW, TAG_MOTE, TAG_VORTEX] {
			assert!(find_point(rows(), t).is_some(), "tag {t:#x}");
		}
		assert!(rows().iter().all(|w| !w.hide && matches!(w.src, Src::Point(0x60..=0x6f))));
	}

	#[test]
	fn a_tube_makes_rings_flows_specks_and_a_vortex_on_the_muzzle() {
		let mut out = Vec::new();
		tube_points(&cone(), 100, &mut out);
		assert_eq!(out.iter().filter(|p| p.tag == TAG_RING).count(), 8 * 10, "rings 1..=8, 10 spans each");
		assert_eq!(out.iter().filter(|p| p.tag == TAG_FLOW).count(), (FLOWS * 9) as usize);
		assert_eq!(out.iter().filter(|p| p.tag == TAG_MOTE).count(), MOTES as usize);
		let v: Vec<_> = out.iter().filter(|p| p.tag == TAG_VORTEX).collect();
		assert_eq!((v.len(), v[0].pos[0].round()), (1, 0.0), "the vortex sits on the narrow end");
		// flow lines run from the wide end to the muzzle
		let f: Vec<_> = out.iter().filter(|p| p.tag == TAG_FLOW && p.id < 512 + 16).collect();
		assert!(f.windows(2).all(|w| w[0].to == Some(w[1].pos)), "a joined line");
		assert!(f[0].pos[0] > f.last().unwrap().to.unwrap()[0]);
		// specks stay inside the tube and keep their ids from field to field (smoothing pairs them)
		assert!(out.iter().filter(|p| p.tag == TAG_MOTE).all(|p| (p.pos[1].powi(2) + p.pos[2].powi(2)).sqrt() <= 0.2 + 0.1 * 9.0));
		let mut next = Vec::new();
		tube_points(&cone(), 101, &mut next);
		let ids = |v: &[WfxPoint]| v.iter().filter(|p| p.tag == TAG_MOTE).map(|p| p.id).collect::<Vec<_>>();
		let same = ids(&out).iter().zip(ids(&next)).filter(|(a, b)| **a == *b).count();
		assert!(same >= MOTES as usize - 2, "most specks keep their id over one field");
	}

	#[test]
	fn a_dark_tube_draws_nothing() {
		let mut t = cone();
		t.alpha = vec![0.0; 10];
		let mut out = Vec::new();
		tube_points(&t, 5, &mut out);
		assert!(out.is_empty());
	}
}
