//! The four faces of the modern UI (Barlow Regular / Medium / SemiBold and Barlow Condensed SemiBold, SIL OFL 1.1, bundled from
//! `fonts/`), measuring and placing text. `FontMeasure` is the `kit::TextMeasure` the layout uses, so what the layout measures is
//! exactly what the renderer draws. Pure CPU: the parsed faces live in one `OnceLock`, widths are in em and scale with the size.
//! Latin (En, Fr, De, Es, It) in Barlow; no shaping, kerning comes from the font's own pairs. Rasterising is `glyph_cache.rs`.
//! [JP] Per-glyph fallback: a character the role's Barlow face lacks is measured and drawn from one Japanese face (Noto Sans JP
//! Medium, SIL OFL 1.1, `fonts/NotoSansJP-Medium-subset.ttf`, subset to the kana / punctuation of the PS2 kana sheet + ASCII; maker
//! `scratch_jp/jt/font/mk_subset.py`), at `FALLBACK_EM` of the em (squeezed by `CONDENSED_X` in the Condensed role), with no kerning
//! next to it. Every measure (`advance`, `kern`, `width`, `place`, `ellipsis_cut`) and the rasteriser (`outline`) take the same face, so
//! layout and drawing agree. A character Barlow has never reaches the fallback: Latin text measures and draws as before; Japanese-script
//! characters (`is_japanese`) use it on every disc, other characters Barlow lacks only while the Japanese UI is on.
use super::kit::TextMeasure;
use super::prim::FontRole;
use ab_glyph::{point, Font, FontRef, Glyph, GlyphId, OutlinedGlyph, PxScale};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

const REGULAR: &[u8] = include_bytes!("fonts/Barlow-Regular.ttf");
const MEDIUM: &[u8] = include_bytes!("fonts/Barlow-Medium.ttf");
const SEMI_BOLD: &[u8] = include_bytes!("fonts/Barlow-SemiBold.ttf");
const CONDENSED: &[u8] = include_bytes!("fonts/BarlowCondensed-SemiBold.ttf");
/// [JP] The fallback face (every kana, Japanese punctuation, ASCII; 305 glyphs, ~61 KB).
const FALLBACK: &[u8] = include_bytes!("fonts/NotoSansJP-Medium-subset.ttf");
/// [JP] The fallback's em as a fraction of the role's em: a kana fills ~0.9 of Noto's em, Barlow's capitals 0.7 of its own, so kana
/// at 0.9 em stand a little above the capitals, as kana stand beside Latin in Japanese print.
pub const FALLBACK_EM: f32 = 0.9;
/// [JP] Horizontal squeeze of fallback glyphs in the Condensed role (Barlow Condensed is ~0.85 of Barlow's width).
pub const CONDENSED_X: f32 = 0.85;

pub const ROLES: [FontRole; 4] = [FontRole::Regular, FontRole::Medium, FontRole::SemiBold, FontRole::Condensed];

/// Glyph ids and advances are tabulated for this range (Basic Latin, Latin-1, Latin Extended-A); other characters are looked up.
const TAB_LO: u32 = 0x20;
const TAB_HI: u32 = 0x180;

pub fn role_index(r: FontRole) -> usize {
	match r {
		FontRole::Regular => 0,
		FontRole::Medium => 1,
		FontRole::SemiBold => 2,
		FontRole::Condensed => 3,
	}
}

struct Face {
	font: FontRef<'static>,
	upem: f32,
	/// Ascent and descent (negative) in em.
	ascent: f32,
	descent: f32,
	/// Pixel scale of ab_glyph for an em of 1 px: ab_glyph's `PxScale` is the height (ascent - descent), not the em.
	height_per_em: f32,
	ids: Vec<GlyphId>,
	adv: Vec<f32>,
}

impl Face {
	fn new(data: &'static [u8]) -> Face {
		let font = FontRef::try_from_slice(data).expect("bundled font parses");
		let upem = font.units_per_em().unwrap_or(1000.0);
		let mut ids = Vec::new();
		let mut adv = Vec::new();
		for c in TAB_LO..TAB_HI {
			let id = font.glyph_id(char::from_u32(c).unwrap_or(' '));
			ids.push(id);
			adv.push(font.h_advance_unscaled(id) / upem);
		}
		Face {
			upem,
			ascent: font.ascent_unscaled() / upem,
			descent: font.descent_unscaled() / upem,
			height_per_em: font.height_unscaled() / upem,
			font,
			ids,
			adv,
		}
	}

	fn id(&self, c: char) -> GlyphId {
		let u = c as u32;
		if (TAB_LO..TAB_HI).contains(&u) { self.ids[(u - TAB_LO) as usize] } else { self.font.glyph_id(c) }
	}

	fn advance(&self, c: char) -> f32 {
		let u = c as u32;
		if (TAB_LO..TAB_HI).contains(&u) { self.adv[(u - TAB_LO) as usize] } else { self.font.h_advance_unscaled(self.font.glyph_id(c)) / self.upem }
	}
}

/// [JP] Japanese script (CJK punctuation, kana, ideographs, full / half-width forms): no PAL / USA text has it (their font tables
/// have no such glyph [I]), so the fallback face may draw it on every disc (Barlow drew the missing box for it before).
pub fn is_japanese(c: char) -> bool {
	matches!(c as u32, 0x3000..=0x30ff | 0x31f0..=0x31ff | 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff | 0xff00..=0xffef)
}

/// [JP] Whether the fallback face may serve `c`: always for Japanese script (on every disc: a mod string or name with kana on PAL /
/// USA is drawn from Noto, no missing box), any other character Barlow lacks only while the Japanese UI is on (`ui::ja::on`), so a
/// PAL / USA string keeps Barlow's missing box and its old measure for non-Japanese characters (review JP1 #3; b126 review B n2).
#[inline]
pub fn fallback_allowed(c: char) -> bool {
	is_japanese(c) || super::ja::on()
}

pub struct FontSet {
	faces: [Face; 4],
	/// [JP] Drawn for a character the role's face lacks (`uses_fallback`).
	fallback: Face,
}

thread_local! {
	/// Kerning pairs already looked up: (face, first glyph, second glyph) -> em. The font's pair table is slow to walk.
	static KERN: RefCell<HashMap<(u8, u16, u16), f32>> = RefCell::new(HashMap::new());
}

/// One placed run: the characters with the pen position before each (px, from the start of the run) and the run's width.
#[derive(Clone, Debug, Default)]
pub struct Placed {
	pub chars: Vec<(char, f32)>,
	pub width: f32,
}

impl FontSet {
	/// The parsed faces (parsed once, on first use).
	pub fn get() -> &'static FontSet {
		static SET: OnceLock<FontSet> = OnceLock::new();
		SET.get_or_init(|| FontSet {
			faces: [Face::new(REGULAR), Face::new(MEDIUM), Face::new(SEMI_BOLD), Face::new(CONDENSED)],
			fallback: Face::new(FALLBACK),
		})
	}

	fn face(&self, r: FontRole) -> &Face {
		&self.faces[role_index(r)]
	}

	/// The role's own (Barlow) face; for a glyph use `outline`, which also covers the fallback.
	pub fn font(&self, r: FontRole) -> &FontRef<'static> {
		&self.face(r).font
	}

	/// [JP] Whether `c` is drawn from the fallback face in role `r`: the role's face has no glyph for it, the fallback may serve it
	/// (`fallback_allowed`) and has one.
	pub fn uses_fallback(&self, r: FontRole, c: char) -> bool {
		self.face(r).id(c).0 == 0 && fallback_allowed(c) && self.fallback.id(c).0 != 0
	}

	/// [JP] Whether the fallback face has a glyph for `c`, whatever the switch (tests).
	pub fn fallback_has(&self, c: char) -> bool {
		self.fallback.id(c).0 != 0
	}

	/// [JP] Horizontal and vertical size of the fallback's em in units of the role's em.
	fn fallback_em(r: FontRole) -> (f32, f32) {
		(if r == FontRole::Condensed { FALLBACK_EM * CONDENSED_X } else { FALLBACK_EM }, FALLBACK_EM)
	}

	/// Whether `c` has a real glyph in role `r`, in its own face or the fallback (glyph 0 is the missing-character box).
	pub fn has(&self, r: FontRole, c: char) -> bool {
		self.face(r).id(c).0 != 0 || (fallback_allowed(c) && self.fallback.id(c).0 != 0)
	}

	/// Whether all four roles can draw `c` (own face or fallback).
	pub fn covers(&self, c: char) -> bool {
		ROLES.iter().all(|r| self.has(*r, c))
	}

	/// Advance of `c` in em.
	pub fn advance(&self, r: FontRole, c: char) -> f32 {
		if self.uses_fallback(r, c) {
			return self.fallback.advance(c) * Self::fallback_em(r).0;
		}
		self.face(r).advance(c)
	}

	/// [JP] The outline of `c` in role `r` at an em of `em_px` pixels, its width scaled by `xs`, the pen `sub_x` px right of the origin
	/// (baseline at y 0); None = no ink. The face is the one `advance` measured with.
	pub fn outline(&self, r: FontRole, c: char, em_px: f32, xs: f32, sub_x: f32) -> Option<OutlinedGlyph> {
		let (f, scale) = if self.uses_fallback(r, c) {
			let (fx, fy) = Self::fallback_em(r);
			let h = em_px * self.fallback.height_per_em;
			(&self.fallback, PxScale { x: h * fx * xs, y: h * fy })
		} else {
			let s = self.px_scale(r, em_px);
			(self.face(r), PxScale { x: s.x * xs, y: s.y })
		};
		f.font.outline_glyph(Glyph { id: f.id(c), scale, position: point(sub_x, 0.0) })
	}

	/// Kerning between two characters in em (negative = closer); none next to a fallback glyph.
	pub fn kern(&self, r: FontRole, a: char, b: char) -> f32 {
		let f = self.face(r);
		let (ia, ib) = (f.id(a), f.id(b)); // one lookup per character (review JP4 #9); the fallback is asked only for a missing glyph
		if (ia.0 == 0 && self.uses_fallback(r, a)) || (ib.0 == 0 && self.uses_fallback(r, b)) {
			return 0.0;
		}
		KERN.with(|k| *k.borrow_mut().entry((role_index(r) as u8, ia.0, ib.0)).or_insert_with(|| f.font.kern_unscaled(ia, ib) / f.upem))
	}

	/// Distance from the vertical centre of a line to its baseline, in em (CSS centres the content area ascent + descent).
	pub fn centre_to_baseline(&self, r: FontRole) -> f32 {
		let f = self.face(r);
		(f.ascent + f.descent) * 0.5
	}

	/// ab_glyph's scale for an em of `em_px` pixels.
	pub fn px_scale(&self, r: FontRole, em_px: f32) -> PxScale {
		PxScale::from(em_px * self.face(r).height_per_em)
	}

	/// Width of `text` at `px` without letter spacing (advances plus kerning).
	pub fn width(&self, r: FontRole, px: f32, text: &str) -> f32 {
		let mut em = 0.0;
		let mut prev: Option<char> = None;
		for c in text.chars() {
			if let Some(p) = prev {
				em += self.kern(r, p, c);
			}
			em += self.advance(r, c);
			prev = Some(c);
		}
		em * px
	}

	/// Places a run: pen positions in px from the run start, and the width including the letter spacing after every character
	/// (`track` in em; the same width `kit::text::run_width` gives the layout).
	pub fn place(&self, r: FontRole, px: f32, track: f32, text: &str) -> Placed {
		let mut out = Placed::default();
		let mut pen = 0.0;
		let mut prev: Option<char> = None;
		for c in text.chars() {
			if let Some(p) = prev {
				pen += self.kern(r, p, c) * px;
			}
			out.chars.push((c, pen));
			pen += (self.advance(r, c) + track) * px;
			prev = Some(c);
		}
		out.width = pen;
		out
	}

	/// `text` cut short and ended with an ellipsis so that the run fits `max_w` px: the longest proper prefix whose `place` width
	/// (with the ellipsis after it, kerning and letter spacing included) is at most `max_w`, else the ellipsis alone. One walk over
	/// the text with the same sums in the same order as `place`, so the result equals cutting one character at a time and placing
	/// the whole string again, without that loop's allocation per character.
	pub fn ellipsis_cut(&self, r: FontRole, px: f32, track: f32, text: &str, max_w: f32) -> String {
		const ELLIPSIS: char = '\u{2026}';
		let tail = (self.advance(r, ELLIPSIS) + track) * px;
		let mut keep = 0; // byte length of the longest prefix found to fit
		let mut pen = 0.0;
		let mut prev: Option<char> = None;
		for (at, c) in text.char_indices() {
			// The prefix `text[..at]` plus the ellipsis.
			let mut w = pen;
			if let Some(p) = prev {
				w += self.kern(r, p, ELLIPSIS) * px;
			}
			w += tail;
			if w <= max_w {
				keep = at;
			}
			if let Some(p) = prev {
				pen += self.kern(r, p, c) * px;
			}
			pen += (self.advance(r, c) + track) * px;
			prev = Some(c);
		}
		let mut cut = String::with_capacity(keep + ELLIPSIS.len_utf8());
		cut.push_str(&text[..keep]);
		cut.push(ELLIPSIS);
		cut
	}
}

/// The `TextMeasure` of the layout, backed by the bundled faces.
#[derive(Clone, Copy, Debug, Default)]
pub struct FontMeasure;

/// `FontMeasure` without the translation: the measure of a run that is already translated, whole (its chip pieces and key labels are
/// drawn as they are by `instances::build_with` after `ja::apply_prims`, so the layout must not translate them piece by piece:
/// review JP2 #2).
#[derive(Clone, Copy, Debug, Default)]
pub struct RawMeasure;

impl TextMeasure for RawMeasure {
	fn width(&self, role: FontRole, px: f32, text: &str) -> f32 {
		raw_width(role, px, text)
	}
}

/// Width of an already translated run: a run with button chips piece by piece (`inline`), untranslated.
pub fn raw_width(role: FontRole, px: f32, text: &str) -> f32 {
	if super::inline::has(text) {
		return super::inline::width(&RawMeasure, role, px, text); // a run with button chips (`inline`)
	}
	FontSet::get().width(role, px, text)
}

impl TextMeasure for FontMeasure {
	fn width(&self, role: FontRole, px: f32, text: &str) -> f32 {
		let text = &*super::ja::tr(text); // Japanese disc: the width of the Japanese words (`ui::ja`)
		raw_width(role, px, &super::ja::unkept(text))
	}
	/// Letter spacing is added per drawn character: the Japanese words' count on the Japanese disc (b128 J m1).
	fn drawn_chars(&self, text: &str) -> usize {
		super::ja::unkept(&super::ja::tr(text)).chars().count()
	}
	/// The bundled faces are fixed for the run (`FontSet::get`): its pages may be memoized.
	fn memo_key(&self) -> Option<u32> {
		Some(if super::ja::on() { 2 } else { 1 }) // `ui::ja` changes the answers
	}
}
