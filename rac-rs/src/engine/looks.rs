//! A game's per-level looks (engine split stage E2 batch 5, 2026-10-26: the per-planet tables moved out of the effect code into
//! the game pack). The effects ask `get()` which draws of a level are water, lava, mud, sludge or ice, where its sky paints a
//! sun, which sky shells turn, how its clouds, stars and fog look; a game pack fills a `Looks` (R&C1: rac1/planet_looks.rs) and
//! hands it over in its `Pack`. Without a game (`NONE`) every level keeps its retail look: no liquids or ice, no painted sun,
//! no turning shells, the retail sky (no volumetric clouds), the fog from the retail fog alone. Level = the loaded level index.

/// The fog floor's defaults (engine/viewer/volfog/floor.rs): a cell's ground reach in cells, the least soft height.
pub use crate::viewer::volfog::floor::{REACH as FLOOR_REACH, SOFT_MIN as FLOOR_SOFT_MIN};

/// A liquid that is no water: the look of `fs_water` (its flow slot, engine/viewer/waterfx/levels.rs) a level ocean or a
/// terrain liquid takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Liquid {
	Lava,
	Mud,
	Sludge,
}

/// A frozen pool layer, held still: opaque, or clear like still water.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frozen {
	Opaque,
	Clear,
}

pub struct Looks {
	// Water (engine/viewer/waterfx/levels.rs, shore_ref.rs).
	/// The level ocean is this liquid, not water.
	pub ocean_liquid: fn(usize) -> Option<Liquid>,
	/// The level ocean is a fog sheet (the Enhanced water pass leaves it as retail draws it).
	pub fog_sheet_ocean: fn(usize) -> bool,
	/// A liquid drawn as level terrain: its terrain texture index (tfrag face key) and kind.
	pub terrain_liquid: fn(usize) -> Option<(u32, Liquid)>,
	/// The queue-C pool strips that are water, by fx texture.
	pub pool_water_tex: fn(usize) -> &'static [usize],
	/// Pool strips (level, fx texture, additive, FIX) with the cold look, and those held still as ice.
	pub cold_pool: fn(usize, usize, bool, u8) -> bool,
	pub frozen_pool: fn(usize, usize, bool, u8) -> Option<Frozen>,
	/// The fx textures of a sea, a pond and falling water drawn as effect quads, and of a river.
	pub sea_fx_tex: fn(usize) -> &'static [usize],
	pub pond_fx_tex: fn(usize) -> &'static [usize],
	pub fall_fx_tex: fn(usize) -> &'static [usize],
	pub river_fx_tex: fn(usize) -> Option<usize>,
	/// The level's world strips are water.
	pub strips_are_water: fn(usize) -> bool,
	/// The measured tide (lowest, highest plane) of the level's sea.
	pub known_tide: fn(usize) -> Option<(f32, f32)>,
	/// The fogged water quads hold several water meshes at different heights (R&C2: the sea plus small program-10 meshes): the
	/// water pass takes each run of quads at one height as its own draw with its own flat plane (waterfx/draws.rs `height_runs`).
	pub split_water_quads: fn(usize) -> bool,
	/// [PC] b132 V: a fogged water quad (`Gpu::water_quads`) whose vertex colour (rgb, GS byte / 128) is this is no water (R&C2:
	/// Snivelak's lava sea, one program-10 grid like the seas): it is drawn as retail blends it (its additive GS layers add,
	/// gpu/part_pipes.rs `FOG_ADD_PIPE`) and never goes to the water pass (no Enhanced water look, no mirror plane, no tide).
	pub water_quad_retail: fn(usize, [f32; 3]) -> bool,
	/// [PC] b133 LV1 Enhanced lava (viewer/lavafx): a fogged water quad whose vertex colour (rgb, GS byte / 128) is this is LAVA: each
	/// height run of such quads gives the Enhanced lava a box (R&C2: the kept lava grid of Snivelak / Tabora). False: none.
	pub water_quad_lava: fn(usize, [f32; 3]) -> bool,
	/// [PC] b133 LV1: the level's Enhanced lava tuning (plate size, flow, the light on the rock); None = `LavaStyle::DEFAULT`.
	pub lava_style: fn(usize) -> Option<LavaStyle>,
	/// [b126 Q4g] The fogged water quads draw where retail draws its water: after the terrain and tie passes, BEFORE the moby batches
	/// (gpu/draw/pass_world.rs `batch_order`). R&C2: program 10 runs after programs 5 / 6 / 7 and before 3 / 11, and writes no Z
	/// (TEST ATST NEVER + AFAIL FB_ONLY) [C: b126/Q4g/gifz.py on Dobbo fg1 0372], so a blended (no-Z) moby texel over the water is
	/// drawn over it, not painted out by it (rac-rs#133). False (R&C1: queue A / B water after the moby pass): after `pass_world`.
	pub water_before_mobies: fn(usize) -> bool,
	// The sky (post.rs, gpu/lighting.rs, gpu/sky_water.rs, star.rs, starfield.rs, volclouds/params.rs).
	/// The direction towards the sun the level's sky paints.
	pub sky_sun: fn(usize) -> Option<[f32; 3]>,
	/// A level whose sky paints no sun the pack knows (`sky_sun` None): Sun rays come from the level's key light instead (the light
	/// Dynamic shadows take, sunshadow.rs `key_light`: the brighter of light 0's pair, off below the horizon or when dim).
	pub rays_from_key: fn(usize) -> bool,
	/// [PC] b131 PFA: the sun disc the sky paints, where the pack's `sky_sun` is another direction (R&C2: `sky_sun` is the sun the
	/// world's painting follows, used for the cast shadows; the sky's disc can stand elsewhere, Aranos 2: painting az 5, sky disc
	/// az 198). [b132 D, docs only] It feeds everything the player SEES in the sky, not only Sun rays: `viewer/post.rs disc_sun`
	/// (= `rays_sun` else `sky_sun`) drives the Sun rays, the fog's glow (volfog phase) and the sky model's (clouds') sun. Shadows
	/// and shading keep `sky_sun` / the key light. None: all of those take `sky_sun` (rays then `rays_from_key`).
	pub rays_sun: fn(usize) -> Option<[f32; 3]>,
	/// The Enhanced sun (shadows, sky map, fog, clouds) follows the painted sun; `sky_key_lit`: the Enhanced shading too (light
	/// slot 0 of the frame uniforms: moby and hero shading, Metal highlights on the world and mobys, fog glow, smoke).
	pub sky_key: fn(usize) -> bool,
	pub sky_key_lit: fn(usize) -> bool,
	/// Of the `sky_key` levels, those whose water sky map (waterfx/skymap.rs: the water's shading from the ground towards the sun)
	/// follows the painted sun too; the others keep retail's key light there (an approved water look stays as it was).
	pub sky_key_water: fn(usize) -> bool,
	/// The z angle of a sky shell (level, shell, game frame), None for a shell that keeps its orientation.
	pub shell_angle: fn(usize, usize, u32) -> Option<f32>,
	/// The face key (without wrap bits) of the sky patch the animated star takes over.
	pub star: fn(usize) -> Option<u32>,
	/// The star field's twinkle dip depth.
	pub twinkle: fn(usize) -> f32,
	/// The cloud look (None: the retail sky stays), the retail sky shell draws the cloud sky replaces (a bit per draw), and
	/// whether it draws its own sun disc.
	pub clouds: fn(usize) -> Option<CloudLook>,
	/// [b137 R] The level's rain for the Enhanced rain (viewer/rainfx) when the game's own streaks are not found in the frame's lines.
	pub rain: fn(usize) -> Option<crate::viewer::rainfx::RainLook>,
	pub sky_mask: fn(usize) -> u64,
	pub sun_disc: fn(usize) -> bool,
	/// A level with no sun to cast from (space and the ship insides under their roofs): Dynamic shadows draw no cascades there
	/// and the retail shadows stay (sunshadow.rs `casts`).
	pub sunless: fn(usize) -> bool,
	/// A level whose world (terrain, ties, shrubs) casts no Dynamic shadow, only the mobys do: its baked colours do not follow
	/// the key light (R&C2: light 0 lights the mobys; trees and roofs would lay one slab over painted-lit ground, rac2/looks.rs).
	pub sun_mobys_only: fn(usize) -> bool,
	/// [PC] b103 W: on a `sun_mobys_only` level, the objects that cast besides the mobys the pack lists: every tie and every
	/// moby whose world sphere is no bigger than these radii (crates, posts, railings, machines); terrain, shrubs, the world batch
	/// and bigger ties / mobys still cast nothing (their shadows are painted). None: only the listed mobys (sunshadow.rs `lists`).
	pub sun_small_casters: fn(usize) -> Option<SmallCasters>,
	/// [PC] b103 W2 (R&C2 report R60, big buildings cast like R&C1): the lowest elevation (sine) the sun cascades' light may stand at on
	/// `level`; 0 or anything under the engine's own floor (sunshadow.rs `MIN_RISE`, 35 deg) keeps that floor. A steeper light keeps
	/// a tall building's shadow near its foot instead of laying it over a whole square the level paints lit.
	pub sun_min_rise: fn(usize) -> f32,
	/// [PC] b103 W4 (R60 rest): a world surface (terrain, tie, shrub) that faces away from the cascades' light takes no cast shadow
	/// on `level` (sunrecv.wgsl `sun_baked`, smooth over N.L 0..0.25 of the drawn face): its baked colour already holds that side's
	/// shade, and under a raised key light a wall facing away stood in its own shadow (R&C2 Endako 0145). Grass keeps its shadow.
	pub sun_face_test: fn(usize) -> bool,
	// The fog (volfog/density.rs, volfog/floor.rs).
	/// Open-air haze 0..1 on top of the retail fog weight, and the highest world z the fog pool's top may stand at.
	pub air: fn(usize) -> f32,
	/// A level whose fog volume keeps the retail fog's shape: the sky stays clear (retail never fogs the sky: a sky pixel gets no
	/// march and no floor, volfog/scatter.rs `end_depth`, volfog.rs `fs_apply`) and the march starts at the retail fog's near
	/// distance (retail fogs nothing nearer, scatter.rs `fs_march`). R&C2: its fog colours do not match its skies (rac2/looks.rs).
	pub retail_fog_shape: fn(usize) -> bool,
	pub pool_cap: fn(usize) -> f32,
	/// The fog floor's shape, and whether the level's bottom is a liquid (no floor).
	pub fog_floor: fn(usize) -> FogFloor,
	pub liquid_bottom: fn(usize) -> bool,
	// Ice and vegetation (icefx.rs, vegfx/).
	/// The ice textures: (tie keys, shrub keys).
	pub ice_keys: fn(usize) -> (&'static [u32], &'static [u32]),
	/// A dark swamp level (its plants grow on any ground texture), a level whose waters are natural (sea plants).
	pub swamp: fn(usize) -> bool,
	pub natural_water: fn(usize) -> bool,
}

impl Looks {
	/// A `sky_key_lit` level whose water does not follow the painted sun (`sky_key_water` false): the water's bed and mirror
	/// passes keep retail's key light in light slot 0 (gpu/lighting.rs `water_uniforms`), so the approved water stays as it was.
	pub fn water_keeps_key(&self, level: usize) -> bool {
		(self.sky_key_lit)(level) && !(self.sky_key_water)(level)
	}
}

/// No game: every level keeps its retail look.
pub const NONE: Looks = Looks {
	ocean_liquid: |_| None,
	fog_sheet_ocean: |_| false,
	terrain_liquid: |_| None,
	pool_water_tex: |_| &[],
	cold_pool: |_, _, _, _| false,
	frozen_pool: |_, _, _, _| None,
	sea_fx_tex: |_| &[],
	pond_fx_tex: |_| &[],
	fall_fx_tex: |_| &[],
	river_fx_tex: |_| None,
	strips_are_water: |_| false,
	known_tide: |_| None,
	split_water_quads: |_| false,
	water_quad_retail: |_, _| false,
	water_quad_lava: |_, _| false,
	lava_style: |_| None,
	water_before_mobies: |_| false,
	sky_sun: |_| None,
	rays_from_key: |_| false,
	rays_sun: |_| None,
	sky_key: |_| false,
	sky_key_lit: |_| false,
	sky_key_water: |_| false,
	shell_angle: |_, _, _| None,
	star: |_| None,
	twinkle: |_| 0.35,
	clouds: |_| None,
	rain: |_| None,
	sky_mask: |_| 0,
	sun_disc: |_| false,
	sunless: |_| false,
	sun_mobys_only: |_| false,
	sun_small_casters: |_| None,
	sun_min_rise: |_| 0.0,
	sun_face_test: |_| false,
	air: |_| 1.0,
	retail_fog_shape: |_| false,
	pool_cap: |_| f32::INFINITY,
	fog_floor: |_| FogFloor::PLAIN,
	liquid_bottom: |_| false,
	ice_keys: |_| (&[], &[]),
	swamp: |_| false,
	natural_water: |_| false,
};

/// [PC] b133 LV1: how a level's Enhanced lava looks (viewer/lavafx). The crust tile (lavafx/lavabook.rgba.z) repeats every `tile`
/// world units and flows along `heading` (radians, world x towards y) by `flow` whole tiles per 512 s (the fire clock's period,
/// so the loop has no seam); the lava lights rock and objects within `reach` units of it, up to `height` above it, at `light` gain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LavaStyle {
	pub tile: f32,
	pub heading: f32,
	pub flow: u32,
	pub reach: f32,
	pub height: f32,
	pub light: f32,
}

impl LavaStyle {
	/// The default look: a 9 m tile (plates about 1.3 m) drifting 5 tiles per 512 s (about 0.09 m/s), light 5 m round, 7 m up.
	pub const DEFAULT: LavaStyle = LavaStyle { tile: 9.0, heading: 0.6, flow: 5, reach: 5.0, height: 7.0, light: 1.0 };
}

/// [PC] b103 W: the largest world-sphere radius (world units) of a tie / a moby that still casts on a `sun_mobys_only` level
/// (`Looks::sun_small_casters`); b103 W2: `f32::INFINITY` = every tie / moby (a moby whose sphere is not known too).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmallCasters {
	pub tie: f32,
	pub moby: f32,
	/// [PC] b103 W6: a tie whose box bottom lies more than this many world units above the eased camera height does not cast
	/// (overhead structures: R&C2 Aranos' Flying Lab ties 10..40 m above the glass corridor laid it dark under the raised light);
	/// `f32::INFINITY` = no such rule. Mobys are not asked.
	pub roof: f32,
	/// [PC] b137 E (R74, R&C2 Endako: the city's towers are terrain, not ties): the terrain pieces cast too, with the same overhead
	/// rule as the ties (a piece whose bounding sphere bottom lies above the roof height casts nothing). Shrubs, the world batch,
	/// clipped props and debris stay out. false = ties and mobys only (b103 W6).
	pub terrain: bool,
}

/// How a planet's sky takes clouds: the mix of the four genera (engine/viewer/volclouds/genera.rs) and their altitudes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CloudLook {
	/// Coverage (0..1) of each genus: cumulus (single heaps of many sizes, from small puffs to towers), stratocumulus (a broad deck
	/// of soft rolls low in the shell), altocumulus (rippled wave bands higher up), cirrus (thin streaks) and cirrocumulus (small
	/// cells in patches) in the veil at the top.
	pub cu: f32,
	pub sc: f32,
	pub ac: f32,
	pub ci: f32,
	pub cc: f32,
	/// Vertical development of the cumulus: 0 flat fair-weather heaps, 0.5 congestus, 1 cumulonimbus towers to the shell's top.
	pub tower: f32,
	/// Cloud shell base and top (the tallest towers), the altocumulus band and the cirrus veil above the level's reference height
	/// (world units).
	pub base: f32,
	pub top: f32,
	pub mid: f32,
	pub high: f32,
	/// Extinction scale (thicker, darker clouds above 1) and the distance of the aerial haze (world units).
	pub density: f32,
	pub haze: f32,
	/// Wind speed (world units per second) and heading (radians).
	pub wind: f32,
	pub heading: f32,
	/// Sun gain and how far the sun's colour leans to the painted sun's hue (0 the key light's colour, 1 the painted hue).
	pub sun: f32,
	pub hue: f32,
	/// 0 day; 1 dusk: dark bodies lit by the sky away from the low sun, the thin fringes catching it.
	pub dusk: f32,
	/// Gain of the dusk ambient (the sky away from the sun lights the bodies).
	pub dusk_amb: f32,
	/// Gain of the sky ambient on the cloud bodies (brighter bodies against a bright hazy sky above 0.9).
	pub amb: f32,
	/// Scale of the cloud fields and shapes (1 = weather tile 14000, shape tile 3000 world units).
	pub size: f32,
	/// Extra cumulus coverage of the far band low in the sky (on top of `cu`).
	pub farcov: f32,
	/// Grade of the sky model (0 the painted sky's colours; 1 paler, softer, hazier toward the horizon).
	pub pale: f32,
	/// Exposure of the cloud light, and extra soft multi-scattered light in the bodies (softer, lower-contrast shading).
	pub expo: f32,
	pub soft: f32,
	/// The main light's colour in place of the level key light's (night: a cool moonlight; storm: a flat grey), or None.
	pub tint: Option<[f32; 3]>,
	/// Cumulonimbus form (1 on the storm levels: leaning towers of their own height and width with cauliflower crowns, all on the
	/// shell's base; 0 the fair-weather towers of the heaps), the fringe light's gain (times `dusk`), the silver lining (1 the full
	/// forward glow toward the sun, 0 none: an overcast), the undersides' light (below 1 darker) and how soft the cloud surfaces are
	/// (0 crisp painted masses; above 0 diffuse, no hard edges).
	pub form: f32,
	pub rim: f32,
	pub lining: f32,
	pub under: f32,
	pub feather: f32,
}

/// One level's floor shape (2026-10-25, user: "Eudora needs higher fog", "Kerwan's buildings float"): `lift` raises the clear top,
/// `soft` is the least soft height, `cap` the most (a short soft top = a crisp fog deck), `reach` the ground map's reach in cells.
pub struct FogFloor {
	pub lift: f32,
	pub soft: f32,
	pub cap: f32,
	pub reach: usize,
	/// How far the floor's colour is pulled from the retail fog colour toward grey (0..1).
	pub desat: f32,
	/// How far it is then pulled toward `under` (0..1): what retail shows under the level (its sky below the horizon, gamma-space
	/// GS bytes), which its alpha-faded bottoms fade into.
	pub to_under: f32,
	pub under: [u8; 3],
	/// One clear top for the whole level (the level's lowest clear top), not the per-cell ground.
	pub flat: bool,
	/// Extinction scale (x `SIGMA`): a thin floor under a tall soft top fades what goes down into it over many units.
	pub sigma: f32,
	/// > 0: the clear top over the void lies this far over the render geometry's bottom there, not at the nearest ground (`lower_voids`).
	pub void_fade: f32,
}

impl FogFloor {
	/// A plain floor: the fog colour, the least soft height, the ground map's reach.
	pub const PLAIN: FogFloor = FogFloor { lift: 0.0, soft: FLOOR_SOFT_MIN, cap: 1.0e9, reach: FLOOR_REACH, desat: 0.0, to_under: 0.0, under: [0; 3], flat: false, sigma: 1.0, void_fade: 0.0 };
}

#[cfg(any(test, feature = "test-api"))]
thread_local! {
	static TEST: std::cell::Cell<Option<&'static Looks>> = const { std::cell::Cell::new(None) };
}

/// Tests: runs `f` with `looks` as this thread's looks.
#[cfg(any(test, feature = "test-api"))]
pub(crate) fn with<R>(looks: &'static Looks, f: impl FnOnce() -> R) -> R {
	TEST.with(|t| t.set(Some(looks)));
	let r = f();
	TEST.with(|t| t.set(None));
	r
}

/// The game's looks (`Pack::looks`), or `NONE`.
#[inline]
pub fn get() -> &'static Looks {
	#[cfg(any(test, feature = "test-api"))]
	if let Some(l) = TEST.with(|t| t.get()) {
		return l;
	}
	crate::pack::get().looks
}
