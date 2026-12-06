//! Unit tests of the animation formats and `PropAnim` (moved out of anim.rs to keep it under its size limit).

// Every ramp row has a fade length (the HERO-HURT entry uses row 2): the tick where the row first reaches 1.0.
/// Inverse-bind columns as the retail skeleton fill reads them (decomp/notes/moby_animation.md REN-5).
#[test]
fn inverse_bind_columns_retail() {
	let class = |q: [[f32; 4]; 4]| {
		let mut c = vec![0u8; 0x100];
		c[0x14..0x18].copy_from_slice(&0x40u32.to_le_bytes());
		c[0x18..0x1c].copy_from_slice(&0xc0u32.to_le_bytes());
		c[0x24..0x28].copy_from_slice(&1024.0f32.to_le_bytes());
		for (k, v) in q.iter().enumerate() {
			for (l, x) in v.iter().enumerate() {
				c[0x40 + 16 * k + 4 * l..0x40 + 16 * k + 4 * l + 4].copy_from_slice(&x.to_le_bytes());
			}
		}
		c
	};
	let w: Mat = [[1.0, 0.0, 0.0, 10.0], [0.0, 1.0, 0.0, 20.0], [0.0, 0.0, 1.0, 30.0]];
	let s = parse_skeleton(&class([[0.0, 1.0, 0.0, 9.0], [-1.0, 0.0, 0.0, 9.0], [0.0, 0.0, 1.0, 9.0], [5.0, 6.0, 7.0, 0.0]]), 1).unwrap();
	assert_eq!(mul(&w, &s.inverse_bind[0]), [[0.0, -1.0, 0.0, 15.0], [1.0, 0.0, 0.0, 26.0], [0.0, 0.0, 1.0, 37.0]]);
	// The w lanes change nothing.
	let s2 = parse_skeleton(&class([[0.0, 1.0, 0.0, 1.0], [-1.0, 0.0, 0.0, 2.0], [0.0, 0.0, 1.0, 3.0], [5.0, 6.0, 7.0, 4.0]]), 1).unwrap();
	assert_eq!(s.inverse_bind[0], s2.inverse_bind[0]);
	// W = 90 degrees about z, translation (1, 2, 3); R = identity, c = (-0.5, 0.25, -2).
	let w: Mat = [[0.0, -1.0, 0.0, 1.0], [1.0, 0.0, 0.0, 2.0], [0.0, 0.0, 1.0, 3.0]];
	let s3 = parse_skeleton(&class([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [-0.5, 0.25, -2.0, 0.0]]), 1).unwrap();
	assert_eq!(mul(&w, &s3.inverse_bind[0]), [[0.0, -1.0, 0.0, 0.75], [1.0, 0.0, 0.0, 1.5], [0.0, 0.0, 1.0, 1.0]]);
}

fn flat_seqs(n: usize) -> std::rc::Rc<Vec<Sequence>> {
	let f = || Frame { speed: 0.5, number: 0.0, rotation: vec![[0.0, 0.0, 0.0, 1.0]], scale: Vec::new(), post_scale: Vec::new(), translation: Vec::new() };
	std::rc::Rc::new((0..n).map(|_| Sequence { frames: vec![f(), f()], speed: 0.0, sphere: [0.0; 4], triggers: Vec::new(), loop_sound: 0xff }).collect())
}

#[test]
fn pose_copy_quantises_rotation_scale_and_translation() {
	let mut hero = vec![([0.0, 0.0, 0.0, 1.0], [1.0; 3], [0.0; 3]); 71];
	hero[55] = ([0.70710677, -0.70710677, 0.0, 1.0], [1.0001; 3], [12.7, 1.0, 2.0]);
	hero[56] = ([0.0; 4], [1.0, 1.5, 1.0], [0.0; 3]);
	let bind = vec![[12.0, 1.0, 2.0]; 17];
	let f = pose_copy_frame(&hero, &HAND_COPY, 0, &bind);
	assert_eq!(f.rotation.len(), 17);
	assert_eq!(f.rotation[0], [0.0, 0.0, 0.0, 1.0]);
	assert_eq!(f.rotation[1], [23170.0 / 32768.0, -23170.0 / 32768.0, 0.0, 32767.0 / 32768.0]);
	// Scale 1.0001 quantises to 4096 (no record); 1.5 keeps its record. Translation 12.7 vs bind 12.0 both
	// truncate to 12 (no record).
	assert_eq!(f.scale, vec![(2, [1.0, 1.5, 1.0])]);
	assert!(f.translation.iter().all(|&(j, _)| j != 1));
	assert_eq!(f.translation.iter().map(|t| t.0).collect::<Vec<_>>(), (2..17).collect::<Vec<_>>());
	assert_eq!(pose_copy_frame(&hero, &HEAD_COPY_433, HEAD_COPY_433_EXTRA, &bind).rotation.len(), 22);
	assert_eq!(pose_copy_frame(&hero, &HEAD_COPY, 0, &bind).rotation.len(), 3);
}

use super::*;

/// HERO-10.1b test 1: the layer joint list of a synthetic class (jtab at 0x40, entry 12 -> record at 0x80).
#[test]
fn layer_joint_list() {
	let mut c = vec![0u8; 0x100];
	c[0x1c..0x20].copy_from_slice(&0x40u32.to_le_bytes());
	c[0x40 + 4 + 4 * 12..0x40 + 4 + 4 * 12 + 4].copy_from_slice(&0x80u32.to_le_bytes());
	c[0x80..0x89].copy_from_slice(&[2, 0, 3, 0, 9, 9, 5, 6, 7]);
	assert_eq!(layer_joints_of(&c, 12), vec![5, 6, 7]);
	assert!(layer_joints_of(&c, 13).is_empty());
}

/// HERO-20 test 4: the attach-slot map of a synthetic class (jtab at 0x40, entry 15 -> chain at 0xa0 with
/// count 2, joints 7, 9 and the slot joint 23 at c + 4 + 2).
#[test]
fn attach_slot_map() {
	let mut c = vec![0u8; 0x100];
	c[0x1c..0x20].copy_from_slice(&0x40u32.to_le_bytes());
	c[0x40 + 4 + 4 * 15..0x40 + 4 + 4 * 15 + 4].copy_from_slice(&0xa0u32.to_le_bytes());
	c[0xa0..0xa7].copy_from_slice(&[2, 0, 0, 0, 7, 9, 23]);
	let map = slot_map_of(&c, 30);
	assert_eq!((map.len(), map[15]), (32, Some(23)));
	assert_eq!(slot_map_of(&c, 23)[15], None);
}
