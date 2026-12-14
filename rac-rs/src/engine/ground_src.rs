//! [PC] Snow & sand sources (build 88 D3b, b88\D\DESIGN.md sections 4 and 5): the game-neutral core the packs feed. A pack calls
//! `on_blast` for every new explosion and hands `field` the walkers / clear objects / fires of this game field; `field` classifies
//! them on the listed ground (`under`), makes sand craters (`take_new` for the collision stage, `set_live` back) or snow carve + melt
//! stamps, and publishes the frame facts (`ground_feed::publish`). Nothing here reads game RAM; with Snow & sand Off it does nothing.
use crate::ground_crater::{Crater, CraterKind};
use crate::ground_feed::{self, Burst, Clear, Facts, Stamp, Walker, MAX_WALKERS};
use crate::ground_rows::GroundKind;
use std::collections::HashMap;
use std::sync::Mutex;

/// Game fields per second (PAL 50; NTSC runs 60: the settle clock then ticks 20 % fast, which is harmless).
pub const FIELDS_PER_S: f32 = 50.0;
/// Seconds a crater keeps its full depth before it starts to settle.
pub const HOLD_S: f32 = 60.0;
/// Settling step (m): the bowl gets this much shallower per step.
pub const SETTLE_STEP: f32 = 0.02;
/// The most craters kept (the 17th flattens the oldest).
pub const MAX_RING: usize = 16;
/// A fire this high above snow (m) still melts it.
pub const FIRE_REACH: f32 = 1.5;
/// [b89] A blast this high above the listed ground (m) still digs a crater / pit (higher = an air burst: no crater) [I].
pub const BLAST_REACH: f32 = 2.0;
/// Fields between two melt stamps of one fire (about 50 ms).
pub const MELT_EVERY: u64 = 3;
/// A walker slower than this (m per field) leaves nothing.
pub const MIN_STRIDE: f32 = 0.02;
/// A walker this far from the hero (m) is not looked at.
pub const WALK_RANGE: f32 = 20.0;
/// [b89] P3: a walker is a mover that walks: at most this fast (m per field; 15 m/s at 50 fields a second) [I], ...
pub const WALK_MAX: f32 = 0.30;
/// ... seen for at least this many fields in a row (a shot or a thrown piece lives shorter or moves faster) [I], ...
pub const WALK_AGE: u16 = 8;
/// ... with its base (the moby position) on the listed ground: this far above or below it (m) [I]. A low flier (a rocket a hand
/// over the snow) is no walker: build 88 cut the long straight trench of the user's Grelbin picture with one.
pub const WALK_FEET: f32 = 0.15;
/// A mover that jumps more than this in one field is a new one (a record handed to another moby, a teleport) (m).
pub const NEW_MOVER: f32 = 1.0;

/// A flame near the ground (a pack's fire reader): `at` = its base, `r` = its melt radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fire {
	pub at: [f32; 3],
	pub r: f32,
}

/// What a pack hands over for one game field.
#[derive(Default)]
pub struct Inputs<'a> {
	pub hero: Option<[f32; 3]>,
	pub walkers: &'a [Walker],
	pub clear: &'a [Clear],
	pub fires: &'a [Fire],
	/// The mobys the game drew (record, position, radius; not the hero): walkers and clear discs are derived from their motion.
	pub movers: &'a [(u32, [f32; 3], f32)],
	/// [b104] RV2-F3: the scene lists no snow / sand ground (`Gpu::has_ground` false; default false = the full field): `field` only
	/// keeps its level / field / test-crater bookkeeping, drops this field's blasts and publishes nothing (no per-field allocations,
	/// no FEED lock). Every source answer needs listed ground, so nothing it would publish could be drawn.
	pub no_ground: bool,
}

struct Own {
	c: Crater,
	birth: u64,
	/// [b103] R43: dug in snow: the layer is cleared over it (`snow_clears`).
	snow: bool,
}

#[derive(Default)]
struct State {
	level: Option<u32>,
	pending: Vec<([f32; 3], CraterKind)>,
	fresh: Vec<Crater>,
	own: Vec<Own>,
	live: Option<Vec<Crater>>,
	test_done: bool,
	/// [b92] K n2: the new fields of this level the test crater has waited for its listed ground.
	test_wait: u32,
	last_melt: u64,
	last_field: Option<u64>,
	/// [b105 M] RV2-B2: what the pack's field counter lost by going back (`advance_base`); the clock is `field + base`.
	base: u64,
	fires: Vec<Fire>,
	prev: Option<HashMap<u32, Track>>,
	/// `RAC_SNOW_LOG=2`: the fast low movers already printed (once per record).
	logged: Vec<u32>,
	/// `RAC_GROUND_TEST_BURST`: the hero's first position (the test blasts are placed from it) and the next field one fires.
	test_burst: Option<([f32; 3], u64)>,
}

/// One mover over the fields: its last position, the fields it has stood still, the fields it has been seen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Track {
	p: [f32; 3],
	still: u16,
	age: u16,
}

static S: Mutex<State> = Mutex::new(State {
	level: None,
	pending: Vec::new(),
	fresh: Vec::new(),
	own: Vec::new(),
	live: None,
	test_done: false,
	test_wait: 0,
	last_melt: 0,
	last_field: None,
	base: 0,
	fires: Vec::new(),
	prev: None,
	logged: Vec::new(),
	test_burst: None,
});

thread_local! {
	/// [b105 M] RV2-B3: this thread is inside `field` (holds `S` while it calls the pack's `under` closure and `accept`).
	static IN_FIELD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Marks the thread as inside `field` while it lives.
struct Held;

impl Held {
	fn new() -> Held {
		IN_FIELD.with(|f| f.set(true));
		Held
	}
}

impl Drop for Held {
	fn drop(&mut self) {
		IN_FIELD.with(|f| f.set(false));
	}
}

/// [b105 M] RV2-B3: every lock of `S` except `field`'s own. `field` holds `S` through `accept` and the caller's `under`; a std Mutex is not
/// reentrant, so a pack that routes `under` through `dent_dz` / `on_blast` / ... would deadlock. On the thread that is inside `field` this
/// answers Err (the call does nothing / answers 0: a blast noted in that window is dropped) instead.
fn lock_s() -> Result<std::sync::MutexGuard<'static, State>, ()> {
	if IN_FIELD.with(std::cell::Cell::get) {
		return Err(());
	}
	S.lock().map_err(|_| ())
}

/// A flame the engine's fire code draws (a ground tongue, a jet node): `r` = its radius. Kept per 25 cm cell, at most 64 per field.
pub fn note_fire(at: [f32; 3], r: f32) {
	if !crate::ground_tune::get().snow_melt || crate::snow_option::level() == 0 || !at.iter().all(|v| v.is_finite()) {
		return;
	}
	if let Ok(mut s) = lock_s() {
		gather(&mut s.fires, &[Fire { at, r }], NOTE_FIRE_R);
	}
}

/// The most fires kept until the next melt stamp.
pub const MAX_FIRES: usize = 64;

/// The radius cap of an engine-drawn flame (`note_fire`, as build 102).
pub const NOTE_FIRE_R: f32 = 1.5;
/// [b103 K] review A-m1: the radius cap of the pack's own fires (`Inputs::fires`): build 102 stamped them up to 3 m.
pub const PACK_FIRE_R: f32 = 3.0;

/// Adds `new` to the fires waiting for the next melt stamp: one per 25 cm cell (the first wins), at most `MAX_FIRES`, r 0.2..`r_max` m
/// (`NOTE_FIRE_R` for the engine's flames, `PACK_FIRE_R` for the pack's fires).
pub fn gather(acc: &mut Vec<Fire>, new: &[Fire], r_max: f32) {
	let cell = |p: [f32; 3]| ((p[0] * 4.0).floor() as i32, (p[1] * 4.0).floor() as i32, (p[2] * 4.0).floor() as i32);
	for f in new {
		if acc.len() < MAX_FIRES && f.at.iter().all(|v| v.is_finite()) && !acc.iter().any(|a| cell(a.at) == cell(f.at)) {
			acc.push(Fire { at: f.at, r: f.r.clamp(0.2, r_max) });
		}
	}
}

/// [b103] R50: the fires a melt stamp of field `field` takes: all gathered since the last stamp (`last` = its field), or none
/// while one is not due (build 102 took them every field and stamped every `MELT_EVERY`th: 2 of 3 fields' fires were lost).
pub fn melt_due(acc: &mut Vec<Fire>, field: u64, last: &mut u64) -> Vec<Fire> {
	if field.wrapping_sub(*last) < MELT_EVERY {
		return Vec::new();
	}
	*last = field;
	std::mem::take(acc)
}

/// [b126 Q9] Does Snow & sand take blasts now (craters or blast particles on, Snow & sand not Off)? The fire's blast watch judges
/// explosions for it also while Fire is not drawn (viewer/firefx.rs).
pub fn wants_blasts() -> bool {
	let t = crate::ground_tune::get();
	(t.craters || t.bursts) && crate::snow_option::level() != 0
}

/// A blast of `kind` at `at` (world metres): resolved at the next `field` (a crater on listed sand, a carve + melt stamp on snow,
/// nothing elsewhere). The size follows `cratersize`.
pub fn on_blast(at: [f32; 3], kind: CraterKind) {
	if !wants_blasts() {
		return;
	}
	if let Ok(mut s) = lock_s() {
		if s.pending.len() < 64 {
			s.pending.push((at, kind));
		}
	}
}

/// Blast sprite size (the scale of firefx_blast.rs: 3 = a thrown bomb's fire bed) -> crater kind. [I] thresholds; a find-out run
/// owes the real sizes of a rocket, a bomb and a R.Y.N.O. shot (b88\D\handoff_D3.md).
pub const SMALL_BELOW: f32 = 2.0;
pub const MEDIUM_BELOW: f32 = 5.0;

pub fn kind_for_size(size: f32) -> CraterKind {
	if size < SMALL_BELOW {
		CraterKind::Small
	} else if size < MEDIUM_BELOW {
		CraterKind::Medium
	} else {
		CraterKind::Big
	}
}

/// `on_blast` for a blast known only by its sprite size (the fire code's blasts: the player's explosive shots).
pub fn on_size_blast(at: [f32; 3], size: f32) {
	on_blast(at, kind_for_size(size));
}

/// The craters made since the last call (the collision stage rewrites its cells for them). `RAC_GROUND_TEST_CRATER=x,y,z,R` comes
/// back once per level, at the first field whose listed ground answers at its centre (at the latest after `TEST_WAIT` fields), if
/// `accept` keeps it.
pub fn take_new() -> Vec<Crater> {
	lock_s().map(|mut s| std::mem::take(&mut s.fresh)).unwrap_or_default()
}

/// The collision stage's live list (what Ratchet really stands on); published instead of this module's own list while it is set.
pub fn set_live(list: &[Crater]) {
	if let Ok(mut s) = lock_s() {
		s.live = Some(list.to_vec());
	}
}

/// The collision stage stopped (switched off, the region full, refused): this module's own settling list is published again.
pub fn clear_live() {
	if let Ok(mut s) = lock_s() {
		s.live = None;
	}
}

/// [b91] K m3 (review 90 A-m3): the collision's crater dents at (x, y) (m; < 0 in a bowl, 0 without the live list): what the hero
/// stands on there relative to the listed ground (groundfx steps.rs `Steps::field`). Locks S: never call it while S is held.
pub fn dent_dz(x: f32, y: f32) -> f32 {
	lock_s().ok().and_then(|s| s.live.as_deref().map(|l| crate::ground_crater::dz(l, x, y))).unwrap_or(0.0)
}

/// A level change: everything forgotten.
pub fn reset() {
	if let Ok(mut s) = lock_s() {
		*s = State::default();
	}
	ground_feed::clear();
}

/// The depth of a crater of depth `d` `age` fields after its birth: full for `HOLD_S`, then 2 cm shallower per step over `settle_s`
/// seconds in total (0 = gone).
pub fn settled_depth(d: f32, age: u64, settle_s: f32) -> f32 {
	let hold = (HOLD_S * FIELDS_PER_S) as u64;
	if age <= hold {
		return d;
	}
	let steps = (d / SETTLE_STEP).ceil().max(1.0);
	let per = (settle_s.max(1.0) * FIELDS_PER_S / steps).max(1.0);
	let done = ((age - hold) as f32 / per).floor();
	(d - done * SETTLE_STEP).max(0.0)
}

/// The walkers and the standing objects of one field from the mobys the game drew: a moby seen `WALK_AGE` fields in a row that
/// moved 2..30 cm sideways since the last field (|dz| < 8 cm) is a walker candidate (its stride = the move; `walker_prints` then
/// wants its base on the listed ground); one that has stood still for 30 fields near the ground, 0.15..1.5 m wide, clears the snow
/// layer around it (crates, vendors, pickups: nothing is buried). `prev` keeps the track per record; `fast` gets the movers that
/// moved like a shot (faster than a walker, `RAC_SNOW_LOG=2` names them).
fn track(prev: &mut HashMap<u32, Track>, movers: &[(u32, [f32; 3], f32)], walkers: &mut Vec<Walker>, clear: &mut Vec<Clear>, fast: &mut Vec<(u32, [f32; 3], f32, f32)>) {
	let mut next = HashMap::with_capacity(movers.len());
	for &(id, p, r) in movers {
		if !p.iter().all(|v| v.is_finite()) {
			continue;
		}
		let t = match prev.get(&id) {
			Some(q) => {
				let v = [p[0] - q.p[0], p[1] - q.p[1], p[2] - q.p[2]];
				let sp = (v[0] * v[0] + v[1] * v[1]).sqrt();
				if sp > NEW_MOVER || v[2].abs() > NEW_MOVER {
					Track { p, still: 0, age: 0 }
				} else {
					let age = q.age.saturating_add(1);
					if (MIN_STRIDE..WALK_MAX).contains(&sp) && v[2].abs() < 0.08 && (0.1..2.0).contains(&r) && age >= WALK_AGE {
						walkers.push(Walker { at: p, vel: v, r: r.min(0.6) });
					} else if sp >= WALK_MAX && fast.len() < 16 {
						fast.push((id, p, sp, r));
					}
					let still = if sp < 0.005 && v[2].abs() < 0.005 { q.still.saturating_add(1) } else { 0 };
					Track { p, still, age }
				}
			}
			None => Track { p, still: 0, age: 0 },
		};
		if t.still >= 30 && (0.15..1.5).contains(&r) {
			clear.push(Clear { at: p, r: r * 0.8 });
		}
		next.insert(id, t);
	}
	*prev = next;
}

/// Speed -> stride stamp helper: true when a walker may print (moving, on listed ground, outside every clear disc). [b90] K6 (review
/// 89 B-m3): `dent` = the craters the collision really dents (the live list; empty while crater collision is off): a walker standing
/// in a dented crater is up to its depth below the listed height, so its feet are compared with the dented ground.
pub fn walker_prints(w: &Walker, clear: &[Clear], dent: &[Crater], under: &dyn Fn([f32; 3]) -> Option<(GroundKind, f32)>) -> bool {
	let sp = (w.vel[0] * w.vel[0] + w.vel[1] * w.vel[1]).sqrt();
	if sp < MIN_STRIDE || !sp.is_finite() {
		return false;
	}
	if clear.iter().any(|c| {
		let (dx, dy) = (c.at[0] - w.at[0], c.at[1] - w.at[1]);
		dx * dx + dy * dy < c.r * c.r
	}) {
		return false;
	}
	// [b103] R56: no prints on dirt (`GroundKind::prints`).
	under(w.at).is_some_and(|(k, z)| k.prints() && (w.at[2] - (z + crate::ground_crater::dz(dent, w.at[0], w.at[1]))).abs() <= WALK_FEET)
}

/// `RAC_SNOW_LOG` read once (as groundfx `log`).
fn snow_log() -> u8 {
	static L: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
	*L.get_or_init(|| std::env::var("RAC_SNOW_LOG").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(0))
}

/// `RAC_SNOW_LOG=2` (find-out runs, P3): each mover that moved faster than a walker within 1 m above the listed ground, once per
/// record: its record, where, speed (m per field), height over the ground and radius. Names the low fliers that build 88 took for
/// walkers.
fn log_fast(logged: &mut Vec<u32>, fast: &[(u32, [f32; 3], f32, f32)], under: &dyn Fn([f32; 3]) -> Option<(GroundKind, f32)>) {
	for &(id, p, sp, r) in fast {
		if logged.contains(&id) {
			continue;
		}
		if let Some((k, z)) = under(p).filter(|&(_, z)| (-0.3..1.0).contains(&(p[2] - z))) {
			eprintln!("snow: fast low mover rec {id:#x} at {p:?} speed {sp:.3} m/field height {:.2} m over {k:?} radius {r:.2}", p[2] - z);
			if logged.len() >= 256 {
				logged.remove(0);
			}
			logged.push(id);
		}
	}
}

/// [b92] K n1 (review 91 A-n1): the refused / shrunk crater lines a session prints without RAC_SNOW_LOG or a RAC_GROUND_TEST_* switch.
pub const ACCEPT_LINES: u32 = 20;

/// `RAC_GROUND_TEST_CRATER` or `RAC_GROUND_TEST_BURST` set (read once): a test run logs every refused / shrunk crater.
fn ground_test() -> bool {
	static T: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
	*T.get_or_init(|| ["RAC_GROUND_TEST_CRATER", "RAC_GROUND_TEST_BURST"].iter().any(|k| std::env::var_os(k).is_some()))
}

/// Whether the refused / shrunk line number `n` (0 = the session's first) is printed: the first `ACCEPT_LINES` always (a tour proves
/// that the picture and the collision agree), the rest only with `RAC_SNOW_LOG` >= 1 or a test switch (a player firing explosives
/// on the dunes writes no line per blast for the whole session). `Some(true)` = printed and the last one of the cap (say so).
fn accept_line(n: u32, log: u8, test: bool) -> Option<bool> {
	if log >= 1 || test {
		Some(false)
	} else if n < ACCEPT_LINES {
		Some(n + 1 == ACCEPT_LINES)
	} else {
		None
	}
}

/// [b91] K n3 / m1: `ground_crater::accept` with ONE line per refused or shrunk crater (capped: `accept_line`) and, with RAC_SNOW_LOG
/// >= 1, the accept's time and probe count per crater.
fn accept_logged(under: &dyn Fn([f32; 3]) -> Option<(GroundKind, f32)>, c: Crater) -> Option<Crater> {
	static LINES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
	let t0 = std::time::Instant::now();
	let (a, probes) = crate::ground_crater::accept_probes(under, c);
	if snow_log() >= 1 {
		eprintln!("snow: crater accept {:.3} ms {probes} probes", t0.elapsed().as_secs_f64() * 1e3);
	}
	if a.is_some_and(|k| k.r >= c.r) {
		return a;
	}
	let Some(last) = accept_line(LINES.fetch_add(1, std::sync::atomic::Ordering::Relaxed), snow_log(), ground_test()) else { return a };
	let tail = if last { " (the last such line of this session; RAC_SNOW_LOG=1 shows them all)" } else { "" };
	match a {
		None => eprintln!("snow: crater refused at {:?} R {:.2}{tail}", c.at, c.r),
		Some(k) => eprintln!("snow: crater shrunk at {:?} R {:.2} -> {:.2}{tail}", c.at, c.r, k.r),
	}
	a
}

/// [b92] K n2: the most fields of a level the test crater waits for the listed ground at its centre (about 10 s; a crater placed
/// off the listed ground is then decided, and refused, as before).
pub const TEST_WAIT: u32 = 600;

/// The test crater `c` is decided now: the listed ground answers at its centre (`blast_ground`'s reach around the given height), or
/// it has waited `TEST_WAIT` fields (`waited` = the fields of this level already waited).
fn test_ready(under: &dyn Fn([f32; 3]) -> Option<(GroundKind, f32)>, c: Crater, waited: u32) -> bool {
	waited >= TEST_WAIT || blast_ground(c.at, under).is_some()
}

fn test_crater() -> Option<Crater> {
	let v: Vec<f32> = std::env::var("RAC_GROUND_TEST_CRATER").ok()?.split(',').filter_map(|s| s.trim().parse().ok()).collect();
	let &[x, y, z, r] = v.as_slice() else { return None };
	Crater::sized([x, y, z], r, crate::ground_crater::SLOPE_K * r)
}

/// [b89] `RAC_GROUND_TEST_BURST=dx,dy,kind,every[,n]` (dev, pictures and timing of the blast particles): every `every` fields a
/// blast of `kind` (0 Small, 1 Medium, 2 Big) at the hero's FIRST position + (dx, dy) m, `n` (1..8, default 1) of them 2.5 m apart
/// along x. They are pushed into `pending` directly (not through `on_blast`); `field` then treats them as a real shot's (pits,
/// craters and particles, with every key as set; review 89 B-n2).
fn test_bursts(s: &mut State, hero: Option<[f32; 3]>, field: u64) {
	static SPEC: std::sync::OnceLock<Option<([f32; 2], CraterKind, u64, usize)>> = std::sync::OnceLock::new();
	let spec = SPEC.get_or_init(|| {
		let v: Vec<f32> = std::env::var("RAC_GROUND_TEST_BURST").ok()?.split(',').filter_map(|s| s.trim().parse().ok()).collect();
		let kind = match v.get(2).copied().unwrap_or(1.0) as u32 {
			0 => CraterKind::Small,
			1 => CraterKind::Medium,
			_ => CraterKind::Big,
		};
		Some(([*v.first()?, *v.get(1)?], kind, (v.get(3).copied().unwrap_or(100.0) as u64).max(1), (v.get(4).copied().unwrap_or(1.0) as usize).clamp(1, 8)))
	});
	let (Some((d, kind, every, n)), Some(h)) = (*spec, hero) else { return };
	let (at, next) = *s.test_burst.get_or_insert((h, field + every));
	if field < next {
		return;
	}
	s.test_burst = Some((at, field + every));
	for i in 0..n {
		if s.pending.len() < 64 {
			s.pending.push(([at[0] + d[0] + 2.5 * i as f32, at[1] + d[1], at[2] + 0.5], kind));
		}
	}
}

/// The listed ground a blast at `at` hits: within 0.5 m above the blast's centre down to `BLAST_REACH` below it. [b90] K6 (review 89
/// B-m1): `under` (groundfx surface.rs `Surface::under` semantics) answers ground at most 0.6 m above and 1.5 m below its probe, so
/// one probe 0.1 m under the blast covers +0.5..-1.6 m (the highest ground there wins, as before) and, only when it finds none, a
/// second 0.5 m under it covers down to -2.0 m (the big bombs' sprite centres sit up to 2 m over the ground [I]).
fn blast_ground(at: [f32; 3], under: &dyn Fn([f32; 3]) -> Option<(GroundKind, f32)>) -> Option<(GroundKind, f32)> {
	under([at[0], at[1], at[2] - 0.1])
		.or_else(|| under([at[0], at[1], at[2] - 0.5]))
		.filter(|&(_, z)| at[2] - z <= BLAST_REACH && at[2] - z >= -0.5)
}

/// [b103] R55: blasts inside a standing crater within this many fields of its making (or its last deepening) are the same
/// explosion's sprites [C R52: the user's log, 16 craters within 12 fields]: they merge into it (at most as big as the biggest).
pub const MERGE_FIELDS: u64 = 30;
/// [b103] R55: a later blast inside a standing crater deepens it from its current (settled) floor by this part of its own depth.
pub const DEEPEN_PART: f32 = 0.5;
/// [b103] R55: deepening stops this high (m) above world z 0: the collision lattice's z row 0 (rac-formats coll_cells `cell_of`,
/// `p.div_euclid(CELL_Z)`; coll_dent drops a piece whose cell index is below 0: the game's unsigned lookup never reaches it), so a
/// dented face never leaves the tree's index (= a hole to fall through) [C coll_dent.rs `rebuild`, `probe_down`: lattice z = world z x 64, no offset].
pub const FLOOR_Z: f32 = 0.5;

/// The deepest a crater at `at` may be dug by later blasts: `MAX_DEPTH`, kept `FLOOR_Z` above world z 0 (never below one blast's).
pub fn deep_cap(at: [f32; 3]) -> f32 {
	crate::ground_crater::MAX_DEPTH.min((at[2] - FLOOR_Z).max(crate::ground_crater::BLAST_DEPTH))
}

/// [b103] R52 + R55: what a new blast crater does to the standing craters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dig {
	/// No standing crater there: a new crater (through `accept`).
	New(Crater),
	/// Standing crater `i` becomes this one: SAME centre (the collision's entry is replaced in place, coll_ram `take`), deeper and /
	/// or wider; walls stay at most 45 degrees (R >= D / SLOPE_K).
	Grow(usize, Crater),
	/// Nothing changes (a sprite of the explosion that made the crater, or the crater is at its cap).
	Keep,
}

/// [b103] R52 ("why cant i have more than 1 crater on sand??"): one explosion shows many blast sprites, each fed `on_blast`; build 102
/// made one crater per sprite and the ring (`MAX_RING` = coll_ram `MAX` 16) filled with one spot's copies. R55 ("if i make a crater
/// and throw a bomb in there it will deepen the crater and so on"): a later blast inside a standing crater digs it deeper from its
/// current floor (`DEEPEN_PART` of its own depth, at least its own depth), widened so the walls stay walkable, up to `deep_cap`.
/// `have` = the standing craters (settled depth, field of making or last deepening); a crater at its cap only widens to a bigger
/// blast. Separate spots keep their own craters.
pub fn dig(have: &[(Crater, u64)], c: &Crater, field: u64) -> Dig {
	let dist = |o: &Crater| (o.at[0] - c.at[0]).hypot(o.at[1] - c.at[1]);
	let fresh = |born: u64| field.saturating_sub(born) < MERGE_FIELDS;
	// The same explosion: its sprites spread over about its own size (the user's log: ~1.5 m), so a fresh crater takes any overlap.
	let hit = have.iter().enumerate().filter(|(_, (o, born))| o.d > 0.0 && dist(o) < if fresh(*born) { o.r + c.r } else { o.r });
	let Some((i, &(o, born))) = hit.min_by(|a, b| dist(&a.1 .0).total_cmp(&dist(&b.1 .0))) else { return Dig::New(*c) };
	let d = if fresh(born) { c.d.max(o.d) } else { (o.d + DEEPEN_PART * c.d).max(c.d).min(deep_cap(o.at)).max(o.d) };
	let r = o.r.max(c.r).max(d / crate::ground_crater::SLOPE_K);
	match Crater::sized(o.at, r, d) {
		Some(g) if g.d > o.d + 1e-3 || g.r > o.r + 1e-4 => Dig::Grow(i, g),
		_ => Dig::Keep,
	}
}

/// The pit radius of a blast of `kind` in snow (m), `cratersize` applied.
fn pit_r(kind: CraterKind, size_pct: f32) -> f32 {
	kind.base().0 * size_pct.clamp(50.0, 200.0) / 100.0
}

/// [b103] R43: what `dig_at` did with a blast crater.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Dug {
	/// A new crater, or a standing one grown into this (its centre kept).
	Made(Crater),
	/// A sprite of the explosion that made a standing crater, or the crater is at its cap: nothing changes.
	Kept,
	/// A new crater `accept` refused (the crater mesh would not show it over its whole radius).
	Refused,
}

/// [b103] R43: the snow layer's clear disc over a crater dug in snow: the whole bowl (its uneven edge comes IN from R, crater_shape
/// `OUTLINE`), tapering out over `tiles_gpu::CLEAR_TAPER` past it, so the layer is never drawn over the hole.
pub fn snow_clear(c: &Crater) -> Clear {
	Clear { at: c.at, r: c.r }
}

/// [b103] R43: the clear discs of the published `craters` that were dug in snow (`snow` = their centres).
fn snow_clears(craters: &[Crater], snow: &[[f32; 3]]) -> Vec<Clear> {
	craters.iter().filter(|c| snow.contains(&c.at)).map(snow_clear).collect()
}

/// [b103] R43 ("the snow craters should be more like sand ones. irregular and deeper"): a blast in snow digs a crater like sand
/// (`Crater::new` + `accept` + `dig_at`: the uneven outline, down through the layer into the ground under it, the same merge / deepen
/// rules; the collision dents with the same crater_shape `dz`), the layer cleared over it (`snow_clears`, every field it stands),
/// its lip and melt halo stamped around it once per dig (`snow_pit` at the crater's radius). A crater `accept` refuses (the mesh would
/// not show it whole, e.g. on a snow edge) leaves the build 89 pit in the layer alone; a sprite of the same explosion adds nothing.
fn snow_blast(s: &mut State, under: &dyn Fn([f32; 3]) -> Option<(GroundKind, f32)>, kind: CraterKind, at: [f32; 3], field: u64, t: &crate::ground_tune::GroundTune) {
	let made = Crater::new(kind, at, t.crater_size_pct as f32).map(|c| dig_at(s, under, c, field, t.crater_settle_s as f32, true));
	match made {
		Some(Dug::Made(c)) => snow_pit(c.at, c.r),
		Some(Dug::Kept) => {}
		Some(Dug::Refused) | None => snow_pit(at, pit_r(kind, t.crater_size_pct as f32)),
	}
}

/// A blast in snow: [b89] P4 a bowl (carved to the ground at the centre, a smooth wall up to the layer's top), a thrown-out lip
/// around it and a melt that fades out past the rim (build 88: a flat carved disc + a flat melt disc = stepped flat rings).
fn snow_pit(at: [f32; 3], r: f32) {
	ground_feed::stamp(Stamp::bowl(at, r, 0.5 * r, 1.25, [1.0, 0.0, 0.35, 1.0]));
	ground_feed::stamp(Stamp::bowl(at, r * 1.35, 0.0, 1.0, [0.0, 0.7, 0.0, 0.0]));
}

/// [b157] The listed ground's height at (x, y) probed from the crater centre's height `z` (the liquid clamp's bowl probe).
fn bowl_ground(under: &dyn Fn([f32; 3]) -> Option<(GroundKind, f32)>, z: f32) -> impl Fn(f32, f32) -> Option<f32> + '_ {
	move |x, y| under([x, y, z]).map(|(_, g)| g)
}

/// [b157 A] `dg` with the crater's depth kept over the level's liquid ocean (`ground_crater::limit_to_liquid`): decided here, once, so the
/// picture and the collision (both follow the accepted crater) agree. A dig left under the minimum depth is no change.
fn limit_dig(dg: Dig, have: &[(Crater, u64)], under: &dyn Fn([f32; 3]) -> Option<(GroundKind, f32)>) -> Dig {
	match dg {
		Dig::New(c) => crate::ground_crater::limit_to_liquid(c, &bowl_ground(under, c.at[2])).map_or(Dig::Keep, Dig::New),
		Dig::Grow(i, g) => match crate::ground_crater::limit_to_liquid(g, &bowl_ground(under, g.at[2])) {
			Some(k) if k.d > have[i].0.d + 1e-3 || k.r > have[i].0.r + 1e-4 => Dig::Grow(i, k),
			_ => Dig::Keep,
		},
		keep => keep,
	}
}

/// [b103] R52 / R55: blast crater `c` made, merged into or deepening a standing crater (`dig`). A grown crater goes through
/// `accept` like a new one; when its wider radius does not fit the sand (or shrinks below the standing radius) it is dug deeper at
/// the standing radius alone (as deep as the walls let it). The grown crater replaces the standing one as the newest of the ring
/// (`fresh`: the collision replaces its entry of the same centre, coll_ram `take`).
/// [b103] R43: `snow` = dug in snow (a grown crater stays snow once either part was).
fn dig_at(s: &mut State, under: &dyn Fn([f32; 3]) -> Option<(GroundKind, f32)>, c: Crater, field: u64, settle_s: f32, snow: bool) -> Dug {
	let have: Vec<(Crater, u64)> = s.own.iter().map(|o| (Crater { d: settled_depth(o.c.d, field.saturating_sub(o.birth), settle_s), ..o.c }, o.birth)).collect();
	let dg = limit_dig(dig(&have, &c, field), &have, under);
	let made = match dg {
		Dig::Keep => return Dug::Kept,
		Dig::New(c) => accept_logged(under, c).map(|c| (None, c)),
		Dig::Grow(i, g) => {
			let o = have[i].0;
			let deeper = |k: &Crater| k.r >= o.r - 1e-4 && (k.d > o.d + 1e-3 || k.r > o.r + 1e-4);
			let k = if g.r > o.r + 1e-4 { accept_logged(under, g).filter(deeper) } else { Some(g) };
			k.or_else(|| Crater::sized(o.at, o.r, g.d).filter(deeper)).map(|k| (Some(i), k))
		}
	};
	let Some((was, c)) = made else { return if matches!(dg, Dig::New(_)) { Dug::Refused } else { Dug::Kept } };
	let mut snow = snow;
	match was {
		Some(i) => {
			snow |= s.own.remove(i).snow;
		}
		None if s.own.len() >= MAX_RING => {
			s.own.remove(0);
		}
		None => {}
	}
	s.own.push(Own { c, birth: field, snow });
	s.fresh.push(c);
	Dug::Made(c)
}

/// [b105 M] RV2-B2: the field counter went back from `was` to `now` (R&C1's is the level frame counter: an F9 load or a death): the
/// clock every age is measured on (`field + base`) goes on from where it was, so a held crater keeps its age.
fn advance_base(base: &mut u64, was: u64, now: u64) {
	*base += was - now;
}

/// One game field. `level` = the pack's level key (a change = `reset`), `field` = the game's field counter (a repeated value does
/// nothing: R&C2 calls this with every drawn frame). `under` = the listed ground (`Gpu::ground_under`).
pub fn field(level: u32, raw_field: u64, inp: &Inputs, under: &dyn Fn([f32; 3]) -> Option<(GroundKind, f32)>) {
	field_open(level, raw_field, inp, under, under);
}

/// [b132 K] `field` with a second probe `open` for the crater accept (`Gpu::ground_under_open`: ground under a decal answers None, so a
/// crater shrinks or is refused there); everything else asks `under`.
pub fn field_open(level: u32, raw_field: u64, inp: &Inputs, under: &dyn Fn([f32; 3]) -> Option<(GroundKind, f32)>, open: &dyn Fn([f32; 3]) -> Option<(GroundKind, f32)>) {
	if crate::snow_option::level() == 0 {
		return;
	}
	let t = crate::ground_tune::get();
	let Ok(mut s) = S.lock() else { return };
	let held = Held::new();
	if s.level != Some(level) {
		*s = State::default();
		s.level = Some(level);
		ground_feed::clear();
	}
	if s.last_field == Some(raw_field) {
		return;
	}
	if let Some(was) = s.last_field.filter(|&was| raw_field < was) {
		let st = &mut *s;
		advance_base(&mut st.base, was, raw_field);
	}
	s.last_field = Some(raw_field);
	// [b105 M] RV2-B2: the monotone game clock all ages, melt stamps and the test bursts below use.
	let field = raw_field + s.base;
	if !s.test_done {
		// [b91] K n3 (review 90 A-n3: the build 90 tour's test crater on Barlow's metal plate was not drawn but dented the collision):
		// the test crater goes through `accept` like a blast's. [b92] K n2 (review 91 A-n2): decided only once the listed ground
		// answers at its centre (the scene's ground may come in after the level's first field), at the latest after `TEST_WAIT` fields.
		let c = test_crater();
		let ready = c.is_some_and(|c| test_ready(under, c, s.test_wait));
		s.test_wait = s.test_wait.saturating_add(1);
		if c.is_none() || ready {
			s.test_done = true;
		}
		if let Some(c) = c.filter(|_| ready) {
			if s.test_wait > 1 {
				eprintln!("snow: test crater decided after {} fields of this level", s.test_wait);
			}
			if let Some(c) = crate::ground_crater::limit_to_liquid(c, &bowl_ground(under, c.at[2])).and_then(|c| accept_logged(open, c)) {
				let snow = matches!(under(c.at), Some((GroundKind::Snow, _)));
				s.own.push(Own { c, birth: field, snow });
				s.fresh.push(c);
			}
		}
	}
	if inp.no_ground {
		for (at, kind) in s.pending.drain(..) {
			if snow_log() >= 1 {
				eprintln!("snow: blast at {at:?} ({kind:?}) on a level without listed ground");
			}
		}
		return;
	}
	let (mut walk_in, mut clear_in) = (inp.walkers.to_vec(), inp.clear.to_vec());
	let mut fast = Vec::new();
	{
		let st = &mut *s;
		track(st.prev.get_or_insert_with(HashMap::new), inp.movers, &mut walk_in, &mut clear_in, &mut fast);
	}
	if snow_log() >= 2 {
		log_fast(&mut s.logged, &fast, under);
	}
	if t.snow_melt {
		gather(&mut s.fires, inp.fires, PACK_FIRE_R);
	} else {
		s.fires.clear();
	}
	test_bursts(&mut s, inp.hero, field);
	let pending = std::mem::take(&mut s.pending);
	// [b89] R35: the crater sits ON the ground under the blast, not at the blast's own height (the explosion sprite is in the air;
	// the terrain's hole test `viewer.rs crater_hole` only cuts ground within 15 cm of the crater's height, so a crater at the
	// sprite's height showed only its raised rim: the user's grey ring on Tabora).
	for (at, kind) in pending {
		let hit = blast_ground(at, under);
		if hit.is_none() && snow_log() >= 1 {
			// [b103] R45 ("tube also doesnt make craters"): a blast that digs nothing names itself (an air burst, or ground the
			// listed ground does not reach).
			eprintln!("snow: blast at {at:?} ({kind:?}) finds no listed ground from 0.5 m above down to {BLAST_REACH} m below");
		}
		let hit = hit.map(|(k, z)| (k, [at[0], at[1], z]));
		if let (Some((k, at)), true) = (hit, t.bursts) {
			ground_feed::burst(Burst { at, r: pit_r(kind, t.crater_size_pct as f32), kind: k });
		}
		if !t.craters {
			continue;
		}
		match hit {
			// [b103] R56: dirt takes the sand path (`sandlike`).
			Some((k, at)) if k.sandlike() => {
				// [b90] K1 (review 89 A-M1): only a crater the crater mesh shows over its whole radius (ground_crater.rs `accept`, the
				// mesh's own `fit`): no dent where the picture shows flat sand. [b103] R52 / R55: one crater per spot (`dig`).
				if let Some(c) = Crater::new(kind, at, t.crater_size_pct as f32) {
					dig_at(&mut s, open, c, field, t.crater_settle_s as f32, false);
				}
			}
			Some((GroundKind::Snow, at)) => snow_blast(&mut s, open, kind, at, field, &t),
			_ => {}
		}
	}
	if t.snow_melt {
		let st = &mut *s;
		for f in melt_due(&mut st.fires, field, &mut st.last_melt) {
			if let Some((GroundKind::Snow, z)) = under(f.at) {
				if f.at[2] - z <= FIRE_REACH {
					ground_feed::stamp(Stamp::disc([f.at[0], f.at[1], z], f.r.clamp(0.2, 3.0), [0.0, 1.0, 0.0, 0.0]));
				}
			}
		}
	}
	let mut walkers: Vec<Walker> = Vec::new();
	if t.walkers {
		let h = inp.hero.unwrap_or([0.0; 3]);
		let d2 = |w: &Walker| (w.at[0] - h[0]).powi(2) + (w.at[1] - h[1]).powi(2);
		let dent: &[Crater] = s.live.as_deref().unwrap_or(&[]);
		walkers = walk_in.iter().filter(|w| (inp.hero.is_none() || d2(w) < WALK_RANGE * WALK_RANGE) && walker_prints(w, &clear_in, dent, under)).copied().collect();
		walkers.sort_by(|a, b| d2(a).total_cmp(&d2(b)));
		walkers.truncate(MAX_WALKERS);
	}
	let craters = match &s.live {
		Some(l) => l.clone(),
		None => {
			let own = &mut s.own;
			own.retain(|o| settled_depth(o.c.d, field.saturating_sub(o.birth), t.crater_settle_s as f32) > 0.0);
			own.iter().map(|o| Crater { d: settled_depth(o.c.d, field.saturating_sub(o.birth), t.crater_settle_s as f32), ..o.c }).collect()
		}
	};
	// [b103] R43: the snow layer is cleared over every standing snow crater (first: the cap never drops a hole's disc).
	let snow: Vec<[f32; 3]> = s.own.iter().filter(|o| o.snow).map(|o| o.c.at).collect();
	drop(s);
	drop(held);
	clear_in.splice(0..0, snow_clears(&craters, &snow));
	clear_in.truncate(ground_feed::MAX_CLEAR);
	ground_feed::publish(Facts { clear: clear_in, walkers, craters });
}

#[cfg(test)]
mod tests {
	use super::*;

	fn flat(k: GroundKind) -> impl Fn([f32; 3]) -> Option<(GroundKind, f32)> {
		move |_| Some((k, 0.0))
	}

	/// [b105 M] RV2-B2: a counter that goes back (F9, death) does not give a held crater its depth back: ages run on `field + base`.
	#[test]
	fn a_field_counter_that_goes_back_keeps_the_craters_age() {
		let c = Crater::sized([0.0, 0.0, 0.0], 1.6, 0.4).unwrap();
		let settle = 120.0;
		let birth = 1000;
		let was = birth + (HOLD_S * FIELDS_PER_S) as u64 + 600; // settling for 600 fields
		let before = settled_depth(c.d, was - birth, settle);
		assert!(before < c.d && before > 0.0);
		let mut base = 0;
		advance_base(&mut base, was, 50);
		assert_eq!(settled_depth(c.d, (50 + base) - birth, settle), before, "same age after the jump back");
		// a second jump adds to the first
		advance_base(&mut base, 60, 10);
		assert_eq!(base, was - 50 + 50);
	}

	/// [b105 M] RV2-B3: inside `field` the other entry points do not lock `S` again (they would deadlock).
	#[test]
	fn the_entry_points_do_not_relock_while_field_holds_the_state() {
		assert!(lock_s().is_ok());
		let h = Held::new();
		assert!(lock_s().is_err());
		assert_eq!(dent_dz(0.0, 0.0), 0.0, "answers at once instead of waiting for itself");
		drop(h);
		assert!(lock_s().is_ok(), "free again");
	}

	#[test]
	fn settling_holds_then_steps_down_to_nothing() {
		assert_eq!(settled_depth(0.3, 0, 120.0), 0.3);
		assert_eq!(settled_depth(0.3, 3000, 120.0), 0.3);
		let a = settled_depth(0.3, 3000 + 600, 120.0);
		assert!(a < 0.3 && a > 0.0);
		assert_eq!(settled_depth(0.3, 3000 + 6001, 120.0), 0.0);
		assert_eq!(settled_depth(0.3, u64::MAX / 2, 120.0), 0.0);
	}

	#[test]
	fn walkers_print_only_when_moving_on_listed_ground_outside_clear_discs() {
		let w = Walker { at: [1.0, 1.0, 0.0], vel: [0.05, 0.0, 0.0], r: 0.3 };
		assert!(walker_prints(&w, &[], &[], &flat(GroundKind::Snow)));
		assert!(!walker_prints(&Walker { vel: [0.0; 3], ..w }, &[], &[], &flat(GroundKind::Snow)));
		assert!(!walker_prints(&w, &[Clear { at: [1.0, 1.2, 0.0], r: 0.5 }], &[], &flat(GroundKind::Snow)));
		assert!(!walker_prints(&w, &[], &[], &|_| None));
		assert!(!walker_prints(&Walker { at: [1.0, 1.0, 2.0], ..w }, &[], &[], &flat(GroundKind::Sand)));
	}

	/// [b90] K6 (review 89 B-m3): a walker in a dented crater stands below the listed height; it prints against the dented ground.
	#[test]
	fn a_walker_in_a_dented_crater_prints() {
		let c = Crater::sized([1.0, 1.0, 0.0], 1.6, 0.4).unwrap();
		let deep = Walker { at: [1.0, 1.0, crate::ground_crater::dz(&[c], 1.0, 1.0)], vel: [0.05, 0.0, 0.0], r: 0.3 };
		assert!(deep.at[2] < -0.3);
		assert!(!walker_prints(&deep, &[], &[], &flat(GroundKind::Sand)), "collision off: no dent, so it is under the ground");
		assert!(walker_prints(&deep, &[], &[c], &flat(GroundKind::Sand)), "on the dented floor");
		assert!(!walker_prints(&Walker { at: [1.0, 1.0, 0.0], ..deep }, &[], &[c], &flat(GroundKind::Sand)), "0.4 m over the dented floor");
	}

	/// [b90] K6 (review 89 B-m1): a blast hits the ground from 0.5 m above its centre down to `BLAST_REACH` below it.
	#[test]
	fn a_blast_finds_the_ground_down_to_its_reach() {
		// `Surface::under` semantics over flat sand at z 0: ground at most 0.6 m above and 1.5 m below the probe.
		let sand = |p: [f32; 3]| (p[2] + 0.6 >= 0.0 && p[2] - 1.5 <= 0.0).then_some((GroundKind::Sand, 0.0f32));
		for h in [-0.45f32, 0.0, 0.5, 1.4, 1.7, 1.95] {
			assert_eq!(blast_ground([0.0, 0.0, h], &sand), Some((GroundKind::Sand, 0.0)), "{h} m over the sand");
		}
		for h in [-0.6f32, 2.1] {
			assert_eq!(blast_ground([0.0, 0.0, h], &sand), None, "{h} m over the sand");
		}
	}

	/// [b92] K n1: the first `ACCEPT_LINES` refused / shrunk lines always (the last says it is the last), then only with RAC_SNOW_LOG
	/// or a test switch.
	#[test]
	fn the_crater_lines_are_capped_per_session() {
		assert_eq!(accept_line(0, 0, false), Some(false));
		assert_eq!(accept_line(ACCEPT_LINES - 2, 0, false), Some(false));
		assert_eq!(accept_line(ACCEPT_LINES - 1, 0, false), Some(true), "the last one says so");
		assert_eq!(accept_line(ACCEPT_LINES, 0, false), None);
		assert_eq!(accept_line(5000, 0, false), None);
		assert_eq!(accept_line(5000, 1, false), Some(false), "RAC_SNOW_LOG shows them all");
		assert_eq!(accept_line(5000, 0, true), Some(false), "a RAC_GROUND_TEST_* run shows them all");
		assert_eq!(accept_line(ACCEPT_LINES - 1, 2, false), Some(false), "no cap note when nothing is capped");
	}

	/// [b92] K n2: the test crater waits while the listed ground under it is not in, then is decided; at the latest after
	/// `TEST_WAIT` fields (a crater off the listed ground is then refused by `accept`).
	#[test]
	fn the_test_crater_waits_for_its_listed_ground() {
		let c = Crater::sized([1.0, 1.0, 0.0], 1.6, 0.4).unwrap();
		let none = |_: [f32; 3]| -> Option<(GroundKind, f32)> { None };
		assert!(!test_ready(&none, c, 0), "the scene's ground not in yet: wait");
		assert!(!test_ready(&none, c, TEST_WAIT - 1));
		assert!(test_ready(&none, c, TEST_WAIT), "decided at the limit");
		assert!(test_ready(&flat(GroundKind::Sand), c, 0), "the listed ground answers: decided at once");
		assert!(test_ready(&flat(GroundKind::Snow), c, 0), "any listed ground (snow is diggable since R43: accept decides)");
	}

	/// [b89] P3: a walker walks: seen `WALK_AGE` fields, walking speed. A low fast flier (a shot over the snow) never prints.
	#[test]
	fn only_real_walkers_become_walkers() {
		let mut prev = HashMap::new();
		let (mut w, mut c, mut f) = (Vec::new(), Vec::new(), Vec::new());
		// An enemy walking 5 cm a field and a shot flying 45 cm a field, both on the ground.
		for k in 0..20 {
			let movers = [(1u32, [0.05 * k as f32, 0.0, 0.0], 0.5), (2u32, [0.45 * k as f32, 3.0, 0.0], 0.2)];
			w.clear();
			track(&mut prev, &movers, &mut w, &mut c, &mut f);
			if k < WALK_AGE as usize {
				assert!(w.is_empty(), "field {k}: too young to be a walker");
			}
		}
		assert_eq!(w.len(), 1, "the enemy walks");
		assert!(w[0].at[1] == 0.0 && (w[0].vel[0] - 0.05).abs() < 1e-5);
		assert!(f.iter().any(|m| m.0 == 2), "the shot is a fast mover");
		// A record handed to another moby far away starts over.
		w.clear();
		track(&mut prev, &[(1u32, [40.0, 0.0, 0.0], 0.5)], &mut w, &mut c, &mut f);
		track(&mut prev, &[(1u32, [40.05, 0.0, 0.0], 0.5)], &mut w, &mut c, &mut f);
		assert!(w.is_empty(), "a new mover: young again");
		// A low flier: base 30 cm over the snow (build 88 printed it).
		let fl = Walker { at: [1.0, 1.0, 0.3], vel: [0.1, 0.0, 0.0], r: 0.2 };
		assert!(!walker_prints(&fl, &[], &[], &flat(GroundKind::Snow)));
	}

	/// `dig` over a list as `dig_at` keeps it (every crater fits the sand: `accept` keeps it as it is).
	fn run(have: &mut Vec<(Crater, u64)>, c: Crater, field: u64) {
		match dig(have, &c, field) {
			Dig::Keep => {}
			Dig::New(c) => have.push((c, field)),
			Dig::Grow(i, g) => {
				assert_eq!(g.at, have[i].0.at, "a grown crater keeps its centre (the collision entry is replaced)");
				have.remove(i);
				have.push((g, field));
			}
		}
	}

	/// [b103] R43: a blast in snow digs a crater like sand (deeper than the layer, through `accept`, one per explosion, deepened by a
	/// later blast at the same centre), marked snow; the layer is cleared over the snow craters only; a refused one digs nothing.
	#[test]
	fn a_snow_blast_digs_a_crater_like_sand_and_the_layer_is_cleared_over_it() {
		let t = crate::ground_tune::GroundTune::default();
		let mut s = State::default();
		let snow = flat(GroundKind::Snow);
		snow_blast(&mut s, &snow, CraterKind::Big, [0.0, 0.0, 0.0], 100, &t);
		assert_eq!(s.own.len(), 1);
		let c = s.own[0].c;
		assert!(s.own[0].snow && s.fresh == vec![c], "a snow crater, handed to the collision like sand's");
		assert!(c.d > 0.3 + 0.2 && c.d <= crate::ground_crater::BLAST_DEPTH, "through the 30 cm layer into the ground: {c:?}");
		// The same explosion's other sprite: nothing new.
		snow_blast(&mut s, &snow, CraterKind::Medium, [0.6, 0.3, 0.0], 104, &t);
		assert_eq!((s.own.len(), s.fresh.len()), (1, 1));
		// A later blast in it: deeper, same centre, still snow.
		snow_blast(&mut s, &snow, CraterKind::Big, [0.2, -0.1, 0.0], 100 + 10 * MERGE_FIELDS, &t);
		assert_eq!(s.own.len(), 1);
		let g = s.own[0].c;
		assert!(s.own[0].snow && g.at == c.at && g.d > c.d + 0.1, "{c:?} -> {g:?}");
		// A sand crater beside it: no clear disc for it.
		let sand = Crater::sized([10.0, 0.0, 0.0], 1.2, 0.5).unwrap();
		let snows: Vec<[f32; 3]> = s.own.iter().filter(|o| o.snow).map(|o| o.c.at).collect();
		assert_eq!(snow_clears(&[sand, g], &snows), vec![Clear { at: g.at, r: g.r }]);
		// Snow only under the centre (a snow patch too small for the bowl): `accept` refuses, nothing is dug (the pit stands in).
		let mut s = State::default();
		let patch = |p: [f32; 3]| -> Option<(GroundKind, f32)> { (p[0].hypot(p[1]) < 0.2).then_some((GroundKind::Snow, 0.0)) };
		snow_blast(&mut s, &patch, CraterKind::Big, [0.0, 0.0, 0.0], 100, &t);
		assert!(s.own.is_empty() && s.fresh.is_empty());
	}

	/// [b103] R52: one explosion's twenty sprites (spread ~1.5 m, 12 fields) make one crater; craters at separate spots are kept.
	#[test]
	fn blasts_at_one_spot_make_one_crater_and_separate_spots_keep_theirs() {
		let mut have = Vec::new();
		for k in 0..20u64 {
			let c = Crater::new(CraterKind::Small, [500.0 + 0.03 * k as f32, 290.0 + 0.05 * k as f32, 10.0], 100.0).unwrap();
			run(&mut have, c, 1000 + k * 12 / 20);
		}
		assert_eq!(have.len(), 1, "one explosion's sprites: one crater");
		assert_eq!(have[0].0, Crater::new(CraterKind::Small, [500.0, 290.0, 10.0], 100.0).unwrap(), "its sprites do not deepen it");
		for i in 0..6 {
			let c = Crater::new(CraterKind::Medium, [510.0 + 3.0 * i as f32, 290.0, 10.0], 100.0).unwrap();
			assert_eq!(dig(&have, &c, 2000 + i as u64), Dig::New(c), "spot {i} is free");
			run(&mut have, c, 2000 + i as u64);
		}
		assert_eq!(have.len(), 7, "separate spots keep their craters");
		// A bigger sprite of the same explosion widens its crater to the biggest sprite's size (still one entry).
		let mut one = vec![(Crater::new(CraterKind::Small, [0.0, 0.0, 10.0], 100.0).unwrap(), 5)];
		run(&mut one, Crater::new(CraterKind::Big, [0.3, 0.0, 10.0], 100.0).unwrap(), 9);
		assert_eq!(one.len(), 1);
		let big = Crater::new(CraterKind::Big, [0.0, 0.0, 10.0], 100.0).unwrap();
		assert!(one[0].0.at == [0.0, 0.0, 10.0] && (one[0].0.r - big.r).abs() < 1e-5 && (one[0].0.d - big.d).abs() < 1e-5, "{:?}", one[0]);
	}

	/// [b103] R55: later blasts in one crater dig it deeper step by step (from its current floor), never past `deep_cap`, the walls
	/// walkable (D <= SLOPE_K R), always one crater at the same centre.
	#[test]
	fn later_blasts_in_a_crater_deepen_it_monotonic_capped_and_walkable() {
		use crate::ground_crater::{BLAST_DEPTH, MAX_DEPTH, SLOPE_K};
		for n in [1usize, 3, 10] {
			let at = [100.0, 200.0, 30.0];
			let mut have = vec![(Crater::new(CraterKind::Medium, at, 100.0).unwrap(), 0)];
			let mut last = have[0].0.d;
			for k in 1..=n {
				let jit = [at[0] + 0.2 * (k % 3) as f32, at[1] - 0.15 * (k % 2) as f32, at[2]];
				run(&mut have, Crater::new(CraterKind::Medium, jit, 100.0).unwrap(), 100 * k as u64);
				assert_eq!(have.len(), 1, "{n} blasts: one crater");
				let c = have[0].0;
				assert_eq!(c.at, at, "same centre");
				assert!(c.d >= last, "monotonic: {} after {last}", c.d);
				assert!(c.d > last + 1e-3 || c.d >= deep_cap(at) - 1e-5, "deeper each time until the cap");
				assert!(c.d <= deep_cap(at) + 1e-6 && c.d <= MAX_DEPTH, "capped");
				assert!(c.d <= SLOPE_K * c.r + 1e-5, "walkable walls: D {} R {}", c.d, c.r);
				last = c.d;
			}
			if n == 1 {
				assert!((last - (0.624 + 0.312)).abs() < 1e-4, "one later bomb: + half its own depth ({last})");
			}
			if n == 10 {
				assert!((last - MAX_DEPTH).abs() < 1e-5, "ten bombs reach the cap");
			}
		}
		// Low ground: never dug past one blast's depth where the collision's z row 0 is near.
		assert_eq!(deep_cap([0.0, 0.0, 1.2]), BLAST_DEPTH);
		assert!((deep_cap([0.0, 0.0, 1.8]) - 1.3).abs() < 1e-6);
		// A settled crater is dug again from its current floor.
		let mut s = vec![(Crater { d: 0.1, ..Crater::new(CraterKind::Small, [0.0, 0.0, 20.0], 100.0).unwrap() }, 0)];
		run(&mut s, Crater::new(CraterKind::Small, [0.0, 0.0, 20.0], 100.0).unwrap(), 5000);
		assert!((s[0].0.d - 0.416).abs() < 1e-5, "at least the new blast's own depth");
	}

	/// [b103] R50: every field's fires reach the next melt stamp (build 102 dropped 2 of 3 fields' fires); one per 25 cm cell, capped.
	#[test]
	fn no_fire_is_lost_between_melt_stamps() {
		let (mut acc, mut last) = (Vec::new(), 0u64);
		let mut stamped = Vec::new();
		for field in 1..=9u64 {
			gather(&mut acc, &[Fire { at: [field as f32, 0.0, 0.0], r: 0.5 }], NOTE_FIRE_R);
			stamped.extend(melt_due(&mut acc, field, &mut last));
		}
		assert_eq!(stamped.len(), 9, "every field's fire stamped once: {stamped:?}");
		assert!(acc.is_empty() && last == 9);
		gather(&mut acc, &[Fire { at: [0.1, 0.1, 0.0], r: 9.0 }, Fire { at: [0.12, 0.05, 0.0], r: 0.5 }, Fire { at: [f32::NAN, 0.0, 0.0], r: 1.0 }], NOTE_FIRE_R);
		assert_eq!(acc, vec![Fire { at: [0.1, 0.1, 0.0], r: 1.5 }], "one per cell, clamped, no NaN");
		// [b103 K] A-m1: a pack fire keeps its reach up to 3 m (build 102), an engine flame stops at 1.5 m.
		let mut pack = Vec::new();
		gather(&mut pack, &[Fire { at: [0.1, 0.1, 0.0], r: 2.6 }, Fire { at: [3.0, 0.0, 0.0], r: 9.0 }], PACK_FIRE_R);
		assert_eq!(pack.iter().map(|f| f.r).collect::<Vec<_>>(), vec![2.6, 3.0]);
		for k in 0..100 {
			gather(&mut acc, &[Fire { at: [k as f32, 5.0, 0.0], r: 0.5 }], NOTE_FIRE_R);
		}
		assert_eq!(acc.len(), MAX_FIRES);
		assert!(melt_due(&mut acc, 10, &mut last).is_empty(), "not due one field after a stamp");
		assert_eq!(acc.len(), MAX_FIRES, "kept for the next stamp");
	}

	/// [b103] R56: a blast on dirt takes `field`'s sand arm (`sandlike`, never the snow arm) and digs the same crater as on sand
	/// (`accept` takes dirt: `diggable`), not marked snow; a walker on dirt prints nothing.
	#[test]
	fn a_dirt_blast_digs_the_sand_crater_and_dirt_takes_no_prints() {
		let k = GroundKind::Dirt;
		assert!(k.sandlike() && k != GroundKind::Snow && k.diggable());
		let dug = |g: GroundKind| {
			let mut s = State::default();
			let c = Crater::new(CraterKind::Big, [0.0; 3], 100.0).unwrap();
			let d = dig_at(&mut s, &flat(g), c, 100, 120.0, false);
			(matches!(d, Dug::Made(_)), s.own.iter().map(|o| (o.c.at, o.c.r, o.c.d, o.snow)).collect::<Vec<_>>(), s.fresh.len())
		};
		let (dirt, sand) = (dug(GroundKind::Dirt), dug(GroundKind::Sand));
		assert!(dirt.0 && dirt.2 == 1 && !dirt.1[0].3, "made, handed to the collision, not snow: {dirt:?}");
		assert_eq!(dirt, sand, "the very crater sand gets");
		let w = Walker { at: [1.0, 1.0, 0.0], vel: [0.05, 0.0, 0.0], r: 0.3 };
		assert!(walker_prints(&w, &[], &[], &flat(GroundKind::Sand)) && !walker_prints(&w, &[], &[], &flat(GroundKind::Dirt)));
	}

	#[test]
	fn the_pit_radius_follows_the_kind_and_cratersize() {
		assert!((pit_r(CraterKind::Big, 100.0) - 1.6).abs() < 1e-6 && (pit_r(CraterKind::Small, 300.0) - 1.6).abs() < 1e-6);
	}

	#[test]
	fn blast_sizes_pick_the_kind() {
		assert_eq!(kind_for_size(1.0), CraterKind::Small);
		assert_eq!(kind_for_size(3.0), CraterKind::Medium);
		assert_eq!(kind_for_size(9.0), CraterKind::Big);
	}

	#[test]
	fn the_crater_sizes_map_to_the_design() {
		// 2026-12-04: each kind as deep as the walkable walls let it (rac-formats crater_shape.rs SLOPE_K); was 0.22 / 0.40.
		assert_eq!(CraterKind::Small.base(), (0.8, 0.416));
		assert_eq!(CraterKind::Big.base(), (1.6, 0.832));
		assert!(Crater::new(CraterKind::Medium, [0.0; 3], 100.0).is_some());
	}
}
