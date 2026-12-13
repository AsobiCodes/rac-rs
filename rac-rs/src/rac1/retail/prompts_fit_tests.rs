//! [b26 F] The legend fit rule: on every disc a button glyph at the head of a legend line becomes a key name that is never lost
//! (PAL / USA used to drop it for the "label alone"), and the line never runs past the box retail draws it in (retail clips the right
//! end of a too wide line at the box edge, notes/button_prompts.md). Synthetic lines only: glyph, space, label bytes of known width.
use super::*;
use crate::retail::menu_keys::{self, Screen, DEFAULT, MAP, MISSIONS};

fn labels(jp: bool) -> Vec<Vec<u8>> {
	let mut v = Vec::new();
	let fills: &[u8] = if jp { &[0xd2, 0x97, 0xbd] } else { b"Mi.W" };
	for &f in fills {
		for n in 1..=LEGEND_MAX_BYTES - 2 {
			v.push([&[b' '][..], &vec![f; n]].concat());
		}
	}
	// Mixed, sentence-like labels (narrow and wide letters, made up: no disc text in source).
	v.push(b" Abcdefghijk lmnopqr".to_vec());
	v.push(b" Abcdefghi jkl mnopqrs".to_vec());
	v
}

fn screens() -> Vec<Screen> {
	let mut v: Vec<Screen> = (0..=0x20).map(menu_keys::screen_of_id).collect();
	v.extend([MAP, MISSIONS].map(menu_keys::screen_of_id));
	v.extend([DEFAULT, Screen { id: 0x1f, confirm: crate::retail::mouse_menu::CIRCLE, alt: crate::retail::mouse_menu::CROSS, ..DEFAULT }]);
	v
}

fn check(jp: bool) {
	for sc in screens() {
		let ctx = Ctx { modern_camera: false, menu: Some(sc) };
		let box_px = legend_limit(sc.id);
		for glyph in [CROSS, CIRCLE, TRIANGLE, SQUARE] {
			for lab in labels(jp) {
				let raw = [&[glyph][..], &lab].concat();
				let o = substitute_text(&raw, ctx, 0).expect("a glyph line");
				let what = format!("jp {jp} screen {:#x} glyph {glyph:#x} label {:?}: {o:?}", sc.id, lab);
				assert!(o[0].is_ascii_graphic(), "no key name: {what}");
				assert!(!o.iter().any(|b| (CROSS..=LSTICK).contains(b)), "a glyph is left: {what}");
				// Independent of the code: the key name is what the output starts with; the label that stays is the longest whole-char
				// prefix that fits the box (a box clip only where retail clips: boxed screens), trailing spaces dropped after a cut.
				let name = o.iter().position(|&b| b == b' ').unwrap_or(o.len());
				let label = &raw[1..];
				let limit = if jp { box_px.max(text_px(label) + FONT_ADV_JP[glyph as usize] as u32) } else { box_px };
				let boxed = !menu_keys::is_dialog(&sc) && sc != menu_keys::VENDOR;
				let mut want = label.to_vec();
				if boxed {
					while !want.is_empty() && text_px(&o[..name]) + text_px(&want) > limit + 1 {
						want.pop();
					}
					if want.len() < label.len() {
						while want.last() == Some(&b' ') {
							want.pop();
						}
					}
				}
				assert_eq!(o, [&o[..name], &want[..]].concat(), "not the longest prefix that fits the {limit} px box: {what}");
			}
		}
	}
}

#[test]
fn pal_legend_lines_keep_the_key_and_fit_the_box() {
	let _g = crate::retail::pcopts::globals_guard();
	check(false);
}

#[test]
fn usa_legend_lines_keep_the_key_and_fit_the_box() {
	let _g = crate::retail::pcopts::globals_guard();
	crate::retail::disc::tests::as_usa(|| check(false));
}

#[test]
fn jp_legend_lines_keep_the_key_and_fit_the_box() {
	let _g = crate::retail::pcopts::globals_guard();
	crate::retail::disc::tests::as_jp(|| check(true));
}

/// 21 wide made-up letters (the shape of the Spanish PAL "continue without saving" line, no disc text in source): with any key name
/// the line is wider than every legend box.
const WIDE: &[u8] = b"MWMWMWMWM WMW MWMWMWM";

/// That line drawn by retail's own box: the key shows, the label's end is cut.
#[test]
fn a_wide_pal_label_keeps_its_key_and_loses_its_end() {
	let _g = crate::retail::pcopts::globals_guard();
	let raw = [&[CIRCLE, b' '][..], WIDE].concat();
	let o = substitute_text(&raw, Ctx { modern_camera: false, menu: Some(DEFAULT) }, 0).unwrap();
	assert!(o[0].is_ascii_graphic() && o.contains(&b' '), "{o:?}");
	assert!(text_px(&o) <= LEGEND_FIT_PX + 1, "{o:?}");
	assert!(o.windows(3).any(|w| w == b"MWM") && !o.ends_with(WIDE), "{o:?}");
}

/// B26 B M1: the same line drawn by the PC title mirror (`for_text`, which fits its own rows) keeps its key AND the whole label, on
/// the PAL New Game screen (Circle = the second button there) and on Japan's.
#[test]
fn the_title_mirror_keeps_the_whole_label() {
	let _g = crate::retail::pcopts::globals_guard();
	let new_game = Screen { id: 0x1f, alt: crate::retail::mouse_menu::CIRCLE, ..DEFAULT };
	let raw = [&[CIRCLE, b' '][..], WIDE].concat();
	for sc in [DEFAULT, new_game] {
		let ctx = Ctx { modern_camera: false, menu: Some(sc) };
		let o = mirror_text(&raw, ctx, 0).unwrap();
		assert!(o[0].is_ascii_graphic(), "a key name: {o:?}");
		assert!(o.ends_with(&[&b" "[..], WIDE].concat()), "the whole label: {o:?}");
		assert_ne!(substitute_text(&raw, ctx, 0).unwrap(), o, "retail's own box still cuts it");
		assert!(!drawn_fit(), "the flag is off after the call");
	}
}

/// B26 tour finding 1: a "continue without saving" line over the legend length (made-up 31 bytes, the German shape) names the MENU key of
/// the New Game screen (Tab) in the mirror, not the gameplay key of Circle.
#[test]
fn a_long_no_save_row_names_the_menu_key() {
	let _g = crate::retail::pcopts::globals_guard();
	let new_game = Screen { id: 0x1f, alt: crate::retail::mouse_menu::CIRCLE, ..DEFAULT };
	let ctx = Ctx { modern_camera: false, menu: Some(new_game) };
	let raw = [&[CIRCLE, b' '][..], b"Abcdefghi jklmnopqrstuvwxyzabcd"].concat();
	assert!(raw.len() > LEGEND_MAX_BYTES);
	let o = mirror_text(&raw, ctx, NO_SAVE_ID).unwrap();
	assert!(o.starts_with(b"Tab "), "{:?}", String::from_utf8_lossy(&o));
	let other = mirror_text(&raw, ctx, 0).unwrap();
	assert!(!other.starts_with(b"Tab "), "any other long line keeps the play key: {:?}", String::from_utf8_lossy(&other));
}

/// B26 B m1: Japan's cut never leaves a base kana without its voicing mark (made-up base 0x8a + mark 0xbd pairs).
#[test]
fn a_jp_cut_does_not_split_a_voiced_kana() {
	let _g = crate::retail::pcopts::globals_guard();
	crate::retail::disc::tests::as_jp(|| {
		let sc = Screen { id: 3, ..DEFAULT };
		let ctx = Ctx { modern_camera: false, menu: Some(sc) };
		for fill in 0..=8 {
			for n in 1..=3 {
				let mut raw = vec![CROSS, b' '];
				raw.extend(std::iter::repeat(0xd2).take(fill));
				for _ in 0..n {
					raw.extend([0x8a, 0xbd]);
				}
				assert!(raw.len() <= LEGEND_MAX_BYTES);
				let o = substitute_text(&raw, ctx, 0).unwrap();
				let tail = o.iter().rposition(|&b| b != b' ').map(|i| o[i]).unwrap();
				assert_ne!(tail, 0x8a, "a base without its mark at the end (fill {fill}, pairs {n}): {o:?}");
			}
		}
	});
}

/// B26 B m2: a highlight (0x0c .. 0x08) inside a legend line is measured, and a cut inside it keeps the closing mark.
#[test]
fn a_cut_inside_a_highlight_keeps_its_closing_mark() {
	let _g = crate::retail::pcopts::globals_guard();
	let ctx = Ctx { modern_camera: false, menu: Some(DEFAULT) };
	let mut raw = vec![CIRCLE, b' ', 0x0c];
	raw.extend(b"MWMWMWMWMWMWMWMWMW");
	raw.push(0x08);
	let o = substitute_text(&raw, ctx, 0).unwrap();
	assert!(text_px(&o) <= LEGEND_FIT_PX + 1, "text after the highlight start is measured and cut: {o:?}");
	assert_eq!(o.iter().filter(|&&b| b == 0x0c).count(), o.iter().filter(|&&b| b == 0x08).count(), "{o:?}");
}
