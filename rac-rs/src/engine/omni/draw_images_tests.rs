//! Tests of draw_images.rs and draw_png.rs ([b79 P3] the mods' own images).
use super::*;
use crate::omni::draw_art::png;

/// A PNG of `w` x `h` (colour type `kind`, 8 bits) whose rows are `raw` (filter byte first), in a stored deflate block.
fn make_png(w: u32, h: u32, kind: u8, raw: &[u8]) -> Vec<u8> {
	let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
	let mut chunk = |k: &[u8], d: &[u8]| {
		out.extend((d.len() as u32).to_be_bytes());
		out.extend(k);
		out.extend(d);
		out.extend([0u8; 4]);
	};
	let mut ih = Vec::new();
	ih.extend(w.to_be_bytes());
	ih.extend(h.to_be_bytes());
	ih.extend([8, kind, 0, 0, 0]);
	chunk(b"IHDR", &ih);
	let mut z = vec![0x78, 0x01, 1];
	z.extend((raw.len() as u16).to_le_bytes());
	z.extend((!(raw.len() as u16)).to_le_bytes());
	z.extend(raw);
	z.extend([0u8; 4]);
	chunk(b"IDAT", &z);
	chunk(b"IEND", &[]);
	out
}

/// A clear-bordered RGBA PNG of `w` x `h` (filter 0 rows).
fn rgba_png(w: u32, h: u32, px: [u8; 4]) -> Vec<u8> {
	let mut raw = Vec::new();
	for _ in 0..h {
		raw.push(0);
		for _ in 0..w {
			raw.extend(px);
		}
	}
	make_png(w, h, 6, &raw)
}

fn temp(name: &str) -> PathBuf {
	let d = std::env::temp_dir().join(format!("rac_modimg_{}_{name}", std::process::id()));
	let _ = std::fs::remove_dir_all(&d);
	std::fs::create_dir_all(d.join("images")).unwrap();
	d
}

#[test]
fn png_alpha_is_straight_not_the_ps2_scale() {
	// Row 0 filter 0, row 1 filter 2 (Up).
	let raw = [0, 10, 20, 30, 64, 40, 50, 60, 128, 2, 1, 1, 1, 0, 1, 1, 1, 0];
	let (w, h, px) = png::decode(&make_png(2, 2, 6, &raw)).unwrap();
	assert_eq!((w, h), (2, 2));
	assert_eq!(px[0], [10, 20, 30, 64], "alpha 64 stays 64 (texpack/png.rs would give 128)");
	assert_eq!(px[1], [40, 50, 60, 128]);
	assert_eq!(px[2], [11, 21, 31, 64]);
	// RGB is solid; grey + alpha spreads the grey.
	assert_eq!(png::decode(&make_png(1, 1, 2, &[0, 7, 8, 9])).unwrap().2, vec![[7, 8, 9, 255]]);
	assert_eq!(png::decode(&make_png(1, 1, 4, &[0, 70, 33])).unwrap().2, vec![[70, 70, 70, 33]]);
	assert_eq!(png::peek(&make_png(3, 5, 6, &[0; 0])), Some((3, 5)));
	assert!(png::decode(b"not a png").is_err());
	assert!(png::decode(&make_png(5000, 1, 6, &[0; 1])).is_err(), "a side past MAX_SIDE is refused");
}

#[test]
fn names_are_checked() {
	assert!(name_part_ok("hex_plate-02"));
	assert!(!name_part_ok(""));
	assert!(!name_part_ok("a b"));
	assert!(!name_part_ok("a.b"));
	assert!(!name_part_ok(&"x".repeat(65)));
}

#[test]
fn area_weights_sum_to_one() {
	for (s, d) in [(10, 7), (181, 128), (16, 16), (3, 2)] {
		for w in weights(s, d) {
			let sum: f32 = w.iter().map(|x| x.1).sum();
			assert!((sum - 1.0).abs() < 1e-4, "{s}->{d}: {sum}");
		}
	}
}

#[test]
fn resize_keeps_flat_colour_and_clear_texels_do_not_bleed() {
	let flat = vec![[200, 100, 50, 255]; 10 * 10];
	assert!(resize(10, 10, &flat, 7, 7).iter().all(|p| *p == [200, 100, 50, 255]));
	// Half red solid, half clear black: the edge texel keeps red colour at half alpha (alpha-weighted), never darkens.
	let mut px = vec![[0, 0, 0, 0]; 4];
	px[0] = [255, 0, 0, 255];
	px[2] = [255, 0, 0, 255];
	let r = resize(2, 2, &px, 1, 1);
	assert_eq!(r[0], [255, 0, 0, 128]);
	// All clear stays clear.
	assert_eq!(resize(2, 2, &[[9, 9, 9, 0]; 4], 1, 1)[0], [0, 0, 0, 0]);
}

#[test]
fn the_size_chain_steps_by_0707_down_to_16() {
	let c = chain(128, 64, vec![[1, 2, 3, 255]; 128 * 64]);
	let sizes: Vec<(usize, usize)> = c.iter().map(|t| (t.w, t.h)).collect();
	assert_eq!(sizes, vec![(128, 64), (91, 45), (64, 32), (45, 23), (32, 16)]);
	assert!(c.iter().all(|t| t.rgba.len() == t.w * t.h));
	// A small image is one step.
	assert_eq!(chain(20, 20, vec![[0; 4]; 400]).len(), 1);
}

#[test]
fn pick_takes_the_smallest_step_that_covers() {
	let c = [(1, 256.0, 256.0), (2, 181.0, 181.0), (3, 128.0, 128.0)];
	assert_eq!(pick(&c, 100.0, 100.0).map(|s| s.0), Some(3));
	assert_eq!(pick(&c, 129.0, 100.0).map(|s| s.0), Some(2));
	assert_eq!(pick(&c, 1000.0, 1000.0).map(|s| s.0), Some(1));
	// A mirrored quad (negative size) counts by its size.
	assert_eq!(pick(&c, -150.0, 150.0).map(|s| s.0), Some(2));
	assert_eq!(pick(&[], 10.0, 10.0), None);
}

#[test]
fn a_mod_folder_lists_its_pngs_by_name_with_the_cap() {
	let d = temp("scan");
	std::fs::write(d.join("images").join("b_emblem.png"), rgba_png(4, 4, [1, 2, 3, 4])).unwrap();
	std::fs::write(d.join("images").join("a_plate.PNG"), rgba_png(2, 2, [1, 2, 3, 4])).unwrap();
	std::fs::write(d.join("images").join("bad name.png"), rgba_png(2, 2, [0; 4])).unwrap();
	std::fs::write(d.join("images").join("readme.txt"), b"x").unwrap();
	std::fs::write(d.join("images").join("fake.png"), b"not a png at all, just text").unwrap();
	let mut log = Vec::new();
	let v = scan_mod("am2016", &d, &mut |l| log.push(l));
	let names: Vec<&str> = v.iter().map(|e| e.name.as_str()).collect();
	assert_eq!(names, ["mod.am2016.a_plate", "mod.am2016.b_emblem", "mod.am2016.fake"]);
	assert_eq!(v.iter().map(|e| e.ok).collect::<Vec<_>>(), [true, true, false]);
	assert_eq!(log.len(), 2, "{log:?}");
	assert_eq!(v[1].cname.to_str(), Ok("mod.am2016.b_emblem"));
	// The decode of a listed file: the size chain, straight alpha.
	let c = load_one(&v[1]);
	assert_eq!((c.len(), c[0].w, c[0].rgba[0]), (1, 4, [1, 2, 3, 4]));
	assert!(load_one(&v[2]).is_empty());
	// [b82 E] Past the cap (64 MiB): 4000 x 4000 x 4 = 64.0 MB fits, then 2100 x 2100 x 4 = 17.6 MB more does not; a small one still fits
	// (only the header is read for the size).
	let big = temp("cap");
	assert_eq!(CAP_BYTES, 64 << 20);
	for (name, side) in [("a_huge", 4000), ("b_huge", 2100)] {
		let mut head = make_png(side, side, 6, &[]);
		head.truncate(33);
		std::fs::write(big.join("images").join(format!("{name}.png")), head).unwrap();
	}
	std::fs::write(big.join("images").join("small.png"), rgba_png(2, 2, [0; 4])).unwrap();
	let v = scan_mod("m", &big, &mut |_| {});
	assert_eq!(v.iter().map(|e| (e.name.as_str(), e.ok)).collect::<Vec<_>>(), [("mod.m.a_huge", true), ("mod.m.b_huge", false), ("mod.m.small", true)]);
	// No images folder: nothing.
	let none = std::env::temp_dir().join(format!("rac_modimg_{}_none", std::process::id()));
	assert!(scan_mod("x", &none, &mut |_| {}).is_empty());
	let _ = std::fs::remove_dir_all(&d);
	let _ = std::fs::remove_dir_all(&big);
}
