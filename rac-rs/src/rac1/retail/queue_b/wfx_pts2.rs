//! [PC] [b133 WD2] The weapon-effect kit's view of four more queue-B / queue-A weapon draws (engine viewer/wfx; rac1/wfx_suck.rs,
//! wfx_morph.rs, wfx_taunter.rs, wfx_walloper.rs): while the kit wants points (`feed::wanted`), `fill` hands each draw here and the
//! shapes are kept for the field: the Suck Cannon tube's ring vertices, the Taunter rings, the Morph-o-Ray's two centre paths, ring
//! tube, end sparkles and muzzle, the Walloper's swing ribbons and glove flash. The addresses are the ones the retail draws read
//! (queue_b.rs `suck_tube`, `taunter`, `morph`, `walloper`, found by the same helpers [C]). Read only (no RAM write).

use super::*;
use std::sync::Mutex;

/// The Suck Cannon tube: 10 rings of 20 vertices, ring 0 first, and each ring's retail alpha (0..=0x40) as 0..1.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Tube {
	pub rings: Vec<[[f32; 3]; 20]>,
	pub alpha: Vec<f32>,
}

/// One live Taunter ring: slot, centre, the shot direction, the drawn quad's half size (m) and its age share 0..1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TauntRing {
	pub slot: u8,
	pub centre: [f32; 3],
	pub dir: [f32; 3],
	pub half: f32,
	pub t: f32,
}

/// The Taunter rings of a field and their retail colour (1.0 = 0x80).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Taunt {
	pub rings: Vec<TauntRing>,
	pub rgb: [f32; 3],
}

/// The Morph-o-Ray beam: the two 12-point paths, rings 1..=11 of the tube, the tube colour (gold or not, 1.0 = 0x80), the live end
/// sparkles (slot, place) and the muzzle glow's centre.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Morph {
	pub paths: [Vec<[f32; 3]>; 2],
	pub rings: Vec<[[f32; 3]; 20]>,
	pub rgb: [f32; 3],
	pub ends: Vec<(u8, [f32; 3])>,
	pub muzzle: Option<[f32; 3]>,
}

/// The Walloper: (channel, 5 ribbon points, alpha 0..1) per live channel and the glove flash (centre, alpha 0..1).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Wallop {
	pub ribbons: Vec<(u8, Vec<[f32; 3]>, f32)>,
	pub flash: Option<([f32; 3], f32)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Caps {
	pub suck: Option<Tube>,
	pub taunt: Option<Taunt>,
	pub morph: Option<Morph>,
	pub wallop: Option<Wallop>,
}

static CAPS: Mutex<Caps> = Mutex::new(Caps { suck: None, taunt: None, morph: None, wallop: None });

fn wanted() -> bool {
	rac_engine::viewer::wfx::feed::wanted()
}

fn ok(p: [f32; 3]) -> bool {
	p.iter().all(|x| x.is_finite() && x.abs() < 1.0e6)
}

fn rgb(w: u32) -> [f32; 3] {
	[(w & 0xff) as f32 / 128.0, (w >> 8 & 0xff) as f32 / 128.0, (w >> 16 & 0xff) as f32 / 128.0]
}

fn with(f: impl FnOnce(&mut Caps)) {
	if let Ok(mut c) = CAPS.lock() {
		f(&mut c);
	}
}

/// Start of `fill`: a new field.
pub(super) fn begin() {
	with(|c| *c = Caps::default());
}

/// The shapes of the newest field (a copy).
pub(crate) fn caps() -> Caps {
	CAPS.lock().map(|c| c.clone()).unwrap_or_default()
}

fn ring20(m: &Machine, at: u32) -> [[f32; 3]; 20] {
	std::array::from_fn(|j| m.rdv3(at + 0x10 * j as u32))
}

/// `fill` met the Suck Cannon tube draw `f` (queue A or B: kept once).
pub(super) fn suck(m: &Machine, level: u32, f: u32) {
	if !wanted() {
		return;
	}
	let (Some(alpha), Some(verts)) = (hi_lo(m, f, 0x124), hi_lo(m, f, 0x180)) else { return };
	let _ = level;
	let rings: Vec<[[f32; 3]; 20]> = (0..10).map(|i| ring20(m, verts + 0x140 * i)).collect();
	if !rings.iter().all(|r| r.iter().all(|&p| ok(p))) {
		return;
	}
	let alpha = (0..10).map(|i| (m.rd16(alpha + 2 * i) as i16).clamp(0, 0x40) as f32 / 64.0).collect();
	with(|c| {
		c.suck.get_or_insert(Tube { rings, alpha });
	});
}

/// `fill` met the Taunter ring draw `f` with the held moby `held`.
pub(super) fn taunt(m: &Machine, level: u32, f: u32, held: u32) {
	if !wanted() || held == 0 {
		return;
	}
	let Some(TauntSlots { rings, origin, inv, corners, start, end, rgb: col, .. }) = taunt_slots(m, level, f) else { return };
	let dir = set_len(m.rdv3(held + 0xd0), -1.0);
	let o = m.rdv3(origin);
	let (s0, s1, inv) = (m.rdf(start), m.rdf(end), m.rdf(inv));
	// The quad's half size per unit size: the widest corner across the shot (corner rows 1 / 2 = r1 / r2).
	let unit = (0..4u32).map(|q| m.rdv3(corners + 0x10 * q)).map(|v| v[1].abs().max(v[2].abs())).fold(0.0f32, f32::max);
	let mut out = Vec::new();
	for k in 0..10u32 {
		let r = rings + 0xc * k;
		if m.rd16(r + 8) == 0 {
			continue;
		}
		let d = m.rdf(r);
		let t = ((m.rd16(r + 4) as i16) as f32 * inv).clamp(0.0, 1.0);
		let centre: [f32; 3] = std::array::from_fn(|i| o[i] + dir[i] * d);
		let half = (s0 + (s1 - s0) * t) * unit;
		if ok(centre) && half.is_finite() && half > 0.0 && half < 200.0 {
			out.push(TauntRing { slot: k as u8, centre, dir, half, t });
		}
	}
	if !out.is_empty() {
		with(|c| c.taunt = Some(Taunt { rings: out, rgb: rgb(m.rd32(col)) }));
	}
}

/// `fill` met the Morph-o-Ray beam draw `f` with the moby `arg`.
pub(super) fn morph(m: &Machine, level: u32, f: u32, arg: u32) {
	if !wanted() {
		return;
	}
	let (s3, s2) = (f + 0xa00, f + 0xc40);
	let g = |base: u32, off: u32| gp_rel(m, level, base, off);
	let (Some(pts1), Some(pts2), Some(gold), Some(col_g), Some(col_n), Some(rings)) = (hi_lo(m, f, 0x80), hi_lo(m, f, 0xa8), hi_ld(m, f, 0xdc), g(f, 0xe8), g(f, 0xec), hi_lo(m, f, 0x220)) else {
		return;
	};
	let path = |at: u32| (0..12u32).map(|i| m.rdv3(at + 0x10 * i)).collect::<Vec<_>>();
	let paths = [path(pts1), path(pts2)];
	let rings: Vec<[[f32; 3]; 20]> = (1..12u32).map(|i| ring20(m, rings + 0x140 * i)).collect();
	if !paths.iter().flatten().all(|&p| ok(p)) || !rings.iter().all(|r| r.iter().all(|&p| ok(p))) {
		return;
	}
	let mut ends = Vec::new();
	if let (Some(sflag), Some(spos)) = (hi_lo(m, s3, 0xcc), hi_lo(m, s3, 0x10c)) {
		for k in 0..3u32 {
			let p = m.rdv3(spos + 0x10 * k);
			if m.rd32(sflag + 4 * k) != 0 && ok(p) {
				ends.push((k as u8, p));
			}
		}
	}
	let muzzle = match (g(s2, 0x64), hi_lo(m, s2, 0xb0)) {
		(Some(glen), Some(gorig)) if arg != 0 => Some(add(m.rdv3(gorig), set_len(m.rdv3(arg + 0xd0), m.rdf(glen)))).filter(|&p| ok(p)),
		_ => None,
	};
	let col = m.rd32(if m.rd8(gold) != 0 { col_g } else { col_n });
	with(|c| c.morph = Some(Morph { paths, rings, rgb: rgb(col), ends, muzzle }));
}

/// `fill` met the Walloper draw `f` with the held moby `arg`.
pub(super) fn wallop(m: &Machine, level: u32, f: u32, arg: u32) {
	if !wanted() {
		return;
	}
	let (Some(pts), Some(alphas), Some(counts), Some(inten)) = (hi_lo(m, f, 0x14), hi_lo(m, f, 0x0c), lui_lo(m, f, 0x04, 0x34), hi_ld(m, f, 0x54)) else {
		return;
	};
	let k = m.rdf(inten);
	let mut ribbons = Vec::new();
	for i in 0..10u32 {
		if m.rd16(counts + 2 * i) == 0 {
			continue;
		}
		let a = ((m.rd16(alphas + 2 * i) as i16 as f32) * k / 128.0).clamp(0.0, 1.0);
		let p: Vec<[f32; 3]> = (0..5u32).map(|j| m.rdv3(pts + 0x50 * i + 0x10 * j)).collect();
		if a > 0.0 && p.iter().all(|&q| ok(q)) {
			ribbons.push((i as u8, p, a));
		}
	}
	let g = f + 0x6a0;
	let flash = match (gp_rel(m, level, g, 0x04), gp_rel(m, level, g, 0xb0), hi_ld(m, g, 0xc4)) {
		(Some(push), Some(ca), Some(inten2)) if arg != 0 => {
			let c = add(m.rdv3(arg + 0x10), scale(m.rdv3(arg + 0xd0), m.rdf(push)));
			let a = (((m.rd32(ca) as i32 >> 24) as f32) * m.rdf(inten2) / 128.0).clamp(0.0, 1.0);
			(ok(c) && a > 0.0).then_some((c, a))
		}
		_ => None,
	};
	if !ribbons.is_empty() || flash.is_some() {
		with(|c| c.wallop = Some(Wallop { ribbons, flash }));
	}
}
