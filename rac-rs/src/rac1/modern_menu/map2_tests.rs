//! Tests of the Modern 2.0 planet map / mission list (`map2.rs`): the same pictures and keys as 1.0, in the 2.0 content area under the tab row.
use super::{build, Built, Facts, KeyRow, Stage};
use crate::retail::map_seen::Seen;
use rac_engine::ui::font::FontMeasure;
use rac_engine::ui::input::{Device, GlyphSet};
use rac_engine::ui::kit::shell::Shell;
use rac_engine::ui::skin::{scoped, Skin};

fn page(stage: Stage, settled: bool) -> Built {
	let keys: Vec<KeyRow> = (0..6).map(|i| KeyRow { text: format!("Key {i}"), bit: if i == 4 { 0 } else { 0x10 << i } }).collect();
	let tabs: Vec<String> = ["Weapons", "Items", "Map"].iter().map(|s| s.to_string()).collect();
	let t = |id: u32| if (0x4ecc..=0x4ee0).contains(&id) { "Planet".to_string() } else { String::new() };
	let f = Facts { stage, seen: Some(Seen { planet: Some(3), unknown: false }), gold: Some((1, 3)), text: &t, keys: &keys, shell: Shell::default(), tabs: &tabs, lang: 0, device: Device::Keyboard, glyphs: GlyphSet::PlayStation, settled };
	build(&f, &FontMeasure)
}

#[test]
fn v2_keeps_the_pictures_and_keys() {
	for stage in [Stage::Map, Stage::Missions] {
		for settled in [true, false] {
			let v1 = scoped(Skin::V1, || page(stage, settled));
			let v2 = scoped(Skin::V2, || page(stage, settled));
			assert_eq!(v1.holes.len(), v2.holes.len());
			// the same crops in the same order (the uv of each picture), only placed elsewhere
			assert!(v1.holes.iter().zip(&v2.holes).all(|(a, b)| a.1 == b.1));
			assert_eq!(v1.acts.iter().map(|a| a.0).collect::<Vec<_>>(), v2.acts.iter().map(|a| a.0).collect::<Vec<_>>());
			assert_eq!(v1.map_tab, v2.map_tab);
			assert!(!v2.prims.is_empty() && v1.prims != v2.prims);
		}
	}
}

/// [b102 R1T] The 2.0 tab row ends above the kit's content top (`SIDE_PANEL.y`): every picture and click rect of the page sits in
/// the content area (x 107..1193), the pictures and key cells above its bottom, the hint row above the frame's bottom bar.
#[test]
fn v2_stays_under_the_tab_row() {
	use rac_engine::ui::kit::skin2::grid::{GRID_AREA, SIDE_PANEL};
	let (top, bottom, left, right) = (SIDE_PANEL.y, SIDE_PANEL.y + SIDE_PANEL.h, GRID_AREA.x, SIDE_PANEL.x + SIDE_PANEL.w);
	for stage in [Stage::Map, Stage::Missions] {
		let v2 = scoped(Skin::V2, || page(stage, true));
		assert!(!v2.holes.is_empty() && !v2.acts.is_empty());
		for (r, _) in &v2.holes {
			assert!(r.y >= top && r.y + r.h <= bottom && r.x >= left && r.x + r.w <= right, "{stage:?} hole {r:?}");
		}
		for (bit, r) in &v2.acts {
			let low = if stage == Stage::Missions { 692.0 } else { bottom };
			assert!(r.y >= top && r.y + r.h <= low && r.x >= left - 8.0 && r.x + r.w <= right + 8.0, "{stage:?} act {bit:#x} {r:?}");
		}
	}
}

#[test]
fn v1_is_unchanged_by_the_switch() {
	let a = scoped(Skin::V1, || page(Stage::Map, true));
	let b = page(Stage::Map, true);
	assert_eq!(a.prims, b.prims);
}
