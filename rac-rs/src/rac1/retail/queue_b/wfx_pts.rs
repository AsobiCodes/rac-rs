//! [PC] [b133 WD] The weapon-effect kit's view of the queue-B weapon draws (engine viewer/wfx; rac1/wfx_tesla.rs): while the kit wants
//! points (`feed::wanted`), `fill` hands each live Tesla Claw beam's main strand here (the same ribbon-1 points `tesla` draws: pvar
//! +0x3e i16 count, the table at `hi_lo(f, 0x60)`, 0x10 bytes a point, 2..=20 points [C: queue_b.rs `tesla`, `tesla_points`]) and
//! wfx_tesla.rs reads the newest field's strands. Read only (no RAM write).

use super::*;
use std::sync::Mutex;

/// The strands of the field `fill` read last.
static TESLA: Mutex<Vec<Vec<[f32; 3]>>> = Mutex::new(Vec::new());

fn wanted() -> bool {
	rac_engine::viewer::wfx::feed::wanted()
}

/// Start of `fill`: a new field.
pub(super) fn begin() {
	if let Ok(mut t) = TESLA.lock() {
		t.clear();
	}
}

/// `fill` met the Tesla Claw draw `f` with argument (moby) `arg`.
pub(super) fn tesla(m: &Machine, f: u32, arg: u32) {
	if !wanted() || arg == 0 {
		return;
	}
	let pvar = m.rd32(arg + 0x78) & 0x01ff_ffff;
	let n = if pvar == 0 { 0 } else { m.rd16(pvar + 0x3e) as i16 as i32 };
	let Some(pts) = hi_lo(m, f, 0x60).filter(|_| (2..=20).contains(&n)) else { return };
	let strand: Vec<[f32; 3]> = (0..n as u32).map(|i| m.rdv3(pts.wrapping_add(0x10 * i))).collect();
	if strand.iter().all(|p| p.iter().all(|x| x.is_finite() && x.abs() < 1.0e6)) {
		if let Ok(mut t) = TESLA.lock() {
			t.push(strand);
		}
	}
}

/// The Tesla strands of the newest field (a copy).
pub(crate) fn tesla_strands() -> Vec<Vec<[f32; 3]>> {
	TESLA.lock().map(|t| t.clone()).unwrap_or_default()
}
