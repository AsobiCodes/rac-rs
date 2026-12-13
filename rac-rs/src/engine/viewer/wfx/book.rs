//! [PC] [b133 WA2] Weapon effects: the explosion flipbooks, made to the firebook's standard (firebook.rs: a real simulation, the colour
//! from a temperature in the shader). Each book is one layer of a second texture array of the kit (`Rg8Unorm`, `SIZE` x `SIZE`): an
//! `GRID` x `GRID` grid of 256 x 256 frames, row-major, top row first, R + G per texel:
//! - "fire":  R = the temperature seen (the shader's ramp input: one book for an orange and a blue blast), G = opacity. 64 frames of a
//!   3D-simulated burst: ignition, an expanding white-hot core, a rising rolling fireball with turbulent edges, cooling into soot; the
//!   last frames fade out (the smoke book carries on).
//! - "smoke": R = light (0 in its own shadow .. 1 lit from above), G = opacity. 64 frames of the same explosion's soot after the fire,
//!   the frame following the cloud: fades in, billows, rises and thins out.
//!   Made by rac-rs/tools/wfxbook/gen_blastbook.py (how-to in its head), shipped as zlib deflates baked into the exe, unpacked with their
//!   mips (opacity-weighted) on the kit's atlas worker (`atlas::build` makes them first).
//!
//! A part draws a book through its `Cell`: `layer` = `BASE` + 8 x palette + the book's index (`cell`); the shader (wfx.wgsl `book_rgb`)
//! blends the two nearest frames, mirrors a card by its own hash and colours it by the palette (`PAL_*`).

use super::rows::Cell;

/// Book layer size in texels.
pub(crate) const SIZE: u32 = 2048;
/// Frames per row and column.
pub(crate) const GRID: u32 = 8;
/// Frames of a book.
pub(crate) const FRAMES: u16 = (GRID * GRID) as u16;
/// Mip levels (2048 .. 64: a frame is 8 texels at the last).
pub(crate) const MIPS: u32 = 6;
/// The first `Cell::layer` value of a book card (below: the RGBA atlas layers).
pub(crate) const BASE: u8 = 64;
/// Palettes: the fire ramp, the cold (blue) ramp, the smoke shade (R = light).
pub(crate) const PAL_WARM: u8 = 0;
pub(crate) const PAL_COLD: u8 = 1;
pub(crate) const PAL_SMOKE: u8 = 2;

/// A book: a zlib deflate of `SIZE` x `SIZE` x 2 bytes.
pub(crate) struct BookDef {
	pub name: &'static str,
	pub data: &'static [u8],
}

/// The books (zlib 2.07 MB fire + 3.18 MB smoke in the exe; 2 x 8 MiB unpacked, 2 x 10.7 MiB with the mips on the GPU).
pub(crate) const BOOKS: &[BookDef] = &[
	BookDef { name: "fire", data: include_bytes!("art/blastbook_fire.rg.z") },
	BookDef { name: "smoke", data: include_bytes!("art/blastbook_smoke.rg.z") },
];

/// The card cell of book `name` in palette `pal` (None: no such book).
pub(crate) fn cell(name: &str, pal: u8) -> Option<Cell> {
	let i = BOOKS.iter().position(|b| b.name == name)?;
	Some(Cell { layer: BASE + 8 * pal + i as u8, first: 0, frames: FRAMES, grid: GRID as u8 })
}

/// A `Cell::layer` that names a book.
pub(crate) fn is_book(layer: u8) -> bool {
	layer >= BASE
}

/// The next mip of a `w` x `w` RG8 level: 2 x 2 boxes, the opacity averaged, R weighted by the opacity (no cold rim round the fire).
pub(crate) fn half(src: &[u8], w: u32) -> Vec<u8> {
	let h = w / 2;
	let mut out = vec![0u8; (h * h * 2) as usize];
	for y in 0..h {
		for x in 0..h {
			let (mut r, mut a, mut rr) = (0u32, 0u32, 0u32);
			for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
				let i = (((2 * y + dy) * w + 2 * x + dx) * 2) as usize;
				r += src[i] as u32 * src[i + 1] as u32;
				rr += src[i] as u32;
				a += src[i + 1] as u32;
			}
			let o = ((y * h + x) * 2) as usize;
			out[o] = if a > 0 { (r / a) as u8 } else { ((rr + 2) / 4) as u8 };
			out[o + 1] = ((a + 2) / 4) as u8;
		}
	}
	out
}

/// Every book's mip chain (book, then level).
pub(crate) type Chain = Vec<Vec<Vec<u8>>>;

fn build() -> Chain {
	let size = (SIZE * SIZE * 2) as usize;
	BOOKS
		.iter()
		.map(|b| {
			let raw = crate::texpack::inflate::zlib(b.data, size).ok().filter(|v| v.len() == size);
			if raw.is_none() {
				eprintln!("[wfx] book {} does not unpack: drawn empty", b.name);
			}
			let mut chain = vec![raw.unwrap_or_else(|| vec![0; size])];
			for m in 1..MIPS {
				let next = half(&chain[m as usize - 1], SIZE >> (m - 1));
				chain.push(next);
			}
			chain
		})
		.collect()
}

// [b134 EN] The chain lives only until the GPU upload (`release`): ~21 MiB of CPU copies the session never reads again. A later `chain`
// (a re-upload) decodes again.
static CHAIN: std::sync::Mutex<Option<std::sync::Arc<Chain>>> = std::sync::Mutex::new(None);

/// Every book.s mip chain (made on first use: the atlas worker asks first).
pub(crate) fn chain() -> std::sync::Arc<Chain> {
	let mut g = CHAIN.lock().unwrap_or_else(|e| e.into_inner());
	g.get_or_insert_with(|| std::sync::Arc::new(build())).clone()
}

/// Drops the CPU copy (after the GPU upload).
pub(crate) fn release() {
	*CHAIN.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
mod tests {
	use super::*;

	/// [b133 WA2] The books unpack to full size, the fire is hot and opaque somewhere, the smoke's first frame fades in, every frame's
	/// border is empty (no edge on a card), and the mips keep the temperature under the opacity.
	#[test]
	fn books_unpack_and_frames_are_clean() {
		let c = chain();
		assert_eq!(c.len(), BOOKS.len());
		let fr = SIZE / GRID;
		for (b, mips) in BOOKS.iter().zip(c.iter()) {
			assert_eq!(mips.len() as u32, MIPS);
			let l0 = &mips[0];
			assert_eq!(l0.len() as u32, SIZE * SIZE * 2, "{}", b.name);
			let at = |f: u32, x: u32, y: u32| {
				let (px, py) = ((f % GRID) * fr + x, (f / GRID) * fr + y);
				let i = ((py * SIZE + px) * 2) as usize;
				(l0[i], l0[i + 1])
			};
			for f in 0..FRAMES as u32 {
				for k in 0..fr {
					for (x, y) in [(k, 0), (k, fr - 1), (0, k), (fr - 1, k)] {
						assert_eq!(at(f, x, y).1, 0, "{} frame {f} border", b.name);
					}
				}
			}
			let peak = |f: u32| (0..fr * fr).map(|i| at(f, i % fr, i / fr)).fold((0u8, 0u8), |m, v| (m.0.max(v.0), m.1.max(v.1)));
			if b.name == "fire" {
				let (t, a) = peak(8);
				assert!(t > 240 && a > 240, "a white-hot opaque core early: {t} {a}");
				assert!(peak(FRAMES as u32 - 1).1 < 8, "the fire has faded by its last frame");
			} else {
				assert!(peak(0).1 < peak(12).1, "the smoke fades in");
			}
		}
		assert_eq!(half(&[200, 255, 0, 0, 0, 0, 0, 0], 2), vec![200, 64]);
		assert_eq!(cell("smoke", PAL_SMOKE).unwrap().layer, BASE + 16 + 1);
		assert!(cell("nothing", PAL_WARM).is_none() && is_book(BASE) && !is_book(BASE - 1));
	}
}
