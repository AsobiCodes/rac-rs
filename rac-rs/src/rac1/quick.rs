//! R&C1's quick saves (build 157): F5 saves, F9 loads. The shared logic is `rac_engine::quicksave` (writer thread, memory-card gate,
//! prune / newest, own-play marker, F9 restart, parent wait; R&C2 uses the same module). This file holds what is R&C1's:
//! - the names (`RAC_STATE`, `RAC_PARENT_PID`, `RAC_QSAVE_AT`, log prefix "rac-rs");
//! - the save at the end of a worker field (`at_field_end`, called by `worker/field_gs.rs field_capture_end`): the machine (RAM, IOP, regs,
//!   `dyn.bin` with the cold-boot kernel) from `Machine::snapshot_state`, the GS local memory from the capture thread (a job tagged
//!   `SAVE_TAG` makes it copy its vram after that field's jobs: `retail/capture.rs`), VU1 from the effects layer's VU1 model after the
//!   field (`retail/efx_vu.rs`; else the machine's static VU1 memories) and R&C1's `stubs.txt` copied next to it (a cold-booted session
//!   has no stubs.txt next to its state; `Machine::load` reads it from the state dir or its parents);
//! - the start from a quick save: `RAC_STATE=<dir>|last` makes the cold start (`--retail-cold`) a state start (`start_args`, main.rs);
//! - the keys: F5 `key_save`, F9 `key_load` (host/handler.rs).
//!
//! Limits (build 157): saving needs the capture's GS path (not `--gsfull`, where the GS stages are separate threads) and a level
//! (front end, boot and loads are refused with a note: nothing but the level is saved). GS.bin is the capture thread's CPU copy of
//! GS memory. With the GPU capture on (the default) that copy is NOT written after the capture took over (uploads and local copies go
//! to the GPU buffers only; it follows uploads only while a texture pack is active), so GS.bin holds the GS memory as it was at the
//! takeover, not every texture / CLUT upload since. R&C games upload most textures again every frame [I], so the game refills it
//! after a load; whatever it keeps resident in GS memory is not saved (open point: a GPU read-back of the GS memory buffer at the
//! `SAVE_TAG` job; the engine has none yet, see handoff Q of build 157).
use rac_engine::gsfull::ovl_snap::Snap;
use rac_engine::quicksave as q;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

/// The GS-share job: `Gif(empty, SAVE_TAG)` into the capture thread (gscap.rs reserves `u64::MAX - 9..=-1`).
pub const SAVE_TAG: u64 = u64::MAX - 20;

/// The GS pipe's share of the save in flight (engine `ovl_snap`): the capture thread puts the vram, the VU1 thread the VU1 memories.
pub static SNAP: LazyLock<Snap> = LazyLock::new(Snap::default);

const NAMES: q::Names = q::Names { log: "rac-rs", state_env: "RAC_STATE", parent_env: "RAC_PARENT_PID", qsave_env: "RAC_QSAVE_AT" };

/// F5 pressed: the next field end saves (the window thread asks, the worker answers).
static SAVE_REQ: AtomicBool = AtomicBool::new(false);

static GATE: Mutex<Option<q::SaveGate>> = Mutex::new(None);

fn init() {
	q::set_names(NAMES);
}

/// Window thread, F5: a quick save of this field's end.
pub fn key_save() {
	init();
	q::mark_pending();
	SAVE_REQ.store(true, Ordering::Relaxed);
}

/// Window thread, F9: starts this exe again from the newest quick save. True: started, the caller ends this process.
pub fn key_load() -> bool {
	init();
	// R&C1's fields only advance through the window thread (this one): F9 must never wait for a save, it refuses at once.
	q::restart_into_newest_with(crate::retail::fmv_bridge::waiting(), false)
}

/// main.rs, first thing: the child of an F9 restart waits for its parent. True: this process is such a child.
pub fn wait_for_parent() -> bool {
	init();
	q::wait_for_parent()
}

/// main.rs: the arguments of a cold start (`--retail-cold`) become a state start (`--retail <dir>`) when `RAC_STATE` names one
/// (`last` = the newest quick save); returns the state dir (main prints it once the run log is open). Other arguments are not touched.
pub fn start_args(args: &mut Vec<String>) -> Option<String> {
	init();
	let i = args.iter().position(|a| a == "--retail-cold")?;
	let dir = q::start_dir()?;
	if std::env::var_os("ORACLE_ISO").is_none() {
		if let Some(iso) = args.get(1) {
			// SAFETY: called from main before any other thread exists (as `enable_cold` does).
			unsafe { std::env::set_var("ORACLE_ISO", iso) };
		}
	}
	args[i] = "--retail".into();
	args.insert(i + 1, dir.clone());
	Some(dir)
}

/// True when this process is the child of an F9 restart (main.rs: the card backups of the session start are not rotated again).
pub fn is_child() -> bool {
	q::is_f9_child()
}

/// Worker thread, every field: a state start (RAC_STATE, `--retail <dir>`, the F9 child) is not the player's own play for achievements
/// unless it loads a marked quick save of the player's own folder (the engine helper latches "cheated" otherwise).
pub fn note_state_start() {
	init();
	if let Some(dir) = crate::retail::state_dir() {
		q::note_state_start(Some(&dir));
	}
}

/// Worker thread, at the end of `field` before the capture's field-end marker: the gate (memory card open: wait) and the save.
/// `tx` = the capture thread's job channel (None: no GS capture, a refusal); `in_level` = not the front end, not booting.
pub fn at_field_end(m: &ee_oracle::Machine, field: u64, tx: Option<&std::sync::mpsc::Sender<ee_oracle::gs::Job>>, in_level: bool) {
	init();
	let want = SAVE_REQ.swap(false, Ordering::Relaxed) || q::save_at() == Some(field);
	let mut g = GATE.lock().unwrap_or_else(|e| e.into_inner());
	let go = g.get_or_insert_with(Default::default).poll(want, m.cpu.mc.busy(), field);
	drop(g);
	if !go {
		return;
	}
	let Some(tx) = tx.filter(|_| in_level) else {
		q::note(if in_level { "quick save: needs the GS capture (not with --gsfull or RAC_RETAIL_HUD=0)" } else { "quick save: only inside a level (not in the title menu, a load or the intro)" });
		q::refused();
		return;
	};
	let tx = tx.clone();
	let (vu1d, vu1m) = (m.cpu.mem.vu1d.clone(), m.cpu.mem.vu1m.clone());
	let stubs = stubs_file();
	q::save(
		m,
		field,
		move || {
			SNAP.request(field);
			let _ = tx.send(ee_oracle::gs::Job::Gif(Vec::new(), SAVE_TAG));
		},
		Box::new(move |wait| {
			// The live VU1 model of the effects layer answers within a field or two; without it (the layer is off) the machine's own memories do.
			if let Some(r) = SNAP.take_keep(wait.min(std::time::Duration::from_millis(1500))) {
				return Some(r);
			}
			// [b157 Q] the request stays open after the first wait (a late live share still wins); the static memories fill an EMPTY slot only.
			SNAP.put_vu1_if_none(vu1d, vu1m);
			SNAP.take(wait)
		}),
		Box::new(move |dir| {
			if let Some(s) = &stubs {
				let _ = std::fs::copy(s, dir.join("stubs.txt"));
			}
		}),
	);
}

/// R&C1's oracle stub rules (the file `Machine::cold` read): a state dir needs them next to it.
fn stubs_file() -> Option<std::path::PathBuf> {
	let p = std::path::PathBuf::from(std::env::var("ORACLE_STUBS").unwrap_or_else(|_| crate::retail::worker_stubs_path()));
	p.is_file().then_some(p)
}

/// R&C1's state dirs come from a cold boot (dyn.bin present): the machine resumes with its kernel (`load_resume`); a PCSX2 conversion
/// (no dyn.bin) keeps the plain `load`.
pub fn resumes(dir: &str) -> bool {
	std::path::Path::new(dir).join("dyn.bin").is_file()
}
