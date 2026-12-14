//! The GS pipe's share of a quick save (R&C2 F5, rac2/states.rs): the 4 MB GS local memory and VU1's memories as they are after one
//! given field. The host asks (`request`) before it sends that field; each stage of the pipe hands over its part when it is through
//! the field, so the pieces match the EE state saved at the end of that field. New file 2026-11-02 (R&C2 round 3 batch 10).
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Snap {
	want: AtomicU64,
	vram: Mutex<Option<Vec<u8>>>,
	vu1: Mutex<Option<(Vec<u8>, Vec<u8>)>>,
}

impl Snap {
	/// Asks for the state after `field` (>= 1; call before the field is sent to the pipe).
	pub fn request(&self, field: u64) {
		*self.vram.lock().unwrap() = None;
		*self.vu1.lock().unwrap() = None;
		self.want.store(field, Ordering::SeqCst);
	}

	/// True while the pipe is asked for the state after `field`.
	pub fn wants(&self, field: u64) -> bool {
		self.want.load(Ordering::SeqCst) == field
	}

	/// The GS stage: local memory after the field.
	pub fn put_vram(&self, v: Vec<u8>) {
		*self.vram.lock().unwrap() = Some(v);
	}

	/// The VIF1 + VU1 stage: VU1 data and micro memory (bytes, as vu1Memory.bin / vu1MicroMem.bin) after the field.
	pub fn put_vu1(&self, vu: &crate::gsfull::vu1::Vu1) {
		let d: Vec<u8> = vu.data.iter().flat_map(|q| q.iter().flat_map(|w| w.to_le_bytes())).collect();
		let m: Vec<u8> = vu.micro().iter().flat_map(|w| w.to_le_bytes()).collect();
		*self.vu1.lock().unwrap() = Some((d, m));
	}

	/// [b157 B] VU1's memories as raw bytes (a pack without a VU1 model in the field the save asks for: the machine's static ones;
	/// a later `put_vu1` of the same field overwrites them while the request is open; `put_vu1_if_none` keeps a share that is already there).
	pub fn put_vu1_raw(&self, data: Vec<u8>, micro: Vec<u8>) {
		*self.vu1.lock().unwrap() = Some((data, micro));
	}

	/// [b157 Q] `put_vu1_raw` only while no VU1 share has arrived (a live `put_vu1` is never replaced by the machine's static memories).
	pub fn put_vu1_if_none(&self, data: Vec<u8>, micro: Vec<u8>) {
		let mut v = self.vu1.lock().unwrap();
		if v.is_none() {
			*v = Some((data, micro));
		}
	}

	/// Waits (up to `max`) for both parts: (local memory, (VU1 data, VU1 micro)). None: the pipe did not deliver (it ended or was behind).
	pub fn take(&self, max: Duration) -> Option<(Vec<u8>, (Vec<u8>, Vec<u8>))> {
		self.take_in(max, true)
	}

	/// [b157 Q] `take` that keeps the request on a timeout, so a part that comes late is still accepted by `wants` (the caller waits
	/// again with `take`, the last wait, which ends the request).
	pub fn take_keep(&self, max: Duration) -> Option<(Vec<u8>, (Vec<u8>, Vec<u8>))> {
		self.take_in(max, false)
	}

	fn take_in(&self, max: Duration, end_on_timeout: bool) -> Option<(Vec<u8>, (Vec<u8>, Vec<u8>))> {
		let t = Instant::now();
		loop {
			{
				let (mut a, mut b) = (self.vram.lock().unwrap(), self.vu1.lock().unwrap());
				if a.is_some() && b.is_some() {
					self.want.store(0, Ordering::SeqCst);
					return Some((a.take()?, b.take()?));
				}
			}
			if t.elapsed() > max {
				if end_on_timeout {
					self.want.store(0, Ordering::SeqCst);
				}
				return None;
			}
			std::thread::sleep(Duration::from_millis(5));
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// [b157 Q] The raw VU1 fallback never replaces a live share; a timed-out `take_keep` keeps the request open for a late part.
	#[test]
	fn the_raw_vu1_fallback_keeps_a_live_share_and_the_request_survives_a_keep_wait() {
		let s = Snap::default();
		s.request(7);
		s.put_vu1_raw(vec![1], vec![2]);
		s.put_vu1_if_none(vec![9], vec![9]);
		assert_eq!(s.vu1.lock().unwrap().clone(), Some((vec![1], vec![2])), "a share that is there stays");
		*s.vu1.lock().unwrap() = None;
		s.put_vu1_if_none(vec![3], vec![4]);
		assert_eq!(s.vu1.lock().unwrap().clone(), Some((vec![3], vec![4])), "an empty slot takes the fallback");
		assert!(s.take_keep(Duration::from_millis(1)).is_none(), "vram still missing");
		assert!(s.wants(7), "the request is kept: a late share is still wanted");
		s.put_vram(vec![5]);
		assert_eq!(s.take(Duration::from_millis(50)), Some((vec![5], (vec![3], vec![4]))));
		assert!(!s.wants(7));
		s.request(8);
		assert!(s.take(Duration::from_millis(1)).is_none());
		assert!(!s.wants(8), "the last wait ends the request");
	}
}
