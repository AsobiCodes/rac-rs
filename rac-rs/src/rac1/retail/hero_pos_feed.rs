//! [PC] TEST ONLY: `RAC_RETAIL_HEROPOS=FIELD:x,y,z[;FIELD:x,y,z...]` puts the hero at a world position at the start of retail
//! field FIELD (R&C1 USA has no savestates, so a hidden run could not reach a given spot). Unset = no read, no write: game RAM
//! is the build 126 game's. The address goes through `disc::va`, so PAL, USA and JP each get their own hero vector.
//!
//! Retail facts [C]: the hero's position vector is 0x13f3d0 (x, y, z floats; PAL address, as strafe.rs / modcam.rs `HERO_POS`).
//! Nothing else is written: the other hero words that hold a position (0x13f410 / 0x13f420, the weapon-target copies in
//! `decomp/notes/hero_movement.md`) are rebuilt by retail from this vector every field. [I] retail's collision then pulls the
//! hero onto the ground below, so give a z a little above the floor.

use super::disc::va;

const HERO_POS: u32 = 0x13f3d0;

/// One teleport: the field it happens at and the position.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step {
	pub field: u32,
	pub pos: [f32; 3],
}

/// Parses `FIELD:x,y,z;FIELD:x,y,z` (spaces allowed); any bad entry makes the whole value None.
pub fn parse(s: &str) -> Option<Vec<Step>> {
	let mut out = Vec::new();
	for item in s.split(';').map(str::trim).filter(|i| !i.is_empty()) {
		let (f, p) = item.split_once(':')?;
		let mut it = p.split(',').map(|v| v.trim().parse::<f32>());
		let (x, y, z) = (it.next()?.ok()?, it.next()?.ok()?, it.next()?.ok()?);
		if it.next().is_some() || ![x, y, z].iter().all(|v| v.is_finite()) {
			return None;
		}
		out.push(Step { field: f.trim().parse().ok()?, pos: [x, y, z] });
	}
	if out.is_empty() {
		None
	} else {
		Some(out)
	}
}

fn steps() -> &'static Option<Vec<Step>> {
	static S: std::sync::OnceLock<Option<Vec<Step>>> = std::sync::OnceLock::new();
	S.get_or_init(|| {
		let v = std::env::var("RAC_RETAIL_HEROPOS").ok()?;
		let r = parse(&v);
		if r.is_none() {
			eprintln!("retail: RAC_RETAIL_HEROPOS ignored (want FIELD:x,y,z;...): {v}");
		}
		r
	})
}

/// Start of retail field `field` (before it runs): writes the position when a step names this field.
pub fn pre_field(m: &mut ee_oracle::Machine, field: u32) {
	let Some(list) = steps() else { return };
	for s in list.iter().filter(|s| s.field == field) {
		let a = va(HERO_POS);
		for (i, v) in s.pos.iter().enumerate() {
			m.cpu.mem.wr32(a + 4 * i as u32, v.to_bits());
		}
		eprintln!("retail: HEROPOS field {field}: hero set to {:.2} {:.2} {:.2} (at {a:#x})", s.pos[0], s.pos[1], s.pos[2]);
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn parses_one_and_many() {
		assert_eq!(parse("5000:119,287,119.5"), Some(vec![Step { field: 5000, pos: [119.0, 287.0, 119.5] }]));
		let v = parse(" 10:1.5,-2,3 ; 20:0,0,0 ;").unwrap();
		assert_eq!(v.len(), 2);
		assert_eq!(v[0].pos, [1.5, -2.0, 3.0]);
		assert_eq!(v[1].field, 20);
	}

	#[test]
	fn rejects_bad_input() {
		for bad in ["", ";", "5000", "5000:1,2", "5000:1,2,3,4", "x:1,2,3", "5:1,2,a", "5:1,2,NaN", "5:1,inf,3", "-5:1,2,3"] {
			assert_eq!(parse(bad), None, "{bad}");
		}
	}
}
