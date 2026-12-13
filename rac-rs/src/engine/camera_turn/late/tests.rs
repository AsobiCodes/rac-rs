use super::*;

const LIMITS: (f32, f32) = (-0.5, 1.3);

fn drive(field: u32) -> Drive {
	Drive { on: true, field, len: 5.0, k: [0.01; 2], room: [0.5, 1.3], ..Default::default() }
}

#[test]
fn one_flick_is_paid_once_across_input_sample_pose_and_display() {
	let mut r = Ring::new();
	r.push(8, [0, 0]);
	r.publish(drive(8), Some([0.0, 0.0]), true);
	let raw = r.late([20.0, 0.0], 9, 1.0).unwrap();
	r.push(9, [20, 0]);
	assert_eq!(r.late([0.0; 2], 9, 1.0), Some(raw));
	r.publish(drive(9), Some(raw), false);
	assert_eq!(r.late([0.0; 2], 9, 1.0), Some(raw));
	assert_eq!(r.late([0.0; 2], 10, 0.5), Some([raw[0] * 0.5, 0.0]));
	assert_eq!(r.late([0.0; 2], 10, 1.0), None);
	r.push(9 + KEEP as u32, [5, 0]);
	assert_eq!(r.counts(9), None);
	assert_eq!(r.late([20.0, 0.0], 9, 1.0), None);
}

#[test]
fn euler_and_basis_pitches_keep_opposite_signs_at_both_stops() {
	let room = [0.25, 0.125];
	for (y, up) in [(-40.0, 0.25), (40.0, -0.125)] {
		let t = pending_turn([90.0, y], [0.01, -0.01], room).unwrap();
		assert_eq!(t, (YAW_MAX, up));
		let b = clamp_turn([0.9, y * 0.01], 0.0, (-room[0], room[1])).unwrap();
		assert_eq!(b, (t.0, -t.1));
	}
}

#[test]
fn narrow_pillar_between_side_planes_limits_the_late_eye_only_on_the_turning_side() {
	let mut count = 0;
	let mut seg = |_: V3, b: V3| {
		count += 1;
		// At 5 m the first intermediate sample is y=-0.747. Endpoints
		// and the floor/ceiling probes all pass the pillar.
		(b[1] < -0.70 && b[1] > -0.80).then(|| b.map(|x| x * 0.6))
	};
	let at = ([0.0; 3], 0.0, 0.0, 5.0);
	let (planes, reach) = tests_in(&mut seg, at, 5.0, true, want_of(Some(0.02)), LIMITS);
	assert_eq!(count, 5);
	assert_eq!(planes, [[0.0; 4]; 4]);
	let frame = WallFrame { piv: Some(at.0), smooth: true, reach, ..Default::default() };
	let f = View { eye: [-5.0, 0.0, 0.0], basis: [[0.,0.,1.],[-1.,0.,0.],[0.,-1.,0.]] };
	let radius = |yaw| {
		let t = turn_view_shifted(f, yaw, 0., [5., 5.], &planes, frame, 0.);
		crate::modcam_pose::len3(t.eye)
	};
	assert!((radius(REACH_STEP) - 2.8).abs() < 1e-5);
	assert!((radius(-REACH_STEP) - 5.0).abs() < 1e-5);
	assert_eq!(radius(0.0), 5.0);
}
