//! [PC] [b133 WD2] The Taunter's Enhanced look (engine wfx kit, `look_wave`): each retail sound-wave ring as a soft shock ring (a
//! rippled glow band under a thin bright front) that shimmers (its radius wobbles, turned each field) with a fainter echo ring
//! inside it, swelling in and fading out over the ring's life. Drawn OVER the retail rings (queue-A quads: nothing taken out).
//! Facts [C]: ten ring slots, centre = muzzle + shot direction x distance, quad size start -> end over the ring's life, retail colour
//! gp word (Eudora 0x7f5050 = lavender-blue), the quad faces along the shot (retail/queue_b.rs `taunter` / `taunt_slots`, read by
//! `queue_b/wfx_pts2.rs`). [I] The ring in retail's texture fills about 0.8 of the quad's half size (`RING`); the fade is ours.
//! Point tag 0x68.

use crate::retail::queue_b::wfx_pts2::Taunt;
use crate::wfx_feed::Field;
use rac_engine::viewer::wfx::feed::WfxPoint;
use rac_engine::viewer::wfx::look_wave::{self, WaveTint};
use rac_engine::viewer::wfx::rows::{Src, WfxRow};
use std::sync::{Mutex, OnceLock};

pub const TAG_RING: u8 = 0x68;

const TINT: WaveTint = WaveTint { core: [1.0, 0.97, 1.0], glow: [0.85, 0.8, 1.0], spark: [0.9, 0.85, 1.0] };

/// The ring's radius as a share of the retail quad's half size; spans per ring; wobble; the echo ring's radius and brightness.
const RING: f32 = 0.8;
const SPANS: u32 = 24;
const WOBBLE: f32 = 0.045;
const ECHO_R: f32 = 0.8;
const ECHO_K: f32 = 0.45;

/// The rows (built once; knob prefix `taunt_*`).
pub fn rows() -> &'static [WfxRow] {
	static ROWS: OnceLock<Vec<WfxRow>> = OnceLock::new();
	ROWS.get_or_init(|| vec![WfxRow { src: Src::Point(TAG_RING), look: look_wave::ring("taunt", "taunter ring", TINT, [0.9, 0.14]), hide: false }])
}

/// Per slot: the last age share and a generation counter (a slot that starts again = a new ring = new ids, so the smoothing never
/// slides an old ring onto a new one).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gen {
	last: f32,
	round: u32,
}

/// The ring's colour: the retail colour (its brightest channel = 1) half way to white, so the front stays bright.
fn colour(rgb: [f32; 3]) -> [f32; 3] {
	let m = rgb.iter().cloned().fold(0.0f32, f32::max);
	if m <= 1e-4 {
		return [1.0; 3];
	}
	rgb.map(|c| 0.5 + 0.5 * c / m)
}

/// The points of the field's rings `t` at field `frames` (pure but for `gens`, which the caller keeps across fields).
pub fn ring_points(t: &Taunt, frames: u32, gens: &mut [Gen; 10], out: &mut Vec<WfxPoint>) {
	let hue = colour(t.rgb);
	for r in &t.rings {
		let g = &mut gens[(r.slot as usize).min(9)];
		if r.t + 0.01 < g.last {
			g.round = g.round.wrapping_add(1);
		}
		g.last = r.t;
		let fade = (std::f32::consts::PI * r.t).sin().max(0.0).powf(0.7).max(if r.t < 0.5 { 0.15 } else { 0.0 });
		let phase = frames as f32 * 0.35 + r.slot as f32 * 1.7;
		let base = (g.round & 0xf_ffff) << 12 | (r.slot as u32) << 6;
		for (e, (rad, k, ph)) in [(RING, 1.0, phase), (RING * ECHO_R, ECHO_K, -phase * 1.3)].into_iter().enumerate() {
			let loop_ = look_wave::ring_loop(r.centre, r.dir, r.half * rad, SPANS, WOBBLE * (1.0 + e as f32), ph);
			let rgb = hue.map(|c| c * fade * k);
			for (j, (a, b)) in look_wave::spans(&loop_).enumerate() {
				out.push(WfxPoint { tag: TAG_RING, id: base | (e as u32 * SPANS + j as u32), pos: a, to: Some(b), rgb: Some(rgb), normal: None });
			}
		}
	}
}

static GENS: Mutex<[Gen; 10]> = Mutex::new([Gen { last: 0.0, round: 0 }; 10]);

/// wfx_feed.rs `gather`: the live Taunter rings of the field.
pub fn points(f: &Field<'_>, out: &mut Vec<WfxPoint>) {
	if let Some(t) = crate::retail::queue_b::wfx_pts2::caps().taunt {
		let mut g = GENS.lock().unwrap_or_else(|e| e.into_inner());
		ring_points(&t, f.frames, &mut g, out);
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::retail::queue_b::wfx_pts2::TauntRing;

	fn one(t: f32) -> Taunt {
		Taunt { rings: vec![TauntRing { slot: 3, centre: [0.0, 5.0, 1.0], dir: [0.0, 1.0, 0.0], half: 2.0, t }], rgb: [0.625, 0.625, 0.99] }
	}

	#[test]
	fn a_ring_is_two_closed_loops_across_the_shot() {
		let mut out = Vec::new();
		let mut g = [Gen::default(); 10];
		ring_points(&one(0.5), 10, &mut g, &mut out);
		assert_eq!(out.len(), 2 * SPANS as usize);
		assert!(out.iter().all(|p| p.tag == TAG_RING && (p.pos[1] - 5.0).abs() < 1e-4), "the ring lies across the shot");
		let main = &out[..SPANS as usize];
		assert_eq!(main[0].pos, main.last().unwrap().to.unwrap(), "closed");
		let r = |p: &WfxPoint| (p.pos[0].powi(2) + (p.pos[2] - 1.0).powi(2)).sqrt();
		assert!(main.iter().all(|p| (r(p) - 2.0 * RING).abs() < 2.0 * RING * 0.06), "about the ring's radius");
		let rgb = main[0].rgb.unwrap();
		assert!(rgb[2] > rgb[0], "the retail lavender-blue shows");
		assert!(out[SPANS as usize].rgb.unwrap()[2] < rgb[2], "the echo is fainter");
	}

	#[test]
	fn a_slot_that_starts_again_gets_new_ids_and_rings_fade_at_the_end() {
		let mut g = [Gen::default(); 10];
		let (mut a, mut b, mut c) = (Vec::new(), Vec::new(), Vec::new());
		ring_points(&one(0.6), 10, &mut g, &mut a);
		ring_points(&one(0.7), 11, &mut g, &mut b);
		assert_eq!(a.iter().map(|p| p.id).collect::<Vec<_>>(), b.iter().map(|p| p.id).collect::<Vec<_>>(), "same ring, same ids");
		ring_points(&one(0.05), 12, &mut g, &mut c);
		assert!(a.iter().zip(&c).all(|(x, y)| x.id != y.id), "a new ring");
		let mut end = Vec::new();
		ring_points(&one(1.0), 13, &mut g, &mut end);
		assert!(end[0].rgb.unwrap()[2] < 0.05, "faded out at the end of its life");
	}
}
