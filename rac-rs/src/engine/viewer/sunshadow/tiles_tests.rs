use super::*;

#[test]
fn switch_parses() {
	assert!(parse(None) && parse(Some("1")) && parse(Some("")));
	assert!(!parse(Some("0")) && !parse(Some(" 0 ")));
}

/// Every reader truncates `u.sun_q.z` (`i32(...)`): the flag never changes the cascade count.
#[test]
fn flag_keeps_the_cascade_count() {
	for c in 0..=3usize {
		assert_eq!(write_flag(c, true) as i32, c as i32);
		assert_eq!(write_flag(c, false), c as f32);
		assert!(write_flag(c, true).fract() > 0.25 && write_flag(c, false).fract() < 0.25);
	}
}

/// The 3 x 3 tiles around floor(c)'s tile hold every texel in [floor(c) - REACH, floor(c) + REACH].
#[test]
fn grow_covers_the_footprint() {
	assert!(REACH <= TILE && REACH >= 3);
	for f in 0..64i32 {
		let t = f / TILE as i32;
		let (lo, hi) = ((t - 1) * TILE as i32, (t + 2) * TILE as i32 - 1);
		assert!(lo <= f - REACH as i32 && hi >= f + REACH as i32, "texel {f}");
	}
}

/// Receivers read tiles below 0.99 res / TILE; grow reads one raw tile further; both built.
#[test]
fn extents_cover_the_read_tiles() {
	for res in [1024u32, 1536, 2048] {
		let side = super::super::RES / TILE;
		let (raw, grow) = extents(res, side);
		let top = ((0.99 * res as f32).floor() as u32) / TILE;
		assert!(grow > top && raw > top + 1 || raw == side, "res {res}");
		assert!(raw <= side && grow <= side);
	}
}

#[test]
fn the_tile_shader_validates() {
	let m = naga::front::wgsl::parse_str(&wgsl()).expect("wgsl parse");
	naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).expect("valid");
	let s = include_str!("../sunrecv.wgsl");
	assert!(s.contains(&format!("@group(0) @binding({BINDING}) var sun_tile")) && s.contains(&format!(" / {TILE},")));
}
