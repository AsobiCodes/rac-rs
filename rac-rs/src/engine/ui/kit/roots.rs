//! Shared title and pause screens. Each game supplies its available actions,
//! localized row names, selection and live game state. Both skins and mouse
//! hit testing consume the same button list, including in subpages.
use super::data::{Hint, HintKind};
use super::page::{MenuButton, PageScreen};
use super::shell::Shell;
use crate::ui::input::{Device, GlyphSet};
use crate::ui::T5;

pub const PAUSED: T5 = ["Paused", "Pause", "Pause", "Pausa", "Pausa"];
pub const SITE: T5 = ["Current site", "Site actuel", "Aktueller Ort", "Sitio actual", "Sito attuale"];
pub const SELECT: T5 = ["Select", "Choisir", "Wählen", "Elegir", "Scegli"];
pub const BACK: T5 = ["Back", "Retour", "Zurück", "Volver", "Indietro"];
pub use super::pause_tabs::PC_OPTIONS;

#[derive(Clone, Copy, Debug, Default)]
pub struct Look {
	pub lang: usize,
	pub device: Device,
	pub glyphs: GlyphSet,
}

pub fn header(lang: usize, site: String, bolts: u32) -> Shell {
	let l = lang.min(4);
	Shell {
		label: PAUSED[l].into(),
		site_label: if site.is_empty() { String::new() } else { SITE[l].into() },
		site,
		bolts: bolts.to_string(),
		no_tab_keys: false,
	}
}

impl Look {
	pub fn hints(self, back: HintKind) -> Vec<Hint> {
		let l = self.lang.min(4);
		vec![Hint { kind: HintKind::Change, text: SELECT[l].into() }, Hint { kind: back, text: BACK[l].into() }]
	}

	pub fn title(self, labels: impl IntoIterator<Item = String>, sel: usize, live: bool) -> PageScreen {
		let menu = labels.into_iter().enumerate().map(|(i, text)| MenuButton { text, selected: i == sel, live }).collect();
		PageScreen { menu, hints: self.hints(HintKind::Back), device: self.device, glyphs: self.glyphs, ..Default::default() }
	}

	pub fn pause(self, menu: Vec<MenuButton>, shell: Shell) -> PageScreen {
		PageScreen { menu, shell: Some(shell), hints: self.hints(HintKind::Back), device: self.device, glyphs: self.glyphs, ..Default::default() }
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::ui::font::FontMeasure;
	use crate::ui::kit::{page::PageHit, page_draw};
	use crate::ui::skin::{scoped, Skin};

	#[test]
	fn title_column_and_pause_tabs_have_distinct_hits() {
		for skin in [Skin::V1, Skin::V2] {
			scoped(skin, || {
				let look = Look::default();
				let page = look.title((0..5).map(|i| format!("Row {i}")), 1, true);
				let (layout, _) = page_draw::frame(&page, &FontMeasure);
				assert!(layout.shell.is_none());
				for i in 0..5 {
					assert_eq!(layout.hit(&page, 176.0, 264.0 + 72.0 * i as f32), PageHit::Menu(i));
				}
				let pause = look.pause(page.menu, header(0, "Home".into(), 18884));
				assert_eq!(pause.shell.as_ref().unwrap().bolts, "18884");
				assert!(page_draw::frame(&pause, &FontMeasure).0.shell.is_some());
			});
		}
	}

	#[test]
	fn a_challenge_and_both_host_tabs_fit_with_long_labels_and_bolt_counts() {
		use crate::ui::kit::text::FixedAdvance;
		let labels = ["End Challenge", "Missions", "Weapons", "Gadgets", "Quick Select", "Items",
			"Options", "Help", "Special", "PC Options", "Achievements"];
		for skin in [Skin::V1, Skin::V2] {
			scoped(skin, || {
				let look = Look::default();
				let tabs = look.title(labels.map(str::to_owned), 10, true).menu;
				let pause = look.pause(tabs, header(1, "Starship Phoenix".into(), 999999999));
				for measure in [&FontMeasure as &dyn crate::ui::kit::text::TextMeasure, &FixedAdvance(0.7)] {
					let l = page_draw::frame(&pause, measure).0;
					let shell = l.shell.as_ref().unwrap();
					for (i, tab) in l.menu.iter().enumerate() {
						assert!(tab.bar.w > 0.0);
						assert_eq!(l.hit(&pause, tab.rect.cx(), tab.rect.cy()), PageHit::Menu(i));
					}
					let last = l.menu.last().unwrap().rect;
					assert!(last.right() < shell.chip.x);
					if let Some(head) = &shell.v2 {
						assert!(head.caps.last().unwrap().rect.right() < shell.chip.x);
					}
				}
			});
		}
	}
}
