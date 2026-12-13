//! [b130 P4] A class whose mesh was REPLACED by another one (other faces, other vertex count: R&C2 builds a class in RAM
//! from another class at the same key, e.g. the first shot of a weapon). Before, the pack marked every slot stale and
//! `regrow_props` rebuilt all of them (Aranos: 67199 vertices, 10..13 ms in one frame). Here only that class's slots get new
//! vertices: over their old range when the new mesh fits in it, else in the spare room after the used vertices; the layout
//! (draws, indices, runs, the clippable faces of the class's slots) is made again by `retexture` with the new ranges. Every
//! index then names the same (slot, vertex) as the regrow's index at the same place, with the same vertex bytes, slot
//! attribute and radius, so the picture is the regrow's; only where a slot's vertices sit in the buffer differs (read only
//! through the indices, the slot attribute and `props_model[range]`). Only reachable from a pack that calls it.

use super::props_append::{meshes_known, new_slots, NewSlots};
use super::props_retex::{retexture, Retex};
use super::*;

/// Where the slots of the replaced classes put their new vertices.
pub(super) struct Placed {
	/// Per slot of a changed class, in slot order: (slot, index in `changed`, new vertex range).
	pub(super) slots: Vec<(usize, usize, std::ops::Range<usize>)>,
	/// The end of the used vertices afterwards (`props_model.len()`).
	pub(super) end: usize,
}

/// Each slot of a class in `changed` (new vertex count `lens[k]`) keeps its first vertex when the new mesh fits in its old
/// range, else its vertices go after the used ones (`used`, then each such slot after the previous one, in slot order).
pub(super) fn place(classes: &[u32], ranges: &[std::ops::Range<usize>], used: usize, changed: &[u32], lens: &[usize]) -> Placed {
	let mut end = used;
	let mut slots = Vec::new();
	for (s, c) in classes.iter().enumerate() {
		let Some(k) = changed.iter().position(|x| x == c) else { continue };
		let (r, l) = (&ranges[s], lens[k]);
		let start = if l <= r.len() {
			r.start
		} else {
			end += l;
			end - l
		};
		slots.push((s, k, start..start + l));
	}
	Placed { slots, end }
}

/// The CPU side of a replace: the changed classes' vertices (`built`, one copy per class), where each changed slot puts them,
/// every slot's new vertex range and the new layout. `cf` already holds the changed classes' new faces.
pub(super) struct Plan {
	pub(super) built: NewSlots,
	pub(super) placed: Placed,
	pub(super) ranges: Vec<std::ops::Range<usize>>,
	pub(super) layout: Retex,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn plan(cf: &HashMap<u32, ClassFaces>, tex_slots: &HashMap<u32, usize>, classes: &[u32], ranges: &[std::ops::Range<usize>], order: &[usize], used: usize, changed: &[u32], meshes: &[&Mesh]) -> Plan {
	let built = new_slots(meshes, 0);
	let lens: Vec<usize> = built.ranges.iter().map(|r| r.len()).collect();
	let placed = place(classes, ranges, used, changed, &lens);
	let mut ranges = ranges.to_vec();
	for (s, _, r) in &placed.slots {
		ranges[*s] = r.clone();
	}
	let layout = retexture(cf, tex_slots, classes, &ranges, order, changed);
	Plan { built, placed, ranges, layout }
}

/// The new vertices of `plan` in a CPU copy of the props vertices (`props_model`; grown to `placed.end`, new room zeroed).
pub(super) fn put_model(model: &mut Vec<Vertex>, plan: &Plan) {
	if model.len() < plan.placed.end {
		model.resize(plan.placed.end, <Vertex as bytemuck::Zeroable>::zeroed());
	}
	for (_, k, r) in &plan.placed.slots {
		model[r.clone()].copy_from_slice(&plan.built.verts[plan.built.ranges[*k].clone()]);
	}
}

impl Gpu {
	/// [b130 P4] The prop slots of the classes in `changed` drawn with the new meshes of `prop_meshes` (any faces, keys and
	/// vertex count) without a rebuild of every slot; the picture is what `regrow_props` would give (the vertex placement
	/// aside). False (scene untouched) when there is no scene, a changed class has no mesh or class faces, is one of the
	/// pack's fallback classes or the purchase prompt, a face uses a texture the scene never uploaded, or the vertex or index
	/// buffers have no room left; the caller then regrows (which also packs the vertices again).
	pub fn replace_props(&mut self, changed: &[u32], prop_meshes: &HashMap<u32, Mesh>) -> bool {
		let (queue, Some(scene)) = (&self.queue, self.scene.as_mut()) else { return false };
		let _s = super::profile::span("ap_replace");
		let pk = crate::pack::get();
		let (first, end) = pk.mesh_fallback;
		let changed: Vec<u32> = changed.iter().copied().filter(|c| scene.props_class.contains(c)).collect();
		if changed.is_empty() {
			return true;
		}
		let n = scene.props_class.len();
		let ok = changed.iter().all(|c| *c != pk.prompt_class && !(first..end).contains(c) && prop_meshes.get(c).is_some_and(|m| !m.positions.is_empty()))
			&& scene.props_order.len() == n
			&& scene.props_ranges.len() == n
			&& scene.prop_faces.len() == n
			&& scene.props_rad.len() == n
			&& scene.props_class.iter().all(|c| scene.class_faces.contains_key(c) || changed.contains(c));
		if !ok {
			return false;
		}
		let meshes: Vec<&Mesh> = changed.iter().map(|c| &prop_meshes[c]).collect();
		if !meshes_known(&meshes, &scene.tex_slots) {
			return false;
		}
		let old: Vec<Option<ClassFaces>> = changed.iter().map(|c| scene.class_faces.remove(c)).collect();
		for (&c, m) in changed.iter().zip(&meshes) {
			scene.class_faces.insert(c, ClassFaces::of(m));
		}
		let p = plan(&scene.class_faces, &scene.tex_slots, &scene.props_class, &scene.props_ranges, &scene.props_order, scene.props_model.len(), &changed, &meshes);
		let vsz = std::mem::size_of::<Vertex>();
		let vcap = (scene.props.vbuf.size() as usize / vsz).min(scene.props_sj.as_ref().map_or(usize::MAX, |b| b.size() as usize / 8));
		if p.placed.end > vcap || p.layout.indices.len() * 4 > scene.props.ibuf.size() as usize {
			for (&c, o) in changed.iter().zip(old) {
				match o {
					Some(o) => scene.class_faces.insert(c, o),
					None => scene.class_faces.remove(&c),
				};
			}
			return false;
		}
		for (s, k, r) in &p.placed.slots {
			let v = &p.built.verts[p.built.ranges[*k].clone()];
			if v.is_empty() {
				continue;
			}
			queue.write_buffer(&scene.props.vbuf, (r.start * vsz) as u64, bytemuck::cast_slice(v));
			if let Some(sj) = &scene.props_sj {
				let attr: Vec<[u32; 2]> = (0..r.len() as u32).map(|j| [*s as u32, j]).collect();
				queue.write_buffer(sj, r.start as u64 * 8, bytemuck::cast_slice(&attr));
			}
		}
		put_model(&mut scene.props_model, &p);
		for (s, k, _) in &p.placed.slots {
			scene.props_rad[*s] = p.built.rad[*k];
		}
		let Plan { ranges, layout, .. } = p;
		scene.props_ranges = ranges;
		queue.write_buffer(&scene.props.ibuf, 0, bytemuck::cast_slice(&layout.indices));
		scene.props.draws = layout.draws;
		scene.slot_runs = layout.slot_runs;
		for (s, f) in layout.faces {
			scene.prop_faces[s] = f;
		}
		// As after a rebuild: nothing is masked for the clipper, the per-frame state starts over (`props_inst` empty: the
		// pose reuse forgets its entries, `set_props`).
		scene.props_inst = Vec::new();
		scene.props_pose = Vec::new();
		scene.props_shown = false;
		scene.props_alpha = false;
		scene.props_drawn = Vec::new();
		scene.props_vis = Vec::new();
		scene.props_late = Vec::new();
		scene.clip_masked = Vec::new();
		scene.clip_view = None;
		scene.clip_queue = Vec::new();
		true
	}
}

#[cfg(test)]
mod tests {
	use super::super::super::clip::PropFace;
	use super::*;

	fn rnd(s: &mut u64) -> u64 {
		*s ^= *s << 13;
		*s ^= *s >> 7;
		*s ^= *s << 17;
		*s
	}

	fn mesh(seed: &mut u64, keys: &[u32]) -> Mesh {
		let n = 3 + (rnd(seed) % 9) as usize;
		let nf = 1 + (rnd(seed) % 10) as usize;
		let x = (rnd(seed) % 97) as f32;
		let faces: Vec<(u32, [u32; 3])> = (0..nf).map(|i| (keys[(rnd(seed) % keys.len() as u64) as usize], [(i % n) as u32, ((i + 1) % n) as u32, ((i + 2) % n) as u32])).collect();
		let strip_phase = (0..nf).map(|i| if i % 3 == 0 { crate::mesh::NO_PHASE } else { (i % 2) as u8 }).collect();
		let positions = (0..n).map(|i| [i as f32 + x, 0.5 * i as f32, 2.0 - x * 0.1]).collect();
		Mesh { name: String::new(), positions, uvs: (0..n).map(|i| [i as f32 * 0.1, x * 0.01]).collect(), faces, colours: Vec::new(), lit: None, strip_phase, normals: Vec::new() }
	}

	/// A whole rebuild's runs and clippable faces (run-relative), as `prop_slots` makes them.
	fn runs_and_faces(ms: &[&Mesh], tex_slots: &HashMap<u32, usize>) -> (Vec<Vec<(u32, u32, u32)>>, Vec<Vec<PropFace>>) {
		let runs = super::super::super::shadowvol::slot_runs(ms);
		let mut faces = super::super::super::clip::replay_faces(ms, tex_slots);
		for (fs, rs) in faces.iter_mut().zip(&runs) {
			for f in fs.iter_mut() {
				let k = rs.partition_point(|x| x.1 + x.2 <= f.slot);
				f.run = k as u32;
				f.slot -= rs[k].1;
			}
		}
		(runs, faces)
	}

	/// A whole rebuild's draws and indices (`Gpu::batch` grouping: per key ascending, slots in order, contiguous vertices).
	fn batch(ms: &[&Mesh], tex_slots: &HashMap<u32, usize>) -> (Vec<Draw>, Vec<u32>) {
		let mut by_tex: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
		let mut base = 0u32;
		for m in ms {
			for &(k, f) in &m.faces {
				by_tex.entry(k).or_default().extend(f.map(|i| i + base));
			}
			base += m.positions.len() as u32;
		}
		let (mut idx, mut draws) = (Vec::new(), Vec::new());
		for (k, f) in by_tex {
			draws.push(Draw { inst: 0, cull: ((k >> 24) & 3) as u8, texture: tex_slots[&(k & crate::mobies::SLOT_MASK)], start: idx.len() as u32, count: f.len() as u32 });
			idx.extend(f);
		}
		(draws, idx)
	}

	/// The (slot, vertex in the slot) a buffer index names.
	fn owner(ranges: &[std::ops::Range<usize>], i: u32) -> (usize, usize) {
		let hits: Vec<usize> = (0..ranges.len()).filter(|&s| ranges[s].contains(&(i as usize))).collect();
		assert_eq!(hits.len(), 1, "index {i} in {} slots", hits.len());
		(hits[0], i as usize - ranges[hits[0]].start)
	}

	fn bytes(v: &[Vertex]) -> &[u8] {
		bytemuck::cast_slice(v)
	}

	#[test]
	fn a_slot_keeps_its_place_when_the_new_mesh_fits() {
		let ranges = [0..4, 4..6, 6..10, 10..12];
		let p = place(&[1, 2, 1, 3], &ranges, 15, &[1, 3], &[3, 5]);
		assert_eq!(p.slots, vec![(0, 0, 0..3), (2, 0, 6..9), (3, 1, 15..20)]);
		assert_eq!(p.end, 20);
		let p = place(&[1, 2, 1, 3], &ranges, 15, &[1], &[6]);
		assert_eq!(p.slots, vec![(0, 0, 15..21), (2, 0, 21..27)]);
		assert_eq!(p.end, 27);
		let p = place(&[1, 2], &ranges[..2], 6, &[9], &[6]);
		assert!(p.slots.is_empty() && p.end == 6);
	}

	/// Classes replaced by meshes with other faces, keys and vertex counts: every index names the same (slot, vertex) as the
	/// whole rebuild's (`regrow_props` from the new meshes) at the same place, each slot's vertices, radius and slot attribute
	/// are the rebuild's, and the draws, runs and every slot's clippable faces equal it; the live vertex ranges never overlap.
	#[test]
	fn a_replaced_class_draws_like_a_regrow() {
		let mut seed = 0x0f1e_2d3c_4b5a_6978u64;
		let mut tex_slots: HashMap<u32, usize> = HashMap::new();
		for k in 0..16u32 {
			for cull in [0, 1 << 24, 2 << 24] {
				tex_slots.insert((k | cull) & crate::mobies::SLOT_MASK, k as usize);
			}
		}
		let (keys_old, keys_new) = ([1u32, 2 | 1 << 24, 5], [7u32, 9 | 2 << 24, 3, 12, 5]);
		let (mut moved, mut kept) = (0, 0);
		for round in 0..300 {
			let old: HashMap<u32, Mesh> = (1..=5u32).map(|c| (c, mesh(&mut seed, &keys_old))).collect();
			let classes: Vec<u32> = (0..12).map(|_| 1 + (rnd(&mut seed) % 5) as u32).collect();
			let mut changed = vec![classes[(rnd(&mut seed) % 12) as usize], 1 + (rnd(&mut seed) % 5) as u32];
			changed.dedup();
			let mut new = old.clone();
			for c in &changed {
				new.insert(*c, mesh(&mut seed, &keys_new));
			}
			// The scene after a regrow from the old meshes, with some unused room after the vertices (an earlier replace).
			let ms_old: Vec<&Mesh> = classes.iter().map(|c| &old[c]).collect();
			let built_old = new_slots(&ms_old, 0);
			let pad = (round % 4) * 3;
			let mut model = built_old.verts.clone();
			model.extend(std::iter::repeat(<Vertex as bytemuck::Zeroable>::zeroed()).take(pad));
			let used = model.len();
			let mut sj = super::super::super::gpuskin::slot_attr(&built_old.ranges);
			sj.resize(used, [u32::MAX; 2]);
			let (_, mut prop_faces) = runs_and_faces(&ms_old, &tex_slots);
			let mut rad = built_old.rad.clone();
			let mut cf: HashMap<u32, ClassFaces> = old.iter().map(|(&c, m)| (c, ClassFaces::of(m))).collect();
			for c in &changed {
				cf.insert(*c, ClassFaces::of(&new[c]));
			}
			let meshes: Vec<&Mesh> = changed.iter().map(|c| &new[c]).collect();
			let order: Vec<usize> = (0..classes.len()).collect();
			let p = plan(&cf, &tex_slots, &classes, &built_old.ranges, &order, used, &changed, &meshes);
			// What `replace_props` writes.
			put_model(&mut model, &p);
			sj.resize(model.len(), [u32::MAX; 2]);
			for (s, k, r) in &p.placed.slots {
				for j in 0..r.len() {
					sj[r.start + j] = [*s as u32, j as u32];
				}
				rad[*s] = p.built.rad[*k];
				if r.start >= used {
					moved += 1;
				} else {
					kept += 1;
				}
			}
			for (s, f) in &p.layout.faces {
				prop_faces[*s] = f.clone();
			}
			// The reference: a whole rebuild from the new meshes.
			let ms_new: Vec<&Mesh> = classes.iter().map(|c| &new[c]).collect();
			let built_ref = new_slots(&ms_new, 0);
			let (ref_draws, ref_idx) = batch(&ms_new, &tex_slots);
			let (ref_runs, ref_faces) = runs_and_faces(&ms_new, &tex_slots);
			assert!(same_draws(&p.layout.draws, &ref_draws), "round {round}");
			assert_eq!(p.layout.slot_runs, ref_runs, "round {round}");
			assert_eq!(p.layout.indices.len(), ref_idx.len());
			for (a, b) in p.layout.indices.iter().zip(&ref_idx) {
				assert_eq!(owner(&p.ranges, *a), owner(&built_ref.ranges, *b), "round {round}");
			}
			let mut live: Vec<std::ops::Range<usize>> = p.ranges.clone();
			live.sort_unstable_by_key(|r| r.start);
			assert!(live.windows(2).all(|w| w[0].end <= w[1].start) && live.iter().all(|r| r.end <= model.len()), "round {round}");
			for s in 0..classes.len() {
				assert_eq!(bytes(&model[p.ranges[s].clone()]), bytes(&built_ref.verts[built_ref.ranges[s].clone()]), "round {round} slot {s}");
				assert!(p.ranges[s].clone().enumerate().all(|(j, v)| sj[v] == [s as u32, j as u32]), "round {round} slot {s}");
				assert_eq!(rad[s].to_bits(), built_ref.rad[s].to_bits(), "round {round} slot {s}");
				let (a, b) = (&prop_faces[s], &ref_faces[s]);
				assert_eq!(a.len(), b.len(), "round {round} slot {s}");
				for (x, y) in a.iter().zip(b) {
					assert_eq!((x.slot, x.run, x.phase, x.tex, x.cull), (y.slot, y.run, y.phase, y.tex, y.cull), "round {round} slot {s}");
					assert_eq!(x.idx.map(|i| owner(&p.ranges, i)), y.idx.map(|i| owner(&built_ref.ranges, i)), "round {round} slot {s}");
				}
			}
			assert_eq!(p.layout.faces.len(), classes.iter().filter(|c| changed.contains(c)).count());
		}
		assert!(moved > 0 && kept > 0, "moved {moved} kept {kept}: both placements must be exercised");
	}
}
