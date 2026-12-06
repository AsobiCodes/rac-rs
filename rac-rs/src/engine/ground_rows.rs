//! [PC] Snow & sand (viewer/groundfx): which terrain textures of a level are snow or sand (`Pack::ground`, default none = nothing runs,
//! zero cost). A row names a texture by its engine identity (`viewer::metal_texture_hash`: FNV-1a over w, h and the RGB of the original
//! decoded texture, before a texture pack replaces it), the same identity the metal tables use.

/// What a listed ground is made of: how deep a print goes, how it refills and what it kicks up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroundKind {
	/// Crisp prints, bright rims, slow refill (about a minute).
	Snow,
	/// Soft-edged prints, low rims, slides back fast (about 12 s).
	Sand,
	/// [b103] R56: firm ground (Novalis paths, Gaspar ash, Oozla mud): a sand crater wearing the dirt texture, sand-style debris,
	/// no prints and no walking puffs (the PS2 shows none on it).
	Dirt,
}

impl GroundKind {
	/// A blast digs a crater in it.
	pub const fn diggable(self) -> bool {
		matches!(self, GroundKind::Sand | GroundKind::Snow | GroundKind::Dirt)
	}

	/// Feet and walkers leave prints / puffs on it.
	pub const fn prints(self) -> bool {
		!matches!(self, GroundKind::Dirt)
	}

	/// Craters, debris and dust behave as sand (no snow layer, no pits, no powder cloud).
	pub const fn sandlike(self) -> bool {
		matches!(self, GroundKind::Sand | GroundKind::Dirt)
	}
}

/// One listed texture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroundRow {
	pub tex: u64,
	pub kind: GroundKind,
}

/// The ground kind of texture `tex` in `rows`; None = not listed.
pub fn kind_of(rows: &[GroundRow], tex: u64) -> Option<GroundKind> {
	rows.iter().find(|r| r.tex == tex).map(|r| r.kind)
}

/// Rows of one kind from a list of texture identities (the packs' tables).
pub const fn row(tex: u64, kind: GroundKind) -> GroundRow {
	GroundRow { tex, kind }
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_listed_texture_has_its_kind_others_none() {
		let rows = [row(1, GroundKind::Snow), row(2, GroundKind::Sand)];
		assert_eq!((kind_of(&rows, 1), kind_of(&rows, 2), kind_of(&rows, 3)), (Some(GroundKind::Snow), Some(GroundKind::Sand), None));
		assert_eq!(kind_of(&[], 1), None);
	}

	#[test]
	fn dirt_digs_like_sand_without_prints() {
		use GroundKind::*;
		let t = |k: GroundKind| (k.diggable(), k.prints(), k.sandlike());
		assert_eq!((t(Snow), t(Sand), t(Dirt)), ((true, true, false), (true, true, true), (true, false, true)));
	}
}
