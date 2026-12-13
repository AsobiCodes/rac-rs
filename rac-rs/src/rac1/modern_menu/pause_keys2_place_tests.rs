//! [JP b21 K] Placement of the 2.0 Controls table: today's rectangle at 16:9 and narrower, moved toward the window's middle on a
//! wider window; draw, `cell_rect` and `hit` read the same shifted geometry.
use super::*;
use rac_engine::ui::kit::scale::Scale;
use rac_engine::ui::kit::skin2::{scoped_window, window_rect};
use rac_engine::ui::skin::{scoped, Skin};

#[test]
fn the_controls_table_moves_toward_the_middle_only_on_wider_than_16_9() {
	let at = |w: u32, h: u32| scoped_window(window_rect(&Scale::fit(w, h)), || scoped(Skin::V2, geo));
	for (w, h) in [(1280, 720), (1920, 1080), (1920, 1200), (1280, 800), (1024, 768)] {
		assert_eq!(at(w, h), keys2::GEO, "{w}x{h}");
	}
	let g = at(2560, 1080);
	assert!((g.px - (keys2::GEO.px + 145.0)).abs() < 0.1, "21:9 px (capped at the centring shift (1280-776)/2-107 = 145) {}", g.px);
	assert!((g.cell1_x - keys2::GEO.cell1_x - (g.px - keys2::GEO.px)).abs() < 0.001 && (g.label_x - keys2::GEO.label_x - (g.px - keys2::GEO.px)).abs() < 0.001);
	let g = at(5120, 1440);
	assert!((g.px + g.pw * 0.5 - 640.0).abs() < 0.1, "32:9 centred");
	// hit finds the shifted cell
	scoped_window(window_rect(&Scale::fit(2560, 1080)), || {
		scoped(Skin::V2, || {
			let r = cell_rect(0, 0);
			assert_eq!(hit(&rows_of(&crate::kbm_actions::TABLE, &rac_engine::input::kbm::Binds::defaults(&crate::kbm_actions::TABLE), 0, false, false), 0, r.cx(), r.cy()), Some((0, 0)));
		})
	});
}
