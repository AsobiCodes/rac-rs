//! [PC] Vegetation planner (viewer/vegfx.rs): leaf clusters on tree crowns, terrain borders and grass blocks (`mesh_leaves`, `tree_spots`, `terrain_leaves`).
//! Moved out of vegfx.rs unchanged (pure move, b56 Q6); `pub(super)` so the planner and the other vegfx files reach them.

use super::*;

pub(super) fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
	[a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub(super) fn norm3(a: [f32; 3]) -> [f32; 3] {
	let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-9);
	a.map(|x| x / l)
}

/// A leaf cluster spot on a crown: point, outward normal, the crown's colour as drawn there (texel 0..1 x shade), its shade
/// luminance, randoms.
/// [b86 D] The foliage kind of a texture (`foliage_kind`), computed once per texture and rule instead of once per tie instance
/// (the texture scans were repeated for every instance at level load). Keyed by the texture's address: the maps outlive the call.
#[derive(Default)]
pub(super) struct LeafKinds(std::sync::Mutex<HashMap<(usize, bool), u8>>);

impl LeafKinds {
	pub(super) fn of(&self, t: &Texture, strict: bool) -> u8 {
		let k = (t as *const Texture as usize, strict);
		if let Some(&v) = self.0.lock().ok().and_then(|m| m.get(&k).copied()).as_ref() {
			return v;
		}
		let v = foliage_kind(t, strict);
		if let Ok(mut m) = self.0.lock() {
			m.insert(k, v);
		}
		v
	}
}

pub(super) struct LeafSpot {
	pub(super) p: [f32; 3],
	pub(super) n: [f32; 3],
	pub(super) col: [f32; 3],
	pub(super) lum: f32,
	pub(super) r: [f32; 4],
	/// Cluster scale (1, or `SLOPE_LEAF` on grass-block slopes).
	pub(super) s: f32,
}

/// Leaf cluster points on one tree crown or bush (`tree_spots`), or None when `m` is not one: at least `TREE_LEAFY` (mostly
/// autumn crowns: `TREE_LEAFY_AUTUMN`) of its
/// surface leafy as drawn (texel x baked colour green in hue, opaque) and at least `TREE_M2` m2 of it. On its leafy faces,
/// `per_m2` points per m2 where the texel is leafy and opaque, the normal turned away from the leafy centre. `slopes`
/// (grass blocks on the ground): only the faces steeper than `SLOPE_NZ` (the leafy borders draping over ledges), no share
/// test, smaller clusters; the flat tops keep their grass.
pub(super) fn mesh_leaves<'t>(m: &Mesh, img_of: &dyn Fn(u32) -> Option<&'t Texture>, seed: u64, per_m2: f32, slopes: bool, strict: bool, kinds: &LeafKinds) -> Option<Vec<LeafSpot>> {
	let seen_at = |key: u32, ix: [usize; 3], w: [f32; 3]| -> Option<([f32; 4], [f32; 3])> {
		let img = img_of(key)?;
		let uv: [f32; 2] = std::array::from_fn(|j| (0..3).map(|v| m.uvs[ix[v]][j] * w[v]).sum());
		let shade: [f32; 3] = std::array::from_fn(|j| (0..3).map(|v| m.colours.get(ix[v]).map_or(128.0, |c| c[j]) / 128.0 * w[v]).sum::<f32>().max(0.0));
		let tx = texel3(img, uv[0], uv[1]);
		Some(([tx[0] * shade[0], tx[1] * shade[1], tx[2] * shade[2], tx[3]].map(|x| x.min(255.0)), shade))
	};
	let (mut total, mut green_a, mut autumn_a, mut cen) = (0.0f32, 0.0f32, 0.0f32, [0.0f32; 3]);
	let mut leafy_faces = Vec::new();
	let log_on = leaf_log() != 0;
	let mut by_tex: HashMap<u32, f32> = HashMap::new();
	let mut tex_g: HashMap<u32, u8> = HashMap::new();
	for (fi, &(key, f)) in m.faces.iter().enumerate() {
		let q = f.map(|i| m.positions[i as usize]);
		let nn = cross3(std::array::from_fn(|k| q[1][k] - q[0][k]), std::array::from_fn(|k| q[2][k] - q[0][k]));
		let a = 0.5 * (nn[0] * nn[0] + nn[1] * nn[1] + nn[2] * nn[2]).sqrt();
		if a < 1e-6 {
			continue;
		}
		total += a;
		if slopes && (nn[2] / (2.0 * a)).abs() >= SLOPE_NZ {
			continue;
		}
		let kind = *tex_g.entry(key).or_insert_with(|| img_of(key).map_or(0, |t| kinds.of(t, strict)));
		if kind > 0 && seen_at(key, f.map(|i| i as usize), [1.0 / 3.0; 3]).is_some_and(|(c, _)| foliage_seen(c, kind)) {
			green_a += a;
			if kind == 2 {
				autumn_a += a;
			}
			for k in 0..3 {
				cen[k] += (q[0][k] + q[1][k] + q[2][k]) / 3.0 * a;
			}
			leafy_faces.push((fi, a));
			if log_on {
				*by_tex.entry(key & 0xffff).or_insert(0.0) += a;
			}
		}
	}
	if leaf_log() != 0 && green_a >= TREE_M2 {
		let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
		for p in &m.positions {
			for k in 0..3 {
				lo[k] = lo[k].min(p[k]);
				hi[k] = hi[k].max(p[k]);
			}
		}
		let mut tx: Vec<(u32, f32)> = by_tex.into_iter().collect();
		tx.sort_by(|a, b| b.1.total_cmp(&a.1));
		let tl: Vec<String> = tx.iter().take(3).map(|&(k, a)| {
			let st = img_of(k).map(tex_stats).map_or("-".into(), |(g, c, mn)| format!("g{g:.2} c{c:.2} m{:.0},{:.0},{:.0}", mn[0], mn[1], mn[2]));
			format!("{k:#x}:{a:.0}:{st}")
		}).collect();
		eprintln!("veg: leafcand {seed} leafy {green_a:.0}/{total:.0} x {:.1} {:.1} y {:.1} {:.1} z {:.1} {:.1} tex {}", lo[0], hi[0], lo[1], hi[1], lo[2], hi[2], tl.join(" "));
	}
	// Autumn crowns (Eudora's mushroom trees 1093-1117: 53-57 %) sit on a thick bark trunk and root base.
	let share = if autumn_a * 2.0 >= green_a { TREE_LEAFY_AUTUMN } else { TREE_LEAFY };
	if green_a < TREE_M2 || (!slopes && green_a < share * total) {
		return None;
	}
	let (per_m2, scale) = if slopes { (per_m2 * 1.5, SLOPE_LEAF) } else { (per_m2, 1.0) };
	let cen = cen.map(|x| x / green_a);
	let mut out = Vec::new();
	for (fi, a) in leafy_faces {
		let (key, f) = m.faces[fi];
		let q = f.map(|i| m.positions[i as usize]);
		let mut n = norm3(cross3(std::array::from_fn(|k| q[1][k] - q[0][k]), std::array::from_fn(|k| q[2][k] - q[0][k])));
		let fc: [f32; 3] = std::array::from_fn(|k| (q[0][k] + q[1][k] + q[2][k]) / 3.0);
		if (0..3).map(|k| n[k] * (fc[k] - cen[k])).sum::<f32>() < 0.0 {
			n = n.map(|x| -x);
		}
		let want = a * per_m2;
		let mut rng = Rng::new(seed << 24 | fi as u64, 11);
		let mut k = want.floor() as usize;
		if rng.next() < want.fract() {
			k += 1;
		}
		for _ in 0..k {
			let (r1, r2) = (rng.next(), rng.next());
			let rs: [f32; 4] = std::array::from_fn(|_| rng.next());
			let sq = r1.sqrt();
			let w = [1.0 - sq, sq * (1.0 - r2), sq * r2];
			let Some((seen, shade)) = seen_at(key, f.map(|i| i as usize), w) else { continue };
			let kind = tex_g.get(&key).copied().unwrap_or(0);
			if !foliage_seen(seen, kind) {
				continue;
			}
			let p: [f32; 3] = std::array::from_fn(|j| q[0][j] * w[0] + q[1][j] * w[1] + q[2][j] * w[2]);
			out.push(LeafSpot { p, n, col: [seen[0], seen[1], seen[2]].map(|x| x / 255.0), lum: lum(shade).max(0.05), r: rs, s: scale });
		}
	}
	Some(out)
}

/// Leaf cluster points on the tree crowns and bushes (`mesh_leaves`): the ties and the shrubs, with the textures as drawn
/// (the authored chain's top level). A grass block (`Cover::blocks`) counts only when it floats at least `CROWN_UP` m over
/// the floor round its middle (3 of 4 probes; a floor must be found: a pillar's sunk foot starts the probe under the ground): Eudora's
/// round crowns are flat-topped leafy ties on a trunk, stacked about 1.2 m apart; its rock pillars stand on the ground. Also the number of ties and shrubs that got leaves.
pub(super) fn tree_spots(cover: &Cover, world: &World, textures: &HashMap<u32, Texture>, tie_chains: &[Option<Vec<Texture>>], per_m2: f32, strict: bool) -> (Vec<LeafSpot>, usize, usize) {
	let tie_img = |key: u32| tie_img(textures, tie_chains, key);
	if leaf_log() == 2 {
		for (ii, t) in cover.ties.iter().enumerate() {
			let m = &t.lods[0];
			let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
			for p in &m.positions {
				for k in 0..3 {
					lo[k] = lo[k].min(p[k]);
					hi[k] = hi[k].max(p[k]);
				}
			}
			let mut by: HashMap<u32, (f32, [f32; 3])> = HashMap::new();
			for &(key, f) in &m.faces {
				let q = f.map(|i| m.positions[i as usize]);
				let nn = cross3(std::array::from_fn(|k| q[1][k] - q[0][k]), std::array::from_fn(|k| q[2][k] - q[0][k]));
				let a = 0.5 * (nn[0] * nn[0] + nn[1] * nn[1] + nn[2] * nn[2]).sqrt();
				let e = by.entry(key & 0xffff).or_insert((0.0, [0.0; 3]));
				e.0 += a;
				for v in f {
					let c = m.colours.get(v as usize).copied().unwrap_or([128.0; 4]);
					for k in 0..3 {
						e.1[k] += c[k] * a / 3.0;
					}
				}
			}
			let mut tx: Vec<(u32, (f32, [f32; 3]))> = by.into_iter().collect();
			tx.sort_by(|a, b| b.1 .0.total_cmp(&a.1 .0));
			let tl: Vec<String> = tx.iter().take(3).map(|&(k, (a, c))| {
				let st = tie_img(k).map(tex_stats).map_or("-".into(), |(g, cu, mn)| format!("g{g:.2} c{cu:.2} m{:.0},{:.0},{:.0}", mn[0], mn[1], mn[2]));
				format!("{k:#x}:{a:.0}:{st}:v{:.0},{:.0},{:.0}", c[0] / a.max(1e-6), c[1] / a.max(1e-6), c[2] / a.max(1e-6))
			}).collect();
			eprintln!("veg: tie {ii} x {:.1} {:.1} y {:.1} {:.1} z {:.1} {:.1} tex {}", lo[0], hi[0], lo[1], hi[1], lo[2], hi[2], tl.join(" "));
		}
	}
	// A grass block on the ground (meadow block, terrace, ledge) gets small clusters on its leafy slopes only.
	let kinds = LeafKinds::default();
	let a: Vec<Vec<LeafSpot>> = (0..cover.ties.len()).into_par_iter().filter_map(|ii| tie_leaves(cover, world, textures, tie_chains, per_m2, ii, strict, &kinds)).collect();
	let b: Vec<Vec<LeafSpot>> = (0..cover.shrubs.len()).into_par_iter().filter_map(|si| shrub_leaves(cover, per_m2, si, strict, &kinds)).collect();
	let (nt, ns) = (a.len(), b.len());
	(a.into_iter().chain(b).flatten().collect(), nt, ns)
}

/// Whether a tie mesh floats at least `CROWN_UP` m over the floor round its middle (3 of 4 probes; `tree_spots`).
pub(super) fn floats(world: &World, m: &Mesh) -> bool {
	let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
	for p in &m.positions {
		for k in 0..3 {
			lo[k] = lo[k].min(p[k]);
			hi[k] = hi[k].max(p[k]);
		}
	}
	// Four probes round the middle (the middle itself is the trunk).
	let probe = |fx: f32, fy: f32| {
		let (x, y) = (lo[0] + (hi[0] - lo[0]) * fx, lo[1] + (hi[1] - lo[1]) * fy);
		world.line([x, y, lo[2] - 0.05], [x, y, lo[2] - 60.0], crate::physics::qmask::TWO_SIDED).is_some_and(|h| lo[2] - h.p[2] >= CROWN_UP)
	};
	[(0.2, 0.5), (0.8, 0.5), (0.5, 0.2), (0.5, 0.8)].iter().filter(|&&(fx, fy)| probe(fx, fy)).count() >= 3
}

/// A tie face's texture as drawn (the authored chain's top level, else the level's table).
pub(super) fn tie_img<'t>(textures: &'t HashMap<u32, Texture>, tie_chains: &'t [Option<Vec<Texture>>], key: u32) -> Option<&'t Texture> {
	let tk = key & crate::mobies::KEY_MASK;
	tie_chains.get((tk & 0xff) as usize).and_then(|c| c.as_ref()).and_then(|c| c.first()).or_else(|| textures.get(&tk))
}

/// The leaf clusters of tie `ii` (`mesh_leaves`): a grass block on the ground (meadow block, terrace, ledge) gets small clusters on
/// its leafy slopes only.
pub(super) fn tie_leaves(cover: &Cover, world: &World, textures: &HashMap<u32, Texture>, tie_chains: &[Option<Vec<Texture>>], per_m2: f32, ii: usize, strict: bool, kinds: &LeafKinds) -> Option<Vec<LeafSpot>> {
	let t = &cover.ties[ii];
	let slopes = cover.blocks.contains(&(ii as u32)) && !floats(world, &t.lods[0]);
	mesh_leaves(&t.lods[0], &|key| tie_img(textures, tie_chains, key), ii as u64, per_m2, slopes, strict, kinds)
}

/// The leaf clusters of shrub `si` (`mesh_leaves`).
pub(super) fn shrub_leaves(cover: &Cover, per_m2: f32, si: usize, strict: bool, kinds: &LeafKinds) -> Option<Vec<LeafSpot>> {
	let shrub_img = |key: u32| {
		let tk = key & crate::mobies::KEY_MASK & !shrubs::MATERIAL_BITS;
		cover.schains.get((tk & 0xff) as usize).and_then(|c| c.as_ref()).and_then(|c| c.first()).or_else(|| cover.stex.get(&tk))
	};
	mesh_leaves(&cover.shrubs[si].mesh, &shrub_img, (1 << 20) + si as u64, per_m2, false, strict, kinds)
}

/// Small leaf clusters (`SLOPE_LEAF`) on the grass-textured terrain where no grass can stand: faces steeper than
/// `COS_SLOPE` (the grassy hillsides and banks round the play area) and grass faces with no floor under them in the
/// collision (the hills out of bounds), leafy as drawn and not covered by another layer. User's Eudora screenshots
/// 2026-10-17: the big bare green hills at the map edges.
pub(super) fn terrain_leaves(scene: &TfView, textures: &HashMap<u32, &Texture>, grass: &HashMap<u32, f32>, cover: &Cover, world: &World, per_m2: f32) -> Vec<LeafSpot> {
	let per_m2 = per_m2 * 1.5;
	// Only a meadow-coloured grass texture (mean green over red and blue, not neon): Quartu's glowing green and teal panels
	// (3,175,1 / 20,142,121) and pale or olive rock (Eudora 152,161,145, Novalis 98,101,68) pass the blades' grass share but
	// would leaf whole walls.
	let meadow: std::collections::HashSet<u32> = grass
		.keys()
		.copied()
		.filter(|t| textures.get(t).is_some_and(|img| {
			let (g, _, [r, gg, b]) = tex_stats(img);
			g >= 0.5 && gg >= r * 1.15 && r >= gg * 0.3 && b <= gg * 0.7
		}))
		.collect();
	let r: Vec<Vec<LeafSpot>> = scene
		.set
		.par_iter()
		.enumerate()
		.map(|(ti, t)| {
			let mut out = Vec::new();
			let m = &t.near;
			for (fi, &(key, f)) in m.faces.iter().enumerate() {
				let tex = key & 0xff;
				if !meadow.contains(&tex) {
					continue;
				}
				let Some(img) = textures.get(&tex) else { continue };
				let q = f.map(|i| m.positions[i as usize]);
				let nn = cross3(std::array::from_fn(|k| q[1][k] - q[0][k]), std::array::from_fn(|k| q[2][k] - q[0][k]));
				let len = (nn[0] * nn[0] + nn[1] * nn[1] + nn[2] * nn[2]).sqrt();
				if len < 1e-6 {
					continue;
				}
				let steep = (nn[2] / len).abs() < COS_SLOPE;
				let s = if nn[2] < 0.0 { -1.0 } else { 1.0 };
				let n = nn.map(|x| x * s / len);
				let want = len * 0.5 * per_m2;
				let mut rng = Rng::new((ti as u64) << 24 | fi as u64, 23);
				let mut k = want.floor() as usize;
				if rng.next() < want.fract() {
					k += 1;
				}
				for _ in 0..k {
					let (r1, r2) = (rng.next(), rng.next());
					let rs: [f32; 4] = std::array::from_fn(|_| rng.next());
					let sq = r1.sqrt();
					let w = [1.0 - sq, sq * (1.0 - r2), sq * r2];
					let (seen, shade) = terrain_seen(scene, img, ti, f, w);
					if !foliage_seen(seen, 1) {
						continue;
					}
					let p: [f32; 3] = std::array::from_fn(|j| q[0][j] * w[0] + q[1][j] * w[1] + q[2][j] * w[2]);
					if covered(scene, textures, cover, (ti, fi), p, [seen[0], seen[1], seen[2]]) {
						continue;
					}
					// A flat grass face with a floor under it in the collision gets the grass blades instead.
					if !steep && world.line([p[0], p[1], p[2] + RAY_UP], [p[0], p[1], p[2] - RAY_DOWN], crate::physics::qmask::TWO_SIDED).is_some_and(|h| (h.p[2] - p[2]).abs() <= GROUND_TOL) {
						continue;
					}
					out.push(LeafSpot { p, n, col: [seen[0], seen[1], seen[2]].map(|x| x / 255.0), lum: lum(shade).max(0.05), r: rs, s: SLOPE_LEAF });
				}
			}
			out
		})
		.collect();
	r.into_iter().flatten().collect()
}
