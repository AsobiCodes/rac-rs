//! [PC] Weapon effects (b126 B0): the atlases. One 2D texture array of `LAYER` x `LAYER` RGBA8 layers (straight alpha), each a
//! `GRID` x `GRID` cell grid. Layer 0 is drawn here by code (soft puff, spark streak, ring, dot, flash star, noise puffs): every look can
//! draw without a file and the tests use it. Layers 1.. are original art (`ATLASES`, build 127: Codex image generation or code), shipped
//! as a zlib deflate of the raw RGBA8 layer and baked into the exe. The mips (alpha-weighted box filter) are made once, on a worker
//! thread at the first frame with rows (`prewarm`).

/// Layer size in texels.
pub(crate) const LAYER: u32 = 512;
/// Cells per row and column of every layer.
pub(crate) const GRID: u32 = 4;
/// Mip levels (512 .. 16: a cell is 4 texels at the last).
pub(crate) const MIPS: u32 = 6;

/// An art layer: a zlib deflate of `LAYER` x `LAYER` x 4 bytes (RGBA8, straight alpha).
pub(crate) struct AtlasDef {
	pub name: &'static str,
	pub data: &'static [u8],
}

/// The art layers after the code layer. Looks name a layer by its NAME (`layer`), never by a number, so packages can add layers in
/// any order. [b133 WD] "arcs": electric arcs, plasma bolts, flare, glint (made by rac-rs/tools/wfx_arcs/gen.py; cells in look_arc.rs).
pub(crate) const ATLASES: &[AtlasDef] = &[
	AtlasDef { name: "arcs", data: include_bytes!("art/arcs.rgba.z") }, // [b133 WD]
	AtlasDef { name: "waves", data: include_bytes!("art/waves.rgba.z") }, // [b133 WD2] shock bands, swirl, helix, sparkle, vortex, swoosh (tools/wfx_waves/gen.py; cells in look_wave.rs)
	AtlasDef { name: "energy", data: include_bytes!("art/energy.rgba.z") }, // [b133 WB] plasma ball flipbook, arcs, beam, ring, star (tools/wfx_energy/gen.py; cells in look_energy.rs)
	// [b133 WA2] (WA's 16-frame "blast_fire" / "blast_smoke" layers are replaced by the explosion books: book.rs)
	AtlasDef { name: "blast_still", data: include_bytes!("art/blast_still.rgba.z") }, // [b133 WA] shock ring, flash star, spark, scorch (Codex image generation, tools/wfxbook/pack_still.py)
];

/// The layer index of the art layer `name` (`ATLASES` order + 1); 0 (the code layer) when there is none.
pub(crate) fn layer(name: &str) -> u8 {
	ATLASES.iter().position(|a| a.name == name).map_or(0, |i| (i + 1) as u8)
}

/// Code layer cells.
pub(crate) const C_PUFF: u16 = 0;
pub(crate) const C_STREAK: u16 = 1;
pub(crate) const C_RING: u16 = 2;
pub(crate) const C_DOT: u16 = 3;
pub(crate) const C_STAR: u16 = 4;
/// Four noise puffs (a flipbook of four).
pub(crate) const C_NOISE: u16 = 5;

/// Layers in the array.
pub(crate) fn layers() -> u32 {
	1 + ATLASES.len() as u32
}

/// The rectangle (u0, v0, u1, v1) of cell `cell` of a `grid` x `grid` layer.
#[allow(dead_code)] // build 127: the art atlases' cells
pub(crate) fn uv(cell: u32, grid: u32) -> [f32; 4] {
	let g = grid.max(1);
	let (c, r) = ((cell % g) as f32, ((cell / g) % g) as f32);
	let s = 1.0 / g as f32;
	[c * s, r * s, (c + 1.0) * s, (r + 1.0) * s]
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
	let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
	t * t * (3.0 - 2.0 * t)
}

/// Value noise in 0..1 (lattice of `seed`-hashed corners, smooth between).
fn noise(x: f32, y: f32, seed: u32) -> f32 {
	let (xi, yi) = (x.floor(), y.floor());
	let (fx, fy) = (x - xi, y - yi);
	let h = |a: f32, b: f32| super::parts::hash(seed, (a as i32 as u32).wrapping_mul(73_856_093) ^ (b as i32 as u32).wrapping_mul(19_349_663));
	let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
	let top = h(xi, yi) + (h(xi + 1.0, yi) - h(xi, yi)) * sx;
	let bot = h(xi, yi + 1.0) + (h(xi + 1.0, yi + 1.0) - h(xi, yi + 1.0)) * sx;
	top + (bot - top) * sy
}

/// The alpha of code cell `cell` at (x, y) in -1..1 (the cell's centre at 0; 0 at and beyond the edge).
fn code_alpha(cell: u16, x: f32, y: f32) -> f32 {
	let r = (x * x + y * y).sqrt();
	let edge = smooth(1.0, 0.9, r.max(x.abs()).max(y.abs()));
	edge * match cell {
		C_PUFF => (1.0 - r * r).max(0.0).powi(2),
		C_STREAK => (1.0 - x * x).max(0.0) * (-(y * y) * 40.0).exp(),
		C_RING => (-((r - 0.7) * (r - 0.7)) * 80.0).exp(),
		C_DOT => smooth(0.5, 0.2, r),
		C_STAR => ((-(x * x) * 300.0).exp() + (-(y * y) * 300.0).exp()).min(1.0) * (1.0 - r).max(0.0) + smooth(0.35, 0.0, r),
		c if (C_NOISE..C_NOISE + 4).contains(&c) => {
			let s = (c - C_NOISE) as u32 + 1;
			let n = 0.6 * noise(x * 3.0 + 7.0, y * 3.0 + 7.0, s) + 0.4 * noise(x * 7.0 + 3.0, y * 7.0 + 3.0, s + 17);
			(1.0 - r * r).max(0.0) * smooth(0.25, 0.75, n + 0.35 * (1.0 - r))
		}
		_ => 0.0,
	}
	.min(1.0)
}

/// The code-drawn layer 0: white texels, the shapes in alpha.
pub(crate) fn code_layer() -> Vec<u8> {
	let cell = LAYER / GRID;
	let mut out = vec![0u8; (LAYER * LAYER * 4) as usize];
	for y in 0..LAYER {
		for x in 0..LAYER {
			let id = (y / cell) * GRID + x / cell;
			let fx = ((x % cell) as f32 + 0.5) / cell as f32 * 2.0 - 1.0;
			let fy = ((y % cell) as f32 + 0.5) / cell as f32 * 2.0 - 1.0;
			let a = code_alpha(id as u16, fx, fy);
			let i = ((y * LAYER + x) * 4) as usize;
			out[i..i + 4].copy_from_slice(&[255, 255, 255, (a * 255.0).round() as u8]);
		}
	}
	out
}

/// The next mip of a `w` x `w` RGBA8 level: 2 x 2 boxes, the colour weighted by alpha (no dark fringes round the shapes).
pub(crate) fn half(src: &[u8], w: u32) -> Vec<u8> {
	let h = w / 2;
	let mut out = vec![0u8; (h * h * 4) as usize];
	for y in 0..h {
		for x in 0..h {
			let (mut c, mut a) = ([0u32; 3], 0u32);
			for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
				let i = (((2 * y + dy) * w + 2 * x + dx) * 4) as usize;
				let ta = src[i + 3] as u32;
				for k in 0..3 {
					c[k] += src[i + k] as u32 * ta;
				}
				a += ta;
			}
			let o = ((y * h + x) * 4) as usize;
			for k in 0..3 {
				out[o + k] = if a > 0 { (c[k] / a) as u8 } else { 0 };
			}
			out[o + 3] = ((a + 2) / 4) as u8;
		}
	}
	out
}

/// Every layer's mip chain (layer, then level).
type Chain = Vec<Vec<Vec<u8>>>;

fn build() -> Chain {
	// [b133 WA2] The explosion books first (on this worker too): a made atlas = made books, `ready` asks one thing.
	let _ = super::book::chain();
	let size = (LAYER * LAYER * 4) as usize;
	let mut layers = vec![code_layer()];
	for a in ATLASES {
		let raw = crate::texpack::inflate::zlib(a.data, size).ok().filter(|v| v.len() == size);
		if raw.is_none() {
			eprintln!("[wfx] atlas {} does not unpack: drawn empty", a.name);
		}
		layers.push(raw.unwrap_or_else(|| vec![0; size]));
	}
	layers
		.into_iter()
		.map(|l0| {
			let mut chain = vec![l0];
			for m in 1..MIPS {
				let next = half(&chain[m as usize - 1], LAYER >> (m - 1));
				chain.push(next);
			}
			chain
		})
		.collect()
}

// [b134 EN] The chain lives only until the GPU upload (`release`); `BUILT` stays true so `ready` / `built` keep answering. A later `chain`
// (a re-upload) decodes again.
static CHAIN: std::sync::Mutex<Option<std::sync::Arc<Chain>>> = std::sync::Mutex::new(None);
static BUILT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn get() -> std::sync::Arc<Chain> {
	let mut g = CHAIN.lock().unwrap_or_else(|e| e.into_inner());
	let c = g.get_or_insert_with(|| std::sync::Arc::new(build())).clone();
	BUILT.store(true, std::sync::atomic::Ordering::Release);
	c
}

/// Drops the CPU copies (the atlas and the books) after the GPU upload.
pub(crate) fn release() {
	*CHAIN.lock().unwrap_or_else(|e| e.into_inner()) = None;
	super::book::release();
}

/// Starts making the chains on a worker thread (once); the GPU upload (`chain`) waits for it if it is not done.
pub(crate) fn prewarm() {
	static STARTED: std::sync::Once = std::sync::Once::new();
	STARTED.call_once(|| {
		let _ = std::thread::Builder::new().name("wfx atlas".into()).spawn(|| {
			let _ = get();
		});
	});
}

/// [b130 E] The chains are made (the worker is done), so `Res::new` waits for nothing. After 300 asks it answers true anyway (a worker
/// that never ran: the render thread then makes the chains itself, as before).
pub(crate) fn ready() -> bool {
	static ASKED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
	ready_with(BUILT.load(std::sync::atomic::Ordering::Acquire), &ASKED)
}

/// [b132 D] `ready` on its own counter: each ask counts once (`settle` is the only asker per pass, so 300 asks = 300 passes).
fn ready_with(built: bool, asked: &std::sync::atomic::AtomicU32) -> bool {
	built || asked.fetch_add(1, std::sync::atomic::Ordering::Relaxed) >= 300
}

/// [b131 E2 m1] The chains are made: a look that does not count asks (`ready` does).
pub(crate) fn built() -> bool {
	BUILT.load(std::sync::atomic::Ordering::Acquire)
}

/// Every layer's mip chain (made here when `prewarm` did not run).
pub(crate) fn chain() -> std::sync::Arc<Chain> {
	get()
}

#[cfg(test)]
mod tests {
	use super::*;

	/// [b132 D] The fallback comes after 300 asks, each ask counts once, and a built atlas never counts.
	#[test]
	fn ready_counts_each_ask_once() {
		let n = std::sync::atomic::AtomicU32::new(0);
		for _ in 0..300 {
			assert!(!ready_with(false, &n));
		}
		assert!(ready_with(false, &n), "the 301st ask gives way");
		let m = std::sync::atomic::AtomicU32::new(0);
		assert!(ready_with(true, &m) && m.load(std::sync::atomic::Ordering::Relaxed) == 0);
	}

	#[test]
	fn cell_rectangles() {
		assert_eq!(uv(0, 4), [0.0, 0.0, 0.25, 0.25]);
		assert_eq!(uv(15, 4), [0.75, 0.75, 1.0, 1.0]);
		assert_eq!(uv(6, 4), [0.5, 0.25, 0.75, 0.5]);
	}

	#[test]
	fn the_code_layer_draws_its_shapes() {
		let l = code_layer();
		let at = |cell: u32, x: u32, y: u32| {
			let c = LAYER / GRID;
			let (px, py) = ((cell % GRID) * c + x, (cell / GRID) * c + y);
			l[((py * LAYER + px) * 4 + 3) as usize]
		};
		let mid = LAYER / GRID / 2;
		assert!(at(C_PUFF as u32, mid, mid) > 240, "puff centre");
		assert_eq!(at(C_PUFF as u32, 0, 0), 0, "puff corner");
		assert!(at(C_STREAK as u32, mid, mid) > 200 && at(C_STREAK as u32, mid, 2) == 0, "a thin streak");
		assert!(at(C_RING as u32, mid, mid) < 10, "a ring is empty inside");
		for n in 0..4 {
			assert!(at((C_NOISE + n) as u32, mid, mid) > 0, "noise puff {n}");
		}
		assert_eq!(at(15, mid, mid), 0, "unused cells are empty");
	}

	#[test]
	fn mips_halve_and_keep_colour_under_alpha() {
		let src = [255u8, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
		assert_eq!(half(&src, 2), vec![255, 0, 0, 64]);
		let c = chain();
		assert_eq!(c.len() as u32, layers());
		assert_eq!(c[0].len() as u32, MIPS);
		assert_eq!(c[0][MIPS as usize - 1].len() as u32, (LAYER >> (MIPS - 1)).pow(2) * 4);
	}
}
