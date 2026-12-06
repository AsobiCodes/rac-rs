//! [b116 C2] The game's item pictures without their coloured square (user 2026-12-05 on the Modern 2.0 hexagons: "the icons in rac 1 look
//! really bad with this coloured bg", then "just delete the coloured bg"). Every menu icon of the disc (item sheets 0xea60 + id, frame 0;
//! format_tests/hud.rs `item_icons_every_level`) is a black glyph on a coloured square (yellow, orange, blue, green, red, purple by kind)
//! whose brightness runs in a gradient across it, and many glyphs touch the square's edge. `bare` finds the square on the border (one
//! colour shade, any brightness), fits its brightness as a plane over the picture, and keeps only what is much darker than that plane
//! there (the glyph) or [b117] much brighter (the shop row's white "AMMO" letters), drawn white so it reads on the dark 2.0 plates. The Modern 2.0 pages (modern_menu/icons.rs `draw` under `skin::v2`)
//! and the mods' item icons (hudart.rs `publish_omni`) use the copy; Modern 1.0 and the game's own HUD keep the disc's pictures. A picture
//! without such a square (a dark or see-through border, a texture pack's art) has no copy: it is drawn as it is.
use crate::level::Texture;

/// A border pixel this bright (luminance 0..255) or more can be square; darker ones are glyph (or no square at all).
const MIN_LUM: f32 = 48.0;
/// At least this part of the border must be opaque and that bright, else the picture has no square.
const LIGHT_SHARE: f32 = 0.3;
/// At least this part of those light border pixels must be the square's shade (`SAME_SHADE`), else it is a picture, not a square.
const SAME_SHARE: f32 = 0.8;
/// Largest distance of a pixel's shade (r, g, b over r + g + b) from the border's median shade that still counts as the square.
const SAME_SHADE: f32 = 0.1;
/// A pixel at most this part of the square's brightness there is all glyph, ...
const GLYPH_HI: f32 = 0.35;
/// ... from this part on it is all square (gone); in between the glyph's soft edge.
const SQUARE_LO: f32 = 0.7;
/// [b117] A pixel this much brighter than the square starts to be glyph too (white): the shop row's "AMMO" letters (frame 2, white on
/// the square, about 3.1 .. 3.6 x its brightness) and light glyphs; the disc's squares themselves stay under 1.5 x their plane. ...
const LIGHT_LO: f32 = 1.5;
/// ... and from this part on it is all glyph.
const LIGHT_HI: f32 = 1.9;
/// [b117] A copy with less than this part of its pixels at least half opaque is no icon: the coloured original is drawn.
const MIN_GLYPH: f32 = 0.02;

fn lum(c: [f32; 3]) -> f32 {
	0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}

fn rgb(p: &[u8; 4]) -> [f32; 3] {
	[p[0], p[1], p[2]].map(f32::from)
}

fn shade(c: [f32; 3]) -> [f32; 3] {
	let s = (c[0] + c[1] + c[2]).max(1.0);
	c.map(|v| v / s)
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
	((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
	let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
	t * t * (3.0 - 2.0 * t)
}

/// Least squares `lum = k0 + k1 x + k2 y` over `pts` (x, y in 0..1); the mean as a flat plane when the points do not span the picture.
fn fit_plane(pts: &[(f64, f64, f64)]) -> [f32; 3] {
	let mut s = [[0.0f64; 3]; 3];
	let mut r = [0.0f64; 3];
	for &(x, y, l) in pts {
		let f = [1.0, x, y];
		for i in 0..3 {
			r[i] += f[i] * l;
			for j in 0..3 {
				s[i][j] += f[i] * f[j];
			}
		}
	}
	let det = |m: &[[f64; 3]; 3]| m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
	let d = det(&s);
	if d.abs() < 1e-9 {
		return [(r[0] / s[0][0].max(1.0)) as f32, 0.0, 0.0];
	}
	std::array::from_fn(|c| {
		let mut m = s;
		for (row, v) in m.iter_mut().zip(r) {
			row[c] = v;
		}
		(det(&m) / d) as f32
	})
}

/// The square's brightness plane (`fit_plane`, x and y in 0..1 over the picture), if the border is such a square.
fn square_plane(t: &Texture) -> Option<[f32; 3]> {
	let amax = t.rgba.iter().map(|p| p[3]).max().filter(|&a| a > 0)?;
	let (w, h) = (t.w, t.h);
	let border = (0..w).flat_map(|x| [(x, 0), (x, h - 1)]).chain((1..h - 1).flat_map(|y| [(0, y), (w - 1, y)]));
	let n = 2 * w + 2 * (h - 2);
	let light: Vec<(f64, f64, [f32; 3])> = border
		.filter_map(|(x, y)| {
			let p = t.rgba[y * w + x];
			(2 * p[3] as u32 >= amax as u32 && lum(rgb(&p)) >= MIN_LUM).then(|| (x as f64 / (w - 1) as f64, y as f64 / (h - 1) as f64, rgb(&p)))
		})
		.collect();
	if (light.len() as f32) < LIGHT_SHARE * n as f32 {
		return None;
	}
	let med: [f32; 3] = std::array::from_fn(|c| {
		let mut v: Vec<f32> = light.iter().map(|l| shade(l.2)[c]).collect();
		v.sort_by(f32::total_cmp);
		v[v.len() / 2]
	});
	// [b117] the plane over the square's own shade only: white letters on the border (frame 2's "AMMO") would lift it
	let same: Vec<(f64, f64, f64)> = light.iter().filter(|l| dist(shade(l.2), med) < SAME_SHADE).map(|l| (l.0, l.1, f64::from(lum(l.2)))).collect();
	if (same.len() as f32) < SAME_SHARE * light.len() as f32 {
		return None;
	}
	Some(fit_plane(&same))
}

/// `t` without its coloured square, the glyph white (alpha kept in the picture's own scale); None = no square (draw `t`).
/// [b117] The glyph is what is much darker than the square there OR much brighter (`LIGHT_LO`: the shop row's "AMMO" letters, build
/// 116 cut them away and left their soft edges as specks); a copy with almost nothing left (`MIN_GLYPH`) is None too.
pub(super) fn bare(t: &Texture) -> Option<Texture> {
	if t.w < 4 || t.h < 4 || t.rgba.len() != t.w * t.h {
		return None;
	}
	let k = square_plane(t)?;
	let (w, h) = (t.w, t.h);
	let rgba: Vec<[u8; 4]> = t
		.rgba
		.iter()
		.enumerate()
		.map(|(i, p)| {
			let (x, y) = ((i % w) as f32 / (w - 1) as f32, (i / w) as f32 / (h - 1) as f32);
			let square = (k[0] + k[1] * x + k[2] * y).max(MIN_LUM);
			let r = lum(rgb(p)) / square;
			let glyph = (1.0 - smoothstep(GLYPH_HI, SQUARE_LO, r)).max(smoothstep(LIGHT_LO, LIGHT_HI, r));
			[255, 255, 255, (glyph * f32::from(p[3])).round() as u8]
		})
		.collect();
	let amax = t.rgba.iter().map(|p| p[3]).max().unwrap_or(0);
	let kept = rgba.iter().filter(|p| 2 * u32::from(p[3]) >= u32::from(amax)).count();
	if (kept as f32) < MIN_GLYPH * (w * h) as f32 {
		return None;
	}
	Some(Texture { w, h, rgba })
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A `side` x `side` square of colour `bg` (alpha 0x80, the disc's opaque) with a black glyph in the middle half.
	fn icon(side: usize, bg: [u8; 3]) -> Texture {
		let rgba = (0..side * side)
			.map(|i| {
				let (x, y) = (i % side, i / side);
				let inner = (side / 4..3 * side / 4).contains(&x) && (side / 4..3 * side / 4).contains(&y);
				if inner { [0, 0, 0, 0x80] } else { [bg[0], bg[1], bg[2], 0x80] }
			})
			.collect();
		Texture { w: side, h: side, rgba }
	}

	/// `t`'s square pixels (not black) scaled by `k(x, y)` (a brightness gradient).
	fn graded(mut t: Texture, k: impl Fn(usize, usize) -> f32) -> Texture {
		let w = t.w;
		for (i, p) in t.rgba.iter_mut().enumerate() {
			if p[0] != 0 {
				let f = k(i % w, i / w);
				for c in 0..3 {
					p[c] = (f32::from(p[c]) * f).min(255.0) as u8;
				}
			}
		}
		t
	}

	#[test]
	fn the_square_goes_and_the_glyph_turns_light() {
		for bg in [[96, 104, 216], [224, 212, 108], [96, 208, 104], [216, 96, 96], [200, 150, 90]] {
			let t = icon(32, bg);
			let b = bare(&t).expect("a coloured square");
			assert_eq!((b.w, b.h), (32, 32));
			assert_eq!(b.rgba[0][3], 0, "{bg:?}: the corner (square) is see-through");
			assert_eq!(b.rgba[2 * 32 + 16][3], 0, "{bg:?}: the square above the glyph too");
			assert_eq!(b.rgba[16 * 32 + 16], [255, 255, 255, 0x80], "{bg:?}: the glyph is white with the disc's opaque alpha");
		}
	}

	#[test]
	fn a_shaded_square_still_goes_and_a_glyph_on_the_border_is_no_problem() {
		let mut t = graded(icon(32, [96, 104, 216]), |_, y| 0.88 + 0.24 * y as f32 / 31.0); // top 12 % darker, bottom 12 % lighter
		for x in 0..8 {
			t.rgba[x] = [0, 0, 0, 0x80]; // a quarter of the top edge is glyph
		}
		let b = bare(&t).expect("still a square");
		assert!(b.rgba.iter().enumerate().filter(|(i, _)| t.rgba[*i][0] != 0).all(|(_, p)| p[3] == 0), "the whole shaded square is gone");
		assert_eq!(b.rgba[3][3], 0x80, "the glyph on the edge stays");
	}

	#[test]
	fn a_strong_gradient_and_a_glyph_over_much_of_the_border_still_go() {
		// The disc's green and blue squares: about 0.6 .. 1.3 of their mean brightness corner to corner; glyphs over a whole edge.
		let mut t = graded(icon(32, [70, 150, 72]), |x, y| 0.6 + 0.7 * (x + y) as f32 / 62.0);
		for i in 0..32 {
			t.rgba[i * 32] = [0, 0, 0, 0x80]; // the whole left edge
			t.rgba[i * 32 + 1] = [0, 0, 0, 0x80];
		}
		for x in 0..16 {
			t.rgba[x] = [0, 0, 0, 0x80]; // half the top edge
		}
		let b = bare(&t).expect("still a square");
		assert!(b.rgba.iter().enumerate().filter(|(i, _)| t.rgba[*i][0] != 0).all(|(_, p)| p[3] == 0), "the graded square is gone");
		assert!(b.rgba.iter().enumerate().filter(|(i, _)| t.rgba[*i][0] == 0).all(|(_, p)| *p == [255, 255, 255, 0x80]), "the glyph stays, white");
	}

	#[test]
	fn no_square_no_copy() {
		assert!(bare(&icon(32, [20, 20, 30])).is_none(), "a dark border is no coloured square");
		let mut clear = icon(32, [96, 104, 216]);
		for p in clear.rgba.iter_mut().filter(|p| p[0] != 0) {
			p[3] = 0;
		}
		assert!(bare(&clear).is_none(), "a see-through border");
		let mut busy = icon(32, [96, 104, 216]);
		for (i, p) in busy.rgba.iter_mut().enumerate() {
			*p = [(i * 37 % 256) as u8, (i * 91 % 256) as u8, (i * 53 % 256) as u8, 0x80];
		}
		assert!(bare(&busy).is_none(), "a picture (a pack's art) is no square");
		assert!(bare(&Texture { w: 2, h: 2, rgba: vec![[200, 0, 0, 0x80]; 4] }).is_none(), "too small");
	}

	/// [b117] The shop row's frame 2: white "AMMO" letters on the square's lower band (also on its bottom edge) stay, white, like
	/// the black glyph; the square around both goes and its plane is not lifted by the letters on the border.
	#[test]
	fn white_letters_on_the_square_stay_as_glyph() {
		let mut t = graded(icon(32, [96, 104, 216]), |x, y| 0.85 + 0.3 * (x + y) as f32 / 62.0);
		let letters = |x: usize, y: usize| (26..32).contains(&y) && (3..29).contains(&x) && x % 3 != 0;
		for (i, p) in t.rgba.iter_mut().enumerate() {
			if letters(i % 32, i / 32) {
				*p = [255, 255, 255, 0x80];
			}
		}
		let b = bare(&t).expect("still a square");
		for (i, p) in b.rgba.iter().enumerate() {
			let (x, y) = (i % 32, i / 32);
			let want = if letters(x, y) || t.rgba[i][0] == 0 { 0x80 } else { 0 };
			assert_eq!(p[3], want, "pixel ({x}, {y})");
		}
	}

	/// [b117] A light glyph (brighter than its square) is kept as the glyph; a square with nothing on it gives no copy at all.
	#[test]
	fn a_light_glyph_stays_and_an_empty_square_gives_no_copy() {
		let mut t = icon(32, [90, 100, 200]);
		for p in t.rgba.iter_mut().filter(|p| p[0] == 0) {
			*p = [235, 240, 255, 0x80];
		}
		let b = bare(&t).expect("a square");
		assert_eq!(b.rgba[16 * 32 + 16], [255, 255, 255, 0x80], "the light glyph stays");
		assert_eq!(b.rgba[0][3], 0, "the square goes");
		let mut plain = icon(32, [90, 100, 200]);
		for p in plain.rgba.iter_mut() {
			*p = [90, 100, 200, 0x80];
		}
		assert!(bare(&plain).is_none(), "nothing left: draw the original");
	}
}
