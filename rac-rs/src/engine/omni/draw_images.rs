//! [b79 P3] The mods' own images: every `images/*.png` (top level) of a switched-on mod folder becomes an icon of the draw list named
//! `mod.<mod id>.<file name without .png>`, drawn with `omni.draw.icon` like the game's icons (draw_art.rs) and listed after them by
//! `draw.icons()`. Names never collide: the game's icons have no `mod.` prefix and the mod ids are unique (load.rs ignores a duplicate id).
//!
//! When: the list is made the first time the loader asks for the icon names (a mod's `draw.icon` / `draw.icons`, also from a main script)
//! or when a level's HUD art is published while the mods run, and stays the same for the session (the loader keeps the name list it saw
//! first). The files are decoded ONCE, on a helper thread started with the list; the level publish waits for it. Each image is kept as a
//! chain of sizes (full, then each side x 0.707 down to 16 texels, alpha-weighted area filter), and the draw picks the smallest one that
//! still covers the quad's window pixels: the HUD pass filters it linearly when shrunk ([b82 E] the slots are uploaded with the linear clamp
//! sampler, viewer/gpu/draw/pass_omni.rs `set_hud_art_smooth`; R&C1's still nearest) or with the sharp HUD's edge-aware filter when
//! magnified, so an image is never shrunk more than 1.41 : 1 on screen and stays sharp at the window's real resolution.
//!
//! Limits: `CAP_BYTES` of full-size pixels per mod (width x height x 4 summed over its images, in file-name order; an image past it is
//! listed but draws nothing, said in the run log), `draw_png::MAX_SIDE` per side, `MAX_PER_MOD` images.
//! Upload: the packs append `append`'s textures to the HUD slots they upload per level (rac2/omni_art.rs `publish`, rac1/host/hudart.rs);
//! the slots go into `draw_art::Art::images`. No mod running: nothing is scanned, decoded or uploaded.

use crate::level::Texture;
use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Full-size pixel bytes one mod may decode.
pub const CAP_BYTES: usize = 64 << 20; // [b82 E] was 16 MiB (crisper, bigger mod art)
/// Images one mod may have.
pub const MAX_PER_MOD: usize = 256;
/// The smallest side of a size step.
const MIN_STEP: usize = 16;

/// One listed image.
pub struct Entry {
	pub name: String,
	pub cname: CString,
	pub path: PathBuf,
	/// Within the mod's cap and readable size: decoded.
	pub ok: bool,
}

/// Is `s` a usable name part (letters, digits, `_`, `-`, 1..64 characters)?
pub fn name_part_ok(s: &str) -> bool {
	!s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The PNG files of one mod's `images` folder as entries, in file-name order, with the cap applied (`say` gets the run-log lines).
pub fn scan_mod(id: &str, folder: &Path, say: &mut dyn FnMut(String)) -> Vec<Entry> {
	let Ok(rd) = std::fs::read_dir(folder.join("images")) else { return Vec::new() };
	let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png"))).collect();
	files.sort();
	let mut out = Vec::new();
	let mut used = 0usize;
	for p in files {
		let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
		if !name_part_ok(&stem) {
			say(format!("omni: mod {id} image {}: the name may only hold letters, digits, _ and - (at most 64): not listed", p.display()));
			continue;
		}
		if out.len() >= MAX_PER_MOD {
			say(format!("omni: mod {id} has more than {MAX_PER_MOD} images: {stem} and later ones are not listed"));
			break;
		}
		let size = head(&p).and_then(|h| crate::omni::draw_art::png::peek(&h));
		let ok = match size {
			None => {
				say(format!("omni: mod {id} image {stem}.png is not a PNG file: it draws nothing"));
				false
			}
			Some((w, h)) if w == 0 || h == 0 || w > crate::omni::draw_art::png::MAX_SIDE || h > crate::omni::draw_art::png::MAX_SIDE => {
				say(format!("omni: mod {id} image {stem}.png is {w}x{h}; the largest side is {}: it draws nothing", crate::omni::draw_art::png::MAX_SIDE));
				false
			}
			Some((w, h)) => {
				let bytes = w as usize * h as usize * 4;
				if used + bytes > CAP_BYTES {
					say(format!("omni: mod {id} image {stem}.png ({w}x{h}) is past the mod's {} MB of images: it draws nothing", CAP_BYTES >> 20));
					false
				} else {
					used += bytes;
					true
				}
			}
		};
		let name = format!("mod.{id}.{stem}");
		out.push(Entry { cname: CString::new(name.as_str()).unwrap_or_default(), name, path: p, ok });
	}
	out
}

fn head(p: &Path) -> Option<Vec<u8>> {
	use std::io::Read;
	let mut b = [0u8; 24];
	std::fs::File::open(p).ok()?.read_exact(&mut b).ok()?;
	Some(b.to_vec())
}

/// The switched-on mods (load.rs / plugins.rs: the same plan the loader gets) as (id, folder).
fn enabled_mods() -> Vec<(String, PathBuf)> {
	let dir = crate::omni::load::mods_dir();
	let found = crate::omni::load::find_mods(&dir);
	if found.is_empty() {
		return Vec::new();
	}
	let plan = crate::omni::plugins::plan(&dir, &found);
	plan.enabled.iter().filter_map(|id| found.iter().find(|m| &m.id == id).map(|m| (id.clone(), dir.join(&m.folder)))).collect()
}

static LIST: OnceLock<Vec<Entry>> = OnceLock::new();
static DECODED: OnceLock<Vec<Vec<Texture>>> = OnceLock::new();

/// The image list (made on the first call; starts the decode on a helper thread when any image is listed).
pub fn list() -> &'static [Entry] {
	LIST.get_or_init(|| {
		let mut v = Vec::new();
		for (id, folder) in enabled_mods() {
			if id.is_empty() || !id.bytes().all(|b| b.is_ascii_graphic()) {
				eprintln!("omni: mod id {id:?} cannot name images: its images are not listed");
				continue;
			}
			v.extend(scan_mod(&id, &folder, &mut |l| eprintln!("{l}")));
		}
		if !v.is_empty() {
			eprintln!("omni: {} mod image(s) listed", v.len());
			let _ = std::thread::Builder::new().name("omni-images".into()).spawn(|| {
				decoded();
			});
		}
		v
	})
}

/// Whether the list exists (no scan).
pub fn listed() -> bool {
	LIST.get().is_some()
}

/// [PC] b106 FPS1 (RV4-F4): `decoded` when it is done, without starting or waiting for anything (None: not decoded).
pub fn decoded_ready() -> Option<&'static [Vec<Texture>]> {
	DECODED.get().map(|v| &v[..])
}

/// Per listed image its size chain (empty = draws nothing); waits for the helper thread when it is still decoding.
pub fn decoded() -> &'static [Vec<Texture>] {
	DECODED.get_or_init(|| {
		let t = std::time::Instant::now();
		let v: Vec<Vec<Texture>> = list().iter().map(load_one).collect();
		let bytes: usize = v.iter().flatten().map(|t| t.rgba.len() * 4).sum();
		if !v.is_empty() {
			eprintln!("omni: mod images decoded: {} of {} in {} ms, {} KB with their size steps", v.iter().filter(|c| !c.is_empty()).count(), v.len(), t.elapsed().as_millis(), bytes >> 10);
		}
		v
	})
}

fn load_one(e: &Entry) -> Vec<Texture> {
	if !e.ok {
		return Vec::new();
	}
	let res = std::fs::read(&e.path).map_err(|x| x.to_string()).and_then(|b| crate::omni::draw_art::png::decode(&b));
	match res {
		Ok((w, h, px)) => chain(w, h, px),
		Err(x) => {
			eprintln!("omni: image {} ({}): {x}: it draws nothing", e.name, e.path.display());
			Vec::new()
		}
	}
}

/// The size chain of an image: the full size first, then each side x 0.707 (rounded) while both sides stay >= `MIN_STEP`.
pub fn chain(w: usize, h: usize, px: Vec<[u8; 4]>) -> Vec<Texture> {
	let mut out = vec![Texture { w, h, rgba: px }];
	loop {
		let last = out.last().expect("one");
		let (dw, dh) = (((last.w as f32) * std::f32::consts::FRAC_1_SQRT_2).round() as usize, ((last.h as f32) * std::f32::consts::FRAC_1_SQRT_2).round() as usize);
		if dw < MIN_STEP || dh < MIN_STEP || (dw, dh) == (last.w, last.h) {
			break;
		}
		let next = resize(last.w, last.h, &last.rgba, dw, dh);
		out.push(Texture { w: dw, h: dh, rgba: next });
	}
	out
}

/// Per destination texel of an axis: the source texels it covers and their shares (an area filter; shares sum to 1).
fn weights(src: usize, dst: usize) -> Vec<Vec<(usize, f32)>> {
	let s = src as f32 / dst as f32;
	(0..dst)
		.map(|i| {
			let (a, b) = (i as f32 * s, (i + 1) as f32 * s);
			let mut v = Vec::new();
			let mut k = a.floor() as usize;
			while (k as f32) < b && k < src {
				let cover = (b.min(k as f32 + 1.0) - a.max(k as f32)).max(0.0);
				if cover > 0.0 {
					v.push((k, cover / s));
				}
				k += 1;
			}
			v
		})
		.collect()
}

/// Area-filtered resize with alpha-weighted colour (a clear texel's colour never bleeds into the edge), one destination row at a time.
pub fn resize(sw: usize, sh: usize, px: &[[u8; 4]], dw: usize, dh: usize) -> Vec<[u8; 4]> {
	let (wx, wy) = (weights(sw, dw), weights(sh, dh));
	let mut out = Vec::with_capacity(dw * dh);
	let mut acc = vec![[0f32; 4]; dw];
	for ys in &wy {
		acc.iter_mut().for_each(|a| *a = [0.0; 4]);
		for &(sy, fy) in ys {
			let row = &px[sy * sw..(sy + 1) * sw];
			for (a, xs) in acc.iter_mut().zip(&wx) {
				for &(sx, fx) in xs {
					let p = row[sx];
					let f = fx * fy;
					let al = p[3] as f32 * f;
					a[0] += p[0] as f32 * al;
					a[1] += p[1] as f32 * al;
					a[2] += p[2] as f32 * al;
					a[3] += al;
				}
			}
		}
		out.extend(acc.iter().map(|a| {
			if a[3] <= 0.0 {
				[0, 0, 0, 0]
			} else {
				let c = |v: f32| (v / a[3]).round().clamp(0.0, 255.0) as u8;
				[c(a[0]), c(a[1]), c(a[2]), a[3].round().clamp(0.0, 255.0) as u8]
			}
		}));
	}
	out
}

/// Render thread, while a level's HUD art is built: appends every image's size chain to `tex` (HUD slot = 1 + index in `tex`, as both packs
/// number them) and returns per listed image its (slot, width, height) chain for `draw_art::Art::images`. Mods not running: nothing.
pub fn append(tex: &mut Vec<Texture>) -> Vec<Vec<(usize, f32, f32)>> {
	if !listed() && crate::omni::get().is_none() {
		return Vec::new();
	}
	if list().is_empty() {
		return Vec::new();
	}
	decoded()
		.iter()
		.map(|c| {
			c.iter()
				.map(|t| {
					tex.push(Texture { w: t.w, h: t.h, rgba: t.rgba.clone() });
					(tex.len(), t.w as f32, t.h as f32)
				})
				.collect()
		})
		.collect()
}

/// The step of a chain (full size first) to draw a quad of `pw` x `ph` window pixels with: the smallest one that still covers it, else the
/// full size.
pub fn pick(chain: &[(usize, f32, f32)], pw: f32, ph: f32) -> Option<(usize, f32, f32)> {
	let (pw, ph) = (pw.abs() - 0.5, ph.abs() - 0.5);
	chain.iter().rev().find(|s| s.1 >= pw && s.2 >= ph).or(chain.first()).copied()
}

#[cfg(test)]
#[path = "draw_images_tests.rs"]
mod tests;
