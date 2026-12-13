//! First-person mouse motion. The game supplies its own pitch limits and
//! decides when a turn is allowed. Positive pitch looks down.
use crate::modcam_pose::{V3, cross3, dot3, len3};
use crate::fmath::Fm;

/// Stop at the limit in the direction of motion. A pitch already outside the
/// interval can move back in, without snapping to a stop on the first input.
pub fn pitch_after(pitch: f32, delta: f32, (lo, hi): (f32, f32)) -> f32 {
	if delta > 0.0 { (pitch + delta).min(hi.max(pitch)) } else { (pitch + delta).max(lo.min(pitch)) }
}

/// Remaining angle in radians, first up and then down.
pub fn pitch_room(pitch: f32, (lo, hi): (f32, f32)) -> [f32; 2] {
	[(pitch - lo).max(0.0), (hi - pitch).max(0.0)]
}

/// Turn a free-look record by yaw about the hero's up axis and then pitch
/// about the new left axis. Return the three orthonormal rows and pitch word.
/// A degenerate record is left untouched by the caller.
pub fn turn_view(fwd: V3, up: V3, pitch: f32, dyaw: f32, dpitch: f32, limit: f32) -> Option<([V3; 3], f32)> {
	let u = unit(up)?;
	let f = rotate(unit(fwd)?, u, dyaw);
	let p = pitch_after(pitch, dpitch, (-limit, limit));
	let f = if p != pitch { unit(rotate(f, unit(cross3(u, f))?, p - pitch))? } else { unit(f)? };
	let left = unit(cross3(u, f))?;
	Some(([f, left, cross3(f, left)], p))
}

/// `v` turned about the unit axis `k` by `a` radians, right hand (Rodrigues; plain multiplies and adds, no fused ones).
fn rotate(v: V3, k: V3, a: f32) -> V3 {
	if a == 0.0 {
		return v;
	}
	let (s, c) = a.fsin_cos();
	let kv = cross3(k, v);
	let d = dot3(k, v) * (1.0 - c);
	[v[0] * c + kv[0] * s + k[0] * d, v[1] * c + kv[1] * s + k[1] * d, v[2] * c + kv[2] * s + k[2] * d]
}

pub fn unit(v: V3) -> Option<V3> {
	let l = len3(v);
	(l.is_finite() && l > 1e-6).then(|| [v[0] / l, v[1] / l, v[2] / l])
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn adjacent_limits_stay_distinct() {
		for bits in [0x3fbb_a866, 0x3fbb_a867] {
			let stop = f32::from_bits(bits);
			for dir in [-1.0, 1.0] {
				let (_, p) = turn_view([1.,0.,0.], [0.,0.,1.], 0., 0., dir * 2., stop).unwrap();
				assert_eq!(p.to_bits(), (dir * stop).to_bits());
			}
		}
	}

	#[test]
	fn asymmetric_stops_allow_recovery_without_a_jump() {
		let limits = (-1., 1.5);
		assert_eq!(pitch_after(-1.25, -0.5, limits), -1.25);
		assert_eq!(pitch_after(-1.25, 0.125, limits), -1.125);
		assert_eq!(pitch_after(1.75, 0.25, limits), 1.75);
		assert_eq!(pitch_after(1.75, -0.125, limits), 1.625);
		assert_eq!(pitch_room(-1.25, limits), [0., 2.75]);
		assert_eq!(pitch_room(1.5, limits), [2.5, 0.]);
	}
}
