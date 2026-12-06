//! Rows that are greyed in the modern Options screen because they do nothing in the situation the menu itself shows (user 2026-11-13:
//! "if something is obsolete in a particular situation like that it should be greyed out"). The engine's `ui::Dead` table: a greyed row
//! stays in place with its value kept, is drawn dim, ignores left / right / click / drag / Reset, and its detail panel names the reason.
//! Only what the code proves is here (audit in `scratch_v052/v052/handoff_J.md`, STAGE 3). A row that needs a switch to be shown at
//! all is hidden by `Needs` instead (Upscale quality, Frame Generation, Lighting-Enhanced effects, Lock-on strength under Lock-on Off).
use rac_engine::ui::{dead_rule, Dead};

/// Render scale: the render size comes from the upscaler while one runs (engine `gpu/rscale.rs` `plan`: `Some(upscaler)` -> its
/// `render_size`, the render scale is read only for `None`). Upscaler row: 0 Off, 1 FSR, 2 DLSS.
/// Fur style: read only with Fur above Off (`viewer/furfx.rs` `fur_draw`: `q > 0`). Fur row: 0 Off .. 3 High.
/// Lock-on strength: used only by the strafe lock-on (`aim.rs` `strafe_lock`, called only while the strafe aim is active, which needs
/// Strafe aiming not Off: `strafe.rs` `enabled`). Strafe row: 0 Raised, 1 Shoulder, 2 Steady, 3 Off.
pub static DEAD: [Dead; 3] = [
	Dead {
		row: "rscale",
		by: "upscaler",
		min: 1,
		max: i32::MAX,
		why: [
			"Not used while an upscaler runs: the Upscaler sets the render size.",
			"Inutilis\u{e9} quand une mise \u{e0} l'\u{e9}chelle est active : elle fixe la taille du rendu.",
			"Wird nicht genutzt, solange hochskaliert wird: Die Hochskalierung legt die Render-Gr\u{f6}\u{df}e fest.",
			"No se usa mientras hay escalado: el escalado fija el tama\u{f1}o del render.",
			"Non usata con l'upscaling attivo: \u{e8} lui a fissare la dimensione del rendering.",
		],
	},
	Dead {
		row: "furstyle",
		by: "fur",
		min: 0,
		max: 0,
		why: [
			"No effect while Fur is Off.",
			"Sans effet tant que la fourrure est d\u{e9}sactiv\u{e9}e.",
			"Ohne Wirkung, solange Fell aus ist.",
			"Sin efecto mientras el pelo est\u{e1} desactivado.",
			"Nessun effetto finch\u{e9} il pelo \u{e8} disattivato.",
		],
	},
	Dead {
		row: "lockon_strength",
		by: "strafe",
		min: 3,
		max: 3,
		why: [
			"No effect while Strafe aiming is Off.",
			"Sans effet tant que la vis\u{e9}e en strafe est d\u{e9}sactiv\u{e9}e.",
			"Ohne Wirkung, solange das Zielen beim Strafen aus ist.",
			"Sin efecto mientras la punter\u{ed}a de strafe est\u{e1} desactivada.",
			"Nessun effetto finch\u{e9} la mira in strafe \u{e8} disattivata.",
		],
	},
];

/// Is `row` greyed for the row values `get` answers (row id -> value, None = unknown)? Pure.
pub fn dead(row: &str, get: &dyn Fn(&str) -> Option<i32>) -> bool {
	dead_rule(&DEAD, row, get).is_some()
}

/// J4: the same rules for the CLASSIC menu's rows (retail-looking pages; `retail/pcext/deadrows.rs` maps the row ids). The row values
/// come from what runs, not from a menu model: the Upscaler that really runs (a refused one is Off), the Fur level, Strafe aiming.
pub fn classic(row: &str) -> bool {
	dead(row, &|k| classic_value(k))
}

/// A modern row id's value as the classic menu's state has it (None = a row the rules do not need here).
fn classic_value(id: &str) -> Option<i32> {
	use crate::retail::pcext;
	match id {
		"upscaler" => Some(rac_engine::viewer::upscale_choice::running_kind() as i32),
		"fur" => Some(pcext::fur_level() as i32),
		"strafe" => Some(if pcext::strafe_on() { 0 } else { 3 }),
		_ => None,
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use rac_engine::ui::model::Model;
	use std::collections::BTreeMap;

	/// The values of the rows by id as a state for `dead`.
	fn state(pairs: &[(&'static str, i32)]) -> impl Fn(&str) -> Option<i32> {
		let m: BTreeMap<&'static str, i32> = pairs.iter().copied().collect();
		move |k| m.get(k).copied()
	}

	fn greyed(pairs: &[(&'static str, i32)]) -> Vec<&'static str> {
		DEAD.iter().map(|d| d.row).filter(|r| dead(r, &state(pairs))).collect()
	}

	#[test]
	fn every_greyed_row_with_its_situation() {
		// Render scale: FSR and DLSS grey it, Off does not.
		assert!(!dead("rscale", &state(&[("upscaler", 0)])));
		assert!(dead("rscale", &state(&[("upscaler", 1)])));
		assert!(dead("rscale", &state(&[("upscaler", 2)])));
		// Fur style: only while Fur is Off.
		assert!(dead("furstyle", &state(&[("fur", 0)])));
		for fur in 1..=3 {
			assert!(!dead("furstyle", &state(&[("fur", fur)])), "fur {fur}");
		}
		// Lock-on strength: only while Strafe aiming is Off (value 3).
		assert!(dead("lockon_strength", &state(&[("strafe", 3)])));
		for strafe in 0..=2 {
			assert!(!dead("lockon_strength", &state(&[("strafe", strafe)])), "strafe {strafe}");
		}
		// An unknown state (no value yet) greys nothing, and no other row is ever greyed.
		assert!(greyed(&[]).is_empty());
		assert!(!dead("fps", &state(&[("upscaler", 2), ("fur", 0), ("strafe", 3)])));
	}

	/// The table names real rows with real values: the Strafe Off value is the row's last one, Upscaler Off its first.
	#[test]
	fn the_table_matches_the_rows() {
		let menu = super::super::menu();
		assert_eq!(menu.validate(), Vec::<String>::new());
		let strafe = menu.find("strafe").unwrap();
		assert_eq!(strafe.values[3], super::super::text::OFF);
		assert_eq!(strafe.values.len(), 4);
		assert_eq!(menu.find("fur").unwrap().values[0], super::super::text::OFF);
		assert_eq!(menu.find("upscaler").unwrap().values[0], super::super::text::OFF);
		for d in menu.dead {
			assert!(menu.find(d.row).is_some() && menu.find(d.by).is_some(), "{} / {}", d.row, d.by);
			assert!(d.why.iter().all(|s| !s.is_empty() && s.len() <= 130), "{}", d.row);
		}
	}

	/// A fresh install (every row at its table default) greys nothing: Upscaler Off, Fur High, Strafe Raised.
	#[test]
	fn a_fresh_install_greys_nothing() {
		let m = Model::new(super::super::menu(), 0);
		let all: Vec<&str> = (0..m.rows.len()).filter(|&i| m.dead(i)).map(|i| m.rows[i].row.id).collect();
		assert!(all.is_empty(), "{all:?}");
	}

	/// In the model: Render scale follows the Upscaler row at once, ignores every input while greyed, keeps its value, and works
	/// again with the old value when the Upscaler goes back to Off.
	#[test]
	fn render_scale_follows_the_upscaler_and_keeps_its_value() {
		let mut m = Model::new(super::super::menu(), 0);
		let (rs, up) = (m.row_index("rscale").unwrap(), m.row_index("upscaler").unwrap());
		m.set_value(rs, 4); // 150 %
		m.take_changes();
		assert!(!m.dead(rs));
		m.set_value(up, 1);
		m.take_changes();
		assert!(m.dead(rs), "greyed at once, without leaving the page");
		m.focus = rs;
		m.step_row(rs, 1);
		m.step_row(rs, -1);
		m.confirm();
		m.step(1);
		m.reset();
		assert_eq!((m.value(rs), m.take_changes().len()), (4, 0), "no input reaches a greyed row; the value is kept");
		m.set_value(up, 0);
		m.take_changes();
		assert!(!m.dead(rs));
		assert_eq!(m.value(rs), 4, "the old value is back");
		m.step_row(rs, 1);
		assert_eq!(m.value(rs), 5, "and it reacts again");
	}

	/// A greyed slider ignores the mouse drag; the detail panel says why.
	#[test]
	fn a_greyed_slider_ignores_the_mouse_and_the_panel_says_why() {
		let mut m = Model::new(super::super::menu(), 0);
		let (ls, st) = (m.row_index("lockon_strength").unwrap(), m.row_index("strafe").unwrap());
		let v = m.value(ls);
		m.set_value(st, 3);
		m.take_changes();
		m.slider_to(ls, 0.0);
		assert_eq!((m.value(ls), m.take_changes().len()), (v, 0));
		assert_eq!(m.dead_rule_of(ls).map(|d| d.row), Some("lockon_strength"));
	}
}
