//! A pack supplies the PAL keys and relocation data for the loaded program.
//! The fast path must retain the original value and skip all table reads.
//! Runtime pointers read from the game are already local and never enter here.
/// An integer that holds a retail address (the pack keeps them as u32, usize, u64 or i32).
pub trait Addr: Copy {
	fn to_u32(self) -> u32;
	fn with_u32(self, v: u32) -> Self;
}
macro_rules! addr_ints {
	($($t:ty),*) => {$(
		impl Addr for $t {
			#[inline]
			fn to_u32(self) -> u32 {
				self as u32
			}
			#[inline]
			fn with_u32(self, v: u32) -> Self {
				v as $t
			}
		}
	)*};
}
addr_ints!(u32, usize, u64, i32, i64);

/// Resolve at the point of use. An overlay can change while a level loads.
#[inline]
#[track_caller]
pub fn address<T: Addr>(pal: T, moved: bool, resolve: impl FnOnce(u32, &'static std::panic::Location<'static>) -> u32) -> T {
    if !moved { return pal; }
    pal.with_u32(resolve(pal.to_u32(), std::panic::Location::caller()))
}

/// The generated overlay signatures hash eight little-endian instruction words.
#[inline]
pub fn signature(ram: &[u8], at: u32) -> Option<u64> {
    let words = ram.get(at as usize..)?.get(..32)?;
    Some(words.chunks_exact(4).fold(0xcbf2_9ce4_8422_2325u64, |hash, bytes| {
        (hash ^ u32::from_le_bytes(bytes.try_into().unwrap()) as u64).wrapping_mul(0x100_0000_01b3)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pal_skips_mapping_and_changed_scopes_resolve_again() {
        let v = u64::MAX;
        assert_eq!(address(v, false, |_, _| unreachable!()), v);
        for offset in [32, 96] {
            assert_eq!(address(0x1020usize, true, |a, _| a + offset), 0x1020 + offset as usize);
        }
        assert_eq!(address(-1i32, true, |a, _| a), -1);
    }
    #[test]
    fn signature_needs_the_entire_window() {
        let ram: Vec<_> = (0..36).collect();
        assert_eq!(signature(&ram, 4), Some(0xc769bb27ff46fc45));
        assert_eq!(signature(&ram, 5), None);
        assert_eq!(signature(&ram, u32::MAX), None);
    }
}
