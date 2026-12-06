//! [PC] Vegetation census for the disc tests (rac1/engine_tests/veg_census.rs; b85 F, rac-rs#123): which ties and shrubs of a level
//! get leaf clusters (`tree_spots`) and which terrain textures get blades (`spots`), with the measures the rules read. The R&C2
//! terrain census is `plain::plain_census`.

use super::*;

/// One texture of a mesh as the leaf rule sees it.
pub struct TexLook {
	/// The face key (`key & 0xffff`).
	pub key: u32,
	/// Its surface on the mesh (m2).
	pub area: f32,
	pub size: (usize, usize),
	/// `tex_stats`: grass share, cut-out share, mean opaque colour (bytes).
	pub grass: f32,
	pub cut: f32,
	pub mean: [f32; 3],
	/// `foliage_tex` (0 none, 1 grass-green, 2 autumn) and `foliage_kind` with the R&C1 rule (`strict`).
	pub kind: u8,
	pub kind_strict: u8,
	/// `cover::detail`: mean neighbour step, share of flat 8 x 8 blocks, interior line peak.
	pub detail: (f32, f32, f32),
	/// `cover::grain`: step 4 texels apart against the neighbour step, direction ratio.
	pub grain: (f32, f32),
}

/// One tie or shrub that gets leaf clusters under the old rule or the R&C1 rule.
pub struct LeafCensus {
	pub tie: bool,
	pub index: usize,
	pub lo: [f32; 3],
	pub hi: [f32; 3],
	/// Leaf clusters at Lush: the old rule (`strict` false) and the R&C1 rule.
	pub spots: usize,
	pub spots_strict: usize,
	/// Its textures with a foliage kind under the old rule, largest first.
	pub tex: Vec<TexLook>,
}

fn look(img: &Texture, key: u32, area: f32) -> TexLook {
	let (g, cut, mean) = tex_stats(img);
	TexLook { key, area, size: (img.w, img.h), grass: g, cut, mean, kind: foliage_tex(img), kind_strict: foliage_kind(img, true), detail: cover::detail(img), grain: cover::grain(img) }
}

fn row<'t>(tie: bool, index: usize, m: &Mesh, img_of: &dyn Fn(u32) -> Option<&'t Texture>, spots: usize, spots_strict: usize) -> LeafCensus {
	let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
	for p in &m.positions {
		for k in 0..3 {
			lo[k] = lo[k].min(p[k]);
			hi[k] = hi[k].max(p[k]);
		}
	}
	let mut by: HashMap<u32, f32> = HashMap::new();
	for &(key, f) in &m.faces {
		let q = f.map(|i| m.positions[i as usize]);
		let nn = cross3(std::array::from_fn(|k| q[1][k] - q[0][k]), std::array::from_fn(|k| q[2][k] - q[0][k]));
		*by.entry(key).or_insert(0.0) += 0.5 * (nn[0] * nn[0] + nn[1] * nn[1] + nn[2] * nn[2]).sqrt();
	}
	let mut tex: Vec<TexLook> = by.into_iter().filter_map(|(k, a)| img_of(k).filter(|i| foliage_tex(i) > 0).map(|i| look(i, k & 0xffff, a))).collect();
	tex.sort_by(|a, b| b.area.total_cmp(&a.area));
	LeafCensus { tie, index, lo, hi, spots, spots_strict, tex }
}

/// The leaf census of a level (`tree_spots` at Lush, per tie and shrub, old rule against the R&C1 rule): every mesh that gets
/// clusters under either.
pub fn leaf_census(world: &World, tie_set: &[ties::LitTie], shrub_set: &[shrubs::ShrubInstance], textures: &HashMap<u32, Texture>, tie_chains: &[Option<Vec<Texture>>], shrub_chains: &[Option<Vec<Texture>>], level: usize) -> Vec<LeafCensus> {
	let owned = TfOwned::plain(&[], (0, 0));
	let scene = owned.view();
	let ttex = tie_grass(tie_set, textures, tie_chains);
	let blocks = cover::tie_blocks(level, tie_set, &ttex);
	let slabs = cover::slab_boxes(&blocks, tie_set);
	let cover = Cover { tf: cover_grid(&scene), sh: shrub_grid(shrub_set), shrubs: shrub_set, stex: textures, schains: shrub_chains, tg: tie_grid(tie_set, &ttex), ties: tie_set, blocks, slabs, swamp: cover::is_swamp(level), ttex };
	let per = LEAF_M2[1];
	let n = |v: Option<Vec<LeafSpot>>| v.map_or(0, |v| v.len());
	let kinds = LeafKinds::default();
	let mut out = Vec::new();
	for ii in 0..tie_set.len() {
		let (a, b) = (n(tie_leaves(&cover, world, textures, tie_chains, per, ii, false, &kinds)), n(tie_leaves(&cover, world, textures, tie_chains, per, ii, true, &kinds)));
		if a + b > 0 {
			out.push(row(true, ii, &tie_set[ii].lods[0], &|k| tie_img(textures, tie_chains, k), a, b));
		}
	}
	for si in 0..shrub_set.len() {
		let (a, b) = (n(shrub_leaves(&cover, per, si, false, &kinds)), n(shrub_leaves(&cover, per, si, true, &kinds)));
		if a + b > 0 {
			let img_of = |key: u32| {
				let tk = key & crate::mobies::KEY_MASK & !shrubs::MATERIAL_BITS;
				shrub_chains.get((tk & 0xff) as usize).and_then(|c| c.as_ref()).and_then(|c| c.first()).or_else(|| textures.get(&tk))
			};
			out.push(row(false, si, &shrub_set[si].mesh, &img_of, a, b));
		}
	}
	out
}

/// The terrain blade census of a level with terrain fragments (R&C1: `terrain` = the fragments' near meshes with their baked
/// colours, `chains` the terrain mip chains): `plain::plain_census`'s rows on the R&C1 ground rule (`plain` false) or the R&C2 one.
pub fn terrain_census(world: &World, terrain: &[Mesh], chains: &[Option<Vec<Texture>>], textures: &HashMap<u32, Texture>, level: usize, on: u8, plain: bool) -> Vec<plain::GroundCensus> {
	plain::census_on(world, terrain, chains, textures, level, on, plain)
}
