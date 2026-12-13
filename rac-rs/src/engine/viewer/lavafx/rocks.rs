//! [PC] b133 LV3: the Enhanced lava's floating rocks (the user, 2026-12-09: "itd be cool if instead of flat tiles we had real
//! Split view: every draw hangs on `lavafx::gpu::wanted` = `splitview::fx`, so the Classic half shows the retail lava.
//! rocks ... keep the behaviour": drift with the flow, bob, some sink part way, some sink completely and new ones surface).
//! Meshes: `lavarocks.bin.z` (tools/lavarocks/gen.py: 8 chiselled, cracked rock variants, 320 triangles each, one vertex count for
//! all, so ONE instanced draw serves them; the shader reads the vertices from a storage buffer and picks the variant per rock);
//! detail texture `lavarock.rgba.z` (256 x 256 seamless: albedo, crack mask, bump, pores; triplanar in object space).
//! Placement: a LATTICE of cells in the flow's frame (the tile's heading) that moves with the lava, `K` cells per fire-clock period
//! (512 s), so the drift is exactly the crust tile's flow; a cell's identity repeats every `K` cells along the flow, which makes the
//! period wrap seamless. Each cell holds one rock candidate; its LIFE (4, 5, 6 or 8 lives per period, phase from the cell) picks
//! whether it shows, its variant, size, jitter and fate: float (bob, sink fully at the end of the life), dip (sink part way and come
//! back up) or founder (sink completely mid-life and stay down); every life starts by rising out hot and ends fully under, so a
//! rock never pops: it changes only while it is under the lava. The window of cells round the point the camera looks at is drawn
//! (instance = cell), each rock only in the box that holds its whole drift path. `state` is the Rust twin of lavafx.wgsl `rock_at`
//! (the tests check its continuity; the generator's `life` is a third copy for the contact sheet).

// The lifecycle twin (`Rock`, `state`, its constants) serves the tests; the GPU runs lavafx.wgsl `rock_at`.
#![cfg_attr(not(test), allow(dead_code))]

use std::f32::consts::TAU;

/// Rock variants and vertices per variant (the generator's NV and 320 triangles; lavafx.wgsl `ROCK_VARIANTS` / `ROCK_VERTS`).
pub(super) const VARIANTS: u32 = 8;
pub(super) const VERTS: u32 = 960;
/// The mesh's top in object space and the float / sink / bob / shrink of the lifecycle (lavafx.wgsl, tools/lavarocks/gen.py).
pub(super) const TOP: f32 = 0.5;
pub(super) const FLOAT_Z: f32 = -0.12;
pub(super) const SINK_Z: f32 = 0.6;
pub(super) const BOB_Z: f32 = 0.035;
pub(super) const SHRINK: f32 = 0.12;
/// Rocks fade out between these view distances (beyond `ROCK_FAR` none is drawn).
/// [b134 LV4] was 30 / 44: rocks only near the eye; now they reach the middle distance.
pub(super) const ROCK_FADE0: f32 = 55.0;
pub(super) const ROCK_FAR: f32 = 75.0;
/// The lattice's target cell size (metres).
const CELL: f32 = 3.2;
/// How far ahead of the eye (times the forward's horizontal length) the cell window is centred.
/// [b134 LV4] was 20 (the window now reaches the rocks' far fade).
pub(super) const AHEAD: f32 = 28.0;
const PERIOD: f32 = 512.0;

const ROCKS_Z: &[u8] = include_bytes!("lavarocks.bin.z");
const TEX_Z: &[u8] = include_bytes!("lavarock.rgba.z");
/// The detail texture's side.
pub(super) const TEX_SIDE: u32 = 256;

/// The rock vertices (3 u32 per vertex, variant after variant), or None when the packed data is broken (then no rocks).
pub(super) fn verts() -> Option<&'static [u32]> {
	static V: std::sync::OnceLock<Option<Vec<u32>>> = std::sync::OnceLock::new();
	V.get_or_init(|| {
		let n = 12 + (VARIANTS * VERTS * 12) as usize;
		let b = crate::texpack::inflate::zlib(ROCKS_Z, n).ok().filter(|v| v.len() == n)?;
		let hd = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
		(&b[0..4] == b"LRK1" && hd(4) == VARIANTS && hd(8) == VERTS).then(|| b[12..].chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect())
	})
	.as_deref()
}

/// The detail texture's mip chain (all zero if broken: flat rock).
pub(super) fn tex_levels() -> &'static [Vec<u8>] {
	static L: std::sync::OnceLock<Vec<Vec<u8>>> = std::sync::OnceLock::new();
	L.get_or_init(|| {
		let n = (TEX_SIDE * TEX_SIDE * 4) as usize;
		let base = crate::texpack::inflate::zlib(TEX_Z, n).ok().filter(|v| v.len() == n).unwrap_or_else(|| vec![0; n]);
		super::atlas::mips(base, TEX_SIDE)
	})
}

/// The lattice of a style (tile metres, whole tiles flowed per period): (cell size, cells moved per period; 0 = no flow).
pub(super) fn lattice(tile: f32, flow: u32) -> (f32, u32) {
	let tile = tile.max(0.5);
	if flow == 0 {
		return (CELL, 0);
	}
	let k = ((flow as f32 * tile / CELL).round() as u32).max(1);
	(flow as f32 * tile / k as f32, k)
}

/// The cell window's side by the Particles quality (Low / Medium / High) and the share of cells that hold a rock.
pub(super) fn window(quality: u8) -> (u32, f32) {
	match quality {
		0 | 1 => (18, 0.55),
		2 => (22, 0.62),
		_ => (26, 0.7),
	}
}

/// The first cell of the window (lattice coordinates, in the lattice's moving frame) round the point `AHEAD` along the view's
/// horizontal forward, at clock second `t`. `cs` / `sn`: the flow heading's cosine / sine.
pub(super) fn window_base(eye: [f32; 3], fwd: [f32; 3], (cs, sn): (f32, f32), (cell, k): (f32, u32), side: u32, t: f32) -> [i32; 2] {
	let f = [eye[0] + fwd[0] * AHEAD, eye[1] + fwd[1] * AHEAD];
	let q = [cs * f[0] + sn * f[1], -sn * f[0] + cs * f[1]];
	let shift = k as f32 * cell * t / PERIOD;
	let h = (side / 2) as i32;
	[((q[0] - shift) / cell).floor() as i32 - h, (q[1] / cell).floor() as i32 - h]
}

/// lavafx.wgsl `hash`.
pub(super) fn hash(n: u32) -> f32 {
	let x = n.wrapping_mul(747796405).wrapping_add(2891336453);
	let x = ((x >> ((x >> 28) + 4)) ^ x).wrapping_mul(277803737);
	((x >> 22) ^ x) as f32 / 4294967295.0
}

fn ss(a: f32, b: f32, x: f32) -> f32 {
	let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
	t * t * (3.0 - 2.0 * t)
}

/// One rock at one moment (lavafx.wgsl `Rock`): flow-frame position of the centre at the lava top (`q`), the drift path's two ends
/// (`q0`, `q1`, for the box test), size (metres, the widest horizontal radius), sink 0..1, temperature 0..1, yaw, tilt and its
/// axis angle, the variant, the bob (-1..1) and whether the cell holds a rock this life.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Rock {
	pub present: bool,
	pub q: [f32; 2],
	pub q0: [f32; 2],
	pub q1: [f32; 2],
	pub size: f32,
	pub sink: f32,
	pub temp: f32,
	pub yaw: f32,
	pub tilt: f32,
	pub tax: f32,
	pub variant: u32,
	pub bob: f32,
}

impl Rock {
	/// The centre's height over the lava top (metres; the mesh spans `TOP` above it times the scaled size).
	pub(super) fn centre_z(&self) -> f32 {
		self.size * (FLOAT_Z - SINK_Z * self.sink + BOB_Z * self.bob)
	}
	/// The scale of the unit mesh.
	pub(super) fn scale(&self) -> f32 {
		self.size * (1.0 - SHRINK * self.sink)
	}
	/// Whether any of it shows over the lava (an upper bound: the tilt lifts an edge by at most sin(tilt) times the radius).
	pub(super) fn above(&self) -> bool {
		self.present && self.centre_z() + self.scale() * (TOP + self.tilt.abs().sin()) > 0.0
	}
}

/// Rock of cell `c` (lattice coordinates) at clock second `t` (0..512) for `lattice` (cell size, cells per period) and the share
/// `dens` of cells that hold a rock. The twin of lavafx.wgsl `rock_at`.
pub(super) fn state(c: [i32; 2], t: f32, (cell, k): (f32, u32), dens: f32) -> Rock {
	let ix = if k > 0 { c[0].rem_euclid(k as i32) } else { c[0] };
	let s0 = (ix as u32).wrapping_mul(73856093) ^ (c[1] as u32).wrapping_mul(19349663);
	let n = [4.0f32, 5.0, 6.0, 8.0][((hash(s0.wrapping_add(1)) * 4.0) as usize).min(3)];
	let h0 = hash(s0.wrapping_add(2));
	let x = t * n / PERIOD + h0;
	let cyc = (x.floor() as i64).rem_euclid(n as i64) as u32;
	let ph = x - x.floor();
	let s1 = s0 ^ cyc.wrapping_mul(2654435769).wrapping_add(1013904223);
	let hs = |k: u32| hash(s1.wrapping_add(k));
	let present = hs(1) < dens;
	let variant = ((hs(2) * VARIANTS as f32) as u32).min(VARIANTS - 1);
	let size = (0.55 + 1.1 * hs(3) * hs(3)).min(0.5 * cell);
	let jit = [(hs(4) - 0.5) * 0.5 * cell, (hs(5) - 0.5) * 0.5 * cell];
	let (fate, d, r) = (hs(6), 0.35 + 0.35 * hs(7), 0.03 + 0.03 * hs(8));
	let yaw0 = hs(9) * TAU;
	let bobn = 29.0 + (hash(s0.wrapping_add(3)) * 24.0).floor();
	let bob = (TAU * bobn * t / PERIOD + hash(s0.wrapping_add(4)) * TAU).sin();
	let v = k as f32 * cell / PERIOD;
	let at = |tt: f32| [(c[0] as f32 + 0.5) * cell + jit[0] + v * tt, (c[1] as f32 + 0.5) * cell + jit[1]];
	let t0 = (x.floor() - h0) * PERIOD / n;
	let mut sink = 1.0 - ss(0.0, r, ph) + ss(0.9, 0.98, ph);
	if fate >= 0.8 {
		sink += ss(0.45, 0.6, ph) - ss(0.9, 0.98, ph);
	} else if fate >= 0.5 {
		sink += d * (ss(0.3, 0.42, ph) - ss(0.6, 0.72, ph));
	}
	let sink = sink.clamp(0.0, 1.0);
	let temp = (1.0 - ss(0.5 * r, r + 0.12, ph)).max(0.9 * sink);
	let side = if hs(10) < 0.5 { 1.0 } else { -1.0 };
	Rock {
		present,
		q: at(t),
		q0: at(t0),
		q1: at(t0 + PERIOD / n),
		size,
		sink,
		temp,
		yaw: yaw0 + 0.4 * (ph - 0.5),
		tilt: sink * 0.22 * side + 0.04 * bob,
		tax: yaw0 * 1.7,
		variant,
		bob,
	}
}
