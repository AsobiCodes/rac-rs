//! [PC] [b134 WC2] R&C1 tunes of a shared engine look (engine viewer/wfx/look_blast.rs) done on the parts the engine made. The
//! engine's per-look numbers are `RAC_TUNE` knobs only (a row cannot pass its own defaults), so a row whose retail shot leaves less
//! smoke than the engine's default, or no soot at all, reshapes the parts here: the smoke of the blast lives shorter and is thinner,
//! the dark alpha-over debris goes. Everything else (order, kinds, sizes, colours) stays the engine's. Pure (the tests feed it).

use rac_engine::viewer::wfx::rows::{Class, Look, Part, When};

/// What to change on a look's blast (its Death parts).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Reshape {
	/// Life factor of the blast's smoke (the cloud and the puffs).
	pub smoke_life: f32,
	/// Opacity factor of the blast's smoke.
	pub smoke_alpha: f32,
	/// Drops the dark alpha-over debris of the blast (the additive embers stay).
	pub no_debris: bool,
}

impl Reshape {
	pub(crate) const NONE: Reshape = Reshape { smoke_life: 1.0, smoke_alpha: 1.0, no_debris: false };
}

fn blast_smoke(p: &Part) -> bool {
	p.when == When::Death && p.class == Class::Smoke
}

fn blast_debris(p: &Part) -> bool {
	p.when == When::Death && p.class == Class::Debris && !p.additive
}

/// The parts of `parts` reshaped by `s`.
pub(crate) fn parts(parts: &[Part], s: Reshape) -> Vec<Part> {
	parts
		.iter()
		.filter(|p| !(s.no_debris && blast_debris(p)))
		.map(|p| {
			let mut p = *p;
			if blast_smoke(&p) {
				p.life *= s.smoke_life;
				for c in &mut p.colour {
					c[3] *= s.smoke_alpha;
				}
			}
			p
		})
		.collect()
}

/// `look` reshaped by `s` (a new look, built once per row: the rows are built once).
pub(crate) fn look(look: &'static Look, s: Reshape) -> &'static Look {
	if s == Reshape::NONE {
		return look;
	}
	let v = parts(look.parts, s);
	Box::leak(Box::new(Look { name: look.name, parts: Box::leak(v.into_boxed_slice()) }))
}
