//! [PC] Weapon effects (b126 B0): the kit a game pack drives with rows (`Pack::wfx_rows`, rows.rs). Per display frame `begin` reads the
//! level's rows (none = returns at once: nothing is taken, nothing drawn, no GPU object made), follows the effect-pool sprites the rows
//! name and the points the pack feeds (feed.rs), makes the looks' parts (parts.rs) on the sprites / points (Live), on the field they
//! appear (Birth) and on the field they are gone (Death, track.rs); `take` holds back the retail sprites of `hide` rows, `settle` gives
//! them back when the kit does not draw this pass, `draw` keeps the frame's cards under the budget (budget.rs) and draws them far to near
//! in the particle pass (gpu.rs, wfx.wgsl). `RAC_WFX=0` = off; the player's row is engine wfx_option.rs (the pack gives no rows while it is Original).

pub mod feed;
pub mod look_arc; // [b133 WD] arcs + plasma bolts on the generated "arcs" layer
pub mod look_blast; // [b133 WA] bombs / rockets / mines / blasts (R&C2 explosives)
pub mod look_bolt; // [PC] b126 L2
pub mod look_energy; // [b133 WB] beam / arc / plasma orb / crackle / shock looks
pub mod look_meteor; // [b126 L1] the Meteor / Lava Gun look
pub mod look_signature; // [b139 WP] R68: strong signature layers
pub mod look_unit; // [b134 W3] units, decoys, blades, pulses, shield bubbles, muzzles, molten stream extras
pub mod look_wave; // [b133 WD2] shock rings, suction tube, twisted ray, swing ribbons on the generated "waves" layer
pub mod rows;
pub(crate) mod atlas;
pub(crate) mod budget;
pub(crate) mod book; // [b133 WA2] the explosion flipbooks (RG8 temperature / opacity)
pub(crate) mod lamp; // [b133 WL] point / segment lights, ranking
mod gpu;
pub(crate) mod parts;
pub(crate) mod track;

use super::firefx::{remove_quad, FireEnv, PartKey};
use super::firefx_gametime::GameClock;
use super::pipe_guard::{self, Effect};
use super::*;
use parts::{Card, Light};
use rows::{When, WfxRow};
use std::collections::BTreeMap;

/// The dev switch (`RAC_WFX=0` = off; the Options row "Weapon effects" works through the pack's rows, engine wfx_option.rs).
fn option() -> bool {
	static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
	*ON.get_or_init(|| std::env::var("RAC_WFX").map_or(true, |v| v.trim() != "0"))
}

/// The kit's state across frames.
#[derive(Default)]
pub struct WeaponFx {
	/// The kit runs this frame (rows, the option, Particles Enhanced, not the Classic half, the shader not refused).
	on: bool,
	/// The kit draws this pass (`settle`).
	drawn: bool,
	rows: &'static [WfxRow],
	/// Per sprite of this frame's list: the row that took it.
	picks: Vec<Option<u16>>,
	/// The retail quads held back this frame, and those given back by the last `settle`.
	held: Vec<(PartKey, [Vertex; 4])>,
	given: Vec<(PartKey, [Vertex; 4])>,
	sprites: track::Tracker,
	points: track::Tracker,
	/// Cards made at a Birth / Death that live on (kit time), and this frame's one-frame cards.
	alive: Vec<Card>,
	frame: Vec<Card>,
	lights: Vec<Light>,
	/// [b133 WL] The camera of this frame (`begin`): the lights are ranked for it (`lights`).
	eye: [f32; 3],
	clock: GameClock,
	epoch: Option<f64>,
	/// Kit time (s since the epoch) and the particle quality (1..=3).
	t: f32,
	q: u8,
	obs: Vec<track::Obs>,
	events: Vec<track::Event>,
	pts: Vec<feed::WfxPoint>,
	/// [b137 G] [b139 LT] Every point key of the newest and the lost fields with the last field it lives in (sorted by key; the newest =
	/// `usize::MAX`), and the skip list cut from it per lost field: kept between frames.
	last_seen: Vec<(u64, usize)>,
	skip_buf: Vec<u64>,
	made: Vec<Card>,
	order: std::cell::RefCell<Vec<Card>>,
	fit_scratch: std::cell::RefCell<Vec<(u32, f32, f32, u32)>>,
	/// [b134 F1] RV133 B n1: `with_lights`' working lists and its output, kept between redraws.
	light_out: std::cell::RefCell<(lamp::Scratch, Vec<lamp::KitLight>)>,
	res: std::cell::OnceCell<Option<gpu::Res>>,
	/// [b130 E] The warm-up draw was made (or the first real draw did it).
	warmed: std::cell::Cell<bool>,
	/// [b135 W1] This frame's cards are uploaded and the ground marks drawn (`draw_marks`): (marks, cards) for `draw`.
	prep: std::cell::Cell<Option<(u32, u32)>>,
	/// [b135 W1] RV134 B n6: the frame's water / lava boxes (look_scorch.rs `set_water`), kept between frames.
	water_boxes: Vec<[f32; 5]>,
}

/// A point's tracker key: (tag, id).
fn point_key(tag: u8, id: u32) -> u64 {
	(tag as u64) << 32 | id as u64
}

fn seed_of(key: u64, frames: u32) -> u32 {
	(key as u32) ^ ((key >> 32) as u32).rotate_left(7) ^ frames.wrapping_mul(0x9e37_79b9)
}

impl WeaponFx {
	fn off(&mut self) {
		self.on = false;
		self.picks.clear();
		self.held.clear();
		self.given.clear();
		self.alive.clear();
		self.frame.clear();
		self.lights.clear();
		self.sprites.forget();
		self.points.forget();
		feed::set_wanted(false);
	}

	/// Start of a display frame (`set_particles`): `sprites` = this frame's sprite list (pool sprites carry `pool`), `fx` = the pool's
	/// per-sprite facts, `eye` = the camera.
	pub(in crate::viewer) fn begin(&mut self, level: usize, sprites: &[crate::prims::Sprite], fx: Option<&crate::fxpool::PoolFx<'_>>, eye: [f32; 3]) {
		let rows = (crate::pack::get().wfx_rows)(level);
		if rows.is_empty() {
			if self.on {
				self.off();
			}
			return;
		}
		self.eye = eye;
		let g = crate::gfx::graphics();
		self.rows = rows;
		self.on = option() && g.particles && crate::splitview::fx(true) && !pipe_guard::off(Effect::Wfx);
		self.held.clear();
		self.given.clear();
		self.picks.clear();
		self.frame.clear();
		if !self.on {
			self.off();
			return;
		}
		feed::set_wanted(rows::has_points(rows));
		if self.clock.update(super::firefx_clock::age(), fx.map(|f| f.frames), crate::field::field_dt() as f64) {
			self.forget();
		}
		let now = self.clock.shown(super::firefx_clock::age());
		let epoch = *self.epoch.get_or_insert(now);
		self.t = (now - epoch) as f32;
		self.q = g.particles_q.clamp(1, 3);
		atlas::prewarm();
		self.lights.retain(|l| l.life > 0.0);
		if rows::has_sprites(rows) {
			self.classify_sprites(sprites, fx);
		}
		if rows::has_points(rows) {
			self.points_frame();
		}
		let t = self.t;
		self.alive.retain(|c| c.alive(t));
		let cap = 2 * budget::cards_cap(self.q);
		if self.alive.len() > cap {
			let over = self.alive.len() - cap;
			self.alive.drain(..over);
		}
		self.lights.retain(|l| l.fade(t) > 0.0);
	}

	/// The pool sprites the rows take (n-th pool sprite = the pool's n-th facts, as firefx `classify`), their Live parts and their
	/// Birth / Death parts.
	fn classify_sprites(&mut self, sprites: &[crate::prims::Sprite], fx: Option<&crate::fxpool::PoolFx<'_>>) {
		let Some(fx) = fx else {
			self.picks.resize(sprites.len(), None);
			return;
		};
		self.obs.clear();
		let mut n = 0usize;
		for sp in sprites {
			let pick = if sp.pool.is_some() {
				let at = n;
				n += 1;
				fx.sprite_types.get(at).and_then(|&ty| {
					let rgb = [sp.colour[0], sp.colour[1], sp.colour[2]];
					let r = rows::find_sprite(self.rows, ty, fx.sprite_texs.get(at).copied(), rgb)?;
					let key = fx.sprite_slots.get(at).copied().unwrap_or(at as u16) as u64;
					self.obs.push(track::Obs { key, row: r as u16, pos: sp.pos, rgb: sp.colour, to: None, normal: None });
					Some(r as u16)
				})
			} else {
				None
			};
			self.picks.push(pick);
		}
		let obs = std::mem::take(&mut self.obs);
		self.spawn(&obs, fx.frames, true);
		self.obs = obs;
	}

	/// The pack's points of this frame (blended between their last two fields) and their parts.
	fn points_frame(&mut self) {
		let pair = feed::snapshot();
		let Some(frames) = pair.frames else { return };
		let mut pts = std::mem::take(&mut self.pts);
		let mut obs = std::mem::take(&mut self.obs);
		pts.clear();
		pair.blended(super::firefx_jet_lerp::alpha(), &mut pts);
		// [b136 W4] The fields the render passed over since the last frame, oldest first, undrawn blended: their one-field points live.
		// [b137 G] RV136 M1: a lost field feeds the tracker (Birth / Death) but makes Live parts (one-frame cards and lights) only for
		// the points the newest field no longer has (a drip, a splash, a muzzle flash): a point living on is drawn once, by the newest.
		// [b139 LT] RV138 n3: one sorted list of (key, last field it lives in) built once; each lost field's skip list is a filtered copy
		// of it (already sorted): no clone + sort per lost field. The newest field counts as the last one.
		let mut last = std::mem::take(&mut self.last_seen);
		let mut skip = std::mem::take(&mut self.skip_buf);
		last.clear();
		if !pair.lost.is_empty() {
			last.extend(pts.iter().map(|p| (point_key(p.tag, p.id), usize::MAX)));
			for (i, (_, points)) in pair.lost.iter().enumerate() {
				last.extend(points.iter().map(|p| (point_key(p.tag, p.id), i)));
			}
			last.sort_unstable();
			last.dedup_by(|b, a| a.0 == b.0 && { a.1 = a.1.max(b.1); true });
		}
		// [b138 LG] RV137 n6: a point alive in several lost fields makes its Live parts in the last of them only.
		for (i, (lost, points)) in pair.lost.iter().enumerate() {
			self.point_obs(points, &mut obs);
			skip.clear();
			skip.extend(last.iter().filter(|k| k.1 > i).map(|k| k.0));
			self.spawn_skip(&obs, *lost, false, &skip);
		}
		self.last_seen = last;
		self.skip_buf = skip;
		self.point_obs(&pts, &mut obs);
		self.spawn(&obs, frames, false);
		self.obs = obs;
		self.pts = pts;
	}

	/// The tracker observations of the pack's points (those no row follows are dropped).
	fn point_obs(&self, pts: &[feed::WfxPoint], obs: &mut Vec<track::Obs>) {
		obs.clear();
		for p in pts {
			let Some(r) = rows::find_point(self.rows, p.tag) else { continue };
			let rgb = p.rgb.unwrap_or([1.0; 3]);
			obs.push(track::Obs { key: point_key(p.tag, p.id), row: r as u16, pos: p.pos, rgb: [rgb[0], rgb[1], rgb[2], 1.0], to: p.to, normal: p.normal });
		}
	}

	/// Live parts on `obs`, then the field's Birth / Death parts (`sprite` = the sprite tracker, else the points').
	fn spawn(&mut self, obs: &[track::Obs], frames: u32, sprite: bool) {
		self.spawn_skip(obs, frames, sprite, &[]);
	}

	/// `spawn`, with no Live parts for the keys in `skip` (sorted): [b137 G] a lost field's points the newest field draws.
	fn spawn_skip(&mut self, obs: &[track::Obs], frames: u32, sprite: bool, skip: &[u64]) {
		let (t, q) = (self.t, self.q);
		let mut made = std::mem::take(&mut self.made);
		made.clear();
		for o in obs.iter().filter(|o| skip.binary_search(&o.key).is_err()) {
			let tracker = if sprite { &self.sprites } else { &self.points };
			let seen = tracker.get(o.key);
			let at = parts::At { pos: o.pos, vel: seen.map_or([0.0; 3], |s| s.vel), to: o.to, normal: o.normal, rgb: o.rgb, hist: seen.map_or(&[][..], |s| s.hist()) };
			for part in self.rows[o.row as usize].look.parts.iter().filter(|p| p.when == When::Live) {
				parts::emit(part, &at, t, q, seed_of(o.key, frames), &mut made, &mut self.lights);
			}
		}
		let mut events = std::mem::take(&mut self.events);
		events.clear();
		let tracker = if sprite { &mut self.sprites } else { &mut self.points };
		tracker.field(frames, obs, crate::field::field_dt(), &mut events);
		for ev in &events {
			let (when, s) = match ev {
				track::Event::Birth(s) => (When::Birth, s),
				track::Event::Death(s) => (When::Death, s),
			};
			let Some(row) = self.rows.get(s.last.row as usize) else { continue };
			let o = &s.last;
			let at = parts::At { pos: o.pos, vel: s.vel, to: o.to, normal: o.normal, rgb: o.rgb, hist: s.hist() };
			for part in row.look.parts.iter().filter(|p| p.when == when) {
				parts::emit(part, &at, t, q, seed_of(o.key, frames), &mut made, &mut self.lights);
			}
		}
		self.events = events;
		for c in made.drain(..) {
			if c.life() > 0.0 {
				self.alive.push(c);
			} else {
				self.frame.push(c);
			}
		}
		self.made = made;
	}

	/// A retail pool sprite quad of sprite `si`: held back (true) when its row hides the retail sprite.
	pub(in crate::viewer) fn take(&mut self, si: usize, retail: (PartKey, [Vertex; 4])) -> bool {
		if !self.on {
			return false;
		}
		let Some(Some(r)) = self.picks.get(si).copied() else { return false };
		if !self.rows.get(r as usize).is_some_and(|row| row.hide) {
			return false;
		}
		self.held.push(retail);
		true
	}

	/// Layer geometry replaced by fed points gets the same per-pass fallback as
	/// pool sprites. Called after begin and before the first settle of the redraw.
	pub(in crate::viewer) fn hold_layer(&mut self, key: PartKey, vertices: [Vertex; 4]) {
		self.held.push((key, vertices));
	}

	/// Before a pass that draws particles (as firefx `settle`): what the last pass gave back goes out again; when the kit does not draw
	/// this pass (`want` false, off, refused), the held retail quads go back into `verts`.
	pub(in crate::viewer) fn settle(&mut self, verts: &mut BTreeMap<PartKey, Vec<Vertex>>, want: bool) {
		*self.prep.get_mut() = None; // [b135 W1] no mark range carries over to a frame whose particle pass did not draw them
		for (key, quad) in self.given.drain(..) {
			if let Some(v) = verts.get_mut(&key) {
				remove_quad(v, &quad);
				if v.is_empty() {
					verts.remove(&key);
				}
			}
		}
		// [b131 E2 m1] Hold the retail quads back only when the kit can really draw (as `draw`): while the atlas worker runs the shot
		// keeps its retail sprites. `ready()` counts asks, so a worker that never ran gives way after 300 passes (one ask per pass; `draw` does not ask again).
		self.drawn = crate::splitview::fx(self.on && want) && !pipe_guard::off(Effect::Wfx) && (self.res.get().is_some() || atlas::ready());
		if self.drawn {
			return;
		}
		for (key, quad) in &self.held {
			verts.entry(*key).or_default().extend(*quad);
		}
		self.given = self.held.clone();
	}

	/// [b135 W1] RV134 B M1: first thing of the particle pass (groups 0 and 2 bound by the caller, before the retail pool runs and the
	/// fire): the ground marks. They darken only the opaque scene under them; the retail fire / sparks / muzzle flashes, firefx flames
	/// and the kit's own cards then blend over a mark as over any ground (drawn after it they were darkened ~90 % for up to 8 s).
	pub(in crate::viewer) fn draw_marks(&self, pass: &mut wgpu::RenderPass<'_>, env: &FireEnv<'_>, cam: &Camera, size: (u32, u32)) {
		self.prep.set(None);
		let Some(res) = self.res_for(env) else { return };
		let Some((m, n)) = self.prepare(res, pass, env, cam, size) else { return };
		res.draw_range(pass, true, 0..m);
		self.prep.set(Some((m, n)));
	}

	/// Inside the particle pass (groups 0 and 2 bound by the caller): this frame's cards, under the budget, far to near. [b135 W1] The
	/// ground marks went first (`draw_marks`); without that call (no caller made it this frame) they draw here, first.
	pub(in crate::viewer) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, env: &FireEnv<'_>, cam: &Camera, size: (u32, u32)) {
		let Some(res) = self.res_for(env) else { return };
		let (m, n) = match self.prep.take() {
			Some(p) => p,
			None => {
				let Some((m, n)) = self.prepare(res, pass, env, cam, size) else { return };
				res.draw_range(pass, true, 0..m);
				(m, n)
			}
		};
		res.draw_range(pass, false, m..n);
	}

	/// The GPU side when the kit draws this pass (made at the first such frame, inside the build guard).
	fn res_for(&self, env: &FireEnv<'_>) -> Option<&gpu::Res> {
		if !self.drawn || env.partfx.soft_bind().is_none() {
			return None;
		}
		// [b128 K] Warm-up (RV127 C m1): the pipeline and the atlas are made on the first frame the kit draws, not mid-game at the
		// first shot (as firefx makes its pipelines at its first on-frame).
		// [b130 E] The atlas chains come from a worker started at the first `begin`: until it is done nothing is made (the render thread
		// would wait for it inside `Res::new`); the kit draws from the first frame after.
		// [b132 D] No `atlas::ready()` here: `drawn` is only set by `settle`, which asked once this pass (asks are counted).
		self.res.get_or_init(|| pipe_guard::guard(env.device, Effect::Wfx, || gpu::Res::new(env))).as_ref()
	}

	/// This frame's cards under the budget, far to near with the ground marks first (`marks_first`), uploaded once: (marks, cards).
	/// No card: the warm-up draw once, None.
	fn prepare(&self, res: &gpu::Res, pass: &mut wgpu::RenderPass<'_>, env: &FireEnv<'_>, cam: &Camera, (width, height): (u32, u32)) -> Option<(u32, u32)> {
		if self.alive.is_empty() && self.frame.is_empty() {
			if !self.warmed.replace(true) {
				res.warm(pass, env, cam, self.t);
			}
			return None;
		}
		self.warmed.set(true);
		let mut order = self.order.borrow_mut();
		order.clear();
		order.extend_from_slice(&self.alive);
		order.extend_from_slice(&self.frame);
		let px_per_m = height as f32 / (2.0 * cam.tan_half.max(1e-3));
		budget::fit(&mut order, &mut self.fit_scratch.borrow_mut(), cam.pos, self.t, px_per_m, width as f32 * height as f32, self.q);
		budget::sort_far_to_near(&mut order, cam.pos, self.t);
		let m = marks_first(&mut order);
		let n = res.upload(env, cam, self.t, &order);
		Some((m.min(n), n))
	}

	/// [b139 LT] `reserve` = slots of the Particles quality's light count the caller fills first (the shield's lights): the kit's split
	/// (lamp.rs `split_budget`) is made on what is left, so chaining them first never cuts it.
	/// `f` of the kit's lights of this frame: place, colour x fade, reach, half segment (lamp.rs `KitLight`), the strongest for the eye
	/// first; none when `on` is false (the warp, Particles off) or the kit is off. [b134 F1] RV133 B n1: kept lists, no Vec per redraw.
	pub(in crate::viewer) fn with_lights<R>(&self, on: bool, reserve: usize, f: impl FnOnce(&[lamp::KitLight]) -> R) -> R {
		if !crate::splitview::fx(on && self.on) {
			return f(&[]);
		}
		let mut held = self.light_out.borrow_mut();
		let (scratch, out) = &mut *held;
		// [b128 K] RV127 C n3: no more than the Particles quality's light count (Low 2, Medium 4). [b133 WL] The strongest for the eye
		// (brightness x screen nearness, lamp.rs `rank`), no longer the first made.
		lamp::strongest_into(&self.lights, self.t, self.eye, super::partfx::light_count(self.q).saturating_sub(reserve), scratch, out);
		f(&out[..])
	}

	/// A swapped world (respawn, savestate, level): nothing carries over.
	pub(in crate::viewer) fn forget(&mut self) {
		self.sprites.forget();
		self.points.forget();
		self.alive.clear();
		self.frame.clear();
		self.lights.clear();
		self.epoch = None;
		feed::clear();
	}
}

/// [b135 W1] The ground marks (wfx.wgsl: glow share < 0) to the front, the rest keeps its far-to-near order (stable); returns their count.
fn marks_first(cards: &mut [Card]) -> u32 {
	cards.sort_by_key(|c| c.g[2] >= 0.0);
	cards.iter().take_while(|c| c.g[2] < 0.0).count() as u32
}

#[cfg(test)]
mod tests {
	use super::*;

	/// [b135 W1] RV134 B M1: the ground marks go to the front (their own draw before the retail particle runs), the other cards keep
	/// their far-to-near order.
	#[test]
	fn marks_go_first_and_the_rest_keeps_its_order() {
		let card = |x: f32, g: f32| Card { p0: [x, 0.0, 0.0, 0.0], g: [0.0, 0.0, g, 4.0], ..Default::default() };
		let mut cards = vec![card(9.0, 0.5), card(8.0, -1.0), card(7.0, 0.0), card(6.0, 1.0), card(5.0, -1.0)];
		assert_eq!(marks_first(&mut cards), 2);
		let xs: Vec<f32> = cards.iter().map(|c| c.p0[0]).collect();
		assert_eq!(xs, vec![8.0, 5.0, 9.0, 7.0, 6.0]);
		let mut none = vec![card(1.0, 0.0)];
		assert_eq!(marks_first(&mut none), 0);
	}

	fn v(x: f32) -> Vertex {
		Vertex { pos: [x, 0.0, 0.0], uv: [0.0; 2], normal: [0.0; 3], colour: [1.0; 4], light: [0.0; 4] }
	}

	fn retail(x: f32) -> (PartKey, [Vertex; 4]) {
		((1, true, 7), [v(x), v(x + 1.0), v(x + 2.0), v(x + 3.0)])
	}

	/// No rows (both games today): begin leaves the kit off, nothing is taken, and settle changes nothing.
	#[test]
	fn no_rows_takes_nothing() {
		let mut w = WeaponFx::default();
		let sprites = vec![crate::prims::Sprite { pos: [0.0; 3], size: 1.0, rot: 0.0, colour: [1.0; 4], tex: 0, additive: true, pool: Some(0), flat: false }];
		w.begin(0, &sprites, None, [0.0; 3]);
		assert!(!w.on);
		assert!(!w.take(0, retail(0.0)));
		let mut verts: BTreeMap<PartKey, Vec<Vertex>> = BTreeMap::new();
		w.settle(&mut verts, true);
		assert!(verts.is_empty() && !w.drawn);
		assert_eq!(w.with_lights(true, 0, |l| l.len()), 0);
	}

	/// Held quads go back when the kit does not draw this pass, and the next pass takes them out again first.
	#[test]
	fn settle_gives_held_quads_back_when_not_drawn() {
		let mut w = WeaponFx::default();
		w.held.push(retail(0.0));
		let mut verts: BTreeMap<PartKey, Vec<Vertex>> = BTreeMap::new();
		w.settle(&mut verts, false);
		assert_eq!(verts.get(&(1, true, 7)).map(|v| v.len()), Some(4));
		w.settle(&mut verts, false);
		assert_eq!(verts.get(&(1, true, 7)).map(|v| v.len()), Some(4), "given back once, not twice");
		w.on = true;
		let _ = atlas::chain(); // the atlas is made: the kit can draw
		w.settle(&mut verts, true);
		assert!(w.drawn && verts.is_empty(), "a drawing pass takes them out again");
	}

	/// Particle setup precedes both split passes. Even if a caller requests the
	/// effect, Classic needs the source geometry and must leave the next pass intact.
	#[test]
	fn split_classic_restores_layer_even_when_effect_is_requested() {
		let mut w = WeaponFx { on: true, ..Default::default() };
		let (key, vertices) = retail(0.0);
		w.hold_layer(key, vertices);
		let _ = atlas::chain();
		let mut verts = BTreeMap::new();
		crate::splitview::set_classic(true);
		w.settle(&mut verts, true);
		crate::splitview::set_classic(false);
		assert!(!w.drawn);
		assert_eq!(verts.get(&key).map(Vec::len), Some(4));
		w.settle(&mut verts, true);
		assert!(w.drawn && verts.is_empty());
	}

	/// [b131 E2 m1] While the atlas is not made (and the kit has no resources) the held retail quads stay in the retail pass.
	#[test]
	fn settle_keeps_retail_quads_while_the_atlas_is_not_ready() {
		if atlas::built() {
			return; // another test made it first: the not-ready window no longer exists in this process
		}
		let mut w = WeaponFx { on: true, ..Default::default() };
		w.held.push(retail(0.0));
		let mut verts: BTreeMap<PartKey, Vec<Vertex>> = BTreeMap::new();
		w.settle(&mut verts, true);
		if !atlas::built() { // (another test may have made it meanwhile)
			assert!(!w.drawn && verts.get(&(1, true, 7)).map(|v| v.len()) == Some(4));
		}
	}

	/// [b137 G] RV136 M1: a lost field makes Live parts only for the points the newest field no longer has; a point living on gets
	/// its one-frame light once per frame (by the newest field), not once per lost field too.
	#[test]
	fn lost_fields_draw_only_their_one_field_points() {
		use rows::{Cell, Class, Kind, Part};
		static PARTS: [Part; 1] = [Part { when: When::Live, kind: Kind::Light { reach: 4.0, gain: 1.0 }, class: Class::Flash, cell: Cell { layer: 0, first: 0, frames: 1, grid: 1 }, colour: [[1.0; 4]; 2], tinted: false, size: [0.0; 2], life: 0.0, additive: true, glow: 0.0 }];
		static LOOK: rows::Look = rows::Look { name: "lit", parts: &PARTS };
		static ROWS: [WfxRow; 1] = [WfxRow { src: rows::Src::Point(7), look: &LOOK, hide: false }];
		let mut w = WeaponFx { on: true, rows: &ROWS, ..Default::default() };
		let pt = |id: u32, x: f32| feed::WfxPoint { tag: 7, id, pos: [x, 0.0, 0.0], to: None, rgb: None, normal: None };
		let mut obs = Vec::new();
		// Field 11 was passed over: point 1 lives on into field 12, point 2 (a muzzle flash) was there in field 11 only.
		let newest = vec![point_key(7, 1)];
		w.point_obs(&[pt(1, 0.0), pt(2, 5.0)], &mut obs);
		w.spawn_skip(&obs, 11, false, &newest);
		assert_eq!(w.lights.len(), 1, "only the one-field point of the lost field");
		assert_eq!(w.lights[0].pos, [5.0, 0.0, 0.0]);
		w.point_obs(&[pt(1, 1.0)], &mut obs);
		w.spawn(&obs, 12, false);
		assert_eq!(w.lights.len(), 2, "the living point once, at the newest place");
		assert_eq!(w.lights.iter().filter(|l| l.pos[0] < 2.0).count(), 1);
		assert!(w.points.get(point_key(7, 1)).is_some(), "the tracker follows the skipped point too");
	}

	/// A hide row takes its picked sprite while on; a row that draws on top does not.
	#[test]
	fn take_follows_the_rows_hide() {
		static LOOK: rows::Look = rows::Look { name: "t", parts: &[] };
		static ROWS: [WfxRow; 2] = [
			WfxRow { src: rows::Src::Sprite { ty: 1, tex: None, hue: rows::Hue::Any }, look: &LOOK, hide: true },
			WfxRow { src: rows::Src::Sprite { ty: 2, tex: None, hue: rows::Hue::Any }, look: &LOOK, hide: false },
		];
		let mut w = WeaponFx { on: true, rows: &ROWS, picks: vec![Some(0), Some(1), None], ..Default::default() };
		assert!(w.take(0, retail(0.0)));
		assert!(!w.take(1, retail(1.0)));
		assert!(!w.take(2, retail(2.0)));
		assert_eq!(w.held.len(), 1);
	}
}
