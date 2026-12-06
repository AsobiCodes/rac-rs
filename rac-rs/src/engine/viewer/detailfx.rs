//! [PC] Surface detail (rac-rs2#10, build 104; no retail counterpart): a fine detail grain and a bump relief on world surfaces of
//! both games, drawn by `detailfx.wgsl` (included in the level shader `SHADER`; every lit world / moby entry calls `dfx_prep` and
//! its shade lines take `dfx_f`). The player's setting is `crate::detail_option` (Off / Detail / Detail + Bump); this file turns it
//! into the level uniform `u.detail` each frame (`gpu/draw/prepare.rs`). Off and the Classic picture send zero: the shader then
//! leaves `dfx_f` at exactly 1.0, the old picture.

/// The share of the effect on mobys (characters, crates, doors), as the b86 preview's tune.
pub(crate) const MOBY: f32 = 0.5;

/// `u.detail` for a level (`detail_option::level`): x = grain on, y = bump on, z = the moby share, w unused. Zero when Off or when
/// the pass is not Enhanced (`post_on` false: Classic, the split view's Classic half).
pub(crate) fn uniform(level: u8, post_on: bool) -> [f32; 4] {
	match (post_on, level) {
		(false, _) | (_, 0) => [0.0; 4],
		(true, 1) => [1.0, 0.0, MOBY, 0.0],
		_ => [1.0, 1.0, MOBY, 0.0],
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn uniform_per_level_and_classic_is_zero() {
		assert_eq!(uniform(0, true), [0.0; 4]);
		assert_eq!(uniform(1, true), [1.0, 0.0, MOBY, 0.0]);
		assert_eq!(uniform(2, true), [1.0, 1.0, MOBY, 0.0]);
		assert_eq!(uniform(7, true), uniform(2, true), "above the top = Detail + Bump");
		for l in 0..3 {
			assert_eq!(uniform(l, false), [0.0; 4], "Classic: no effect");
		}
	}
}
