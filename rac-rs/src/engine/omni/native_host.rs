//! The ABI 1.1 host entries for native C/C++ mods: `ram_ptr`, `call_game`, `relocate`, `relocate_level`, `loaded_level`, `stack_push`,
//! `stack_pop`. A native mod reads and writes the game's RAM through the pointer (no callback per access), calls game functions by number
//! (funcs.rs), and asks for room on the game's stack for the arguments of such a call.
//!
//! RAM: the pointer is the first machine's RAM buffer (set by `set_ram` before the mods load). A later `Retail::load` builds a NEW machine with a
//! new buffer; native mods keep the old pointer, so after such a load `machine_check` switches the mods off (`stale`): ALL of them, script
//! mods too, because they share the one loader tick: no `on_frame`, no events, no hooks, no calls; the game runs on as without them until it
//! is restarted.
//!
//! call_game runs a retail function from inside a callback of the DLL, on the machine in scope (host.rs `scope`): inside a hook it is like
//! `call_original`; between two fields (`tick`, `pad`) it runs on the machine as it stands at the field boundary. It never leaves a trace in
//! the registers: they are saved first and restored after; only the instruction count stays advanced. See `do_call` for the refusals.

use super::cabi::{Host, Value};
use super::counts::{self, Counter};
use super::host::{cpu, state};
use ee_oracle::cpu::Cpu;
use std::collections::HashSet;
use std::ffi::c_void;
use super::data_map::{DataMap, MapDisc};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicUsize, Ordering};
use std::sync::Mutex;

/// The return address the oracle uses for calls out of hands (`rec::CALL_RET`): no code lives there.
const CALL_RET: u32 = 0x10;
/// Nested call_game depth (a game function can reach a hook whose mod calls call_game again).
const MAX_DEPTH: u32 = 8;
/// The game stack never goes below the executable's start.
const STACK_FLOOR: u32 = 0x10_0000;
/// `OMNI_LEVEL_UNSUPPORTED`.
const LEVEL_UNSUPPORTED: i32 = i32::MIN;

static RAM_PTR: AtomicPtr<u8> = AtomicPtr::new(std::ptr::null_mut());
/// [b86 O] The length of that buffer (the program reader reads the code window in it).
static RAM_LEN: AtomicUsize = AtomicUsize::new(0);
static STALE: AtomicBool = AtomicBool::new(false);
static DEPTH: AtomicU32 = AtomicU32::new(0);

/// A line in the run log at most once per key (a mod that fails on every tick must not flood it).
pub fn say_once(key: &str, msg: &str) -> bool {
	static SAID: Mutex<Option<HashSet<String>>> = Mutex::new(None);
	let mut g = SAID.lock().unwrap_or_else(|e| e.into_inner());
	let first = g.get_or_insert_with(HashSet::new).insert(key.to_string());
	if first {
		super::logq::line(&format!("omni: {msg}"));
	}
	first
}

/// [b106 RVX3-N2] `say_once` keyed by a fixed tag and a number: no key String per call (a mod may meet a refusal every frame), and
/// `msg` is built only the first time.
pub fn say_once_by(tag: &'static str, n: u64, msg: impl FnOnce() -> String) -> bool {
	static SAID: Mutex<Option<HashSet<(&'static str, u64)>>> = Mutex::new(None);
	let mut g = SAID.lock().unwrap_or_else(|e| e.into_inner());
	let first = g.get_or_insert_with(HashSet::new).insert((tag, n));
	if first {
		super::logq::line(&format!("omni: {}", msg()));
	}
	first
}

/// A `say_once_by` number for `n` with a reason text (FNV-1a over both).
pub fn text_key(n: u64, why: &str) -> u64 {
	n.to_le_bytes().iter().chain(why.as_bytes()).fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// The mods were switched off by a second machine (see the module doc).
pub fn stale() -> bool {
	STALE.load(Ordering::Relaxed)
}

/// Records the RAM of the machine the mods load on (before `omni_load`).
pub fn set_ram(c: &mut Cpu) {
	RAM_LEN.store(c.mem.ram.len(), Ordering::SeqCst);
	RAM_PTR.store(c.mem.ram.as_mut_ptr(), Ordering::SeqCst);
}

/// Every `Retail::load` after the mods started: a machine with another RAM buffer invalidates the pointer native mods hold.
pub fn machine_check(c: &mut Cpu, native: bool) {
	if native && c.mem.ram.as_mut_ptr() != RAM_PTR.load(Ordering::SeqCst) && !STALE.swap(true, Ordering::SeqCst) {
		eprintln!("omni: a second game load built a new machine; native mods hold the old game memory, so all mods are switched off until the game is restarted");
	}
}

/// Room on the stack: (new sp, token = old sp) for `size` bytes below `sp`, 16-byte aligned; None for size 0 or no room.
pub fn stack_alloc(sp: u64, size: u32) -> Option<(u32, u32)> {
	let sp = sp as u32;
	let new = sp.checked_sub(size).filter(|_| size != 0)? & !15;
	(new >= STACK_FLOOR && sp < 0x0200_0000).then_some((new, sp))
}

/// Where call_game puts its arguments: integers in a0..a7 (r4..r11), floats in f12..f19, each class in order.
#[derive(Debug, PartialEq)]
pub struct Placement {
	pub ints: Vec<u64>,
	pub floats: Vec<u32>,
}

/// The register contents for `args`; None when there are more than 8 of either class. Integers that are 32-bit values go in sign-extended
/// (the EE's convention for int / pointer arguments), wider ones keep their bit pattern; floats are rounded to f32.
pub fn place_args(args: &[Value]) -> Option<Placement> {
	let mut p = Placement { ints: Vec::new(), floats: Vec::new() };
	for a in args {
		if a.is_float != 0 {
			p.floats.push((a.f as f32).to_bits());
		} else {
			let v = a.i;
			p.ints.push(if v as i32 as i64 == v || v as u32 as i64 == v { v as i32 as i64 as u64 } else { v as u64 });
		}
	}
	(p.ints.len() <= 8 && p.floats.len() <= 8).then_some(p)
}

/// `loaded_level` from the level word: a level of the game (`0..Game::levels`), anything else (the title screen, a menu, a load) is -1, the
/// executable's.
pub fn loaded_level_of(word: i32) -> i32 {
	if (0..super::game::get().levels).contains(&word) {
		word
	} else {
		-1
	}
}

/// `relocate` / `relocate_level`: the address of the global the mod names (a reference address of the format's numbering: executable globals and the
/// NTSC-U level-0 program) in the program of `level` (-1: none loaded) on the disc that runs. The executable's globals are where they are on this
/// disc; the overlay's (from `Game::exe_data_end`) go through the per-level map (data_map.rs), None when it has no run for the address.
pub fn relocate_in(usa: impl Into<MapDisc>, level: i32, addr: u32) -> Option<u32> {
	in_map(super::data_map::builtin(), super::game::get().exe_data_end, usa, level, addr)
}

fn in_map(map: &DataMap, exe_end: u32, usa: impl Into<MapDisc>, level: i32, addr: u32) -> Option<u32> {
	let disc = usa.into();
	// [OR1] a disc whose executable's globals move (R&C1 Japan, `exe jp ..`): its sections answer them too
	if addr < exe_end && map.exe_moves(disc).is_none() {
		return Some(addr);
	}
	map.lookup(disc, level, addr)
}

/// [b86 O] Why `relocate*` gave the mod 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Miss {
	/// The map has no single answer for the address (no run holds it, or two runs disagree).
	Unmapped,
	/// No program is identified in RAM (a load is writing the code): no program's address would be right now.
	NoProgram,
}

/// [b86 O] `relocate_data(addr)` (`from` None) and `relocate_level_data(from, addr)` on a disc (`usa`), answered for the program `loaded`
/// (Some(L) level L's, Some(-1) the executable's, None none identified). Pure (the map, the executable's data end and the front-end mover are
/// given), so every case is a unit test.
/// - R&C1's map (NTSC-U numbering, no `reference own`): exactly as build 85 (`relocate_in` / `relocate_from`): `loaded` is the level word's.
/// - [OR1] R&C1's JP disc (`MapDisc::Jp`, the map's `exe jp END` line): the same NTSC-U numbering, but the JP executable's core data moves
///   (+0x100 / +0x108 / ...), so no address is answered unchanged: the `jp L` sections hold the core runs too (rac1 omni_jp_data.rs).
/// - R&C2's (`reference own`, review b85 A2 M1 / B M1): OpenRAC's `relocate_data` takes the EXECUTABLE's numbering (SDK openrac_mod.h
///   `OPENRAC_DATA`; difficulty-mod's game state 0x1A8C60, xbox-icons' bank 0x1B1604), which is not level 0's above 0x1A8988 (the map's
///   section -1): it goes to level 0's numbering through section -1 (`reverse`), then to the loaded program. `relocate_level_data(0, a)` is
///   level 0's numbering, `(L, a)` level L's (back through L's section), `(-1, a)` the executable's. While the executable's program runs (the
///   title, the New Game intro, the front end after Quit Game) its globals are at `exe_addr` (the post-quit copy moved part of its data).
///   The program is the one IN RAM, not the level word's: retail writes the word when a load begins and the old program runs the whole
///   ship flight; difficulty-mod writes 119 x 0xE0 bytes at the answer without a zero check (`rewrite_rows`), so an answer for the
///   wrong program, or a refusal while a program runs, would write over another global or RAM 0x80.. .
/// - [J2E3] R&C2's JP disc (`MapDisc::Jp`): the mods are told "ntsc2", so their addresses are in the USA disc's numbering: the way back
///   (`reverse`) goes through the USA sections (`MapDisc::numbering`), the answer through the `jp L` sections (USA level-0 numbering -> JP
///   program L). The executable's own globals are never answered unchanged (JP's executable keeps them elsewhere above 0x1a7c00).
#[allow(clippy::too_many_arguments)]
pub fn relocate_for(map: &DataMap, exe_end: u32, levels: i32, disc: impl Into<MapDisc>, from: Option<i32>, loaded: Option<i32>, exe_addr: &dyn Fn(u32) -> u32, addr: u32) -> Result<u32, Miss> {
	let disc = disc.into();
	if addr < exe_end && map.exe_moves(disc).is_none() {
		return Ok(addr);
	}
	let loaded = loaded.ok_or(Miss::NoProgram)?;
	if !map.own_reference() {
		let found = match from {
			None => in_map(map, exe_end, disc, loaded, addr),
			Some(f) => from_map(map, exe_end, disc, f, loaded, addr),
		};
		return found.ok_or(Miss::Unmapped);
	}
	let n = disc.numbering();
	let reference = match from {
		None | Some(-1) if loaded == -1 && n == disc => return Ok(exe_addr(addr)),
		None | Some(-1) => map.reverse(n, -1, addr),
		Some(0) => Some(addr),
		Some(f) if (1..levels).contains(&f) => map.reverse(n, f, addr),
		Some(_) => None,
	}
	.ok_or(Miss::Unmapped)?;
	if loaded == -1 {
		map.lookup(disc, -1, reference).map(exe_addr).ok_or(Miss::Unmapped)
	} else {
		map.lookup(disc, loaded, reference).ok_or(Miss::Unmapped)
	}
}

/// [b84] OpenRAC's `relocate_level_data(from, addr)`: `addr` is a global of level `from`'s program (guest.h `OPENRAC_LDATA`; lock-strafe:
/// "level 0's program's, through relocate_level(0, ...)", the NTSC addresses its table holds) and the answer is that global in the program of
/// `loaded`. Level 0's program is the map's reference numbering; another level's address goes back to it through that level's USA runs
/// (mods are told "ntsc" on R&C1 and use NTSC numbers). Build 83 and before read `from` as the level to answer for, so lock-strafe got
/// Veldin's camera slot on every planet and crashed in its own code.
pub fn relocate_from(usa: impl Into<MapDisc>, from: i32, loaded: i32, addr: u32) -> Option<u32> {
	from_map(super::data_map::builtin(), super::game::get().exe_data_end, usa, from, loaded, addr)
}

fn from_map(map: &DataMap, exe_end: u32, usa: impl Into<MapDisc>, from: i32, loaded: i32, addr: u32) -> Option<u32> {
	let usa = usa.into();
	let moves = map.exe_moves(usa);
	if addr < exe_end && moves.is_none() {
		return Some(addr);
	}
	// [b85] R&C2 numbers by its own disc's level 0 (JP: USA's, J2E3), R&C1 by the NTSC-U one. [OR1] An executable's global (below the
	// reference numbering's data end of an `exe` line) is the same in every level's numbering.
	let reference = if from <= 0 || moves.is_some_and(|e| addr < e) { addr } else { map.reverse(if map.own_reference() { usa.numbering() } else { MapDisc::Usa }, from, addr)? };
	in_map(map, exe_end, usa, loaded, reference)
}

/// [b86 O] The program the mods' answers are for: the pack's reader (`game_ext::Program`, R&C2: the code in RAM) or the level word's level
/// (R&C1), and where the executable's global `a` is in the program now in RAM.
fn program_now(ram: &[u8]) -> (Option<i32>, i32) {
	let word = loaded_level_of(level_word_in(ram));
	match super::game_ext::program() {
		Some(p) => ((p.level)(ram), word),
		None => (Some(word), word),
	}
}

/// Runs `f` on the RAM of the machine in scope, or on the buffer the mods hold (they also ask while they load, out of scope).
fn with_ram<T>(f: impl FnOnce(&[u8]) -> T) -> Option<T> {
	if let Some(c) = cpu() {
		return Some(f(&c.mem.ram));
	}
	let (p, n) = (RAM_PTR.load(Ordering::SeqCst), RAM_LEN.load(Ordering::SeqCst));
	if p.is_null() || n == 0 {
		return None;
	}
	// SAFETY: the pointer and length are the first machine's RAM buffer (set_ram), which lives for the process; out of scope no game code
	// runs on this thread while the callback reads it.
	Some(f(unsafe { std::slice::from_raw_parts(p as *const u8, n) }))
}

/// The two callbacks' body: the answer for the program in RAM, written to `out` (1) or 0 with one log line.
fn relocate_cb_for(ntsc: bool, from: Option<i32>, addr: u32, out: *mut u32) -> i32 {
	let g = super::game::get();
	let disc = super::game_ext::data_disc(ntsc); // [J2E3] R&C2 JP: the `jp L` sections
	let map = super::data_map::builtin();
	let found = with_ram(|ram| {
		let (loaded, word) = program_now(ram);
		if let Some(p) = loaded.filter(|&p| p != word) {
			say_once(&format!("relocate prog {word} {p}"), &format!("relocate: the level word names level {word} while the program in RAM is {p} (a load or a trip is under way): answered for the program in RAM"));
		}
		let exe_addr = |a: u32| super::game_ext::program().map_or(a, |p| (p.exe_addr)(ram, a));
		(relocate_for(map, g.exe_data_end, g.levels, disc, from, loaded, &exe_addr, addr), loaded)
	});
	let (found, level) = found.unwrap_or((Err(Miss::NoProgram), None));
	relocate_answer(found, level, addr, out)
}

pub(super) fn level_word(c: &Cpu) -> i32 {
	level_word_in(&c.mem.ram)
}

/// The level word of a RAM image (-1 when the image is too short).
pub(super) fn level_word_in(ram: &[u8]) -> i32 {
	let at = super::game::get().level_word as usize;
	ram.get(at..at + 4).map_or(-1, |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// The CPU state a call_game must give back (everything a function can change except memory and the instruction count).
struct Saved {
	r: [u128; 32],
	hi: u128,
	lo: u128,
	sa: u32,
	pc: u32,
	npc: u32,
	f: [u32; 32],
	facc: u32,
	fcr31: u32,
	vf: [[u32; 4]; 32],
	vacc: [u32; 4],
	vi: [u32; 32],
	tick: u64,
}

impl Saved {
	fn take(c: &Cpu) -> Saved {
		Saved { r: c.r, hi: c.hi, lo: c.lo, sa: c.sa, pc: c.pc, npc: c.npc, f: c.f, facc: c.facc, fcr31: c.fcr31, vf: c.vf, vacc: c.vacc, vi: c.vi, tick: c.mem.tick }
	}

	fn put(self, c: &mut Cpu) {
		(c.r, c.hi, c.lo, c.sa, c.pc, c.npc) = (self.r, self.hi, self.lo, self.sa, self.pc, self.npc);
		(c.f, c.facc, c.fcr31, c.vf, c.vacc, c.vi) = (self.f, self.facc, self.fcr31, self.vf, self.vacc, self.vi);
		c.mem.tick = self.tick;
		c.mem.now = c.icount;
	}
}

fn put_args(c: &mut Cpu, p: &Placement) {
	for (i, &v) in p.ints.iter().enumerate() {
		c.s(4 + i, v);
	}
	for (i, &b) in p.floats.iter().enumerate() {
		c.f[12 + i] = b;
	}
}

/// Runs game function `number` with `args`. Refused (Err with the reason) when: the mods are still loading (`omni::get` is None), no machine is
/// in scope, the machine stopped, native mods are stale, the depth is 8, the number is unknown or not in the loaded code, or there are more than
/// 8 arguments of a class. Between two fields the cold-boot field timer is held off for the call, so it cannot fire inside it.
fn do_call(user: *mut c_void, number: u32, args: &[Value], want_float: bool) -> Result<(Value, &'static super::funcs::FuncSpec), String> {
	if super::get().is_none() {
		return Err("game functions cannot be called while the mods are loading".into());
	}
	let c = cpu().ok_or("no game machine in scope")?;
	if c.stop.is_some() {
		return Err("the game machine has stopped".into());
	}
	if stale() {
		return Err("native mods are switched off (a second game load)".into());
	}
	depth_check()?;
	// [b84 I] Any NTSC name ("ntsc2" = R&C2 USA, whose funcs table is empty) numbers by the NTSC column.
	let ntsc = state(user).disc != "pal";
	let (entry, spec) = super::funcs::resolve(c, number, ntsc, level_word(c))?;
	let place = place_args(args).ok_or("more than 8 integer or 8 float arguments")?;
	run_at(c, entry, |c| put_args(c, &place), |c| if want_float { Value::float(f32::from_bits(c.f[0]) as f64) } else { Value::int(c.g(2) as i32 as i64) })
		.map(|v| (v, spec))
		.map_err(|why| format!("game function 0x{number:x} {why}"))
}

/// A `run_at` is live on the stack (`DEPTH`): it will catch what a callee unwinds with (bridge.rs `park_panic`).
pub(super) fn calls_live() -> u32 {
	DEPTH.load(Ordering::SeqCst)
}

/// Refused when game calls are already nested `MAX_DEPTH` deep.
pub(super) fn depth_check() -> Result<(), String> {
	if DEPTH.load(Ordering::SeqCst) >= MAX_DEPTH {
		return Err(format!("game calls nested deeper than {MAX_DEPTH}"));
	}
	Ok(())
}

/// Runs the retail code at `entry` as a call from the host: `set` puts the arguments into the registers, `read` reads the result, and the CPU
/// state comes back as it was (memory and the instruction count excepted). Between fields the cold-boot field timer is held off for the call.
/// Err: the function did not return, or panicked.
pub fn run_at<T>(c: &mut Cpu, entry: u32, set: impl FnOnce(&mut Cpu), read: impl FnOnce(&Cpu) -> T) -> Result<T, &'static str> {
	if super::bridge::unwound() {
		return Err("was refused: the hooked function already left at a frame wait");
	}
	if super::bridge::panic_parked() {
		return Err("was refused: an earlier game call was cut short by a panic that is still unwinding");
	}
	let saved = Saved::take(c);
	let held = !super::bridge::in_hook();
	if held {
		c.mem.tick = u64::MAX;
	}
	set(c);
	c.s(31, CALL_RET as u64);
	DEPTH.fetch_add(1, Ordering::SeqCst);
	let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| super::frame_wait::call(c, entry, CALL_RET)));
	DEPTH.fetch_sub(1, Ordering::SeqCst);
	let result = match ran {
		Ok(true) => Ok(read(c)),
		Ok(false) => Err("did not return (it waits for the next frame)"),
		// The oracle unwinds the game thread with panics that carry no text (`RecRebuilt`: the recompiled table was rebuilt under compiled
		// frames; `Quit`): on the game thread they must reach its loop, so they are parked and the DLL call that made this one returns first; between fields
		// (the worker) nothing could catch them: the call answers an error and the game thread is told through `rec_unwind` (bridge.rs).
		Err(p) if super::bridge::is_unwind_signal(&p) => {
			super::bridge::park_panic(c, p);
			Err("was cut short (the game thread is being unwound)")
		}
		Err(_) => Err("panicked"),
	};
	saved.put(c);
	if held {
		restore_due(c);
	}
	result
}

/// The forced-vblank deadline of the cold-boot machine for the timer `Saved::put` gave back: a VIF1 stop that matured while the timer was held
/// off (`tick` = MAX) left `due` at MAX (oracle `Mem::mature`), and the field would come late. Same rule as the oracle's `rearm_tick`.
fn restore_due(c: &mut Cpu) {
	c.mem.set_due(if c.mem.vif1_pend.is_some() { c.mem.dma_due.min(c.mem.tick) } else { c.mem.tick });
}

/// The game's RAM. Writing DATA through it is supported; writing game CODE (0x100000..0x400000 inside a recompiled function) is not: the recompiled
/// functions never see it and the next table build drops their whole set to the interpreter (codeguard.rs refuses it for `write_mem`; a raw
/// pointer cannot be checked). Use a hook point to change what a game function does.
unsafe extern "C" fn ram_ptr_cb(_user: *mut c_void) -> *mut u8 {
	RAM_PTR.load(Ordering::SeqCst)
}

unsafe extern "C" fn call_game_cb(user: *mut c_void, addr: u32, args: *const Value, nargs: u32, ret: *mut Value) -> i32 {
	// SAFETY: the loader passes `nargs` values; `ret` is one OmniValue (or NULL).
	let given: &[Value] = if args.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(args, nargs as usize) } };
	let want_float = !ret.is_null() && unsafe { (*ret).is_float != 0 };
	let result = do_call(user, addr, given, want_float);
	// An answered call came with the spec it found (`resolve`): counted on it, no second lookup.
	if let Ok((_, spec)) = &result {
		spec.calls.fetch_add(1, Ordering::Relaxed);
	} else {
		counts::bump(Counter::CallGameRefused);
	}
	match result {
		Ok((v, _)) => {
			if !ret.is_null() {
				// SAFETY: as above.
				unsafe { *ret = v };
			}
			1
		}
		Err(why) => {
			say_once_by("call_game", text_key(u64::from(addr), &why), || format!("call_game(0x{addr:x}): {why}"));
			0
		}
	}
}

unsafe extern "C" fn relocate_cb(user: *mut c_void, addr: u32, out: *mut u32) -> i32 {
	relocate_cb_for(state(user).ntsc, None, addr, out)
}

unsafe extern "C" fn relocate_level_cb(user: *mut c_void, from: i32, addr: u32, out: *mut u32) -> i32 {
	relocate_cb_for(state(user).ntsc, Some(from), addr, out)
}

/// Writes the answer to `out` and counts it (`counts`): 1, or 0 with one log line per address and program when there is none.
fn relocate_answer(found: Result<u32, Miss>, level: Option<i32>, addr: u32, out: *mut u32) -> i32 {
	match found {
		Ok(a) => {
			counts::bump(Counter::Relocate);
			// SAFETY: `out` is one u32 the loader gave.
			unsafe { *out = a };
			1
		}
		Err(why) => {
			counts::bump(Counter::RelocateUnmapped);
			match (why, level) {
				(Miss::Unmapped, Some(level)) => say_once_by("relocate", u64::from(addr) << 32 | u64::from(level as u32), || format!("relocate(0x{addr:x}) in level {level}: not in the overlay data map, the mod gets 0 (its feature that reads it does not work)")),
				_ => say_once_by("relocate none", u64::from(addr), || format!("relocate(0x{addr:x}): no program is identified in RAM (a load is writing the code), the mod gets 0")),
			};
			0
		}
	}
}

/// OpenRAC: "the level whose program is loaded" (-1 none). [b86 O] With a pack program reader (R&C2) that is the program in RAM, not the
/// level word (which names the next level for the whole trip): the executable's program and a load in progress are -1. R&C1: the level word.
unsafe extern "C" fn loaded_level_cb(_user: *mut c_void) -> i32 {
	cpu().map_or(LEVEL_UNSUPPORTED, |c| loaded_level_now(&c.mem.ram))
}

/// [b86 O] `loaded_level`'s answer for a RAM image.
pub fn loaded_level_now(ram: &[u8]) -> i32 {
	program_now(ram).0.unwrap_or(-1)
}

unsafe extern "C" fn stack_push_cb(_user: *mut c_void, size: u32, saved: *mut u32) -> u32 {
	let Some(c) = cpu() else { return 0 };
	match stack_alloc(c.g(29), size) {
		Some((new, old)) => {
			c.s(29, new as u64);
			// SAFETY: `saved` is one u32 the loader gave.
			unsafe { *saved = old };
			new
		}
		None => {
			say_once("stack_push", "stack_push: no room on the game stack (or size 0)");
			0
		}
	}
}

unsafe extern "C" fn stack_pop_cb(_user: *mut c_void, saved: u32) {
	if let Some(c) = cpu() {
		c.s(29, saved as u64);
	}
}

/// The stack pointer to compare with after a mod ran (`sp_check`).
pub fn sp_before(c: &Cpu) -> u64 {
	c.g(29)
}

/// A mod that pushed stack room and did not pop it leaves the game's stack lower: warn once and put it back (written only when it changed).
pub fn sp_check(c: &mut Cpu, before: u64, what: &str) {
	if c.g(29) != before {
		say_once(&format!("sp {what}"), &format!("a mod left the game stack pointer changed in {what} (stack_push without stack_pop); restored"));
		c.s(29, before);
	}
}

/// Fills the ABI 1.1 entries of the host.
pub fn fill(h: &mut Host) {
	h.ram_ptr = Some(ram_ptr_cb);
	if super::game_ext::bound("call_game") {
		h.call_game = Some(call_game_cb); // [b57 A] a pack may declare it unbound (the capability query then says false)
	}
	h.relocate = Some(relocate_cb);
	h.relocate_level = Some(relocate_level_cb);
	h.loaded_level = Some(loaded_level_cb);
	h.stack_push = Some(stack_push_cb);
	h.stack_pop = Some(stack_pop_cb);
	super::raycast::fill(h);
}
