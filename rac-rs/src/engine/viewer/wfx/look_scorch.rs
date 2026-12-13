//! [PC] [b134 SC] The scorch a blast leaves on the ground (a `#[path]` module of look_blast.rs): a dark burnt mark that fades out over
//! ~8 s, the Codex still piece `blast_still` cell 3 (look_blast.rs `S_SCORCH`: charred centre, soot streaks, a clear edge) with a
//! broad soft soot halo round it and, for its first ~1.5 s, a dull glow of the blast's colour in its centre (the ground still hot).
//! It is no flat card at the blast's height (build 133's off-by-default decal floated under an air burst): the shader lays it onto
//! whatever the scene's depth shows under the blast (wfx.wgsl `vs_mark` / `fs_mark`): a camera-facing card in front of the mark's
//! volume (a disc of the mark's radius from `MARK_UP` m over the blast down to `MARK_DOWN` m under it) rebuilds each pixel's scene
//! point from the scene depth and draws only where that point lies in the volume on an upward-facing surface, so the mark follows
//! the ground, steps, slopes and sand craters, never floats, never lands on a wall or on an enemy's side, and an air burst with no
//! ground within reach leaves none. Water and lava: `WeaponFx::set_water` drops a mark born over a flat water / lava surface (the
//! seabed under shallow water would else show through the surface).
//! The mark's card rides a far path (`FAR_SPEED`: the budget sees a tiny far card and never drops it); the shader places it at its
//! birth place. A part with `glow` < 0 (`MARK`) is a mark (wfx.wgsl `vs_wfx`). [b135 W1] RV134 B M1: the marks are drawn in their own
//! range through their own pipeline (wfx.wgsl `fs_wfx_mark`) as the first thing of the particle pass (mod.rs `draw_marks`, called by
//! gpu/draw/passes.rs before the retail pool runs and the fire): only the opaque scene under a mark is darkened; the retail fire,
//! sparks and muzzle flashes, firefx flames and the kit's own cards all blend over it.
//! Knobs (`RAC_TUNE`, `<prefix>_<name>`): scorch_on (0 = none), scorch_r (radius over the blast radius), scorch_life (s),
//! scorch_a (opacity).

use super::super::rows::{Cell, Class, Kind, Part, When};
use super::super::WeaponFx;

/// The glow share that marks a part as a ground mark (wfx.wgsl `vs_wfx`: `c.g.z < 0`).
pub(crate) const MARK: f32 = -1.0;

/// The mark card's path speed (m/s): far away one frame after its birth, so it sorts behind every other card (wfx.wgsl ignores the
/// path and draws it at its birth place).
pub(crate) const FAR_SPEED: f32 = 1.0e4;

/// Radius over the blast radius at birth and at the end (the mark spreads a little as the soot settles).
pub(crate) const R: [f32; 2] = [0.45, 0.5];

/// Life (s).
pub(crate) const LIFE: f32 = 8.0;

/// Opacity.
pub(crate) const ALPHA: f32 = 0.9;

/// A blast's mark: `cell` the scorch piece (any cell: the shader takes only its opacity as the shape), `glow` the blast's colour
/// (the hot centre), `r` the blast radius (m).
pub(crate) fn part(cell: Cell, glow: [f32; 3], r: f32, life: f32, alpha: f32, rk: f32) -> Part {
	let path = Kind::Burst { count: 1, speed: [FAR_SPEED, FAR_SPEED], cone: 0.0, gravity: 0.0, drag: 0.0, stretch: 0.0, floor: -1.0 };
	let c = [glow[0], glow[1], glow[2], alpha];
	Part { when: When::Death, kind: path, class: Class::Debris, cell, colour: [c, c], tinted: false, size: [2.0 * rk * R[0] * r, 2.0 * rk * R[1] * r], life, additive: false, glow: MARK }
}

/// Is `p` a ground mark? (The shader's test is `glow` < 0; this one serves the tests.)
#[cfg(test)]
pub(crate) fn is_mark(p: &Part) -> bool {
	p.glow < 0.0
}

/// A water / lava box (x0, y0, x1, y1, top) holds a mark born at `p`: inside it (0.5 m margin) and within `BAND` of its surface
/// (`BAND.0` m under the top .. `BAND.1` m over it). [b135 W1] RV134 B m2: no longer anything under the top (a sea quad runs under the
/// land: the floor under a raised pool lost its marks) nor 1.5 m over it (a beach 1 m over the sea lost them): a blast is on the
/// water only at its surface (a shot dies there) or in shallow water just under it.
pub(crate) const BAND: (f32, f32) = (1.0, 0.35);
fn wet(boxes: &[[f32; 5]], p: [f32; 3]) -> bool {
	boxes.iter().any(|w| p[0] >= w[0] - 0.5 && p[0] <= w[2] + 0.5 && p[1] >= w[1] - 0.5 && p[1] <= w[3] + 0.5 && p[2] >= w[4] - BAND.0 && p[2] <= w[4] + BAND.1)
}

impl WeaponFx {
	/// [b134 SC] Every frame the level pass made water draws (the bounds of the same list as firefx `set_water`, pass_post.rs:
	/// `self.wfx.set_water(wrec.iter().filter_map(|d| d.bounds))`): a ground mark born over a flat water / lava surface (a box up to
	/// 1 m tall) goes.
	pub(in crate::viewer) fn set_water(&mut self, bounds: impl Iterator<Item = [f32; 6]>) {
		if self.alive.is_empty() {
			return;
		}
		// [b135 W1] RV134 B n6: the boxes in a kept list (no Vec per frame).
		let mut boxes = std::mem::take(&mut self.water_boxes);
		boxes.clear();
		boxes.extend(bounds.filter(|b| b[5] - b[2] < 1.0).map(|b| [b[0], b[1], b[3], b[4], b[5]]));
		if !boxes.is_empty() {
			self.alive.retain(|c| !(c.g[2] < 0.0 && wet(&boxes, [c.p0[0], c.p0[1], c.p0[2]])));
		}
		self.water_boxes = boxes;
	}
}

#[cfg(test)]
mod tests {
	use super::super::super::parts::{emit, pos_at, At};
	use super::*;

	/// [b134 SC] The mark card is born at the blast and runs far away at once (drawn first, far to near), keeps its birth place in
	/// `p0` (the shader's), carries the marker, lives `LIFE` x 0.75 .. 1 and is one card at every quality.
	#[test]
	fn the_mark_sorts_first_and_keeps_its_place() {
		let p = part(Cell { layer: 1, first: 3, frames: 1, grid: 2 }, [1.0, 0.5, 0.1], 6.0, LIFE, ALPHA, 1.0);
		assert!(is_mark(&p) && p.class == Class::Debris && !p.additive);
		for q in 1..=3u8 {
			let at = At { pos: [1.0, 2.0, 3.0], vel: [0.0, 0.0, -9.0], to: None, normal: None, rgb: [1.0; 4], hist: &[] };
			let (mut cards, mut lights) = (Vec::new(), Vec::new());
			emit(&p, &at, 5.0, q, 11, &mut cards, &mut lights);
			assert_eq!(cards.len(), 1, "one card at quality {q}");
			let c = cards[0];
			assert_eq!(&c.p0[..3], &[1.0, 2.0, 3.0]);
			assert!(c.g[2] < 0.0 && c.life() >= 0.75 * LIFE && c.life() <= LIFE);
			let far = pos_at(&c, 5.0 + 1.0 / 60.0).unwrap();
			let d = ((far[0] - 1.0).powi(2) + (far[1] - 2.0).powi(2) + (far[2] - 3.0).powi(2)).sqrt();
			assert!(d > 100.0, "{d} m away after one frame");
			assert!((c.m[2] - 2.0 * R[0] * 6.0).abs() < 1e-4 && c.m[3] > c.m[2]);
		}
	}

	/// [b134 SC] A mark over a flat water / lava box goes; one beside it, or well above it (a bridge), stays; other cards stay.
	#[test]
	fn marks_over_water_go() {
		let boxes = [[0.0, 0.0, 10.0, 10.0, 2.0]];
		assert!(wet(&boxes, [5.0, 5.0, 2.3]));
		assert!(wet(&boxes, [10.3, 5.0, 2.0]), "the margin");
		assert!(!wet(&boxes, [12.0, 5.0, 2.0]), "beside");
		assert!(!wet(&boxes, [5.0, 5.0, 6.0]), "a bridge over it");
		assert!(!wet(&boxes, [5.0, 5.0, 3.0]), "[b135 W1] a beach 1 m over the sea");
		assert!(!wet(&boxes, [5.0, 5.0, -2.0]), "[b135 W1] the floor under a raised pool");
		assert!(wet(&boxes, [5.0, 5.0, 1.3]), "[b135 W1] shallow water under the surface");
		let mut w = WeaponFx::default();
		let mark = |x: f32| super::super::super::parts::Card { p0: [x, 5.0, 2.2, 0.0], v0: [0.0, 0.0, 0.0, 8.0], g: [0.0, 0.0, MARK, 4.0], ..Default::default() };
		let spark = super::super::super::parts::Card { p0: [5.0, 5.0, 2.2, 0.0], v0: [0.0, 0.0, 0.0, 1.0], ..Default::default() };
		w.alive = vec![mark(5.0), mark(20.0), spark];
		w.set_water([[0.0, 0.0, 1.9, 10.0, 10.0, 2.0], [0.0, 0.0, -5.0, 30.0, 30.0, 2.0]].into_iter());
		assert_eq!(w.alive.len(), 2);
		w.set_water([[0.0, 0.0, 1.9, 10.0, 10.0, 2.0]].into_iter());
		assert_eq!((w.alive.len(), w.water_boxes.len()), (2, 1), "[b135 W1] the kept list holds this frame's boxes only");
		assert!(w.alive.iter().all(|c| c.p0[0] != 5.0 || c.g[2] >= 0.0));
	}
}
