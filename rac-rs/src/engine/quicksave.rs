//! Quick saves for every pack (F5 = save, F9 = load), the game-neutral part. Moved out of R&C2's `states.rs` in build 157 so R&C1 uses
//! the same code (ENGINE FIRST); R&C2 behaves as before (same dir names, files, markers and messages).
//!
//! A quick save is a savestate dir (`p2s.py`'s layout: eeMemory.bin, iopMemory.bin, regs.bin, GS.bin ..., plus dyn.bin from
//! `Machine::snapshot_state`) written at the end of a field into `<player dir>/states/q<unix millis>_<field>` on a thread of its own;
//! the newest 3 are kept. F9 starts a new process from the newest one (`restart_into_newest`: same arguments, the pack's state
//! variable set, the old process id in the pack's parent variable; the child waits for the parent in `wait_for_parent`).
//!
//! What the pack gives in (`Names`, `save`'s closures): the log prefix and the three env names, the pack's share of the GS state
//! (`GsTake`: local memory + VU1 after the field) and the pack's own files for the dir (`extra`: R&C2's Modern camera line). The
//! rest is here: the writer thread, the pending flag F9 waits on, the window-title note, the memory-card gate, pruning, the
//! newest-dir scan, the own-play marker (achievements stay on only for a player's own quick load) and the parent wait.
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

/// The pack's names: log prefix (`"rac2-play"`) and the env variables (state to start from, the parent process id of an F9 child,
/// the test switch that saves at a given field).
pub struct Names {
	pub log: &'static str,
	pub state_env: &'static str,
	pub parent_env: &'static str,
	pub qsave_env: &'static str,
}

static NAMES: OnceLock<Names> = OnceLock::new();
const DEFAULT_NAMES: Names = Names { log: "rac", state_env: "RAC_STATE", parent_env: "RAC_PARENT_PID", qsave_env: "RAC_QSAVE_AT" };

/// The pack's names (first call wins; a pack calls it before anything else here; unset = the neutral names above).
pub fn set_names(n: Names) {
	let _ = NAMES.set(n);
}

fn names() -> &'static Names {
	NAMES.get().unwrap_or(&DEFAULT_NAMES)
}

/// The GS share of a save: waits (at most the given time) for the GS pipe's local memory and VU1 data / micro memory after the field.
pub type GsTake = Box<dyn FnOnce(std::time::Duration) -> Option<(Vec<u8>, (Vec<u8>, Vec<u8>))> + Send>;

/// The writer thread of the save in flight (one at a time: a second F5 meanwhile is refused, see `save`).
static WRITER: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);

/// [b104 FS] RV5b-B1: an F5 the game thread has not turned into a writer yet (the request waits for the field end, `SaveGate` holds it
/// while the memory card is busy). Set by the F5 key (`mark_pending`) and by `SaveGate::poll`; cleared when the gate gives up or `save`
/// has its writer (or refused). F9 waits on it so it never restarts into the save BEFORE the one just asked for.
static PENDING: AtomicBool = AtomicBool::new(false);

/// A save the pack refused (no level, wrong picture mode): F9 need not wait for it.
pub fn refused() {
	PENDING.store(false, Ordering::SeqCst);
}

/// The F5 key, before it asks the game thread: a quick save is on its way.
pub fn mark_pending() {
	PENDING.store(true, Ordering::SeqCst);
}

/// Longest F9 wait for a pending F5: the gate's `SAVE_WAIT_MAX` fields at 50 Hz (6 s) plus a margin.
const PENDING_WAIT_MS: u64 = 7000;

/// Waits (bounded) while `flag` is set; true = clear in time.
fn wait_clear(flag: &AtomicBool, ms: u64) -> bool {
	let t = std::time::Instant::now();
	let mut said = false;
	while flag.load(Ordering::SeqCst) {
		if t.elapsed().as_millis() as u64 >= ms {
			return false;
		}
		if !said {
			eprintln!("{}: quick load: waiting for the quick save just asked for", names().log);
			said = true;
		}
		std::thread::sleep(std::time::Duration::from_millis(10));
	}
	true
}

/// The newest quick save outcome the player should see (queued / waiting for the card / saved / failed) and when it was said.
static NOTE: Mutex<Option<(String, std::time::Instant)>> = Mutex::new(None);

/// Seconds a quick save message stays in the window title.
const NOTE_SECS: u64 = 6;

/// Says `msg` in the log and in the window title for a few seconds: the F5 outcomes must be visible, the player has no console.
pub fn note(msg: impl Into<String>) {
	let msg = msg.into();
	eprintln!("{}: {msg}", names().log);
	if let Ok(mut n) = NOTE.lock() {
		*n = Some((msg, std::time::Instant::now()));
	}
}

/// The quick save message still to show in the window title (None after `NOTE_SECS`).
pub fn note_now() -> Option<String> {
	NOTE.lock().ok()?.as_ref().filter(|(_, t)| t.elapsed().as_secs() < NOTE_SECS).map(|(m, _)| m.clone())
}

/// The sort key of a quick save dir name `q<unix millis>_<field>` (an older `q<unix seconds>` sorts before every new one).
fn stamp(name: &str) -> Option<u64> {
	let t = name.strip_prefix('q')?;
	match t.split_once('_') {
		Some((m, f)) => f.parse::<u64>().ok().and(m.parse().ok()),
		None => t.parse().ok(),
	}
}

/// True while a save is being written (its thread has not ended).
fn saving() -> bool {
	WRITER.lock().is_ok_and(|w| w.as_ref().is_some_and(|h| !h.is_finished()))
}

/// Waits for the save in flight (the writer waits at most 10 s for the GS pipe, then writes a few files): F9 and the end of the
/// run call this so the newest save is complete on disk. Nothing to wait for: returns at once.
pub fn wait_for_save() {
	let h = WRITER.lock().ok().and_then(|mut w| w.take());
	if let Some(h) = h {
		eprintln!("{}: quick save: waiting for the save in flight", names().log);
		let _ = h.join();
	}
}

/// `<player dir>/states`: the quick saves.
pub fn states_dir() -> PathBuf {
	crate::pcopts::player_dir().join("states")
}

/// The newest complete quick save (`q<unix millis>_<field>` with a regs.bin), if any.
pub fn newest() -> Option<PathBuf> {
	let mut best: Option<(u64, PathBuf)> = None;
	for e in std::fs::read_dir(states_dir()).ok()?.flatten() {
		let n = e.file_name().to_string_lossy().into_owned();
		let Some(t) = stamp(&n) else { continue };
		if missing_file(&e.path()).is_none() && best.as_ref().is_none_or(|b| t > b.0) {
			best = Some((t, e.path()));
		}
	}
	best.map(|b| b.1)
}

/// The state of a `--replay REC` that recorded one; wins over the state variable.
static REPLAY_START: OnceLock<String> = OnceLock::new();

/// `--replay REC` with `REC/state`: the replay resumes from it (the pack's main, before anything reads `start_dir`).
pub fn set_start(dir: String) {
	let _ = REPLAY_START.set(dir);
}

/// The pack's state variable (`Names::state_env`): the state dir the game starts from (None: cold boot). `last` = the newest quick save.
pub fn start_dir() -> Option<String> {
	static D: OnceLock<Option<String>> = OnceLock::new();
	D.get_or_init(|| {
		if let Some(d) = REPLAY_START.get() {
			return Some(d.clone());
		}
		let (log, env) = (names().log, names().state_env);
		let v = std::env::var(env).ok().filter(|v| !v.trim().is_empty())?;
		let v = v.trim();
		if v.eq_ignore_ascii_case("last") {
			let p = newest().map(|p| p.to_string_lossy().into_owned());
			if p.is_none() {
				eprintln!("{log}: {env}=last: no quick save in {} yet (F5 saves one); starting normally", states_dir().display());
			}
			p
		} else if let Some(missing) = missing_file(std::path::Path::new(v)) {
			eprintln!("{log}: {env}={v}: not a complete savestate dir ({missing} is missing; convert a .p2s with `python oracle/p2s.py X.p2s DIR`); starting normally");
			None
		} else {
			Some(v.to_string())
		}
	})
	.clone()
}

/// The files `Machine::load_resume` and the GS pipe read from a state dir; the first one missing, if any.
pub fn missing_file(dir: &std::path::Path) -> Option<&'static str> {
	["eeMemory.bin", "Scratchpad.bin", "vu0Memory.bin", "vu0MicroMem.bin", "eeHwRegs.bin", "iopMemory.bin", "regs.bin"]
		.into_iter()
		.find(|n| !dir.join(n).is_file())
}

/// Fields (about 5 s) a quick save waits for the memory card server before it gives up: the card on disk is incomplete while the game
/// has a file open, and a save taken then would load a corrupted slot.
const SAVE_WAIT_MAX: u32 = 300;

/// Delays a quick save (F5 / the test switch) while a memory card file is open: the game's autosave spans several fields (Open, Write, Write,
/// Close) and the card on disk is only complete at Close; a save taken in between would load against the stale card and mix an old file
/// with the new writes (a corrupted slot). `poll` once per field at the field end; true = save now.
pub struct SaveGate {
	pending: bool,
	waited: u32,
	/// The "F5 pending" flag F9 waits on (`PENDING`; a test's own flag in the tests).
	flag: &'static AtomicBool,
}

impl Default for SaveGate {
	fn default() -> Self {
		SaveGate { pending: false, waited: 0, flag: &PENDING }
	}
}

impl SaveGate {
	pub fn poll(&mut self, request: bool, card_busy: bool, field: u64) -> bool {
		self.pending |= request;
		if !self.pending {
			return false;
		}
		self.flag.store(true, Ordering::SeqCst); // the test switch has no key: the gate marks it too
		if card_busy && self.waited < SAVE_WAIT_MAX {
			if self.waited == 0 {
				note(format!("quick save waiting for the memory card (field {field})"));
			}
			self.waited += 1;
			return false;
		}
		let busy = card_busy;
		(self.pending, self.waited) = (false, 0);
		if busy {
			note(format!("could not save: memory card busy (field {field})"));
			self.flag.store(false, Ordering::SeqCst); // given up: F9 need not wait
			return false;
		}
		true // the flag stays set until `save` has its writer
	}
}

/// [tests] The pack's `qsave_env` = N: a quick save at the end of field N (the keyboard-free way to F5), then the run goes on.
pub fn save_at() -> Option<u64> {
	static F: OnceLock<Option<u64>> = OnceLock::new();
	*F.get_or_init(|| std::env::var(names().qsave_env).ok().and_then(|v| v.trim().parse().ok()))
}

/// Deletes all but the newest `keep` quick saves and leftovers of interrupted writes (a `.tmp` dir touched in the last minute may
/// be a writer at work and stays).
fn prune(keep: usize) {
	let Ok(rd) = std::fs::read_dir(states_dir()) else { return };
	let mut v: Vec<(u64, PathBuf)> = Vec::new();
	for e in rd.flatten() {
		match stamp(&e.file_name().to_string_lossy()) {
			Some(t) => v.push((t, e.path())),
			None if e.path().extension().is_some_and(|x| x == "tmp" || x == PART_EXT) => {
				let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a.as_secs() > 60);
				if old {
					let _ = std::fs::remove_dir_all(e.path());
				}
			}
			None => {}
		}
	}
	v.sort();
	let n = v.len();
	for (_, p) in v.into_iter().take(n.saturating_sub(keep)) {
		let _ = std::fs::remove_dir_all(p);
	}
}

/// [b104 FS] The name extension of a quick save dir being finished (`save`): ignored by `stamp`, cleaned by `prune` like `.tmp`.
const PART_EXT: &str = "part";

/// A hash of EE RAM (`boot::ram_hash`'s).
fn hash(ram: &[u8]) -> u64 {
	ram.chunks_exact(8).fold(0xcbf29ce484222325u64, |h, c| (h ^ u64::from_le_bytes(c.try_into().unwrap())).wrapping_mul(0x100000001b3))
}

/// Game thread, at the end of `field`: copies the machine; `request` then asks the GS side for its share (the pack's GS snapshot
/// request); a thread waits for `take` and writes the dir, `extra` adds the pack's own files into it before it is renamed into place.
/// False when this session cannot save right now (a save in flight, or the machine could not be copied; `request` is not called then).
pub fn save(m: &ee_oracle::Machine, field: u64, request: impl FnOnce(), take: GsTake, extra: Box<dyn FnOnce(&std::path::Path) + Send>) -> bool {
	let r = save_inner(m, field, request, take, extra);
	PENDING.store(false, Ordering::SeqCst); // the writer is in WRITER now (or the save was refused)
	r
}

fn save_inner(m: &ee_oracle::Machine, field: u64, request: impl FnOnce(), take: GsTake, extra: Box<dyn FnOnce(&std::path::Path) + Send>) -> bool {
	if saving() {
		note("quick save: still saving the last one");
		return false;
	}
	let img = match m.snapshot_state() {
		Ok(i) => i,
		Err(e) => {
			note(format!("quick save failed: {e}"));
			return false;
		}
	};
	let own = !crate::achievements::cheated(); // [b58 A] a quick save of a cheated session never counts as own play (review A1)
	request();
	note(format!("quick save queued (field {field})"));
	let millis = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
	let dir = states_dir().join(format!("q{millis}_{field}"));
	let h = std::thread::Builder::new().name("qsave".into()).spawn(move || {
		let _ = std::fs::create_dir_all(states_dir());
		let h = hash(img.ram()); // [b104 FS] RV5b-F2: off the game thread (same value, log text only)
		// [b104 FS] RV5b-B2: the dir is complete under a name `newest` / `stamp` ignore (`.part`), the marker and the pack's files go in,
		// THEN it is renamed into place: a quick save under its final name always carries its own-play marker.
		let part = dir.with_extension(PART_EXT);
		let r = match take(std::time::Duration::from_secs(10)) {
			Some((vram, vu1)) => img
				.write(&part, &vram, Some(vu1))
				.and_then(|_| {
					extra(&part);
					write_own(&part, own).map_err(|e| format!("{OWN_FILE}: {e}"))
				})
				.and_then(|_| rename_retry(&part, &dir).map_err(|e| e.to_string())),
			None => Err("the GS pipe did not hand over its state".into()),
		};
		match r {
			Ok(()) => {
				prune(3);
				note(format!("quick save saved: field {field} -> {} (ram hash {h:016x})", dir.display()));
			}
			Err(e) => note(format!("quick save failed: {e}")),
		}
	});
	if let (Ok(h), Ok(mut w)) = (h, WRITER.lock()) {
		*w = Some(h);
	}
	true
}

/// [b104 review C1b-m2] The finished `.part` dir into place: a scanner / indexer can hold a just-written file for a moment
/// (Windows refuses the rename then), so a few tries 50 ms apart before the save counts as failed.
fn rename_retry(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
	let mut r = std::fs::rename(from, to);
	for _ in 0..10 {
		if r.is_ok() {
			break;
		}
		std::thread::sleep(std::time::Duration::from_millis(50));
		r = std::fs::rename(from, to);
	}
	r
}

/// [b157 Q] The refusal F9 gives before it waits or restarts (pure): a pending F5 during a movie (the game thread cannot finish it), and, for a
/// pack whose window thread is the only thing that advances its fields (R&C1: `may_block` false), any save still pending or being written.
fn load_refusal(pending: bool, saving: bool, movie_playing: bool, may_block: bool) -> Option<&'static str> {
	if pending && movie_playing {
		return Some("quick load: the quick save just asked for finishes after the movie; press F9 again then");
	}
	if !may_block && (pending || saving) {
		return Some("quick load: the quick save is still being written; press F9 again in a moment");
	}
	None
}

/// F9: starts this exe again from the newest quick save (same arguments). True: started; the caller then ends this process.
/// `movie_playing`: a movie is up (the game thread waits in the movie hook for the window thread, so a pending F5 cannot finish).
pub fn restart_into_newest(movie_playing: bool) -> bool {
	restart_into_newest_with(movie_playing, true)
}

/// `restart_into_newest`; `may_block` false = never wait for a save (the caller is the thread that advances the game's fields, so a
/// pending save could never finish while it waits): a save pending or in flight is refused with a note at once.
pub fn restart_into_newest_with(movie_playing: bool, may_block: bool) -> bool {
	let log = names().log;
	// [b104 FS] RV5b-B1: an F5 still waiting for the field end / the memory card is waited for (bounded), never skipped.
	// [b104 review C1b-m1] Not during a movie: refuse at once instead of freezing the window for the whole wait.
	if let Some(why) = load_refusal(PENDING.load(Ordering::SeqCst), saving(), movie_playing, may_block) {
		note(why);
		return false;
	}
	if !wait_clear(&PENDING, PENDING_WAIT_MS) {
		note("quick load: the quick save just asked for is still waiting for the memory card; press F9 again");
		return false;
	}
	wait_for_save();
	let Some(dir) = newest() else {
		eprintln!("{log}: quick load: no quick save in {} (F5 saves one)", states_dir().display());
		return false;
	};
	let Ok(exe) = std::env::current_exe() else { return false };
	match std::process::Command::new(exe).args(std::env::args().skip(1)).env(names().state_env, &dir).env(names().parent_env, std::process::id().to_string()).spawn() {
		Ok(_) => {
			eprintln!("{log}: quick load: restarting from {}", dir.display());
			true
		}
		Err(e) => {
			eprintln!("{log}: quick load: {e}");
			false
		}
	}
}

/// [b57 A] True once `wait_for_parent` saw the parent variable: this process is an F9 child.
static F9_CHILD: AtomicBool = AtomicBool::new(false);

/// [b57 A] The achievements gate for a state start: counts as the player's OWN play only when this process is an F9 child AND the
/// state dir sits inside the player's own quick-save folder (`states_dir()`, where F5 writes). A state from the command line, a dev
/// switch (the state variable, `last` included), a replay or a tour run stays "cheated" (loading someone else's state must not unlock).
pub fn own_quick_load(state: &str) -> bool {
	let (child, base) = (F9_CHILD.load(Ordering::Relaxed), states_dir());
	let own = own_rule(child, state, &base);
	if !own && markerless_rule(child, state, &base) && !OLD_SAVE.swap(true, Ordering::Relaxed) {
		eprintln!("{}: achievements: the quick save {state} has no own-play marker (made before build 58, in a cheated session or copied in): achievements are off for this session", names().log);
	}
	own
}

/// [b157 Q] True when this process is the child of an F9 restart (`wait_for_parent` saw the parent variable).
pub fn is_f9_child() -> bool {
	F9_CHILD.load(Ordering::Relaxed)
}

/// [b157 Q] The achievements gate of a state start, ONE helper for every pack (R&C2 `host/game.rs`, R&C1 `quick.rs`): a state start that is
/// not the player's own quick save of its own folder (`own_quick_load`) latches the session "cheated" with the cause `OldSave` (a markerless
/// quick save of the own folder) or `Other` (any other state). Debug mode keeps its own, higher cause. `state` None (a cold start) does nothing.
/// Called every field; it stops looking once it has latched.
pub fn note_state_start(state: Option<&str>) {
	static LATCHED: AtomicBool = AtomicBool::new(false);
	let Some(s) = state else { return };
	if LATCHED.load(Ordering::Relaxed) {
		return;
	}
	if let Some(why) = state_start_cause(own_quick_load(s), markerless_quick_save()) {
		crate::achievements::latch_cheated(why);
		LATCHED.store(true, Ordering::Relaxed);
	}
}

/// [b157 Q] The decision of `note_state_start` (pure): own play latches nothing, a markerless own-folder save is `OldSave`, the rest `Other`.
fn state_start_cause(own: bool, markerless: bool) -> Option<crate::achievements::CheatCause> {
	use crate::achievements::CheatCause as C;
	(!own).then_some(if markerless { C::OldSave } else { C::Other })
}

/// [b58 A] The marker F5 writes into a quick save made in a session that was NOT cheated (review A1: a state start -> F5 -> F9 must not
/// turn the foreign progress into "own"; a state copied in from elsewhere has no marker either).
const OWN_FILE: &str = "own_play.txt";

fn write_own(dir: &std::path::Path, own: bool) -> std::io::Result<()> {
	if own {
		std::fs::write(dir.join(OWN_FILE), "made in a session without cheats or foreign states\n")
	} else {
		// [b59 S] a folder that still holds an older marker must not stay "own" (review R2b)
		let _ = std::fs::remove_file(dir.join(OWN_FILE));
		Ok(())
	}
}

/// [b59 S] Review R2: the F9 child loaded a quick save from the player's folder that has NO own-play marker (written before build 58,
/// by a cheated session, or copied in): achievements stay off for the session and the list says why.
static OLD_SAVE: AtomicBool = AtomicBool::new(false);

/// [b59 S] True after `own_quick_load` found a markerless quick save of the player's own folder.
pub fn markerless_quick_save() -> bool {
	OLD_SAVE.load(Ordering::Relaxed)
}

/// [b59 S] The reason rule (pure): F9 child + state in the quick-save folder + no marker.
fn markerless_rule(child: bool, state: &str, base: &std::path::Path) -> bool {
	child && is_in_dir(state, base) && !std::path::Path::new(state).join(OWN_FILE).is_file()
}

/// The rule: F9 child + the state sits in the quick-save folder + its marker file exists.
fn own_rule(child: bool, state: &str, base: &std::path::Path) -> bool {
	child && is_in_dir(state, base) && std::path::Path::new(state).join(OWN_FILE).is_file()
}

/// True when `state` is a (sub)folder of `base` (pure path compare, no file access).
fn is_in_dir(state: &str, base: &std::path::Path) -> bool {
	let norm = |p: &std::path::Path| -> Vec<String> { p.components().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).collect() };
	let (s, b) = (norm(std::path::Path::new(state)), norm(base));
	!b.is_empty() && s.len() > b.len() && s[..b.len()] == b[..] && !s.iter().any(|c| c == "..")
}

/// How long a restarted child waits for its parent to exit (the parent leaves as soon as F9 spawned it: seconds at most).
const PARENT_WAIT_MS: u32 = 20_000;

/// The child of an F9 restart waits here, first thing in `main`, until the process that spawned it has exited (the parent variable), so
/// the two never both own the window, the sound device or the memory card. Gives up after 20 s (a parent that hangs must not lock the
/// game out). No variable (a normal start): returns at once. Returns true when it had to wait.
pub fn wait_for_parent() -> bool {
	let (log, env) = (names().log, names().parent_env);
	let Some(pid) = std::env::var(env).ok().and_then(|v| v.trim().parse::<u32>().ok()).filter(|&p| p != 0 && p != std::process::id()) else {
		return false;
	};
	// [b57 A] Remember the fact before the variable goes (ach gate: `own_quick_load`).
	F9_CHILD.store(true, Ordering::Relaxed);
	// Not inherited by what this process starts in turn (a later F9 sets its own).
	unsafe { std::env::remove_var(env) };
	let t = std::time::Instant::now();
	let waited = wait_pid_exit(pid, PARENT_WAIT_MS);
	eprintln!("{log}: quick load: waited {} ms for the old process {pid} ({})", t.elapsed().as_millis(), if waited { "exited" } else { "timeout" });
	true
}

#[cfg(windows)]
fn wait_pid_exit(pid: u32, ms: u32) -> bool {
	unsafe extern "system" {
		fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut core::ffi::c_void;
		fn WaitForSingleObject(h: *mut core::ffi::c_void, ms: u32) -> u32;
		fn CloseHandle(h: *mut core::ffi::c_void) -> i32;
	}
	const SYNCHRONIZE: u32 = 0x0010_0000;
	// SAFETY: plain kernel32 calls on a handle this function opens and closes.
	unsafe {
		let h = OpenProcess(SYNCHRONIZE, 0, pid);
		if h.is_null() {
			return true; // already gone (or not ours to wait on)
		}
		let r = WaitForSingleObject(h, ms);
		CloseHandle(h);
		r == 0 // WAIT_OBJECT_0
	}
}

#[cfg(not(windows))]
fn wait_pid_exit(pid: u32, ms: u32) -> bool {
	let t = std::time::Instant::now();
	while std::path::Path::new(&format!("/proc/{pid}")).exists() {
		if t.elapsed().as_millis() as u32 >= ms {
			return false;
		}
		std::thread::sleep(std::time::Duration::from_millis(20));
	}
	true
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A quick save requested while a card file is open waits for its Close (one save, at the first idle field); without a request nothing saves.
	#[test]
	fn save_gate_waits_for_the_card() {
		let mut g = SaveGate::default();
		assert!(!g.poll(false, false, 1));
		assert!(!g.poll(true, true, 2), "card open: wait");
		assert!(!g.poll(false, true, 3), "still open: the request is kept");
		assert!(g.poll(false, false, 4), "closed: save now");
		assert!(!g.poll(false, false, 5), "once");
		assert!(g.poll(true, false, 6), "idle card: immediately");
		// A card that never closes does not block the gate forever: after about 5 s the request is dropped (no save of a half-written card).
		assert!(!g.poll(true, true, 7));
		for _ in 0..=SAVE_WAIT_MAX {
			assert!(!g.poll(false, true, 8), "a busy card never saves");
		}
		assert!(!g.poll(false, false, 9), "the request is gone");
		assert!(g.poll(true, false, 10), "the next F5 works");
	}

	/// [b104 FS] RV5b-B1: the gate marks a request as pending until `save` has its writer, and clears it when it gives up.
	#[test]
	fn the_gate_marks_a_pending_quick_save_for_f9() {
		static F: AtomicBool = AtomicBool::new(false);
		let mut g = SaveGate { flag: &F, ..SaveGate::default() };
		assert!(!g.poll(false, false, 1) && !F.load(Ordering::SeqCst), "nothing asked");
		assert!(!g.poll(true, true, 2) && F.load(Ordering::SeqCst), "held by the card: pending");
		assert!(!wait_clear(&F, 30), "F9 waits while pending");
		assert!(g.poll(false, false, 3) && F.load(Ordering::SeqCst), "save now: still pending until the writer exists");
		F.store(false, Ordering::SeqCst); // what `save` does
		assert!(wait_clear(&F, 0), "F9 goes on at once");
		assert!(!g.poll(true, true, 4));
		for f in 0..SAVE_WAIT_MAX as u64 {
			let _ = g.poll(false, true, 5 + f);
		}
		assert!(!F.load(Ordering::SeqCst), "the gate gave up: F9 need not wait");
	}

	/// [b104 FS] RV5b-B2: a dir being finished (`.part`) is never a quick save; `prune` treats it like `.tmp`.
	#[test]
	fn a_part_dir_is_no_quick_save() {
		assert_eq!(stamp("q1730000000123_4567.part"), None);
		let d = std::path::Path::new("q1730000000123_4567");
		assert_eq!(d.with_extension(PART_EXT).with_extension("tmp"), std::path::Path::new("q1730000000123_4567.tmp"), "img.write's tmp name");
	}

	#[test]
	fn save_dir_names_sort_by_millis_and_old_names_come_first() {
		assert_eq!(stamp("q1730000000123_4567"), Some(1730000000123));
		assert_eq!(stamp("q1730000000"), Some(1730000000), "a build 13 save (unix seconds)");
		assert!(stamp("q1730000000").unwrap() < stamp("q1730000000123_1").unwrap());
		assert_eq!(stamp("q1730000000123_4567.tmp"), None);
		assert_eq!(stamp("forcefield"), None);
	}

	#[test]
	fn an_incomplete_state_dir_names_its_missing_file() {
		let d = std::env::temp_dir().join(format!("rac_quicksave_test_{}", std::process::id()));
		let _ = std::fs::create_dir_all(&d);
		assert_eq!(missing_file(&d), Some("eeMemory.bin"));
		std::fs::write(d.join("regs.bin"), b"x").unwrap();
		assert_eq!(missing_file(&d), Some("eeMemory.bin"), "regs.bin alone is not a state");
		let _ = std::fs::remove_dir_all(&d);
	}

	/// [b57 A] Only a state inside the player's quick-save folder can be "own"; the F9 flag is checked by `own_quick_load` on top.
	#[test]
	fn own_quick_state_must_sit_in_the_quick_save_folder() {
		let base = std::path::Path::new("C:/p/player/states");
		assert!(is_in_dir("C:/p/player/states/q1730000000123_4567", base));
		assert!(is_in_dir("c:\\P\\player\\states\\q1", base), "case + separators");
		assert!(!is_in_dir("C:/p/player/states", base), "the folder itself is no state");
		assert!(!is_in_dir("C:/elsewhere/states/q1", base), "someone else's state");
		assert!(!is_in_dir("C:/p/player/states/../x/q1", base), "no .. tricks");
		// This process is no F9 child: even a state in the folder is not own.
		assert!(!own_quick_load(&states_dir().join("q1").to_string_lossy()));
	}

	/// [b157 Q] The state-start gate: own play latches nothing; a state from elsewhere is `Other`, a markerless own-folder save `OldSave`.
	#[test]
	fn the_state_start_gate_decides_by_own_play_and_marker() {
		use crate::achievements::CheatCause as C;
		assert_eq!(state_start_cause(true, false), None);
		assert_eq!(state_start_cause(false, false), Some(C::Other));
		assert_eq!(state_start_cause(false, true), Some(C::OldSave));
	}

	/// [b157 Q] F9 refusals: a pending F5 during a movie always; with `may_block` false (R&C1) a pending or running save at once; R&C2 (blocking) never.
	#[test]
	fn f9_refusal_depends_on_pending_saving_movie_and_blocking() {
		assert!(load_refusal(true, false, true, true).is_some_and(|m| m.contains("after the movie")), "R&C2 behaviour: the movie refusal");
		assert_eq!(load_refusal(true, true, false, true), None, "a blocking pack waits instead");
		assert_eq!(load_refusal(false, false, false, false), None, "nothing saving: go on");
		assert!(load_refusal(true, false, false, false).is_some_and(|m| m.contains("still being written")));
		assert!(load_refusal(false, true, false, false).is_some(), "a save in flight is refused without waiting");
	}

	/// [b58 A] Review A1: only a quick save written by a session without cheats carries the marker; the rule needs child + folder + marker.
	#[test]
	fn a_quick_save_is_own_only_with_the_marker_from_an_uncheated_session() {
		let base = std::env::temp_dir().join(format!("rac_quicksave_own_{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&base);
		let (own, cheated, foreign) = (base.join("q1_10"), base.join("q2_20"), base.join("q3_30"));
		for d in [&own, &cheated, &foreign] {
			std::fs::create_dir_all(d).unwrap();
		}
		write_own(&own, true).unwrap(); // F5 in a clean session
		write_own(&cheated, false).unwrap(); // F5 after a state start / Debug mode: no marker
		let s = |p: &std::path::Path| p.to_string_lossy().to_string();
		assert!(own_rule(true, &s(&own), &base), "the player's own save, F9 child");
		assert!(!own_rule(true, &s(&cheated), &base), "F5 in a cheated session: the F9 child stays cheated");
		assert!(!own_rule(true, &s(&foreign), &base), "a state copied into the folder has no marker");
		assert!(!own_rule(false, &s(&own), &base), "not an F9 child");
		// [b59 S] R2: the reason rule fires for the markerless save only; a false write removes an old marker
		assert!(markerless_rule(true, &s(&cheated), &base) && markerless_rule(true, &s(&foreign), &base));
		assert!(!markerless_rule(true, &s(&own), &base) && !markerless_rule(false, &s(&cheated), &base));
		write_own(&own, false).unwrap();
		assert!(!own_rule(true, &s(&own), &base), "write_own(false) removes the marker");
		write_own(&own, true).unwrap();
		let outside = std::env::temp_dir().join(format!("rac_quicksave_own_out_{}", std::process::id()));
		std::fs::create_dir_all(&outside).unwrap();
		write_own(&outside, true).unwrap();
		assert!(!own_rule(true, &s(&outside), &base), "the marker alone is not enough outside the folder");
		let _ = std::fs::remove_dir_all(&base);
		let _ = std::fs::remove_dir_all(&outside);
	}
}
