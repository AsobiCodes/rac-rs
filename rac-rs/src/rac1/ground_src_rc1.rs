//! [PC] Snow & sand sources of R&C1 (build 88 D3b): the game-neutral core lives in `rac_engine::ground_src`; this file maps R&C1's
//! blasts and mobys to it.
pub use rac_engine::ground_src::*;

/// One game frame of R&C1 (`frames` = the level frame counter): the hero and the mobys the game drew go to the core with the listed
/// ground of the engine's scene.
pub fn game_field(g: &rac_engine::viewer::Gpu, level: u32, frames: u64, hero: Option<[f32; 3]>, movers: &[(u32, [f32; 3], f32)]) {
	let inp = Inputs { hero, movers, no_ground: !g.has_ground(), ..Inputs::default() };
	field_open(level, frames, &inp, &|p| g.ground_under(p), &|p| g.ground_under_open(p));
}
