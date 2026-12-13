use super::*;

fn pts(x: f32) -> Vec<WfxPoint> {
	vec![WfxPoint { tag: 0x40, id: 1, pos: [x, 0.0, 0.0], to: None, rgb: None, normal: None }]
}

#[test]
fn wfx_feed_keeps_the_last_fields_and_picks_the_shown_one() {
	let mut q = VecDeque::new();
	for f in 10..20u32 {
		keep(&mut q, f, pts(f as f32), 0);
	}
	assert_eq!(q.len(), KEEP);
	assert_eq!(pick(&q, 15).map(|e| e.0), Some(15), "the shown field");
	assert_eq!(pick(&q, 25).map(|e| e.0), Some(19), "a field not noted yet takes the newest before it");
	assert!(pick(&q, 40).is_none(), "too old");
	assert!(pick(&q, 5).is_none(), "nothing before");
}

#[test]
fn wfx_feed_drops_fields_after_the_counter_went_back() {
	let mut q = VecDeque::new();
	keep(&mut q, 500, pts(1.0), 0);
	keep(&mut q, 501, pts(2.0), 0);
	keep(&mut q, 3, pts(3.0), 0);
	assert_eq!(q.iter().map(|e| e.0).collect::<Vec<_>>(), vec![3]);
}

#[test]
fn wfx_field_reads_bytes_of_words() {
	let rd = |a: u32| if a == 0x100 { 0x4433_2211 } else { 0 };
	let f = Field { frames: 0, hero: None, mobys: &[], sprites: &[], gate: &[], bombs: &[], bolts: &[], rd32: &rd };
	assert_eq!((f.rd8(0x100), f.rd8(0x101), f.rd8(0x103), f.rd8(0x104)), (0x11, 0x22, 0x44, 0));
}

#[test]
fn wfx_a_swapped_world_is_told_by_the_counter_or_the_hero() {
	let h = Some([0.0; 3]);
	assert!(!is_reset(None, 10, h), "the first field");
	assert!(!is_reset(Some((10, h)), 11, Some([1.0, 0.0, 0.0])), "a step");
	assert!(is_reset(Some((500, h)), 3, h), "F9: the counter went back");
	assert!(is_reset(Some((10, h)), 200, h), "the counter jumped");
	assert!(is_reset(Some((10, h)), 11, Some([100.0, 0.0, 0.0])), "a respawn far away");
	assert!(is_reset(Some((10, None)), 11, h), "the level shows again after a fade");
	assert!(!is_reset(Some((10, h)), 11, None), "a fade out alone is no swap");
}

#[test]
fn wfx_the_kit_counter_of_a_new_world_is_far_from_the_old_one() {
	let mut q = VecDeque::new();
	keep(&mut q, 10, pts(1.0), 0);
	keep(&mut q, 11, pts(2.0), WORLD_STEP);
	let e = q.back().unwrap();
	assert!(e.0.wrapping_add(e.2) - 10 > 90, "past the kit's MAX_FORWARD: no Death events");
}

/// [b137 G] RV136 n5: the kit is handed every kept field of the shown field's world up to 4 fields back, oldest first, so a field the
/// render passed over reaches it (was: only the one before the shown field).
#[test]
fn wfx_shown_hands_the_kept_fields_before_the_shown_one() {
	let mut q = VecDeque::new();
	for f in [10u32, 11, 12, 13, 14, 15] {
		keep(&mut q, f, pts(f as f32), if f == 12 { 7 } else { 0 });
	}
	let cur = pick(&q, 15).unwrap().clone();
	let got: Vec<u32> = before(&q, &cur).map(|e| e.0).collect();
	assert_eq!(got, vec![11, 13, 14], "4 back at most, oldest first, another world's field left out");
}
