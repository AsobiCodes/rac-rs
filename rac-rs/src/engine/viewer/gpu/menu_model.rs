//! Scene-local menu meshes. Static previews use the vendor camera. A posed
//! preview already carries its rotation, so fit it facing the camera's +X.
use super::*;

// Keep posed keys separate from regular class IDs and the fixed hero slots.
pub(super) const POSED: u32 = 0x8000_0000;

impl Gpu {
	/// Clear this transient viewport even if no menu is drawn on the next frame.
	pub fn clear_posed_preview(&mut self) {
		if self.preview.is_some_and(|(key, ..)| key & POSED != 0) { self.preview = None; }
	}

	/// An immutable item and its texture keys live until scene unload.
	pub fn ensure_item_preview(&mut self, class: u16, load: impl FnOnce() -> Option<(Mesh, HashMap<u32, Texture>)>) -> bool {
		self.ensure_preview(u32::from(class), false, load)
	}

	/// Reuse one slot for a model whose shape can change between visits.
	/// Feed its returned key to set_preview_pose and the preview viewport.
	/// The caller owns its scene texture keys. Replace only on a shape or
	/// texture change, never for a new pose.
	pub fn ensure_posed_preview(&mut self, class: u16, replace: bool, load: impl FnOnce() -> Option<(Mesh, HashMap<u32, Texture>)>) -> Option<u32> {
		let id = POSED | u32::from(class);
		self.ensure_preview(id, replace, load).then_some(id)
	}

	// Shared with the static item preview in the R3 tree. The posed path
	// keeps a copy of the vertices for the existing animation upload.
	fn ensure_preview(&mut self, id: u32, replace: bool, load: impl FnOnce() -> Option<(Mesh, HashMap<u32, Texture>)>) -> bool {
		let Some(scene) = self.scene.as_ref() else { return false };
		if !replace && scene.previews.contains_key(&id) { return true; }
		let Some((mesh, textures)) = load() else { return false };
		if mesh.positions.is_empty() || mesh.faces.is_empty() { return false; }
		let mut keys: Vec<_> = mesh.faces.iter().map(|f| f.0 & crate::mobies::SLOT_MASK).collect();
		keys.sort_unstable();
		keys.dedup();
		if replace {
			for &tex in textures.keys() { self.replace_texture_slots(tex, &textures); }
		}
		self.add_texture_slots(&keys, &textures);
		let mut slots = self.scene.as_ref().unwrap().tex_slots.clone();
		let mut bind = Vec::new();
		let (batch, lo, hi, mut verts) = self.batch(&[&mesh], None, false, &textures, &mut bind, &mut slots);
		if !bind.is_empty() { return false; }
		let centre = [0, 1, 2].map(|i| (lo[i] + hi[i]) * 0.5);
		let radius = (0..3).map(|i| (hi[i] - lo[i]).powi(2)).sum::<f32>().sqrt() * 0.5;
		if !radius.is_finite() || radius <= 0.0 { return false; }
		for v in &mut verts {
			v.colour[3] = 0.0;
			v.light = Gpu::pack_light([0.25; 3], MENU_LIGHT_SLOT, MENU_LIGHT_SLOT, 0.0);
		}
		self.queue.write_buffer(&batch.vbuf, 0, bytemuck::cast_slice(&verts));
		let scene = self.scene.as_mut().unwrap();
		if id & POSED != 0 {
			scene.preview_triangles.insert(id, mesh.faces.iter().map(|(_, f)| *f).collect());
			scene.preview_models.insert(id, verts);
		}
		scene.previews.insert(id, (batch, centre, radius));
		true
	}
}
