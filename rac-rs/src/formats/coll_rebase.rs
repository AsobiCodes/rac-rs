//! [PC] Crater collision, the in-place rebase (build 89 C; `b89\handoff_C.md`). The rebuilt tree at `REGION` holds only the head,
//! every y-table, the x-tables of the rows that hold a rebuilt cell and the rebuilt cells; every other y-table entry points back at the
//! ORIGINAL x-table in the game's tree (`orig`). Cell words are offsets from the tree base (24 bits), so the live words of those
//! original x-tables are shifted in place by `delta = orig - REGION` (cells and x-tables keep their place; only the base moved).
//! A live word is shifted iff `(w >> 8) >= delta`: the builder takes only trees whose cell offsets stay below `delta` and below
//! `2^24 - delta`, so a word tells by itself whether it is shifted (shift and unshift are idempotent per word). Nothing here knows
//! which x-tables are shifted except the region's own y-tables: entries `>= delta` point outside the region, at `t_new + entry` =
//! an original x-table. So every step works from RAM alone (savestates, a new process after R&C2's F9).

fn r16(m: &[u8], o: usize) -> Option<usize> {
	m.get(o..o.checked_add(2)?).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize)
}

fn r32(m: &[u8], o: usize) -> Option<u32> {
	m.get(o..o.checked_add(4)?).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// The pristine form of cell word `w` (`delta` 0 = no shift in force).
#[inline]
pub fn pristine(w: u32, delta: u32) -> u32 {
	if delta != 0 && (w >> 8) >= delta {
		w.wrapping_sub(delta << 8)
	} else {
		w
	}
}

/// The shifted form of a live cell word (empty words stay).
#[inline]
pub fn shifted(w: u32, delta: u32) -> u32 {
	if (w >> 8) != 0 && (w >> 8) < delta {
		w.wrapping_add(delta << 8)
	} else {
		w
	}
}

/// Whether the tree's cells (largest live cell offset `max_off`) can be shifted by `delta` and told apart afterwards.
pub fn fits(max_off: u32, delta: u32) -> bool {
	(max_off as u64) < delta as u64 && (max_off as u64 + delta as u64) < 1 << 24
}

/// The original x-tables the tree at `mem[0]` (= address `t_new`) reaches outside itself: y-table entries `>= delta`, as absolute
/// addresses `t_new + entry`, sorted and deduplicated. None when the head does not read.
pub fn foreign(mem: &[u8], t_new: u32, delta: u32) -> Option<Vec<u32>> {
	let zn = r16(mem, 2)?;
	let mut out = Vec::new();
	for zi in 0..zn {
		let zo = r16(mem, 4 + 2 * zi)? * 4;
		if zo == 0 {
			continue;
		}
		let yn = r16(mem, zo + 2)?;
		for yi in 0..yn {
			let e = r32(mem, zo + 4 + 4 * yi)?;
			if e != 0 && e >= delta {
				out.push(t_new.checked_add(e)?);
			}
		}
	}
	out.sort_unstable();
	out.dedup();
	Some(out)
}

/// The word slice of the x-table at absolute address `a` (None past the RAM).
fn words(ram: &[u8], a: u32) -> Option<std::ops::Range<usize>> {
	let a = a as usize;
	let xn = r16(ram, a + 2)?;
	let r = a + 4..a + 4 + 4 * xn;
	(r.end <= ram.len()).then_some(r)
}

/// Shifts (`add`) or unshifts every live word of the x-tables at `xt` (idempotent per word).
pub fn shift(ram: &mut [u8], xt: &[u32], delta: u32, add: bool) {
	for &a in xt {
		let Some(r) = words(ram, a) else { continue };
		for c in ram[r].chunks_exact_mut(4) {
			let w = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
			let v = if add { shifted(w, delta) } else { pristine(w, delta) };
			if v != w {
				c.copy_from_slice(&v.to_le_bytes());
			}
		}
	}
}

/// True when every live word of the x-tables at `xt` is shifted (false at the first that is not: the game wrote the tree again).
pub fn all_shifted(ram: &[u8], xt: &[u32], delta: u32) -> bool {
	xt.iter().all(|&a| {
		words(ram, a).is_some_and(|r| {
			ram[r].chunks_exact(4).all(|c| {
				let o = u32::from_le_bytes([c[0], c[1], c[2], c[3]]) >> 8;
				o == 0 || o >= delta
			})
		})
	})
}

/// How many slices the per-field reload probe (`sampled`) walks the region's y entries in: a reload of the whole tree is seen at the
/// first field, a reload of a part of it within `SLICES` fields (build 89 C stage 4: `foreign` + `all_shifted` over every entry and
/// word cost 80..190 us per field on the big trees; the Steam Deck is the target). The phase is game RAM (the table's field count,
/// review 89 m1), so a quick save loaded in a new process probes the same slice on the same field.
pub const SLICES: usize = 8;

/// The original x-tables reached by slice `k` (mod the slice count) of the y entries of the tree at `mem[0]` (= address `t_new`):
/// `SLICES` contiguous runs of all its y entries in z order (fewer when there are fewer entries). A run that reaches none takes
/// all the other entries instead, so every slice of a tree that reaches any sees a whole reload. Unsorted; None as `foreign`.
pub fn foreign_slice(mem: &[u8], t_new: u32, delta: u32, k: usize) -> Option<Vec<u32>> {
	let zn = r16(mem, 2)?;
	let mut rows = Vec::with_capacity(zn);
	for zi in 0..zn {
		let zo = r16(mem, 4 + 2 * zi)? * 4;
		if zo != 0 {
			rows.push((zo + 4, r16(mem, zo + 2)?));
		}
	}
	let total: usize = rows.iter().map(|r| r.1).sum();
	let n = SLICES.min(total).max(1);
	let k = k % n;
	let (lo, hi) = (k * total / n, (k + 1) * total / n);
	let walk = |from: usize, to: usize, out: &mut Vec<u32>| -> Option<()> {
		let mut g = 0;
		for &(o, yn) in &rows {
			if g >= to {
				break;
			}
			for i in from.max(g)..to.min(g + yn) {
				let e = r32(mem, o + 4 * (i - g))?;
				if e != 0 && e >= delta {
					out.push(t_new.checked_add(e)?);
				}
			}
			g += yn;
		}
		Some(())
	};
	let mut out = Vec::new();
	walk(lo, hi, &mut out)?;
	if out.is_empty() {
		walk(hi, total, &mut out)?;
		walk(0, lo, &mut out)?;
	}
	Some(out)
}

/// The per-field reload probe of the tree at `mem[0]` (= address `t_new`, its words shifted by `delta` in `ram`): `all_shifted` over
/// the x-tables of slice `k` (`foreign_slice`; the caller's phase, game RAM). Only for spotting a reload: every step that unshifts
/// words checks them all first. True when the region does not read (as `foreign` = none).
pub fn sampled(mem: &[u8], t_new: u32, ram: &[u8], delta: u32, k: usize) -> bool {
	foreign_slice(mem, t_new, delta, k).is_none_or(|xt| all_shifted(ram, &xt, delta))
}

/// The per-field whole-reload probe (build 90 C, review 89 M1): the FIRST live word of every original x-table the tree at `mem[0]`
/// (= address `t_new`) reaches is still shifted in `ram`. A reload of the tree (the game decompresses it front to back) reverts the
/// first word of an x-table before the rest of it, so the field after it reaches any x-table sees it; `sampled` walks every word
/// over `SLICES` fields. No allocation; true when the region does not read.
pub fn firsts_shifted(mem: &[u8], t_new: u32, ram: &[u8], delta: u32) -> bool {
	let first_ok = |a: usize| -> bool {
		let Some(xn) = r16(ram, a + 2) else { return false };
		for xi in 0..xn {
			match r32(ram, a + 4 + 4 * xi) {
				None => return false,
				Some(w) if w >> 8 != 0 => return w >> 8 >= delta,
				Some(_) => {}
			}
		}
		true
	};
	let Some(zn) = r16(mem, 2) else { return true };
	for zi in 0..zn {
		let Some(zo) = r16(mem, 4 + 2 * zi).map(|z| z * 4) else { return true };
		if zo == 0 {
			continue;
		}
		let Some(yn) = r16(mem, zo + 2) else { return true };
		for yi in 0..yn {
			let Some(e) = r32(mem, zo + 4 + 4 * yi) else { return true };
			if e != 0 && e >= delta && !first_ok(t_new.wrapping_add(e) as usize) {
				return false;
			}
		}
	}
	true
}

/// Every live word of the x-tables at `xt` is a cell of the tree at `tree` (`len` bytes, its cell offsets below `delta`): offset a
/// multiple of 16, a non-zero size, inside the tree. `shifted_too`: words may also be shifted (read through `pristine`); else
/// every word must be pristine. Review 89 m3 (fresh x-tables before the shift) and the unhook proof (another block over the
/// x-tables, a temporary WAD block, is never written).
pub fn of_tree(ram: &[u8], xt: &[u32], delta: u32, len: u32, shifted_too: bool) -> bool {
	xt.iter().all(|&a| {
		words(ram, a).is_some_and(|r| {
			ram[r].chunks_exact(4).all(|c| {
				let w = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
				if w >> 8 == 0 {
					return true;
				}
				if w >> 8 >= delta && !shifted_too {
					return false;
				}
				let p = pristine(w, delta);
				let (o, q) = (p >> 8, p & 0xff);
				o % 16 == 0 && q != 0 && o < delta && o as u64 + 16 * q as u64 <= len as u64
			})
		})
	})
}

/// FNV-1a over 32-bit words (the per-field hashes below; 4x fewer rounds than the byte-wise `coll_cells::head_hash`).
fn fold(h: u64, w: u32) -> u64 {
	(h ^ w as u64).wrapping_mul(0x100_0000_01b3)
}

const FNV: u64 = 0xcbf2_9ce4_8422_2325;

/// The tree's skeleton hash (every field, build 90 C, review 89 m4): the head (z0, zn and the z-table) and every y-table's first
/// word (y0, yn). Another tree streamed over this one writes its head first. None when the head does not read.
pub fn skeleton(mem: &[u8]) -> Option<u64> {
	let zn = r16(mem, 2)?;
	let mut h = fold(FNV, r32(mem, 0)?);
	for zi in 0..zn {
		let zo = r16(mem, 4 + 2 * zi)? * 4;
		h = fold(h, zo as u32);
		if zo != 0 {
			h = fold(h, r32(mem, zo)?);
		}
	}
	Some(h)
}

/// The hash of slice `k` (mod `SLICES`) of the tree's y-tables (the z rows `zi % SLICES == k`, every word): one per field, so
/// every y entry is compared within `SLICES` fields (the build 89 full `tree_hash` per field cost 14..58 us on the big trees).
pub fn y_slice(mem: &[u8], k: usize) -> Option<u64> {
	let zn = r16(mem, 2)?;
	let mut h = FNV;
	for zi in (k % SLICES..zn).step_by(SLICES) {
		let zo = r16(mem, 4 + 2 * zi)? * 4;
		if zo == 0 {
			continue;
		}
		let yn = r16(mem, zo + 2)?;
		for i in 0..=yn {
			h = fold(h, r32(mem, zo + 4 * i)?);
		}
	}
	Some(h)
}

/// `y_slice` of every slice (made once, when the table starts).
pub fn y_slices(mem: &[u8]) -> Option<[u64; SLICES]> {
	let mut out = [0; SLICES];
	for (k, h) in out.iter_mut().enumerate() {
		*h = y_slice(mem, k)?;
	}
	Some(out)
}

/// Unshifts every x-table of the tree at `mem[0]` (a byte copy of the game's tree, whose head and y-tables are never shifted): the
/// pristine tree for the builder.
pub fn unshift_copy(mem: &mut [u8], delta: u32) {
	if delta == 0 {
		return;
	}
	let mut xt = Vec::new();
	let Some(zn) = r16(mem, 2) else { return };
	for zi in 0..zn {
		let Some(zo) = r16(mem, 4 + 2 * zi).map(|z| z * 4) else { return };
		if zo == 0 {
			continue;
		}
		let Some(yn) = r16(mem, zo + 2) else { return };
		for yi in 0..yn {
			match r32(mem, zo + 4 + 4 * yi) {
				Some(0) => {}
				Some(e) => xt.push(e),
				None => return,
			}
		}
	}
	shift(mem, &xt, delta, false);
}

/// A quick sanity walk of a tree before a table is made for it (review 88 m1: a stale res word must never let the shift write into
/// a block that is not a collision tree): sane counts, every table and cell inside `limit` bytes, at most `budget` words read.
/// Some(the tree's length: the end of its last table or cell) when sane.
pub fn sane(mem: &[u8], limit: usize, budget: usize) -> Option<u32> {
	let mut left = budget;
	let mut one = || -> Option<Option<u32>> {
		let zn = r16(mem, 2)?;
		if zn == 0 || zn > 4096 {
			return Some(None);
		}
		let mut live = 0usize;
		let mut end = 4 + 2 * zn;
		for zi in 0..zn {
			let zo = r16(mem, 4 + 2 * zi)? * 4;
			if zo == 0 {
				continue;
			}
			let yn = r16(mem, zo + 2)?;
			left = left.checked_sub(yn + 1)?;
			end = end.max(zo + 4 + 4 * yn);
			for yi in 0..yn {
				let yo = r32(mem, zo + 4 + 4 * yi)? as usize;
				if yo == 0 {
					continue;
				}
				if yo % 4 != 0 || yo >= limit {
					return Some(None);
				}
				let xn = r16(mem, yo + 2)?;
				left = left.checked_sub(xn + 1)?;
				end = end.max(yo + 4 + 4 * xn);
				for xi in 0..xn {
					let w = r32(mem, yo + 4 + 4 * xi)?;
					let (o, q) = ((w >> 8) as usize, (w & 0xff) as usize);
					if o != 0 {
						if o % 16 != 0 || q == 0 || o + 16 * q > limit {
							return Some(None);
						}
						end = end.max(o + 16 * q);
						live += 1;
					}
				}
			}
		}
		Some((live > 0 && end <= limit).then_some(end as u32))
	};
	one().flatten()
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A region at 0 (head, 2 z rows of 3 / 7 y entries, one empty, one pointing into itself) reaching 8 x-tables of 3 live words
	/// each at 0x1000 + 0x40 * i, shifted by `D`.
	const D: u32 = 0x1000;
	fn ram() -> (Vec<u8>, Vec<u32>) {
		let mut ram = vec![0u8; 0x1400];
		let w16 = |r: &mut Vec<u8>, o: usize, v: u16| r[o..o + 2].copy_from_slice(&v.to_le_bytes());
		let w32 = |r: &mut Vec<u8>, o: usize, v: u32| r[o..o + 4].copy_from_slice(&v.to_le_bytes());
		w16(&mut ram, 2, 2);
		w16(&mut ram, 4, 0x10 / 4);
		w16(&mut ram, 6, 0x40 / 4);
		let xt: Vec<u32> = (0..8).map(|i| 0x1000 + 0x40 * i).collect();
		let ys: [(usize, Vec<u32>); 2] = [(0x10, vec![xt[0], 0, xt[1]]), (0x40, vec![xt[2], xt[3], 0x80, xt[4], xt[5], xt[6], xt[7]])];
		for (zo, es) in &ys {
			w16(&mut ram, zo + 2, es.len() as u16);
			for (i, e) in es.iter().enumerate() {
				w32(&mut ram, zo + 4 + 4 * i, *e);
			}
		}
		for &a in &xt {
			w16(&mut ram, a as usize + 2, 4);
			for (k, w) in [0x10u32 << 8 | 1, 0, 0x20 << 8 | 2, 0x30 << 8 | 1].iter().enumerate() {
				w32(&mut ram, a as usize + 4 + 4 * k, *w);
			}
		}
		shift(&mut ram, &xt, D, true);
		(ram, xt)
	}

	/// The slices together reach exactly `foreign`'s x-tables, none is empty; a whole reload is seen by every slice; one pristine
	/// word by at least one slice of every `SLICES` in a row.
	#[test]
	fn coll_rebase_sampled_probe_finds_reloads() {
		let (mut ram, xt) = ram();
		let region = ram[..0x100].to_vec();
		assert_eq!(foreign(&region, 0, D), Some(xt.clone()));
		let mut all: Vec<u32> = (0..SLICES).flat_map(|k| foreign_slice(&region, 0, D, k).unwrap()).collect();
		assert!((0..SLICES).all(|k| !foreign_slice(&region, 0, D, k).unwrap().is_empty()));
		all.sort_unstable();
		all.dedup();
		assert_eq!(all, xt);
		assert!((0..SLICES).all(|k| all_shifted(&ram, &foreign_slice(&region, 0, D, k).unwrap(), D)));
		assert!((0..SLICES).all(|k| sampled(&region, 0, &ram, D, k)));
		assert!(firsts_shifted(&region, 0, &ram, D));
		let one = xt[5] as usize + 4 + 8;
		ram[one..][..4].copy_from_slice(&(0x20u32 << 8 | 2).to_le_bytes());
		for start in 0..SLICES {
			assert!((start..start + SLICES).any(|k| !sampled(&region, 0, &ram, D, k)), "from {start}");
		}
		// A word after the first live one: only the slices see it; the first live word reverted: every field sees it.
		assert!(firsts_shifted(&region, 0, &ram, D));
		let first = xt[2] as usize + 4;
		ram[first..][..4].copy_from_slice(&(0x10u32 << 8 | 1).to_le_bytes());
		assert!(!firsts_shifted(&region, 0, &ram, D));
		shift(&mut ram, &xt, D, false);
		assert!((0..SLICES).all(|k| !all_shifted(&ram, &foreign_slice(&region, 0, D, k).unwrap(), D)));
		assert!((0..SLICES).all(|k| !sampled(&region, 0, &ram, D, k)));
		assert!(!firsts_shifted(&region, 0, &ram, D));
		assert!(sampled(&[0u8; 2], 0, &ram, D, 0), "a region that does not read");
		assert!(firsts_shifted(&[0u8; 2], 0, &ram, D), "a region that does not read");
	}

	/// `of_tree`: pristine cells of the tree pass (and shifted ones with `shifted_too`), a word past the tree, off the 16-byte grid
	/// or of size 0 fails; review 89 m3 (a block over the x-tables is never shifted).
	#[test]
	fn coll_rebase_of_tree_proves_cells() {
		let (mut ram, xt) = ram();
		let len = 0x40;
		assert!(!of_tree(&ram, &xt, D, len, false), "shifted words are not pristine");
		assert!(of_tree(&ram, &xt, D, len, true));
		assert!(!of_tree(&ram, &xt, D, 0x3f, true), "the last cell ends at 0x40");
		shift(&mut ram, &xt, D, false);
		assert!(of_tree(&ram, &xt, D, len, false) && of_tree(&ram, &xt, D, len, true));
		// A part-done reload: some words pristine, some shifted (unhook takes the rest back).
		shift(&mut ram, &xt[..3], D, true);
		assert!(of_tree(&ram, &xt, D, len, true) && !of_tree(&ram, &xt, D, len, false));
		for bad in [0x18u32 << 8 | 1, 0x10 << 8, 0x7f0 << 8 | 1, 0xdead_beef] {
			let mut m = ram.clone();
			let a = xt[6] as usize + 4 + 12;
			m[a..][..4].copy_from_slice(&bad.to_le_bytes());
			assert!(!of_tree(&m, &xt, D, len, true), "{bad:#x}");
		}
	}

	/// The skeleton sees a head / y header change, the y slices every y entry (each in exactly one slice).
	#[test]
	fn coll_rebase_skeleton_and_y_slices() {
		let (ram, _) = ram();
		let region = ram[..0x100].to_vec();
		let (sk, ys) = (skeleton(&region).unwrap(), y_slices(&region).unwrap());
		for (o, field) in [(0usize, true), (2, true), (4, true), (0x12, true), (0x14, false), (0x4c, false)] {
			let mut m = region.clone();
			m[o] ^= 0x40;
			assert_eq!(skeleton(&m) != Some(sk), field, "byte {o:#x}");
			let hit = (0..SLICES).filter(|&k| y_slice(&m, k) != Some(ys[k])).count();
			assert!(field || hit == 1, "byte {o:#x}: {hit} slices see it");
		}
		assert_eq!(skeleton(&[0u8; 2]), None);
	}
}
