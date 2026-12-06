//! [b79 P3] PNG decoding for the mods' own images (draw_images.rs): straight 8-bit RGBA, the file's alpha as it is (0 = clear, 255 = solid).
//! texpack/png.rs decodes texture-pack files on the PS2 alpha scale (alpha x 2), which would turn a mod's half-clear pixel solid.
//! Reads grey, grey + alpha, RGB, RGBA and palette files of 1..16 bits, not interlaced (the same set as texpack/png.rs).

use crate::texpack::inflate;

const SIG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

/// The largest side a mod image may have.
pub const MAX_SIDE: u32 = 4096;

fn be32(b: &[u8]) -> u32 {
	u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

/// Width and height from the first 24 bytes of a PNG file, or None.
pub fn peek(head: &[u8]) -> Option<(u32, u32)> {
	if head.get(..8) != Some(&SIG[..]) || head.get(12..16) != Some(b"IHDR") || head.len() < 24 {
		return None;
	}
	Some((be32(&head[16..]), be32(&head[20..])))
}

struct Head {
	w: usize,
	h: usize,
	depth: usize,
	kind: u8,
}

impl Head {
	fn channels(&self) -> usize {
		match self.kind {
			0 | 3 => 1,
			2 => 3,
			4 => 2,
			_ => 4,
		}
	}

	fn row_bytes(&self) -> usize {
		(self.w * self.channels() * self.depth).div_ceil(8)
	}
}

fn unfilter(h: &Head, raw: &[u8]) -> Result<Vec<u8>, String> {
	let (row, bpp) = (h.row_bytes(), (h.channels() * h.depth).div_ceil(8));
	if raw.len() < (row + 1) * h.h {
		return Err("image data too short".into());
	}
	let mut out = vec![0u8; row * h.h];
	for y in 0..h.h {
		let f = raw[y * (row + 1)];
		let src = &raw[y * (row + 1) + 1..(y + 1) * (row + 1)];
		let (before, cur) = out.split_at_mut(y * row);
		let prev = if y > 0 { Some(&before[(y - 1) * row..]) } else { None };
		for x in 0..row {
			let a = if x >= bpp { cur[x - bpp] as i32 } else { 0 };
			let b = prev.map_or(0, |p| p[x] as i32);
			let c = if x >= bpp { prev.map_or(0, |p| p[x - bpp] as i32) } else { 0 };
			let add = match f {
				0 => 0,
				1 => a,
				2 => b,
				3 => (a + b) / 2,
				4 => {
					let p = a + b - c;
					let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
					if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c }
				}
				_ => return Err("bad row filter".into()),
			};
			cur[x] = src[x].wrapping_add(add as u8);
		}
	}
	Ok(out)
}

/// Sample `i` of a row as 0..255 (or the palette index for `index`).
fn sample(row: &[u8], i: usize, depth: usize, index: bool) -> u8 {
	match depth {
		8 => row[i],
		16 => row[2 * i],
		d => {
			let bit = i * d;
			let v = (row[bit / 8] >> (8 - d - bit % 8)) & ((1 << d) - 1);
			if index { v } else { (v as u32 * 255 / ((1 << d) - 1)) as u8 }
		}
	}
}

/// Decodes a PNG file to (width, height, straight RGBA8 pixels). Sides over `MAX_SIDE` are refused.
pub fn decode(file: &[u8]) -> Result<(usize, usize, Vec<[u8; 4]>), String> {
	if file.get(..8) != Some(&SIG[..]) {
		return Err("not a PNG file".into());
	}
	let (mut at, mut head, mut pal, mut trns, mut idat) = (8, None, Vec::new(), Vec::new(), Vec::new());
	while at + 8 <= file.len() {
		let (len, kind) = (be32(&file[at..]) as usize, &file[at + 4..at + 8]);
		let body = file.get(at + 8..at + 8 + len).ok_or("chunk ends early")?;
		match kind {
			b"IHDR" if len >= 13 => {
				// [b80 R m1] Exactly one IHDR, first: `peek` (the size cap) reads the first chunk, so a later one must not win.
				if head.is_some() || at != 8 {
					return Err("IHDR is not the first and only header".into());
				}
				if body[12] != 0 {
					return Err("interlaced PNG files are not supported".into());
				}
				head = Some(Head { w: be32(body) as usize, h: be32(&body[4..]) as usize, depth: body[8] as usize, kind: body[9] });
			}
			b"PLTE" => pal = body.to_vec(),
			b"tRNS" => trns = body.to_vec(),
			b"IDAT" => idat.extend_from_slice(body),
			b"IEND" => break,
			_ => {}
		}
		at += 12 + len;
	}
	let h = head.ok_or("no IHDR")?;
	let max = MAX_SIDE as usize;
	if h.w == 0 || h.h == 0 || h.w > max || h.h > max || !matches!(h.depth, 1 | 2 | 4 | 8 | 16) || !matches!(h.kind, 0 | 2 | 3 | 4 | 6) {
		return Err(format!("unsupported PNG {}x{} depth {} colour type {} (largest side {MAX_SIDE})", h.w, h.h, h.depth, h.kind));
	}
	if h.kind == 3 && pal.len() < 3 {
		return Err("no palette".into());
	}
	let raw = inflate::zlib(&idat, (h.row_bytes() + 1) * h.h)?;
	let px = unfilter(&h, &raw)?;
	drop(raw);
	let row = h.row_bytes();
	let mut out = Vec::with_capacity(h.w * h.h);
	for y in 0..h.h {
		let r = &px[y * row..(y + 1) * row];
		for x in 0..h.w {
			let s = |c: usize| sample(r, x * h.channels() + c, h.depth, false);
			out.push(match h.kind {
				0 => [s(0), s(0), s(0), 255],
				2 => [s(0), s(1), s(2), 255],
				3 => {
					let i = sample(r, x, h.depth, true) as usize;
					let c = pal.get(i * 3..i * 3 + 3).ok_or("palette index out of range")?;
					[c[0], c[1], c[2], trns.get(i).copied().unwrap_or(255)]
				}
				4 => [s(0), s(0), s(0), s(1)],
				_ => [s(0), s(1), s(2), s(3)],
			});
		}
	}
	Ok((h.w, h.h, out))
}

#[cfg(test)]
#[path = "draw_png_tests.rs"]
mod tests;
