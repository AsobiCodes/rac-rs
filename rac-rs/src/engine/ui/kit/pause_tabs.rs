//! Desktop destinations follow the game's rows. Never put a host index
//! into the game's own cursor, callback table or save data.
use super::page::MenuButton;
use crate::ui::T5;

pub const PC_OPTIONS: T5 = ["PC Options", "Options PC", "PC-Optionen", "Opciones de PC", "Opzioni PC"];
pub const ACHIEVEMENTS: T5 = ["Achievements", "Succès", "Erfolge", "Logros", "Obiettivi"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extra {
	Pc,
	Achievements,
}

pub const ORDER: [Extra; 2] = [Extra::Pc, Extra::Achievements];

impl Extra {
	pub fn at(i: usize, base: usize) -> Option<Self> {
		ORDER.get(i.checked_sub(base)?).copied()
	}

	pub fn index(self, base: usize) -> usize {
		base + ORDER.iter().position(|&t| t == self).expect("host destination")
	}

	pub fn label(self, lang: usize) -> &'static str {
		let names = match self {
			Self::Pc => PC_OPTIONS,
			Self::Achievements => ACHIEVEMENTS,
		};
		names[lang.min(4)]
	}
}

/// Host pages stay visible in a child, even when the child owns navigation.
pub fn append(menu: &mut Vec<MenuButton>, lang: usize, selected: Option<Extra>, live: bool) {
	if selected.is_some() {
		for tab in menu.iter_mut() {
			tab.selected = false;
		}
	}
	menu.extend(ORDER.map(|t| MenuButton { text: t.label(lang).to_owned(), selected: Some(t) == selected, live }));
}

/// Walk between a game's circular list and the appended PC pages. Return
/// (new host focus, consume direction, optional game row to drive). If the
/// game can wrap from its existing cursor, leave that single edge to it.
pub fn walk(sel: Option<Extra>, cur: usize, rows: usize, achievements: bool, forward: bool) -> (Option<Extra>, bool, Option<usize>) {
	if rows == 0 || cur >= rows { return (None, false, None); }
	let n = ORDER.len() - usize::from(!achievements);
	let total = rows + n;
	let from = sel.map_or(cur, |t| t.index(rows).min(total - 1));
	let to = if forward { (from + 1) % total } else { (from + total - 1) % total };
	if let Some(extra) = Extra::at(to, rows) {
		return (Some(extra), true, None);
	}
	if sel.is_none() { return (None, false, None); }
	if to == cur { return (None, true, None); }
	let wraps = if forward { cur == rows - 1 } else { cur == 0 };
	(None, !wraps, (!wraps).then_some(to))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn selection_and_hits_agree_with_different_game_row_counts() {
		for base in [0, 5, 7, 8, 9, 10] {
			for selected in [None, Some(Extra::Pc), Some(Extra::Achievements)] {
				let mut menu: Vec<_> = (0..base).map(|i| MenuButton { text: i.to_string(), selected: i == 0, live: true }).collect();
				append(&mut menu, 0, selected, false);
				assert_eq!(menu.len(), base + 2);
				assert_eq!(menu[base].text, "PC Options");
				assert_eq!(menu[base + 1].text, "Achievements");
				assert_eq!(menu.iter().filter(|b| b.selected).count(), usize::from(selected.is_some() || base > 0));
				for (i, tab) in menu.iter().enumerate() {
					assert_eq!(tab.live, i < base);
					if let Some(t) = Extra::at(i, base) {
						assert_eq!(t.index(base), i);
						assert_eq!(tab.selected, Some(t) == selected);
					} else {
						assert!(i < base);
					}
				}
				assert_eq!(Extra::at(menu.len(), base), None);
			}
		}
	}
}
