//! Game-neutral extras of the mod host that a pack may set beyond `Game` (build 56 Q5, R&C2's binding): the readers for the mode word and the
//! level-loop exit when a game has no single fixed address for them, and the answers to "does this game have ... " for the parts of the host
//! that need a code spec (New Game+ watch, the line test, the one-pass code scan of prescan.rs).
//!
//! With nothing set (`set_readers` never called) every answer is what the host did before: the mode and exit words read through `Game`.
//! R&C1 never calls `set_readers`, and its `Game` has all three specs, so its behaviour is unchanged.

use super::game::Game;
use std::sync::OnceLock;

/// A game whose mode word moves per level (R&C2) reads it by rule from the RAM image; `None` = no mode found (reported as gameplay, 0).
pub struct Readers {
	pub mode: fn(ram: &[u8]) -> Option<u32>,
	pub exit: fn(ram: &[u8]) -> bool,
}

static READERS: OnceLock<Readers> = OnceLock::new();

/// The pack hands its readers over once (before the host runs); later calls keep the first.
pub fn set_readers(r: Readers) {
	let _ = READERS.set(r);
}

fn rd(ram: &[u8], a: u32) -> u32 {
	let i = (a & 0x01ff_ffff) as usize;
	ram.get(i..i + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// [b57 A] Host entries a pack declares NOT bound (the mod API's capability query, `omni.has(...)`, answers false for them: the entry stays
/// NULL in the host table instead of answering "cannot do" at call time). Never set = everything bound (R&C1 as before).
static UNBOUND: OnceLock<&'static [&'static str]> = OnceLock::new();

/// The pack names its unbound entries (`"call_game"`, `"raycast"`, `"world_to_screen"`) once, before `omni::init` builds the table.
pub fn set_unbound(names: &'static [&'static str]) {
	let _ = UNBOUND.set(names);
}

/// Whether the host table gets this entry (true unless the pack declared it unbound).
pub fn bound(name: &str) -> bool {
	UNBOUND.get().is_none_or(|u| !u.contains(&name))
}

/// [b58 O] A game whose overlay data is not a fixed per-level run (R&C2: the hero's moby and the moby table move) maps the window's reference
/// addresses itself: `(ram, reference, len)` -> the real RAM address, None = not available now. Never set = the data map decides (R&C1).
pub type DynWindow = fn(ram: &[u8], reference: u32, len: u32) -> Option<u32>;
static DYN_WINDOW: OnceLock<DynWindow> = OnceLock::new();

/// The pack hands its window mapper over once (before the host runs).
pub fn set_dyn_window(f: DynWindow) {
	let _ = DYN_WINDOW.set(f);
}

/// The pack's window mapper, if it set one.
pub fn dyn_window() -> Option<DynWindow> {
	DYN_WINDOW.get().copied()
}

/// [JP gaps] A disc whose executable DATA lies elsewhere than the binding's numbering says (R&C1 Japan: core data +0x100 and more): the
/// pack maps each absolute data address of the binding (bases and field addresses, every disc column) to the real one, ONCE, when the
/// host reads the binding (load.rs, layout.rs `map_abs`). Window addresses (window.rs: the dyn window mapper decides those) and every
/// address a mod gets at run time (hook arguments, moby pointers, words read from RAM) are real already and stay as they are
/// (`host::real_addr`). None = the global does not exist on this disc (the field reads as unsupported). Never set = the binding as
/// written (PAL, USA, R&C2).
pub type AbsMap = fn(u32) -> Option<u32>;
static ABS_MAP: OnceLock<AbsMap> = OnceLock::new();

/// The pack hands its absolute-address mapper over once (before the host reads the binding).
pub fn set_abs_map(f: AbsMap) {
	let _ = ABS_MAP.set(f);
}

/// The pack's absolute-address mapper, if it set one.
pub fn abs_map() -> Option<AbsMap> {
	ABS_MAP.get().copied()
}

/// [b59 O] A pack's own line test (`host.raycast`) for a game with no `Game::seg_collide` spec: (machine, from, to) -> Some(None) no hit,
/// Some(Some([hit x y z, normal x y z])) a hit (a zero normal = none known), None = cannot test now. Never set = the spec path (R&C1).
pub type CastFn = fn(&mut ee_oracle::cpu::Cpu, [f32; 3], [f32; 3]) -> Option<Option<[f32; 6]>>;
static CAST: OnceLock<CastFn> = OnceLock::new();

pub fn set_cast(f: CastFn) {
	let _ = CAST.set(f);
}

pub fn cast_fn() -> Option<CastFn> {
	CAST.get().copied()
}

/// [b86 O] Which program is in RAM, for the mods' `relocate*` and `loaded_level` (OpenRAC: "the level whose program is loaded"). Retail R&C2
/// writes the level word when a load BEGINS while the departed program runs on (the whole ship flight; the New Game intro runs the boot ELF
/// with the word 0), so the word is not the program there. `level`: Some(L) level L's program, Some(-1) the executable's (the boot ELF or
/// another copy of it), None = none identified (a load is writing the code). `exe_addr`: where the executable's global `a` (boot numbering)
/// is in the executable program now in RAM (R&C2's front end after Quit Game is a copy that moved part of its data). Never set (R&C1) = the
/// level word's level and the executable's globals where they are.
pub struct Program {
	pub level: fn(ram: &[u8]) -> Option<i32>,
	pub exe_addr: fn(ram: &[u8], a: u32) -> u32,
}

static PROGRAM: OnceLock<Program> = OnceLock::new();

/// The pack hands its program reader over once (before the host runs); later calls keep the first.
pub fn set_program(p: Program) {
	let _ = PROGRAM.set(p);
}

/// The pack's program reader, if it set one (R&C1: none).
pub fn program() -> Option<&'static Program> {
	PROGRAM.get()
}

/// [J2E3] Which data-map sections the native mods' `relocate*` use: a pack with a third disc (R&C2's / [OR1] R&C1's JP disc, `jp L` sections) says so;
/// unset = the host's `ntsc` flag (false PAL, true USA), as before.
static DATA_DISC: OnceLock<fn() -> super::data_map::MapDisc> = OnceLock::new();

/// The pack hands its disc reader over once (before the host runs); later calls keep the first.
pub fn set_data_disc(f: fn() -> super::data_map::MapDisc) {
	let _ = DATA_DISC.set(f);
}

/// The data-map disc for a host told `ntsc` (true: a non-PAL name).
pub fn data_disc(ntsc: bool) -> super::data_map::MapDisc {
	DATA_DISC.get().map_or_else(|| ntsc.into(), |f| f())
}

/// [J2E3] Why native (OpenRAC) mods cannot run on the disc that runs, None = they can. Unset = None. ([OR1] R&C1's JP disc has its data
/// map since then and refuses only when it is missing.)
static NATIVE_REFUSAL: OnceLock<fn() -> Option<&'static str>> = OnceLock::new();

/// The pack hands its refusal reader over once (before `omni::init`); later calls keep the first.
pub fn set_native_refusal(f: fn() -> Option<&'static str>) {
	let _ = NATIVE_REFUSAL.set(f);
}

/// The reason native mods are refused on this disc, if the pack gave one.
pub fn native_refusal() -> Option<&'static str> {
	NATIVE_REFUSAL.get().and_then(|f| f())
}

/// The game mode value of a RAM image.
pub fn mode_of(ram: &[u8], g: &Game) -> u32 {
	match READERS.get() {
		Some(r) => (r.mode)(ram).unwrap_or(0),
		None => rd(ram, (g.va)(g.mode_word)),
	}
}

/// Whether the level loop is ending, from a RAM image.
pub fn exit_of(ram: &[u8], g: &Game) -> bool {
	match READERS.get() {
		Some(r) => (r.exit)(ram),
		None => rd(ram, (g.va)(g.exit_word)) != 0,
	}
}

/// The loader library is next to the exe (or `RAC_OMNI_DLL`) and `RAC_OMNI` is not 0: script / native mods can run. Any platform.
pub fn loader_available() -> bool {
	std::env::var("RAC_OMNI").map_or(true, |v| v != "0") && super::load::dll_path().is_some_and(|p| p.is_file())
}

/// A spec text names something (an empty or blank one = the game has none).
pub fn present(spec: &str) -> bool {
	!spec.trim().is_empty()
}

/// The game has a New Game+ function spec (`Game::ng_plus`); an empty text = no watch is installed.
pub fn has_ng_plus(g: &Game) -> bool {
	present(g.ng_plus)
}

/// The game has a segment-collide spec (`Game::seg_collide`); an empty text = `host.raycast` answers "cannot test".
pub fn has_seg_collide(g: &Game) -> bool {
	present(g.seg_collide)
}

/// The prescan has something to look for: game functions by number, the line test or hook point specs.
pub fn scans_code(g: &Game) -> bool {
	present(g.funcs) || has_seg_collide(g) || present(g.reloc)
}

#[cfg(test)]
mod tests {
	use super::*;

	/// [b57 A] Nothing declared = everything bound (R&C1); the test binary never calls `set_unbound`.
	#[test]
	fn entries_are_bound_unless_the_pack_says_otherwise() {
		assert!(bound("raycast") && bound("call_game") && bound("world_to_screen"));
	}

	#[test]
	fn an_empty_text_means_the_game_has_no_such_spec() {
		assert!(!present("") && !present("  
	"));
		assert!(present("reloc x entry 0x1 len 0x4
"));
	}

	#[test]
	fn the_word_reader_masks_the_address_and_survives_a_short_image() {
		let mut ram = vec![0u8; 16];
		ram[4..8].copy_from_slice(&7u32.to_le_bytes());
		assert_eq!(rd(&ram, 4), 7);
		assert_eq!(rd(&ram, 0x2000_0004), 7, "the 32 MB mask");
		assert_eq!(rd(&ram, 0x100), 0);
	}
}
