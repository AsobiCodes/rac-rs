//! Tests of the Modern 2.0 Galactic Map (`ship2.rs`): the click rects, the planet picture's hole and the row set are those of 1.0, the
//! prims differ, 1.0 is untouched by the switch.
use super::{build, Built, Facts, Listing, Row, Stage};
use crate::retail::menu_model::addrs::PlanetFlag;
use crate::retail::menu_model::extra::ShipFacts;
use rac_engine::ui::font::FontMeasure;
use rac_engine::ui::input::{Device, GlyphSet};
use rac_engine::ui::skin::{scoped, Skin};

fn listing() -> Listing {
	let rows = (1..=11u32)
		.map(|p| {
			let enabled = p != 4 && p != 9;
			let (location, name) = if enabled { (format!("Place {p}"), format!("Planet {p}")) } else { (String::new(), "????".to_string()) };
			Row { planet: Some(p), location, name, enabled }
		})
		.collect();
	Listing { item: 0x1234, rows, sel: 2 }
}

fn facts() -> ShipFacts {
	let mut flags = vec![PlanetFlag::default(); 19];
	(flags[1], flags[2]) = (PlanetFlag { unlocked: true, visited: true }, PlanetFlag { unlocked: true, visited: false });
	ShipFacts { flags, gold: (0..19).map(|p| u32::from(p == 1)).collect() }
}

fn page(stage: Stage, device: Device) -> Built {
	let (l, pf) = (listing(), facts());
	let t = |id: u32| if id == 0x4eef { "Play Infobot".to_string() } else { String::new() };
	build(&Facts { list: &l, stage, focus: None, scroll: 0, here: 3, planets: &pf, infobot: true, text: &t, lang: 0, device, glyphs: GlyphSet::PlayStation }, &FontMeasure).expect("builds")
}

#[test]
fn v2_keeps_the_click_rects_and_the_hole() {
	for stage in [Stage::List, Stage::Details] {
		for device in [Device::Keyboard, Device::Pad] {
			let v1 = scoped(Skin::V1, || page(stage, device));
			let v2 = scoped(Skin::V2, || page(stage, device));
			assert_eq!(v1.rows, v2.rows);
			assert_eq!(v1.enabled, v2.enabled);
			assert_eq!(v1.planet, v2.planet);
			assert_eq!(v1.acts.iter().map(|a| a.0).collect::<Vec<_>>(), v2.acts.iter().map(|a| a.0).collect::<Vec<_>>());
			assert_eq!(v1.marks.len(), v2.marks.len());
			assert!(!v2.prims.is_empty() && v1.prims != v2.prims);
		}
	}
}

#[test]
fn v1_is_unchanged_by_the_switch() {
	// the page's twinkle / ring pulse read the display clock: pin it, or two calls a frame apart differ (b103 flake)
	let (a, b) = super::super::ship_anim::with_clock_for_test(5.0, || (scoped(Skin::V1, || page(Stage::List, Device::Pad)), page(Stage::List, Device::Pad)));
	assert_eq!(a.prims, b.prims);
}

#[test]
fn v2_draws_the_frame_and_gold_selection() {
	let v2 = scoped(Skin::V2, || page(Stage::List, Device::Keyboard));
	let words: Vec<String> = v2.prims.iter().filter_map(|p| if let rac_engine::ui::prim::Prim::Text(t) = p { Some(t.text.clone()) } else { None }).collect();
	assert!(words.iter().any(|w| w == "Planet 3"), "the chosen planet is named: {words:?}");
	let gold = rac_engine::ui::kit::skin2::col::GOLD;
	assert!(v2.prims.iter().any(|p| matches!(p, rac_engine::ui::prim::Prim::Text(t) if t.colour == gold)), "a gold text exists");
}
