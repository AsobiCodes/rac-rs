//! [b137 G] R67: the weapon-light table of every weapon-effect row (`cargo test wfx_light_table -- --nocapture` prints it).
use rac_engine::viewer::wfx::rows::{Kind, When};

fn lit(k: &Kind) -> Option<String> {
	match *k {
		Kind::Light { reach, gain } => Some(format!("point/seg reach {reach:.1} gain {gain:.2}")),
		Kind::LineLight { reach, gain, flick, back, tail } => Some(format!("line reach {reach:.1} gain {gain:.2} flick {flick:.2} back {back} tail {tail:.2}")),
		_ => None,
	}
}

#[test]
fn wfx_light_table() {
	for (i, r) in super::all().iter().enumerate() {
		let lights: Vec<String> = r
			.look
			.parts
			.iter()
			.filter_map(|p| lit(&p.kind).map(|s| format!("{:?} {s} rgb {:.2} {:.2} {:.2} life {:.2}", p.when, p.colour[0][0], p.colour[0][1], p.colour[0][2], p.life)))
			.collect();
		println!("{i:3} {:?} {} hide {} | {}", r.src, r.look.name, r.hide, if lights.is_empty() { "NO LIGHT".to_string() } else { lights.join(" ; ") });
		let _ = When::Live;
	}
}

const ARCS: [&str; 2] = ["tesla arc", "gold tesla arc"];
const BOLTS: [&str; 2] = ["blaster bolt", "gold blaster bolt"];

/// [b138 LG] RV137 n7: the table is checked, not only printed. Every light is finite and reaches somewhere; the weapons the user
/// asked for (R68: arcs lit along their length, bolts with a muzzle light) keep their lights.
#[test]
fn wfx_light_table_assertions() {
	let rows = super::all();
	let mut with_light = 0;
	for r in rows.iter() {
		for p in r.look.parts.iter() {
			if lit(&p.kind).is_some() {
				with_light += 1;
				let (reach, gain) = match p.kind {
					Kind::Light { reach, gain } | Kind::LineLight { reach, gain, .. } => (reach, gain),
					_ => unreachable!(),
				};
				assert!(reach > 0.5 && reach.is_finite() && gain > 0.0 && gain.is_finite(), "{}: reach {reach} gain {gain}", r.look.name);
				assert!(p.colour[0][..3].iter().all(|c| c.is_finite() && *c >= 0.0) && p.colour[0][..3].iter().any(|c| *c > 0.0), "{}: colour", r.look.name);
			}
		}
	}
	assert!(with_light >= 10, "{with_light} lights in the table");
	let has = |name: &str, when: When| rows.iter().filter(|r| r.look.name.contains(name)).any(|r| r.look.parts.iter().any(|p| p.when == when && lit(&p.kind).is_some()));
	for arc in ARCS {
		assert!(has(arc, When::Live), "{arc}: the arc is a Live light along its length");
	}
	for bolt in BOLTS {
		assert!(has(bolt, When::Birth), "{bolt}: the muzzle flash lights the gun");
		assert!(has(bolt, When::Live), "{bolt}: the bolt lights its trail");
	}
}
