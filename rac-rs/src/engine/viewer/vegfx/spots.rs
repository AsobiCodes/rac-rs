//! [PC] Vegetation planner (viewer/vegfx.rs): where blades and sea plants may stand: the cover grid, the ground test at a point, and the spot generators for terrain, ties and the sea bed.
//! Moved out of vegfx.rs unchanged (pure move, b56 Q6); `pub(super)` so the planner and the other vegfx files reach them.

use super::*;

/// Barycentric weights of `p` in triangle `q` seen from above, if inside.
pub(super) fn bary_xy(q: [[f32; 3]; 3], p: [f32; 3]) -> Option<[f32; 3]> {
	let d = (q[1][1] - q[2][1]) * (q[0][0] - q[2][0]) + (q[2][0] - q[1][0]) * (q[0][1] - q[2][1]);
	if d.abs() < 1e-9 {
		return None;
	}
	let a = ((q[1][1] - q[2][1]) * (p[0] - q[2][0]) + (q[2][0] - q[1][0]) * (p[1] - q[2][1])) / d;
	let b = ((q[2][1] - q[0][1]) * (p[0] - q[2][0]) + (q[0][0] - q[2][0]) * (p[1] - q[2][1])) / d;
	let c = 1.0 - a - b;
	(a >= -1e-4 && b >= -1e-4 && c >= -1e-4).then_some([a, b, c])
}

/// Another terrain layer at the point (within `COVER_DZ`) whose texel there is opaque and not leafy as drawn: a path or decal
/// over it. A leafy layer (Eudora's cut-out leaf borders: a grey texel the vertex colour turns dark green) lets the grass grow
/// through; read as a raw texel it covered, and the bare borders showed as dark squares in the grass.
/// `under`: the ground's own colour as drawn at p.
pub(super) fn covered(scene: &TfView, textures: &HashMap<u32, &Texture>, cover: &Cover, own: (usize, usize), p: [f32; 3], under: [f32; 3]) -> bool {
	if decal_over(cover, p, under) {
		return true;
	}
	let cell = ((p[0] / COVER_CELL).floor() as i32, (p[1] / COVER_CELL).floor() as i32);
	let Some(list) = cover.tf.get(&cell) else { return false };
	for &(tj, fj) in list {
		if (tj as usize, fj as usize) == own {
			continue;
		}
		let m = &scene.set[tj as usize].near;
		let (key, f) = m.faces[fj as usize];
		let q = f.map(|i| m.positions[i as usize]);
		let Some(w) = bary_xy(q, p) else { continue };
		let z = q[0][2] * w[0] + q[1][2] * w[1] + q[2][2] * w[2];
		if (z - p[2]).abs() > COVER_DZ {
			continue;
		}
		let Some(img) = textures.get(&(key & 0xff)) else { continue };
		let (seen, _) = terrain_seen(scene, img, tj as usize, f, w);
		if seen[3] >= 128.0 && !leafy(seen) {
			return true;
		}
	}
	false
}

/// The terrain colour as drawn at a near-LOD face point (barycentric `w`): texel x the relit vertex colour of the vertices'
/// position records (`terrain::pose`; byte scale), the batch colour for a fragment without lit colours.
pub(super) fn terrain_seen(scene: &TfView, img: &Texture, ti: usize, f: [u32; 3], w: [f32; 3]) -> ([f32; 4], [f32; 3]) {
	let t = &scene.set[ti];
	let m = &t.near;
	let ix = f.map(|i| i as usize);
	let uv: [f32; 2] = std::array::from_fn(|j| (0..3).map(|v| m.uvs[ix[v]][j] * w[v]).sum());
	let cols = &scene.cols[ti];
	let vr = scene.vranges.get(ti).map_or(0, |r| r[2].start);
	let vcol = |v: usize, j: usize| match t.vert_pos.get(ix[v]).and_then(|&q| cols.get(q as usize)) {
		Some(c) => (c[j] / 128.0).min(255.0 / 128.0),
		None => scene.verts.get(vr + ix[v]).map_or(1.0, |x| x.colour[j]),
	};
	let shade: [f32; 3] = std::array::from_fn(|j| (0..3).map(|v| vcol(v, j) * w[v]).sum::<f32>().max(0.0));
	let tx = texel3(img, uv[0], uv[1]);
	([tx[0] * shade[0], tx[1] * shade[1], tx[2] * shade[2], tx[3]].map(|x| x.min(255.0)), shade)
}

/// Whether the ground at p (XY; the near terrain face nearest p's height, within 1 m, that is not see-through there) is drawn
/// as grass: a grass texture opaque and green as drawn, or a leafy layer (`leafy`), no decal over it. No face: not grass (a
/// cliff edge, the water).
pub(super) fn grass_at(scene: &TfView, textures: &HashMap<u32, &Texture>, grass: &HashMap<u32, f32>, cover: &Cover, p: [f32; 3]) -> bool {
	let cell = ((p[0] / COVER_CELL).floor() as i32, (p[1] / COVER_CELL).floor() as i32);
	let mut best: Option<(f32, f32, Option<[f32; 3]>)> = None;
	for &(tj, fj) in cover.tf.get(&cell).map_or(&[][..], |v| &v[..]) {
		let m = &scene.set[tj as usize].near;
		let (key, f) = m.faces[fj as usize];
		let q = f.map(|i| m.positions[i as usize]);
		let Some(w) = bary_xy(q, p) else { continue };
		let z = q[0][2] * w[0] + q[1][2] * w[1] + q[2][2] * w[2];
		let dz = (z - p[2]).abs();
		if dz > 1.0 || best.is_some_and(|b| b.0 <= dz) {
			continue;
		}
		let tex = key & 0xff;
		let Some(img) = textures.get(&tex) else { continue };
		let (seen, sh) = terrain_seen(scene, img, tj as usize, f, w);
		if seen[3] < 128.0 {
			continue;
		}
		let ok = if grass.contains_key(&tex) { seen[3] >= 200.0 && cover.lit_green(seen, sh) } else { leafy(seen) };
		best = Some((dz, z, ok.then_some([seen[0], seen[1], seen[2]])));
	}
	// The grass-topped ties are ground as well (Eudora's raised grass blocks).
	for &(ii, fi) in cover.tg.get(&cell).map_or(&[][..], |v| &v[..]) {
		let m = &cover.ties[ii as usize].lods[0];
		let q = m.faces[fi as usize].1.map(|i| m.positions[i as usize]);
		let Some(w) = bary_xy(q, p) else { continue };
		let z = q[0][2] * w[0] + q[1][2] * w[1] + q[2][2] * w[2];
		let dz = (z - p[2]).abs();
		if dz > 1.0 || best.is_some_and(|b| b.0 <= dz) {
			continue;
		}
		let (seen, sh) = cover.tie_seen(ii as usize, fi as usize, w);
		if seen[3] < 128.0 {
			continue;
		}
		best = Some((dz, z, (seen[3] >= 200.0 && cover.lit_green(seen, sh)).then_some([seen[0], seen[1], seen[2]])));
	}
	best.is_some_and(|(_, z, ok)| ok.is_some_and(|under| !decal_over(cover, [p[0], p[1], z], under)))
}

/// Whether the shrub decals drawn over p (within `COVER_DZ`) turn the ground there (`under`, as drawn) from green to not green:
/// each decal blended over it by its texel alpha (a dirt path, a stepping stone; a faint dry patch or a shade blob keeps the
/// grass).
pub(super) fn decal_over(cover: &Cover, p: [f32; 3], under: [f32; 3]) -> bool {
	let mut col = under;
	let mut any = false;
	let cell = ((p[0] / COVER_CELL).floor() as i32, (p[1] / COVER_CELL).floor() as i32);
	for &(si, fi) in cover.sh.get(&cell).map_or(&[][..], |v| &v[..]) {
		let m = &cover.shrubs[si as usize].mesh;
		let (key, f) = m.faces[fi as usize];
		let q = f.map(|i| m.positions[i as usize]);
		let Some(w) = bary_xy(q, p) else { continue };
		let z = q[0][2] * w[0] + q[1][2] * w[1] + q[2][2] * w[2];
		if (z - p[2]).abs() > COVER_DZ {
			continue;
		}
		let (Some(img), wrap) = cover.shrub_tex(key) else { continue };
		let ix = f.map(|i| i as usize);
		let uv: [f32; 2] = std::array::from_fn(|j| {
			let x: f32 = (0..3).map(|v| m.uvs[ix[v]][j] * w[v]).sum();
			if wrap >> j & 1 != 0 { x.clamp(0.0, 0.9999) } else { x }
		});
		let t = texel3(img, uv[0], uv[1]);
		// As drawn: texel x baked vertex colour (byte scale, 0x80 = 1; `shrub_rgba`); the path decals get their brown from it.
		let shade: [f32; 3] = std::array::from_fn(|j| (0..3).map(|v| m.colours.get(ix[v]).map_or(128.0, |c| c[j]).min(255.0) / 128.0 * w[v]).sum());
		let a = (t[3] / 255.0).min(1.0);
		col = std::array::from_fn(|j| col[j] + ((t[j] * shade[j]).min(255.0) - col[j]) * a);
		any = true;
	}
	any && !leafy([col[0], col[1], col[2], 255.0])
}

/// Candidate spots at `per_m2` over the grass faces of every near-LOD terrain fragment (salt separates the kinds' streams).
pub(super) fn spots(scene: &TfView, textures: &HashMap<u32, &Texture>, grass: &HashMap<u32, f32>, cover: &Cover, world: &World, per_m2: f32, salt: u64) -> (Vec<Spot>, Census) {
	let r: Vec<(Vec<Spot>, Census)> = scene
		.set
		.par_iter()
		.enumerate()
		.map(|(ti, t)| {
			let (mut out, mut cs) = (Vec::new(), Census::default());
			let Some(vr) = scene.vranges.get(ti).map(|r| r[2].clone()) else { return (out, cs) };
			let m = &t.near;
			for (fi, &(key, f)) in m.faces.iter().enumerate() {
				let tex = key & 0xff;
				if !grass.contains_key(&tex) {
					continue;
				}
				let Some(img) = textures.get(&tex) else { continue };
				let [a, b, c] = f.map(|i| m.positions[i as usize]);
				let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
				let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
				let n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
				let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
				if len < 1e-6 || (n[2] / len).abs() < COS_SLOPE {
					continue;
				}
				let s = n[2].signum();
				let n = n.map(|x| x * s / len);
				let want = len * 0.5 * per_m2;
				let mut rng = Rng::new((ti as u64) << 24 | fi as u64, salt);
				let mut k = want.floor() as usize;
				if rng.next() < want.fract() {
					k += 1;
				}
				for _ in 0..k {
					let (r1, r2) = (rng.next(), rng.next());
					let rs: [f32; 6] = std::array::from_fn(|_| rng.next());
					let q = r1.sqrt();
					let w = [1.0 - q, q * (1.0 - r2), q * r2];
					let ix = f.map(|i| i as usize);
					let p: [f32; 3] = std::array::from_fn(|j| a[j] * w[0] + b[j] * w[1] + c[j] * w[2]);
					let uv: [f32; 2] = std::array::from_fn(|j| (0..3).map(|v| m.uvs[ix[v]][j] * w[v]).sum());
					// The drawn vertex colour: the relit record of the vertex's position (`terrain::pose`, `cols` = the tfrag's lit
					// colours, byte scale); the batch vertex colour stands in for a fragment without lit colours.
					let cols = &scene.cols[ti];
					let vcol = |v: usize, j: usize| match t.vert_pos.get(ix[v]).and_then(|&q| cols.get(q as usize)) {
						Some(c) => (c[j] / 128.0).min(255.0 / 128.0),
						None => scene.verts.get(vr.start + ix[v]).map_or(1.0, |x| x.colour[j]),
					};
					let shade: [f32; 3] = std::array::from_fn(|j| (0..3).map(|v| vcol(v, j) * w[v]).sum());
					cs.tried += 1;
					let tx = texel3(img, uv[0], uv[1]);
					// The ground as drawn: texel x baked vertex colour (the levels paint their paths and dry patches brown over the
					// grass texture with the vertex colours).
					let seen = [tx[0] * shade[0].max(0.0), tx[1] * shade[1].max(0.0), tx[2] * shade[2].max(0.0), tx[3]].map(|x| x.min(255.0));
					// Why the spot is dropped (0 kept, 1 not grass, 2 covered, 3 no ground, 4 ground off, 5 bad surface, 6 dirt margin).
					let why = if tx[3] < 200.0 || !cover.grows(seen, shade, p, rs[5]) {
						1
					} else if covered(scene, textures, cover, (ti, fi), p, [seen[0], seen[1], seen[2]]) {
						2
					} else {
						match world.line([p[0], p[1], p[2] + RAY_UP], [p[0], p[1], p[2] - RAY_DOWN], crate::physics::qmask::TWO_SIDED) {
							None => 3,
							Some(h) if (h.p[2] - p[2]).abs() > GROUND_TOL => 4,
							Some(h) if BAD_SURF.contains(&(h.kind & 0x1f)) || cover.under_slab(p) => 5,
							_ => 0,
						}
					};
					// The dirt margin: every point of a ring of `EDGE_R` around the clump must be grass too.
					let ring = |r: f32, n: usize| {
						(0..n).all(|k| {
							let a = (k as f32 + rs[4]) * std::f32::consts::TAU / n as f32;
							grass_at(scene, textures, grass, cover, [p[0] + r * a.cos(), p[1] + r * a.sin(), p[2]])
						})
					};
					let why = if why == 0 && !ring(EDGE_R, 6) { 6 } else { why };
					let short = why == 0 && !ring(EDGE_SHORT, 8);
					match why {
						1 => cs.not_green += 1,
						2 => cs.covered += 1,
						3 => cs.no_hit += 1,
						4 => cs.far += 1,
						5 => cs.bad += 1,
						6 => cs.edge += 1,
						_ => {}
					}
					removed::note(why, tex, p);
					if why != 0 && !debug_why() {
						continue;
					}
					if debug_probe() {
						const PROBE: [[f32; 3]; 6] = [[1.0, 1.0, 1.0], [1.0, 0.0, 0.0], [0.0, 0.2, 1.0], [1.0, 1.0, 0.0], [0.3, 1.0, 0.0], [0.0, 1.0, 1.0]];
						let (code, seen) = decal_probe_col(cover, p);
						let col = if debug_probe_col() { seen } else { PROBE[code] };
						out.push(Spot { p, slope: [0.0, 0.0], col, lum: 1.0, r: rs, tex: u32::MAX - code as u32, short });
						continue;
					}
					if why != 0 {
						const WHY: [[f32; 3]; 7] = [[1.0, 1.0, 1.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0], [1.0, 0.0, 0.0], [0.0, 0.2, 1.0], [0.0, 0.0, 0.0], [1.0, 0.5, 0.0]];
						out.push(Spot { p, slope: [0.0, 0.0], col: WHY[why], lum: 1.0, r: rs, tex: u32::MAX - why as u32, short });
						continue;
					}
					cs.kept += 1;
					let col = cover.tint(seen, shade, std::array::from_fn(|j| tx[j] / 255.0 * shade[j].max(0.0)));
					out.push(Spot { p, slope: [-n[0] / n[2].max(0.2), -n[1] / n[2].max(0.2)], col, lum: lum(shade), r: rs, tex, short });
				}
			}
			(out, cs)
		})
		.collect();
	let mut all = Vec::new();
	let mut cs = Census::default();
	for (v, c) in r.into_iter().chain(tie_spots(scene, textures, grass, cover, world, per_m2, salt)) {
		all.extend(v);
		cs = cs.add(c);
	}
	removed::flush();
	(all, cs)
}

/// Candidate spots on the grass-topped ties (`Cover::tg`; Eudora's raised grass blocks, drawn as ties, not terrain): the same
/// tests as the terrain spots, the decals only for cover (the terrain under a block is not over it).
pub(super) fn tie_spots(scene: &TfView, textures: &HashMap<u32, &Texture>, grass: &HashMap<u32, f32>, cover: &Cover, world: &World, per_m2: f32, salt: u64) -> Vec<(Vec<Spot>, Census)> {
	let mut faces: Vec<(u32, u32)> = cover.tg.values().flatten().copied().collect();
	faces.sort_unstable();
	faces.dedup();
	faces
		.par_chunks(256)
		.map(|chunk| {
			let (mut out, mut cs) = (Vec::new(), Census::default());
			for &(ii, fi) in chunk {
				let m = &cover.ties[ii as usize].lods[0];
				let f = m.faces[fi as usize].1;
				let [a, b, c] = f.map(|i| m.positions[i as usize]);
				let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
				let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
				let n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
				let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
				// Up only: a block's sides and its underside get nothing.
				if len < 1e-6 || n[2] / len < COS_SLOPE {
					continue;
				}
				let n = n.map(|x| x / len);
				let want = len * 0.5 * per_m2;
				let mut rng = Rng::new(1 << 62 | (ii as u64) << 24 | fi as u64, salt);
				let mut k = want.floor() as usize;
				if rng.next() < want.fract() {
					k += 1;
				}
				for _ in 0..k {
					let (r1, r2) = (rng.next(), rng.next());
					let rs: [f32; 6] = std::array::from_fn(|_| rng.next());
					let q = r1.sqrt();
					let w = [1.0 - q, q * (1.0 - r2), q * r2];
					let p: [f32; 3] = std::array::from_fn(|j| a[j] * w[0] + b[j] * w[1] + c[j] * w[2]);
					cs.tried += 1;
					let (seen, shade) = cover.tie_seen(ii as usize, fi as usize, w);
					let why = if seen[3] < 200.0 || !cover.grows(seen, shade, p, rs[5]) {
						1
					} else if decal_over(cover, p, [seen[0], seen[1], seen[2]]) {
						2
					} else {
						let block = cover.blocks.contains(&ii);
						match world.line([p[0], p[1], p[2] + RAY_UP], [p[0], p[1], p[2] - RAY_DOWN], crate::physics::qmask::TWO_SIDED) {
							// A grass block's top: no floor of its own; only a floor over it (the block buried) keeps it bare.
							None if block && !cover.under_slab(p) => 0,
							Some(h) if block && h.p[2] < p[2] - GROUND_TOL && !cover.under_slab(p) => 0,
							None => 3,
							Some(h) if (h.p[2] - p[2]).abs() > GROUND_TOL => 4,
							Some(h) if BAD_SURF.contains(&(h.kind & 0x1f)) || cover.under_slab(p) => 5,
							_ => 0,
						}
					};
					let ring = |r: f32, n: usize| {
						(0..n).all(|k| {
							let a = (k as f32 + rs[4]) * std::f32::consts::TAU / n as f32;
							grass_at(scene, textures, grass, cover, [p[0] + r * a.cos(), p[1] + r * a.sin(), p[2]])
						})
					};
					let why = if why == 0 && !ring(EDGE_R, 6) { 6 } else { why };
					let short = why == 0 && !ring(EDGE_SHORT, 8);
					match why {
						1 => cs.not_green += 1,
						2 => cs.covered += 1,
						3 => cs.no_hit += 1,
						4 => cs.far += 1,
						5 => cs.bad += 1,
						6 => cs.edge += 1,
						_ => {}
					}
					removed::note(why, 0x1_0000 | ii, p);
					if why != 0 && !debug_why() {
						continue;
					}
					if why != 0 {
						const WHY: [[f32; 3]; 7] = [[1.0, 1.0, 1.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0], [1.0, 0.0, 0.0], [0.0, 0.2, 1.0], [0.0, 0.0, 0.0], [1.0, 0.5, 0.0]];
						out.push(Spot { p, slope: [0.0, 0.0], col: WHY[why], lum: 1.0, r: rs, tex: u32::MAX - why as u32, short });
						continue;
					}
					cs.kept += 1;
					let col = cover.tint(seen, shade, std::array::from_fn(|j| seen[j] / 255.0));
					out.push(Spot { p, slope: [-n[0] / n[2].max(0.2), -n[1] / n[2].max(0.2)], col, lum: lum(shade), r: rs, tex: 0x1_0000 | ii, short });
				}
			}
			(out, cs)
		})
		.collect()
}

/// Smooth value noise in 0..1 at p / `SEA_PATCH` (the seaweed patches).
pub(super) fn patch_noise(x: f32, y: f32) -> f32 {
	let (fx, fy) = (x / SEA_PATCH, y / SEA_PATCH);
	let (ix, iy) = (fx.floor(), fy.floor());
	let h = |a: f32, b: f32| Rng::new(((a as i64 as u64) << 32) ^ (b as i64 as u64 & 0xffff_ffff), 77).next();
	let (tx, ty) = (fx - ix, fy - iy);
	let (sx, sy) = (tx * tx * (3.0 - 2.0 * tx), ty * ty * (3.0 - 2.0 * ty));
	let a = h(ix, iy) + (h(ix + 1.0, iy) - h(ix, iy)) * sx;
	let b = h(ix, iy + 1.0) + (h(ix + 1.0, iy + 1.0) - h(ix, iy + 1.0)) * sx;
	a + (b - a) * sy
}

/// Seaweed points: on the near terrain faces facing up (normal z >= 0.6, any texture) in noise patches, where the first thing
/// a collision ray from 16 m above meets is a water surface (`WATER_SURF`) between `SEA_DEPTH` above the point, and the bed
/// has collision right there. Spot.r[2] carries the water depth (m).
pub(super) fn sea_spots(scene: &TfView, world: &World, per_m2: f32) -> (Vec<Spot>, [usize; 4]) {
	let r: Vec<(Vec<Spot>, [usize; 4])> = scene
		.set
		.par_iter()
		.enumerate()
		.map(|(ti, t)| {
			let (mut out, mut cs) = (Vec::new(), [0usize; 4]);
			let m = &t.near;
			for (fi, &(key, f)) in m.faces.iter().enumerate() {
				let [a, b, c] = f.map(|i| m.positions[i as usize]);
				let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
				let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
				let n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
				let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
				if len < 1e-6 || (n[2] / len).abs() < 0.6 {
					continue;
				}
				let s = n[2].signum();
				let n = n.map(|x| x * s / len);
				let want = len * 0.5 * per_m2;
				let mut rng = Rng::new((ti as u64) << 24 | fi as u64, 5);
				let mut k = want.floor() as usize;
				if rng.next() < want.fract() {
					k += 1;
				}
				for _ in 0..k {
					let (r1, r2) = (rng.next(), rng.next());
					let rs: [f32; 6] = std::array::from_fn(|_| rng.next());
					let q = r1.sqrt();
					let w = [1.0 - q, q * (1.0 - r2), q * r2];
					let p: [f32; 3] = std::array::from_fn(|j| a[j] * w[0] + b[j] * w[1] + c[j] * w[2]);
					let nz = patch_noise(p[0], p[1]);
					let cover = ((nz - SEA_COVER.0) / (SEA_COVER.1 - SEA_COVER.0)).clamp(0.0, 1.0);
					if rs[5] >= cover {
						continue;
					}
					cs[0] += 1;
					let depth = match world.line([p[0], p[1], p[2] + 16.0], [p[0], p[1], p[2] + 0.15], crate::physics::qmask::TWO_SIDED) {
						Some(h) if WATER_SURF.contains(&(h.kind & 0x1f)) => h.p[2] - p[2],
						_ => continue,
					};
					if !(SEA_DEPTH.0..=SEA_DEPTH.1).contains(&depth) {
						continue;
					}
					cs[1] += 1;
					match world.line([p[0], p[1], p[2] + 0.5], [p[0], p[1], p[2] - 0.8], crate::physics::qmask::TWO_SIDED) {
						Some(h) if (h.p[2] - p[2]).abs() <= GROUND_TOL => {}
						_ => continue,
					}
					cs[2] += 1;
					let mut r = rs;
					r[2] = depth;
					out.push(Spot { p, slope: [-n[0] / n[2].max(0.2), -n[1] / n[2].max(0.2)], col: [0.0; 3], lum: SEA_LUM, r, tex: key & 0xff, short: false });
				}
			}
			(out, cs)
		})
		.collect();
	let mut all = Vec::new();
	let mut cs = [0usize; 4];
	for (v, c) in r {
		all.extend(v);
		for k in 0..4 {
			cs[k] += c[k];
		}
	}
	(all, cs)
}
