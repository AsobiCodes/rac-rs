//! Which retail disc runs (PAL SCES-50916 or USA SCUS-97199, both v1.00; ee_oracle::ver) and what differs for rac-rs.
//! The USA disc is the same program with its level code and data moved (tools/addr/vermap.py writes the PAL -> USA maps) and the
//! game itself runs in NTSC mode (60 fields a second) when SYSTEM.CNF says so. PAL keeps every value it had.
//! Port extras that read or write retail RAM at PAL addresses (modern camera, aim, strafe, vendor screen, prompts, PC
//! options, widescreen hands, the front-end mirror) stay off on USA until their addresses go through the address tables.
use super::disc_trace;
use super::fmv_bridge::{Player, BOOT, FRONT};
use std::panic::Location;
use std::sync::atomic::{AtomicU8, Ordering};

/// The USA disc runs.
#[inline]
pub fn usa() -> bool {
	#[cfg(test)]
	if tests::FORCE_USA.get() {
		return true;
	}
	ee_oracle::ver::disc() == ee_oracle::ver::Disc::Usa
}

/// The R&C1 Japan disc runs (SCPS-15037 v1.02, scratch_jp/rc1/NOTES_JP.md): unlike USA its CORE moves too, so `va` maps core
/// addresses there (disc_map_jp.rs `CORE`); NTSC; the port extras are on as on USA (`extras_off`).
#[inline]
pub fn jp() -> bool {
	#[cfg(test)]
	if tests::FORCE_JP.get() {
		return true;
	}
	ee_oracle::ver::jp()
}

/// A disc whose addresses differ from PAL runs (USA or Japan): `va` maps.
#[inline]
pub fn moved() -> bool {
	usa() || jp()
}

/// The port extras (modern camera, aim, strafe, vendor screen, prompts, PC options, widescreen hands, native effects,
/// front-end mirror) are off: the USA disc with RAC_USA_EXTRAS=0 / the Japan disc with RAC_JP_EXTRAS=0 only (test switches; their addresses go through `va`).
pub fn extras_off() -> bool {
	static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
	static JP_OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
	// Japan: on as on USA (their addresses go through `va` with disc_map_jp.rs, core included); RAC_JP_EXTRAS=0 = off, a test switch.
	if jp() {
		return *JP_OFF.get_or_init(|| std::env::var("RAC_JP_EXTRAS").is_ok_and(|v| v == "0"));
	}
	usa() && *OFF.get_or_init(|| std::env::var("RAC_USA_EXTRAS").is_ok_and(|v| v == "0"))
}

pub use crate::field::{field_dt, field_dt2, field_rate};

/// Logs the disc once at start-up.
pub fn announce() {
	eprintln!("retail: disc {} ({}), {} fields a second", ee_oracle::ver::disc().serial(), if ee_oracle::ver::ntsc() { "NTSC" } else { "PAL" }, if ee_oracle::ver::ntsc() { "59.94" } else { "50" });
}

/// The only addresses `g` maps (the guard test `g_maps_only_its_window` flags a `g(..)` argument outside it).
pub(super) const G_LO: u32 = 0x15f5a0;
pub(super) const G_HI: u32 = 0x15f5e7;
/// The retail globals rac-rs reads in the boot / front-end flow, USA address of the PAL one. They sit at the head of the
/// overlay's small data (0x15ef00..), where every level and the front end have the same layout (vermap segments: one shift
/// for all scopes). Others are returned unchanged: `g` is NOT a general mapper (only `G_LO..=G_HI`); use `va` for any other address.
#[track_caller]
pub fn g(pal: u32) -> u32 {
	if jp() {
		return va(pal);
	}
	if !usa() {
		return pal;
	}
	let u = match pal {
		G_LO..=G_HI => pal + 0x20,
		_ => pal,
	};
	if disc_trace::on() {
		disc_trace::seen(scope(), pal, u, disc_trace::K_G, Location::caller());
	}
	u
}

/// The overlay in RAM (0..18 a level, `SCOPE_FRONT` the front end, `SCOPE_BOOT` the boot ELF's own overlay part); kept
/// for the USA disc only (`rescope`).
static SCOPE: AtomicU8 = AtomicU8::new(SCOPE_BOOT);
pub const SCOPE_FRONT: u8 = 19;
pub const SCOPE_BOOT: u8 = 20;

/// The overlay `va` maps for.
pub fn scope() -> u8 {
	SCOPE.load(Ordering::Relaxed)
}

/// Finds the overlay in RAM by its code signature (disc_hands::SCOPE_SIG: 8 code words at one address inside the code of
/// every overlay); keeps the last one while none matches (an overlay being loaded). USA only; cheap (one hash per scope).
pub fn rescope(ram: &[u8]) {
	if !moved() {
		return;
	}
	let sigs = if jp() { super::disc_hands_jp::SCOPE_SIG_JP } else { super::disc_hands::SCOPE_SIG };
	for &(sc, a, h) in sigs {
		if rac_engine::disc_map::signature(ram, a) == Some(h) {
			if SCOPE.swap(sc, Ordering::Relaxed) != sc && std::env::var_os("RAC_SCOPE_LOG").is_some() {
				eprintln!("retail: disc scope {sc}");
			}
			return;
		}
	}
}

/// The oracle's callback at every recompiled-table build (`ver::on_rebuild`): the built-in hands under the omni hook entries may be another
/// level's now (omni/layer.rs), and the overlay in RAM is found again. `rescope` alone (every field) leaves the hook layer's cache alone.
pub fn rebuilt(ram: &[u8]) {
	crate::omni::layer_rebuilt();
	super::pcext::crater_coll::code_rebuilt();
	rescope(ram);
}

pub use rac_engine::disc_map::Addr;

/// The address of PAL retail address `pal` on the disc that runs: PAL returns it unchanged; USA maps it in the overlay in
/// RAM (`scope`) with the vermap address map (disc_map.rs). Core addresses (below 0x15ef00) are the same on both discs.
/// An address outside every segment stays as it is and is noted in the run log; it panics only when a unit test runs this
/// exact `va` call on the USA disc (disc_trace.rs). The unit tests do not drive the feature code on USA: what they catch is
/// a raw PAL literal, a wrong `_USA` twin pairing and a wrong proven row (disc_guard_tests.rs); a hole is caught by the
/// USA smoke traces (tools/addr/gen_disc_map.py --check-trace).
/// RAC_VA_TRACE=<file> writes every distinct mapping with its caller (`#[track_caller]`).
#[inline]
#[track_caller]
pub fn va<T: Addr>(pal: T) -> T {
	rac_engine::disc_map::address(pal, moved(), |key, at| {
		let sc = scope();
		traced(sc, segs_of(sc), key, at)
	})
}

/// The segment table of scope `sc` (a level 0..18, `SCOPE_FRONT`, else the boot ELF's overlay part).
pub(super) fn segs_of(sc: u8) -> &'static [super::disc_map::Seg] {
	if jp() {
		use super::disc_map_jp as j;
		return match sc {
			SCOPE_FRONT => j::FRONT,
			SCOPE_BOOT => j::BOOTOV,
			n => j::LEVELS.get(n as usize).copied().unwrap_or(j::BOOTOV),
		};
	}
	match sc {
		SCOPE_FRONT => super::disc_map::FRONT,
		SCOPE_BOOT => super::disc_map::BOOTOV,
		n => super::disc_map::LEVELS.get(n as usize).copied().unwrap_or(super::disc_map::BOOTOV),
	}
}

#[inline]
pub(super) fn traced(sc: u8, segs: &[super::disc_map::Seg], pal: u32, at: &'static Location<'static>) -> u32 {
	// Japan: the core moves too (disc_map_jp.rs `CORE`, below the overlay part).
	let (u, kind) = if jp() && (pal & 0x01ff_ffff) < 0x15_ef00 { jp_core(pal) } else { map_kind(segs, pal) };
	if kind > 2 || disc_trace::on() {
		disc_trace::seen(sc, pal, u, kind, at);
	}
	u
}

/// PAL retail address `pal` in level `level`'s overlay on the disc that runs, whatever overlay is in RAM now (for the
/// native readers of a level's overlay image, `Level::sections[0]`). PAL returns it unchanged.
#[track_caller]
pub fn va_level(level: usize, pal: u32) -> u32 {
	if !moved() {
		return pal;
	}
	let sc = if level < 19 { level as u8 } else { SCOPE_BOOT };
	traced(sc, segs_of(sc), pal, Location::caller())
}

/// `va_level` that answers None where `pal` lies in no segment of the disc that runs (a hole: `va_level` keeps `pal` there).
/// For the mod host's JAPAN overlay window (omni_bind.rs `jp_window`), which must fail like an unreadable address instead.
pub fn va_level_checked(level: usize, pal: u32) -> Option<u32> {
	if !moved() {
		return Some(pal);
	}
	let sc = if level < 19 { level as u8 } else { SCOPE_BOOT };
	// below the overlay part `map_kind` answers K_CORE; Japan maps that part by its core table (as `traced`)
	let (u, kind) = match map_kind(segs_of(sc), pal) {
		(_, disc_trace::K_CORE) if jp() => jp_core(pal),
		x => x,
	};
	(kind != disc_trace::K_NONE).then_some(u)
}

/// USA: the `len` bytes at overlay address `va` (an address on the disc that runs) of a level overlay image
/// (`Level::sections[0]`: records of {load address, size, flags, entry} and `size` data bytes). The PAL readers keep their
/// fixed image bases.
pub fn ov_bytes(img: &[u8], va: usize, len: usize) -> Option<&[u8]> {
	let mut p = 0;
	while p + 16 <= img.len() {
		let w = |o: usize| u32::from_le_bytes(img[p + o..p + o + 4].try_into().unwrap()) as usize;
		let (load, size) = (w(0), w(4));
		if (load..load + size).contains(&va) {
			return img.get(p + 16 + va - load..)?.get(..len);
		}
		p += 16 + size;
	}
	None
}

/// Japan, a PAL address below the overlay part: mapped by the core table (disc_map_jp.rs `CORE`, from 0x100000). Below the
/// executable (the scratchpad 0x7000_0000 masks to 0, null, kernel RAM) nothing moves: returned as it is with `K_CORE`, as PAL /
/// USA do (`map_kind`), not logged as a hole (review J1 m2).
pub(super) fn jp_core(pal: u32) -> (u32, u8) {
	if (pal & 0x01ff_ffff) < 0x10_0000 {
		return (pal, disc_trace::K_CORE);
	}
	map_in(super::disc_map_jp::CORE, pal)
}

/// `pal` mapped in `segs` whatever its range (the Japan core table; `map_kind` for the overlay part).
pub(super) fn map_in(segs: &[super::disc_map::Seg], pal: u32) -> (u32, u8) {
	let a = pal & 0x01ff_ffff;
	let i = segs.partition_point(|s| s.lo <= a);
	if i == 0 || a >= segs[i - 1].hi {
		return (pal, disc_trace::K_NONE);
	}
	((pal & !0x01ff_ffff) | (a as i64 + segs[i - 1].d as i64) as u32, segs[i - 1].kind)
}

/// `pal` mapped in `segs` and the kind of segment it fell in (disc_trace.rs: 0..4 as in disc_map.rs, `K_CORE` below the
/// overlay part, `K_NONE` outside every segment).
pub(super) fn map_kind(segs: &[super::disc_map::Seg], pal: u32) -> (u32, u8) {
	let a = pal & 0x01ff_ffff;
	if !(0x15_ef00..0x200_0000).contains(&a) {
		return (pal, disc_trace::K_CORE);
	}
	let i = segs.partition_point(|s| s.lo <= a);
	if i == 0 || a >= segs[i - 1].hi {
		return (pal, disc_trace::K_NONE);
	}
	((pal & !0x01ff_ffff) | (a as i64 + segs[i - 1].d as i64) as u32, segs[i - 1].kind)
}

/// The PAL address of `a`, an address on the disc that runs (the inverse of `va`; for matching RAM pointers against PAL
/// constants in patterns). PAL returns it unchanged.
pub fn unva(a: u32) -> u32 {
	if !moved() {
		return a;
	}
	let x = a & 0x01ff_ffff;
	let core: &[super::disc_map::Seg] = if jp() { super::disc_map_jp::CORE } else { &[] };
	for s in segs_of(scope()).iter().chain(core) {
		let (lo, hi) = ((s.lo as i64 + s.d as i64) as u32, (s.hi as i64 + s.d as i64) as u32);
		if (lo..hi).contains(&x) {
			return (a & !0x01ff_ffff) | (x as i64 - s.d as i64) as u32;
		}
	}
	a
}

/// The table of the disc that runs: `pal` (PAL) or its USA twin (the generating script was not kept; tools/addr/twins.py verifies every twin).
#[inline]
pub fn pick<T: ?Sized>(pal: &'static T, usa_twin: &'static T) -> &'static T {
	if usa() { usa_twin } else { pal }
}

/// `pick` with the Japan twin too (J1F: `A_JP` written by scratch_jp/rc1/tools/gen_jp_twins.py, every address mapped by
/// disc_map_jp.rs in its row's level). A table without a JP twin keeps `pick` (PAL on Japan).
#[inline]
pub fn pick3<T: ?Sized>(pal: &'static T, usa_twin: &'static T, jp_twin: &'static T) -> &'static T {
	if usa() {
		usa_twin
	} else if jp() {
		jp_twin
	} else {
		pal
	}
}

/// A text id read from retail RAM (or the disc's text table) in the pack's PAL id space (Japan: text_ids_jp.rs `to_pal`).
#[inline]
pub fn tid_pal(id: u32) -> u32 {
	if jp() { super::text_ids_jp::to_pal(id) } else { id }
}

/// A PAL text id the PC writes into retail RAM, as the disc that runs numbers it (Japan: `to_jp`; a PAL id with no
/// Japanese twin stays as it is: the retail lookup then finds no string, as for any unknown id).
#[inline]
pub fn tid_disc(pal: u32) -> u32 {
	if jp() { super::text_ids_jp::to_jp(pal).unwrap_or(pal) } else { pal }
}

/// The hands of `set` on the disc that runs: PAL returns `set`; USA the same hands at their USA entry with the hash of
/// the USA code (disc_hands.rs: functions that exist with relocations only), the others left out (the retail code runs).
pub fn hands(set: &'static [ee_oracle::rec::Hand]) -> &'static [ee_oracle::rec::Hand] {
	if !moved() {
		return set;
	}
	// Japan: the same-code rows, then the rows of functions whose JP code changed but whose hook is right there (disc_hands_jp_changed.rs).
	let maps: &[&[(u32, u64, u32, u32, u64)]] = if jp() {
		&[super::disc_hands_jp::HANDS_JP, super::disc_hands_jp_changed::HANDS_JP_CHANGED]
	} else {
		&[super::disc_hands::HANDS]
	};
	let mut v = Vec::new();
	for h in set {
		for map in maps {
			let i = map.partition_point(|r| (r.0, r.1) < (h.entry, h.hash));
			for r in map[i..].iter().take_while(|r| r.0 == h.entry && r.1 == h.hash) {
				v.push(ee_oracle::rec::Hand { entry: r.2, end: r.3, hash: r.4, est: h.est, f: h.f });
			}
		}
	}
	Box::leak(v.into_boxed_slice())
}

/// Frame rate of the PSS movie at `lba` on the disc (MPEG sequence header frame_rate_code 3 = 25, 5 = 29.97, 4 = 30 fps).
/// PAL keeps 25 (the PAL game asks for its 25 fps movies only).
pub fn movie_fps(lba: u32) -> f32 {
	if !moved() {
		return 25.0;
	}
	use std::io::{Read, Seek, SeekFrom};
	let iso = std::env::var("ORACLE_ISO").unwrap_or_default();
	let rate = (|| {
		let mut f = std::fs::File::open(&iso).ok()?;
		f.seek(SeekFrom::Start(lba as u64 * 2048)).ok()?;
		let mut b = vec![0u8; 0x10000];
		f.read_exact(&mut b).ok()?;
		let i = b.windows(4).position(|w| w == [0, 0, 1, 0xb3])?;
		b.get(i + 7).map(|x| x & 15)
	})();
	match rate {
		Some(3) => 25.0,
		Some(4) => 30.0,
		Some(5) => 30000.0 / 1001.0,
		_ => 30000.0 / 1001.0,
	}
}

/// fmv_bridge::PLAYERS of the USA disc: the same 42-word PSS player per level overlay, frontbin and boot ELF, at its USA
/// address with the hash of its USA code words. Generated once from the vermap function map (tools/addr/vermap.py; the generating script was not kept); each PAL hash
/// was re-checked against the PAL disc first.
pub const PLAYERS_USA: [Player; 21] = [
	Player { level: 0, name: "veldin_tutorial", entry: 0x2edd28, end: 0x2eddd0, hash: 0x9c1c_6907_3511_5802 },
	Player { level: 1, name: "novalis", entry: 0x31a260, end: 0x31a308, hash: 0xd6a4_14ca_fc97_5bb0 },
	Player { level: 2, name: "aridia", entry: 0x2fc988, end: 0x2fca30, hash: 0x28e4_f49b_05b5_ec5a },
	Player { level: 3, name: "kerwan", entry: 0x2eda98, end: 0x2edb40, hash: 0xbcea_4992_0adf_213e },
	Player { level: 4, name: "eudora", entry: 0x2f1ac0, end: 0x2f1b68, hash: 0xae83_6498_412f_4b88 },
	Player { level: 5, name: "rilgar", entry: 0x32bdb0, end: 0x32be58, hash: 0x09fe_00c7_4821_0404 },
	Player { level: 6, name: "nebula_g34", entry: 0x3169f0, end: 0x316a98, hash: 0x62d8_f375_e849_6eb4 },
	Player { level: 7, name: "umbris", entry: 0x3299d8, end: 0x329a80, hash: 0xdf61_f79c_fd12_a1ae },
	Player { level: 8, name: "batalia", entry: 0x317368, end: 0x317410, hash: 0x172d_251e_2876_fff2 },
	Player { level: 9, name: "gaspar", entry: 0x315de8, end: 0x315e90, hash: 0xa5fb_39d3_7a81_5652 },
	Player { level: 10, name: "orxon", entry: 0x2f6fb8, end: 0x2f7060, hash: 0x8a92_80de_6590_c386 },
	Player { level: 11, name: "pokitaru", entry: 0x328fa0, end: 0x329048, hash: 0x2fcb_e50c_9dd6_b760 },
	Player { level: 12, name: "hoven", entry: 0x316d68, end: 0x316e10, hash: 0xbc6a_0e57_b632_1172 },
	Player { level: 13, name: "oltanis_orbit", entry: 0x318700, end: 0x3187a8, hash: 0xc076_2877_7335_2bf8 },
	Player { level: 14, name: "oltanis", entry: 0x317250, end: 0x3172f8, hash: 0x8cc4_381a_8b9d_7d6c },
	Player { level: 15, name: "quartu", entry: 0x2f9440, end: 0x2f94e8, hash: 0xa130_c48d_4abc_51e8 },
	Player { level: 16, name: "kalebo_iii", entry: 0x2f5ed8, end: 0x2f5f80, hash: 0xe3d1_09f9_c041_536e },
	Player { level: 17, name: "veldin_orbit", entry: 0x300f20, end: 0x300fc8, hash: 0x6171_b2e6_f4c2_9bc0 },
	Player { level: 18, name: "veldin_finale", entry: 0x307118, end: 0x3071c0, hash: 0xd8cc_1537_ce5a_559e },
	Player { level: FRONT, name: "frontbin", entry: 0x239d70, end: 0x239e18, hash: 0x356d_e756_ae3b_5214 },
	Player { level: BOOT, name: "boot", entry: 0x23a3b8, end: 0x23a460, hash: 0x00ae_5136_0805_9d46 },
];

/// The movie hooks of the USA players (as fmv_bridge's HOOKS for PAL).
pub static HOOKS_USA: [ee_oracle::rec::Hand; PLAYERS_USA.len()] = {
	const NONE: ee_oracle::rec::Hand = ee_oracle::rec::Hand { entry: 0, end: 0, hash: 0, est: 0, f: super::fmv_bridge::movie_call };
	let mut v = [NONE; PLAYERS_USA.len()];
	let mut i = 0;
	while i < PLAYERS_USA.len() {
		v[i] = ee_oracle::rec::Hand { entry: PLAYERS_USA[i].entry, end: PLAYERS_USA[i].end, hash: PLAYERS_USA[i].hash, est: 0, f: super::fmv_bridge::movie_call };
		i += 1;
	}
	v
};

#[cfg(test)]
pub(crate) mod tests {
	use super::*;

	std::thread_local! {
		/// USA for this test's thread only: the tests run in parallel, so they never flip the global `ee_oracle::ver` disc
		/// (two tests doing that raced: `usa_globals` once saw PAL values).
		pub(super) static FORCE_USA: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
		/// Japan for this test's thread only (same reason; [JP b19 N] test seam, no runtime path reads it).
		pub(super) static FORCE_JP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
	}

	/// Runs `f` with this thread on the Japan disc.
	pub(crate) fn as_jp<R>(f: impl FnOnce() -> R) -> R {
		struct Reset;
		impl Drop for Reset {
			fn drop(&mut self) {
				FORCE_JP.set(false);
			}
		}
		FORCE_JP.set(true);
		let _reset = Reset;
		f()
	}

	/// Runs `f` with this thread on the USA disc.
	pub(crate) fn as_usa<R>(f: impl FnOnce() -> R) -> R {
		struct Reset;
		impl Drop for Reset {
			fn drop(&mut self) {
				FORCE_USA.set(false);
			}
		}
		FORCE_USA.set(true);
		let _reset = Reset;
		f()
	}

	/// Japan's core mapping keeps addresses below the executable (scratchpad, null) as they are, without a hole (review J1 m2),
	/// and still moves the core data (+0x100 at the level word, NOTES_JP.md).
	#[test]
	fn jp_core_keeps_low_addresses_and_moves_core_data() {
		for a in [0u32, 0x7000_0000, 0x7000_3ff0, 0x8_0000, 0xf_fffc] {
			assert_eq!(jp_core(a), (a, disc_trace::K_CORE), "{a:#x}");
		}
		assert_eq!(jp_core(0x15ed84).0, 0x15ee84, "level word");
		assert_ne!(jp_core(0x100080).1, disc_trace::K_NONE);
	}

	/// The omni layer's cache is voided by a table build, not by the per-field `rescope` (G3 of the review).
	#[test]
	fn only_a_table_build_voids_the_omni_layer_cache() {
		let ram = vec![0u8; 32 << 20];
		let before = crate::omni::layer_epoch();
		rescope(&ram);
		rescope(&ram);
		assert_eq!(crate::omni::layer_epoch(), before, "a field's rescope must not void the cache");
		rebuilt(&ram);
		assert_eq!(crate::omni::layer_epoch(), before + 1, "a table build voids it once");
	}

	/// PAL values are the ones rac-rs always used.
	#[test]
	fn pal_unchanged() {
		assert!(!usa(), "the test process runs the PAL disc unless a test forces USA on its own thread");
		assert_eq!(field_dt().to_bits(), 0.02f32.to_bits());
		assert_eq!(field_dt2().to_bits(), 0.04f32.to_bits());
		assert_eq!(g(0x15f5e4), 0x15f5e4);
		assert_eq!(movie_fps(0), 25.0);
	}

	/// Every retail RAM range the achievement detector reads (trophies.rs `ADDRS`) is below the overlay part (0x15ef00): the map
	/// classes it K_CORE (the same on both discs) in every scope, and `va` returns it unchanged on USA.
	#[test]
	fn trophy_addresses_are_core() {
		as_usa(|| {
			for &(base, len) in crate::trophies::ADDRS.iter() {
				for a in [base, base + len.saturating_sub(1)] {
					assert!(a < 0x15_ef00, "{a:#x}");
					for sc in 0..=SCOPE_BOOT {
						assert_eq!(map_kind(segs_of(sc), a as u32), (a as u32, disc_trace::K_CORE), "{a:#x} scope {sc}");
					}
					assert_eq!(va(a), a, "{a:#x}");
				}
			}
		});
	}

	/// The USA globals of the front-end flow (vermap: +0x20 in every scope).
	#[test]
	fn usa_globals() {
		as_usa(|| {
			assert!(usa());
			assert_eq!((g(0x15f5e4), g(0x15f5a0), g(0x15f5b8), g(0x15f5a4)), (0x15f604, 0x15f5c0, 0x15f5d8, 0x15f5c4));
		});
		assert!(!usa());
	}

	/// The JP table of changed-code hands is sorted by (PAL entry, PAL hash) (`hands` searches it with `partition_point`) and holds
	/// one JP row per level for each of the shop's two hooks and the RYNO search (19 each).
	#[test]
	fn jp_changed_hands_sorted_and_complete() {
		let t = super::super::disc_hands_jp_changed::HANDS_JP_CHANGED;
		assert!(t.windows(2).all(|w| (w[0].0, w[0].1) < (w[1].0, w[1].1)), "sorted, one row per PAL hand");
		assert_eq!(t.len(), 57);
		// No PAL hand is in both JP tables (a same-code row and a changed-code row would install the hook twice).
		let same = super::super::disc_hands_jp::HANDS_JP;
		assert!(t.iter().all(|r| !same.iter().any(|s| (s.0, s.1) == (r.0, r.1))));
		assert!(t.iter().all(|r| r.3 > r.2 && r.2 >= 0x15_f000), "JP rows are overlay functions");
	}
}
