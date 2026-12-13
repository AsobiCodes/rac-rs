//! Tests of the Modern 2.0 Quick Select page (`pause_quick2.rs`): same cells / targets / ring contract as 1.0, the selection is gold.
use super::super::pause_grid_tests::{extra, grid, view, weapons, GRID};
use super::super::pause_tests::{facts, text_of};
use super::*;
use crate::retail::menu_model::extra::{GridCell, RingFacts};
use rac_engine::ui::kit::skin2::col;
use rac_engine::ui::prim::Prim;
use rac_engine::ui::skin::{scoped, scoped_cards, Skin};

fn built() -> GridBuilt {
	let (w, g) = (weapons(), grid(GRID + 0x100, 2, 3, (0..6u8).map(|k| GridCell { id: 20 + k, kind: 0, owned: k % 2 == 0, ammo: None }).collect()));
	let v = view(Page::QuickSelect, &[w.clone(), g.clone()], &[0, 0], 0, None);
	let mut x = extra(vec![w, g]);
	x.ring = Some(RingFacts { addr: 0x1b34e8, cursor: 2, ids: [10, 22, 0, 0, 0, 0, 0, 0] });
	build(&facts(&v, &x, &text_of)).expect("builds")
}

#[test]
fn the_2_0_page_keeps_the_contract_and_hits_the_ring() {
	for run in [0, 1] {
		let f = || {
			let g = built();
			assert_eq!(g.cells.len(), 21);
			assert_eq!(g.targets[15], Some((GRID + 0x100, 0)));
			let r = g.ring.as_ref().expect("ring");
			for i in 0..8usize {
				assert_eq!(r.slot_at(r.slots[i].cx(), r.slots[i].cy()), Some(i as u32));
			}
			assert!(g.cells.iter().all(|c| c.x >= 100.0 && c.right() <= 720.0), "cells stay in the grid area");
			assert!(g.button.is_some());
			assert!(g.prims.iter().any(|p| matches!(p, Prim::Text(t) if t.colour == col::GOLD_LIGHT)), "item name in gold");
		};
		if run == 0 { scoped(Skin::V2, f) } else { scoped(Skin::V2, || scoped_cards(true, f)) }
	}
}

#[test]
fn quick_select_cells_start_under_the_section_line_and_fit_the_area() {
	for cards in [false, true] {
		let run = || {
			let g = built();
			let (top, bottom) = g.cells.iter().fold((f32::MAX, f32::MIN), |a, c| (a.0.min(c.y), a.1.max(c.bottom())));
			assert!(top >= 244.0, "cells start under the section line (y 219), top {top}");
			assert!(bottom <= 640.0, "cells end above the hints footer, bottom {bottom}");
			assert!(g.cells.iter().all(|c| c.x >= 107.0 && c.right() <= 718.0));
		};
		scoped(Skin::V2, || if cards { scoped_cards(true, run) } else { run() });
	}
}
