//! #97 tests of `PropAnim::mirror_from`: a fade retail re-snapshots without a slot / seq change poses from retail's FROM
//! bytes; a fade it does not re-snapshot keeps the port's own snapshot (anim.rs `retail_resnapshot`).

use super::*;

/// The Walloper FROM frame read at f120 (fg1 9_0369 + item 18; header + 64-byte body: 5 rotations, 2 pre-scale records).
fn walloper_f120(scale: u16) -> Vec<u8> {
	let mut b = vec![0u8; 80];
	b[6] = 4;
	b[8] = 40;
	b[10] = 2;
	b[12] = 56;
	for j in 0..5 {
		b[16 + j * 8 + 6..16 + j * 8 + 8].copy_from_slice(&0x7fffu16.to_le_bytes());
	}
	for (i, joint) in [0u8, 2].iter().enumerate() {
		let o = 16 + 40 + i * 8;
		for k in 0..3 {
			b[o + k * 2..o + k * 2 + 2].copy_from_slice(&scale.to_le_bytes());
		}
		b[o + 6] = *joint;
		b[o + 7] = 0x80;
	}
	b
}

#[test]
fn the_rule_sees_only_a_changed_retail_source() {
	let (a, b) = (walloper_f120(4086), walloper_f120(4090));
	assert!(!retail_resnapshot(&a, &[], &[]));
	assert!(!retail_resnapshot(&[], &[], &a));
	assert!(!retail_resnapshot(&a, &[], &a));
	assert!(retail_resnapshot(&a, &[], &b));
	assert!(!retail_resnapshot(&a, &b, &b));
	assert!(retail_resnapshot(&a, &b, &a));
}

#[test]
fn a_fade_retail_re_snapshots_every_tick_follows_retail() {
	let (a, b, c) = (walloper_f120(1), walloper_f120(4086), walloper_f120(4095));
	let mut pa = PropAnim::new(0);
	pa.mirror_from(0, 1, 0, 0, 0.5, 1.0, 0.1, &[]);
	// SetAnim(seq 1, frame 0, blend 10): slot 0, the port snapshots its last mirrored clock.
	pa.mirror_from(0, 0, 0xff, 1, 0.0, 1.0, 0.1, &a);
	assert!(pa.snap.is_some() && pa.from_live.is_empty());
	// Same field mirrored again (no tick): nothing changes.
	pa.mirror_from(0, 0, 0xff, 1, 0.0, 1.0, 0.1, &a);
	assert!(pa.from_live.is_empty());
	// Retail re-snapshotted (same slot, seq, frame, p = 0): its bytes take over and keep following.
	pa.mirror_from(0, 0, 0xff, 1, 0.0, 1.0, 0.1, &b);
	assert_eq!(pa.from_live, b);
	pa.mirror_from(0, 0, 0xff, 1, 0.0, 1.0, 0.1, &c);
	assert_eq!(pa.from_live, c);
	let f = parse_frame(&pa.from_live, 0, 5).expect("frame");
	assert!((f.scale[0].1[0] - 4095.0 / 4096.0).abs() < 1e-6);
	// The fade ends: both cleared, the port snapshot dropped.
	pa.mirror_from(0, 1, 1, 1, 0.2, 1.0, 0.1, &[]);
	assert!(pa.snap.is_none() && pa.from_live.is_empty() && pa.from_seen.is_empty());
}

#[test]
fn a_fade_without_retail_bytes_keeps_the_port_snapshot() {
	let mut pa = PropAnim::new(0);
	pa.mirror(3, 4, 2, 2, 0.5, 1.0, 0.1);
	pa.mirror(0, 0, 0xff, 1, 0.0, 1.0, 0.1);
	pa.mirror(0, 0, 0xff, 1, 0.3, 1.0, 0.1);
	assert!(pa.snap.as_ref().is_some_and(|s| s.clock.cur == 3 && s.clock.new_seq == 2));
	assert!(pa.from_live.is_empty());
	// Bytes appearing mid-fade with none at its start are not a re-snapshot; a new seq restarts the port's snapshot.
	let a = walloper_f120(7);
	pa.mirror_from(0, 0, 0xff, 1, 0.0, 1.0, 0.1, &a);
	pa.mirror_from(0, 0, 0xff, 1, 0.0, 1.0, 0.1, &walloper_f120(8));
	assert!(pa.from_live.is_empty());
	pa.mirror_from(0, 0, 0xff, 5, 0.0, 1.0, 0.1, &a);
	assert!(pa.from_live.is_empty() && pa.from_seen == a);
}
