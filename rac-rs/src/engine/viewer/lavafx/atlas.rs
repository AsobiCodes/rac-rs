//! [PC] b133 LV1: the lava crust tile (tools/lavabook/gen.py writes `lavabook.rgba.z`: 512 x 512 RGBA8, zlib; R heat, G crust height,
//! B plate id, A swirl noise; tileable) unpacked once and its mip chain (2 x 2 box means; the tile repeats, so every level stays
//! seamless), for the GPU texture (gpu.rs).

/// The tile's side in texels.
pub(super) const SIDE: u32 = 512;
const TILE_Z: &[u8] = include_bytes!("lavabook.rgba.z");

/// The tile's mip levels, largest first (all zero if the packed tile is broken: the look then shows open lava).
pub(super) fn levels() -> &'static [Vec<u8>] {
	static L: std::sync::OnceLock<Vec<Vec<u8>>> = std::sync::OnceLock::new();
	L.get_or_init(|| {
		let n = (SIDE * SIDE * 4) as usize;
		let base = crate::texpack::inflate::zlib(TILE_Z, n).ok().filter(|v| v.len() == n).unwrap_or_else(|| vec![0; n]);
		mips(base, SIDE)
	})
}

/// `base` (`side` x `side` RGBA8) and its halvings down to 1 x 1.
pub(super) fn mips(base: Vec<u8>, side: u32) -> Vec<Vec<u8>> {
	let mut out = vec![base];
	let mut s = side as usize;
	while s > 1 {
		let h = s / 2;
		let src = out.last().expect("the base is in");
		let mut dst = vec![0u8; h * h * 4];
		for y in 0..h {
			for x in 0..h {
				for c in 0..4 {
					let at = |xx: usize, yy: usize| src[(yy * s + xx) * 4 + c] as u32;
					let sum = at(2 * x, 2 * y) + at(2 * x + 1, 2 * y) + at(2 * x, 2 * y + 1) + at(2 * x + 1, 2 * y + 1);
					dst[(y * h + x) * 4 + c] = ((sum + 2) / 4) as u8;
				}
			}
		}
		out.push(dst);
		s = h;
	}
	out
}
