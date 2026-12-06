//! [PC] b89 Snow & sand blast particles, CPU half (burst_gpu.rs + burst.wgsl draw them). A blast on listed ground
//! (`ground_src::field` -> `ground_feed::burst`) throws what it hit: snow = clumps that arc and break apart on landing, fine flecks and
//! a billowing powder cloud that drifts with the wind and settles; sand = grains that arc and patter down (one in three bounces once),
//! a few clods and a dust cloud that hangs and thins. Sizes and counts follow the pit / crater radius (the kind Small / Medium / Big
//! and `cratersize`), the budget the Snow & sand row (Low / Medium / High; Off = none), `burstamount` and `burstcloud`. The hero's
//! kicked-up puffs (steps.rs) are drawn by the same pipeline (after the snow layer, so it no longer hides them). Stepped per drawn
//! frame by wall time, but only while the game's field clock moves (paused game = frozen particles). Rendering only: no game RAM.
use super::steps::Puff;
use crate::ground_feed::Burst;

/// The particles alive at once per quality level (Off, Low, Medium, High); the oldest go first.
pub(crate) const CAP: [usize; 4] = [0, 360, 800, 1600];
/// The share of a burst's particles thrown per quality level.
pub(crate) const SCALE: [f32; 4] = [0.0, 0.35, 0.65, 1.0];
/// Gravity (m/s^2).
const G: f32 = 9.81;
/// The game clock standing this long (wall seconds) = paused: the particles freeze.
const PAUSE_AFTER: f64 = 0.12;
/// The longest step (s): a hitch never throws a particle through the ground.
const MAX_DT: f32 = 0.05;

/// What a particle is (the shader's `kind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
	/// A snow clump or a sand clod: a lumpy lit chunk that arcs and breaks on landing.
	Clump = 0,
	/// Powder / dust: a soft billowing cloud.
	Cloud = 1,
	/// A snow fleck or a sand grain: a small speck, stretched along its motion (motion blur).
	Grain = 2,
	/// A hero's kicked-up puff (steps.rs), drawn as a soft disc.
	Puff = 3,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Part {
	pub pos: [f32; 3],
	pub vel: [f32; 3],
	pub size: f32,
	size0: f32,
	/// The size a cloud grows to (x `size0`).
	grow: f32,
	pub age: f32,
	pub life: f32,
	pub col: [f32; 3],
	alpha0: f32,
	pub kind: Kind,
	pub seed: f32,
	pub sand: bool,
	/// The visible ground top under the particle (m): the listed ground plus the snow layer there.
	pub gz: f32,
	/// [b94] The height the cloud is pushed up to (`gz` + a quarter of its size once eased): a rise in the ground eases in here at
	/// CLOUD_RISE; `gz` (the shader's fade top) eases up at FADE_RISE but never above `floor + 0.25 size` (b95), a fall is taken at once.
	floor: f32,
	/// [b97] m2: the ground height this cloud is easing to (refreshed on its due steps, eased toward EVERY step at CLOUD_RISE / FADE_RISE).
	to: f32,
	bounced: bool,
	landed: bool,
}

impl Part {
	/// Opacity now.
	pub fn alpha(&self) -> f32 {
		let t = (self.age / self.life).clamp(0.0, 1.0);
		match self.kind {
			Kind::Cloud => self.alpha0 * (self.age * 5.0).min(1.0) * (1.0 - t).powf(1.6),
			_ => self.alpha0 * ((self.life - self.age) / 0.25).clamp(0.0, 1.0),
		}
	}
}

/// A snow pit thrown recently: the layer's bowl there (the particles land on its wall, not on the untouched layer top).
#[derive(Clone, Copy, Debug)]
struct Pit {
	age: f32,
	at: [f32; 3],
	r: f32,
}

/// The blast particles in the air.
#[derive(Default)]
pub(crate) struct Bursts {
	pub list: Vec<Part>,
	seed: u32,
	/// Seconds the particles have run (the wind and the shader's spin; stands while paused).
	pub time: f32,
	/// The snow layer's thickness (m) at the last spawn (0 = no raised layer).
	depth: f32,
	pits: Vec<Pit>,
	/// Pause detection: the last field clock seen and the wall time it moved; the last wall time stepped.
	seen_clock: Option<f32>,
	moved_at: f64,
	last_wall: Option<f64>,
	/// Which particle refreshes its ground height this step (a few per step, round robin).
	turn: usize,
	/// Particles born in the last step (breaks), added after the loop.
	born: Vec<Part>,
}

/// The pit factor of the snow layer at `p` (0 = carved to the ground, 1 = the untouched layer top).
fn pit_factor(pits: &[Pit], p: [f32; 3]) -> f32 {
	pits.iter().fold(1.0f32, |f, q| {
		let d = ((p[0] - q.at[0]).powi(2) + (p[1] - q.at[1]).powi(2)).sqrt() / q.r.max(0.05);
		f.min((d * d).min(1.0))
	})
}

impl Bursts {
	fn rnd(&mut self) -> f32 {
		self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
		(self.seed >> 8) as f32 / (1u32 << 24) as f32
	}

	fn range(&mut self, lo: f32, hi: f32) -> f32 {
		lo + (hi - lo) * self.rnd()
	}

	/// The step length for this draw: wall seconds since the last draw while the game's field clock `clock` moves; 0 when it has
	/// stood for `PAUSE_AFTER` (paused, a menu, a load). `wall` = any monotonic wall clock in seconds.
	pub fn pace(&mut self, clock: f32, wall: f64) -> f32 {
		let dt = self.last_wall.replace(wall).map_or(0.0, |t| ((wall - t) as f32).clamp(0.0, MAX_DT));
		if self.seen_clock != Some(clock) {
			self.seen_clock = Some(clock);
			self.moved_at = wall;
		}
		if wall - self.moved_at > PAUSE_AFTER {
			0.0
		} else {
			dt
		}
	}

	/// The wind now (m/s, x y): a light drift that turns slowly, with gusts. `gfb_wind` (RAC_TUNE) = its mean speed.
	pub fn wind(&self) -> [f32; 2] {
		let t = self.time;
		let ang = 0.6 + 0.4 * (0.05 * t).sin();
		let v = crate::devtune::f32("gfb_wind", 0.7) * (0.8 + 0.3 * (0.37 * t).sin());
		[ang.cos() * v, ang.sin() * v]
	}

	/// The visible ground top at `p` above the listed ground height `z`.
	fn top(&self, sand: bool, p: [f32; 3], z: f32) -> f32 {
		if sand || self.depth <= 0.0 {
			z
		} else {
			z + self.depth * pit_factor(&self.pits, p)
		}
	}

	/// [b104] RV2-F1: drops the oldest pieces over `cap`, once per spawn / step (was a `drain(..1)` memmove per push at the cap).
	/// The list after `push`es + one `trim` = the last `cap` of (old ++ new), the same pieces the per-push drop kept.
	fn trim(&mut self, cap: usize) {
		let over = self.list.len().saturating_sub(cap);
		if over > 0 {
			self.list.drain(..over);
		}
	}

	/// Throws burst `b`: `col` = the lit colour of the ground it hit, `level` the Snow & sand quality (1..3), `amount` / `cloud` the
	/// `burstamount` / `burstcloud` factors (1 = 100 %), `depth` the snow layer's thickness (m; 0 = none).
	pub fn spawn(&mut self, b: &Burst, col: [f32; 3], level: u8, amount: f32, cloud: f32, depth: f32) {
		let lv = level.min(3) as usize;
		let (q, cap) = (SCALE[lv] * amount.max(0.0), CAP[lv]);
		if q <= 0.0 || cap == 0 || !b.at.iter().all(|v| v.is_finite()) {
			return;
		}
		let sand = b.kind.sandlike(); // [b103] R56: dirt throws the sand set (no snow pieces, no pit)
		let kf = (b.r / 1.2).clamp(0.4, 2.5);
		let sk = kf.sqrt();
		let n = |x: f32| (x * kf * q).round() as usize;
		self.depth = depth;
		let r = b.r.max(0.1);
		if !sand {
			if self.pits.len() >= 16 {
				self.pits.remove(0);
			}
			self.pits.push(Pit { age: 0.0, at: b.at, r });
		}
		self.seed ^= (b.at[0].to_bits()).rotate_left(7) ^ b.at[1].to_bits();
		let tint = |s: &mut Bursts, k: f32| {
			let v = 1.0 + (s.rnd() - 0.5) * k;
			[col[0] * v, col[1] * v, col[2] * v]
		};
		// Where a piece leaves the ground: anywhere over the pit / crater, on the layer's bowl wall there.
		let from = |s: &mut Bursts, reach: f32| {
			let (a, rho) = (s.range(0.0, std::f32::consts::TAU), r * reach * s.rnd().sqrt());
			let p = [b.at[0] + a.cos() * rho, b.at[1] + a.sin() * rho, b.at[2]];
			let z = s.top(sand, p, b.at[2]);
			([p[0], p[1], z + 0.03], a)
		};
		// Ballistic pieces: (count, size lo..hi, speed lo..hi, elevation lo..hi in degrees, kind).
		let pieces: [(usize, f32, f32, f32, f32, f32, f32, Kind); 2] = if sand {
			[(n(16.0), 0.035, 0.085, 3.5, 7.0, 35.0, 75.0, Kind::Clump), (n(110.0), 0.007, 0.018, 4.0, 10.0, 25.0, 80.0, Kind::Grain)]
		} else {
			[(n(36.0), 0.035, 0.11, 3.0, 6.5, 40.0, 80.0, Kind::Clump), (n(50.0), 0.010, 0.025, 3.0, 8.0, 30.0, 85.0, Kind::Grain)]
		};
		for (count, s0, s1, v0, v1, e0, e1, kind) in pieces {
			for _ in 0..count {
				let (pos, a) = from(self, 0.7);
				let a = a + self.range(-0.5, 0.5);
				let e = self.range(e0, e1).to_radians();
				let sp = self.range(v0, v1) * sk;
				let u = self.rnd();
				let size = (s0 + (s1 - s0) * u * u) * if kind == Kind::Clump { sk } else { 1.0 };
				let vel = [a.cos() * e.cos() * sp, a.sin() * e.cos() * sp, e.sin() * sp];
				let p = Part { pos, vel, size, size0: size, grow: 1.0, age: 0.0, life: 4.0, col: tint(self, 0.16), alpha0: 1.0, kind, seed: self.rnd(), sand, gz: pos[2] - 0.03, floor: pos[2] - 0.03, to: pos[2] - 0.03, bounced: false, landed: false };
				self.list.push(p);
			}
		}
		// The cloud: powder that billows up and out, or dust that rolls out low.
		let (up0, up1, out0, out1) = if sand { (0.4, 1.2, 0.6, 1.6) } else { (0.8, 2.2, 1.2, 3.2) };
		for _ in 0..n(12.0) {
			let (mut pos, a) = from(self, 0.6);
			// [b91] the cloud clamps and fades at the UNTOUCHED visible top (the cloud leaves the bowl and drifts over the layer),
			// not the pit's top at spawn: ground + layer depth for snow, the ground for sand.
			let gz = cloud_gz(sand, self.depth, b.at[2]);
			pos[2] += self.range(0.05, 0.3) * r;
			let (o, up) = (self.range(out0, out1) * sk, self.range(up0, up1) * sk);
			let size = self.range(0.35, 0.7) * r;
			// [b92] born at the height `step` would clamp it to: no jump up on the first frame
			pos[2] = pos[2].max(gz + 0.25 * size);
			let life = if sand { self.range(1.0, 1.6) } else { self.range(3.5, 6.0) } * cloud.max(0.1);
			let c = tint(self, 0.08);
			let c = if sand { dust_colour(c) } else { [c[0] * 0.75 + 0.25, c[1] * 0.75 + 0.25, c[2] * 0.75 + 0.25] };
			let p = Part { pos, vel: [a.cos() * o, a.sin() * o, up], size, size0: size, grow: if sand { 2.6 } else { 2.2 }, age: 0.0, life, col: c, alpha0: if sand { 0.28 } else { 0.32 }, kind: Kind::Cloud, seed: self.rnd(), sand, gz, floor: gz, to: gz, bounced: false, landed: false };
			self.list.push(p);
		}
		self.trim(cap);
	}

	/// Ages the snow pits by `dt` and drops the ones older than `expire` seconds.
	fn age_pits(&mut self, dt: f32, expire: f32) {
		for pit in &mut self.pits {
			pit.age += dt;
		}
		self.pits.retain(|pit| pit.age < expire);
	}

	/// Moves everything on by `dt` seconds; `under` = the listed ground height at a point (None = off the listed ground).
	pub fn step(&mut self, dt: f32, under: &dyn Fn([f32; 3]) -> Option<f32>, cap: usize) {
		if dt <= 0.0 {
			return;
		}
		// [b91] the bowls age with the game's time, also while no particle flies; they expire with the layer's refill (`snowrefill`).
		self.age_pits(dt, crate::ground_tune::get().snow_refill_s as f32);
		if self.list.is_empty() {
			return;
		}
		self.time += dt;
		let wind = self.wind();
		let (drag_c, drag_g) = ((-0.25 * dt).exp(), (-0.4 * dt).exp());
		let pull = 1.0 - (-2.2 * dt).exp();
		let mut list = std::mem::take(&mut self.list);
		let n = list.len();
		// About a sixth of the falling pieces look their ground up again per step.
		let looks = n.div_ceil(6).max(1);
		let turn = self.turn % n.max(1);
		self.turn = turn + looks;
		let mut born = std::mem::take(&mut self.born);
		born.clear();
		for (i, p) in list.iter_mut().enumerate() {
			p.age += dt;
			let due = (i + n - turn) % n.max(1) < looks;
			match p.kind {
				Kind::Cloud | Kind::Puff => {
					// [b92] a cloud drifts several metres: its clamp follows the ground under it (the untouched layer top there); no ground listed = keep the old.
					if p.kind == Kind::Cloud {
						// [b97] m2 (review 96): the target comes from the refresh (due steps); the push and the fade top ease toward it EVERY step
						// (build 96 raised them by `dt x refresh interval` on the due step only: a 0.35 m jump every ~0.1 s).
						if due {
							if let Some(z) = under([p.pos[0], p.pos[1], p.pos[2] + 0.5]) {
								p.to = cloud_gz(p.sand, self.depth, z);
							}
						}
						// [b93] S m2 / [b95] m2: a rise (a ledge, a dune crest) eases in, the push (`floor`) at CLOUD_RISE, the fade top (`gz`) at the
						// faster FADE_RISE (a ledge's lower part fades, no alpha pop) but never above the cloud's own clamp (`floor + 0.25 size`), so
						// the cloud never sits inside the layer it fades under. A fall is taken at once. No listed ground keeps the old target.
						p.floor = p.to.min(p.floor + CLOUD_RISE * dt);
						p.gz = p.to.min(p.gz + FADE_RISE * dt).min(p.floor + 0.25 * p.size);
					}
					let settle = if p.sand { -0.06 } else { -0.25 };
					let target = [wind[0], wind[1], settle];
					for k in 0..3 {
						p.vel[k] += (target[k] - p.vel[k]) * pull;
						p.pos[k] += p.vel[k] * dt;
					}
					p.size = p.size0 * (1.0 + (p.grow - 1.0) * (1.0 - (-p.age / 1.2).exp()));
					p.pos[2] = p.pos[2].max(if p.kind == Kind::Cloud { p.floor } else { p.gz } + 0.25 * p.size);
				}
				Kind::Clump | Kind::Grain => {
					if p.landed {
						continue;
					}
					let d = if p.kind == Kind::Clump { drag_c } else { drag_g };
					p.vel = [p.vel[0] * d, p.vel[1] * d, p.vel[2] * d - G * dt];
					for k in 0..3 {
						p.pos[k] += p.vel[k] * dt;
					}
					let probe = |p: &Part| under([p.pos[0], p.pos[1], p.pos[2] + 0.5]).or_else(|| under([p.pos[0], p.pos[1], p.gz]));
					// [b92] the due probe is kept for a crossing in the same step (one probe pair per piece and step).
					let mut looked: Option<Option<f32>> = None;
					if due && p.vel[2] < 0.0 {
						let z = probe(p);
						if let Some(z) = z {
							p.gz = self_top(self.depth, &self.pits, p.sand, p.pos, z);
						}
						looked = Some(z);
					}
					if p.pos[2] <= p.gz + 0.5 * p.size && p.vel[2] < 0.0 {
						// [b91] the ground is looked up AT the landing (one probe pair per piece); off the listed ground the piece falls on.
						match looked.unwrap_or_else(|| probe(p)) {
							Some(z) => p.gz = self_top(self.depth, &self.pits, p.sand, p.pos, z),
							None => p.gz = p.pos[2] - 2.0,
						}
						if p.pos[2] <= p.gz + 0.5 * p.size {
							land(p, &mut self.seed, &mut born);
						}
					}
				}
			}
		}
		list.retain(|p| p.age < p.life);
		self.list = list;
		if cap > 0 && !born.is_empty() {
			self.list.append(&mut born);
			self.trim(cap);
		}
		born.clear();
		self.born = born;
	}
}

/// How fast a cloud's ground clamp (its push) may rise (m/s) when the ground under it is higher. [b96] 1.5 -> 3.5: the fade top
/// is capped at `floor + 0.25 size`, so the push rate bounds how fast a ledge's lower part fades.
const CLOUD_RISE: f32 = 3.5;
/// [b95] How fast a cloud's fade top may rise (m/s): faster than the push, so the part under a new ledge fades out quickly.
const FADE_RISE: f32 = 4.0;

/// The ground top a cloud clamps to: the untouched layer top (snow, depth > 0) or the ground (sand / no layer).
fn cloud_gz(sand: bool, depth: f32, ground: f32) -> f32 {
	if sand || depth <= 0.0 {
		ground
	} else {
		ground + depth
	}
}

/// `Bursts::top` without borrowing the whole list.
fn self_top(depth: f32, pits: &[Pit], sand: bool, p: [f32; 3], z: f32) -> f32 {
	if sand || depth <= 0.0 {
		z
	} else {
		z + depth * pit_factor(pits, p)
	}
}

fn rnd(seed: &mut u32) -> f32 {
	*seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
	(*seed >> 8) as f32 / (1u32 << 24) as f32
}

/// Piece `p` reached the ground: a clump breaks (a puff of powder / dust and a few specks), a sand grain bounces once in three,
/// everything else lies a moment and fades.
fn land(p: &mut Part, seed: &mut u32, born: &mut Vec<Part>) {
	p.pos[2] = p.gz + 0.3 * p.size;
	match p.kind {
		Kind::Clump => {
			let clouds = if p.sand { 1 } else { 2 };
			for _ in 0..clouds {
				let s = p.size * (2.2 + rnd(seed));
				let c = if p.sand { dust_colour(p.col) } else { [p.col[0] * 0.8 + 0.2, p.col[1] * 0.8 + 0.2, p.col[2] * 0.8 + 0.2] };
				let vel = [p.vel[0] * 0.15 + (rnd(seed) - 0.5) * 0.4, p.vel[1] * 0.15 + (rnd(seed) - 0.5) * 0.4, 0.3 + 0.3 * rnd(seed)];
				born.push(Part { pos: p.pos, vel, size: s, size0: s, grow: 1.8, age: 0.0, life: 0.8 + 0.6 * rnd(seed), col: c, alpha0: 0.22, kind: Kind::Cloud, seed: rnd(seed), sand: p.sand, gz: p.gz, floor: p.gz, to: p.gz, bounced: true, landed: false });
			}
			for _ in 0..3 {
				let (a, sp) = (rnd(seed) * std::f32::consts::TAU, 0.6 + rnd(seed));
				let s = (p.size * (0.15 + 0.15 * rnd(seed))).max(0.006);
				let vel = [a.cos() * sp * 0.6 + p.vel[0] * 0.1, a.sin() * sp * 0.6 + p.vel[1] * 0.1, sp];
				born.push(Part { pos: p.pos, vel, size: s, size0: s, grow: 1.0, age: 0.0, life: 2.0, col: p.col, alpha0: 1.0, kind: Kind::Grain, seed: rnd(seed), sand: p.sand, gz: p.gz, floor: p.gz, to: p.gz, bounced: !p.sand, landed: false });
			}
			p.life = p.age; // gone
		}
		_ => {
			if p.sand && !p.bounced && rnd(seed) < 0.35 {
				p.bounced = true;
				p.vel = [p.vel[0] * 0.5, p.vel[1] * 0.5, -p.vel[2] * 0.3];
			} else {
				p.landed = true;
				p.vel = [0.0; 3];
				p.life = p.life.min(p.age + 0.25);
			}
		}
	}
}

/// [b90] The colour a blast takes from the ground it hit. `Tri::col` is the texture mean times the vertex light CAPPED at 1, but the
/// snow / sand layer and the level shader use the light up to 2 (PS2 vertex 0x80 = 1, 0xff = 2): on lit dunes the capped colour is
/// about half as bright, so the grains and the dust read grey. Scales `col` back to the mean uncapped light of `lt` (the light is
/// up to 1.99, the result is clamped at 1; a channel whose light is dim, <= 1, keeps `col` as it is).
pub(crate) fn ground_colour(col: &[f32; 3], lt: &[[f32; 3]; 3]) -> [f32; 3] {
	let mut out = *col;
	for k in 0..3 {
		let m = (lt[0][k] + lt[1][k] + lt[2][k]) / 3.0;
		let capped = m.clamp(0.0, 1.0);
		if capped > 0.05 && m > 1.0 {
			out[k] = (col[k] * m / capped).min(1.0);
		}
	}
	out
}

/// Sand dust: the ground colour lifted toward pale (dust catches the light; the cloud shading darkens its underside).
fn dust_colour(c: [f32; 3]) -> [f32; 3] {
	c.map(|v| (v * 1.12 + 0.08).min(1.0))
}

/// One particle's instance (64 bytes, burst.wgsl `vs_burst`): [pos, size], [colour, alpha], [velocity, ground top], [kind, seed,
/// sand, age / life].
pub(crate) type Inst = [f32; 16];

fn inst(pos: [f32; 3], size: f32, col: [f32; 3], alpha: f32, vel: [f32; 3], gz: f32, kind: Kind, seed: f32, sand: bool, t: f32) -> Inst {
	[pos[0], pos[1], pos[2], size, col[0], col[1], col[2], alpha, vel[0], vel[1], vel[2], gz, kind as u32 as f32, seed, sand as u32 as f32, t]
}

/// The instances of the bursts and the hero's puffs, far to near from `eye` (premultiplied blending wants the back first).
pub(crate) fn instances(parts: &[Part], puffs: &[Puff], eye: [f32; 3], out: &mut Vec<Inst>) {
	out.clear();
	out.extend(parts.iter().map(|p| (p, p.alpha())).filter(|(_, a)| *a > 0.002).map(|(p, a)| inst(p.pos, p.size, p.col, a, p.vel, p.gz, p.kind, p.seed, p.sand, (p.age / p.life).clamp(0.0, 1.0))));
	out.extend(puffs.iter().enumerate().map(|(i, p)| inst(p.pos, p.size, p.col, p.alpha(), [0.0; 3], p.pos[2] - 1.0, Kind::Puff, (i as f32 * 0.618).fract(), p.kind.sandlike(), 0.0)));
	let d2 = |v: &Inst| (v[0] - eye[0]).powi(2) + (v[1] - eye[1]).powi(2) + (v[2] - eye[2]).powi(2);
	out.sort_unstable_by(|a, b| d2(b).total_cmp(&d2(a)));
}

impl super::GroundFx {
	/// The field step's part: the blasts `ground_src` saw this field throw their snow / sand (`groundbursts` on).
	pub(super) fn spawn_bursts(&mut self, surf: &super::Surface, level: u8) {
		let mut list = std::mem::take(&mut self.burst_in);
		list.clear();
		crate::ground_feed::take_bursts(&mut list);
		let t = crate::ground_tune::get();
		if t.bursts {
			let depth = if self.has_snow { t.snow_depth_m() } else { 0.0 };
			for b in &list {
				// [b92] the mean of the ground the pieces fly over, not the one (maybe shadowed) triangle under the centre
				let col = surf.area_colour(b.at, b.kind, (2.0 * b.r).max(2.5)).or_else(|| surf.under_tri([b.at[0], b.at[1], b.at[2] + 0.1]).map(|(t, _)| ground_colour(&t.col, &t.lt))).unwrap_or_else(|| surf.colour[b.kind as usize]);
				self.bursts.spawn(b, col, level, t.burst_amount_pct as f32 / 100.0, t.burst_cloud_pct as f32 / 100.0, depth);
				if super::log() >= 2 {
					eprintln!("snow: burst {:?} at {:?} r {:.2}: {} particles", b.kind, b.at, b.r, self.bursts.list.len());
				}
			}
		}
		self.burst_in = list;
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::ground_rows::GroundKind;

	fn burst(kind: GroundKind, r: f32) -> Burst {
		Burst { at: [0.0, 0.0, 0.0], r, kind }
	}

	fn flat(_: [f32; 3]) -> Option<f32> {
		Some(0.0)
	}

	#[test]
	fn the_cap_keeps_the_newest_pieces_as_the_per_push_drop_did() {
		// [b104] RV2-F1: one trim per spawn keeps the last CAP of (old ++ new), the same pieces as a drop of the oldest per push.
		let mut b = Bursts::default();
		let at = |i: usize| Burst { at: [i as f32 * 0.37, 1.0, 0.0], ..burst(GroundKind::Sand, 2.0) };
		for i in 0..20 {
			b.spawn(&at(i), [0.8; 3], 3, 1.0, 1.0, 0.0);
		}
		assert_eq!(b.list.len(), CAP[3], "full");
		let (old, seed) = (b.list.clone(), b.seed);
		b.spawn(&at(99), [0.8; 3], 3, 1.0, 1.0, 0.0);
		let mut r = Bursts { seed, ..Default::default() };
		r.spawn(&at(99), [0.8; 3], 3, 1.0, 1.0, 0.0);
		assert!(!r.list.is_empty() && r.list.len() < CAP[3]);
		let all: Vec<Part> = old.iter().chain(r.list.iter()).copied().collect();
		let want = &all[all.len() - CAP[3]..];
		assert_eq!(b.list.len(), want.len());
		let key = |p: &Part| (p.pos.map(f32::to_bits), p.seed.to_bits(), p.size.to_bits());
		assert!(b.list.iter().zip(want).all(|(x, y)| key(x) == key(y)), "same pieces, same order");
	}

	#[test]
	fn counts_follow_the_quality_and_the_amount() {
		let count = |kind, level, amount| {
			let mut b = Bursts::default();
			b.spawn(&burst(kind, 1.2), [0.8; 3], level, amount, 1.0, 0.0);
			b.list.len()
		};
		assert_eq!(count(GroundKind::Snow, 3, 1.0), 36 + 50 + 12, "High, 100 %, kf 1");
		assert_eq!(count(GroundKind::Sand, 3, 1.0), 16 + 110 + 12);
		assert_eq!(count(GroundKind::Snow, 0, 1.0), 0, "Off throws nothing");
		assert!(count(GroundKind::Snow, 1, 1.0) < count(GroundKind::Snow, 2, 1.0) && count(GroundKind::Snow, 2, 1.0) < count(GroundKind::Snow, 3, 1.0));
		assert!(count(GroundKind::Snow, 3, 2.0) > count(GroundKind::Snow, 3, 1.0) * 19 / 10, "the amount scales the count");
		let small = { let mut b = Bursts::default(); b.spawn(&burst(GroundKind::Sand, 0.4), [0.8; 3], 3, 1.0, 1.0, 0.0); b.list.len() };
		assert!(small < count(GroundKind::Sand, 3, 1.0) / 2, "a small blast throws less");
	}

	#[test]
	fn ground_colour_takes_the_overbright_light() {
		let lt = [[1.8, 1.0, 0.5]; 3];
		let c = ground_colour(&[0.4, 0.4, 0.2], &lt);
		assert!((c[0] - 0.72).abs() < 1e-5, "light above 1 is restored ({c:?})");
		assert_eq!(c[1], 0.4, "light 1 as is");
		assert_eq!(c[2], 0.2, "dim light is already in col");
		assert_eq!(ground_colour(&[0.9; 3], &[[2.0; 3]; 3]), [1.0; 3], "clamped at 1");
		let d = dust_colour([0.5, 0.5, 0.5]);
		assert!(d[0] > 0.5 && d[0] <= 1.0, "dust is paler");
	}

	#[test]
	fn dirt_throws_the_sand_set_and_no_pit() {
		// [b103] R56: a blast on dirt = a sand blast (same pieces, same count), never the snow set or a snow pit.
		let spawn = |k| {
			let mut b = Bursts::default();
			b.spawn(&burst(k, 1.2), [0.5, 0.4, 0.3], 3, 1.0, 1.0, 0.0);
			b
		};
		let (dirt, sand) = (spawn(GroundKind::Dirt), spawn(GroundKind::Sand));
		assert_eq!(dirt.list.len(), sand.list.len());
		assert!(dirt.pits.is_empty() && sand.pits.is_empty() && !spawn(GroundKind::Snow).pits.is_empty());
		assert!(dirt.list.iter().all(|p| p.sand), "every piece is a sand piece");
	}

	#[test]
	fn spawn_bursts_takes_a_dirt_burst_from_the_feed_without_a_panic() {
		// [b103 K] B1: `spawn_bursts` indexed `Surface::colour` ([_; 2]) by `GroundKind::Dirt as usize` (2), eagerly, for every
		// burst: every blast on dirt panicked the renderer. An empty surface = no area / triangle answer, so the fallback runs.
		let _lock = crate::ground_feed::test_lock();
		let mut drop = Vec::new();
		crate::ground_feed::take_bursts(&mut drop);
		let mut surf = super::super::Surface::default();
		surf.colour[GroundKind::Dirt as usize] = [0.3, 0.2, 0.1];
		for k in [GroundKind::Snow, GroundKind::Sand, GroundKind::Dirt] {
			crate::ground_feed::burst(burst(k, 1.2));
		}
		let mut fx = super::super::GroundFx::default();
		fx.spawn_bursts(&surf, 3);
		if crate::ground_tune::get().bursts {
			assert!(!fx.bursts.list.is_empty(), "the bursts were thrown");
		}
		let mut left = Vec::new();
		crate::ground_feed::take_bursts(&mut left);
		assert!(left.is_empty(), "the feed was drained");
	}

	#[test]
	fn sand_dust_is_short_lived() {
		let mut b = Bursts::default();
		b.spawn(&burst(GroundKind::Sand, 1.2), [0.7; 3], 3, 1.0, 1.0, 0.0);
		assert!(b.list.iter().filter(|p| p.kind == Kind::Cloud).all(|p| p.life <= 1.7), "sand haze is gone in under 1.7 s");
	}

	#[test]
	fn the_budget_caps_the_particles() {
		let mut b = Bursts::default();
		for _ in 0..40 {
			b.spawn(&burst(GroundKind::Sand, 2.0), [0.8; 3], 1, 2.0, 1.0, 0.0);
		}
		assert!(b.list.len() <= CAP[1], "{} > Low's cap", b.list.len());
		for _ in 0..200 {
			b.step(0.02, &flat, CAP[1]);
		}
		assert!(b.list.len() <= CAP[1]);
	}

	#[test]
	fn clumps_arc_land_and_break_and_nothing_goes_under_the_ground() {
		let mut b = Bursts::default();
		b.spawn(&burst(GroundKind::Snow, 1.2), [0.9; 3], 3, 1.0, 1.0, 0.0);
		let mut top: f32 = 0.0;
		for _ in 0..50 {
			b.step(0.02, &flat, CAP[3]);
			top = top.max(b.list.iter().filter(|p| p.kind == Kind::Clump).map(|p| p.pos[2]).fold(0.0, f32::max));
		}
		assert!(top > 0.6, "clumps fly up ({top})");
		let clouds0 = b.list.iter().filter(|p| p.kind == Kind::Cloud).count();
		for _ in 0..150 {
			b.step(0.02, &flat, CAP[3]);
			for p in &b.list {
				assert!(p.pos[2] >= -0.01, "{:?} under the ground", p.kind);
			}
		}
		assert_eq!(b.list.iter().filter(|p| p.kind == Kind::Clump).count(), 0, "every clump landed and broke");
		assert!(clouds0 > 12, "breaks made small clouds ({clouds0})");
	}

	#[test]
	fn clouds_drift_with_the_wind_settle_and_thin() {
		let mut b = Bursts::default();
		b.spawn(&burst(GroundKind::Snow, 1.2), [0.7; 3], 3, 1.0, 1.0, 0.0);
		let mean = |b: &Bursts| {
			let c: Vec<_> = b.list.iter().filter(|p| p.kind == Kind::Cloud && p.size0 > 0.3).collect();
			let n = c.len().max(1) as f32;
			([c.iter().map(|p| p.pos[0]).sum::<f32>() / n, c.iter().map(|p| p.pos[1]).sum::<f32>() / n], c.iter().map(|p| p.alpha()).sum::<f32>() / n)
		};
		let (m0, _) = mean(&b);
		for _ in 0..150 {
			b.step(0.02, &flat, CAP[3]);
		}
		let (m1, a1) = mean(&b);
		let w = b.wind();
		let along = (m1[0] - m0[0]) * w[0] + (m1[1] - m0[1]) * w[1];
		assert!(along > 0.5 * (w[0] * w[0] + w[1] * w[1]).sqrt(), "the dust drifts downwind ({along})");
		assert!(b.list.iter().filter(|p| p.kind == Kind::Cloud).all(|p| p.pos[2] >= 0.25 * p.size - 1e-4), "clouds stay above the ground");
		for _ in 0..300 {
			b.step(0.02, &flat, CAP[3]);
		}
		let (_, a2) = mean(&b);
		assert!(a2 < a1, "the dust thins ({a1} -> {a2})");
	}

	#[test]
	fn snow_lands_on_the_layer_except_in_the_pit() {
		let mut b = Bursts::default();
		b.spawn(&burst(GroundKind::Snow, 1.0), [0.9; 3], 3, 1.0, 1.0, 0.3);
		assert!((b.top(false, [0.0, 0.0, 0.0], 0.0)).abs() < 1e-6, "the pit centre is carved to the ground");
		assert!((b.top(false, [3.0, 0.0, 0.0], 0.0) - 0.3).abs() < 1e-6, "outside it the layer's top");
		assert_eq!(b.top(true, [3.0, 0.0, 0.0], 0.0), 0.0, "sand has no layer");
	}

	#[test]
	fn a_standing_game_clock_pauses_the_particles() {
		let mut b = Bursts::default();
		assert_eq!(b.pace(1.0, 10.0), 0.0, "first draw");
		assert!((b.pace(1.02, 10.016) - 0.016).abs() < 1e-4, "running");
		assert!(b.pace(1.02, 10.032) > 0.0, "between two fields");
		assert_eq!(b.pace(1.02, 10.3), 0.0, "the clock stood: paused");
		assert_eq!(b.pace(1.02, 10.316), 0.0);
		assert!(b.pace(1.04, 10.332) > 0.0, "running again");
	}

	#[test]
	fn instances_are_64_bytes_and_far_to_near() {
		assert_eq!(std::mem::size_of::<Inst>(), 64);
		let mut b = Bursts::default();
		b.spawn(&burst(GroundKind::Snow, 1.2), [0.9; 3], 3, 1.0, 1.0, 0.0);
		let mut out = Vec::new();
		instances(&b.list, &[], [10.0, 0.0, 1.0], &mut out);
		assert_eq!(out.len(), b.list.iter().filter(|p| p.alpha() > 0.002).count(), "a cloud fades in: invisible ones are skipped");
		b.step(0.05, &flat, CAP[3]);
		instances(&b.list, &[], [10.0, 0.0, 1.0], &mut out);
		assert_eq!(out.len(), b.list.len());
		let d = |v: &Inst| (v[0] - 10.0).powi(2) + v[1].powi(2) + (v[2] - 1.0).powi(2);
		assert!(out.windows(2).all(|w| d(&w[0]) >= d(&w[1])));
		assert!(out.iter().all(|v| (0.0..=3.0).contains(&v[12])));
	}

	#[test]
	fn cloud_gz_is_the_untouched_top() {
		assert_eq!(cloud_gz(false, 0.3, 10.0), 10.3);
		assert_eq!(cloud_gz(true, 0.3, 10.0), 10.0);
		assert_eq!(cloud_gz(false, 0.0, 10.0), 10.0);
	}

	#[test]
	fn pits_age_without_particles_and_expire_with_the_refill() {
		let mut b = Bursts::default();
		b.pits.push(Pit { age: 0.0, at: [0.0; 3], r: 1.0 });
		b.age_pits(50.0, 90.0);
		assert_eq!(b.pits.len(), 1);
		b.age_pits(50.0, 90.0);
		assert!(b.pits.is_empty());
		b.pits.push(Pit { age: 89.9, at: [0.0; 3], r: 1.0 });
		b.step(20.0, &flat, 100);
		assert!(b.pits.is_empty(), "step ages the pits with no particle in the air");
	}

	#[test]
	fn a_piece_over_a_drop_does_not_land_in_the_air() {
		let mut b = Bursts::default();
		// the ground is 5 m below the old height; the piece falls on and lands there, not at the old height
		let drop = |_: [f32; 3]| Some(0.0f32);
		let p = Part { pos: [0.0, 0.0, 5.0], vel: [0.0, 0.0, -1.0], size: 0.05, size0: 0.05, grow: 1.0, age: 0.0, life: 9.0, col: [1.0; 3], alpha0: 1.0, kind: Kind::Grain, seed: 0.0, sand: true, gz: 5.0, floor: 5.0, to: 5.0, bounced: false, landed: false };
		b.list.push(p);
		b.step(0.02, &drop, 100);
		assert!(b.list[0].gz < 1.0, "the landing probe finds the real ground");
		assert!(b.list[0].pos[2] > 4.0 && !b.list[0].landed);
	}

	fn piece(z: f32, gz: f32) -> Part {
		Part { pos: [0.0, 0.0, z], vel: [0.0, 0.0, -1.0], size: 0.05, size0: 0.05, grow: 1.0, age: 0.0, life: 9.0, col: [1.0; 3], alpha0: 1.0, kind: Kind::Grain, seed: 0.0, sand: true, gz, floor: gz, to: gz, bounced: false, landed: false }
	}

	/// Seven pieces: with n = 7 only 2 look their ground up per step, so piece 6 is NOT due and its crossing runs the landing probe.
	fn crowd(last: Part) -> Bursts {
		let mut b = Bursts::default();
		for _ in 0..6 {
			b.list.push(piece(50.0, 0.0));
		}
		b.list.push(last);
		b
	}

	#[test]
	fn a_crossing_piece_that_is_not_due_probes_at_the_landing() {
		let mut b = crowd(piece(5.0, 5.0));
		b.step(0.02, &|_| Some(0.0f32), 100);
		assert!(b.list[6].gz < 1.0 && !b.list[6].landed, "the landing probe finds the real ground, no landing in the air");
		assert!(b.list[6].pos[2] > 4.0);
	}

	#[test]
	fn a_crossing_piece_over_unlisted_floor_falls_on() {
		let mut b = crowd(piece(5.0, 5.0));
		b.step(0.02, &|_| None, 100);
		let p = &b.list[6];
		assert!(!p.landed, "no landing where no ground is listed");
		assert!((p.gz - (p.pos[2] - 2.0)).abs() < 1e-5, "gz = pos - 2 ({} vs {})", p.gz, p.pos[2]);
	}

	#[test]
	fn a_cloud_follows_the_ground_under_it() {
		let mut b = Bursts::default();
		b.depth = 0.3;
		let mut c = piece(2.0, 0.3);
		c.kind = Kind::Cloud;
		c.sand = false;
		c.pos = [4.0, 0.0, 0.3 + 0.25 * c.size]; // [b94] n2: starts AT its clamp, so b92's pop (to the new clamp at once) fails
		let z0 = c.pos[2];
		b.list.push(c);
		b.step(0.02, &|p| Some(p[0] * 0.25), 100);
		assert!(b.list[0].pos[2] - z0 < CLOUD_RISE * 0.02 + 0.1, "no pop of the cloud ({})", b.list[0].pos[2] - z0);
		// [b93] S m2: the clamp rises by at most CLOUD_RISE * dt per step, not 1 m at once ...
		assert!((b.list[0].floor - 0.3 - CLOUD_RISE * 0.02).abs() < 1e-4, "eased push floor ({})", b.list[0].floor);
		// [b95] m2: the fade top (`gz`) eases up too (never above the cloud's clamp, so it never sits inside the layer) ...
		assert!(b.list[0].gz > 0.3 && b.list[0].gz < 1.3 - 0.5, "fade top eases ({})", b.list[0].gz);
		assert!(b.list[0].pos[2] >= b.list[0].gz - 1e-5, "the cloud is not inside its fade layer");
		// ... and reaches the ground + layer a little later.
		for _ in 0..80 {
			b.step(0.02, &|p| Some(p[0] * 0.25), 100);
		}
		assert!((b.list[0].floor - 1.3).abs() < 0.2, "ground 1 m up + layer ({})", b.list[0].floor);
		let old = b.list[0].gz;
		b.step(0.02, &|_| None, 100);
		assert_eq!(b.list[0].gz, old, "no listed ground keeps the clamp");
	}

	#[test]
	fn a_cloud_crossing_a_ledge_fades_its_lower_part_with_the_cloud_push_and_a_fall_is_at_once() {
		// [b95] m2: ledge 1 m high under a cloud; one refresh per step (n = 1).
		let mut b = Bursts::default();
		b.depth = 0.0;
		let mut c = piece(2.0, 0.0);
		c.kind = Kind::Cloud;
		c.sand = true;
		c.pos = [0.0, 0.0, 1.0 + 0.25 * c.size];
		c.gz = 0.0;
		c.floor = 0.0;
		b.list.push(c);
		let mut prev = 0.0;
		for i in 0..20 {
			b.step(0.02, &|_| Some(1.0), 100);
			let gz = b.list[0].gz;
			assert!(gz <= 1.0 + 1e-5 && gz - prev <= FADE_RISE * 0.02 + 1e-5 && gz >= prev, "step {i}: gz {gz} after {prev}");
			assert!(b.list[0].pos[2] >= gz - 1e-5, "step {i}: the cloud sits inside its fade layer");
			prev = gz;
		}
		// [b97] n3: the b95 strength again (the push reaches 1 m in 0.29 s at CLOUD_RISE 3.5): after 0.4 s the fade top is on the ledge's top.
		assert!((prev - 1.0).abs() < 1e-5, "after 0.4 s the fade top is on the true top ({prev})");
		b.step(0.02, &|_| Some(0.2), 100);
		assert!((b.list[0].gz - 0.2).abs() < 1e-5, "a fall is taken at once ({})", b.list[0].gz);
	}

	#[test]
	fn many_clouds_crossing_a_ledge_rise_by_the_same_small_steps_every_step() {
		// [b97] n3 (m2): 12 clouds = a refresh every 6th step each; the push and the fade top must still never jump (build 96: 6 x the step).
		let mut b = Bursts::default();
		b.depth = 0.0;
		for k in 0..12 {
			let mut c = piece(2.0, 0.0);
			c.kind = Kind::Cloud;
			c.sand = true;
			c.size = 1.0;
			c.size0 = 1.0;
			c.pos = [0.1 * k as f32, 0.0, 0.25];
			b.list.push(c);
		}
		let mut prev = vec![(0.0f32, 0.0f32); 12];
		for i in 0..60 {
			b.step(0.02, &|_| Some(1.0), 100);
			assert_eq!(b.list.len(), 12);
			for (k, p) in b.list.iter().enumerate() {
				assert!(p.floor >= prev[k].0 && p.floor - prev[k].0 <= CLOUD_RISE * 0.02 + 1e-5, "step {i} cloud {k}: push {} after {}", p.floor, prev[k].0);
				assert!(p.gz >= prev[k].1 && p.gz - prev[k].1 <= FADE_RISE * 0.02 + 1e-5, "step {i} cloud {k}: fade top {} after {}", p.gz, prev[k].1);
				assert!(p.pos[2] >= p.gz - 1e-5, "step {i} cloud {k}: inside its fade layer");
				prev[k] = (p.floor, p.gz);
			}
		}
		for p in &b.list {
			assert!((p.floor - 1.0).abs() < 1e-5 && (p.gz - 1.0).abs() < 1e-5, "all reach the ledge ({} {})", p.floor, p.gz);
		}
	}

	#[test]
	fn a_real_size_cloud_over_a_one_metre_ledge_has_its_fade_top_on_the_true_top_within_half_a_second() {
		// [b96] n3 (m1): size 1.5, starts at the low ground + 0.25 s of its size, ledge 1 m high; one refresh per step.
		let mut b = Bursts::default();
		b.depth = 0.0;
		let mut c = piece(2.0, 0.0);
		c.kind = Kind::Cloud;
		c.sand = true;
		c.size = 1.5;
		c.size0 = 1.5;
		c.pos = [0.0, 0.0, 0.25 * 1.5];
		c.gz = 0.0;
		c.floor = 0.0;
		b.list.push(c);
		let mut reached = None;
		for i in 0..50 {
			b.step(0.02, &|_| Some(1.0), 100);
			let (gz, z) = (b.list[0].gz, b.list[0].pos[2]);
			assert!(z >= gz - 1e-5, "step {i}: the cloud sits inside its fade layer ({z} < {gz})");
			if reached.is_none() && (gz - 1.0).abs() < 1e-5 {
				reached = Some(i + 1);
			}
		}
		let n = reached.expect("gz reaches the true top of the ledge");
		assert!(n as f32 * 0.02 <= 0.5, "within half a second ({} s)", n as f32 * 0.02);
		assert!((b.list[0].gz - 1.0).abs() < 1e-5, "and stays there");
	}

	#[test]
	fn a_new_cloud_starts_at_its_clamp() {
		let mut b = Bursts::default();
		b.spawn(&burst(GroundKind::Snow, 1.2), [0.8; 3], 3, 1.0, 1.0, 0.3);
		for p in b.list.iter().filter(|p| p.kind == Kind::Cloud) {
			assert!(p.pos[2] >= p.gz + 0.25 * p.size - 1e-5, "no first-frame jump");
		}
	}

	#[test]
	fn sand_clouds_settle_slowly_and_fade_by_their_short_life() {
		let mut b = Bursts::default();
		b.spawn(&burst(GroundKind::Sand, 1.2), [0.8, 0.7, 0.5], 3, 1.0, 1.0, 0.0);
		let c = b.list.iter().find(|p| p.kind == Kind::Cloud).copied().expect("a cloud");
		assert!(c.life <= 1.6 + 1e-3 && c.sand);
		for _ in 0..30 {
			b.step(0.02, &flat, 4000);
		}
		let c = b.list.iter().find(|p| p.kind == Kind::Cloud).expect("still there");
		assert!(c.vel[2] < 0.4 && c.vel[2] > -0.2, "settling toward -0.06, not the snow's -0.25: {}", c.vel[2]);
	}
}
