//! [PC] Per-frame vertex / index buffers without a `create_buffer` each (lane rcpu).
//!
//! The level pass built 10-30 small buffers a frame (water quads, particles, pool lines, shrub billboards, strips, HUD), each a
//! fresh wgpu buffer plus a quad index list built on the CPU. Here they come from a pool: every buffer handed out in frame N
//! goes back to the free list at the start of frame N+1 (`frame_begin`, called by `Gpu::draw`) and is handed out again,
//! by usage and size class (the next power of two, at least 256 bytes). Exact by order: frame N+1's write to a reused buffer
//! is listed after frame N's hand-over (qdefer.rs), so wgpu applies it after frame N's submit, which read the old bytes.
//! Every draw reads only its own range (draw counts, never the buffer size), so the larger buffers draw the same picture.
//! A buffer not reused for `KEEP_FRAMES` frames is dropped ([b107 RVY1-S2]: was 1 frame, so a size class missing for one frame,
//! a pause frame without particles or a count crossing a power of two and back, was made again). Quad lists share one index
//! buffer (`quad_indices`: q*4 + [0, 1, 2, 0, 2, 3], grown by doubling, written once).
//! Bypassed (plain buffers, as before) while the split view is on (its Classic half draws a second frame between two
//! hand-overs) and with RAC_FRAMEBUF_OLD=1 (the old path, for A/B).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use super::GatedQueue;

type Key = (u32, u64);

/// [b107 RVY1-S2] Frames an unused pooled or kept buffer stays before it is dropped.
const KEEP_FRAMES: u64 = 8;

#[derive(Default)]
struct Pool {
	device: Option<wgpu::Device>,
	/// Free buffers with the frame that last used them (the newest at the end: handed out first).
	free: HashMap<Key, Vec<(wgpu::Buffer, u64)>>,
	used: Vec<(Key, wgpu::Buffer)>,
	quads: Option<(wgpu::Buffer, u32)>,
	split: bool,
	/// Frames begun on this pool (`frame_begin`).
	frame: u64,
	/// [b106 RVX3-F2] `kept_upload`'s buffers, by draw site and usage.
	kept: HashMap<(&'static str, u32, u32), Kept>,
}

/// A buffer kept across frames with the bytes written to it last and the frame that last used it.
struct Kept {
	buf: wgpu::Buffer,
	bytes: Vec<u8>,
	frame: u64,
}

static POOL: Mutex<Option<Pool>> = Mutex::new(None);

fn old() -> bool {
	static OLD: OnceLock<bool> = OnceLock::new();
	*OLD.get_or_init(|| std::env::var("RAC_FRAMEBUF_OLD").is_ok_and(|v| v == "1"))
}

fn class(len: u64) -> u64 {
	len.max(256).next_power_of_two()
}

fn plain(device: &wgpu::Device, label: &str, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
	device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: size.max(4).next_multiple_of(4), usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
}

/// Start of a frame (`Gpu::draw`): last frame's buffers become the free list (older unused ones are dropped).
pub(crate) fn frame_begin(device: &wgpu::Device) {
	if old() {
		return;
	}
	let split = crate::splitview::active();
	let mut g = POOL.lock().unwrap_or_else(|e| e.into_inner());
	let p = g.get_or_insert_with(Pool::default);
	if p.device.as_ref() != Some(device) || split {
		*p = Pool { device: (!split).then(|| device.clone()), split, ..Pool::default() };
		return;
	}
	p.split = false;
	let last = p.frame;
	for (k, b) in p.used.drain(..) {
		p.free.entry(k).or_default().push((b, last));
	}
	// Buffers (pooled or kept) unused for `KEEP_FRAMES` frames are dropped.
	p.free.retain(|_, v| {
		v.retain(|&(_, f)| keep(f, last));
		!v.is_empty()
	});
	p.kept.retain(|_, k| keep(k.frame, last));
	p.frame += 1;
}

/// Whether a buffer last used in frame `used` stays in the pool at the start of the frame after `last`.
fn keep(used: u64, last: u64) -> bool {
	last.wrapping_sub(used) < KEEP_FRAMES
}

/// A buffer for this frame only, at least `len` bytes, with `usage | COPY_DST`; its bytes are undefined until written.
pub(crate) fn frame_buffer(device: &wgpu::Device, label: &str, len: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
	if old() {
		return plain(device, label, len, usage);
	}
	let mut g = POOL.lock().unwrap_or_else(|e| e.into_inner());
	let Some(p) = g.as_mut().filter(|p| !p.split && p.device.as_ref() == Some(device)) else {
		return plain(device, label, len, usage);
	};
	let key = (usage.bits(), class(len));
	let b = p.free.get_mut(&key).and_then(Vec::pop).map(|(b, _)| b).unwrap_or_else(|| plain(device, label, key.1, usage));
	p.used.push((key, b.clone()));
	b
}

/// `frame_buffer` with `data` written at 0 (through the deferred queue, as the old `buffer` + `write_buffer` pairs).
pub(crate) fn upload(device: &wgpu::Device, queue: &GatedQueue, label: &str, data: &[u8], usage: wgpu::BufferUsages) -> wgpu::Buffer {
	let b = frame_buffer(device, label, data.len() as u64, usage);
	queue.write_buffer(&b, 0, data);
	b
}

/// [b106 RVX3-F2] `upload` for a draw site that often sends the same bytes frame after frame (the oceans, the world quads while the
/// camera and the effects stand still): `site` = (a fixed name, a number) used at most once per frame. Bytes equal to the ones this
/// site wrote last (in one of the last `KEEP_FRAMES` frames): the kept buffer is handed out again with no write; else they are written into it (a new buffer when they do
/// not fit). Exact: the buffer holds exactly `data` at 0 whenever it is handed out, and a write to it is ordered after the last frame's
/// hand-over like a pooled buffer's (module doc). A site used twice in a frame, the split view, RAC_FRAMEBUF_OLD=1 or another device
/// take `upload` (a fresh frame buffer), so a write never lands under a draw of the same frame.
pub(crate) fn kept_upload(device: &wgpu::Device, queue: &GatedQueue, site: (&'static str, u32), data: &[u8], usage: wgpu::BufferUsages) -> wgpu::Buffer {
	if !old() {
		let mut g = POOL.lock().unwrap_or_else(|e| e.into_inner());
		if let Some(p) = g.as_mut().filter(|p| !p.split && p.device.as_ref() == Some(device)) {
			let frame = p.frame;
			let key = (site.0, site.1, usage.bits());
			let step = kept_step(p.kept.get(&key).map(|k| (k.frame, &k.bytes[..], k.buf.size())), frame, data);
			match (step, p.kept.get_mut(&key)) {
				// used already in this frame: a fresh frame buffer below (the lock is released first, `upload` takes it)
				(KeptStep::Fresh, _) => {}
				(KeptStep::Reuse, Some(k)) => {
					k.frame = frame;
					return k.buf.clone();
				}
				(KeptStep::Write | KeptStep::Grow, Some(k)) => {
					if step == KeptStep::Grow {
						k.buf = plain(device, site.0, class(data.len() as u64), usage);
					}
					queue.write_buffer(&k.buf, 0, data);
					k.bytes.clear();
					k.bytes.extend_from_slice(data);
					k.frame = frame;
					return k.buf.clone();
				}
				_ => {
					let buf = plain(device, site.0, class(data.len() as u64), usage);
					queue.write_buffer(&buf, 0, data);
					p.kept.insert(key, Kept { buf: buf.clone(), bytes: data.to_vec(), frame });
					return buf;
				}
			}
		}
	}
	upload(device, queue, site.0, data, usage)
}

/// What `kept_upload` does with a site's kept buffer (`kept` = its last frame, bytes and buffer size; None = none yet).
#[derive(Clone, Copy, Debug, PartialEq)]
enum KeptStep {
	/// Same bytes as written last: hand the buffer out again, no write.
	Reuse,
	/// Other bytes that fit: write them into the kept buffer.
	Write,
	/// Other bytes that do not fit: a bigger kept buffer, written.
	Grow,
	/// No kept buffer yet: make one, written.
	New,
	/// The site was used already in this frame: a fresh frame buffer (`upload`), the kept one untouched.
	Fresh,
}

fn kept_step(kept: Option<(u64, &[u8], u64)>, frame: u64, data: &[u8]) -> KeptStep {
	match kept {
		None => KeptStep::New,
		Some((f, _, _)) if f == frame => KeptStep::Fresh,
		Some((_, bytes, _)) if bytes == data => KeptStep::Reuse,
		Some((_, _, size)) if size < data.len() as u64 => KeptStep::Grow,
		Some(_) => KeptStep::Write,
	}
}

/// The index list of `n` quads (q*4 + [0, 1, 2, 0, 2, 3]), 6n indices. Pooled: one shared buffer, grown by doubling.
pub(crate) fn quad_indices(device: &wgpu::Device, queue: &GatedQueue, label: &str, n: u32) -> wgpu::Buffer {
	let make = |n: u32| -> (wgpu::Buffer, Vec<u32>) {
		let idx: Vec<u32> = (0..n).flat_map(|q| [q * 4, q * 4 + 1, q * 4 + 2, q * 4, q * 4 + 2, q * 4 + 3]).collect();
		(plain(device, label, idx.len() as u64 * 4, wgpu::BufferUsages::INDEX), idx)
	};
	let pooled = !old() && POOL.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|p| !p.split && p.device.as_ref() == Some(device));
	if !pooled {
		let (b, idx) = make(n);
		queue.write_buffer(&b, 0, bytemuck::cast_slice(&idx));
		return b;
	}
	let mut g = POOL.lock().unwrap_or_else(|e| e.into_inner());
	let p = g.as_mut().expect("checked above");
	match &p.quads {
		Some((b, cap)) if *cap >= n => b.clone(),
		_ => {
			let cap = n.max(256).next_power_of_two();
			let (b, idx) = make(cap);
			queue.write_buffer(&b, 0, bytemuck::cast_slice(&idx));
			p.quads = Some((b.clone(), cap));
			b
		}
	}
}

#[cfg(test)]
mod tests {
	#[test]
	fn size_class() {
		assert_eq!(super::class(0), 256);
		assert_eq!(super::class(257), 512);
		assert_eq!(super::class(4096), 4096);
	}

	/// [b107 RVY1-S2] An unused buffer stays `KEEP_FRAMES` frames, then is dropped.
	#[test]
	fn keep_frames() {
		use super::{keep, KEEP_FRAMES};
		assert!(keep(10, 10));
		assert!(keep(10, 10 + KEEP_FRAMES - 1));
		assert!(!keep(10, 10 + KEEP_FRAMES));
	}

	/// [b106 RVX3-F2] A kept buffer is handed out unwritten only when the bytes are the last ones written and it was not used this
	/// frame; every other case writes the bytes (or takes a fresh frame buffer).
	#[test]
	fn kept_steps() {
		use super::{kept_step, KeptStep::*};
		let (a, b): (&[u8], &[u8]) = (&[1, 2, 3, 4], &[1, 2, 3, 5]);
		assert_eq!(kept_step(None, 7, a), New);
		assert_eq!(kept_step(Some((6, a, 256)), 7, a), Reuse);
		assert_eq!(kept_step(Some((6, a, 256)), 7, b), Write);
		assert_eq!(kept_step(Some((6, a, 2)), 7, b), Grow);
		// same bytes but a shorter / longer list is not the same
		assert_eq!(kept_step(Some((6, &a[..3], 256)), 7, a), Write);
		assert_eq!(kept_step(Some((6, a, 256)), 7, &a[..3]), Write);
		// used this frame already: never written under this frame's earlier draw
		assert_eq!(kept_step(Some((7, a, 256)), 7, a), Fresh);
		assert_eq!(kept_step(Some((7, a, 256)), 7, b), Fresh);
	}
}
