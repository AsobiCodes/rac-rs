//! [PC] [b133 WC] R&C1's weapon-effect rows for the kit (engine viewer/wfx, `Pack::wfx_rows`; model rac2/wfx_rows.rs): every R&C1
//! weapon's rows joined into one static slice, handed out only while the Graphics row "Weapon effects" is Enhanced (engine wfx_option;
//! `RAC_WFX=0` wins). Original = no rows = the kit stays off, no point is gathered (wfx_feed.rs asks `feed::wanted`) and the game's own
//! effects are drawn. A weapon file adds ONE line to `all` (its `rows()`) and, when it feeds points, one line to wfx_feed.rs `gather`.
//! Pyrocitor stays on the Fire option (fire_look.rs, engine firefx*): no row here.
use rac_engine::viewer::wfx::rows::WfxRow;
use std::sync::OnceLock;

/// Every R&C1 row, whatever the option says.
pub fn all() -> &'static [WfxRow] {
	static ROWS: OnceLock<Vec<WfxRow>> = OnceLock::new();
	ROWS.get_or_init(|| {
		let mut v: Vec<WfxRow> = Vec::new();
		v.extend_from_slice(crate::wfx_explosives::rows()); // [b133 WC] Devastator, Bomb / Mine Glove, Visibomb, R.Y.N.O., Glove of Doom
		v.extend_from_slice(crate::wfx_tesla::rows()); // [b133 WD]
		v.extend_from_slice(crate::wfx_blaster::rows()); // [b133 WD]
		v.extend_from_slice(crate::wfx_suck::rows()); // [b133 WD2]
		v.extend_from_slice(crate::wfx_morph::rows()); // [b133 WD2]
		v.extend_from_slice(crate::wfx_taunter::rows()); // [b133 WD2]
		v.extend_from_slice(crate::wfx_walloper::rows()); // [b133 WD2]
		v
	})
}

/// `Pack::wfx_rows`: the rows while the option is Enhanced, else none.
pub fn rows(_level: usize) -> &'static [WfxRow] {
	if rac_engine::wfx_option::enabled() {
		all()
	} else {
		&[]
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use rac_engine::viewer::wfx::rows::Src;

	/// No two rows follow the same point tag (the kit takes the first row of a tag: a second would never draw).
	#[test]
	fn wfx_point_tags_are_unique() {
		let mut tags: Vec<u8> = all().iter().filter_map(|r| if let Src::Point(t) = r.src { Some(t) } else { None }).collect();
		let n = tags.len();
		tags.sort_unstable();
		tags.dedup();
		assert_eq!(tags.len(), n);
		assert!(n > 0);
	}
}

#[cfg(test)]
#[path = "wfx_light_table_tests.rs"]
mod light_table_tests; // [b137 G]
