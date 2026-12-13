//! The detachable-part table used by both R&C2 and R&C3. The near mesh is
//! the native draw. Its far packets describe the same piece, even when the
//! packet ranges of other pieces lie between its two detail levels.

const PIECE: u16 = 0x8000;
const BITS: u16 = PIECE - 1;

/// One part's near packet range in the class packet table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
	pub bit: u32,
	pub first: usize,
	pub count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartLods {
	pub near: Part,
	/// (first, count) if a distinct lower-detail draw exists.
	pub far: Option<(usize, usize)>,
}

/// Header +0x2c stores the table offset in 16-byte rows. Its first word
/// includes the existence mask, followed by fifteen four-byte entries.
#[derive(Clone, Copy)]
pub struct PartTable<'a>(&'a [u8]);

impl<'a> PartTable<'a> {
	pub fn read(ram: &'a [u8], hdr: usize) -> Option<Self> {
		let class = ram.get(hdr..)?;
		let offset = usize::from(*class.get(0x2c)?) * 16;
		if offset == 0 {
			return None;
		}
		Some(Self(class.get(offset..offset + 64)?))
	}

	fn present(self) -> u16 {
		u16::from_le_bytes([self.0[2], self.0[3]]) & BITS
	}

	pub fn mask(self, raw: u16) -> u16 {
		if raw & PIECE != 0 { PIECE | (raw & BITS).max(1) } else { raw & self.present() }
	}

	/// A missing or far-only part never owns a native mesh. Do not treat
	/// the interval between the two ranges as belonging to this part.
	pub fn get(self, bit: u32) -> Option<PartLods> {
		if bit >= 15 || self.present() & (1 << bit) == 0 {
			return None;
		}
		let row = &self.0[4 + bit as usize * 4..];
		let (first, count) = (usize::from(row[0]), usize::from(row[1]));
		if count == 0 {
			return None;
		}
		let far = (usize::from(row[2]), usize::from(row[3]));
		Some(PartLods {
			near: Part { bit, first, count },
			far: (far.1 != 0 && far != (first, count)).then_some(far),
		})
	}
}

/// Near geometry for level texture discovery, in packet-table bit order.
pub fn parts(ram: &[u8], hdr: usize) -> Vec<Part> {
	let Some(table) = PartTable::read(ram, hdr) else { return Vec::new() };
	(0..15).filter_map(|bit| table.get(bit).map(|p| p.near)).collect()
}

/// Apply the game mask at record +0x7c. A detached piece bypasses the
/// existence filter (SCES_516.07.c 59937-59947). A bare 0x8000 means
/// part zero. A missing piece still must not cause a whole-model draw.
pub fn part_mask(ram: &[u8], hdr: usize, raw: u16) -> u16 {
	PartTable::read(ram, hdr).map_or(0, |t| t.mask(raw))
}

/// Normalized mask to draw order. None denotes the base, Some(bit) a part.
/// Keep requested missing bits so a host reusing mesh slots can clear them.
pub fn draw_units(mask: u16) -> impl Iterator<Item = Option<u32>> {
	let base = (mask & PIECE == 0).then_some(None);
	let mut remaining = mask & BITS;
	base.into_iter().chain(std::iter::from_fn(move || {
		if remaining == 0 { return None; }
		let bit = remaining.trailing_zeros();
		remaining &= remaining - 1;
		Some(Some(bit))
	}))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn part_lods_are_separate_and_require_a_native_mesh() {
		let mut bytes = [0u8; 128];
		bytes[0x2c] = 4;
		bytes[66..68].copy_from_slice(&0x401fu16.to_le_bytes());
		bytes[68..88].copy_from_slice(&[
			1, 2, 5, 2, 3, 2, 0, 0, 7, 0, 8, 1, 9, 1, 9, 1, 10, 1, 0, 1,
		]);
		bytes[124..].copy_from_slice(&[200, 1, 201, 2]);
		let t = PartTable::read(&bytes, 0).unwrap();
		assert_eq!(t.get(0).unwrap(), PartLods { near: Part { bit: 0, first: 1, count: 2 }, far: Some((5, 2)) });
		assert_eq!(t.get(1).unwrap().far, None);
		assert_eq!(t.get(2), None);
		assert_eq!(t.get(3).unwrap().far, None);
		assert_eq!(t.get(4).unwrap().far, Some((0, 1)));
		assert_eq!(t.get(14).unwrap().far, Some((201, 2)));
		assert!(t.get(15).is_none() && t.get(u32::MAX).is_none());
		assert!(PartTable::read(&bytes[..127], 0).is_none());
		assert!(PartTable::read(&bytes, usize::MAX).is_none());
	}

	#[test]
	fn attached_and_detached_draw_order() {
		let units = |mask| draw_units(mask).collect::<Vec<_>>();
		assert_eq!(units(0), [None]);
		assert_eq!(units(0x4005), [None, Some(0), Some(2), Some(14)]);
		assert_eq!(units(0xc005), [Some(0), Some(2), Some(14)]);
	}
}
