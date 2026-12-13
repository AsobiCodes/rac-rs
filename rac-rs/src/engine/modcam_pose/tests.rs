use super::*;

/// B139 scalar formulas, evaluated independently with f32 rounding after
/// each operation. Cover a single update and drift over forty retail fields.
#[test]
fn spring_bits_at_both_field_rates() {
	for (dt, lag, first, last) in [
		(0.02, 0x3d20_9b40u32, [0xc04b_6f18u32, 0x4094_7752], [0xbd86_937bu32, 0x3ecd_1ecb]),
		(1001.0 / 60000.0, 0x3d06_6a30, [0xc04c_6267, 0x408a_007f], [0xbe15_7c32, 0x3f5d_8b87]),
	] {
		assert_eq!(k_of(dt, 0.5).to_bits(), lag);
		assert_eq!(k_of(dt, 1e-4), 1.0);
		let (mut y, mut v) = crit(dt, -3.25, 2.375, 0.28);
		assert_eq!([y, v].map(f32::to_bits), first);
		for _ in 1..40 {
			(y, v) = crit(dt, y, v, 0.28);
		}
		assert_eq!([y, v].map(f32::to_bits), last);
		assert_eq!(crit(dt, y, v, 0.0), crit(dt, y, v, 0.02));
	}
}

#[test]
fn ramp_reversals_use_the_release_rate() {
	for dt in [0.02, 1001.0 / 60000.0] {
		let ramp = |r, tgt| ramp1(dt, r, tgt, 4.0, 12.0);
		assert_eq!(ramp(0.0, 1.0), 4.0 * dt);
		assert_eq!(ramp(-0.25, -1.0), -0.25 - 4.0 * dt);
		assert_eq!(ramp(0.25, -1.0), 0.25 - 12.0 * dt);
		assert_eq!(ramp(0.5, 0.51), 0.51);
	}
	assert_eq!([-1.0, 0.25, 2.0].map(sstep), [0.0, 0.15625, 1.0]);
}

#[test]
fn tilted_rows_keep_the_original_combination_order() {
	let u = clean_up([-0.62, 0.78, 0.05]);
	let a = clean_up([0.78, 0.62, 0.0]);
	let b = cross3(u, a);
	let combine = |x: f32, y: f32, z: f32| -> V3 {
		std::array::from_fn(|i| a[i] * x + b[i] * y + u[i] * z)
	};
	for (yaw, pitch) in [(0.0f32, -0.0f32), (-1.71, 0.34), (2.43, -0.42)] {
		let (sy, cy) = yaw.fsin_cos();
		let (sp, cp) = pitch.fsin_cos();
		let expected = [combine(cy * cp, sy * cp, -sp), combine(-sy, cy, 0.0), combine(cy * sp, sy * sp, cp)];
		let bits = |r: V3| r.map(f32::to_bits);
		assert_eq!(orbit_rows(a, b, u, yaw, pitch).map(bits), expected.map(bits));
	}
	assert_eq!(rows(0.0, 0.0)[0][2].to_bits(), (-0.0f32).to_bits());
	assert_eq!(wrap(-std::f32::consts::PI), -std::f32::consts::PI);
}
