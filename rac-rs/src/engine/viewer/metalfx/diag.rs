//! [PC] b119 M stage 1 find-out (RAC_METAL_DIAG=N, default off; no retail counterpart): how often the level pass runs the metal look
//! per visible metal pixel (the overdraw a deferred metal pass would remove) and how many `sun_occ` calls land in the penumbra.
//! Off (unset / 0): `inject` returns the text unchanged, the soft buffer keeps its size and usage, the hooks return at once.
//! On: the level shader's opaque Z-writing entries (`fs`, `fs_tfrag`, `fs_tie`, `fs_shrub_ge12`, `fs_shrub_ge96`) keep their body in
//! a renamed function and store, per pixel, the nearest Z-writing fragment's distance key + flags in the fog's soft buffer (volfog/
//! soft.rs, group 0 binding 3; the fog's own `soft_mark` stores are dropped, so the fog picture is wrong in such a run); counters at
//! the buffer's tail. The storage atomics make the driver test depth AFTER the shader, so every rasterised fragment runs; the
//! shader itself classifies each one: `early` = nearer or equal than every Z-writing fragment drawn before it at that pixel (what an
//! early depth test without a pre-pass keeps: R&C1, RAC_WORLDZ=0), `prepass` = at or in front of the previous frame's final
//! surface (what a perfect depth pre-pass keeps: R&C2 world / tfrags / ties with RAC_WORLDZ on). Every N frames one line to stderr.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Counter words at the end of the soft buffer.
pub(in crate::viewer) const TAIL: u64 = 64;
/// The soft buffer's header (volfog/soft.rs `HEADER`).
const HEADER: u64 = 16;

/// RAC_METAL_DIAG=N: one line every N frames (0 / unset = off).
pub(in crate::viewer) fn every() -> u64 {
	static E: OnceLock<u64> = OnceLock::new();
	*E.get_or_init(|| std::env::var("RAC_METAL_DIAG").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(0))
}

pub(in crate::viewer) fn on() -> bool {
	every() > 0
}

/// Extra bytes of the soft buffer for a picture of `size`: the previous frame's key plane + the counters.
pub(in crate::viewer) fn extra_bytes(size: (u32, u32)) -> u64 {
	if on() { size.0 as u64 * size.1 as u64 * 4 + TAIL * 4 } else { 0 }
}

/// Extra usage of the soft buffer (copies out).
pub(in crate::viewer) fn usage() -> wgpu::BufferUsages {
	if on() { wgpu::BufferUsages::COPY_SRC } else { wgpu::BufferUsages::empty() }
}

/// Opaque entries: (entry header, renamed body header, class (0 world / 1 moby by colour alpha, 2 tfrag, 3 tie, 4 shrub), alpha
/// expression of the entry's result `r`).
const ENTRIES: [(&str, &str, &str, &str); 5] = [
	("@fragment fn fs(i: VOut) -> @location(0) vec4<f32> {", "fn fs_md0(i: VOut) -> vec4<f32> {", "select(0u, 1u, i.c.a >= 0.0)", "1.0"),
	("@fragment fn fs_tfrag(i: VOut) -> @location(0) vec4<f32> {", "fn fs_tfrag_md0(i: VOut) -> vec4<f32> {", "2u", "r.a"),
	("@fragment fn fs_tie(i: VOut) -> @location(0) vec4<f32> {", "fn fs_tie_md0(i: VOut) -> vec4<f32> {", "3u", "r.a"),
	("@fragment fn fs_shrub_ge12(i: VOut) -> @location(0) vec4<f32> {", "fn fs_shrub_ge12_md0(i: VOut) -> vec4<f32> {", "4u", "r.a"),
	("@fragment fn fs_shrub_ge96(i: VOut) -> @location(0) vec4<f32> {", "fn fs_shrub_ge96_md0(i: VOut) -> vec4<f32> {", "4u", "r.a"),
];
/// Counted helpers: (header, renamed header, wrapper).
const WRAPS: [(&str, &str, &str); 3] = [
	("fn metal_look(i: VOut, rgb: vec3<f32>) -> vec3<f32> {", "fn metal_look_md0(i: VOut, rgb: vec3<f32>) -> vec3<f32> {", "fn metal_look(i: VOut, rgb: vec3<f32>) -> vec3<f32> {\n\tif (mdiag_metal(i)) { mdiag_add(0u); }\n\treturn metal_look_md0(i, rgb);\n}\n"),
	("fn metal_ssr(p: vec3<f32>, r: vec3<f32>, rough: f32) -> vec4<f32> {", "fn metal_ssr_md0(p: vec3<f32>, r: vec3<f32>, rough: f32) -> vec4<f32> {", "fn metal_ssr(p: vec3<f32>, r: vec3<f32>, rough: f32) -> vec4<f32> {\n\tmdiag_add(7u);\n\treturn metal_ssr_md0(p, r, rough);\n}\n"),
	("fn sun_occ(p: vec3<f32>) -> f32 {", "fn sun_occ_md0(p: vec3<f32>) -> f32 {", "fn sun_occ(p: vec3<f32>) -> f32 {\n\tlet o = sun_occ_md0(p);\n\tmdiag_add(8u);\n\tif (o > 0.0 && o < 1.0) { mdiag_add(9u); } else if (o >= 1.0) { mdiag_add(10u); }\n\treturn o;\n}\n"),
];

/// Counter words (tail index): 0 metal_look with metal (every entry), 1 opaque fragments, 2 their metal ones, 3 metal early,
/// 4 metal prepass, 5 opaque early, 6 opaque prepass, 7 metal_ssr calls, 8 sun_occ calls, 9 penumbra (0 < occ < 1), 10 occ 1,
/// 11 metal opaque-entry fragments with alpha < 1 (blended: stay forward), 16 + 4 * class + (all, metal, metal early, metal prepass).
const HELPERS: &str = r#"
// [PC] b119 M find-out (metalfx/diag.rs, RAC_METAL_DIAG): counters + the nearest Z-writing fragment per pixel.
const MDIAG_TAIL: u32 = 64u;
const MDIAG_TOL: u32 = 2u;
fn mdiag_add(k: u32) {
	let n = arrayLength(&fog_soft);
	if (n < 4u + MDIAG_TAIL) { return; }
	atomicAdd(&fog_soft[n - MDIAG_TAIL + k], 1u);
}
fn mdiag_metal(i: VOut) -> bool { return MK_ON && u.keep_tail.y > 0.0 && (i.metal & 1u) != 0u; } // [b138 SH] bit 0 = the metal draw flag: the frozen floor's ice mark (subdued bit alone) is not metal
fn mdiag_surf(i: VOut, cls: u32, a: f32) {
	let n = arrayLength(&fog_soft);
	let w = atomicLoad(&fog_soft[0]);
	let h = atomicLoad(&fog_soft[1]);
	if (n < 4u + 2u * w * h + MDIAG_TAIL) { return; }
	let p = vec2<u32>(i.pos.xy);
	if (p.x >= w || p.y >= h) { return; }
	let m = mdiag_metal(i);
	let base = n - MDIAG_TAIL;
	let near = 16777215u - u32(clamp(distance(i.w, u.eye.xyz) * 256.0, 0.0, 16777215.0));
	var fl = 1u | (cls << 3u);
	if (m) { fl = fl | 2u; }
	if (a >= 1.0) { fl = fl | 4u; }
	let old = atomicMax(&fog_soft[4u + p.y * w + p.x], (near << 8u) | fl);
	let e = near >= (old >> 8u);
	let prev = atomicLoad(&fog_soft[4u + w * h + p.y * w + p.x]);
	let pp = near + MDIAG_TOL >= (prev >> 8u);
	let c = base + 16u + cls * 4u;
	atomicAdd(&fog_soft[base + 1u], 1u);
	atomicAdd(&fog_soft[c], 1u);
	if (e) { atomicAdd(&fog_soft[base + 5u], 1u); }
	if (pp) { atomicAdd(&fog_soft[base + 6u], 1u); }
	if (m) {
		atomicAdd(&fog_soft[base + 2u], 1u);
		atomicAdd(&fog_soft[c + 1u], 1u);
		if (e) { atomicAdd(&fog_soft[base + 3u], 1u); atomicAdd(&fog_soft[c + 2u], 1u); }
		if (pp) { atomicAdd(&fog_soft[base + 4u], 1u); atomicAdd(&fog_soft[c + 3u], 1u); }
		if (a < 1.0) { atomicAdd(&fog_soft[base + 11u], 1u); }
	}
}
"#;

/// The level shader text with the find-out counters (RAC_METAL_DIAG on); unchanged when off or when an anchor is missing.
pub(in crate::viewer) fn inject(src: String) -> String {
	if !on() {
		return src;
	}
	match inject_text(&src) {
		Some(s) => s,
		None => {
			eprintln!("metaldiag: shader anchors not found, no counters");
			src
		}
	}
}

/// `inject` without the switch (tests).
pub(in crate::viewer) fn inject_text(src: &str) -> Option<String> {
	if !src.contains("var<storage, read_write> fog_soft") {
		return None;
	}
	let mut s = src.replace("soft_mark(i, r.a);", "");
	let mut tail = String::from(HELPERS);
	for (head, body, cls, a) in ENTRIES {
		if s.matches(head).count() != 1 {
			return None;
		}
		s = s.replacen(head, body, 1);
		tail.push_str(&format!("{head}\n\tlet r = {}(i);\n\tmdiag_surf(i, {cls}, {a});\n\treturn r;\n}}\n", &body[3..body.find('(')?]));
	}
	for (head, body, wrap) in WRAPS {
		if s.matches(head).count() != 1 {
			return None;
		}
		s = s.replacen(head, body, 1);
		tail.push_str(wrap);
	}
	s.push_str(&tail);
	Some(s)
}

#[derive(Clone, Copy, PartialEq)]
enum Step {
	Idle,
	Copied(u64, (u32, u32)),
	Mapping(u64, u64, (u32, u32)),
}

struct State {
	frame: u64,
	step: Step,
	tmp: Option<(wgpu::Buffer, u64)>,
	read: Option<(wgpu::Buffer, u64)>,
	ready: Arc<AtomicBool>,
	plane_b: bool,
}

fn state() -> &'static Mutex<State> {
	static S: OnceLock<Mutex<State>> = OnceLock::new();
	S.get_or_init(|| Mutex::new(State { frame: 0, step: Step::Idle, tmp: None, read: None, ready: Arc::new(AtomicBool::new(false)), plane_b: false }))
}

fn plane(size: (u32, u32)) -> u64 {
	size.0.max(1) as u64 * size.1.max(1) as u64 * 4
}

fn fits(buf: &wgpu::Buffer, size: (u32, u32)) -> bool {
	buf.size() == HEADER + 2 * plane(size) + TAIL * 4
}

fn sized(slot: &mut Option<(wgpu::Buffer, u64)>, device: &wgpu::Device, n: u64, label: &'static str, usage: wgpu::BufferUsages) -> wgpu::Buffer {
	if slot.as_ref().is_none_or(|(_, m)| *m != n) {
		*slot = Some((device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: n, usage, mapped_at_creation: false }), n));
	}
	slot.as_ref().map(|(b, _)| b.clone()).unwrap_or_else(|| unreachable!())
}

/// Before `Soft::prepare` (which empties the buffer): reads back a finished copy, keeps last frame's key plane, copies one out when due.
pub(in crate::viewer) fn before(device: &wgpu::Device, enc: &mut wgpu::CommandEncoder, buf: Option<&wgpu::Buffer>, size: (u32, u32)) {
	if !on() {
		return;
	}
	let Ok(mut st) = state().lock() else { return };
	st.frame += 1;
	st.plane_b = false;
	let frame = st.frame;
	read_back(&mut st, device, frame);
	let Some(b) = buf.filter(|b| fits(b, size)) else { return };
	let pl = plane(size);
	let tmp = sized(&mut st.tmp, device, pl, "metal diag plane", wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST);
	enc.copy_buffer_to_buffer(b, HEADER, &tmp, 0, pl);
	st.plane_b = true;
	if st.step == Step::Idle && frame % every() == 0 && frame >= 2 * every() {
		let rb = sized(&mut st.read, device, HEADER + pl + TAIL * 4, "metal diag read", wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
		enc.copy_buffer_to_buffer(b, 0, &rb, 0, HEADER + pl);
		enc.copy_buffer_to_buffer(b, HEADER + 2 * pl, &rb, HEADER + pl, TAIL * 4);
		st.step = Step::Copied(frame, size);
	}
}

/// After `Soft::prepare`: last frame's keys into the second plane, the counters emptied (also when the fog left the buffer as it was).
pub(in crate::viewer) fn after(enc: &mut wgpu::CommandEncoder, buf: Option<&wgpu::Buffer>, size: (u32, u32)) {
	if !on() {
		return;
	}
	let Ok(st) = state().lock() else { return };
	let Some(b) = buf.filter(|b| fits(b, size)) else { return };
	let pl = plane(size);
	if let (true, Some((tmp, n))) = (st.plane_b, &st.tmp) {
		if *n == pl {
			enc.copy_buffer_to_buffer(tmp, 0, b, HEADER + pl, pl);
		}
	}
	enc.clear_buffer(b, HEADER + 2 * pl, Some(TAIL * 4));
}

fn read_back(st: &mut State, device: &wgpu::Device, frame: u64) {
	match st.step {
		Step::Idle => {}
		Step::Copied(f, size) => {
			let Some((rb, _)) = &st.read else { return };
			let ready = st.ready.clone();
			ready.store(false, Ordering::Relaxed);
			rb.slice(..).map_async(wgpu::MapMode::Read, move |r| ready.store(r.is_ok(), Ordering::Relaxed));
			st.step = Step::Mapping(f, frame, size);
		}
		Step::Mapping(f, asked, size) => {
			device.poll(wgpu::PollType::Poll).ok();
			let Some((rb, _)) = &st.read else { return };
			if !st.ready.load(Ordering::Relaxed) {
				if frame > asked + 120 {
					rb.unmap();
					st.step = Step::Idle;
				}
				return;
			}
			if let Ok(data) = rb.slice(..).get_mapped_range() {
				let v: &[u32] = bytemuck::cast_slice(&data);
				eprintln!("{}", report(f, size, v));
			}
			rb.unmap();
			st.step = Step::Idle;
		}
	}
}

/// The stderr line for one read-back frame: `v` = header, key plane, counters.
pub(in crate::viewer) fn report(frame: u64, size: (u32, u32), v: &[u32]) -> String {
	let px = size.0 as usize * size.1 as usize;
	if v.len() < 4 + px + TAIL as usize {
		return format!("metaldiag: frame {frame} short read");
	}
	let (keys, c) = (&v[4..4 + px], &v[4 + px..4 + px + TAIL as usize]);
	let (mut surf, mut vm, mut vo, mut vc) = (0u64, 0u64, 0u64, [0u64; 8]);
	for &k in keys {
		if k == 0 {
			continue;
		}
		surf += 1;
		if k & 2 != 0 {
			vm += 1;
			vc[((k >> 3) & 7) as usize] += 1;
			if k & 4 != 0 {
				vo += 1;
			}
		}
	}
	let r = |a: u32, b: u64| if b == 0 { 0.0 } else { a as f64 / b as f64 };
	let mut s = format!(
		"metaldiag: frame {frame} {}x{} hdr {}x{} | vis px surf {surf} metal {vm} metal_opaque {vo} | opaque frags {} early {} prepass {} | metal frags {} early {} prepass {} alpha<1 {} | x vis metal: noZ {:.2} early {:.2} prepass {:.2} | metal_look all {} ssr {} | sun_occ {} penumbra {} ({:.1} %) full {}",
		size.0, size.1, v[0], v[1], c[1], c[5], c[6], c[2], c[3], c[4], c[11], r(c[2], vm), r(c[3], vm), r(c[4], vm), c[0], c[7], c[8], c[9], 100.0 * r(c[9], c[8] as u64), c[10]
	);
	for (k, name) in ["world", "moby", "tfrag", "tie", "shrub"].iter().enumerate() {
		let b = 16 + 4 * k;
		if c[b] > 0 || vc[k] > 0 {
			s.push_str(&format!(" | {name}: frags {} metal {} early {} prepass {} vis {}", c[b], c[b + 1], c[b + 2], c[b + 3], vc[k]));
		}
	}
	s
}

#[cfg(test)]
#[path = "diag_tests.rs"]
mod tests;
