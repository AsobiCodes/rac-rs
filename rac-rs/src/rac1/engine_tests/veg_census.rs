//! [b85 F] Vegetation census on the R&C1 disc (rac-rs#123: leaves on Orxon's glowing pipes, Umbris' bridge beams and pipes, green
//! glass; blades on metal). Per level: every tie / shrub that gets leaf clusters under the old rule or the R&C1 rule, with the
//! texture measures, and the terrain textures that get blades. RAC1_VEG_CENSUS=1 prints the tables (`cargo test veg_census --
//! --nocapture`, RAC1_VEG_LEVEL=n for one level, RAC1_VEG_DUMP=dir for a contact sheet of the leaf textures); the asserts run
//! whenever the disc is there.

use crate::level::{Level, TextureGroup};
use crate::physics::World;
use rac_engine::viewer::vegfx::census::{leaf_census, terrain_census, LeafCensus};
use std::collections::HashMap;
use std::path::Path;

const ISO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../Ratchet & Clank (Europe) (En,Fr,De,Es,It) (v1.00).iso");

struct Lv {
	leaves: Vec<LeafCensus>,
	ground: Vec<rac_engine::viewer::vegfx::plain::GroundCensus>,
	textures: HashMap<u32, crate::level::Texture>,
	tie_chains: Vec<Option<Vec<crate::level::Texture>>>,
	shrub_chains: Vec<Option<Vec<crate::level::Texture>>>,
	terrain_chains: Vec<Option<Vec<crate::level::Texture>>>,
}

fn load(d: &mut crate::iso::Disc, info: &crate::level::DiscLevel, id: usize) -> Lv {
	let l = Level::load(d, info).unwrap();
	let lights = crate::gameplay::lighting(&l).map(|lt| lt.lights).unwrap_or_default();
	let occ = crate::occlusion::OccMap::new(&l.gameplay);
	let (_, tfrags) = crate::terrain::terrain_lods(l.terrain_block().unwrap(), Some(&lights), occ.as_ref()).unwrap();
	let tie_set = crate::ties::lit_instances(&l, &lights).unwrap_or_default();
	let shrub_set = crate::shrubs::lit_instances(&l, &lights).unwrap_or_default();
	let faces = crate::collision::collision(&l).unwrap();
	let world = World::homed(faces.into_iter().map(|f| (f.v, f.kind, Some(f.cell))), 4.0);
	let textures = l.all_textures().unwrap();
	let terrain_chains = l.terrain_mips().unwrap_or_default();
	let shrub_chains = l.mip_chains(TextureGroup::Shrub).unwrap_or_default();
	let tie_chains = l.mip_chains(TextureGroup::Tie).unwrap_or_default();
	let near: Vec<_> = tfrags.iter().map(|t| t.near.clone()).collect();
	let leaves = leaf_census(&world, &tie_set, &shrub_set, &textures, &tie_chains, &shrub_chains, id);
	let ground = terrain_census(&world, &near, &terrain_chains, &textures, id, 2, false);
	Lv { leaves, ground, textures, tie_chains, shrub_chains, terrain_chains }
}

fn print(id: usize, lv: &Lv) {
	let (a, b): (usize, usize) = (lv.leaves.iter().map(|r| r.spots).sum(), lv.leaves.iter().map(|r| r.spots_strict).sum());
	println!("LEVEL {id}: leaf meshes {} clusters old {a} new {b}", lv.leaves.len());
	for r in &lv.leaves {
		println!("  {} {:4} spots {:5} -> {:5} x {:.0} {:.0} y {:.0} {:.0} z {:.0} {:.0}", if r.tie { "tie  " } else { "shrub" }, r.index, r.spots, r.spots_strict, r.lo[0], r.hi[0], r.lo[1], r.hi[1], r.lo[2], r.hi[2]);
		for t in r.tex.iter().take(4) {
			println!("      tex {:#06x} {:5.0} m2 {:3}x{:<3} g {:.2} cut {:.2} mean {:3.0} {:3.0} {:3.0} kind {} -> {} step {:.1} flat {:.2} line {:.1} grain {:.2} dir {:.2}", t.key, t.area, t.size.0, t.size.1, t.grass, t.cut, t.mean[0], t.mean[1], t.mean[2], t.kind, t.kind_strict, t.detail.0, t.detail.1, t.detail.2, t.grain.0, t.grain.1);
		}
	}
	let total: usize = lv.ground.iter().map(|r| r.blades).sum();
	println!("LEVEL {id}: ground blades {total}");
	for r in lv.ground.iter().filter(|r| r.blades > 0 || r.plantable) {
		let kinds: String = r.kinds.iter().enumerate().filter(|(_, n)| **n > 0).map(|(k, n)| format!("{k}:{n} ")).collect();
		println!("  ground {:3} {:3}x{:<3} faces {:5} g {:.2} mean {:3.0} {:3.0} {:3.0} blades {:6} seen {:3.0} {:3.0} {:3.0} kinds {}step {:.1} flat {:.2} line {:.1} grain {:.2} dir {:.2}", r.tex, r.size.0, r.size.1, r.faces, r.grass_share, r.mean[0], r.mean[1], r.mean[2], r.blades, r.seen[0], r.seen[1], r.seen[2], kinds, r.detail.0, r.detail.1, r.detail.2, r.grain.0, r.grain.1);
	}
}

/// A contact sheet (PPM, 8 tiles of 96 x 96 per row) of every leaf texture of the level: the old rule's, kind -> strict kind in the ids file.
fn dump(dir: &str, id: usize, lv: &Lv) {
	let mut seen: Vec<(u32, bool, u8, u8)> = Vec::new();
	for r in &lv.leaves {
		for t in &r.tex {
			if !seen.iter().any(|s| s.0 == t.key && s.1 == r.tie) {
				seen.push((t.key, r.tie, t.kind, t.kind_strict));
			}
		}
	}
	let img_of = |key: u32, tie: bool| {
		let chains = if tie { &lv.tie_chains } else { &lv.shrub_chains };
		chains.get((key & 0xff) as usize).and_then(|c| c.as_ref()).and_then(|c| c.first()).or_else(|| lv.textures.get(&key))
	};
	const S: usize = 96;
	let (w, h) = (8 * S, seen.len().div_ceil(8).max(1) * S);
	let mut img = vec![0u8; w * h * 3];
	for (n, &(k, tie, _, _)) in seen.iter().enumerate() {
		let Some(t) = img_of(k, tie) else { continue };
		for y in 0..S {
			for x in 0..S {
				let px = t.rgba[(y * t.h / S) * t.w + x * t.w / S];
				let o = ((n / 8 * S + y) * w + n % 8 * S + x) * 3;
				img[o..o + 3].copy_from_slice(&px[..3]);
			}
		}
	}
	let mut f = format!("P6\n{w} {h}\n255\n").into_bytes();
	f.extend(img);
	let _ = std::fs::write(format!("{dir}/leaves{id}.ppm"), f);
	let ids: Vec<String> = seen.iter().map(|s| format!("{}{:#06x}:{}->{}", if s.1 { "t" } else { "s" }, s.0, s.2, s.3)).collect();
	let _ = std::fs::write(format!("{dir}/leaves{id}.ids"), ids.join(" "));
	// The ground textures that get blades, the same way (ids: texture index:blades).
	let rows: Vec<_> = lv.ground.iter().filter(|r| r.blades > 0).collect();
	let (w, h) = (8 * S, rows.len().div_ceil(8).max(1) * S);
	let mut img = vec![0u8; w * h * 3];
	for (n, r) in rows.iter().enumerate() {
		let Some(t) = lv.terrain_chains.get(r.tex as usize).and_then(|c| c.as_ref()).and_then(|c| c.first()).or_else(|| lv.textures.get(&r.tex)) else { continue };
		for y in 0..S {
			for x in 0..S {
				let px = t.rgba[(y * t.h / S) * t.w + x * t.w / S];
				let o = ((n / 8 * S + y) * w + n % 8 * S + x) * 3;
				img[o..o + 3].copy_from_slice(&px[..3]);
			}
		}
	}
	let mut f = format!("P6
{w} {h}
255
").into_bytes();
	f.extend(img);
	let _ = std::fs::write(format!("{dir}/ground{id}.ppm"), f);
	let ids: Vec<String> = rows.iter().map(|r| format!("{}:{}", r.tex, r.blades)).collect();
	let _ = std::fs::write(format!("{dir}/ground{id}.ids"), ids.join(" "));
}

/// The levels the asserts read (rac-rs#123): Veldin, Novalis, Kerwan, Eudora, Rilgar, Umbris, Batalia, Orxon, Pokitaru, level 17.
const CHECKED: [usize; 10] = [0, 1, 3, 4, 5, 7, 8, 10, 11, 17];

/// [b85 F2] The leaf and swamp-ground rules on the disc (numbers: b85/handoff_F2.md): the look-alikes named in rac-rs#123 lose their
/// leaves, the real crowns keep theirs.
fn check(id: usize, lv: &Lv) {
	let (old, new): (usize, usize) = (lv.leaves.iter().map(|r| r.spots).sum(), lv.leaves.iter().map(|r| r.spots_strict).sum());
	let kind = |key: u32| lv.leaves.iter().flat_map(|r| r.tex.iter()).find(|t| t.key == key).map(|t| (t.kind, t.kind_strict));
	#[rustfmt::skip]
	let (bad, good): (&[u32], &[u32]) = match id {
		1 => (&[0x9253, 0x9223, 0x921e], &[0x9291, 0x92c2, 0x92c5]),
		3 => (&[0x726a, 0x7e6f], &[0x7e72, 0x7e71, 0x9278, 0x9279, 0x927a]),
		4 => (&[], &[0x8226, 0x822d, 0x9230, 0x8281]),
		5 => (&[0x9269, 0x926d, 0x9282], &[]),
		7 => (&[0x720a, 0x920a, 0x920e, 0x920f, 0x9211, 0x7207], &[]),
		8 => (&[], &[0x825f, 0x8261, 0x825d, 0x825c, 0x8270]),
		10 => (&[0x921c, 0x9231], &[]),
		11 => (&[], &[0x926f, 0x9266, 0x926d, 0x926b, 0x920c]),
		_ => (&[], &[]),
	};
	for &k in bad {
		let (a, b) = kind(k).unwrap_or_else(|| panic!("level {id}: texture {k:#x} not in the census"));
		assert!(a > 0 && b == 0, "level {id}: {k:#x} is no leaf ({a} -> {b})");
	}
	for &k in good {
		let (a, b) = kind(k).unwrap_or_else(|| panic!("level {id}: texture {k:#x} not in the census"));
		assert!(a > 0 && b == a, "level {id}: {k:#x} is a leaf ({a} -> {b})");
	}
	// Leaf clusters at Lush: none left on Umbris and Orxon, the jungle and tree levels keep nearly all (Kerwan loses the bark 0x7e6f).
	let keep = match id {
		7 | 10 => 0.0,
		4 | 11 => 1.0,
		8 => 0.99,
		1 | 3 => 0.85,
		_ => -1.0,
	};
	if keep == 0.0 {
		assert_eq!(new, 0, "level {id}: {old} -> {new} clusters");
	} else if keep > 0.0 {
		assert!(new as f32 >= keep * old as f32, "level {id}: {old} -> {new} clusters");
	}
	if id == 5 {
		// [b126 Q10b] rac-rs#105: no blades on Rilgar's planks (19) and yellow-green slime pipe / slime (36 / 77); its grass (0) keeps them.
		let blades = |t: u32| lv.ground.iter().find(|r| r.tex == t).map_or(0, |r| r.blades);
		for t in [19, 36, 77] {
			assert_eq!(blades(t), 0, "Rilgar ground {t}");
		}
		assert!(blades(0) > 0, "Rilgar's grass");
	}
	if id == 0 {
		// [b127 G] Veldin's metal pads 65 / 66 / 67 bare (each must be in the census, or a renumbered table would pass unchecked).
		for t in [65, 66, 67] {
			let row = lv.ground.iter().find(|r| r.tex == t).unwrap_or_else(|| panic!("Veldin ground {t} not in the census"));
			assert_eq!(row.blades, 0, "Veldin pad {t}");
		}
	}
	if id == 17 {
		// [b127 G] Fleet's light panel 81 bare.
		let row = lv.ground.iter().find(|r| r.tex == 81).unwrap_or_else(|| panic!("level 17 ground 81 not in the census"));
		assert_eq!(row.blades, 0, "level 17 panel");
	}
	if id == 7 {
		// Umbris' metal ledges and plates (rac-rs#123 p5 / p6) bare, its grass and mossy ground planted.
		let blades = |t: u32| lv.ground.iter().find(|r| r.tex == t).map_or(0, |r| r.blades);
		for t in [0, 4, 13, 24, 25, 27, 32, 33, 36] {
			assert_eq!(blades(t), 0, "Umbris ground {t}");
		}
		assert!(blades(38) > 5000 && [1, 2, 6, 7, 8, 9].iter().all(|&t| blades(t) > 0), "Umbris' grass and moss");
	}
}

#[test]
fn veg_census() {
	if !Path::new(ISO).is_file() {
		return;
	}
	let show = std::env::var("RAC1_VEG_CENSUS").is_ok();
	rac_engine::pack::set(&crate::pack_bind::RAC1);
	let mut d = crate::iso::Disc::open(Path::new(ISO)).unwrap();
	let levels = crate::toc::read_levels(&mut d).unwrap();
	let only: Option<usize> = std::env::var("RAC1_VEG_LEVEL").ok().and_then(|v| v.parse().ok());
	for (id, info) in levels.iter().enumerate().take(19) {
		if only.is_some_and(|o| o != id) || (!show && !CHECKED.contains(&id)) {
			continue;
		}
		let lv = load(&mut d, info, id);
		if show {
			print(id, &lv);
		}
		if let Ok(dir) = std::env::var("RAC1_VEG_DUMP") {
			dump(&dir, id, &lv);
		}
		check(id, &lv);
	}
}
