//! [PC] Snow & sand (Graphics -> Effects -> Snow & sand, engine/snow_option.rs): footprints pressed into the pack's snow and sand
//! terrain (`Pack::ground`): darker compacted floors with lit rims, snow that sparkles where it was kicked up and holds a print for
//! about a minute, sand that slides back within seconds, and the powder or grains a step kicks up. CPU: the listed ground (surface.rs,
//! made with the scene, `collect`), the steps (steps.rs, once per game field from the hero's position) and the print field (field.rs).
//! GPU (gpu.rs, ground.wgsl): a decal mesh of the listed triangles of the tiles that hold live prints, drawn in the level pass after the
//! world (modulate blend); [b89] burst.rs / burst_gpu.rs: the blast particles and the puffs, drawn after the snow layer. Off, a level with no listed ground or a pack with no table: nothing is built or drawn.
//! `RAC_SNOW_LOG=1` prints the listed ground of every scene, `=2` also the per-field steps and draws (dev; read once, `log`).
use super::*;
use crate::ground_rows::{kind_of, GroundKind};

pub(crate) mod field;
mod gpu;
pub(crate) mod steps;
pub(crate) mod surface;
pub(crate) mod tiles;
mod tiles_gpu;
pub(crate) mod layer_mesh;
mod deform;
mod prepare;
mod layer;
mod layer_job;
pub(crate) mod crater_mesh;
pub(crate) mod keep_clear;
mod burst;
mod burst_gpu;

use field::{Field, Print};
use steps::{Event, Puffs, Steps};
use surface::{Surface, Tri};

/// The most tiles with live prints the decal mesh covers (the oldest go first).
const MAX_TILES: usize = 600;

/// The puffs alive at once per quality level (Off, Low, Medium, High).
const PUFF_CAP: [usize; 4] = [0, 64, 160, 256];

#[derive(Default)]
pub struct GroundFx {
	field: Option<Field>,
	/// The GPU field texture must start again (a new scene or field size): its texels are the old prints.
	fresh: bool,
	steps: Steps,
	puffs: Puffs,
	/// Tiles with live prints: tile -> (clock of the last print there, kind).
	tiles: HashMap<(i32, i32), (f32, GroundKind)>,
	/// The tile set changed since the decal mesh was made.
	remesh: bool,
	/// Game seconds since the scene's first field (the prints' stamp times).
	clock: f32,
	/// The `Surface::id` the state belongs to.
	surface: u64,
	/// The last game frame counter seen (R&C1's `PoolFx::frames`, R&C2's field: one call per display frame).
	frames: Option<u32>,
	events: Vec<Event>,
	/// The host steps the fields itself (`Gpu::ground_field`, R&C2): `frames` does nothing.
	fed: bool,
	gpu: Option<gpu::Res>,
	/// [PC] b89 (burst.rs, burst_gpu.rs): the blast particles in the air, the field's bursts, the instance list and the GPU side
	/// (kept over a reset).
	bursts: burst::Bursts,
	burst_in: Vec<crate::ground_feed::Burst>,
	burst_inst: Vec<burst::Inst>,
	burst_gpu: Option<burst_gpu::BurstGpu>,
	/// [PC] build 88 (deform.rs, prepare.rs, layer.rs): the surface lists snow (the raised layer and its tile pool exist).
	has_snow: bool,
	/// The deformation tile pool, its decay, and the decay units owed to the GPU since the last prepare.
	pool: Option<tiles::Pool>,
	decay: tiles::Decay,
	decay_acc: f32,
	decay_due: Option<[u8; 4]>,
	/// Stamp instances placed since the last prepare: (layer, instance).
	placed: Vec<(usize, tiles::Inst)>,
	/// The hero's marks waiting their fields: (fields left, stamp).
	pending: Vec<(u8, crate::ground_feed::Stamp)>,
	feed_stamps: Vec<crate::ground_feed::Stamp>,
	/// The pack's lists of the last field (clear discs, walkers, craters).
	facts: crate::ground_feed::Facts,
	/// The hero's last position (the body trench runs from it; the clear map is centred on it).
	hero: Option<[f32; 3]>,
	prints: Vec<field::Print>,
	/// The raised snow layer's mesh worker (layer_job.rs: LODs, tessellation off the render thread) and the GPU side (kept over a reset: pipelines, the tile textures).
	layer: Option<layer_job::LayerJob>,
	layer_gpu: Option<layer::LayerRes>,
	/// [b104 KN2] 2 B (m) while the terrain morphs by view depth (Draw distance Low: retail's LODs), else 0: the crater mesh's LOD
	/// follow (layer.wgsl `vs_crater`, the layer uniform's crater row 0 z). Set every frame by prepare.rs `ground_prepare`.
	lod_s: f32,
	tiles_gpu: Option<tiles_gpu::TilesGpu>,
	/// Bumped when `tiles_gpu` is made again (the layer's bind group holds its views).
	tiles_gen: u64,
	/// The crater mesh's list (rebuilt when it changes).
	craters: Vec<crate::ground_crater::Crater>,
}

/// [b92 L] The scene's texture slot key of a terrain face (key = texture index | material index << 8, `terrain_face_keys`): the one
/// the world draws it with (scene_ctx.rs `batch_instances`: the texture index with the material record's CLAMP wrap in bits 26..27, the
/// material index dropped). b88..b91 kept the material bits: no terrain slot has them, and the fallback missed a CLAMP material, so the
/// layer / crater sampled another texture (the lime crater bowl on Aridia).
fn terrain_slot(key: u32, wrap: u32) -> u32 {
	(key & 0xff) | (wrap & 3) << crate::shrubs::WRAP_SHIFT
}

/// [b104 KN2] Per position record of fragment `t`: the height change (m) at the full mid shape (stage 1 collapsed: retail's view
/// depth 4 B) and at the full far shape (stage 0, then stage 1 collapsed: 6 B), formats terrain.rs `pose` at morph weight 1 (each
/// refinement vertex on the midpoint of its parents, stage 1 from the already moved stage-0 parents). The crater mesh adds them by
/// its own view depth (layer.wgsl `vs_crater`), so a far bowl stays on the drawn terrain.
fn lod_dz(t: &terrain::TfragLods) -> Vec<[f32; 2]> {
	let pw = &t.pos_world;
	let full = |stages: &[usize]| {
		let mut pos = pw.clone();
		for &st in stages {
			for &[k, a, b] in &t.morph[st] {
				let (k, a, b) = (k as usize, a as usize, b as usize);
				if let (Some(&pa), Some(&pb), true) = (pos.get(a), pos.get(b), k < pos.len()) {
					pos[k] = std::array::from_fn(|j| 0.5 * (pa[j] + pb[j]));
				}
			}
		}
		pos
	};
	let (mid, far) = (full(&[1]), full(&[0, 1]));
	pw.iter().zip(mid.iter().zip(&far)).map(|(p, (m, f))| [m[2] - p[2], f[2] - p[2]]).collect()
}

/// The scene's listed ground (scene_build.rs): the up-facing faces of the world meshes and of the near terrain whose texture the pack
/// lists (`Pack::ground`). Empty (and nearly free) when the pack lists nothing. [b109 S] Also what the snow layer leaves uncovered
/// (`Surface::keep`, keep_clear.rs): the other faces of the world meshes, the near terrain and the ties (`ties`: LOD 0, world space);
/// [b109 S2] and the shrubs (`shrubs`: world space; Siberius's ice plates are shrubs).
pub(crate) fn collect<'t>(meshes: &[Mesh], tfrags: &[terrain::TfragLods], ties: impl Iterator<Item = &'t Mesh>, shrubs: impl Iterator<Item = &'t Mesh>, textures: &HashMap<u32, Texture>) -> Surface {
	collect_rows(crate::pack::get().ground, meshes, tfrags, ties, shrubs, textures)
}

/// `collect` with the pack's ground table `rows` ([b111 K2] n3: unit tests feed their own).
fn collect_rows<'t>(rows: &[crate::ground_rows::GroundRow], meshes: &[Mesh], tfrags: &[terrain::TfragLods], ties: impl Iterator<Item = &'t Mesh>, shrubs: impl Iterator<Item = &'t Mesh>, textures: &HashMap<u32, Texture>) -> Surface {
	if rows.is_empty() {
		return Surface::default();
	}
	let mut kinds: HashMap<u32, Option<(GroundKind, [f32; 3])>> = HashMap::new();
	let mut acc = [[0.0f64; 4]; 3]; // [b103 W3] one per GroundKind (D2's Dirt = 2 indexed past [_; 2]: panic on Oozla / Barlow / Todano)
	let mut kind = |key: u32| -> Option<(GroundKind, [f32; 3])> {
		*kinds.entry(key).or_insert_with(|| {
			let t = textures.get(&key).filter(|t| !t.rgba.is_empty() && t.w.checked_mul(t.h) == Some(t.rgba.len()))?;
			let k = kind_of(rows, metalfx::texture_hash(t))?;
			let a = &mut acc[k as usize];
			let mut m = [0.0f64; 3];
			for p in &t.rgba {
				(m[0], m[1], m[2]) = (m[0] + p[0] as f64, m[1] + p[1] as f64, m[2] + p[2] as f64);
			}
			(a[0], a[1], a[2]) = (a[0] + m[0], a[1] + m[1], a[2] + m[2]);
			a[3] += t.rgba.len() as f64;
			let n = t.rgba.len() as f64 * 255.0;
			Some((k, [(m[0] / n) as f32, (m[1] / n) as f32, (m[2] / n) as f32]))
		})
	};
	let mut s = Surface::default();
	// Per mesh: the key mask, and for terrain the lit colours (PS2 bytes, 128 = the texture as is) of its position records and the
	// material record per face (the scene's slot key carries it, scene_ctx.rs `terrain_face_keys`).
	// [b104 KN2] per terrain fragment the height change of every position record at the full mid / far shape (`lod_dz`).
	let lods: Vec<Vec<[f32; 2]>> = tfrags.iter().map(lod_dz).collect();
	let sets = meshes.iter().map(|m| (m, crate::mobies::KEY_MASK, None)).chain(tfrags.iter().zip(&lods).map(|(t, h)| (&t.near, 0xff, Some((&t.vert_pos, &t.lit.colours, (&t.face_mat[2], &t.materials), (h, t.cull.force_far))))));
	// [b109 S] The faces that are not snow (unlisted, or listed sand / dirt): the snow layer's keep candidates, with their slot key.
	let mut others: Vec<([[f32; 3]; 3], u32)> = Vec::new();
	// [b110 K] M1: R&C1's `meshes` are its placed mobies at their load pose: no keep faces (RAC_SNOW_LOG counts what they were).
	let mut mobies: Vec<[[f32; 3]; 3]> = Vec::new();
	for (m, mask, lit) in sets {
		let moby = is_moby(m);
		for (fi, &(key, f)) in m.faces.iter().enumerate() {
			// [b111 K2] n2: a placed moby's texture is never looked up (its faces are no listed ground, below, and its texels
			// stay out of the kind's mean colour).
			let listed = if moby { None } else { kind(key & mask) };
			let [Some(a), Some(b), Some(c)] = f.map(|i| m.positions.get(i as usize).copied()) else { continue };
			let p = [a, b, c];
			if listed.is_none_or(|(k, _)| k != GroundKind::Snow) && surface::up_facing(&p) {
				if !moby {
					others.push((p, key & mask));
				} else if log() >= 1 {
					mobies.push(p);
				}
			}
			// [b111 K2] n2: so a placed moby with a listed texture (a crate with a snowy top, a sand-coloured pickup) no longer
			// carries the layer, prints and craters at its load pose for the whole level (`listed` is None for it).
			let Some((k, tex)) = listed else { continue };
			if surface::up_facing(&p) {
				let light = match lit {
					Some((vp, cols, _, _)) => surface::vertex_light(&f.map(|i| vp.get(i as usize).and_then(|&q| cols.get(q as usize)).map(|c| c.map(|x| x / 128.0))), 1.0),
					None => surface::vertex_light(&f.map(|i| m.colours.get(i as usize).copied()), 1.0), // [b93] build 90's light again: b91's /128 here made R&C2 snow chunks grey (tour 91 / 92 item 2); the Aridia wedge was the texture slot (b92 `terrain_slot`)
				};
				// [PC] D2e: the snow layer's copy of the ground's look (texture slot, coordinates, light per vertex, 1 = as is).
				let byte = |i: u32| match lit {
					Some((vp, cols, _, _)) => vp.get(i as usize).and_then(|&q| cols.get(q as usize)).copied(),
					None => m.colours.get(i as usize).copied(),
				};
				let lt = f.map(|i| byte(i).map_or([1.0; 3], |c| [0, 1, 2].map(|j| (c[j] / 128.0).clamp(0.0, 2.0))));
				let uv = f.map(|i| m.uvs.get(i as usize).copied().unwrap_or([0.0; 2]));
				let slot = match lit {
					Some((_, _, (mats, recs), _)) => terrain_slot(key, mats.get(fi).and_then(|&m| recs.get(m as usize)).map_or(0, |r| r.wrap)),
					None => key & crate::mobies::SLOT_MASK,
				};
				let lod = match lit {
					Some((vp, _, _, (h, far))) => (f.map(|i| vp.get(i as usize).and_then(|&q| h.get(q as usize)).copied().unwrap_or([0.0; 2])), far),
					None => ([[0.0; 2]; 3], false),
				};
				s.push(Tri { p, kind: k, col: [tex[0] * light[0], tex[1] * light[1], tex[2] * light[2]], uv, lt, tex: slot, lod });
			}
		}
	}
	for (k, a) in acc.iter().enumerate() {
		if a[3] > 0.0 {
			s.colour[k] = [(a[0] / a[3] / 255.0) as f32, (a[1] / a[3] / 255.0) as f32, (a[2] / a[3] / 255.0) as f32];
		}
	}
	static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
	s.id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
	s.keep = std::sync::Arc::new(keep_of(&s, &others, &mobies, ties, shrubs, textures));
	if log() >= 1 {
		let n = |k: GroundKind| s.tris.iter().filter(|t| t.kind == k).count();
		let listed = kinds.values().filter(|k| k.is_some()).count();
		eprintln!("snow: {} snow + {} sand ground triangles (+ {} dirt), {listed} listed textures, colours {:?}", n(GroundKind::Snow), n(GroundKind::Sand), n(GroundKind::Dirt), s.colour);
		let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
		for p in s.tris.iter().flat_map(|t| t.p.iter()) {
			for k in 0..3 {
				(lo[k], hi[k]) = (lo[k].min(p[k]), hi[k].max(p[k]));
			}
		}
		let (mut cl, mut ch) = ([f32::MAX; 3], [f32::MIN; 3]);
		for t in &s.tris {
			for k in 0..3 {
				(cl[k], ch[k]) = (cl[k].min(t.col[k]), ch[k].max(t.col[k]));
			}
		}
		eprintln!("snow: lit ground colours {cl:?} .. {ch:?}, {} vertex colours in the first mesh", meshes.first().map_or(0, |m| m.colours.len()));
		eprintln!("snow: bounds {lo:?} .. {hi:?}");
	}
	s
}

/// [b110 K] M1: whether `m` is a placed moby (R&C1 `moby_{i}`, `LitKind::Moby`): it stands at its load pose and may move, break or
/// leave, so it gives the snow layer no keep face (ground_src.rs `track` clears the layer round the ones that stand still).
fn is_moby(m: &Mesh) -> bool {
	m.lit.as_ref().is_some_and(|l| l.kind == crate::mesh::LitKind::Moby)
}

/// [b109 S] `Surface::keep` of `s`: the non-snow faces in `others` (near terrain + world meshes) and every up-facing tie face that lie
/// on / just over its listed snow (keep_clear.rs). Nothing without listed snow. RAC_SNOW_LOG=1: the counts per source and the kept
/// terrain / world faces per texture identity. [b109 S2] Also the shrubs' faces (Siberius's blue ice plates and the snow banks are
/// shrubs, [C] RAC_DRAWSKIP=shrub); dev A/B without a rebuild: `RAC_TUNE=snow_keep_ties=0` / `snow_keep_shrubs=0` leave a source out.
/// [b110 K] Faces are taken up to the deepest snow option (`DEPTH_CM`) and cleared within the depth in force (m5); `mobies` (only
/// filled with RAC_SNOW_LOG) are the placed-moby faces left out (M1); RAC_SNOW_LOG=1 also logs this function's time and thread (n2).
fn keep_of<'t>(s: &Surface, others: &[([[f32; 3]; 3], u32)], mobies: &[[[f32; 3]; 3]], ties: impl Iterator<Item = &'t Mesh>, shrubs: impl Iterator<Item = &'t Mesh>, textures: &HashMap<u32, Texture>) -> keep_clear::Keep {
	if !s.tris.iter().any(|t| t.kind == GroundKind::Snow) {
		return keep_clear::Keep::default();
	}
	let t0 = std::time::Instant::now();
	let live = crate::ground_tune::get().snow_depth_m() + keep_clear::OVER;
	let reach = crate::ground_tune::DEPTH_CM.1 as f32 / 100.0 + keep_clear::OVER;
	let mut k = keep_clear::Keep::new(live, reach);
	k.add(s, others.iter().map(|o| o.0));
	let terrain = k.len();
	let at = |t: std::time::Instant| t.elapsed().as_secs_f32() * 1000.0;
	let (ms_terrain, t1) = (at(t0), std::time::Instant::now());
	// [b112 K3b] m3: where the snow is, so pieces nowhere near it are skipped before their faces are read.
	let occ = keep_clear::SnowOcc::new(s);
	let (ms_occ, t2) = (at(t1), std::time::Instant::now());
	// [b109 S3] Shrubs and ties through `keep_clear::pick` (flat covering faces; a shrub only as a whole low plate).
	let mut pk = Picker { textures, cover: HashMap::new(), faces: Vec::new(), out: Vec::new(), near: HashMap::new(), shown: 0, bottoms: 0, weld: keep_clear::Welded::default(), occ, pieces: 0, skipped: 0 };
	let n_ties = if crate::devtune::f32("snow_keep_ties", 1.0) != 0.0 { ties.enumerate().map(|(i, m)| pk.add(&mut k, s, m, false, Some(i))).sum::<usize>() } else { 0 };
	let (ms_ties, t3) = (at(t2), std::time::Instant::now());
	let n_shrubs = if crate::devtune::f32("snow_keep_shrubs", 1.0) != 0.0 { shrubs.map(|m| pk.add(&mut k, s, m, true, None)).sum::<usize>() } else { 0 };
	let ms_shrubs = at(t3);
	let ms = at(t0);
	if log() >= 1 {
		let mut v: Vec<_> = pk.near.iter().collect();
		v.sort_by_key(|e| format!("{:?}", e.0));
		eprintln!("snow: keep pick of the shrubs / ties near the snow: {v:?}");
		let n_moby = mobies.iter().filter(|p| keep_clear::Keep::keeps(s, live, p)).count();
		eprintln!("snow: keep set built in {ms:.1} ms on thread {:?} (terrain / world {ms_terrain:.1} ms, snow cells {ms_occ:.1} ms, ties {ms_ties:.1} ms, shrubs {ms_shrubs:.1} ms; {} of {} tie / shrub pieces skipped, nowhere near the snow); left out {n_moby} placed-moby faces over the snow (of {}), {} bottom faces of closed pieces", std::thread::current().name().unwrap_or("?"), pk.skipped, pk.pieces, mobies.len(), pk.bottoms);
	}
	if log() >= 1 {
		let mut by_tex: HashMap<u32, usize> = HashMap::new();
		for (_, key) in others.iter().filter(|o| keep_clear::Keep::keeps(s, reach, &o.0)) {
			*by_tex.entry(*key).or_default() += 1;
		}
		eprintln!("snow: keep {} faces over the snow (reach {reach:.2} m): {terrain} terrain / world, {n_ties} ties, {n_shrubs} shrubs", k.len());
		let mut v: Vec<_> = by_tex.into_iter().collect();
		v.sort_by_key(|e| std::cmp::Reverse(e.1));
		for (key, n) in v.iter().take(12) {
			let h = textures.get(key).filter(|t| !t.rgba.is_empty()).map_or(0, metalfx::texture_hash);
			eprintln!("snow: keep  {n} faces of texture {h:#018x} (key {key:#x})");
		}
	}
	k
}

/// [b109 S3] `keep_of`'s pass over the shrubs / ties: per texture whether it covers (`keep_clear::clear_share`, cached), buffers
/// reused per piece; RAC_SNOW_LOG=1: the pick per piece near the snow and the first pieces' shape.
struct Picker<'a> {
	textures: &'a HashMap<u32, Texture>,
	cover: HashMap<u32, f32>,
	faces: Vec<([[f32; 3]; 3], bool)>,
	out: Vec<[[f32; 3]; 3]>,
	near: HashMap<(&'static str, keep_clear::Pick), usize>,
	shown: usize,
	/// [b110 K] m4: picked faces left out as the bottom of a closed piece.
	bottoms: usize,
	/// [b111 K2] m1: the current piece's welded parts (`keep_clear::closed_under`), buffers reused per piece.
	weld: keep_clear::Welded,
	/// [b112 K3b] m3: where the listed snow is; the pieces seen and those skipped by it (RAC_SNOW_LOG).
	occ: keep_clear::SnowOcc,
	pieces: usize,
	skipped: usize,
}

impl Picker<'_> {
	/// Adds `m`'s picked faces to `k` (`tie`: its tie index, [b110 K] m5); how many it kept.
	fn add(&mut self, k: &mut keep_clear::Keep, s: &Surface, m: &Mesh, shrub: bool, tie: Option<usize>) -> usize {
		// [b112 K3b] m3: a piece whose box meets no listed snow has no face `keeps` takes (`SnowOcc::may` is a superset): nothing
		// to read (and nothing for the RAC_SNOW_LOG counts, which only count pieces with such a face).
		self.pieces += 1;
		if !self.occ.may_points(&m.positions, k.reach) {
			self.skipped += 1;
			return 0;
		}
		self.faces.clear();
		let mut clear = 0.0f32;
		for &(key, f) in &m.faces {
			let [Some(a), Some(b), Some(c)] = f.map(|i| m.positions.get(i as usize).copied()) else { continue };
			let key = key & crate::mobies::KEY_MASK;
			let textures = self.textures;
			let share = *self.cover.entry(key).or_insert_with(|| textures.get(&key).filter(|t| !t.rgba.is_empty()).map_or(0.0, |t| keep_clear::clear_share(&t.rgba)));
			clear = clear.max(share);
			self.faces.push(([a, b, c], share < keep_clear::CLEAR_SHARE));
		}
		let pick = keep_clear::pick(&self.faces, shrub, &mut self.out);
		if log() >= 1 && self.faces.iter().any(|f| keep_clear::Keep::keeps(s, k.reach, &f.0)) {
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
		self.out.retain(|f| keep_clear::Keep::keeps(s, reach, f));
		let over = self.out.len();
		if over > 0 {
			self.weld.build(faces);
			let weld = &mut self.weld;
			self.out.retain(|f| !keep_clear::closed_under(f, faces, weld));
		}
		self.bottoms += over - self.out.len();
		k.add_kept(self.out.iter().copied(), tie)
	}
}

impl GroundFx {
	/// Starts over (a new scene, another field size, Off).
	fn reset(&mut self, n: Option<usize>) {
		let gpu = self.gpu.take();
		let (frames, fed) = (self.frames, self.fed);
		let (layer_gpu, tiles_gpu, burst_gpu) = (self.layer_gpu.take(), self.tiles_gpu.take(), self.burst_gpu.take());
		*self = GroundFx { field: n.map(Field::new), fresh: true, gpu, frames, fed, layer_gpu, tiles_gpu, burst_gpu, ..GroundFx::default() };
	}

	/// R&C1: called once per display frame with the game's frame counter; the fields that passed since the last call step the prints.
	pub(crate) fn frames(&mut self, surf: &Surface, frames: u32, hero: Option<[f32; 3]>) {
		if self.fed {
			return;
		}
		let n = match self.frames.replace(frames) {
			Some(l) if l == frames => return,
			Some(l) => frames.wrapping_sub(l).min(4),
			None => 1,
		};
		self.fields(surf, hero, n);
	}

	/// `fields` game fields passed (1 = one); the hero stands at `hero` (None = no hero: only the clock runs).
	pub(crate) fn fields(&mut self, surf: &Surface, hero: Option<[f32; 3]>, fields: u32) {
		let level = crate::snow_option::level();
		if level == 0 || surf.is_empty() {
			if self.field.is_some() {
				self.reset(None);
			}
			return;
		}
		let n = field::side(level);
		if surf.id != self.surface || self.field.as_ref().is_none_or(|f| f.n != n) {
			self.reset(Some(n));
			self.surface = surf.id;
			self.has_snow = surf.tris.iter().any(|t| t.kind == GroundKind::Snow);
		}
		let dt = crate::field::field_dt() * fields.clamp(1, 4) as f32;
		self.clock += dt;
		let mut prints = std::mem::take(&mut self.prints);
		prints.clear();
		let tune = crate::ground_tune::get();
		if let Some(h) = hero {
			let mut ev = std::mem::take(&mut self.events);
			ev.clear();
			// [b97] the hero's prints are stamped everywhere, also inside a shown crater (drawn on its floor, gpu.rs `crater_decal`); the list keeps him grounded in the bowl. [b94] n1: borrowed, no new Vec per field
			let test = if self.facts.craters.is_empty() { deform::test_crater() } else { None };
			let shown: &[crate::ground_crater::Crater] = match &test {
				Some(t) => std::slice::from_ref(t),
				None => &self.facts.craters[..self.facts.craters.len().min(crate::ground_crater::MAX_VISUAL)],
			};
			self.steps.field_craters(h, dt, |p| surf.under(p), shown, &mut ev);
			for e in &ev {
				match e {
					Event::Print(p) => {
						self.press(p);
						prints.push(*p);
					}
					Event::Puff { at, kind, .. } if tune.puffs => {
						let col = surf.under_tri([at[0], at[1], at[2] + 0.1]).map_or([0.6; 3], |(t, _)| burst::ground_colour(&t.col, &t.lt));
						// [b89] snow powder leaves the layer's top around the leg, not the buried ground under it.
						let mut e = *e;
						if let (Event::Puff { at, .. }, GroundKind::Snow, true) = (&mut e, kind, self.has_snow) {
							at[2] += 0.6 * tune.snow_depth_m();
						}
						self.puffs.spawn(&e, PUFF_CAP[level as usize], col);
					}
					Event::Puff { .. } => {}
				}
			}
			self.events = ev;
		}
		self.deform(surf, hero, dt, &prints);
		self.spawn_bursts(surf, level);
		self.prints = prints;
		if log() >= 2 && (self.clock * 10.0) as u32 % 6 == 0 {
			eprintln!("snow: clock {:.2} hero {:?} under {:?} tiles {} puffs {} bursts {}", self.clock, hero, hero.map(|h| surf.under(h)), self.tiles.len(), self.puffs.list.len(), self.bursts.list.len());
		}
		let (clock, before) = (self.clock, self.tiles.len());
		self.tiles.retain(|_, (t, k)| clock - *t < field::lifetime(*k));
		self.remesh |= self.tiles.len() != before;
	}

	/// Stamps print `p` and keeps the tiles it touches in the decal mesh.
	fn press(&mut self, p: &Print) {
		let Some(f) = self.field.as_mut() else { return };
		f.stamp(p, self.clock);
		const REACH: f32 = 0.25;
		let (lo, hi) = (surface::tile(p.at[0] - REACH, p.at[1] - REACH), surface::tile(p.at[0] + REACH, p.at[1] + REACH));
		for ty in lo.1..=hi.1 {
			for tx in lo.0..=hi.0 {
				self.remesh |= self.tiles.insert((tx, ty), (self.clock, p.kind)).is_none();
			}
		}
		while self.tiles.len() > MAX_TILES {
			let Some(old) = self.tiles.iter().min_by(|a, b| a.1 .0.total_cmp(&b.1 .0)).map(|(k, _)| *k) else { break };
			self.tiles.remove(&old);
		}
	}
}

/// `RAC_SNOW_LOG` read once: 0 unset, 1 the listed ground of every scene, 2 also the per-field debug lines (dev).
pub(crate) fn log() -> u8 {
	static L: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
	*L.get_or_init(|| std::env::var("RAC_SNOW_LOG").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(0))
}

/// The decal mesh: every listed triangle of the tiles in `tiles` once, as (x, y, z, kind) vertices (kind 0 snow, 1 sand, 2 dirt: `GroundKind` order; the shaders take > 0.5 as sand).
pub(crate) fn mesh<'a>(surf: &Surface, tiles: impl Iterator<Item = &'a (i32, i32)>) -> Vec<[f32; 4]> {
	let mut seen = HashSet::new();
	let mut v = Vec::new();
	for t in tiles {
		for &i in surf.tris_in(*t) {
			if seen.insert(i) {
				let tri = &surf.tris[i as usize];
				let k = tri.kind as u32 as f32;
				v.extend(tri.p.iter().map(|p| [p[0], p[1], p[2], k]));
			}
		}
	}
	v
}

impl Gpu {
	/// [PC] Snow & sand: the game's field counter is `field`, the hero stands at `hero`. R&C2's host calls it with every drawn frame,
	/// also the smoothed ones between two fields: only a new counter steps the prints (as `frames`). R&C1 steps from `set_particles`.
	pub fn ground_field(&mut self, hero: Option<[f32; 3]>, field: u64) {
		if let Some(sc) = &self.scene {
			let mut fx = self.groundfx.borrow_mut();
			fx.fed = false;
			fx.frames(&sc.ground, field as u32, hero);
			fx.fed = true;
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::ground_rows::row;

	/// [b95] n1: `ground_feed`'s FEED is process-global: tests that run `fields` (it takes the feed) share this lock, and the feed is
	/// cleared when the guard drops (also after a failed assert).
	struct FeedGuard(#[allow(dead_code)] std::sync::MutexGuard<'static, ()>);
	impl Drop for FeedGuard {
		fn drop(&mut self) {
			crate::ground_feed::clear();
		}
	}
	fn feed_guard() -> FeedGuard {
		let g = crate::ground_feed::test_lock();
		crate::ground_feed::clear();
		FeedGuard(g)
	}

	fn flat_snow() -> Surface {
		let rows = [row(1, GroundKind::Snow)];
		let p = vec![[-10.0, -10.0, 0.0], [10.0, -10.0, 0.0], [10.0, 10.0, 0.0], [-10.0, 10.0, 0.0]];
		let mut s = Surface::build(&rows, &p, [(Some(1), [0, 1, 2]), (Some(1), [0, 2, 3])].into_iter());
		s.id = 7;
		s
	}

	#[test]
	fn placed_moby_faces_give_no_keep_face_and_no_listed_ground_b111_k2() {
		// [b111 K2] n3: RV110 M1 (moby faces stay out of the keep set) and n2 (nor become listed ground), through `collect_rows`.
		let tex = |c: u8| Texture { w: 1, h: 1, rgba: vec![[c, c, c, 255]] };
		let textures: HashMap<u32, Texture> = [(1, tex(220)), (2, tex(90))].into_iter().collect();
		let rows = [row(metalfx::texture_hash(&textures[&1]), GroundKind::Snow)];
		let quad = |key: u32, x0: f32, x1: f32, z: f32, moby: bool| {
			let mut m = Mesh::new(String::new());
			m.positions = vec![[x0, 0.0, z], [x1, 0.0, z], [x1, 8.0, z], [x0, 8.0, z]];
			m.faces = vec![(key, [0, 1, 2]), (key, [0, 2, 3])];
			if moby {
				m.lit = Some(crate::mesh::Lit { kind: crate::mesh::LitKind::Moby, sphere: [0.0; 4], origin: [0.0; 3], cap: 255.0, normals: Vec::new(), raw: Vec::new() });
			}
			m
		};
		let meshes = [
			quad(1, 0.0, 8.0, 10.0, false),  // the snow ground (listed)
			quad(2, 2.0, 3.0, 10.08, false), // a world rock plate on it: kept
			quad(2, 5.0, 6.0, 10.08, true),  // a moby plate on it: no keep face (M1)
			quad(1, 20.0, 22.0, 10.0, true), // a moby with the listed snow texture: no ground (n2)
		];
		let s = collect_rows(&rows, &meshes, &[], std::iter::empty(), std::iter::empty(), &textures);
		assert_eq!(s.tris.len(), 2, "only the ground's two faces are listed");
		assert!(s.tris.iter().all(|t| t.p.iter().all(|v| v[0] <= 8.0)), "nothing of the moby at x 20..22");
		assert_eq!(s.keep.len(), 2, "the world plate's two faces, none of the moby's");
		assert_eq!(s.keep.factor([2.5, 4.0, 10.0]), 0.0, "under the world plate: no layer");
		assert_eq!(s.keep.factor([5.5, 4.0, 10.0]), 1.0, "under the moby plate: the layer stays");
		// The same moby plate as a world mesh is kept (the test is not empty for another reason).
		let plain = [quad(1, 0.0, 8.0, 10.0, false), quad(2, 5.0, 6.0, 10.08, false)];
		assert_eq!(collect_rows(&rows, &plain, &[], std::iter::empty(), std::iter::empty(), &textures).keep.len(), 2);
	}

	#[test]
	fn a_terrain_face_takes_the_worlds_slot() {
		let w = crate::shrubs::WRAP_SHIFT;
		assert_eq!(terrain_slot(5 | 3 << 8, 2), 5 | 2 << w, "material index dropped, the record's wrap in");
		assert_eq!(terrain_slot(0x2a, 0), 0x2a, "REPEAT = the bare texture index");
	}

	#[test]
	fn a_published_crater_keeps_the_heros_sand_prints_through_fields() {
		let _feed = feed_guard();
		// [b94] n3: the wiring of `fields` -> `field_craters` (a `field` with no list would pass the steps tests).
		crate::snow_option::set(3);
		let rows = [row(1, GroundKind::Sand)];
		let p = vec![[-10.0, -10.0, 0.0], [10.0, -10.0, 0.0], [10.0, 10.0, 0.0], [-10.0, 10.0, 0.0]];
		let mut s = Surface::build(&rows, &p, [(Some(1), [0, 1, 2]), (Some(1), [0, 2, 3])].into_iter());
		s.id = 9;
		let mut g = GroundFx::default();
		g.fields(&s, Some([-9.0, 0.0, 0.0]), 1);
		let c = crate::ground_crater::Crater::sized([0.0, 0.0, 0.0], 1.6, 0.4).unwrap();
		crate::ground_feed::publish(crate::ground_feed::Facts { craters: vec![c], ..Default::default() });
		let (mut seen, mut inside) = (0, false);
		for k in 0..300 {
			g.fields(&s, Some([-5.0 + 0.04 * k as f32, 0.0, 0.0]), 1);
			for p in &g.prints {
				seen += 1;
				inside |= ((p.at[0]).powi(2) + p.at[1].powi(2)).sqrt() < 1.6;
			}
		}
		assert!(seen > 0 && inside, "prints outside it and, [b96] D, inside it (drawn on the crater floor)");
		crate::ground_feed::clear();
	}

	#[test]
	fn walking_on_listed_ground_leaves_prints_in_tiles_and_a_mesh() {
		let _feed = feed_guard();
		crate::snow_option::set(3);
		let s = flat_snow();
		let mut g = GroundFx::default();
		for k in 0..100 {
			g.fields(&s, Some([-5.0 + 0.05 * k as f32, 0.0, 0.0]), 1);
		}
		assert!(g.field.as_ref().is_some_and(|f| f.n == 1024), "High = 1024 texels");
		assert!(!g.tiles.is_empty() && g.remesh, "prints mark their tiles");
		let m = mesh(&s, g.tiles.keys());
		assert_eq!(m.len(), 6, "the two triangles once each, however many tiles hold them");
		assert!(m.iter().all(|v| v[3] == 0.0), "snow");
		assert!(!g.puffs.list.is_empty(), "steps kick up powder");
	}

	#[test]
	fn a_new_scene_starts_over_and_old_tiles_expire() {
		let _feed = feed_guard();
		crate::snow_option::set(3);
		let s = flat_snow();
		let mut g = GroundFx::default();
		for k in 0..40 {
			g.fields(&s, Some([0.05 * k as f32, 0.0, 0.0]), 1);
		}
		assert!(!g.tiles.is_empty());
		// 61 s of standing still: the snow prints are gone and so are their tiles.
		for _ in 0..(61.0 / crate::field::field_dt()) as usize {
			g.fields(&s, Some([2.0, 0.0, 0.0]), 1);
		}
		assert!(g.tiles.is_empty(), "expired");
		let mut s2 = flat_snow();
		s2.id = 8;
		g.fields(&s2, Some([2.0, 0.0, 0.0]), 1);
		assert!(g.fresh && g.clock < 0.1, "a new scene: a fresh field and clock");
	}

	#[test]
	fn r_c1_frames_step_once_per_new_frame() {
		let _feed = feed_guard();
		crate::snow_option::set(3);
		let s = flat_snow();
		let mut g = GroundFx::default();
		g.frames(&s, 10, Some([0.0; 3]));
		let c = g.clock;
		g.frames(&s, 10, Some([0.0; 3]));
		assert_eq!(g.clock, c, "the same frame again: nothing");
		g.frames(&s, 12, Some([0.0; 3]));
		assert!((g.clock - c - 2.0 * crate::field::field_dt()).abs() < 1e-6, "two fields");
	}
}
