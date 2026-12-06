//! [b107 RV4-F3] The UI pass's instances kept from the last frame. An open page hands in the same draw list every display frame
//! until something on it changes; building the instances again (text shaping through the glyph cache) and uploading them would
//! give the same bytes. `Live::draw` keeps what it built with what it was built from: the prims, the window size (the UI scale, so
//! also the glyph sizes and every window position) and the picture set's generation (the picture UVs). The glyph cache only drops
//! slots on a scale change or inside a build, so the kept glyph UVs stay valid; the instance buffer is written by builds only. A
//! frame without a scene (`sleep`) drops the instance buffer, and with it this.
use super::gpu::{runs, Tex};
use super::instances::{self, Built};
use super::prim::{Prim, Rgba};

pub(super) struct Last {
	prims: Vec<Prim>,
	win: (u32, u32),
	pics: Option<u64>,
	/// What the frame reads off the built instances: the backdrop request, whether a picture or a skin-art piece is drawn, the runs.
	pub backdrop: Option<(f32, Rgba)>,
	pub image: bool,
	pub art: bool,
	pub runs: Vec<(Tex, u32, u32)>,
}

impl Last {
	pub fn new(prims: Vec<Prim>, win: (u32, u32), pics: Option<u64>, built: &Built) -> Last {
		let image = built.insts.iter().any(|i| i.q[2] == instances::K_IMAGE);
		let art = built.insts.iter().any(|i| i.q[2] == instances::K_ART);
		Last { prims, win, pics, backdrop: built.backdrop, image, art, runs: runs(&built.insts) }
	}

	/// Built from exactly this scene, window and picture set.
	pub fn matches(&self, prims: &[Prim], win: (u32, u32), pics: Option<u64>) -> bool {
		self.win == win && self.pics == pics && self.prims == prims
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::ui::instances::Inst;
	use crate::ui::prim::{Align, FontRole, Rect, TextRun};

	fn scene() -> Vec<Prim> {
		let text = TextRun { x: 4.0, y: 5.0, role: FontRole::Medium, px: 15.0, colour: Rgba::rgba(255, 255, 255, 1.0), align: Align::Left, max_w: 0.0, track: 0.0, text: "Options".into() };
		vec![Prim::RRect { rect: Rect::new(0.0, 0.0, 10.0, 10.0), radius: 2.0, fill: Rgba::rgba(1, 2, 3, 1.0), border: None }, Prim::Text(text)]
	}

	#[test]
	fn only_the_same_scene_window_and_picture_set_match() {
		let mut img = Inst::default();
		img.q[2] = instances::K_IMAGE;
		let built = Built { insts: vec![Inst::default(), img, img], backdrop: None };
		let last = Last::new(scene(), (1280, 720), Some(3), &built);
		assert!((last.image, last.art) == (true, false) && last.runs.len() == 2 && last.runs[1] == (Tex::Pic, 1, 3));
		assert!(last.matches(&scene(), (1280, 720), Some(3)), "the same scene matches");
		let mut moved = scene();
		if let Prim::Text(t) = &mut moved[1] {
			t.text = "Options ".into();
		}
		assert!(!last.matches(&moved, (1280, 720), Some(3)), "a changed text");
		assert!(!last.matches(&scene()[..1], (1280, 720), Some(3)), "a shorter scene");
		assert!(!last.matches(&scene(), (1281, 720), Some(3)), "another window size");
		assert!(!last.matches(&scene(), (1280, 720), Some(4)), "another picture set");
		assert!(!last.matches(&scene(), (1280, 720), None), "no picture set");
	}
}
