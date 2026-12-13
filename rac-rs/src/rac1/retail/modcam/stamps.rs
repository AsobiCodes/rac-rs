//! What the Modern camera's line tests (`seg_raw`, retail's segment test `seg_collide`) leave behind on the mobys, and the test
//! switch that measures it.
//!
//! [C] seg_collide stamps every moby that passes its broadphase with the query id (`moby + 0x9c`, the id is `++DAT_00173e50`) and
//! tests a moby only when the old stamp differs from the id (overlay.elf.c seg_collide: `*(int *)(moby + 0x9c) = id` next to the
//! `old != id` test). `seg_raw` puts the result block back (it holds the id counter) but until now not the stamps: after a
//! camera probe the counter is back at N while the probed mobys hold N + 1, so retail's NEXT query takes id N + 1 and silently
//! skips every moby the probe touched. The Shoulder probes (`shoulder::probes`, five segments a field right beside Ratchet) use
//! `seg_clean`, which puts the stamps back too: retail then sees exactly what it would without them.
//!
//! RAC_BOOM_STAMP_FIX (TEST ONLY, temporary, default 0 = every other camera test as before, i.e. today's default RAM): bit 0 puts
//! the stamps back after EVERY `seg_mask` line test of the camera (boom, ceiling, drop / open-space rays, crosshair cast: the
//! effect on retail is what is measured); bit 1 (value 2 or 3) compares all 32 MB of RAM before and after each of the first
//! `DIAG_CALLS` line tests and prints one `stamp-diff` line to stderr for each one that left a trace.
use super::*;
use std::sync::{atomic::AtomicU32, OnceLock};

/// Line tests the diagnostic (bit 1 of the switch, value 2) checks: a 32 MB copy and compare each.
const DIAG_CALLS: u32 = 4000;

/// A moby's touch index (+0xa4) and query stamp (+0x9c) before a line test.
pub(super) type Saved = Vec<(u8, u32)>;

/// The switch's bits from the env text (anything not a number is 0).
fn bits(v: Option<&str>) -> u32 {
	v.and_then(|v| v.trim().parse().ok()).unwrap_or(0)
}

fn switch() -> u32 {
	static S: OnceLock<u32> = OnceLock::new();
	*S.get_or_init(|| bits(std::env::var("RAC_BOOM_STAMP_FIX").ok().as_deref()))
}

pub(super) fn save(c: &mut Cpu, ms: &[u32]) -> Saved {
	ms.iter().map(|&m| (c.mem.rd8(m + 0xa4), c.mem.rd32(m + 0x9c))).collect()
}

/// Puts the touch indexes back, and the query stamps when `stamps`.
pub(super) fn restore(c: &mut Cpu, ms: &[u32], saved: &Saved, stamps: bool) {
	for (&m, &(touch, stamp)) in ms.iter().zip(saved) {
		c.mem.wr8(m + 0xa4, touch);
		if stamps {
			c.mem.wr32(m + 0x9c, stamp);
		}
	}
}

/// The camera's line test with the line-test mask as a parameter; the stamps stay as the test left them unless the test switch
/// (bit 0) says to put them back.
pub(super) fn seg_mask(c: &mut Cpu, lv: &Lv, a: [f32; 3], b: [f32; 3], mask: u32) -> Option<[f32; 3]> {
	run(c, lv, a, b, mask, switch() & 1 != 0)
}

/// The camera's line test (mask 0xb4) that leaves no trace on the mobys at all (the Shoulder probes).
pub(super) fn seg_clean(c: &mut Cpu, lv: &Lv, a: [f32; 3], b: [f32; 3]) -> Option<[f32; 3]> {
	run(c, lv, a, b, 0xb4, true)
}

fn run(c: &mut Cpu, lv: &Lv, a: [f32; 3], b: [f32; 3], mask: u32, keep: bool) -> Option<[f32; 3]> {
	static CALLS: AtomicU32 = AtomicU32::new(0);
	let n = CALLS.load(Ordering::Relaxed);
	if switch() & 2 == 0 || n >= DIAG_CALLS {
		return seg_raw(c, lv, a, b, mask, keep);
	}
	CALLS.store(n + 1, Ordering::Relaxed);
	let before = c.mem.ram.to_vec();
	let hit = seg_raw(c, lv, a, b, mask, keep);
	report(n, mask, keep, &before, &c.mem.ram);
	hit
}

/// What retail's line test (seg_collide) leaves behind when a retail call outside the camera runs it (retail/auto_gadget.rs: the
/// Versa-Target selectors' line of sight): the level's result block (0x80 bytes, it holds the query id counter), the moby touch
/// ring (0x1000 bytes) and every live moby's touch index (+0xa4) and query stamp (+0x9c), the last slot included. `save` before the
/// call, `put_back` after; one record is refilled call after call (its buffers are kept).
#[derive(Default)]
pub(crate) struct SegSide {
	res: (u32, Vec<u8>),
	ring: (u32, Vec<u8>),
	ms: Vec<u32>,
	touch: Saved,
}

/// `dst` = the `n` RAM bytes at `a` (buffer kept).
fn fill(dst: &mut (u32, Vec<u8>), c: &Cpu, a: u32, n: usize) {
	let at = (a & 0x01ff_ffff) as usize;
	dst.0 = a;
	dst.1.clear();
	dst.1.extend_from_slice(&c.mem.ram[at..at + n]);
}

impl SegSide {
	/// Refills the record from RAM; false on a level without a line-test entry in `LVS` (none today: all 19 have one).
	pub(crate) fn save(&mut self, c: &mut Cpu, level: u32) -> bool {
		let Some(lv) = lv_of(level) else { return false };
		self.ms.clear();
		if let Some((s, e)) = crate::retail::ram_globals::moby_span(&mut c.mem, level) {
			self.ms.extend((s..=e).step_by(0x100));
		}
		self.touch.clear();
		for &m in &self.ms {
			self.touch.push((c.mem.rd8(m + 0xa4), c.mem.rd32(m + 0x9c)));
		}
		fill(&mut self.res, c, lv.res, 0x80);
		fill(&mut self.ring, c, lv.ring, 0x1000);
		true
	}
	pub(crate) fn put_back(&self, c: &mut Cpu) {
		put(c, self.res.0, &self.res.1);
		put(c, self.ring.0, &self.ring.1);
		restore(c, &self.ms, &self.touch, true);
	}
}

/// The line test with a mask (`seg_mask`, also the crosshair cast); `keep` puts the mobys' query stamps back (`stamps.rs`).
fn seg_raw(c: &mut Cpu, lv: &Lv, a: [f32; 3], b: [f32; 3], mask: u32, keep: bool) -> Option<[f32; 3]> {
	// The saved bytes live in a per-thread scratch whose buffers are kept call after call (8-30 line tests a field); taken out
	// for the call, so a nested line test (none known) gets a fresh one. Same reads, same writes, same order as before.
	let mut sb = SEG_BUFS.with(|s| std::mem::take(&mut *s.borrow_mut()));
	ram_into(&mut sb.res, c, lv.res, 0x80);
	ram_into(&mut sb.ring, c, lv.ring, 0x1000);
	mobys_into(&mut sb.ms, c, lv.level);
	sb.touch.clear();
	for &m in &sb.ms {
		sb.touch.push((c.mem.rd8(m + 0xa4), c.mem.rd32(m + 0x9c)));
	}
	let sp = c.g(29) as u32;
	let buf = (sp.wrapping_sub(0x200)) & !0xf;
	ram_into(&mut sb.stack, c, buf.wrapping_sub(0x400), 0x600);
	wv(c, buf, a);
	wf(c, buf + 12, 1.0);
	wv(c, buf + 0x10, b);
	wf(c, buf + 0x1c, 1.0);
	c.s(29, buf.wrapping_sub(0x40) as i32 as i64 as u64);
	c.s(4, buf as i32 as i64 as u64);
	c.s(5, (buf + 0x10) as i32 as i64 as u64);
	c.s(6, mask as u64);
	// The hero's own moby is not a wall.
	let hero = c.mem.rd32(crate::retail::disc::va(HERO_MOBY));
	c.s(7, hero as i32 as i64 as u64);
	// No collision-event record (t0 = 0, as retail's plain line tests pass): with a stale t0 the test copies 0x24 bytes from
	// it into the event ring when it meets a moby with flag 0x4000 (FUN_001e24d8 tail), a fault when t0 holds no pointer.
	c.s(8, 0);
	// Nor is the follow camera's hidden marker (class 1007, slot 0x166fd4 Eudora / 0x1672d4 Rilgar, created at the
	// camera position by cam_helper_sync FUN_001ddcd0 and kept there by its update): it rides on the eye, so a boom
	// test that sees it pulls in, the marker follows, the boom releases into it again: the camera pulsed (cam_pulse.md).
	// Retail's own end sphere passes it as the ignored moby (FUN_001e35c8 a3, overlay.elf.c:172530); here the hero takes
	// that argument, so its collision pointer +0x94 (seg_collide skips mobys whose +0x94 is 0) is cleared for the call.
	let mk = c.mem.rd32(lv.marker_slot()) & 0x01ff_ffff;
	let mk_col = (mk != 0).then(|| c.mem.rd32(mk + 0x94));
	if mk != 0 {
		c.mem.wr32(mk + 0x94, 0);
	}
	c.call(lv.seg);
	if let Some(v) = mk_col {
		c.mem.wr32(mk + 0x94, v);
	}
	let hit = c.g(2) as u32 & 1 != 0;
	let p = rv(c, lv.res + 0x20);
	shoulder::note_hit(c, lv, hit);
	put(c, lv.res, &sb.res);
	put(c, lv.ring, &sb.ring);
	restore(c, &sb.ms, &sb.touch, keep);
	put(c, buf.wrapping_sub(0x400), &sb.stack);
	c.s(29, sp as i32 as i64 as u64);
	SEG_BUFS.with(|s| *s.borrow_mut() = sb);
	hit.then_some(p)
}

/// `dst` = the `n` RAM bytes at `a` (`ram` into a kept buffer).
fn ram_into(dst: &mut Vec<u8>, c: &Cpu, a: u32, n: u32) {
	let a = (a & 0x01ff_ffff) as usize;
	dst.clear();
	dst.extend_from_slice(&c.mem.ram[a..a + n as usize]);
}

/// `seg_raw`'s kept buffers: result block, touch ring, stack below the call frame, moby slots and their touch index / stamp.
#[derive(Default)]
struct SegBufs {
	res: Vec<u8>,
	ring: Vec<u8>,
	stack: Vec<u8>,
	ms: Vec<u32>,
	touch: Saved,
}
thread_local! {
	static SEG_BUFS: std::cell::RefCell<SegBufs> = std::cell::RefCell::new(SegBufs::default());
}

/// `mobys` into a kept buffer (the same slots: read again every call, the table can grow or shrink between two hands of one field).
fn mobys_into(dst: &mut Vec<u32>, c: &mut Cpu, level: u32) {
	dst.clear();
	// The end word is the START of the last slot (ram_globals.rs `moby_span`): it is walked too.
	if let Some((s, e)) = crate::retail::ram_globals::moby_span(&mut c.mem, level) {
		dst.extend((s..=e).step_by(0x100));
	}
}

/// Up to `RANGES` differing byte ranges (start, length; bytes closer than 8 are one range) and the total of differing bytes.
pub(crate) fn diff(before: &[u8], after: &[u8]) -> (u32, Vec<(usize, usize)>) {
	const RANGES: usize = 6;
	let (mut total, mut ranges) = (0u32, Vec::<(usize, usize)>::new());
	for (i, (x, y)) in before.chunks(0x1000).zip(after.chunks(0x1000)).enumerate() {
		if x == y {
			continue;
		}
		for j in x.iter().zip(y).enumerate().filter(|(_, (p, q))| p != q).map(|(j, _)| j) {
			let at = i * 0x1000 + j;
			total += 1;
			if ranges.last().is_some_and(|r| at < r.0 + r.1 + 8) {
				let r = ranges.last_mut().unwrap();
				r.1 = at + 1 - r.0;
			} else if ranges.len() < RANGES {
				ranges.push((at, 1));
			}
		}
	}
	(total, ranges)
}

fn report(n: u32, mask: u32, keep: bool, before: &[u8], after: &[u8]) {
	let (total, ranges) = diff(before, after);
	if total > 0 {
		let r: Vec<String> = ranges.iter().map(|&(s, l)| format!("{s:#x}+{l}")).collect();
		eprintln!("stamp-diff call={n} mask={mask:#x} kept={} bytes={total} ranges={}", keep as u8, r.join(","));
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_switch_reads_plain_numbers_only() {
		assert_eq!([bits(None), bits(Some("")), bits(Some("x")), bits(Some("1")), bits(Some(" 3 "))], [0, 0, 0, 1, 3]);
	}

	#[test]
	fn the_diff_lists_ranges_and_counts_bytes() {
		let mut a = vec![0u8; 0x3000];
		let b = a.clone();
		assert_eq!(diff(&a, &b), (0, vec![]));
		a[0x10] = 1;
		a[0x1004] = 7;
		a[0x1006] = 7;
		a[0x2fff] = 9;
		let (n, r) = diff(&a, &b);
		assert_eq!((n, r), (4, vec![(0x10, 1), (0x1004, 3), (0x2fff, 1)]));
	}
}
