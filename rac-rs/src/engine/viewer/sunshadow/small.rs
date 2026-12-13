//! [PC] b103 W (R&C2 user report R47, "i still dont see environmental shadows"): on a `Looks::sun_mobys_only` level the world's
//! big pieces stay out of the sun cascades (their shadows are painted into the terrain colours; build 86's `worldshadows=all`
//! laid big dark areas over ground the PS2 paints lit), but the small objects standing on it cast: every tie and every moby whose
//! world sphere is no bigger than `Looks::sun_small_casters` (crates, posts, railings, machines). The terrain, shrubs, the world
//! batch, clipped polygons and debris never do there. A level without the hook (R&C1, `NONE`) is unchanged: there the whole
//! world casts (`casters` None) and these rules are never asked.
//! b103 W2 (R60, big buildings cast as on R&C1): R&C2's default radius is unbounded (`f32::INFINITY`: every tie and moby), from a
//! light the pack raises (`Looks::sun_min_rise`); the radius stays a launcher cap (`worldshadowsize`).
//! b103 W6 (gate F1, Aranos' glass corridor dark under the Flying Lab): a tie hanging higher than `SmallCasters::roof` above the
//! eased camera height casts nothing there (`tie_over`, `ease_ref`); mobys are not asked.

use crate::looks::SmallCasters;

/// Whether a tie of world-sphere radius `radius` casts this frame: always where the whole world casts (`all`, `casters` None),
/// else only up to `small.tie` (none without the hook). A radius that is no number never counts as small.
pub(super) fn tie_casts(all: bool, small: Option<SmallCasters>, radius: f32) -> bool {
	all || small.is_some_and(|s| radius <= s.tie)
}

/// Whether a prop slot casts by the caster rules: a listed slot (or no list at all) always; another one only when `small` is
/// given and its world sphere `sphere` (radius) is known and no bigger.
/// b103 W2: an unbounded `small` (`f32::INFINITY`) takes every slot, also one whose sphere is not known (as R&C1's whole world).
pub(super) fn slot_casts(listed: bool, small: Option<f32>, sphere: Option<f32>) -> bool {
	listed || small.is_some_and(|m| m == f32::INFINITY || sphere.is_some_and(|r| r <= m))
}

/// [PC] b103 W6: the eased reference height (`SunShadow::roof_ref`) follows the camera's height at most this fast (world units
/// per second), so a jump or a camera bob barely moves the overhead cut (no caster pops in and out with every hop) ...
pub(super) const REF_RATE: f32 = 2.0;
/// ... and snaps to it after a jump of more than this (a cut, a load, a teleport).
pub(super) const REF_SNAP: f32 = 10.0;

/// The reference height after one frame: `prev` moved towards `target` by at most `step`; snapped to `target` without a previous
/// height or when they are more than `REF_SNAP` apart. A target that is no number keeps the previous height.
pub(super) fn ease_ref(prev: Option<f32>, target: f32, step: f32) -> Option<f32> {
	if !target.is_finite() {
		return prev;
	}
	Some(match prev {
		Some(p) if (target - p).abs() <= REF_SNAP => p + (target - p).clamp(-step.max(0.0), step.max(0.0)),
		_ => target,
	})
}

/// [PC] b103 W6: whether a tie whose world box bottom lies at `bottom` is overhead and casts nothing: above `roof_z` (the eased
/// camera height + `SmallCasters::roof`). Without a roof height, or with a bottom that is no number, it casts.
pub(super) fn tie_over(bottom: f32, roof_z: Option<f32>) -> bool {
	roof_z.is_some_and(|z| bottom > z)
}

#[cfg(test)]
mod tests {
	use super::*;

	const S: SmallCasters = SmallCasters { tie: 4.0, moby: 3.0, roof: f32::INFINITY, terrain: false };

	#[test]
	fn overhead_ties_cast_nothing() {
		// b103 W5 [C] Aranos field 1500: camera z 53.3, floor ~50, the Flying Lab's lowest overhead box bottoms 57.3..85.
		let roof = Some(53.3 + 2.5);
		assert!(tie_over(57.3, roof) && tie_over(85.0, roof), "the Flying Lab's floating ties");
		assert!(!tie_over(49.5, roof) && !tie_over(55.0, roof), "a crate / pillar / arch standing on the floor keeps its shadow");
		assert!(!tie_over(500.0, None) && !tie_over(f32::NAN, roof), "no rule (R&C1, `roof` INFINITY), or no box: casts");
	}

	#[test]
	fn the_reference_height_eases_and_snaps() {
		assert_eq!(ease_ref(None, 53.0, 0.1), Some(53.0), "first frame: the camera's height");
		assert_eq!(ease_ref(Some(50.0), 53.0, 0.1), Some(50.1), "a jump rises slowly");
		assert_eq!(ease_ref(Some(50.0), 49.95, 0.1), Some(49.95));
		assert_eq!(ease_ref(Some(50.0), 80.0, 0.1), Some(80.0), "a cut snaps");
		assert_eq!(ease_ref(Some(50.0), f32::NAN, 0.1), Some(50.0));
		assert_eq!(ease_ref(None, f32::INFINITY, 0.1), None);
		assert_eq!(ease_ref(Some(50.0), 51.0, 0.0), Some(50.0), "no time passed");
	}

	#[test]
	fn the_whole_world_casts_without_a_list() {
		assert!(tie_casts(true, None, 500.0) && tie_casts(true, Some(S), 500.0) && tie_casts(true, None, f32::NAN), "R&C1: every tie, whatever its size");
	}

	#[test]
	fn only_small_ties_cast_beside_the_list() {
		assert!(tie_casts(false, Some(S), 1.0) && tie_casts(false, Some(S), 4.0));
		assert!(!tie_casts(false, Some(S), 4.01) && !tie_casts(false, Some(S), f32::NAN));
		assert!(!tie_casts(false, None, 0.5), "mobys only: no tie at all");
	}

	#[test]
	fn listed_slots_always_cast_others_by_size() {
		assert!(slot_casts(true, None, None) && slot_casts(true, Some(1.0), Some(50.0)), "retail's casters keep their shadow");
		assert!(slot_casts(false, Some(3.0), Some(2.5)) && slot_casts(false, Some(3.0), Some(3.0)));
		assert!(!slot_casts(false, Some(3.0), Some(3.5)) && !slot_casts(false, Some(3.0), None) && !slot_casts(false, None, Some(0.5)));
	}

	#[test]
	fn no_cap_takes_every_tie_and_slot() {
		let all = SmallCasters { tie: f32::INFINITY, moby: f32::INFINITY, roof: f32::INFINITY, terrain: false };
		assert!(tie_casts(false, Some(all), 500.0) && !tie_casts(false, Some(all), f32::NAN));
		assert!(slot_casts(false, Some(f32::INFINITY), Some(400.0)) && slot_casts(false, Some(f32::INFINITY), None), "a big moby, and one whose size is not known");
	}
}
