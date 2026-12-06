//! [PC] [b56 P2] The sharp HUD picture's content number (`Hd::seq`), stamped on the capture thread (R&C2 only: `Gs::rc2_field`).
//!
//! The window thread used to find out whether a new sharp HUD picture (1920 x 1439 RGBA8 = 11 MB at a 1440p window) equals the one its
//! texture holds by comparing the whole picture, and kept a copy of every changed one for the next compare (rac2/host/ov_hold.rs): two
//! passes over 11 MB on the render thread per GS picture, its `pk_hd` span (up to 13 ms in the build 55 replay). The capture thread
//! makes each picture anyway, so it compares it with its own last one here, beside the software GS, and numbers the content: the
//! number goes up exactly when the picture (size or texels) differs from the one before it. Equal numbers are therefore equal
//! pictures, also when the window thread skipped pictures in between (each later picture either kept the content, same number, or
//! changed it, a higher one). 0 = not stamped (switch off, R&C1): the window thread then compares the texels itself as before.
//! RAC2_HD_GEN=0 turns the stamp off.

use super::Hd;

/// The last stamped picture and its number.
#[derive(Default)]
pub(super) struct HdGen {
	w: u32,
	rows: u32,
	prev: Vec<[u8; 4]>,
	seq: u64,
}

/// RAC2_HD_GEN=0: no stamp (every `Hd::seq` stays 0).
fn on() -> bool {
	static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
	*ON.get_or_init(|| std::env::var("RAC2_HD_GEN").map_or(true, |v| v != "0"))
}

impl HdGen {
	/// The content number of `h`: the last one when `h` equals the last stamped picture, else the next one (from 1).
	pub(super) fn stamp(&mut self, h: &Hd) -> u64 {
		if !on() {
			return 0;
		}
		if self.seq == 0 || (self.w, self.rows) != (h.w, h.rows) || self.prev[..] != h.rgba[..] {
			self.seq += 1;
			(self.w, self.rows) = (h.w, h.rows);
			self.prev.clone_from(&h.rgba);
		}
		self.seq
	}
}

/// [b56 P2] Sharp HUD buffers the host is done with (`hd_recycle`), reused by the capture's readback (`hd_buf`). A fresh 11 MB buffer per
/// picture meant ~2700 first-touch page faults on the capture thread and an 11 MB free on the window thread, 50 times a second (the
/// page-fault churn of B51_STATUS). R&C1 gives nothing back: `hd_buf` then allocates as before.
static POOL: std::sync::Mutex<Vec<Vec<[u8; 4]>>> = std::sync::Mutex::new(Vec::new());
/// Buffers kept at most. [b57 G m6] 2, was 4: two given-back buffers are what the next capture and the slot take; 4 held 44 MB more
/// resident at 1440p (11 MB each; review b56 m6) for the 8 GB Deck budget.
const POOL_MAX: usize = 2;

/// A buffer holding `src` (a given-back one when there is one, else a new one).
pub fn hd_buf(src: &[[u8; 4]]) -> Vec<[u8; 4]> {
	let reuse = POOL.lock().ok().and_then(|mut p| p.pop());
	match reuse {
		Some(mut v) => {
			v.clear();
			v.extend_from_slice(src);
			v
		}
		None => src.to_vec(),
	}
}

/// Gives a sharp HUD buffer back for `hd_buf` (dropped when the pool is full).
pub fn hd_recycle(v: Vec<[u8; 4]>) {
	if v.capacity() == 0 {
		return;
	}
	if let Ok(mut p) = POOL.lock() {
		if p.len() < POOL_MAX {
			p.push(v);
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn hd(w: u32, rows: u32, px: &[[u8; 4]]) -> Hd {
		Hd { w, rows, rgba: px.to_vec(), seq: 0 }
	}

	#[test]
	fn the_number_changes_exactly_when_the_picture_does() {
		let mut g = HdGen::default();
		let a = hd(1, 2, &[[1, 2, 3, 4], [5, 6, 7, 8]]);
		let n1 = g.stamp(&a);
		assert!(n1 != 0);
		assert_eq!(g.stamp(&hd(1, 2, &a.rgba)), n1, "same texels, same number");
		let n2 = g.stamp(&hd(1, 2, &[[1, 2, 3, 4], [5, 6, 7, 9]]));
		assert!(n2 > n1, "one texel differs");
		let n3 = g.stamp(&hd(2, 1, &[[1, 2, 3, 4], [5, 6, 7, 9]]));
		assert!(n3 > n2, "same texels, other size");
		// Back to an older content: a new number (never an old one), so a reader holding n1 rewrites.
		assert!(g.stamp(&a) > n3);
	}

	#[test]
	fn a_given_back_buffer_is_reused_with_the_new_texels() {
		hd_recycle(vec![[9; 4]; 8]);
		let v = hd_buf(&[[1, 2, 3, 4], [5, 6, 7, 8]]);
		assert_eq!(v, vec![[1, 2, 3, 4], [5, 6, 7, 8]]);
	}
}
