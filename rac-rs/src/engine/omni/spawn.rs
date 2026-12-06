//! [b105 AMR1] ABI 1.8 `moby_spawn_like`: a mod asks for a copy of a live moby (more enemies). The engine is game-neutral here: the
//! pack hands over how its game makes the copy (`SpawnPack`, once, like `host::set_dyn_value`); without a pack the entry answers -1
//! ("not on this game yet"). R&C1's pack: `rac1\omni_spawn.rs`.
//!
//! Codes: 1 = copy made (`*out` = its moby address); 0 = refused (`why` = the reason); -1 = not on this game / no level running.

use super::cabi::Host;
use super::host::HostState;
use ee_oracle::cpu::Cpu;
use std::ffi::{c_char, c_void};
use std::sync::OnceLock;

/// How a game makes a copy of a moby.
pub struct SpawnPack {
	/// Makes a copy of live moby `src` (between fields or in a hook; the machine is in scope). Ok(copy address) or Err(reason text).
	pub spawn_like: fn(c: &mut Cpu, st: &HostState, src: u32, pos: Option<[f32; 3]>) -> Result<u32, String>,
	/// Once per field from `omni::tick` (before `events::send`): releases what the copies of gone mobys still hold. Must write NOTHING
	/// while no copy was ever made (the RAM-hash rule).
	pub tick: fn(c: &mut Cpu),
}

static PACK: OnceLock<SpawnPack> = OnceLock::new();

/// Hands the pack's spawn functions over (later calls keep the first).
pub fn set(p: SpawnPack) {
	let _ = PACK.set(p);
}

/// The pack has a spawn (the loader's `omni.has("omni.spawn_like")` is true for any ABI 1.8 host; this says if it can work).
pub fn available() -> bool {
	PACK.get().is_some()
}

/// A run-log line from the pack's spawn (queued like the mods' lines: it may run inside a hook on the game thread).
pub fn note(text: &str) {
	super::logq::line(text);
}

/// Once per field (omni::tick).
pub fn tick(c: &mut Cpu) {
	if let Some(p) = PACK.get() {
		(p.tick)(c);
	}
}

/// Writes `msg` NUL-terminated into `out` (at most `cap` bytes with the NUL; cut on a char boundary).
fn put_why(out: &mut [u8], msg: &str) {
	if out.is_empty() {
		return;
	}
	let mut n = msg.len().min(out.len() - 1);
	while n > 0 && !msg.is_char_boundary(n) {
		n -= 1;
	}
	out[..n].copy_from_slice(&msg.as_bytes()[..n]);
	out[n] = 0;
}

fn why_to(why: *mut c_char, cap: u32, msg: &str) {
	if why.is_null() || cap == 0 {
		return;
	}
	// SAFETY: the DLL gives `cap` writable bytes at `why`.
	let out = unsafe { std::slice::from_raw_parts_mut(why as *mut u8, cap as usize) };
	put_why(out, msg);
}

/// Why no copy may be asked now (the code and the reason), as `native_host::do_call` refuses a game call: the machine stopped or the
/// native mods are stale = -1 (not now), game calls nested too deep = 0 (refused).
fn refusal(stopped: bool, stale: bool, depth: Option<String>) -> Option<(i32, String)> {
	if stopped {
		return Some((-1, "the game machine has stopped".into()));
	}
	if stale {
		return Some((-1, "native mods are switched off (a second game load)".into()));
	}
	depth.map(|e| (0, e))
}

unsafe extern "C" fn spawn_like_cb(user: *mut c_void, src: u32, pos3: *const f32, out: *mut u32, why: *mut c_char, cap: u32) -> i32 {
	let Some(p) = PACK.get() else {
		why_to(why, cap, "not on this game yet");
		return -1;
	};
	let Some(c) = super::host::cpu() else {
		why_to(why, cap, "no game machine in scope");
		return -1;
	};
	// [b106 AMF2c] the guards `native_host::do_call` has before `run_at` (RV105 S2 m4): the copy runs spawn + the transform update
	if let Some((code, msg)) = refusal(c.stop.is_some(), super::native_host::stale(), super::native_host::depth_check().err()) {
		why_to(why, cap, &msg);
		return code;
	}
	if super::events::live_level(c).is_none() {
		why_to(why, cap, "no level running");
		return -1;
	}
	// SAFETY: `pos3` is NULL or three floats the DLL gave.
	let pos = (!pos3.is_null()).then(|| unsafe { [*pos3, *pos3.add(1), *pos3.add(2)] });
	if pos.is_some_and(|p| p.iter().any(|v| !v.is_finite())) {
		why_to(why, cap, "position is not finite");
		return 0;
	}
	match (p.spawn_like)(c, super::host::state(user), src, pos) {
		Ok(a) => {
			if !out.is_null() {
				// SAFETY: `out` is one u32 the DLL gave.
				unsafe { *out = a };
			}
			1
		}
		Err(e) => {
			why_to(why, cap, &e);
			0
		}
	}
}

pub fn fill(h: &mut Host) {
	h.moby_spawn_like = Some(spawn_like_cb);
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_reason_is_cut_to_the_buffer_with_its_nul() {
		let mut b = [0xaau8; 8];
		put_why(&mut b, "no room in the pool");
		assert_eq!(&b, b"no room\0");
		let mut b = [0xaau8; 8];
		put_why(&mut b, "ok");
		assert_eq!(&b[..3], b"ok\0");
		let mut b = [0u8; 0];
		put_why(&mut b, "x");
		let mut b = [0xaau8; 3];
		put_why(&mut b, "\u{e9}\u{e9}");
		assert_eq!(&b[..3], &[0xc3, 0xa9, 0]);
	}

	#[test]
	fn a_stopped_machine_stale_mods_or_deep_calls_refuse_the_copy() {
		assert_eq!(refusal(false, false, None), None);
		assert_eq!(refusal(true, true, Some("deep".into())).map(|r| r.0), Some(-1), "stopped first");
		assert_eq!(refusal(false, true, None).map(|r| r.0), Some(-1));
		assert_eq!(refusal(false, false, Some("game calls nested deeper than 8".into())), Some((0, "game calls nested deeper than 8".into())));
	}

	#[test]
	fn the_entry_sits_after_hud_text_set() {
		assert_eq!(std::mem::offset_of!(Host, moby_spawn_like), super::super::cabi::HOST_SIZE_V1_7);
		assert_eq!(std::mem::size_of::<Host>(), super::super::cabi::HOST_SIZE_V1_8);
	}
}
