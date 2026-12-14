//! [PC] FRAME SMOOTHING (port extra, user request 2026-10-17: "unlocked frame rate like the Sly Cooper port"; Pause -> Options ->
//! Graphics -> Frame smoothing, pc_options `smoothing=on|off`). The retail game makes one new state per field (50 Hz PAL, 59.94 Hz
//! USA) and keeps doing exactly that: nothing here is read by the game, the sound or the RNG, only what a display frame draws.
//!
//! Each display frame draws the state between the field before the shown one and the shown one, at `alpha` = time since that
//! field / field time (the fixed-step scheme smooth.rs already runs for the camera, the props, the hero and their skinned poses:
//! `Smooth::frame` takes this module's verdict). This module adds the rest of what retail RAM gives per field and decides when
//! not to blend at all:
//! - The field's draw lists (`RetailFx`: effect pool sprites / lines / ribbons by pool slot, glows, landing markers, blob shadows,
//!   dynamic lights, glints, vendor glows, ship shadows, queue-A / queue-B quads; the shadow-volume records by caster moby; the
//!   nanotech orbs) are blended item by item into a copy that `Retail::fx` / `shadows` / `orb_draws` hand out until the next field
//!   (retail.rs `SmoothDraw`). Items pair by their own key (pool slot, light slot, glint slot, caster moby) or, in keyless lists,
//!   by order among the items of the same kind; an item without a partner, of another kind or `SNAP_DIST` away is drawn as the
//!   field has it.
//! - Cuts (one field drawn unblended): the camera jumped or turned far beyond its motion of the field before, or zoomed abruptly
//!   (`cam_cut`; in game view, where the camera follows the hero, only a hero teleport, a boom snap or a boom swung more than 160 degrees
//!   round the hero at once with the Modern camera: a player turn of up to 160 degrees blends); the level, game mode or scene view changed; a frozen or held field (menus, pause, the front end); the first field
//!   after a load.
//! - Effect meshes stay watertight (`weld`: one move per shared vertex) and a standing mesh missing for one field is carried
//!   over from the field before (`still::hold`).
//! Not blended: the HUD and every 2D overlay (retail's GS picture), lightning arc strands (new random strands each field), water
//! and ocean surfaces from RAM, sky sprites, the swing rope (built from the blended hero).
//! Off: `frame` answers false and clears the copy, so every frame draws the newest field exactly as without this module.
//! Latency: the newest field starts to show at once and is fully shown one field later (+10 ms on average at 50 Hz).
use crate::viewer::smooth::{lerp3, lerp_angle, near};
use crate::dynlight::PointLight;
use crate::prims::{OrbDraw, WorldQuad};
use crate::retail::{boom_turn, orbits, Cam, Retail, RetailFx, RetailShadows, SmoothDraw, ARC_MAX_TURN};
use crate::shadowgeom::RecPrim;
use std::cell::RefCell;
use std::collections::HashMap;

mod index;
mod late;
#[cfg(test)]
mod oracle;
mod still;
mod weld;

pub(super) use late::{fx_late, wait_in_tick};

type V3 = [f32; 3];

/// One field's draw lists and view, as the field left them.
#[derive(Default)]
struct Field {
	fx: Option<RetailFx>,
	shadows: Option<RetailShadows>,
	orbs: Option<Vec<OrbDraw>>,
	cam: Option<Cam>,
	/// (level, game mode, scene view, frozen / held / front end).
	key: (u32, u32, bool, bool),
	/// The retail snapshot's serial (`Retail::shown_field`): a tick that brought no new field keeps it.
	shown: u32,
	/// The number of this field among the ones kept (`State::fields` when it was made): the lookup tables made for it carry it.
	serial: u64,
}

#[derive(Default)]
struct State {
	prev: Option<Field>,
	cur: Option<Field>,
	/// The camera's move of the field before the newest: (eye distance, view turn in radians, |log| zoom change).
	last_move: (f32, f32, f32),
	/// The newest field is a cut: drawn as it is until the next field.
	cut: bool,
	/// ScrollLock (test launchers with RAC_SMOOTH_KEY=1): this session's override of the menu row.
	over: Option<bool>,
	/// Fields seen, cuts (RAC_SMOOTH_LOG).
	fields: u64,
	cuts: u64,
	/// Blended display frames since the last log line (RAC_SMOOTH_LOG): count, summed and largest picture delay over the
	/// newest field in seconds ((1 - alpha) * field time), summed blend time in seconds.
	stat: (u64, f64, f64, f64),
	/// The queue-A and queue-B quads that blend between `prev` and `cur` (`quad_pairs`), once per field.
	quads: [Vec<(u32, u32)>; 2],
	/// The standing quads of queue A and queue B with their partners of the field before (`still::still_pairs`), once per field.
	still: [Vec<still::StillPair>; 2],
	/// The queue-A / queue-B corners' welded moves towards the field before (`weld::weld`), once per field.
	weld: weld::Weld,
	/// The standing kinds of queue A and queue B at the newest field (`still_kinds`), and the kinds `still::hold` carried into it.
	standing: [std::collections::HashSet<(usize, bool)>; 2],
	held: [Vec<(usize, bool)>; 2],
	/// The lookup tables of `cur`'s queue A / queue B quads (`index::QIndex`), and of `prev`'s: made once per field, the ones
	/// made for a field serve as the next field's `pidx` (swapped in `pair_field`).
	idx: [index::QIndex; 2],
	pidx: [index::QIndex; 2],
	/// The welded vertices of `cur`'s corners (`weld::Verts`), buffers reused from field to field.
	wv: weld::Verts,
	/// [PC] The newest field's effects layer is still on the VU1 thread: its quad work and the queue-A / queue-B blend wait for
	/// `late::fx_late` (late.rs).
	late: Option<late::Late>,
}

pub(crate) use rac_engine::fxhash::{FxHasher, FxMap};

thread_local! {
	static ST: RefCell<State> = RefCell::new(State::default());
}

/// The ScrollLock test key (build 157: F9 = quick load, so the key moved; only with RAC_SMOOTH_KEY=1, set by the test launcher): flips smoothing for this session.
pub(crate) fn key(k: winit::keyboard::KeyCode, menu: bool) {
	static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
	if k != winit::keyboard::KeyCode::ScrollLock || !*ON.get_or_init(|| std::env::var("RAC_SMOOTH_KEY").is_ok_and(|v| v == "1")) {
		return;
	}
	ST.with(|s| {
		let mut s = s.borrow_mut();
		let now = !s.over.unwrap_or(menu);
		s.over = Some(now);
		eprintln!("smooth: ScrollLock: frame smoothing {}", if now { "On" } else { "Off" });
	});
}

/// The player's choice: the menu row (`menu`) unless ScrollLock flipped it this session.
pub(crate) fn wanted(menu: bool) -> bool {
	ST.with(|s| s.borrow().over.unwrap_or(menu))
}

/// Unit view direction of a retail camera (yaw about z, pitch up).
fn fwd(c: &Cam) -> V3 {
	let (sy, cy) = c.1.sin_cos();
	let (sp, cp) = c.2.sin_cos();
	[cy * cp, sy * cp, sp]
}

fn dist(a: V3, b: V3) -> f32 {
	(0..3).map(|i| (b[i] - a[i]) * (b[i] - a[i])).sum::<f32>().sqrt()
}

/// A camera cut between two fields: a move or turn far beyond the one of the field before (`last` = its move, turn, zoom
/// change), or an abrupt zoom. Gameplay cameras (running, the hoverboard, the ship) move steadily and stay well inside; a scene
/// cut or a respawn jumps.
/// [PC] `hero` (the hero's position at both fields, game view only): the camera follows the hero there (retail's camera and the
/// Modern camera), so the move is the hero's own jump (a teleport or respawn) or the boom's length change beyond `BOOM_SNAP`
/// (the boom also pulls in and out by 1.5-3 m around walls and with the pitch of a flick), and a turn of any speed is not a
/// cut: a fast mouse flick turns the boom by 0.4-1.2 rad in one field and swings the eye 2-5 m around the hero; taking that for
/// a cut drew the newest field unblended for a whole field at every flick start (lane yflk, Kalebo III real-clock flick run: 30
/// cuts in 640 fields, all flick starts; the picture stopped and jumped, the user's "camera off" frames). The exception is a boom
/// that jumps to the far side of the hero (a scripted or region camera swap). `Retail::camera` moves the eye on the arc round
/// the hero (`retail::camera_arc`: the boom turns about the vertical axis, so the eye stays at the boom's distance, the way the
/// yaw is blended), which is well defined up to the turn where the way round gets ambiguous. That is `swung`: the boom's
/// horizontal direction (eye minus hero, both longer than `MIN_BOOM`) turned by more than `ARC_MAX_TURN` (2.8 rad, about 160
/// degrees) in one field, with the Modern camera only (the Classic camera blends such a swap as before); a mouse turn-around at Mouse speed 200 % (lane fx10: it was a cut at 3-D 120 degrees, 134-158 degrees of
/// yaw at gameplay pitches, with the straight chord) blends.
fn cam_cut(a: &Cam, b: &Cam, hero: Option<(V3, V3)>, last: (f32, f32, f32), modern: bool) -> ((f32, f32, f32), bool) {
	const BOOM_SNAP: f32 = 4.0;
	let (d, follow, jump) = match hero {
		Some((ha, hb)) => {
			let (h, boom) = (dist(ha, hb), (dist(a.0, ha) - dist(b.0, hb)).abs());
			let swung = modern && boom_turn(a.0, ha, b.0, hb).is_some_and(|t| t.abs() > ARC_MAX_TURN) && orbits(a.0, ha, b.0, hb);
			(h.max(boom), true, swung || ((h > 1.5 || boom > BOOM_SNAP) && h.max(boom) > 3.0 * last.0 + 0.75))
		}
		None => {
			let d = dist(a.0, b.0);
			(d, false, d > 1.5 && d > 3.0 * last.0 + 0.75)
		}
	};
	let (fa, fb) = (fwd(a), fwd(b));
	let turn = (fa[0] * fb[0] + fa[1] * fb[1] + fa[2] * fb[2]).clamp(-1.0, 1.0).acos();
	let zoom = if a.3 > 1e-6 && b.3 > 1e-6 { (b.3 / a.3).ln().abs() } else { 0.0 };
	let swing = !follow && turn > 0.6 && turn > 3.0 * last.1 + 0.2;
	let zoomed = zoom > 0.22 && zoom > 3.0 * last.2 + 0.05;
	((d, turn, zoom), jump || swing || zoomed)
}

/// Retail branch of each tick, after `Retail::sync`: keeps the field's lists and decides whether it is a cut. `on` = the player's
/// choice (`wanted`): while it is Off nothing is kept (a copy of the lists and the quad pairing cost ~2.3 ms a field on Pokitaru,
/// for nothing), and the first field after it is switched On is a cut.
pub(crate) fn field(r: &Retail, on: bool) {
	if !on {
		ST.with(|s| reset_off(&mut s.borrow_mut()));
		return;
	}
	let (fx, sh, orbs, key) = r.smooth_src();
	// [PC] A tick that brought no new field (the game thread held: a shot's field hold, the movie hook) changes nothing: taking
	// it as a field made prev == cur (no blend for a whole field) and its zero camera move turned the next field of a steady fast
	// mouse turn into a cut (lane yflk, Kalebo III flick runs: every turning field was a cut, drawn with the newest camera).
	if ST.with(|s| s.borrow().cur.as_ref().is_some_and(|c| c.shown == r.shown_field() && c.key == key)) {
		return;
	}
	let sp_clone = crate::viewer::profile::span("i_clone");
	let mut f = Field { fx: fx.cloned(), shadows: sh.cloned(), orbs: orbs.map(<[OrbDraw]>::to_vec), cam: Some(r.camera(1.0)), key, shown: r.shown_field(), serial: 0 };
	drop(sp_clone);
	ST.with(|s| {
		let mut s = s.borrow_mut();
		if r.fx_pending() {
			// The effects layer is still out: the cut now, the quad work once it is in (late.rs).
			let prev = cut_of(&mut s, &mut f, r.field_count());
			(s.prev, s.cur, s.late) = (prev, Some(f), Some(late::Late { field_no: r.field_count(), alpha: None }));
		} else {
			advance(&mut s, f, r.field_count());
		}
	});
}

/// Smoothing is Off: nothing is kept and the first field after it is switched On is a cut.
fn reset_off(s: &mut State) {
	s.fields += 1;
	s.prev = None;
	s.cur = None;
	s.cut = true;
	s.quads = Default::default();
	s.still = Default::default();
	s.weld = Default::default();
	s.standing = Default::default();
	s.held = Default::default();
	s.late = None;
}

/// A new field `f` (number `field_no` of the game) arrives: the cut decision against the field before, `still::hold`, the pairing.
fn advance(s: &mut State, mut f: Field, field_no: u32) {
	let prev = cut_of(s, &mut f, field_no);
	pair_new(s, prev, f, field_no);
}

/// `advance`, first half: numbers the new field `f` and decides whether it is a cut against the field before, which it returns
/// (taken out of `cur`).
fn cut_of(s: &mut State, f: &mut Field, field_no: u32) -> Option<Field> {
	s.fields += 1;
	f.serial = s.fields;
	let prev = s.cur.take();
	let (mv, cut) = match prev.as_ref() {
		Some(p) if p.key == f.key && !f.key.3 => match (&p.cam, &f.cam) {
			(Some(a), Some(b)) => {
				let hero = match (p.fx.as_ref().and_then(|x| x.hero), f.fx.as_ref().and_then(|x| x.hero)) {
					(Some(ha), Some(hb)) if !f.key.2 => Some((ha, hb)),
					_ => None,
				};
				cam_cut(a, b, hero, s.last_move, crate::retail::modcam::on())
			}
			_ => ((0.0, 0.0, 0.0), true),
		},
		_ => ((0.0, 0.0, 0.0), true),
	};
	s.last_move = mv;
	s.cut = cut;
	if cut {
		s.cuts += 1;
		if std::env::var_os("RAC_SMOOTH_LOG").is_some() {
			eprintln!("smooth: cut {} of {} fields at field {} (move {:.2} m, turn {:.2} rad, zoom {:.2}, key {:?})", s.cuts, s.fields, field_no, mv.0, mv.1, mv.2, f.key);
		}
	}
	if s.fields % 500 == 0 && s.stat.0 > 0 && std::env::var_os("RAC_SMOOTH_LOG").is_some() {
		let (n, sum, max, cost) = s.stat;
		eprintln!(
			"smooth: {n} blended frames in 500 fields: picture delay mean {:.1} ms, max {:.1} ms; blend {:.3} ms/frame",
			sum / n as f64 * 1e3,
			max * 1e3,
			cost / n as f64 * 1e3
		);
		s.stat = (0, 0.0, 0.0, 0.0);
	}
	prev
}

/// `advance`, second half (the whole lists of `f` are in): `still::hold`, the pairing with the field before (`prev`); `f` becomes
/// `cur`.
fn pair_new(s: &mut State, prev: Option<Field>, mut f: Field, field_no: u32) {
	let cut = s.cut;
	// A standing mesh missing for one field is carried over from the field before (`still::hold`).
	let sp_hold = crate::viewer::profile::span("i_hold");
	let held = match (prev.as_ref().and_then(|p| p.fx.as_ref()), f.fx.as_mut()) {
		(Some(a), Some(b)) if !cut => [still::hold(&a.qa, &mut b.qa, &s.standing[0], &s.held[0]), still::hold(&a.qb, &mut b.qb, &s.standing[1], &s.held[1])],
		_ => Default::default(),
	};
	if held.iter().any(|h| !h.is_empty()) && std::env::var_os("RAC_SMOOTH_LOG").is_some() {
		eprintln!("smooth: hold field {field_no}: kinds {held:?}");
	}
	drop(sp_hold);
	s.held = held;
	pair_field(s, prev.as_ref(), &f, cut, field_no, PAR_MIN);
	s.prev = prev;
	s.cur = Some(f);
}

/// Fewer quads than this (queue A + B) are paired on the render thread alone: a rayon hand-over costs more than the work.
const PAR_MIN: usize = 1024;

/// `rayon::join` when `on`, else one after the other.
fn par<A: Send, B: Send>(on: bool, fa: impl FnOnce() -> A + Send, fb: impl FnOnce() -> B + Send) -> (A, B) {
	if on { rayon::join(fa, fb) } else { (fa(), fb()) }
}

/// The newest field's lookup tables, and (unless it is a `cut`, or a list is missing) its pairing with the field before: the moving
/// pairs, the standing pairs and kinds, the welded corners. The queue-A and queue-B pairings and the weld's vertex table are
/// independent of each other and run in parallel when the lists are long (`par_min` quads). `f` = the newest field (hold already applied), `prev` the one before.
fn pair_field(s: &mut State, prev: Option<&Field>, f: &Field, cut: bool, field_no: u32, par_min: usize) {
	let State { idx, pidx, wv, quads, still, weld: wl, standing, .. } = s;
	// The tables made for the field before (for its lists as they are now) are this field's `prev` tables.
	std::mem::swap(idx, pidx);
	let Some(b) = f.fx.as_ref() else {
		idx[0].build_for(&[], f.serial);
		idx[1].build_for(&[], f.serial);
		(*quads, *still, *wl, *standing) = Default::default();
		return;
	};
	let big = b.qa.len() + b.qb.len() >= par_min;
	let [ia, ib] = idx;
	let Some((p, a)) = prev.filter(|_| !cut).and_then(|p| Some((p, p.fx.as_ref()?))) else {
		par(big, || ia.build_for(&b.qa, f.serial), || ib.build_for(&b.qb, f.serial));
		(*quads, *still, *wl, *standing) = Default::default();
		return;
	};
	let [pa, pb] = pidx;
	// The tables are the ones made for `prev`'s lists (same field serial); a table of another field, or of another length, is rebuilt.
	if pa.serial != p.serial || pa.len() != a.qa.len() {
		pa.build_for(&a.qa, p.serial);
	}
	if pb.serial != p.serial || pb.len() != a.qb.len() {
		pb.build_for(&a.qb, p.serial);
	}
	let (pa, pb) = (&*pa, &*pb);
	let task = |p: &index::QIndex, c: &mut index::QIndex, pq: &[WorldQuad], cq: &[WorldQuad]| {
		c.build_for(cq, f.serial);
		index::pairs(pq, cq, p, c)
	};
	let sp_pairs = crate::viewer::profile::span("i_pairs");
	let ((ra, rb), ()) = par(big, || par(big, || task(pa, ia, &a.qa, &b.qa), || task(pb, ib, &a.qb, &b.qb)), || wv.index([&b.qa, &b.qb]));
	drop(sp_pairs);
	*standing = [ra.standing, rb.standing];
	*quads = [ra.moving, rb.moving];
	*still = [ra.still, rb.still];
	let sp_weld = crate::viewer::profile::span("i_weld");
	let (w, st) = weld::weld_with(wv, [&a.qa, &a.qb], [&b.qa, &b.qb], quads, still);
	if (st.split > 0 || st.carried > 0) && std::env::var_os("RAC_SMOOTH_LOG").is_some() {
		eprintln!("smooth: weld field {field_no}: {st:?}");
	}
	*wl = w;
	drop(sp_weld);
}

/// After the ticks of a display frame: whether this frame draws between fields (`want` = the player's choice, already false
/// while paused or capturing), and if so the blended lists go into `r`. Outside retail mode `want` stands as it is.
pub(crate) fn frame(r: Option<&mut Retail>, want: bool, alpha: f32) -> bool {
	let Some(r) = r else { return want };
	let t0 = std::time::Instant::now();
	let blend = ST.with(|s| {
		let mut s = s.borrow_mut();
		let late = s.late.is_some();
		let d = match (want && !s.cut && !r.paused(), &s.prev, &s.cur) {
			(true, Some(p), Some(c)) => Some(SmoothDraw {
				fx: match (&p.fx, &c.fx) {
					// The effects layer is still out: queue A / queue B wait for `late::fx_late`.
					(Some(a), Some(b)) if late => Some(blend_fx(a, b, alpha, &Default::default())),
					(Some(a), Some(b)) => {
						let mut o = blend_fx(a, b, alpha, &Default::default());
						late::blend_quads(&mut o, a, alpha, &s);
						Some(o)
					}
					_ => None,
				},
				shadows: match (&p.shadows, &c.shadows) {
					(Some(a), Some(b)) => Some(blend_shadows(a, b, alpha)),
					_ => None,
				},
				orbs: match (&p.orbs, &c.orbs) {
					(Some(a), Some(b)) => Some(blend_orbs(a, b, alpha)),
					_ => None,
				},
				// Game view: the camera's eye follows the arc round the hero (`Retail::camera`, `retail::camera_arc`).
				cam_hero: match (p.fx.as_ref().and_then(|x| x.hero), c.fx.as_ref().and_then(|x| x.hero)) {
					(Some(ha), Some(hb)) if !c.key.2 => Some((ha, hb)),
					_ => None,
				},
			}),
			_ => None,
		};
		if let Some(l) = s.late.as_mut() {
			l.alpha = d.as_ref().and_then(|d| d.fx.as_ref()).map(|_| alpha);
		}
		d
	});
	let on = blend.is_some();
	r.set_smooth(blend);
	let cost = t0.elapsed().as_secs_f64();
	if on {
		let late = (1.0 - alpha as f64) * crate::field::field_dt() as f64;
		ST.with(|s| {
			let st = &mut s.borrow_mut().stat;
			*st = (st.0 + 1, st.1 + late, st.2.max(late), st.3 + cost);
		});
	}
	on
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
	a + (b - a) * t
}

fn lerp4(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
	std::array::from_fn(|i| lerp(a[i], b[i], t))
}

/// Unit-length blend of two directions (normals, light directions); the newer one when they cancel out.
fn lerp_dir(a: V3, b: V3, t: f32) -> V3 {
	let v = lerp3(a, b, t);
	let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
	let lb = (b[0] * b[0] + b[1] * b[1] + b[2] * b[2]).sqrt();
	if l > 1e-6 { v.map(|c| c / l * lb) } else { b }
}

/// Partners in a keyless list: item `i` of `cur` pairs with the k-th item of `prev` of the same kind when it is the k-th of its
/// kind in `cur` and lies within `SNAP_DIST`. Retail fills these lists in a fixed order (moby update order, queue order), so the
/// k-th of a kind is the same object unless one of its kind spawned or died before it this field (then `near` mostly refuses).
fn pair_ordered<K: std::hash::Hash + Eq + Copy>(prev: &[(K, V3)], cur: &[(K, V3)]) -> Vec<Option<usize>> {
	let mut by_kind: FxMap<K, Vec<usize>> = FxMap::default();
	for (j, (k, _)) in prev.iter().enumerate() {
		by_kind.entry(*k).or_default().push(j);
	}
	let mut seen: FxMap<K, usize> = FxMap::default();
	cur.iter()
		.map(|(k, p)| {
			let n = seen.entry(*k).or_insert(0);
			let j = by_kind.get(k).and_then(|v| v.get(*n)).copied();
			*n += 1;
			j.filter(|&j| near(prev[j].1, *p))
		})
		.collect()
}

/// [PC] How far (world units) a quad's corners may lie from last field's to count as the same standing quad (`still_kinds`): the
/// effects layer rebuilds positions from GS depth, which wobble by up to about 0.1 a field.
const STILL_EPS: f32 = 0.2;

/// [PC] A quad's kind for pairing (texture, blend): the effects layer packs each corner's fog F and the fog colour into the high
/// bits of `tex` (retail/efx_draw.rs `FOG_BITS`), which change as the camera moves, so they are left out. With them in, the same
/// waterfall sheet was hundreds of kinds that changed from field to field and its triangles paired with others of the same fog:
/// torn sheets on smoothed frames while the camera turned (user clip 2026-10-19).
fn kind_of(q: &WorldQuad) -> (usize, bool) {
	(crate::prims::plain_tex(q.tex), q.additive)
}

/// `pairs`: `quad_pairs(prev, cur, ..)`. Colours only: the corners move by their welded vertex (`weld::apply`).
fn lerp_quads(prev: &[WorldQuad], cur: &mut [WorldQuad], t: f32, pairs: &[(u32, u32)]) {
	for &(i, j) in pairs {
		let (a, q) = (&prev[j as usize], &mut cur[i as usize]);
		for k in 0..4 {
			q.colour[k] = lerp4(a.colour[k], q.colour[k], t);
		}
	}
}

/// The field's effect lists between field `a` (t = 0) and field `b` (t = 1); `quads`: `quad_pairs` of queue A and queue B.
fn blend_fx(a: &RetailFx, b: &RetailFx, t: f32, quads: &[Vec<(u32, u32)>; 2]) -> RetailFx {
	let mut o = b.clone();
	// Effect pool sprites and lines: the same pool slot with the same texture / look.
	if a.sprite_slots.len() == a.sprites.len() && o.sprite_slots.len() == o.sprites.len() {
		let at: HashMap<u16, usize> = a.sprite_slots.iter().enumerate().map(|(i, &s)| (s, i)).collect();
		for (s, slot) in o.sprites.iter_mut().zip(&o.sprite_slots) {
			let Some(p) = at.get(slot).map(|&j| &a.sprites[j]) else { continue };
			if p.tex == s.tex && p.additive == s.additive && p.flat == s.flat && p.pool == s.pool && near(p.pos, s.pos) {
				s.pos = lerp3(p.pos, s.pos, t);
				s.size = lerp(p.size, s.size, t);
				s.rot = lerp_angle(p.rot, s.rot, t);
				s.colour = lerp4(p.colour, s.colour, t);
			}
		}
	}
	if a.line_slots.len() == a.lines.len() && o.line_slots.len() == o.lines.len() {
		let at: HashMap<u16, usize> = a.line_slots.iter().enumerate().map(|(i, &s)| (s, i)).collect();
		for (l, slot) in o.lines.iter_mut().zip(&o.line_slots) {
			let Some(p) = at.get(slot).map(|&j| &a.lines[j]) else { continue };
			if near(p.a, l.a) && near(p.b, l.b) {
				l.a = lerp3(p.a, l.a, t);
				l.b = lerp3(p.b, l.b, t);
				l.col_a = lerp4(p.col_a, l.col_a, t);
				l.col_b = lerp4(p.col_b, l.col_b, t);
			}
		}
	}
	{
		let at: HashMap<u16, usize> = a.ribbons.iter().enumerate().map(|(i, r)| (r.slot, i)).collect();
		for r in &mut o.ribbons {
			let Some(p) = at.get(&r.slot).map(|&j| &a.ribbons[j]) else { continue };
			if p.tex == r.tex && near(p.head, r.head) && near(p.tail, r.tail) {
				r.head = lerp3(p.head, r.head, t);
				r.tail = lerp3(p.tail, r.tail, t);
				r.half = lerp(p.half, r.half, t);
				r.scale = lerp(p.scale, r.scale, t);
			}
		}
	}
	// Keyless lists: glows (kind = colour word), landing markers, blob shadows, vendor glows, ship shadows.
	{
		let k = |g: &([f32; 3], f32, f32, u32)| (g.3, g.0);
		let pairs = pair_ordered(&a.glows.iter().map(k).collect::<Vec<_>>(), &o.glows.iter().map(k).collect::<Vec<_>>());
		for (g, j) in o.glows.iter_mut().zip(pairs) {
			if let Some(p) = j.map(|j| a.glows[j]) {
				g.0 = lerp3(p.0, g.0, t);
				g.1 = lerp(p.1, g.1, t);
			}
		}
	}
	{
		let k = |r: &crate::game::Reticle| (0u8, r.pos);
		let pairs = pair_ordered(&a.reticles.iter().map(k).collect::<Vec<_>>(), &o.reticles.iter().map(k).collect::<Vec<_>>());
		for (r, j) in o.reticles.iter_mut().zip(pairs) {
			if let Some(p) = j.map(|j| &a.reticles[j]) {
				r.pos = lerp3(p.pos, r.pos, t);
				r.normal = lerp_dir(p.normal, r.normal, t);
			}
		}
	}
	{
		let k = |b: &([f32; 3], f32, [f32; 3])| (0u8, b.0);
		let pairs = pair_ordered(&a.blobs.iter().map(k).collect::<Vec<_>>(), &o.blobs.iter().map(k).collect::<Vec<_>>());
		for (b, j) in o.blobs.iter_mut().zip(pairs) {
			if let Some(p) = j.map(|j| a.blobs[j]) {
				*b = (lerp3(p.0, b.0, t), lerp(p.1, b.1, t), lerp_dir(p.2, b.2, t));
			}
		}
	}
	{
		let k = |v: &crate::prims::VendorGlow| (0u8, v.pos);
		let pairs = pair_ordered(&a.vendors.iter().map(k).collect::<Vec<_>>(), &o.vendors.iter().map(k).collect::<Vec<_>>());
		for (v, j) in o.vendors.iter_mut().zip(pairs) {
			if let Some(p) = j.map(|j| &a.vendors[j]) {
				v.pos = lerp3(p.pos, v.pos, t);
				v.ramp = lerp(p.ramp, v.ramp, t);
				for n in 0..4 {
					v.nodes[n] = lerp3(p.nodes[n], v.nodes[n], t);
				}
			}
		}
	}
	{
		let k = |s: &crate::prims::ShipShadow| (s.ship, s.pos);
		let pairs = pair_ordered(&a.ship_shadows.iter().map(k).collect::<Vec<_>>(), &o.ship_shadows.iter().map(k).collect::<Vec<_>>());
		for (s, j) in o.ship_shadows.iter_mut().zip(pairs) {
			if let Some(p) = j.map(|j| &a.ship_shadows[j]) {
				s.pos = lerp3(p.pos, s.pos, t);
				for r in 0..3 {
					s.m[r] = lerp3(p.m[r], s.m[r], t);
				}
			}
		}
	}
	// Keyed by slot: dynamic lights, glints.
	for (l, p) in o.lights.iter_mut().zip(&a.lights) {
		if let (Some(l), Some(p)) = (l.as_mut(), p) {
			if near(p.pos, l.pos) {
				*l = PointLight { pos: lerp3(p.pos, l.pos, t), radius: lerp(p.radius, l.radius, t), rgb: lerp3(p.rgb, l.rgb, t), intensity: lerp(p.intensity, l.intensity, t) };
			}
		}
	}
	for (g, p) in o.glints.iter_mut().zip(&a.glints) {
		if g.life > 0 && p.life > 0 && g.owner == p.owner && near(p.pos, g.pos) {
			g.pos = lerp3(p.pos, g.pos, t);
			g.angle = lerp_angle(p.angle, g.angle, t);
			g.size = lerp(p.size, g.size, t);
		}
	}
	// [PC] Weapon lights (weapon_lights.rs): the Tesla beam points and the Blaster bolts, by tag and id (a bolt's slot, a beam point's
	// role), never by place in the list (a new bolt takes a lower slot, a dying one shifts the rest).
	for s in o.shots.iter_mut() {
		if let Some(p) = a.shots.iter().find(|p| p.tag == s.tag && p.id == s.id).filter(|p| near(p.pos, s.pos)) {
			s.pos = lerp3(p.pos, s.pos, t);
		}
	}
	// [PC] Fire light: the Thruster-Pack's light (retail/strafe/pack_light.rs), by id.
	for s in o.flame_lights.iter_mut() {
		if let Some(p) = a.flame_lights.iter().find(|p| p.id == s.id).filter(|p| near(p.pos, s.pos)) {
			s.pos = lerp3(p.pos, s.pos, t);
		}
	}
	// Queue-A / queue-B quads (Taunter rings, tube fade, the effects layer's quads, ...): k-th quad of a texture and blend.
	lerp_quads(&a.qa, &mut o.qa, t, &quads[0]);
	lerp_quads(&a.qb, &mut o.qb, t, &quads[1]);
	if let (Some(p), Some(h)) = (a.hero, o.hero.as_mut()) {
		if near(p, *h) {
			*h = lerp3(p, *h, t);
		}
	}
	o
}

/// Shadow-volume records: the same caster moby with primitives of the same shape.
fn blend_shadows(a: &RetailShadows, b: &RetailShadows, t: f32) -> RetailShadows {
	let mut o = b.clone();
	let at: HashMap<u32, usize> = a.casters.iter().enumerate().map(|(i, c)| (c.0, i)).collect();
	for (moby, c) in &mut o.casters {
		let Some(p) = at.get(moby).map(|&j| &a.casters[j].1) else { continue };
		if p.prims.len() != c.prims.len() {
			continue;
		}
		let blended: Option<Vec<RecPrim>> = p
			.prims
			.iter()
			.zip(&c.prims)
			.map(|(pa, pb)| match (*pa, *pb) {
				(RecPrim::Sphere { c: ca, r: ra, n: na }, RecPrim::Sphere { c: cb, r: rb, n: nb }) if na == nb && near(ca, cb) => Some(RecPrim::Sphere { c: lerp3(ca, cb, t), r: lerp(ra, rb, t), n: nb }),
				(RecPrim::Capsule { p0: a0, r0: ar0, p1: a1, r1: ar1, n0: an0, n1: an1 }, RecPrim::Capsule { p0: b0, r0: br0, p1: b1, r1: br1, n0, n1 }) if (an0, an1) == (n0, n1) && near(a0, b0) && near(a1, b1) => {
					Some(RecPrim::Capsule { p0: lerp3(a0, b0, t), r0: lerp(ar0, br0, t), p1: lerp3(a1, b1, t), r1: lerp(ar1, br1, t), n0, n1 })
				}
				_ => None,
			})
			.collect();
		if let Some(prims) = blended {
			c.prims = prims;
			c.light = lerp_dir(p.light, c.light, t);
			c.band = [lerp(p.band[0], c.band[0], t), lerp(p.band[1], c.band[1], t)];
		}
	}
	o
}

fn blend_orbs(a: &[OrbDraw], b: &[OrbDraw], t: f32) -> Vec<OrbDraw> {
	let k = |o: &OrbDraw| (o.glass, o.pos);
	let pairs = pair_ordered(&a.iter().map(k).collect::<Vec<_>>(), &b.iter().map(k).collect::<Vec<_>>());
	b.iter()
		.zip(pairs)
		.map(|(o, j)| match j.map(|j| &a[j]) {
			Some(p) => OrbDraw { pos: lerp3(p.pos, o.pos, t), bob: lerp(p.bob, o.bob, t), parent: std::array::from_fn(|r| lerp3(p.parent[r], o.parent[r], t)), glass: o.glass },
			None => o.clone(),
		})
		.collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	/// `cam_cut` with the Modern camera on (the swung cut is Modern only).
	fn modern_cut(a: &Cam, b: &Cam, hero: Option<(V3, V3)>, last: (f32, f32, f32)) -> ((f32, f32, f32), bool) {
		cam_cut(a, b, hero, last, true)
	}

	#[test]
	fn steady_motion_is_no_cut() {
		let cam = |x: f32, yaw: f32| -> Cam { ([x, 0.0, 0.0], yaw, 0.0, 0.7) };
		// Hoverboard-like steady 0.8 m per field.
		let (mv, cut) = modern_cut(&cam(0.0, 0.0), &cam(0.8, 0.0), None, (0.8, 0.0, 0.0));
		assert!(!cut, "{mv:?}");
		// A mouse turn of 20 degrees in one field after a still one.
		assert!(!modern_cut(&cam(0.0, 0.0), &cam(0.0, 0.35), None, (0.0, 0.0, 0.0)).1);
		// Running speeds up from rest (0.25 m after 0).
		assert!(!modern_cut(&cam(0.0, 0.0), &cam(0.25, 0.0), None, (0.0, 0.0, 0.0)).1);
	}

	#[test]
	fn scene_cuts_and_teleports_are_cuts() {
		let cam = |x: f32, yaw: f32, tan: f32| -> Cam { ([x, 0.0, 0.0], yaw, 0.0, tan) };
		assert!(modern_cut(&cam(0.0, 0.0, 0.7), &cam(6.0, 0.0, 0.7), None, (0.1, 0.0, 0.0)).1, "eye jump");
		assert!(modern_cut(&cam(0.0, 0.0, 0.7), &cam(0.5, 1.6, 0.7), None, (0.1, 0.01, 0.0)).1, "turned 90 degrees");
		assert!(modern_cut(&cam(0.0, 0.0, 0.7), &cam(0.0, 0.0, 0.4), None, (0.0, 0.0, 0.0)).1, "zoom cut");
		// Game view (the camera follows the hero): a fast orbit is not a cut, a hero teleport or a boom snap is.
		let orbit = |yaw: f32| -> Cam { ([7.0 * yaw.cos(), 7.0 * yaw.sin(), 2.0], yaw + std::f32::consts::PI, -0.3, 0.7) };
		let h = Some(([0.0; 3], [0.0; 3]));
		assert!(!modern_cut(&orbit(0.0), &orbit(0.9), h, (0.0, 0.0, 0.0)).1, "mouse flick");
		assert!(!modern_cut(&orbit(0.0), &orbit(1.2), h, (0.0, 0.0, 0.0)).1, "the fastest observed flick");
		assert!(!modern_cut(&orbit(0.0), &orbit(0.0), h, (0.0, 0.0, 0.0)).1, "a still camera");
		assert!(modern_cut(&orbit(0.0), &orbit(std::f32::consts::PI), h, (0.0, 0.0, 0.0)).1, "boom swapped to the far side of a still hero");
		assert!(!modern_cut(&orbit(0.0), &orbit(2.5), h, (0.0, 0.0, 0.0)).1, "a 143 degree turn-around blends (the eye goes round the hero)");
		assert!(!modern_cut(&orbit(0.0), &orbit(-2.7), h, (0.0, 0.0, 0.0)).1, "also the other way round");
		assert!(modern_cut(&orbit(0.0), &orbit(2.95), h, (0.0, 0.0, 0.0)).1, "boom swung past 160 degrees");
		assert!(!cam_cut(&orbit(0.0), &orbit(2.95), h, (0.0, 0.0, 0.0), false).1, "the Classic camera blends such a swap, as before the arc");
		// A boom under half a metre (the eye at the hero's feet) has no direction: no cut from noise.
		let at_feet = |x: f32| -> Cam { ([x, 0.0, 0.0], 0.0, 0.0, 0.7) };
		assert!(!modern_cut(&at_feet(0.2), &at_feet(-0.2), h, (0.0, 0.0, 0.0)).1, "tiny booms");
		assert!(modern_cut(&orbit(0.0), &orbit(std::f32::consts::PI), h, (0.2, 3.0, 0.0)).1, "also after a fast field before");
		assert!(modern_cut(&orbit(0.0), &orbit(0.9), None, (0.0, 0.0, 0.0)).1, "same turn without the hero");
		assert!(modern_cut(&orbit(0.0), &orbit(0.0), Some(([0.0; 3], [8.0, 0.0, 0.0])), (0.0, 0.0, 0.0)).1, "hero teleport");
		let near: Cam = ([0.5, 0.0, 2.0], std::f32::consts::PI, -0.3, 0.7);
		assert!(modern_cut(&orbit(0.0), &near, h, (0.0, 0.0, 0.0)).1, "boom snapped in");
		let pulled: Cam = ([5.0, 0.0, 2.0], std::f32::consts::PI, -0.3, 0.7);
		assert!(!modern_cut(&orbit(0.0), &pulled, h, (0.0, 0.0, 0.0)).1, "boom pulled in by a wall");
		// A slow scene zoom is not.
		assert!(!modern_cut(&cam(0.0, 0.0, 0.7), &cam(0.0, 0.0, 0.69), None, (0.0, 0.0, 0.015)).1);
	}

	#[test]
	fn ordered_pairs_follow_kind_and_distance() {
		let p = [(1u8, [0.0, 0.0, 0.0]), (2, [5.0, 0.0, 0.0]), (1, [10.0, 0.0, 0.0])];
		// A kind-2 item spawned in front: the kind-1 items still pair with theirs.
		let c = [(2u8, [50.0, 0.0, 0.0]), (1, [0.5, 0.0, 0.0]), (2, [5.2, 0.0, 0.0]), (1, [10.5, 0.0, 0.0])];
		// Kind 2: the first one in cur pairs with prev's only one, but it is 45 m away: no partner.
		assert_eq!(pair_ordered(&p, &c), vec![None, Some(0), None, Some(2)]);
	}

	#[test]
	fn sprite_blend_by_slot() {
		let s = |x: f32, tex: u32| crate::prims::Sprite { pos: [x, 0.0, 0.0], size: 1.0, rot: 0.0, colour: [1.0; 4], tex, additive: true, pool: Some(0), flat: false };
		let a = RetailFx { sprites: vec![s(0.0, 3), s(1.0, 3)], sprite_slots: vec![7, 9], ..Default::default() };
		let b = RetailFx { sprites: vec![s(2.0, 3), s(3.0, 4)], sprite_slots: vec![7, 9], ..Default::default() };
		let o = blend_fx(&a, &b, 0.25, &Default::default());
		assert_eq!(o.sprites[0].pos, [0.5, 0.0, 0.0]);
		// Slot 9 shows another effect now: drawn as the field has it.
		assert_eq!(o.sprites[1].pos, [3.0, 0.0, 0.0]);
		// t = 1 is the newest field exactly.
		let o = blend_fx(&a, &b, 1.0, &Default::default());
		assert_eq!(o.sprites[0].pos, b.sprites[0].pos);
	}

	/// Lane rfire worker 9 (review L4): the carried flame lights blend by id: the same id lerped, a new id at its latest place, a
	/// removed id gone (firefx_carried.rs fades it out where it last stood), a jump (teleport) not blended.
	#[test]
	fn flame_lights_blend_by_id() {
		let l = |id: u32, x: f32| crate::fxpool::FlameLight { id, pos: [x, 0.0, 0.0], area: 0.05 };
		let a = RetailFx { flame_lights: vec![l(1, 0.0), l(2, 5.0), l(4, 0.0)], ..Default::default() };
		let b = RetailFx { flame_lights: vec![l(3, 9.0), l(1, 2.0), l(4, 500.0)], ..Default::default() };
		let o = blend_fx(&a, &b, 0.25, &Default::default());
		assert_eq!(o.flame_lights, vec![l(3, 9.0), l(1, 0.5), l(4, 500.0)]);
		assert_eq!(blend_fx(&a, &b, 1.0, &Default::default()).flame_lights, b.flame_lights, "t = 1 is the newest field");
	}

	#[test]
	fn standing_sheet_is_not_blended() {
		use crate::prims::FOG_ON;
		// A row of sheet triangles (p3 == p2) with fog F in the high bits of `tex`, as the effects layer gives them.
		let tri = |x: f32, f: usize| WorldQuad {
			pos: [[x, 0.0, 0.0], [x + 1.0, 0.0, 0.0], [x, 0.0, 1.0], [x, 0.0, 1.0]],
			uv: [[0.0; 2]; 4],
			colour: [[1.0; 4]; 4],
			tex: 42 | FOG_ON | f << 24,
			additive: false,
		};
		let prev: Vec<WorldQuad> = (0..6).map(|i| tri(i as f32 * 2.0, 0x40 + i)).collect();
		// Next field: the camera turned, so the fog changed, the first triangle is clipped and each comes rotated.
		let mut cur: Vec<WorldQuad> = (1..6).map(|i| tri(i as f32 * 2.0, 0x50 + i)).collect();
		for q in &mut cur {
			q.pos = [q.pos[1], q.pos[2], q.pos[0], q.pos[0]];
		}
		let p = index::pairs_of(&prev, &cur);
		assert!(p.standing.contains(&(42, false)), "{:?}", p.standing);
		let mut out = cur.clone();
		lerp_quads(&prev, &mut out, 0.5, &p.moving);
		assert!(out.iter().zip(&cur).all(|(a, b)| a.pos == b.pos));
	}

	/// `index::pairs` (chained grid, decided kinds skip the search) answers what the plain rule does: a kind of at least 4 quads
	/// where at least half find the `same` quad of their kind within one 0.5 grid cell of their centre's.
	#[test]
	fn still_kinds_matches_plain_rule() {
		let mid = |q: &WorldQuad| std::array::from_fn::<f32, 3, _>(|c| (q.pos[0][c] + q.pos[1][c] + q.pos[2][c] + q.pos[3][c]) * 0.25);
		let cell = |p: [f32; 3]| ((p[0] / 0.5).floor() as i32, (p[1] / 0.5).floor() as i32, (p[2] / 0.5).floor() as i32);
		let close = |a: V3, b: V3| (0..3).all(|c| (a[c] - b[c]).abs() < STILL_EPS);
		let within = |a: &WorldQuad, b: &WorldQuad| a.pos.iter().all(|&p| b.pos.iter().any(|&q| close(p, q)));
		let plain = |prev: &[WorldQuad], cur: &[WorldQuad]| -> std::collections::HashSet<(usize, bool)> {
			let mut count: HashMap<(usize, bool), (u32, u32)> = HashMap::new();
			for q in cur {
				let (c, k) = (cell(mid(q)), kind_of(q));
				let hit = prev.iter().any(|p| {
					let d = cell(mid(p));
					kind_of(p) == k && (d.0 - c.0).abs() <= 1 && (d.1 - c.1).abs() <= 1 && (d.2 - c.2).abs() <= 1 && within(p, q) && within(q, p)
				});
				let e = count.entry(k).or_default();
				e.0 += hit as u32;
				e.1 += 1;
			}
			count.into_iter().filter(|&(_, (h, n))| n >= 4 && 2 * h >= n).map(|(k, _)| k).collect()
		};
		// Small deterministic noise; quads of 6 kinds, some standing (moved < STILL_EPS), some moving, some repeated corners.
		let mut seed = 0x2545_f491u32;
		let mut rnd = move || {
			seed ^= seed << 13;
			seed ^= seed >> 17;
			seed ^= seed << 5;
			(seed % 10_000) as f32 / 10_000.0
		};
		for round in 0..40 {
			let mut prev = Vec::new();
			let mut cur = Vec::new();
			for i in 0..(30 + round * 7) {
				let kind = i % 6;
				let o = [rnd() * 6.0, rnd() * 6.0, rnd() * 2.0];
				let mut pos = [o, [o[0] + 0.4, o[1], o[2]], [o[0], o[1] + 0.4, o[2]], [o[0], o[1] + 0.4, o[2]]];
				if i % 5 == 0 {
					pos[1] = pos[0];
				}
				let q = WorldQuad { pos, uv: [[0.0; 2]; 4], colour: [[1.0; 4]; 4], tex: kind / 2, additive: kind % 2 == 1 };
				prev.push(q);
				// Kinds 0-1 stand (jitter, corners rotated), 2-3 move a little or a lot, 4-5 come and go.
				let mv = match kind {
					0 | 1 => 0.15,
					2 | 3 => 0.3 + rnd(),
					_ => 0.2,
				};
				if kind >= 4 && rnd() < 0.4 {
					continue;
				}
				let mut c = q;
				for k in 0..4 {
					for a in 0..3 {
						c.pos[k][a] += (rnd() - 0.5) * 2.0 * mv;
					}
				}
				c.pos = [c.pos[2], c.pos[3], c.pos[0], c.pos[1]];
				cur.push(c);
			}
			assert_eq!(index::pairs_of(&prev, &cur).standing, plain(&prev, &cur), "round {round}");
		}
	}
}
