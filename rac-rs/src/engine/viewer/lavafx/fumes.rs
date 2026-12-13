//! [PC] b137 L3 (ledger R69, user: "new textures look for the sludge on orxon just like we did with lava"): toxic FUMES over a
//! liquid a level draws as terrain that is no lava (the pack's `Looks::terrain_liquid` Sludge: R&C1 Orxon's green sea, terrain
//! texture 12). lavafx's air pass draws them in its toxic kind (the uniform's `lit.w` = 1, lavaair.wgsl `toxic`): a thin patchy
//! veil low over the sludge and slow drifting wisps, no surface, light, rocks or embers (the sludge's own look is the water pass's,
//! waterfx/liquid_hq.rs). A frame with lava boxes draws the lava instead (no level has both).
//! The boxes come from the level's near terrain meshes (`Scene::tfrag_set`): the faces of the liquid's texture, flat ones only, in
//! height runs, joined per place (`boxes_of`), made once per scene (`cached`). Original (the Lava row) = lavafx off = no fumes.

use std::sync::Mutex;

/// The plan's style for fume boxes (lavafx.rs `plan_t` grows a box by `reach` in plan and `height` up): no light on the rock.
pub(crate) const STYLE: crate::looks::LavaStyle = crate::looks::LavaStyle { reach: 0.5, height: 3.0, light: 0.0, ..crate::looks::LavaStyle::DEFAULT };

/// Turns lavafx's uniform into the toxic kind (`lit.w` = 1): the veil `SLUDGE_FUME_H` m high (1.6) at gain `SLUDGE_FUMES` (2.5) x
/// the Particles quality's density, the wisps at `SLUDGE_WISPS` (2.5; 1 read as nothing in the b137 L3 proof); no embers (their density 0).
pub(super) fn toxic(u: &mut super::LavaU) {
	let t = crate::devtune::f32;
	u.lit[3] = 1.0;
	u.air[0] = 0.0;
	u.air[1] = t("SLUDGE_FUMES", 2.5).max(0.0);
	u.air[2] = t("SLUDGE_FUME_H", 1.6).clamp(0.3, 6.0);
	u.air[3] = (u.air[3] * t("SLUDGE_WISPS", 3.5)).clamp(0.0, 1.0);
	u.air2[0] = t("SLUDGE_WISPS", 3.5).max(0.0);
}

/// Faces of one height run closer than this in plan (m) are one place: one box.
pub(crate) const GAP: f32 = 3.0;
/// Faces whose heights differ by more than this (m) are separate runs.
const RUN_DZ: f32 = 0.4;
/// A face standing more than this (m) between its lowest and highest corner is no flat liquid face (a bank, a wall).
const FLAT_DZ: f32 = 0.5;
/// Boxes smaller than this in plan on both sides (m) are dropped (a stray face).
const MIN_SIDE: f32 = 1.0;
/// At most this many boxes per level (the largest first): lavafx picks the nearest `MAX_BOX` each frame.
const MAX_BOXES: usize = 64;

/// The boxes (min x, y, z, max x, y, z; z up, the top = the liquid's surface) of the faces of terrain texture `tex` (the face
/// key's low byte, lavafx module doc) in `sets` (positions, faces): flat faces by height run, joined per place.
pub(crate) fn boxes_of(sets: &[(&[[f32; 3]], &[(u32, [u32; 3])])], tex: u32) -> Vec<[f32; 6]> {
	let mut faces: Vec<[f32; 6]> = Vec::new();
	for (pos, fs) in sets {
		for (key, idx) in fs.iter() {
			if key & 0xff != tex {
				continue;
			}
			let Some(ps) = idx.iter().map(|&i| pos.get(i as usize).copied()).collect::<Option<Vec<[f32; 3]>>>() else { continue };
			let mut b = [f32::MAX, f32::MAX, f32::MAX, f32::MIN, f32::MIN, f32::MIN];
			for p in &ps {
				for k in 0..3 {
					b[k] = b[k].min(p[k]);
					b[k + 3] = b[k + 3].max(p[k]);
				}
			}
			if b.iter().all(|x| x.is_finite()) && b[5] - b[2] <= FLAT_DZ {
				faces.push(b);
			}
		}
	}
	faces.sort_by(|a, b| (a[2] + a[5]).total_cmp(&(b[2] + b[5])));
	let near = |a: &[f32; 6], b: &[f32; 6]| a[0] - b[3] <= GAP && b[0] - a[3] <= GAP && a[1] - b[4] <= GAP && b[1] - a[4] <= GAP;
	let join = |a: &mut [f32; 6], b: &[f32; 6]| {
		for k in 0..3 {
			a[k] = a[k].min(b[k]);
			a[k + 3] = a[k + 3].max(b[k + 3]);
		}
	};
	let mut out: Vec<[f32; 6]> = Vec::new();
	let mut first = 0;
	let mut run_z = f32::NAN;
	for f in &faces {
		let z = 0.5 * (f[2] + f[5]);
		if !(z - run_z <= RUN_DZ) {
			first = out.len();
		}
		run_z = z;
		let mut q = *f;
		while let Some(i) = (first..out.len()).find(|&i| near(&out[i], &q)) {
			let b = out.swap_remove(i);
			join(&mut q, &b);
		}
		out.push(q);
	}
	out.retain(|b| b[3] - b[0] >= MIN_SIDE || b[4] - b[1] >= MIN_SIDE);
	out.sort_by(|a, b| ((b[3] - b[0]) * (b[4] - b[1])).total_cmp(&((a[3] - a[0]) * (a[4] - a[1]))));
	out.truncate(MAX_BOXES);
	out
}

/// The scene's (`key`: level and the terrain set's address and length) boxes of `tex`, made on the first call (`make`) and kept.
pub(crate) fn cached(key: (usize, usize, usize), make: impl FnOnce() -> Vec<[f32; 6]>) -> Vec<[f32; 6]> {
	static C: Mutex<Option<((usize, usize, usize), Vec<[f32; 6]>)>> = Mutex::new(None);
	let mut g = C.lock().unwrap_or_else(|e| e.into_inner());
	if let Some((k, v)) = g.as_ref() {
		if *k == key {
			return v.clone();
		}
	}
	let v = make();
	if std::env::var_os("RAC_LAVAFX_LOG").is_some() {
		eprintln!("lavafx fumes: level {} boxes {:?}", key.0, v.iter().map(|b| b.map(|x| (x * 10.0).round() / 10.0)).collect::<Vec<_>>());
	}
	*g = Some((key, v.clone()));
	v
}

#[cfg(test)]
mod tests {
	fn quad(x: f32, y: f32, z: f32, s: f32) -> (Vec<[f32; 3]>, Vec<(u32, [u32; 3])>) {
		(vec![[x, y, z], [x + s, y, z], [x + s, y + s, z], [x, y + s, z]], vec![(12 | 3 << 8, [0, 1, 2]), (12, [0, 2, 3])])
	}

	/// Faces of the texture join per place and height run; other textures, steep faces and stray faces give no box.
	#[test]
	fn sludge_faces_give_boxes_per_place_and_height() {
		let (p1, f1) = quad(0.0, 0.0, 30.0, 2.0);
		let (p2, f2) = quad(3.0, 0.0, 30.1, 2.0);
		let (p3, f3) = quad(40.0, 0.0, 30.0, 4.0);
		let (p4, f4) = quad(0.0, 0.0, 45.0, 4.0);
		let wall: (Vec<[f32; 3]>, Vec<(u32, [u32; 3])>) = (vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 0.0, 3.0]], vec![(12, [0, 1, 2])]);
		let other = quad(80.0, 0.0, 30.0, 4.0);
		let other_f: Vec<(u32, [u32; 3])> = other.1.iter().map(|f| (13, f.1)).collect();
		let sets = [(&p1[..], &f1[..]), (&p2[..], &f2[..]), (&p3[..], &f3[..]), (&p4[..], &f4[..]), (&wall.0[..], &wall.1[..]), (&other.0[..], &other_f[..])];
		let b = super::boxes_of(&sets, 12);
		assert_eq!(b.len(), 3, "{b:?}");
		assert!(b.contains(&[0.0, 0.0, 30.0, 5.0, 2.0, 30.1]), "{b:?}");
		assert!(b.contains(&[40.0, 0.0, 30.0, 44.0, 4.0, 30.0]));
		assert!(b.contains(&[0.0, 0.0, 45.0, 4.0, 4.0, 45.0]));
		assert!(super::boxes_of(&sets, 7).is_empty());
	}

	/// The boxes are made once per scene key.
	#[test]
	fn fume_boxes_are_made_once_per_scene() {
		let mut n = 0;
		let a = super::cached((99, 1, 2), || {
			n += 1;
			vec![[0.0; 6]]
		});
		let b = super::cached((99, 1, 2), || {
			n += 1;
			Vec::new()
		});
		assert_eq!((a, b.len(), n), (vec![[0.0; 6]], 1, 1));
	}
}
