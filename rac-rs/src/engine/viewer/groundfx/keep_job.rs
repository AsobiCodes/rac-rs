//! [PC] Snow & sand [b113 K6] (K4 / K5 design): the snow layer's keep set (keep_clear.rs) is built off the main thread. `gather`
//! (main thread, inside mod.rs `collect`) copies what the build reads: the scene's listed ground triangles, the non-snow faces, and
//! the tie / shrub pieces near the snow (`SnowOcc`) with the covering share per texture; `spawn` hands that copy to the "snow keep"
//! thread and returns a late `Keep` (keep_clear.rs `Keep::late`): the layer worker's `factor_at` waits for the set, `set_tie` (render
//! thread) never blocks. `build_on` is build 112's `keep_of` body on that copy, the same set as built on the main thread (unit test).
//! A failed thread spawn builds on the calling thread; a panicking build leaves an empty set (`fill_with`): nobody waits forever.
use super::keep_clear::{self, Keep, Late};
use super::surface::{Surface, Tri};
use crate::ground_rows::GroundKind;
use crate::level::Texture;
use crate::mesh::Mesh;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// One tie / shrub piece near the snow: its vertices and faces (texture key already `& KEY_MASK`).
#[derive(Clone)]
pub(super) struct PieceIn {
	pub(super) positions: Vec<[f32; 3]>,
	pub(super) faces: Vec<(u32, [u32; 3])>,
	pub(super) shrub: bool,
	/// Its tie index (None: a shrub).
	pub(super) tie: Option<usize>,
}

/// Everything the keep build reads, copied on the main thread (`gather`).
#[derive(Clone, Default)]
pub(super) struct KeepIn {
	/// The scene's listed ground triangles (the build's own `Surface`, `surface`).
	pub(super) tris: Vec<([[f32; 3]; 3], GroundKind)>,
	/// The non-snow faces of the near terrain and the world meshes, with their slot key.
	pub(super) others: Vec<([[f32; 3]; 3], u32)>,
	/// The placed-moby faces left out (only filled with RAC_SNOW_LOG).
	pub(super) mobies: Vec<[[f32; 3]; 3]>,
	/// The ties (in tie order), then the shrubs, that `SnowOcc` did not skip.
	pub(super) pieces: Vec<PieceIn>,
	/// Per masked texture key of those pieces: `keep_clear::clear_share` (0 without a texture).
	pub(super) cover: HashMap<u32, f32>,
	/// RAC_SNOW_LOG only: per key of `others` its texture identity (0 without a texture).
	pub(super) tex_hash: HashMap<u32, u64>,
	pub(super) live: f32,
	pub(super) reach: f32,
	/// How many ties the scene has (the late Keep's tie bits).
	pub(super) n_ties: usize,
	/// Tie / shrub pieces seen and skipped (nowhere near the snow).
	pub(super) seen: usize,
	pub(super) skipped: usize,
	/// The main thread's time (`keep_of`) and the snow cells' part of it (ms).
	pub(super) ms_main: f32,
	pub(super) ms_occ: f32,
}

fn ms(t: Instant) -> f32 {
	t.elapsed().as_secs_f32() * 1000.0
}

/// The main thread's part: `KeepIn` of the scene's listed ground `s`. `use_ties` / `use_shrubs`: RAC_TUNE `snow_keep_ties` /
/// `snow_keep_shrubs` (dev A/B).
#[allow(clippy::too_many_arguments)]
pub(super) fn gather<'t>(s: &Surface, others: Vec<([[f32; 3]; 3], u32)>, mobies: Vec<[[f32; 3]; 3]>, ties: impl Iterator<Item = &'t Mesh>, shrubs: impl Iterator<Item = &'t Mesh>, textures: &HashMap<u32, Texture>, live: f32, reach: f32, use_ties: bool, use_shrubs: bool) -> KeepIn {
	let t0 = Instant::now();
	// [b112 K3b] m3: where the snow is, so pieces nowhere near it are skipped before their faces are read.
	let occ = keep_clear::SnowOcc::new(s);
	let ms_occ = ms(t0);
	let tris = s.tris.iter().map(|t| (t.p, t.kind)).collect();
	let mut input = KeepIn { tris, others, mobies, live, reach, ms_occ, ..KeepIn::default() };
	if use_ties {
		for (i, m) in ties.enumerate() {
			input.n_ties = i + 1;
			take(&mut input, &occ, textures, m, false, Some(i));
		}
	}
	if use_shrubs {
		for m in shrubs {
			take(&mut input, &occ, textures, m, true, None);
		}
	}
	if super::log() >= 1 {
		for &(_, key) in &input.others {
			input.tex_hash.entry(key).or_insert_with(|| textures.get(&key).filter(|t| !t.rgba.is_empty()).map_or(0, super::super::metalfx::texture_hash));
		}
	}
	input
}

/// `gather` for one piece: counted, skipped when `SnowOcc` says no face of it can be kept (the Keep's reach), else copied with
/// its keys masked and their covering share (looked up once per run of equal keys).
fn take(input: &mut KeepIn, occ: &keep_clear::SnowOcc, textures: &HashMap<u32, Texture>, m: &Mesh, shrub: bool, tie: Option<usize>) {
	input.seen += 1;
	if !occ.may_points(&m.positions, input.reach.max(input.live)) {
		input.skipped += 1;
		return;
	}
	let mut last = None;
	let cover = &mut input.cover;
	let faces = m.faces.iter().map(|&(key, f)| {
		let key = key & crate::mobies::KEY_MASK;
		if last != Some(key) {
			last = Some(key);
			cover.entry(key).or_insert_with(|| textures.get(&key).filter(|t| !t.rgba.is_empty()).map_or(0.0, |t| keep_clear::clear_share(&t.rgba)));
		}
		(key, f)
	}).collect();
	input.pieces.push(PieceIn { positions: m.positions.clone(), faces, shrub, tie });
}

/// The build's listed ground: `tris` pushed in order (the same triangles, tiles and `under_tri` answers as the scene's `Surface`).
fn surface(tris: &[([[f32; 3]; 3], GroundKind)]) -> Surface {
	let mut s = Surface::default();
	for &(p, kind) in tris {
		s.push(Tri::plain(p, kind, [0.0; 3]));
	}
	s
}

/// The keep set of `input` on its own copy of the listed ground.
pub(super) fn build(input: &KeepIn, stop: &AtomicBool) -> Keep {
	build_on(&surface(&input.tris), input, stop)
}

/// The keep set over `s` (build 112's `keep_of` body): the non-snow faces, then the ties' and the shrubs' picked faces
/// (`Picker`). `stop` (the scene is gone) ends the tie / shrub passes early. RAC_SNOW_LOG=1: the counts per source, the times
/// and thread, the closedness counts (RV112 m3) and the kept terrain / world faces per texture identity.
pub(super) fn build_on(s: &Surface, input: &KeepIn, stop: &AtomicBool) -> Keep {
	let t0 = Instant::now();
	let (live, reach) = (input.live, input.reach);
	let mut k = Keep::new(live, reach);
	k.add(s, input.others.iter().map(|o| o.0));
	let terrain = k.len();
	let (ms_terrain, t1) = (ms(t0), Instant::now());
	// [b109 S3] Shrubs and ties through `keep_clear::pick` (flat covering faces; a shrub only as a whole low plate).
	let mut pk = Picker { cover: &input.cover, faces: Vec::new(), out: Vec::new(), near: HashMap::new(), shown: 0, bottoms: 0, weld: keep_clear::Welded::default(), parts: keep_clear::PartCounts::default(), b111_more: 0, count_ms: 0.0 };
	let mut n_ties = 0;
	for p in input.pieces.iter().filter(|p| !p.shrub) {
		if stop.load(Ordering::Relaxed) {
			break;
		}
		n_ties += pk.add(&mut k, s, p);
	}
	// [b114 R] RV113 n1: the pass times without RV112 m3's closedness counting (RAC_SNOW_LOG, `Picker::count_ms`).
	let (ms_ties, t2, count_ties) = (ms(t1) - pk.count_ms, Instant::now(), pk.count_ms);
	let mut n_shrubs = 0;
	for p in input.pieces.iter().filter(|p| p.shrub) {
		if stop.load(Ordering::Relaxed) {
			break;
		}
		n_shrubs += pk.add(&mut k, s, p);
	}
	let ms_shrubs = ms(t2) - (pk.count_ms - count_ties);
	let ms_all = ms(t0) - pk.count_ms;
	if super::log() >= 1 {
		let mut v: Vec<_> = pk.near.iter().collect();
		v.sort_by_key(|e| format!("{:?}", e.0));
		eprintln!("snow: keep pick of the shrubs / ties near the snow: {v:?}");
		let n_moby = input.mobies.iter().filter(|p| Keep::keeps(s, live, p)).count();
		eprintln!("snow: keep set built in {ms_all:.1} ms on thread {:?} (main thread {:.1} ms (snow cells {:.1} ms); terrain / world {ms_terrain:.1} ms, ties {ms_ties:.1} ms, shrubs {ms_shrubs:.1} ms, + {:.1} ms of RAC_SNOW_LOG closedness counting, not in these times; {} of {} tie / shrub pieces skipped, nowhere near the snow); left out {n_moby} placed-moby faces over the snow (of {}), {} bottom faces of closed pieces", std::thread::current().name().unwrap_or("?"), input.ms_main, input.ms_occ, pk.count_ms, input.skipped, input.seen, input.mobies.len(), pk.bottoms);
		let c = pk.parts;
		// [b114 R] RV113 n2: the counts cover every welded part of those pieces, also parts away from the snow.
		eprintln!("snow: keep closedness (RV112 m3): every welded part of the pieces with a face over the snow (also parts away from it): closed {} ({} faces) / open {} ({} faces); bottoms dropped {}, the b111 rule would also drop {}", c.closed, c.closed_faces, c.open, c.open_faces, pk.bottoms, pk.b111_more);
		let mut by_tex: HashMap<u32, usize> = HashMap::new();
		for (_, key) in input.others.iter().filter(|o| Keep::keeps(s, reach, &o.0)) {
			*by_tex.entry(*key).or_default() += 1;
		}
		eprintln!("snow: keep {} faces over the snow (reach {reach:.2} m): {terrain} terrain / world, {n_ties} ties, {n_shrubs} shrubs", k.len());
		let mut v: Vec<_> = by_tex.into_iter().collect();
		v.sort_by_key(|e| std::cmp::Reverse(e.1));
		for (key, n) in v.iter().take(12) {
			let h = input.tex_hash.get(key).copied().unwrap_or(0);
			eprintln!("snow: keep  {n} faces of texture {h:#018x} (key {key:#x})");
		}
	}
	k
}

/// The "snow keep" thread's job: a late Keep at once; its set is built from `input` on that thread (on this one when the thread
/// cannot be started).
pub(super) fn spawn(input: KeepIn) -> Keep {
	let (keep, late) = Keep::late(input.live, input.reach, input.n_ties);
	let slot = Arc::new(Mutex::new(Some(input)));
	let job = {
		let (late, slot) = (late.clone(), slot.clone());
		move || fill_with(&late, |stop| run(&slot, stop))
	};
	if std::thread::Builder::new().name("snow keep".into()).spawn(job).is_err() {
		fill_with(&late, |stop| run(&slot, stop));
	}
	keep
}

/// Builds the set of the input in `slot` (taken: built once).
fn run(slot: &Mutex<Option<KeepIn>>, stop: &AtomicBool) -> Keep {
	let input = match slot.lock() {
		Ok(mut g) => g.take(),
		Err(e) => e.into_inner().take(),
	};
	input.map_or_else(Keep::default, |i| build(&i, stop))
}

/// Fills `late`'s set with what `f` builds; when `f` panics, with an empty set (the guard's drop), so no reader waits forever.
fn fill_with(late: &Late, f: impl FnOnce(&AtomicBool) -> Keep) {
	struct Fill<'a> {
		late: &'a Late,
		keep: Option<Keep>,
	}
	impl Drop for Fill<'_> {
		fn drop(&mut self) {
			// [b114 R] RV113 n3: always logged (only after a failed build, so free in normal play): a player log shows the level
			// without keep faces (snow over huts / ice plates).
			if self.keep.is_none() {
				eprintln!("snow: keep set NOT built (the build failed): no keep faces on this level");
			}
			let _ = self.late.cell.set(self.keep.take().unwrap_or_default());
		}
	}
	let mut g = Fill { late, keep: None };
	g.keep = Some(f(&late.stop));
}

/// [b109 S3] `build_on`'s pass over the shrubs / ties: the covering share per texture (`KeepIn::cover`), buffers reused per piece;
/// RAC_SNOW_LOG=1: the pick per piece near the snow, the first pieces' shape and the closedness counts (RV112 m3).
struct Picker<'a> {
	cover: &'a HashMap<u32, f32>,
	faces: Vec<([[f32; 3]; 3], bool)>,
	out: Vec<[[f32; 3]; 3]>,
	near: HashMap<(&'static str, keep_clear::Pick), usize>,
	shown: usize,
	/// [b110 K] m4: picked faces left out as the bottom of a closed piece.
	bottoms: usize,
	/// [b111 K2] m1: the current piece's welded parts (`keep_clear::closed_under`), buffers reused per piece.
	weld: keep_clear::Welded,
	/// [b113 K6] RV112 m3 (RAC_SNOW_LOG): the welded parts of the pieces with a face over the snow, and the kept faces of open
	/// parts build 111's rule would have dropped (`keep_clear::open_bottom`).
	parts: keep_clear::PartCounts,
	b111_more: usize,
	/// [b114 R] RV113 n1: the time of that counting (ms), left out of the logged pass times.
	count_ms: f32,
}

impl Picker<'_> {
	/// Adds piece `m`'s picked faces to `k` ([b110 K] m5: with its tie index); how many it kept.
	fn add(&mut self, k: &mut Keep, s: &Surface, m: &PieceIn) -> usize {
		let shrub = m.shrub;
		self.faces.clear();
		let mut clear = 0.0f32;
		for &(key, f) in &m.faces {
			let [Some(a), Some(b), Some(c)] = f.map(|i| m.positions.get(i as usize).copied()) else { continue };
			let share = self.cover.get(&key).copied().unwrap_or(0.0);
			clear = clear.max(share);
			self.faces.push(([a, b, c], share < keep_clear::CLEAR_SHARE));
		}
		let pick = keep_clear::pick(&self.faces, shrub, &mut self.out);
		let log = super::log() >= 1;
		if log && self.faces.iter().any(|f| Keep::keeps(s, k.reach, &f.0)) {
			*self.near.entry((if shrub { "shrub" } else { "tie" }, pick)).or_default() += 1;
			if shrub && self.shown < 40 {
				self.shown += 1;
				let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
				for v in self.faces.iter().flat_map(|f| f.0.iter()) {
					for j in 0..3 {
						(lo[j], hi[j]) = (lo[j].min(v[j]), hi[j].max(v[j]));
					}
				}
				let flat: f32 = self.faces.iter().filter(|f| keep_clear::flat_nz(&f.0) > keep_clear::FLAT_NZ).map(|f| keep_clear::area_xy(&f.0)).sum();
				eprintln!("snow: keep shrub at {:.1?}: {pick:?}, {} faces, high {:.2} wide {:.2}, flat {flat:.2} m2, clear <= {clear:.2}", [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, lo[2]], self.faces.len(), hi[2] - lo[2], (hi[0] - lo[0]).max(hi[1] - lo[1]));
			}
		}
		if self.out.is_empty() {
			return 0;
		}
		// [b110 K] m4: over the snow, and not the bottom face of a closed piece (tested only for the few faces over the snow).
		// [b111 K2] m1: the piece's welded parts only when a face is over the snow; n1: `keeps` runs once (`add_kept`).
		if s.is_empty() {
			return 0;
		}
		let (reach, faces) = (k.reach, &self.faces);
		self.out.retain(|f| Keep::keeps(s, reach, f));
		let over = self.out.len();
		if over > 0 {
			self.weld.build(faces);
			let weld = &mut self.weld;
			self.out.retain(|f| !keep_clear::closed_under(f, faces, weld));
			// RV112 m3: counted only, the answer is `closed_under`'s. [b114 R] RV113 n1: after the pick and timed apart (`count_ms`),
			// so the logged pass times stay comparable with build 112's; the same counts (`open_bottom` / `part_counts` only touch
			// `Welded::hs`, which `odd_over` clears; `out` now holds exactly the faces the pick kept).
			if log {
				let t = Instant::now();
				self.parts += self.weld.part_counts();
				let weld = &mut self.weld;
				self.b111_more += self.out.iter().filter(|f| keep_clear::open_bottom(f, faces, weld)).count();
				self.count_ms += ms(t);
			}
		}
		self.bottoms += over - self.out.len();
		k.add_kept(self.out.iter().copied(), m.tie)
	}
}

#[cfg(test)]
mod tests {
	use super::super::keep_clear::TIE_MOVED;
	use super::*;

	/// A flat square face pair (x0..x1, y0..y1) at height z.
	fn plate(x0: f32, x1: f32, y0: f32, y1: f32, z: f32) -> Vec<[[f32; 3]; 3]> {
		vec![[[x0, y0, z], [x1, y0, z], [x1, y1, z]], [[x0, y0, z], [x1, y1, z], [x0, y1, z]]]
	}

	/// A closed box (12 faces).
	fn boxed(x0: f32, x1: f32, y0: f32, y1: f32, z0: f32, z1: f32) -> Vec<[[f32; 3]; 3]> {
		let mut f = plate(x0, x1, y0, y1, z0);
		f.extend(plate(x0, x1, y0, y1, z1));
		for (a, b) in [([x0, y0], [x1, y0]), ([x1, y0], [x1, y1]), ([x1, y1], [x0, y1]), ([x0, y1], [x0, y0])] {
			f.push([[a[0], a[1], z0], [b[0], b[1], z0], [b[0], b[1], z1]]);
			f.push([[a[0], a[1], z0], [b[0], b[1], z1], [a[0], a[1], z1]]);
		}
		f
	}

	/// A mesh of `faces` (each its own three vertices), every face with texture key `key`.
	fn mesh(faces: Vec<[[f32; 3]; 3]>, key: u32) -> Mesh {
		let mut m = Mesh::new(String::new());
		for (i, f) in faces.iter().enumerate() {
			m.positions.extend(f.iter().copied());
			let b = 3 * i as u32;
			m.faces.push((key, [b, b + 1, b + 2]));
		}
		m
	}

	#[test]
	fn the_threaded_keep_set_is_the_direct_one_b113_k4() {
		// The snow square 0..8 at z 10 and a sand triangle beside it.
		let mut s = Surface::default();
		let q = |p: [[f32; 2]; 3], kind| Tri::plain(p.map(|v| [v[0], v[1], 10.0]), kind, [1.0; 3]);
		s.push(q([[0.0, 0.0], [8.0, 0.0], [8.0, 8.0]], GroundKind::Snow));
		s.push(q([[0.0, 0.0], [8.0, 8.0], [0.0, 8.0]], GroundKind::Snow));
		s.push(q([[9.0, 0.0], [12.0, 0.0], [12.0, 3.0]], GroundKind::Sand));
		let others: Vec<_> = plate(1.0, 2.0, 6.0, 7.0, 10.05).into_iter().map(|p| (p, 2)).collect();
		// Ties: a plate on the snow (its key carries bits over KEY_MASK), a far plate (skipped), a closed box (its bottom dropped).
		let ties = [mesh(plate(3.0, 4.0, 3.0, 4.0, 10.08), 1 | 0x0100_0000), mesh(plate(100.0, 101.0, 100.0, 101.0, 10.0), 1), mesh(boxed(5.0, 6.0, 5.0, 6.0, 10.0, 10.3), 1)];
		// Shrubs: a low covering plate, a tall crystal, a cut-out leaf sheet.
		let crystal = vec![[[1.0, 1.0, 10.0], [1.3, 1.0, 10.0], [1.15, 1.3, 10.0]], [[1.0, 1.0, 10.0], [1.3, 1.0, 10.0], [1.15, 1.1, 12.0]], [[1.3, 1.0, 10.0], [1.15, 1.3, 10.0], [1.15, 1.1, 12.0]]];
		let shrubs = [mesh(plate(6.5, 7.5, 1.0, 2.0, 10.05), 1), mesh(crystal, 1), mesh(plate(7.0, 7.8, 6.0, 6.8, 10.1), 3)];
		let mut textures = HashMap::new();
		textures.insert(1, Texture { w: 1, h: 1, rgba: vec![[200, 200, 200, 255]] });
		textures.insert(3, Texture { w: 1, h: 1, rgba: vec![[200, 200, 200, 0]] });
		let input = gather(&s, others, Vec::new(), ties.iter(), shrubs.iter(), &textures, 0.45, 0.75, true, true);
		assert_eq!((input.seen, input.skipped, input.n_ties, input.pieces.len()), (6, 1, 3, 5));
		assert_eq!(input.cover.get(&1), Some(&0.0), "key 1 covers (masked)");
		assert_eq!(input.cover.get(&3), Some(&1.0), "key 3 is cut out");
		let never = AtomicBool::new(false);
		let direct = build_on(&s, &input, &never);
		let late = spawn(input.clone());
		assert_eq!(direct.dump(), late.dump(), "the same faces, cells and tie flags");
		assert!(late.ready());
		// terrain plate 2 + tie plate 2 + box top 2 + shrub plate 2 (the box bottom, the crystal and the leaves give none).
		assert_eq!(direct.len(), 8);
		for ix in 0..=44 {
			for iy in 0..=44 {
				let p = [-1.0 + 0.25 * ix as f32, -1.0 + 0.25 * iy as f32, 10.0];
				for r in [0.3, 0.45, 0.75] {
					assert_eq!(direct.factor_at(p, r).to_bits(), late.factor_at(p, r).to_bits(), "{p:?} {r}");
				}
			}
		}
		// A tie switched before the set is there: recorded, kept when the set comes; [b114 R] RV113 m2: no stamp bump before the set.
		let (k, l) = Keep::late(0.45, 0.75, 3);
		assert!(!k.ready());
		assert!(!k.set_tie(0, TIE_MOVED, true));
		assert_eq!(k.stamp(), 0);
		assert!(!k.set_tie(7, TIE_MOVED, true), "past the scene's ties");
		fill_with(&l, |stop| build_on(&s, &input, stop));
		assert!(k.ready());
		assert_eq!(direct.factor_at([3.5, 3.5, 10.0], 0.45), 0.0, "the tie plate clears the layer");
		assert_eq!(k.factor_at([3.5, 3.5, 10.0], 0.45), 1.0, "moved before the set came: its bit kept");
		assert!(!k.set_tie(1, TIE_MOVED, true), "a tie without keep faces, after the fill");
		assert!(k.set_tie(0, TIE_MOVED, false), "back home");
		assert_eq!(k.factor_at([3.5, 3.5, 10.0], 0.45), 0.0);
		assert_eq!(k.stamp(), 1);
		// A panicking build: an empty set, nobody waits.
		let (k2, l2) = Keep::late(0.45, 0.75, 1);
		let h = std::thread::spawn(move || fill_with(&l2, |_| panic!("a failing keep build (test)")));
		assert!(h.join().is_err());
		assert!(k2.ready());
		assert_eq!(k2.len(), 0);
		assert_eq!(k2.factor_at([3.5, 3.5, 10.0], 0.45), 1.0);
		// Stopped at once: only the terrain / world faces; dropping the last late handle raises the stop flag.
		let cut = build_on(&s, &input, &AtomicBool::new(true));
		let mut terrain = Keep::new(0.45, 0.75);
		terrain.add(&s, input.others.iter().map(|o| o.0));
		assert_eq!(cut.dump(), terrain.dump());
		assert_eq!(cut.len(), 2);
		let (k3, l3) = Keep::late(0.45, 0.75, 0);
		assert!(!l3.stop.load(Ordering::Relaxed));
		drop(k3);
		assert!(l3.stop.load(Ordering::Relaxed));
	}

	#[test]
	fn a_scene_built_surface_gives_the_same_keep_set_as_its_rebuilt_copy_b114_r() {
		// [b114 R] RV113 n4: the listed ground as the scene builds it (mod.rs `collect_rows`: uv / lt / slot per triangle, plus one
		// terrain-like triangle with a LOD) against `build`'s own copy pushed with `Tri::plain`: the same set, faces and answers.
		let tex = |c: u8| Texture { w: 1, h: 1, rgba: vec![[c, c, c, 255]] };
		let textures: HashMap<u32, Texture> = [(1, tex(220)), (2, tex(90))].into_iter().collect();
		let rows = [crate::ground_rows::row(crate::viewer::metalfx::texture_hash(&textures[&1]), GroundKind::Snow)];
		let mut ground = Mesh::new(String::new());
		ground.positions = vec![[0.0, 0.0, 10.0], [8.0, 0.0, 10.0], [8.0, 8.0, 10.0], [0.0, 8.0, 10.0]];
		ground.uvs = vec![[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]];
		ground.colours = vec![[100.0, 110.0, 120.0, 128.0]; 4];
		ground.faces = vec![(1, [0, 1, 2]), (1, [0, 2, 3])];
		// A world rock plate on the snow (key 2): a terrain / world keep face.
		let rock = mesh(plate(1.0, 2.0, 6.0, 7.0, 10.05), 2);
		let mut s = super::super::collect_rows(&rows, &[ground, rock], &[], std::iter::empty(), std::iter::empty(), &textures);
		assert_eq!(s.tris.len(), 2, "the ground's two faces are listed");
		let lod = ([[0.1, -0.2]; 3], true);
		s.push(Tri { p: [[8.0, 0.0, 10.0], [12.0, 0.0, 10.0], [8.0, 4.0, 10.0]], kind: GroundKind::Snow, col: [0.5; 3], uv: [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]], lt: [[0.5; 3]; 3], tex: 0x1234, lod });
		assert!(s.tris[..2].iter().all(|t| t.uv != [[0.0; 2]; 3] && t.lt != [[1.0; 3]; 3] && t.tex == 1), "scene data on the listed faces");
		assert!(s.tris[2].lod == lod && s.tris[2].tex == 0x1234);
		let others: Vec<_> = plate(1.0, 2.0, 6.0, 7.0, 10.05).into_iter().map(|p| (p, 2)).collect();
		// Ties: a plate on the snow, a closed box (its bottom dropped), a plate over the LOD triangle; a shrub plate.
		let ties = [mesh(plate(3.0, 4.0, 3.0, 4.0, 10.08), 2), mesh(boxed(5.0, 6.0, 5.0, 6.0, 10.0, 10.3), 2), mesh(plate(9.0, 10.0, 1.0, 2.0, 10.08), 2)];
		let shrubs = [mesh(plate(6.5, 7.5, 1.0, 2.0, 10.05), 2)];
		let input = gather(&s, others, Vec::new(), ties.iter(), shrubs.iter(), &textures, 0.45, 0.75, true, true);
		assert_eq!((input.seen, input.skipped, input.n_ties), (4, 0, 3));
		let never = AtomicBool::new(false);
		let scene = build_on(&s, &input, &never);
		let rebuilt = build(&input, &never);
		let late = spawn(input.clone());
		assert_eq!(scene.dump(), rebuilt.dump(), "the scene's Surface and the rebuilt copy: the same set");
		assert_eq!(scene.dump(), late.dump());
		// rock plate 2 + tie plate 2 + box top 2 + plate over the LOD triangle 2 + shrub plate 2.
		assert_eq!(scene.len(), 10);
		assert_eq!(scene.factor_at([9.5, 1.5, 10.0], 0.45), 0.0, "the tie plate over the LOD triangle clears the layer");
		for ix in 0..=56 {
			for iy in 0..=40 {
				let p = [-1.0 + 0.25 * ix as f32, -1.0 + 0.25 * iy as f32, 10.0];
				for r in [0.3, 0.45, 0.75] {
					let a = scene.factor_at(p, r).to_bits();
					assert_eq!((a, a), (rebuilt.factor_at(p, r).to_bits(), late.factor_at(p, r).to_bits()), "{p:?} {r}");
				}
			}
		}
	}
}
