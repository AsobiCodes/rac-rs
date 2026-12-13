//! [JP gaps] Script mods on the Japanese disc: the binding's absolute (core) addresses go through the pack's mapper (omni_bind.rs `jp_abs`,
//! engine game_ext.rs `set_abs_map`, layout.rs `map_abs`). Pure: no disc switch (the mapper is installed on JP only, retail/worker.rs).
mod tests {
	use crate::omni::binding::Binding;
	use crate::omni::layout::map_abs;
	use crate::omni::window::in_window;
	use crate::omni_bind::{jp_abs, BINDING};

	/// Known JP core words [C] (NOTES_JP / disc.rs tests: hero position, level word); below 0x100000, the overlay part and the scratchpad
	/// stay as they are.
	#[test]
	fn jp_core_words() {
		assert_eq!(jp_abs(0x13_F3D0), Some(0x13_F4D0), "hero position");
		assert_eq!(jp_abs(0x15_ED84), Some(0x15_EE84), "level word");
		assert_eq!(jp_abs(0x13_F350), Some(0x13_F450), "hero base");
		assert_eq!(jp_abs(0x0008_0000), Some(0x0008_0000));
		assert_eq!(jp_abs(0x7000_0010), Some(0x7000_0010));
		let ov = crate::omni_bind::game().exe_data_end + 0x40;
		assert_eq!(jp_abs(ov), Some(ov), "the overlay part is the window's");
	}

	/// The binding as the JP host reads it: bases and field addresses moved by the core table, window fields untouched, no field lost.
	#[test]
	fn the_binding_through_the_jp_map() {
		let pal = Binding::parse(BINDING).unwrap();
		let jp = Binding::parse(&map_abs(BINDING, jp_abs).unwrap()).unwrap();
		assert_eq!(jp.base("hero", true), Some(0x13_F450));
		let addr = |b: &Binding, n: &str| b.fields.iter().find(|f| f.name == n).map(|f| f.ntsc).unwrap();
		assert_eq!(addr(&pal, "bolts"), 0x15_ED98);
		assert_eq!(addr(&jp, "bolts"), 0x15_EE98);
		assert_eq!(pal.fields.len(), jp.fields.len());
		for (p, j) in pal.fields.iter().zip(&jp.fields) {
			assert_eq!((p.base.as_deref(), p.offset), (j.base.as_deref(), j.offset), "{}", p.name);
			if p.ntsc == 0 {
				continue;
			}
			if in_window(p.ntsc) {
				assert_eq!(j.ntsc, p.ntsc, "{}: window addresses are the window mapper's", p.name);
			} else {
				assert_eq!(Some(j.ntsc), jp_abs(p.ntsc), "{}", p.name);
				assert_ne!(j.ntsc, 0, "{} falls in a hole of the JP core table", p.name);
			}
		}
	}

	/// A mapper that keeps every address keeps the binding's values (PAL / USA never install one; this is the format round trip).
	#[test]
	fn identity_map_keeps_the_binding() {
		let a = Binding::parse(BINDING).unwrap();
		let b = Binding::parse(&map_abs(BINDING, Some).unwrap()).unwrap();
		assert_eq!(a.bases, b.bases);
		let key = |b: &Binding| b.fields.iter().map(|f| (f.name.clone(), f.base.clone(), f.offset, f.pal, f.ntsc)).collect::<Vec<_>>();
		assert_eq!(key(&a), key(&b));
	}
}
