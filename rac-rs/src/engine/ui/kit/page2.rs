//! [b100 E2a3] The page screen in Modern 2.0 (data and Modern 1.0 in `page.rs`; `page::layout` comes here under `skin::v2()`): the
//! same `PageLayout`, placed for the 2.0 look. The title's menu column keeps Modern 1.0's rectangles (drawn as chamfer bars); the
//! panel takes the 2.0 numbers (`GEO_V2_*`: inside the frame's grid area under the pause shell, beside the column on the title);
//! a dialog is a side-panel box with chamfer buttons (the first gold, the others cyan); the hint footer is centred at y 656. The
//! pause shell's tabs and header stay `shell.rs`'s (it follows the skin itself). Prims in `page2_draw.rs`; `PageLayout::hit` reads
//! these rectangles, so a click finds exactly what 2.0 draws. Nothing here knows a game.
use super::layout::LeadWhat;
use super::page::{line, menu_boxes, panel_box, ButtonBox, Dialog, DialogBox, PageLayout, PageScreen, PanelGeo, DIALOG_W};
use super::skin2;
use super::text::{run_width, upper, wrap, TextMeasure};
use crate::ui::input::Device;
use crate::ui::prim::{FontRole, Rect};
use crate::ui::skin::Skin;
use crate::ui::theme::{DESIGN_H, DESIGN_W};

/// The panel on the title (beside the menu column, Modern 1.0's place) and under the pause shell (the mockup's grid area, 611
/// wide at x 107: a short list at its top 187, a long list or cards from 160 just under the header bar, so the pause Options
/// list's 14 rows keep 30 units each; [b101 M2] with a caption (pause Options) they shrink to 28.3, floor 28). Both stop above the
/// hint footer (caps from y 646.5): the title's side panel (outset 16) ends by 644, the shell's rows by 632; cards shrink to fit
/// there (Modern 1.0's keep their size).
pub const GEO_V2_TITLE: PanelGeo = PanelGeo { x: 456.0, y: 116.0, cards_w: 776.0, rows_w: 560.0, low_y: 232.0, bottom: 628.0, fit_cards: true, min_row_h: 30.0 };
pub const GEO_V2_SHELL: PanelGeo = PanelGeo { x: 107.0, y: 160.0, cards_w: 611.0, rows_w: 611.0, low_y: 187.0, bottom: 652.0, fit_cards: true, min_row_h: 28.0 };
/// The hint footer's centre line (centred on the design width) and the footer note's place.
pub const HINT_Y: f32 = 656.0;
pub const FOOTER_X: f32 = 48.0;
pub const FOOTER_Y: f32 = 688.0;
/// The title column's bars: corner cut.
pub const MENU_CUT: f32 = 10.0;
/// The side panel drawn round the title's panel (its 9-slice border sits outside the cards / rows).
pub const PANEL_OUTSET: f32 = 16.0;
/// The dialog: padding inside the side panel, text size, line height, blank-line height.
pub const DIALOG_PAD: f32 = 44.0;
pub const DIALOG_PX: f32 = 17.0;
pub const DIALOG_LINE_H: f32 = 24.0;
pub const DIALOG_BLANK: f32 = 12.0;
/// Dialog buttons: height, gap above them and between them, the lead's height, the word's size and spacing, the smallest width,
/// the padding left of the lead, right of the word and between lead and word.
pub const BUTTON_H: f32 = 43.0;
pub const BUTTON_GAP_Y: f32 = 22.0;
pub const BUTTON_GAP: f32 = 16.0;
pub const BUTTON_LEAD_H: f32 = 22.0;
pub const BUTTON_PX: f32 = 17.0;
pub const BUTTON_TRACK: f32 = 0.03;
pub const BUTTON_MIN_W: f32 = 132.0;
pub const BUTTON_PAD_L: f32 = 14.0;
pub const BUTTON_PAD_R: f32 = 18.0;
pub const LEAD_GAP: f32 = 10.0;

/// The width the dialog's text may use.
pub fn dialog_inner() -> f32 {
	DIALOG_W - 2.0 * DIALOG_PAD
}

/// The room of a dialog button's word: from after its lead to the right padding.
pub fn button_room(b: &ButtonBox) -> (f32, f32) {
	(b.lead.rect.right() + LEAD_GAP, b.rect.right() - BUTTON_PAD_R)
}

fn button_what(s: &PageScreen, b: &super::page::DialogButton) -> LeadWhat {
	match s.device {
		Device::Pad => LeadWhat::Pad(b.symbol),
		Device::Keyboard => LeadWhat::Key(b.key.clone()),
	}
}

fn dialog_box(s: &PageScreen, d: &Dialog, m: &dyn TextMeasure) -> DialogBox {
	let mut texts: Vec<(String, f32)> = Vec::new();
	for l in &d.lines {
		if l.is_empty() {
			texts.push((String::new(), DIALOG_BLANK));
		}
		for w in wrap(m, FontRole::Medium, DIALOG_PX, l, dialog_inner()) {
			texts.push((w, DIALOG_LINE_H));
		}
	}
	let text_h: f32 = texts.iter().map(|t| t.1).sum();
	let btn_h = if d.buttons.is_empty() { 0.0 } else { BUTTON_GAP_Y + BUTTON_H };
	let h = DIALOG_PAD + text_h + btn_h + DIALOG_PAD;
	let rect = Rect::new((DESIGN_W - DIALOG_W) * 0.5, (DESIGN_H - h) * 0.5, DIALOG_W, h);
	let mut y = rect.y + DIALOG_PAD;
	let mut lines = Vec::new();
	for (t, lh) in texts {
		lines.push(line(&t, rect.cx(), y + lh * 0.5));
		y += lh;
	}
	let whats: Vec<LeadWhat> = d.buttons.iter().map(|b| button_what(s, b)).collect();
	let words: Vec<String> = d.buttons.iter().map(|b| upper(&b.text)).collect();
	let widths: Vec<f32> = whats
		.iter()
		.zip(&words)
		.map(|(wh, t)| {
			let lead_w = skin2::place_leads(m, std::slice::from_ref(wh), 0.0, 0.0, BUTTON_LEAD_H).1;
			(BUTTON_PAD_L + lead_w + LEAD_GAP + run_width(m, FontRole::Condensed, BUTTON_PX, t, BUTTON_TRACK) + BUTTON_PAD_R).max(BUTTON_MIN_W)
		})
		.collect();
	let total: f32 = widths.iter().sum::<f32>() + BUTTON_GAP * d.buttons.len().saturating_sub(1) as f32;
	let mut x = rect.cx() - total * 0.5;
	let mut buttons = Vec::new();
	for ((wh, t), bw) in whats.iter().zip(&words).zip(widths) {
		let r = Rect::new(x, y + BUTTON_GAP_Y, bw, BUTTON_H);
		let (ls, end) = skin2::place_leads(m, std::slice::from_ref(wh), r.x + BUTTON_PAD_L, r.cy(), BUTTON_LEAD_H);
		// The word centred in the room right of the lead (= at `end + LEAD_GAP` when the button has its natural width).
		let cx = (end + LEAD_GAP + r.right() - BUTTON_PAD_R) * 0.5;
		buttons.push(ButtonBox { rect: r, lead: ls[0].clone(), text: line(t, cx, r.cy()) });
		x += bw + BUTTON_GAP;
	}
	DialogBox { rect, lines, buttons }
}

/// [JP b21 K] `GEO_V2_SHELL` for `panel`: a pause-shell panel has no side panel beside it, so on a window wider than 16:9 it moves
/// toward the window's middle (`skin2::solo_shift`; unchanged at 16:9, 16:10 and 4:3). `layout`, the draw and `hit` share it.
pub fn shell_geo(panel: &super::page::Panel) -> PanelGeo {
	let w = match panel {
		super::page::Panel::Cards { .. } => GEO_V2_SHELL.cards_w,
		_ => GEO_V2_SHELL.rows_w,
	};
	PanelGeo { x: GEO_V2_SHELL.x + skin2::solo_shift(w), ..GEO_V2_SHELL }
}

/// `page::layout` in Modern 2.0.
pub fn layout(s: &PageScreen, m: &dyn TextMeasure) -> PageLayout {
	let (menu, shell, geo) = match &s.shell {
		Some(sh) => {
			let (tabs, sb) = super::shell::place_in(s, sh, m, Skin::V2);
			(tabs, Some(sb), shell_geo(&s.panel))
		}
		None => (menu_boxes(s), None, GEO_V2_TITLE),
	};
	PageLayout {
		menu,
		panel: panel_box(s, m, geo),
		dialog: s.dialog.as_ref().map(|d| dialog_box(s, d, m)),
		hints: skin2::hint_boxes(m, &s.hints, s.device, s.glyphs, DESIGN_W * 0.5, HINT_Y),
		footer: (!s.footer.is_empty()).then(|| line(&s.footer, FOOTER_X, FOOTER_Y)),
		shell,
		skin: Skin::V2,
	}
}
