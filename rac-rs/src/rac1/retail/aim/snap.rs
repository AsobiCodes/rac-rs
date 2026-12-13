//! What the crosshair casts (aim.rs `aim_point`) and the held-moby joint call (`joint0`) may leave changed besides the registers
//! and the line-test records `modcam::cast` puts back: the scratchpad (the line test's work area), VU0 memory, the stack below
//! the caller and the moby table (a test that meets a moby bumps its word +0x9c). A hook casts in the middle of retail's own
//! work, so all of it is put back as it was. Moved out of aim.rs 2026-12-05 (b106 review RVX2-B2 / F1): the copies live in
//! kept buffers (no allocation per aiming field), the moby table includes its last slot and is bounded by `sane_span`, and
//! the put-back writes only the 64-byte chunks that differ (the same bytes as a full copy).

#[allow(unused_imports)]
use crate::retail::disc::va;
use ee_oracle::cpu::Cpu;
use std::cell::RefCell;

const PTR: u32 = 0x01ff_ffff;
const STACK_SNAP: usize = 0x4000;
/// Put-back granule: a chunk equal to the copy is not written.
const CHUNK: usize = 64;
/// The level byte (ram_globals.rs `LEVEL`).
const LEVEL: usize = 0x15ed84;

#[derive(Default)]
struct Bufs {
	spr: Vec<u8>,
	vu0d: Vec<u8>,
	vu0m: Vec<u8>,
	stack: Vec<u8>,
	mobys: Vec<u8>,
}

thread_local! {
	/// Free buffer sets (a pool, not one set: a snap taken while another is open, e.g. a hook inside `joint0`'s call, gets its own).
	static POOL: RefCell<Vec<Bufs>> = const { RefCell::new(Vec::new()) };
}

pub(super) struct Snap {
	b: Bufs,
	lo: usize,
	mb: usize,
}

impl Snap {
	pub(super) fn take(c: &mut Cpu) -> Snap {
		let mut b = POOL.with(|p| p.borrow_mut().pop()).unwrap_or_default();
		let sp = (c.g(29) as u32 & PTR) as usize;
		let lo = sp.saturating_sub(STACK_SNAP);
		fill(&mut b.spr, &c.mem.spr);
		fill(&mut b.vu0d, &c.mem.vu0d);
		fill(&mut b.vu0m, &c.mem.vu0m);
		fill(&mut b.stack, &c.mem.ram[lo..sp]);
		let mb = match table_bytes(c) {
			Some((s, e)) => {
				fill(&mut b.mobys, &c.mem.ram[s..e]);
				s
			}
			None => {
				b.mobys.clear();
				0
			}
		};
		Snap { b, lo, mb }
	}

	pub(super) fn restore(self, c: &mut Cpu) {
		let Snap { b, lo, mb } = self;
		if c.mem.vu0m != b.vu0m {
			c.mem.vu0m.copy_from_slice(&b.vu0m);
			c.mem.vu0m_changed();
		}
		put_back(&mut c.mem.spr, &b.spr);
		put_back(&mut c.mem.vu0d, &b.vu0d);
		put_back(&mut c.mem.ram[lo..lo + b.stack.len()], &b.stack);
		put_back(&mut c.mem.ram[mb..mb + b.mobys.len()], &b.mobys);
		POOL.with(|p| p.borrow_mut().push(b));
	}
}

/// The moby table's bytes `[first slot, end of the last slot)`: the end word is the START of the last slot (ram_globals.rs
/// `moby_span`); None when the table words are not a sane span.
fn table_bytes(c: &mut Cpu) -> Option<(usize, usize)> {
	let (ts, te) = crate::retail::table(c.mem.ram[va(LEVEL)] as u32);
	let (s, e) = crate::retail::ram_globals::sane_span(c.mem.rd32(ts) & PTR, c.mem.rd32(te) & PTR)?;
	let end = (e as usize + 0x100).min(c.mem.ram.len());
	(s as usize <= end).then_some((s as usize, end))
}

fn fill(dst: &mut Vec<u8>, src: &[u8]) {
	dst.clear();
	dst.extend_from_slice(src);
}

/// `dst = src`, writing only the chunks that differ.
fn put_back(dst: &mut [u8], src: &[u8]) {
	for (d, s) in dst.chunks_mut(CHUNK).zip(src.chunks(CHUNK)) {
		if d != s {
			d.copy_from_slice(s);
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use ee_oracle::mem::Mem;

	const T0: u32 = 0x0010_0000;

	/// A machine on level 3 (table words 0x15ff58 / 0x15ff60) with `slots` moby slots at `T0`, patterned memory and sp 0x1f0000.
	fn machine(slots: u32) -> Cpu {
		let mut c = Cpu::new(Mem::new());
		for (i, v) in c.mem.spr.iter_mut().enumerate() {
			*v = (i * 7) as u8;
		}
		for (i, v) in c.mem.vu0d.iter_mut().enumerate() {
			*v = (i * 3) as u8;
		}
		for (i, v) in c.mem.vu0m.iter_mut().enumerate() {
			*v = (i * 5) as u8;
		}
		for a in (T0 as usize..0x0020_0000).step_by(4) {
			c.mem.ram[a] = (a >> 4) as u8;
		}
		c.mem.ram[LEVEL] = 3;
		c.mem.wr32(0x15ff58, T0);
		c.mem.wr32(0x15ff60, T0 + (slots - 1) * 0x100);
		c.s(29, 0x001f_0000);
		c
	}

	/// What a cast may do: scratch the scratchpad, VU0, the stack and every moby slot (the last one too).
	fn scramble(c: &mut Cpu, slots: u32) {
		c.mem.spr[0x10..0x90].fill(0xee);
		c.mem.vu0d[0x200] ^= 0xff;
		c.mem.vu0m[0x7f] ^= 0xff;
		c.mem.ram[0x001e_f000..0x001e_f040].fill(0xab);
		for i in 0..slots {
			let m = (T0 + i * 0x100) as usize;
			c.mem.ram[m + 0x9c] ^= 0x5a;
			c.mem.ram[m + 0xa4] = 0x33;
		}
	}

	#[test]
	fn restore_leaves_memory_byte_identical() {
		for slots in [4u32, 1, 9, 2] {
			// The kept buffers of the previous (other sized) round are reused.
			let mut c = machine(slots);
			let (ram, spr, vu0d, vu0m) = (c.mem.ram.clone(), c.mem.spr.clone(), c.mem.vu0d.clone(), c.mem.vu0m.clone());
			let snap = Snap::take(&mut c);
			scramble(&mut c, slots);
			snap.restore(&mut c);
			assert!(c.mem.ram == ram, "ram differs with {slots} slots");
			assert!(c.mem.spr == spr && c.mem.vu0d == vu0d && c.mem.vu0m == vu0m);
		}
	}

	#[test]
	fn nested_snaps_keep_their_own_copies() {
		let mut c = machine(3);
		let ram = c.mem.ram.clone();
		let outer = Snap::take(&mut c);
		scramble(&mut c, 3);
		let inner = Snap::take(&mut c);
		let mid = c.mem.ram.clone();
		c.mem.ram[T0 as usize + 0x2a4] = 0x77;
		inner.restore(&mut c);
		assert!(c.mem.ram == mid);
		outer.restore(&mut c);
		assert!(c.mem.ram == ram);
	}

	#[test]
	fn garbage_table_words_never_read_past_ram() {
		let mut c = machine(2);
		c.mem.wr32(0x15ff58, 0x01ff_fe00);
		c.mem.wr32(0x15ff60, 0x01ff_ff00);
		let snap = Snap::take(&mut c);
		assert_eq!(snap.b.mobys.len(), 0x200);
		snap.restore(&mut c);
		c.mem.wr32(0x15ff60, 0x01ff_ff40);
		let snap = Snap::take(&mut c);
		assert!(snap.b.mobys.is_empty());
		snap.restore(&mut c);
	}
}
