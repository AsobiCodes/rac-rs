//! [b80 R m1 / m8] Tests of draw_png.rs: header rules and the formats draw_images_tests.rs does not build.
use super::*;

fn chunk(out: &mut Vec<u8>, k: &[u8], d: &[u8]) {
	out.extend((d.len() as u32).to_be_bytes());
	out.extend(k);
	out.extend(d);
	out.extend([0u8; 4]);
}

fn ihdr(w: u32, h: u32, depth: u8, kind: u8) -> Vec<u8> {
	let mut ih = Vec::new();
	ih.extend(w.to_be_bytes());
	ih.extend(h.to_be_bytes());
	ih.extend([depth, kind, 0, 0, 0]);
	ih
}

/// Stored (uncompressed) zlib stream of `raw`.
fn zlib(raw: &[u8]) -> Vec<u8> {
	let mut z = vec![0x78, 0x01, 1];
	z.extend((raw.len() as u16).to_le_bytes());
	z.extend((!(raw.len() as u16)).to_le_bytes());
	z.extend(raw);
	z.extend([0u8; 4]);
	z
}

/// `heads`: the IHDR chunks in file order (before the optional `extra` chunks); then the IDAT of `raw`.
fn build(heads: &[Vec<u8>], extra: &[(&[u8], Vec<u8>)], raw: &[u8]) -> Vec<u8> {
	let mut out = SIG.to_vec();
	for h in heads {
		chunk(&mut out, b"IHDR", h);
	}
	for (k, d) in extra {
		chunk(&mut out, k, d);
	}
	chunk(&mut out, b"IDAT", &zlib(raw));
	chunk(&mut out, b"IEND", &[]);
	out
}

#[test]
fn a_second_ihdr_is_refused() {
	// first says 1x1 (what `peek` and the size cap see), the second 4096x4096 16-bit RGBA
	let f = build(&[ihdr(1, 1, 8, 0), ihdr(4096, 4096, 16, 6)], &[], &[0, 9]);
	assert_eq!(peek(&f), Some((1, 1)));
	assert!(decode(&f).unwrap_err().contains("IHDR"));
}

#[test]
fn an_ihdr_that_is_not_the_first_chunk_is_refused() {
	let f = build(&[], &[(b"tEXt", b"k\0v".to_vec()), (b"IHDR", ihdr(1, 1, 8, 0))], &[0, 9]);
	assert!(decode(&f).unwrap_err().contains("IHDR"));
}

#[test]
fn a_plain_one_pixel_grey_file_still_decodes() {
	let f = build(&[ihdr(1, 1, 8, 0)], &[], &[0, 9]);
	assert_eq!(decode(&f).unwrap(), (1, 1, vec![[9, 9, 9, 255]]));
}

#[test]
fn sixteen_bit_grey_takes_the_high_byte() {
	let f = build(&[ihdr(1, 1, 16, 0)], &[], &[0, 0xAB, 0xCD]);
	assert_eq!(decode(&f).unwrap().2, vec![[0xAB, 0xAB, 0xAB, 255]]);
}

#[test]
fn palette_with_trns_and_an_index_past_the_palette() {
	let pal = (b"PLTE" as &[u8], vec![10, 20, 30, 40, 50, 60]);
	let trns = (b"tRNS" as &[u8], vec![128]);
	let ok = build(&[ihdr(2, 1, 8, 3)], &[pal.clone(), trns.clone()], &[0, 0, 1]);
	assert_eq!(decode(&ok).unwrap().2, vec![[10, 20, 30, 128], [40, 50, 60, 255]]);
	let bad = build(&[ihdr(1, 1, 8, 3)], &[pal, trns], &[0, 5]);
	assert!(decode(&bad).unwrap_err().contains("palette index"));
}

#[test]
fn a_truncated_idat_is_an_error_not_a_panic() {
	// the IDAT holds one row, the header says two
	let f = build(&[ihdr(1, 2, 8, 0)], &[], &[0, 9]);
	assert!(decode(&f).is_err());
}
