//! [PC] Snow & sand sources (build 88 D3b): the listed ground under a point, for the packs' source code (`ground_src`).
use super::*;

impl Gpu {
	/// The listed ground (snow / sand) under world point `p` and its height; None = not listed or no scene.
	pub fn ground_under(&self, p: [f32; 3]) -> Option<(crate::ground_rows::GroundKind, f32)> {
		self.scene.as_ref().and_then(|s| s.ground.under(p))
	}

	/// [b132 K] `ground_under` for the crater accept: listed sand / dirt under a decal (an unlisted face just over it) answers None.
	pub fn ground_under_open(&self, p: [f32; 3]) -> Option<(crate::ground_rows::GroundKind, f32)> {
		self.scene.as_ref().and_then(|s| s.ground.under_open(p))
	}

	/// [b104] RV2-F3: the scene lists any snow / sand ground (false = no scene yet or none listed): `ground_src::field` skips its work.
	pub fn has_ground(&self) -> bool {
		self.scene.as_ref().is_some_and(|s| !s.ground.is_empty())
	}
}
