use super::*;

/// Every float of the quads as bits (Quad has no PartialEq): equal lists draw the same.
pub(crate) fn bits(q: &[Quad]) -> Vec<u32> {
	q.iter().flat_map(|q| [q.tex as u32].into_iter().chain(q.rect.iter().chain(&q.uv).chain(&q.colour).chain([&q.angle]).map(|f| f.to_bits())).chain([q.corners.is_some() as u32])).collect()
}

#[test]
fn off_sink_makes_the_overlay_calls_unchanged() {
	let mut t = Texts::with(false, 1280.0, 720.0);
	let (mut a, mut b) = (Vec::new(), Vec::new());
	for (s, x, y, z) in [("ACHIEVEMENT UNLOCKED", 10.0, 20.0, 12.0), ("Hello, world 1/2", 3.5, 7.25, 17.0), ("", 0.0, 0.0, 9.0)] {
		t.text(&mut a, s, x, y, z, [0.1, 0.2, 0.3, 0.4]);
		t.text_fit(&mut a, s, x, y, [z, z * 2.0], 55.0, [1.0, 1.0, 1.0, 1.0]);
		overlay::text(&mut b, s, x, y, z, [0.1, 0.2, 0.3, 0.4]);
		overlay::text(&mut b, s, x, y, z, [1.0, 1.0, 1.0, 1.0]);
		assert_eq!(t.width(s, z).to_bits(), overlay::text_width(s, z).to_bits());
	}
	assert_eq!(bits(&a), bits(&b));
	assert!(t.lines().is_empty());
}

#[test]
fn on_sink_keeps_lines_and_take_maps_them() {
	let _g = super::test_lock();
	let mut t = Texts::with(true, 1280.0, 720.0); // the 1280x720 design window: scale 1, no offset
	let mut out = Vec::new();
	t.text_fit(&mut out, "LOCKED", 100.0, 200.0, [10.0, 20.0], 300.0, [1.0, 0.0, 0.0, 1.0]);
	assert!(out.is_empty(), "no overlay quads while on");
	t.commit(Slot::Split);
	let now = Instant::now();
	let p = take_at((1280, 720), now);
	let Some(Prim::Text(r)) = p.last() else { panic!("a text run") };
	assert_eq!((r.text.as_str(), r.align, r.role), ("LOCKED", Align::Left, ROLE));
	assert!((r.x - 100.0).abs() < 1e-3 && (r.y - 210.0).abs() < 1e-3 && (r.max_w - 300.0).abs() < 1e-3 && (r.px - 20.0 * EM_PER_CELL).abs() < 1e-3);
	assert_eq!((r.colour.r, r.colour.g, r.colour.a), (255, 0, 255));
	assert!(take_at((1280, 720), now + STALE + Duration::from_millis(1)).iter().all(|p| !matches!(p, Prim::Text(r) if r.text == "LOCKED")), "stale slot dropped");
}

#[test]
fn two_lines_splits_only_when_too_wide() {
	let w = |s: &str| s.chars().count() as f32;
	assert_eq!(two_lines("あい うえお", 100.0, 10.0, 8.0, w), (vec!["あい うえお".to_string()], 10.0));
	assert_eq!(two_lines("あい うえお", 30.0, 10.0, 8.0, w), (vec!["あい".to_string(), "うえお".to_string()], 8.0));
	assert_eq!(two_lines("あいうえお", 30.0, 10.0, 8.0, w).0.len(), 1, "no space: one line, shrunk by the renderer");
}
