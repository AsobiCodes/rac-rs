//! [PC] (speed) Native fast path for the one-joint vertex loop of skinned_vertex_stream (Veldin finale f_1f7440 and
//! its binary twins on the other levels: +0x694 .. +0x928, 4 vertices per pass, 166 EE instructions, four CTC2 kicks
//! that each resume prog0 on VU0 for 28 pairs). About a third of the EE thread on character-heavy scenes.
//!
//! The recompiled loop head (recgen hook, matched by the loop's code words) calls `Cpu::skin_ff`. It runs whole
//! passes on local copies of the registers: the EE half is one statement per retail instruction with ee-core's
//! semantics (`skinff_ee.rs`, generated from the code words by scratch_slow/t37/skinff_ee.py), the VU half is the native
//! prog0 translation's own node chain for each resume (`skinff_vu.rs`, generated from vu0_prog0.rs by
//! skinff_gen.py). Same results, same instruction count, same VU0 counters as the compiled code + CTC2 + native prog0.
//!
//! It runs only where the outcome of every branch is known in advance:
//! - no poll can fire in a pass: no interrupt pending and icount + 166 <= due (the compiled blocks' poll test);
//! - native prog0 is the VU0 path (VU0AOT on, prog0 verified, no coverage / trace / profile) and VU0 is parked at a
//!   vi02 wait; vi01 != 0 (the first resume's vi01 waits fall through; later ones see vi01 = 1 from resume b);
//! - [PC] prog0 holds one copy of the vertex code per vertex group (counted by vi03, vi04, vi05, then the
//!   drain copy counted by vi11; waits vi02 / vi01: 0x418 / 0x2f0, 0x6a8 / 0x560, 0x1c8 / 0x0f0, 0x858 / 0x780). Each
//!   resume tests its group counter, then decrements it; a counter at 0 runs into the next group's copy (vi03 -> vi04
//!   -> vi05 -> drain), which skinff_vu.rs follows as a real branch, and the program end (E bit) marks the pass bad.
//!   So a pass starts only with 4 or more group counts left (`left`): the end then cannot come inside it, and the
//!   compiled code runs the last passes of a call (a bad pass would cost an undo and a redo of the whole call).
//!   Every other branch outcome the straight-line code assumes is tested at run time: a different one marks it bad.
//! - the sticky status bits (vi16 bits 6, 7) are set, so only each run's last flag result changes vi16 / vi17.
//! A wait-branch exit (QMFC2 sign, the EE waiting on VU0) and the loop end leave at a block boundary.
//!
//! Memory: loads and stores take Mem::fbuf's plain bytes (RAM, scratchpad, their mirrors, VU0 data memory), as the
//! compiled code's fast path does. Any other address (a hardware register) marks the run bad: every store of the call
//! is undone (log) and VU0 data memory restored, the registers were never written back, and the compiled code runs
//! that pass (the fast path redoes the good passes before it first).
//!
//! SKINFF=0 turns it off; SKINFF=diff predicts each pass (then undoes it), lets the compiled code run it and compares the
//! whole state at the next loop head (`SkinFf` counters, first differences on stderr). SKINFF=stats runs it as normal and
//! prints the counters (calls that ran, passes, bad runs, loop heads refused by `skin_ok`) to stderr at every power of two
//! of the loop-head count from 1024 on (build 99: is the fast path running, and how often).
//!
//! R&C2 (build 99): its boot ELF holds a twin of the loop (PAL 0x2e13e0, the same 166 words on USA v2.00): 157 of the
//! 166 words are R&C1's, the rest read the joint index from v0 (POR) instead of loading it per pass and count the passes
//! down in t8. Its VU0 prog0 is byte-identical to R&C1's (tools/rc2_stubs.py), so the VU half (`skinff_vu.rs`) serves
//! both. The EE half of each game is its own generated module (`skinff_ee.rs`, `skinff_ee_rc2.rs`: a stub where that
//! game's generator did not run); the runtime below is generic over `Loop` and picks the module by `ver::rc2()`.

#[path = "skinff_ee.rs"]
mod ee;
#[path = "skinff_ee_rc2.rs"]
mod ee2;
#[path = "skinff_vu.rs"]
mod vu;

use crate::cpu::Cpu;
use crate::vu0aot::{zs_masks, V, MODE_ON, REV4};
use ee_core::cpu::{sx32, HI64, SDL_MASK, SDR_MASK};
use std::arch::x86_64::*;

pub const MODE_OFF: u8 = 0;
pub const MODE_RUN: u8 = 1;
pub const MODE_DIFF: u8 = 2;

// [PC] prog0 holds one copy of the vertex code per vertex group (vi03, vi04, vi05 count the groups' vertices,
// vi11 the drain copy's); the loop head finds VU0 parked at one of the copies' vi02 waits (skinff_vu::VI02_WAITS).

/// Store log entry (b118 K1): the host pointer with the byte count in bits 56..63 (`log_tag`), the old bytes (only the
/// first `n` are written and read). One 8-byte store less per logged store than (pointer, count, zeroed old bytes).
type LogEnt = (usize, [u8; 16]);
const LOG_CAP: usize = 4096;
const LOG_PTR: usize = (1 << 56) - 1;
#[inline(always)]
fn log_tag(p: *mut u8, n: usize) -> usize {
    debug_assert!(p as usize <= LOG_PTR);
    p as usize | n << 56
}
/// The RAM and scratchpad sizes `St::at` relies on (constants, so the bound checks need no loads; `skin_ok` refuses
/// a call when the Mem vectors have other lengths).
const RAM_N: usize = ee_core::mem::RAM;
const SPR_N: usize = 0x4000;

pub struct SkinFf {
    pub mode: u8,
    /// No fast path before this icount (set after a bad pass, so the compiled code runs it).
    pub resume_at: u64,
    /// Fast-path calls that ran / passes / bad runs (undone).
    pub calls: u64,
    pub passes: u64,
    pub bad: u64,
    /// Loop heads the fast path did not take in run mode (off by `skin_ok` or `resume_at`), and SKINFF=stats / stats0 (print
    /// them; stats0 = with the fast path off). Stats mode only: time inside fast-path calls, and the compiled code's time per
    /// pass (head to head at the same pc, exactly one pass of instructions apart).
    pub refused: u64,
    pub stats: bool,
    run_ns: u64,
    comp_ns: u64,
    comp_passes: u64,
    last_head: Option<(u32, u64, std::time::Instant)>,
    /// Store log of the current call: (host pointer, bytes, old bytes); `nlog` entries are in use (fixed size: a run stops
    /// at a pass boundary when fewer than one pass of stores would still fit).
    log: Vec<LogEnt>,
    nlog: usize,
    /// VU0 data memory at the start of the current call.
    dsave: Vec<u8>,
    /// Differential mode: the prediction for the pass now running in the compiled code, passes compared, differing.
    pred: Option<Box<Pred>>,
    pub diff_runs: u64,
    pub diff_bad: u64,
    /// SKINFF_DUMP=dir (find-out tool, build 117): the whole input and output state of a few calls that ran, for the
    /// offline bench (`tests::bench_dumps`); calls `dump_at`, `dump_at + 7919`, ... until 24 files.
    dump_dir: Option<std::path::PathBuf>,
    dump_at: u64,
    dumped: u32,
    /// Build 117: run mode through the AVX2 copy of `skin_ff_mode`; B156: opt-in only (`use_avx2`), default = the generic loop (v0.6).
    pub avx2: bool,
}

/// B156 (#140, unplayable for players until SKINFF_AVX2=0; [I] VEX / legacy SSE mixing): SKINFF_AVX2=1 exactly + `avx2_copy_ok`.
fn use_avx2(value: Option<&str>) -> bool { value == Some("1") && avx2_copy_ok() }

/// b118 F (review RV117 m1): the CPU has EVERY feature `skin_ff_avx2` is compiled with (keep the two lists the same). A CPU or
/// hypervisor may report AVX2 but mask BMI2 / LZCNT: running the copy there would be undefined (an invalid opcode at best).
fn avx2_copy_ok() -> bool {
    std::is_x86_feature_detected!("avx")
        && std::is_x86_feature_detected!("avx2")
        && std::is_x86_feature_detected!("bmi1")
        && std::is_x86_feature_detected!("bmi2")
        && std::is_x86_feature_detected!("lzcnt")
        && std::is_x86_feature_detected!("popcnt")
        && std::is_x86_feature_detected!("sse4.1")
        && std::is_x86_feature_detected!("sse4.2")
        && std::is_x86_feature_detected!("ssse3")
}

impl Default for SkinFf {
    fn default() -> SkinFf {
        let mode = match std::env::var("SKINFF").as_deref() {
            Ok("0") | Ok("off") | Ok("stats0") => MODE_OFF,
            Ok("diff") => MODE_DIFF,
            _ => MODE_RUN,
        };
        SkinFf {
            mode,
            resume_at: 0,
            calls: 0,
            passes: 0,
            bad: 0,
            refused: 0,
            stats: matches!(std::env::var("SKINFF").as_deref(), Ok("stats") | Ok("stats0")),
            run_ns: 0,
            comp_ns: 0,
            comp_passes: 0,
            last_head: None,
            log: vec![(0, [0; 16]); LOG_CAP],
            nlog: 0,
            dsave: Vec::with_capacity(0x1000),
            pred: None,
            diff_runs: 0,
            diff_bad: 0,
            dump_dir: std::env::var_os("SKINFF_DUMP").map(std::path::PathBuf::from),
            dump_at: std::env::var("SKINFF_DUMP_AT").ok().and_then(|v| v.parse().ok()).unwrap_or(20000),
            dumped: 0,
            avx2: use_avx2(std::env::var("SKINFF_AVX2").ok().as_deref()),
        }
    }
}

struct Pred {
    pc: u32,
    icount: u64,
    r: [u128; 32],
    lo: u128,
    hi: u128,
    vf: [[u32; 4]; 32],
    vacc: [u32; 4],
    vi: [u32; 32],
    stats: [u64; 6],
    n_native: u64,
    d: Vec<u8>,
    /// Final bytes at every stored address.
    w: Vec<(usize, u8, [u8; 16])>,
}

/// The registers one game's loop touches (the generated `Regs`, whose inherent `load` / `store` these forward to).
pub trait LoopRegs {
    fn load(r: &[u128; 32]) -> Self;
    fn store(&self, r: &mut [u128; 32]);
}

/// One game's generated EE half: its pass constants and its five blocks.
pub trait Loop {
    type R: LoopRegs;
    const PASS_INSNS: u64;
    const PASS_STORES: usize;
    const LOOP_END: u32;
    /// The loop head's offset in the function (BLOCKS[0]).
    const HEAD: u32;
    fn b0(st: &mut St<Self::R>) -> (bool, u64, u32);
    fn b1(st: &mut St<Self::R>) -> (bool, u64, u32);
    fn b2(st: &mut St<Self::R>) -> (bool, u64, u32);
    fn b3(st: &mut St<Self::R>) -> (bool, u64, u32);
    fn b4(st: &mut St<Self::R>) -> (bool, u64, u32);
}

macro_rules! game_loop {
    ($t:ident, $m:ident) => {
        pub struct $t;
        impl LoopRegs for $m::Regs {
            #[inline(always)]
            fn load(r: &[u128; 32]) -> Self {
                $m::Regs::load(r)
            }
            #[inline(always)]
            fn store(&self, r: &mut [u128; 32]) {
                $m::Regs::store(self, r)
            }
        }
        impl Loop for $t {
            type R = $m::Regs;
            const PASS_INSNS: u64 = $m::PASS_INSNS;
            const PASS_STORES: usize = $m::PASS_STORES;
            const LOOP_END: u32 = $m::LOOP_END;
            const HEAD: u32 = $m::BLOCKS[0];
            #[inline(always)]
            fn b0(st: &mut St<Self::R>) -> (bool, u64, u32) {
                $m::block_0(st)
            }
            #[inline(always)]
            fn b1(st: &mut St<Self::R>) -> (bool, u64, u32) {
                $m::block_1(st)
            }
            #[inline(always)]
            fn b2(st: &mut St<Self::R>) -> (bool, u64, u32) {
                $m::block_2(st)
            }
            #[inline(always)]
            fn b3(st: &mut St<Self::R>) -> (bool, u64, u32) {
                $m::block_3(st)
            }
            #[inline(always)]
            fn b4(st: &mut St<Self::R>) -> (bool, u64, u32) {
                $m::block_4(st)
            }
        }
    };
}
game_loop!(Rc1, ee);
game_loop!(Rc2, ee2);

/// The loop's state while it runs natively (`R`: the game's loop registers; R&C1's by default, which its generated
/// module relies on; R&C2's module names `St<Regs>` itself).
#[repr(C, align(16))]
pub struct St<R = ee::Regs> {
    pub vf: [V; 32],
    pub e: R,
    pub lo: V,
    pub hi: V,
    pub vi: [u32; 32],
    pub acc: V,
    ram: *mut u8,
    /// The scratchpad's host pointer minus 0x7000_0000 (wrapping): `sprx + a` is the byte of scratchpad address `a`.
    sprx: *mut u8,
    dm: *mut u8,
    mem: *mut ee_core::mem::Mem,
    /// Store log (b118 K1c): the next free entry, the first entry, and the last cursor a pass may start at (one pass of
    /// stores still fits). A running cursor needs one register and no index arithmetic per logged store.
    logq: *mut LogEnt,
    log0: *mut LogEnt,
    loglim: *mut LogEnt,
    pub bad: bool,
    /// Resumes a (vi02 kick) and b (vi01 kick); the pc the last one parked at.
    na: u64,
    nb: u64,
    park: usize,
    /// prog0 instruction pairs the resumes ran.
    pairs: u64,
}

/// Any other address (scratchpad aliases, hardware registers, VU memory): Mem::fbuf's answer. A free function on the
/// pointer so `St` itself never escapes and can live in registers.
#[inline(always)]
fn at_slow(mem: *mut ee_core::mem::Mem, a: u32, n: usize) -> Option<*mut u8> {
    #[cfg(test)]
    tests::slow_note(a);
    unsafe { (*mem).fbuf(a, n).map(|b| b.as_mut_ptr()) }
}

/// The load of an address that is not plain RAM / scratchpad (`at_slow`): its `n` bytes (little-endian, zero above), or
/// None (the run is bad). Out of line and on plain arguments (b118 K1c), so the fast path neither merges an `Option`
/// nor lets `St` escape.
#[cold]
#[inline(never)]
fn rd_slow(mem: *mut ee_core::mem::Mem, a: u32, n: usize) -> Option<u128> {
    let p = at_slow(mem, a, n)?;
    let mut b = [0u8; 16];
    unsafe { std::ptr::copy_nonoverlapping(p as *const u8, b.as_mut_ptr(), n) };
    Some(u128::from_le_bytes(b))
}

/// The store of an address that is not plain RAM / scratchpad: the log entry at `logq` (old bytes, tag), then the `n`
/// low bytes of `v`; the next log cursor, or null (not memory: no store, the run is bad).
#[cold]
#[inline(never)]
fn wr_slow(mem: *mut ee_core::mem::Mem, a: u32, n: usize, v: u128, logq: *mut LogEnt) -> *mut LogEnt {
    let Some(p) = at_slow(mem, a, n) else { return std::ptr::null_mut() };
    unsafe {
        std::ptr::copy_nonoverlapping(p as *const u8, (*logq).1.as_mut_ptr(), n);
        (*logq).0 = log_tag(p, n);
        std::ptr::copy_nonoverlapping(v.to_le_bytes().as_ptr(), p, n);
        logq.add(1)
    }
}

impl<R> St<R> {
    /// The host pointer of `n` bytes at `a` when they are plain RAM or scratchpad, else None (the caller's cold path).
    #[inline(always)]
    fn plain(&self, a: u32, n: usize) -> Option<*mut u8> {
        // RAM and scratchpad alternate in the loop, so choose the base with a select (cmov) instead of two branches that
        // mispredict; only the rare other address (hardware registers) branches away. (A bound / base table by a >> 28
        // was tried: +25 %, St no longer fits in registers.) `sprx + a == spr + (a - 0x7000_0000)` for the scratchpad.
        let i = a as usize;
        let in_ram = i + n <= RAM_N;
        let in_spr = a.wrapping_sub(0x7000_0000) as usize + n <= SPR_N;
        if in_ram | in_spr {
            return Some((if in_ram { self.ram } else { self.sprx }).wrapping_add(i));
        }
        None
    }
    #[cold]
    #[inline(always)]
    fn rd_other(&mut self, a: u32, n: usize) -> u128 {
        let x = rd_slow(self.mem, a, n);
        self.bad |= x.is_none();
        x.unwrap_or(0)
    }
    #[cold]
    #[inline(always)]
    fn wr_other(&mut self, a: u32, n: usize, v: u128) {
        let q = wr_slow(self.mem, a, n, v, self.logq);
        self.bad |= q.is_null();
        self.logq = if q.is_null() { self.logq } else { q };
    }
    #[inline(always)]
    pub fn rd128(&mut self, a: u32) -> V {
        match self.plain(a, 16) {
            Some(p) => unsafe { _mm_loadu_si128(p as *const __m128i) },
            None => m(self.rd_other(a, 16)),
        }
    }
    #[inline(always)]
    pub fn rd64(&mut self, a: u32) -> u64 {
        match self.plain(a, 8) {
            Some(p) => unsafe { (p as *const u64).read_unaligned() },
            None => self.rd_other(a, 8) as u64,
        }
    }
    #[inline(always)]
    pub fn wr128(&mut self, a: u32, v: V) {
        match self.plain(a, 16) {
            Some(p) => unsafe {
                // The old bytes first (a read-modify-write's own load serves), then the entry.
                let old = _mm_loadu_si128(p as *const __m128i);
                let e = self.logq;
                (*e).0 = log_tag(p, 16);
                _mm_storeu_si128((*e).1.as_mut_ptr() as *mut __m128i, old);
                self.logq = e.add(1);
                _mm_storeu_si128(p as *mut __m128i, v);
            },
            None => self.wr_other(a, 16, u(v)),
        }
    }
    #[inline(always)]
    pub fn wr64(&mut self, a: u32, v: u64) {
        match self.plain(a, 8) {
            Some(p) => unsafe {
                let old = (p as *const u64).read_unaligned();
                let e = self.logq;
                (*e).0 = log_tag(p, 8);
                ((*e).1.as_mut_ptr() as *mut u64).write_unaligned(old);
                self.logq = e.add(1);
                (p as *mut u64).write_unaligned(v);
            },
            None => self.wr_other(a, 8, v as u128),
        }
    }
    #[inline(always)]
    pub fn wr32(&mut self, a: u32, v: u32) {
        match self.plain(a, 4) {
            Some(p) => unsafe {
                let old = (p as *const u32).read_unaligned();
                let e = self.logq;
                (*e).0 = log_tag(p, 4);
                ((*e).1.as_mut_ptr() as *mut u32).write_unaligned(old);
                self.logq = e.add(1);
                (p as *mut u32).write_unaligned(v);
            },
            None => self.wr_other(a, 4, v as u128),
        }
    }
    /// Log entries in use.
    #[inline(always)]
    fn nlog(&self) -> usize {
        unsafe { self.logq.offset_from(self.log0) as usize }
    }
    #[inline(always)]
    pub fn vget(&self, n: usize) -> V {
        self.vf[n]
    }
    /// QMTC2 / LQC2 (vf00 is constant: the emitter never targets it).
    #[inline(always)]
    pub fn vset(&mut self, n: usize, v: V) {
        self.vf[n] = v;
    }
    /// PMULTH (ee-core mmi2 sa 28): the eight signed halfword products; lo = [p0, p1, p4, p5], hi = [p2, p3, p6, p7], the
    /// result is [lo0, hi0, lo2, hi2].
    #[inline(always)]
    pub fn pmulth(&mut self, x: V, y: V) -> V {
        unsafe {
            let (pl, ph) = (_mm_mullo_epi16(x, y), _mm_mulhi_epi16(x, y));
            let (p0, p1) = (_mm_unpacklo_epi16(pl, ph), _mm_unpackhi_epi16(pl, ph));
            let (l, h) = (_mm_unpacklo_epi64(p0, p1), _mm_unpackhi_epi64(p0, p1));
            self.lo = l;
            self.hi = h;
            _mm_unpacklo_epi64(_mm_unpacklo_epi32(l, h), _mm_unpackhi_epi32(l, h))
        }
    }
    /// CTC2 zero, viN (N = 1, 2) with VU0 parked at the wait on viN: the resume (vu0_resume -> native prog0 run).
    #[inline(always)]
    pub fn ctc2(&mut self, n: usize) {
        if self.bad {
            return;
        }
        self.vi[n] = 0;
        // A wrong wait, a branch outcome other than the straight-line code's, or the program's end marks the pass bad
        // (undone; the compiled code runs it).
        let r = unsafe { vu::resume(self.park, n, &mut self.vf, self.dm, &mut self.vi, &mut self.acc) };
        if n == 2 {
            self.na += 1;
        } else {
            self.nb += 1;
        }
        if !r.ok {
            self.bad = true;
            return;
        }
        self.park = r.park;
        self.pairs += r.pairs;
        let (fu, fm) = (r.fu, r.fm);
        // vu0_prog0_run's epilogue (each resume has flag results); the sticky bits are already set.
        let (zl, sl) = zs_masks(fu, fm);
        self.vi[17] = REV4[zl as usize] | REV4[sl as usize] << 4;
        self.vi[16] = (self.vi[16] & !0xf) | (zl != 0) as u32 | ((sl != 0) as u32) << 1;
        self.vi[29] = 1 | (self.park as u32) << 16;
    }
}

#[inline(always)]
fn m(x: u128) -> __m128i {
    unsafe { std::mem::transmute(x) }
}
#[inline(always)]
fn u(x: __m128i) -> u128 {
    unsafe { std::mem::transmute(x) }
}
/// The low 64 bits of a vector register (a scalar read of a register that is also used as a vector).
#[inline(always)]
pub fn lo64v(v: V) -> u64 {
    unsafe { _mm_cvtsi128_si64(v) as u64 }
}
/// The low 64 bits replaced, the high 64 kept.
#[inline(always)]
pub fn setlo(v: V, x: u64) -> V {
    unsafe { _mm_castpd_si128(_mm_move_sd(_mm_castsi128_pd(v), _mm_castsi128_pd(_mm_cvtsi64_si128(x as i64)))) }
}
#[inline(always)]
pub fn zero() -> V {
    unsafe { _mm_setzero_si128() }
}
/// PCPYLD rs, rt: [rt.lo, rs.lo].
#[inline(always)]
pub fn pcpyld(a: V, b: V) -> V {
    unsafe { _mm_unpacklo_epi64(b, a) }
}
/// PCPYUD rs, rt: [rs.hi, rt.hi].
#[inline(always)]
pub fn pcpyud(a: V, b: V) -> V {
    unsafe { _mm_unpackhi_epi64(a, b) }
}
/// POR rs, rt (ee-core mmi3 sa 18; R&C2's loop copies its joint index with `por rd, v0, zero`).
#[inline(always)]
pub fn por(a: V, b: V) -> V {
    unsafe { _mm_or_si128(a, b) }
}
/// PEXTLB rs, rt: bytes rt[0], rs[0], rt[1], rs[1], ...
#[inline(always)]
pub fn pextlb(a: V, b: V) -> V {
    unsafe { _mm_unpacklo_epi8(b, a) }
}
/// PEXTUB rs, rt: bytes rt[8], rs[8], rt[9], rs[9], ...
#[inline(always)]
pub fn pextub(a: V, b: V) -> V {
    unsafe { _mm_unpackhi_epi8(b, a) }
}
/// PPACB rs, rt: the even bytes of rt, then the even bytes of rs.
#[inline(always)]
pub fn ppacb(a: V, b: V) -> V {
    unsafe {
        let k = _mm_set1_epi16(0xff);
        _mm_packus_epi16(_mm_and_si128(b, k), _mm_and_si128(a, k))
    }
}
/// PMFHL.SH: the eight words of lo / hi saturated to halfwords (ee-core `ssh`), in the order l0 l1 h0 h1 l2 l3 h2 h3.
#[inline(always)]
pub fn pmfhl_sh(l: V, h: V) -> V {
    unsafe { _mm_packs_epi32(_mm_unpacklo_epi64(l, h), _mm_unpackhi_epi64(l, h)) }
}
/// PEXTLH rs, rt: halfwords rt[0], rs[0], rt[1], rs[1], ...
#[inline(always)]
pub fn pextlh(a: V, b: V) -> V {
    unsafe { _mm_unpacklo_epi16(b, a) }
}
/// PEXTUH rs, rt: halfwords rt[4], rs[4], rt[5], rs[5], ...
#[inline(always)]
pub fn pextuh(a: V, b: V) -> V {
    unsafe { _mm_unpackhi_epi16(b, a) }
}
/// The even halfwords of x in the low 64 bits.
#[inline(always)]
fn even_h(x: __m128i) -> __m128i {
    unsafe { _mm_shuffle_epi32::<0x08>(_mm_shufflehi_epi16::<0x08>(_mm_shufflelo_epi16::<0x08>(x))) }
}
/// PPACH rs, rt: the even halfwords of rt, then the even halfwords of rs.
#[inline(always)]
pub fn ppach(a: V, b: V) -> V {
    unsafe { _mm_unpacklo_epi64(even_h(b), even_h(a)) }
}
/// PSRAH / PSLLW / PSRAW rd, rt, sa (ee-core mmi 55 / 60 / 63).
#[inline(always)]
pub fn psrah<const S: i32>(b: V) -> V {
    unsafe { _mm_srai_epi16::<S>(b) }
}
#[inline(always)]
pub fn psllw<const S: i32>(b: V) -> V {
    unsafe { _mm_slli_epi32::<S>(b) }
}
#[inline(always)]
pub fn psraw<const S: i32>(b: V) -> V {
    unsafe { _mm_srai_epi32::<S>(b) }
}

/// How a run ended: offset of the next pc in the function, icount, passes completed.
struct RunEnd {
    off: u32,
    icount: u64,
    passes: u64,
    blocks: u64,
}

/// Group counts still to run, from the group VU0 is parked in to the drain copy's (vi03 -> vi04 -> vi05 -> vi11):
/// each resume takes exactly one, and the program ends (E bit) at a resume that finds the drain counter at 0, so a
/// pass (four resumes) that starts with 4 or more left cannot reach the end.
#[inline(always)]
fn left(park: usize, vi: &[u32; 32]) -> u32 {
    let c = |n: usize| vi[n] & 0xffff;
    match park {
        0x418 => c(3) + c(4) + c(5) + c(11),
        0x6a8 => c(4) + c(5) + c(11),
        0x1c8 => c(5) + c(11),
        0x858 => c(11),
        _ => 0,
    }
}

impl Cpu {
    /// The recompiled loop head (`pc` = function + 0x694) offers the loop: true when passes ran natively (pc / npc
    /// then point to where the compiled code continues).
    pub fn skin_ff(&mut self, pc: u32) -> bool {
        if crate::ver::rc2() {
            self.skin_ff_g::<Rc2>(pc)
        } else {
            self.skin_ff_g::<Rc1>(pc)
        }
    }

    fn skin_ff_g<L: Loop>(&mut self, pc: u32) -> bool {
        if self.skinff.stats {
            return self.skin_ff_timed::<L>(pc);
        }
        if self.skinff.avx2 {
            // SAFETY: `avx2` is set only when the CPU has every feature `skin_ff_avx2` enables (`avx2_copy_ok`).
            return unsafe { self.skin_ff_avx2::<L>(pc) };
        }
        self.skin_ff_mode::<L>(pc)
    }

    /// `skin_ff_mode` compiled for AVX2 (build 117): the same operations in VEX encodings (three-operand forms, fewer
    /// register copies). Bit-exact: the float ops are the same single-precision instructions (vu0aot's asm or their VEX
    /// forms under the same MXCSR); no FMA (not enabled, and Rust never contracts a multiply-add).
    // The feature list must equal the one `avx2_copy_ok` detects.
    #[target_feature(enable = "avx,avx2,bmi1,bmi2,lzcnt,popcnt,sse4.1,sse4.2,ssse3")]
    unsafe fn skin_ff_avx2<L: Loop>(&mut self, pc: u32) -> bool {
        self.skin_ff_mode::<L>(pc)
    }

    /// SKINFF=stats / stats0: `skin_ff_mode` with its time, and the compiled code's time per pass measured head to head.
    #[inline(never)]
    fn skin_ff_timed<L: Loop>(&mut self, pc: u32) -> bool {
        let t0 = std::time::Instant::now();
        if let Some((p, ic, t)) = self.skinff.last_head {
            if p == pc && self.icount.wrapping_sub(ic) == L::PASS_INSNS {
                self.skinff.comp_ns += t0.duration_since(t).as_nanos() as u64;
                self.skinff.comp_passes += 1;
            }
        }
        let ran = self.skin_ff_mode::<L>(pc);
        let t1 = std::time::Instant::now();
        if ran {
            self.skinff.run_ns += t1.duration_since(t0).as_nanos() as u64;
        }
        self.skinff.last_head = Some((pc, self.icount, t1));
        ran
    }

    #[inline(always)]
    fn skin_ff_mode<L: Loop>(&mut self, pc: u32) -> bool {
        let mode = self.skinff.mode;
        if mode == MODE_OFF || self.icount < self.skinff.resume_at || !self.skin_ok::<L>() {
            if mode == MODE_DIFF {
                self.skin_diff_check(pc);
            } else {
                self.skinff.refused += 1;
                self.skin_stats_tick();
            }
            return false;
        }
        if mode == MODE_DIFF {
            self.skin_diff::<L>(pc);
            return false;
        }
        let dump = if self.skinff.dump_dir.is_some() { self.skin_dump_pre(pc) } else { None };
        let _chop = crate::fpu::ChopGuard::new();
        let mut st = self.skin_st::<L>();
        self.skin_begin();
        let (e, bad) = self.skin_run::<L>(&mut st, u64::MAX);
        if let Some(k) = bad {
            // Undo the whole call, then redo its good passes (deterministic: same state, same result).
            self.skin_undo();
            self.skinff.bad += 1;
            self.skinff.resume_at = self.icount + (k + 1) * L::PASS_INSNS;
            if k == 0 {
                return false;
            }
            return self.skin_redo::<L>(pc, k);
        }
        if e.blocks == 0 {
            return false;
        }
        self.skin_commit::<L>(&st, &e, pc);
        if let Some(d) = dump {
            self.skin_dump_post(d);
        }
        true
    }

    /// SKINFF_DUMP: the call's input state (registers, RAM, scratchpad, VU0 data memory) when this call is one to dump.
    #[cold]
    #[inline(never)]
    fn skin_dump_pre(&mut self, pc: u32) -> Option<Vec<u8>> {
        let s = &self.skinff;
        if s.dumped >= 24 || s.calls < s.dump_at || (s.calls - s.dump_at) % 7919 != 0 {
            return None;
        }
        let mut d = Vec::with_capacity(self.mem.ram.len() + 0x10000);
        d.extend_from_slice(b"SKD1");
        d.extend_from_slice(&[crate::ver::disc() as u8, 0, 0, 0]);
        d.extend_from_slice(&pc.to_le_bytes());
        d.extend_from_slice(&self.icount.to_le_bytes());
        d.extend_from_slice(&self.mem.due.to_le_bytes());
        self.skin_dump_regs(&mut d);
        for b in [&self.mem.ram, &self.mem.spr, &self.mem.vu0d] {
            d.extend_from_slice(&(b.len() as u32).to_le_bytes());
            d.extend_from_slice(b);
        }
        Some(d)
    }

    fn skin_dump_regs(&self, d: &mut Vec<u8>) {
        for x in self.r.iter().chain([&self.lo, &self.hi]) {
            d.extend_from_slice(&x.to_le_bytes());
        }
        for x in self.vf.iter().flatten().chain(self.vacc.iter()).chain(self.vi.iter()) {
            d.extend_from_slice(&x.to_le_bytes());
        }
        for x in self.vu0_stats.iter().chain([&self.vu0_aot.n_native]) {
            d.extend_from_slice(&x.to_le_bytes());
        }
    }

    /// SKINFF_DUMP: the output state (pc, npc, icount, registers, a hash of RAM + scratchpad + VU0 data memory), then
    /// the file `d_NN.bin`.
    #[cold]
    #[inline(never)]
    fn skin_dump_post(&mut self, mut d: Vec<u8>) {
        d.extend_from_slice(&self.pc.to_le_bytes());
        d.extend_from_slice(&self.npc.to_le_bytes());
        d.extend_from_slice(&self.icount.to_le_bytes());
        self.skin_dump_regs(&mut d);
        d.extend_from_slice(&mem_hash(&self.mem.ram, &self.mem.spr, &self.mem.vu0d).to_le_bytes());
        let k = self.skinff.dumped;
        self.skinff.dumped += 1;
        if let Some(dir) = &self.skinff.dump_dir {
            let _ = std::fs::create_dir_all(dir);
            let f = dir.join(format!("d_{k:02}.bin"));
            match std::fs::write(&f, &d) {
                Ok(()) => eprintln!("skinff dump {} (call {})", f.display(), self.skinff.calls),
                Err(e) => eprintln!("skinff dump {}: {e}", f.display()),
            }
        }
    }

    /// Redo after an undone bad run: the first `k` (good) passes. Out of line, so the hot `skin_ff` holds only one
    /// inlined copy of `skin_run`.
    #[inline(never)]
    fn skin_redo<L: Loop>(&mut self, pc: u32, k: u64) -> bool {
        let mut st = self.skin_st::<L>();
        self.skin_begin();
        let (e, bad) = self.skin_run_cold::<L>(&mut st, k);
        debug_assert!(bad.is_none());
        self.skin_commit::<L>(&st, &e, pc);
        true
    }

    /// The conditions that hold for the whole call (see the module comment); the per-pass ones are in `skin_run`.
    fn skin_ok<L: Loop>(&self) -> bool {
        let a = &self.vu0_aot;
        // A stub module (PASS_INSNS 1: that game's generator did not run) never runs: its blocks are empty.
        L::PASS_INSNS > 1
            && self.mem.ram.len() == RAM_N
            && self.mem.spr.len() == SPR_N
            && !self.mem.irq_dirty
            && a.mode == MODE_ON
            && a.checked
            && a.ok
            && !a.prog1
            && a.ok_gen == self.mem.vu0m_gen
            && !a.cov_on
            && !a.prof
            && self.vu0_trace.is_none()
            && self.vi[29] & 0xffff == 1
            && vu::VI02_WAITS.contains(&((self.vi[29] >> 16) as usize))
            && self.vi[16] & 0xc0 == 0xc0
            && self.vi[1] & 0xffff != 0
            && left((self.vi[29] >> 16) as usize, &self.vi) >= 4
            && self.icount + L::PASS_INSNS <= self.mem.due
    }

    #[inline(always)]
    fn skin_st<L: Loop>(&mut self) -> St<L::R> {
        let mem: *mut ee_core::mem::Mem = &mut self.core_mut().mem;
        let log0: *mut LogEnt = self.skinff.log.as_mut_ptr();
        St {
            vf: unsafe { std::mem::transmute(self.vf) },
            e: L::R::load(&self.r),
            lo: m(self.lo),
            hi: m(self.hi),
            vi: self.vi,
            acc: unsafe { crate::vu0aot::ldv(self.vacc.as_ptr()) },
            ram: self.mem.ram.as_mut_ptr(),
            sprx: self.mem.spr.as_mut_ptr().wrapping_sub(0x7000_0000),
            dm: self.mem.vu0d.as_mut_ptr(),
            mem,
            logq: log0,
            log0,
            loglim: log0.wrapping_add(LOG_CAP - L::PASS_STORES),
            bad: false,
            na: 0,
            nb: 0,
            park: (self.vi[29] >> 16) as usize,
            pairs: 0,
        }
    }

    fn skin_begin(&mut self) {
        self.skinff.nlog = 0;
        self.skinff.dsave.clear();
        self.skinff.dsave.extend_from_slice(&self.mem.vu0d);
    }

    fn skin_undo(&mut self) {
        for &(t, old) in self.skinff.log[..self.skinff.nlog].iter().rev() {
            unsafe { std::ptr::copy_nonoverlapping(old.as_ptr(), (t & LOG_PTR) as *mut u8, t >> 56) };
        }
        self.skinff.nlog = 0;
        self.mem.vu0d.copy_from_slice(&self.skinff.dsave);
    }

    /// Up to `max` passes. Returns the end and, when an access was not plain memory, the pass it happened in.
    #[inline(always)]
    fn skin_run<L: Loop>(&mut self, st: &mut St<L::R>, max: u64) -> (RunEnd, Option<u64>) {
        let due = self.mem.due;
        let mut e = RunEnd { off: L::HEAD, icount: self.icount, passes: 0, blocks: 0 };
        macro_rules! blk {
            ($f:path) => {{
                let (tk, n, tg) = $f(st);
                e.icount += n;
                e.blocks += 1;
                if st.bad {
                    self.skinff.nlog = st.nlog();
                    let k = e.passes;
                    return (e, Some(k));
                }
                (tk, tg)
            }};
        }
        while e.passes < max && e.icount + L::PASS_INSNS <= due
            && st.logq <= st.loglim
            && left(st.park, &st.vi) >= 4
        {
            let (tk, tg) = blk!(L::b0);
            if tk {
                e.off = tg;
                self.skinff.nlog = st.nlog();
                return (e, None);
            }
            let (tk, tg) = blk!(L::b1);
            if tk {
                e.off = tg;
                self.skinff.nlog = st.nlog();
                return (e, None);
            }
            let (tk, tg) = blk!(L::b2);
            if tk {
                e.off = tg;
                self.skinff.nlog = st.nlog();
                return (e, None);
            }
            let (tk, tg) = blk!(L::b3);
            if tk {
                e.off = tg;
                self.skinff.nlog = st.nlog();
                return (e, None);
            }
            let (tk, _) = blk!(L::b4);
            e.passes += 1;
            if !tk {
                // The loop's bne fell through: the code after it.
                e.off = L::LOOP_END;
                self.skinff.nlog = st.nlog();
                return (e, None);
            }
        }
        e.off = L::HEAD;
        self.skinff.nlog = st.nlog();
        (e, None)
    }

    /// The one out-of-line copy of `skin_run` (redo and diff mode).
    #[inline(never)]
    fn skin_run_cold<L: Loop>(&mut self, st: &mut St<L::R>, max: u64) -> (RunEnd, Option<u64>) {
        self.skin_run::<L>(st, max)
    }

    #[inline(always)]
    fn skin_commit<L: Loop>(&mut self, st: &St<L::R>, e: &RunEnd, pc: u32) {
        st.e.store(&mut self.r);
        self.lo = u(st.lo);
        self.hi = u(st.hi);
        self.vf = unsafe { std::mem::transmute(st.vf) };
        self.vi = st.vi;
        unsafe { crate::vu0aot::stv(self.vacc.as_mut_ptr(), st.acc) };
        self.icount = e.icount;
        let base = pc.wrapping_sub(L::HEAD);
        self.pc = base.wrapping_add(e.off);
        self.npc = self.pc.wrapping_add(4);
        let n = st.na + st.nb;
        if n > 0 {
            // Per resume: vu0_resume, vu0_exec_native, the park.
            self.vu0_stats[2] += n;
            self.vu0_stats[1] += n;
            self.vu0_stats[3] += st.pairs;
            self.vu0_stats[4] = st.park as u64;
            self.vu0_stats[5] = 1;
            self.vu0_aot.n_native += n;
        }
        self.skinff.calls += 1;
        self.skinff.passes += e.passes;
        self.skin_stats_tick();
    }

    /// SKINFF=stats: the counters at every power of two of the loop-head count (from 1024 on).
    #[inline(always)]
    fn skin_stats_tick(&self) {
        let s = &self.skinff;
        let k = s.calls + s.refused;
        if s.stats && k >= 1024 && k.is_power_of_two() {
            eprintln!(
                "skinff stats: {} calls ran ({} passes, {} bad), {} loop heads refused | fast path {:.0} ns/call {:.1} ns/pass | compiled {:.1} ns/pass over {} passes",
                s.calls,
                s.passes,
                s.bad,
                s.refused,
                s.run_ns as f64 / s.calls.max(1) as f64,
                s.run_ns as f64 / s.passes.max(1) as f64,
                s.comp_ns as f64 / s.comp_passes.max(1) as f64,
                s.comp_passes
            );
        }
    }

    /// Differential mode: compares the pending prediction (if any) with the state the compiled code reached.
    #[inline(never)]
    fn skin_diff_check(&mut self, pc: u32) {
        let Some(p) = self.skinff.pred.take() else { return };
        self.skinff.diff_runs += 1;
        let mut bad: Vec<String> = Vec::new();
        if p.pc != pc {
            bad.push(format!("pc {:08x} vs {:08x}", p.pc, pc));
        }
        if p.icount != self.icount {
            bad.push(format!("icount {} vs {}", p.icount, self.icount));
        }
        for i in 0..32 {
            if p.r[i] != self.r[i] {
                bad.push(format!("r{i} {:032x} vs {:032x}", p.r[i], self.r[i]));
            }
            if p.vf[i] != self.vf[i] {
                bad.push(format!("vf{i} {:08x?} vs {:08x?}", p.vf[i], self.vf[i]));
            }
            if p.vi[i] != self.vi[i] {
                bad.push(format!("vi{i} {:x} vs {:x}", p.vi[i], self.vi[i]));
            }
        }
        if p.lo != self.lo || p.hi != self.hi {
            bad.push("lo/hi".into());
        }
        if p.vacc != self.vacc {
            bad.push(format!("acc {:08x?} vs {:08x?}", p.vacc, self.vacc));
        }
        if p.stats != self.vu0_stats || p.n_native != self.vu0_aot.n_native {
            bad.push(format!("vu0 stats {:?}/{} vs {:?}/{}", p.stats, p.n_native, self.vu0_stats, self.vu0_aot.n_native));
        }
        if p.d[..] != self.mem.vu0d[..] {
            bad.push("vu0 data memory".into());
        }
        for &(q, n, v) in &p.w {
            let mut b = [0u8; 16];
            unsafe { std::ptr::copy_nonoverlapping(q as *const u8, b.as_mut_ptr(), n as usize) };
            if b != v {
                bad.push(format!("store at host {:#x}: {:02x?} vs {:02x?}", q, &v[..n as usize], &b[..n as usize]));
                break;
            }
        }
        if !bad.is_empty() {
            self.skinff.diff_bad += 1;
            if self.skinff.diff_bad <= 10 {
                eprintln!("skinff diff at {pc:08x}: {}", bad.join("; "));
            }
        }
        let k = self.skinff.diff_runs;
        if k.is_power_of_two() && k >= 1024 {
            eprintln!("skinff diff: {} passes compared, {} differ", k, self.skinff.diff_bad);
        }
    }

    /// Differential mode: checks the last prediction, predicts one pass (then undoes it) for the compiled code to run.
    #[inline(never)]
    fn skin_diff<L: Loop>(&mut self, pc: u32) {
        self.skin_diff_check(pc);
        let _chop = crate::fpu::ChopGuard::new();
        let mut st = self.skin_st::<L>();
        self.skin_begin();
        let (e, bad) = self.skin_run_cold::<L>(&mut st, 1);
        if bad.is_some() || e.passes != 1 || e.off != L::HEAD {
            self.skin_undo();
            return;
        }
        let save = (self.r, self.lo, self.hi, self.vf, self.vi, self.vacc, self.icount, self.pc, self.npc, self.vu0_stats, self.vu0_aot.n_native);
        self.skin_commit::<L>(&st, &e, pc);
        let w = self
            .skinff
            .log[..self.skinff.nlog]
            .iter()
            .map(|&(t, _)| {
                let (q, n) = (t & LOG_PTR, (t >> 56) as u8);
                let mut b = [0u8; 16];
                unsafe { std::ptr::copy_nonoverlapping(q as *const u8, b.as_mut_ptr(), n as usize) };
                (q, n, b)
            })
            .collect();
        let p = Pred {
            pc,
            icount: self.icount,
            r: self.r,
            lo: self.lo,
            hi: self.hi,
            vf: self.vf,
            vacc: self.vacc,
            vi: self.vi,
            stats: self.vu0_stats,
            n_native: self.vu0_aot.n_native,
            d: self.mem.vu0d.clone(),
            w,
        };
        self.skinff.pred = Some(Box::new(p));
        self.skin_undo();
        (self.r, self.lo, self.hi, self.vf, self.vi, self.vacc, self.icount, self.pc, self.npc, self.vu0_stats, self.vu0_aot.n_native) = save;
        self.skinff.calls -= 1;
        self.skinff.passes -= 1;
    }
}

/// FNV-1a over 8-byte words of RAM, scratchpad and VU0 data memory (SKINFF_DUMP and its bench).
fn mem_hash(ram: &[u8], spr: &[u8], dm: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in [ram, spr, dm] {
        for c in b.chunks(8) {
            let mut w = [0u8; 8];
            w[..c.len()].copy_from_slice(c);
            h = (h ^ u64::from_le_bytes(w)).wrapping_mul(0x100_0000_01b3);
        }
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Review b118 A m5: `skin_ok` needs `ram.len() == RAM_N` and `spr.len() == SPR_N`; they must hold for a fresh `Mem`.
    #[test]
    fn skin_ok_length_terms_hold_for_mem_new() { let m = crate::mem::Mem::new(); assert_eq!((m.ram.len(), m.spr.len()), (RAM_N, SPR_N)); }
    use ee_core::cpu::{h8, mapw, maph, ssh, uh8, uw4, w4, LO64};

    fn rnd(s: &mut u64) -> u128 {
        let mut x = 0u128;
        for _ in 0..2 {
            *s ^= *s << 13;
            *s ^= *s >> 7;
            *s ^= *s << 17;
            x = x << 64 | *s as u128;
        }
        x
    }

    /// SKINFF_PROF=file: a sampling thread reads the bench thread's RIP (SuspendThread / GetThreadContext) every
    /// ~100 us during the timing loops and writes "rva count" lines (build 117 profiling; Windows only).
    mod prof {
        use std::sync::atomic::{AtomicBool, Ordering};
        #[cfg(windows)]
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentThreadId() -> u32;
            fn OpenThread(a: u32, i: i32, id: u32) -> isize;
            fn SuspendThread(h: isize) -> u32;
            fn ResumeThread(h: isize) -> u32;
            fn GetThreadContext(h: isize, c: *mut u8) -> i32;
            fn GetModuleHandleW(n: *const u16) -> usize;
        }
        pub static ON: AtomicBool = AtomicBool::new(false);
        pub static DONE: AtomicBool = AtomicBool::new(false);
        #[cfg(windows)]
        #[repr(C, align(16))]
        struct Ctx([u8; 1232]);
        #[cfg(not(windows))]
        pub fn start() -> Option<std::thread::JoinHandle<()>> {
            None
        }
        #[cfg(windows)]
        pub fn start() -> Option<std::thread::JoinHandle<()>> {
            let f = std::env::var("SKINFF_PROF").ok()?;
            let tid = unsafe { GetCurrentThreadId() };
            Some(std::thread::spawn(move || {
                let h = unsafe { OpenThread(0x005a, 0, tid) };
                let base = unsafe { GetModuleHandleW(std::ptr::null()) };
                let mut hist = std::collections::HashMap::<usize, u64>::new();
                let mut c = Box::new(Ctx([0; 1232]));
                while !DONE.load(Ordering::Relaxed) {
                    if !ON.load(Ordering::Relaxed) {
                        std::thread::yield_now();
                        continue;
                    }
                    unsafe {
                        SuspendThread(h);
                        (c.0.as_mut_ptr().add(0x30) as *mut u32).write(0x0010_0001);
                        if GetThreadContext(h, c.0.as_mut_ptr()) != 0 {
                            let rip = (c.0.as_ptr().add(0xf8) as *const u64).read() as usize;
                            *hist.entry(rip.wrapping_sub(base)).or_default() += 1;
                        }
                        ResumeThread(h);
                    }
                    let t = std::time::Instant::now();
                    while t.elapsed().as_micros() < 100 {
                        std::hint::spin_loop();
                    }
                }
                let mut v: Vec<_> = hist.into_iter().collect();
                v.sort_by(|a, b| b.1.cmp(&a.1));
                let s: String = v.iter().map(|(a, n)| format!("{a:x} {n}
")).collect();
                std::fs::write(f, s).unwrap();
            }))
        }
    }
    pub static SLOW_N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    pub static SLOW_LAST: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    pub fn slow_note(a: u32) {
        SLOW_N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        SLOW_LAST.store(a, std::sync::atomic::Ordering::Relaxed);
    }

    /// The registers a dump holds (SKINFF_DUMP order).
    #[derive(PartialEq, Debug, Clone)]
    struct Regs0 {
        r: [u128; 32],
        lo: u128,
        hi: u128,
        vf: [[u32; 4]; 32],
        vacc: [u32; 4],
        vi: [u32; 32],
        stats: [u64; 6],
        nn: u64,
    }

    struct Rd<'a>(&'a [u8], usize);
    impl<'a> Rd<'a> {
        fn take(&mut self, n: usize) -> &'a [u8] {
            let s = &self.0[self.1..self.1 + n];
            self.1 += n;
            s
        }
        fn u32(&mut self) -> u32 {
            u32::from_le_bytes(self.take(4).try_into().unwrap())
        }
        fn u64(&mut self) -> u64 {
            u64::from_le_bytes(self.take(8).try_into().unwrap())
        }
        fn u128(&mut self) -> u128 {
            u128::from_le_bytes(self.take(16).try_into().unwrap())
        }
        fn regs(&mut self) -> Regs0 {
            let mut g = Regs0 { r: [0; 32], lo: 0, hi: 0, vf: [[0; 4]; 32], vacc: [0; 4], vi: [0; 32], stats: [0; 6], nn: 0 };
            for i in 0..32 {
                g.r[i] = self.u128();
            }
            g.lo = self.u128();
            g.hi = self.u128();
            for i in 0..128 {
                g.vf[i / 4][i % 4] = self.u32();
            }
            for i in 0..4 {
                g.vacc[i] = self.u32();
            }
            for i in 0..32 {
                g.vi[i] = self.u32();
            }
            for i in 0..6 {
                g.stats[i] = self.u64();
            }
            g.nn = self.u64();
            g
        }
    }

    fn set_regs(c: &mut Cpu, g: &Regs0) {
        (c.r, c.lo, c.hi, c.vf, c.vacc, c.vi, c.vu0_stats) = (g.r, g.lo, g.hi, g.vf, g.vacc, g.vi, g.stats);
        c.vu0_aot.n_native = g.nn;
    }
    fn get_regs(c: &Cpu) -> Regs0 {
        Regs0 { r: c.r, lo: c.lo, hi: c.hi, vf: c.vf, vacc: c.vacc, vi: c.vi, stats: c.vu0_stats, nn: c.vu0_aot.n_native }
    }

    /// Offline bench (build 117): SKINFF_BENCH = a folder of SKINFF_DUMP files. Each dumped call is replayed from its
    /// input state and checked against the dumped output (pc, npc, icount, registers, memory hash; then the undo must
    /// give back the input memory), then timed: (registers in + skin_ff + undo) minus (registers in + undo).
    /// `cargo test --release --lib skinff::tests::bench_dumps -- --ignored --nocapture` (SKINFF_BENCH_ITERS, default 20000).
    #[test]
    #[ignore]
    fn bench_dumps() {
        let Some(dir) = std::env::var_os("SKINFF_BENCH") else { return };
        let iters: u32 = std::env::var("SKINFF_BENCH_ITERS").ok().and_then(|v| v.parse().ok()).unwrap_or(20000);
        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.file_name().map_or(false, |n| n.to_string_lossy().starts_with("d_")))
            .collect();
        files.sort();
        assert!(!files.is_empty(), "no d_*.bin in {dir:?}");
        let prof_t = prof::start();
        let mut c = Cpu::new(crate::mem::Mem::new());
        let (mut all_ns, mut all_passes, mut all_calls) = (0f64, 0u64, 0u64);
        for f in &files {
            let b = std::fs::read(f).unwrap();
            let mut rd = Rd(&b, 0);
            assert_eq!(rd.take(4), b"SKD1");
            let disc = rd.take(4)[0];
            use crate::ver::Disc::{Jp, Pal, Rc2, Rc2Jp, Rc2Usa, Usa};
            crate::ver::set_disc([Pal, Usa, Rc2, Rc2Usa, Jp, Rc2Jp].get(disc as usize).copied().unwrap_or(Pal));
            let pc = rd.u32();
            let icount = rd.u64();
            let due = rd.u64();
            let gin = rd.regs();
            let n = rd.u32() as usize;
            c.mem.ram.copy_from_slice(rd.take(n));
            let n = rd.u32() as usize;
            c.mem.spr.copy_from_slice(rd.take(n));
            let n = rd.u32() as usize;
            c.mem.vu0d.copy_from_slice(rd.take(n));
            let (opc, onpc, oic) = (rd.u32(), rd.u32(), rd.u64());
            let gout = rd.regs();
            let ohash = rd.u64();
            let h0 = mem_hash(&c.mem.ram, &c.mem.spr, &c.mem.vu0d);
            c.mem.due = due;
            c.mem.irq_dirty = false;
            let gen = c.mem.vu0m_gen;
            let a = &mut c.vu0_aot;
            (a.mode, a.checked, a.ok, a.prog1, a.prog1b, a.ok_gen, a.cov_on, a.prof) = (MODE_ON, true, true, false, false, gen, false, false);
            c.skinff.mode = MODE_RUN;
            c.skinff.stats = false;
            c.skinff.dump_dir = None;
            // Check run.
            set_regs(&mut c, &gin);
            c.icount = icount;
            c.skinff.resume_at = 0;
            let p0 = c.skinff.passes;
            let s0 = SLOW_N.load(std::sync::atomic::Ordering::Relaxed);
            assert!(c.skin_ff(pc), "{f:?}: the fast path refused the call");
            let passes = c.skinff.passes - p0;
            let r32 = |i: usize| gin.r[i] as u32;
            eprintln!(
                "  regs r1 {:08x} r3 {:08x} r4 {:08x} r5 {:08x} r6 {:08x} r7 {:08x}; slow {} (last {:08x})",
                r32(1), r32(3), r32(4), r32(5), r32(6), r32(7),
                SLOW_N.load(std::sync::atomic::Ordering::Relaxed) - s0,
                SLOW_LAST.load(std::sync::atomic::Ordering::Relaxed)
            );
            // SKINFF_BENCH_NOCHECK=1 (b118 K1 ablation runs only): time a deliberately inexact variant.
            if std::env::var_os("SKINFF_BENCH_NOCHECK").is_none() {
                assert_eq!((c.pc, c.npc, c.icount), (opc, onpc, oic), "{f:?}: pc / npc / icount");
                assert_eq!(get_regs(&c), gout, "{f:?}: registers");
                assert_eq!(mem_hash(&c.mem.ram, &c.mem.spr, &c.mem.vu0d), ohash, "{f:?}: memory");
            }
            c.skin_undo();
            if std::env::var_os("SKINFF_BENCH_NOCHECK").is_none() {
                assert_eq!(mem_hash(&c.mem.ram, &c.mem.spr, &c.mem.vu0d), h0, "{f:?}: undo");
            }
            // Timing.
            prof::ON.store(true, std::sync::atomic::Ordering::Relaxed);
            let t = std::time::Instant::now();
            for _ in 0..iters {
                set_regs(&mut c, &gin);
                c.icount = icount;
                std::hint::black_box(c.skin_ff(std::hint::black_box(pc)));
                c.skin_undo();
            }
            let run = t.elapsed().as_nanos() as f64;
            prof::ON.store(false, std::sync::atomic::Ordering::Relaxed);

            // Rerun the call once so the log holds its stores, then the baseline loop (registers in + undo).
            set_regs(&mut c, &gin);
            c.icount = icount;
            c.skin_ff(pc);
            let t = std::time::Instant::now();
            for _ in 0..iters {
                set_regs(&mut c, std::hint::black_box(&gin));
                c.icount = icount;
                c.skin_undo();
            }
            let base = t.elapsed().as_nanos() as f64;
            c.skin_undo();
            let ns = (run - base) / iters as f64;
            eprintln!("{}: {passes} passes, {:.0} ns/call, {:.1} ns/pass (undo loop {:.0} ns)", f.file_name().unwrap().to_string_lossy(), ns, ns / passes as f64, base / iters as f64);
            all_ns += ns;
            all_passes += passes;
            all_calls += 1;
        }
        if let Some(j) = prof_t {
            prof::DONE.store(true, std::sync::atomic::Ordering::Relaxed);
            j.join().unwrap();
        }
        eprintln!("ALL: {} calls, {:.1} passes/call, {:.0} ns/call, {:.1} ns/pass", all_calls, all_passes as f64 / all_calls as f64, all_ns / all_calls as f64, all_ns / all_passes as f64);
    }

    /// The vector helpers against ee-core's scalar MMI definitions.
    #[test]
    fn mmi_helpers_match_ee_core() {
        let mut s = 0x9e37_79b9_7f4a_7c15u64;
        for k in 0..20000 {
            let (mut a, mut b) = (rnd(&mut s), rnd(&mut s));
            if k % 7 == 0 {
                a = mapw(a, 0, |x, _| x | 0x7fff_8000);
                b = mapw(b, 0, |x, _| x & 0x8000_7fff);
            }
            let (x, y) = (h8(a), h8(b));
            assert_eq!(u(pextlh(m(a), m(b))), uh8([y[0], x[0], y[1], x[1], y[2], x[2], y[3], x[3]]));
            assert_eq!(u(pextuh(m(a), m(b))), uh8([y[4], x[4], y[5], x[5], y[6], x[6], y[7], x[7]]));
            assert_eq!(u(ppach(m(a), m(b))), uh8([y[0], y[2], y[4], y[6], x[0], x[2], x[4], x[6]]));
            assert_eq!(u(pcpyld(m(a), m(b))), (b & LO64) | (a << 64));
            assert_eq!(u(pcpyud(m(a), m(b))), (a >> 64) | (b & HI64));
            assert_eq!(u(por(m(a), m(b))), a | b);
            assert_eq!(u(por(m(a), zero())), a);
            assert_eq!(u(setlo(m(a), b as u64)), (a & HI64) | (b as u64 as u128));
            assert_eq!(lo64v(m(a)), a as u64);
            let (xb, yb) = (a.to_le_bytes(), b.to_le_bytes());
            let mut r = [0u8; 16];
            for i in 0..8 {
                r[2 * i] = yb[i];
                r[2 * i + 1] = xb[i];
            }
            assert_eq!(u(pextlb(m(a), m(b))), u128::from_le_bytes(r));
            for i in 0..8 {
                r[2 * i] = yb[8 + i];
                r[2 * i + 1] = xb[8 + i];
            }
            assert_eq!(u(pextub(m(a), m(b))), u128::from_le_bytes(r));
            for i in 0..8 {
                r[i] = yb[2 * i];
                r[8 + i] = xb[2 * i];
            }
            assert_eq!(u(ppacb(m(a), m(b))), u128::from_le_bytes(r));
            assert_eq!(u(psrah::<5>(m(b))), maph(b, 0, |x, _| ((x as i16) >> 5) as u16));
            assert_eq!(u(psrah::<15>(m(b))), maph(b, 0, |x, _| ((x as i16) >> 15) as u16));
            assert_eq!(u(psllw::<7>(m(b))), mapw(b, 0, |x, _| x << 7));
            assert_eq!(u(psraw::<16>(m(b))), mapw(b, 0, |x, _| ((x as i32) >> 16) as u32));
            assert_eq!(u(psraw::<31>(m(b))), mapw(b, 0, |x, _| ((x as i32) >> 31) as u32));
            // PMULTH and PMFHL.SH (ee-core mmi2 sa 28, mmi 48 sa 4).
            let p = |i: usize| (x[i] as i16 as i32).wrapping_mul(y[i] as i16 as i32) as u32;
            let (l, h) = ([p(0), p(1), p(4), p(5)], [p(2), p(3), p(6), p(7)]);
            let mut st: St = unsafe { std::mem::zeroed() };
            assert_eq!(u(st.pmulth(m(a), m(b))), uw4([l[0], h[0], l[2], h[2]]));
            assert_eq!((u(st.lo), u(st.hi)), (uw4(l), uw4(h)));
            let (lo, hi) = (rnd(&mut s), rnd(&mut s));
            let (l, h) = (w4(lo), w4(hi));
            let c = |v: u32| ssh(v as i32);
            assert_eq!(u(pmfhl_sh(m(lo), m(hi))), uh8([c(l[0]), c(l[1]), c(h[0]), c(h[1]), c(l[2]), c(l[3]), c(h[2]), c(h[3])]));
            assert_eq!(u(pmfhl_sh(st.lo, st.hi)), {
                let (l, h) = (w4(u(st.lo)), w4(u(st.hi)));
                uh8([c(l[0]), c(l[1]), c(h[0]), c(h[1]), c(l[2]), c(l[3]), c(h[2]), c(h[3])])
            });
        }
    }

    /// itof4 / ftoi4 (vector) against the scalar definitions they replaced, under the same MXCSR as the fast path.
    /// Both games' generated loops (where not a stub: PASS_INSNS 1) have R&C1's shape, which `left` and the VU half rely on:
    /// 166 instructions, five blocks from +0x694, the end at +0x92c, the same store bound.
    #[test]
    fn generated_loops_have_the_known_shape() {
        for (insns, head, end, stores) in [
            (Rc1::PASS_INSNS, Rc1::HEAD, Rc1::LOOP_END, Rc1::PASS_STORES),
            (Rc2::PASS_INSNS, Rc2::HEAD, Rc2::LOOP_END, Rc2::PASS_STORES),
        ] {
            if insns == 1 {
                continue;
            }
            assert_eq!((insns, head, end), (166, 0x694, 0x92c));
            assert!(stores <= 16, "{stores}");
        }
    }

    /// b118 K1c: `St`'s memory helpers (bound table, scratchpad base, out-of-line other-address path, log cursor) against
    /// Mem::fbuf at the edges of RAM, scratchpad, the RAM mirrors, VU0 data memory and a hardware register; undo restores.
    #[test]
    fn st_memory_helpers_match_fbuf() {
        let mut c = Cpu::new(crate::mem::Mem::new());
        let (r, top) = (RAM_N as u32, [0u32, 0x1000_0000, 0x2000_0000, 0x3000_0000, 0x7000_0000, 0x8000_0000, 0xf000_0000]);
        for t in top {
            for o in [0u32, 1, 2, 8, 0x3ff0, 0x3ffc, 0x3ffe, 0x4000, r - 16, r - 9, r - 4, r, 0x0fff_fff0] {
                for n in [4usize, 8, 16] {
                    let a = t.wrapping_add(o);
                    let old = (a as usize + n <= RAM_N) || (a.wrapping_sub(0x7000_0000) as usize + n <= SPR_N);
                    let st = c.skin_st::<Rc2>();
                    let want = old.then(|| c.core_mut().mem.fbuf(a, n).unwrap().as_mut_ptr());
                    assert_eq!(st.plain(a, n), want, "{a:08x} {n}");
                }
            }
        }
        c.mem.ram.iter_mut().enumerate().for_each(|(i, b)| *b = (i * 7 + 3) as u8);
        let h0 = mem_hash(&c.mem.ram, &c.mem.spr, &c.mem.vu0d);
        c.skin_begin();
        let mut st = c.skin_st::<Rc2>();
        let addrs = [0u32, 8, r - 16, r - 8, r - 4, r - 2, 0x2000_0010, 0x3000_0020, 0x8000_0040, 0x7000_0000, 0x7000_3ff0, 0x7000_3ffc];
        for (k, &a) in addrs.iter().chain(&[0x7000_4000, 0x1100_4010, 0x1000_2000, 0x7000_3ff8]).enumerate() {
            for n in [4usize, 8, 16] {
                let v = 0x0123_4567_89ab_cdef_fedc_ba98_7654_3210u128.rotate_left(k as u32 * 8 + n as u32);
                let want = c.core_mut().mem.fbuf(a, n).is_some();
                st.bad = false;
                match n {
                    4 => st.wr32(a, v as u32),
                    8 => st.wr64(a, v as u64),
                    _ => st.wr128(a, m(v)),
                }
                assert_eq!(st.bad, !want, "{a:08x} {n}");
                if want {
                    let got = c.core_mut().mem.fbuf(a, n).unwrap().to_vec();
                    assert_eq!(got[..], v.to_le_bytes()[..n], "{a:08x} {n}");
                    assert!(n < 8 || st.rd64(a) == v as u64, "{a:08x} {n}");
                    assert!(n < 16 || u(st.rd128(a)) == v, "{a:08x}");
                    assert!(!st.bad);
                }
            }
        }
        assert!(st.nlog() > 0);
        c.skinff.nlog = st.nlog();
        c.skin_undo();
        assert_eq!(mem_hash(&c.mem.ram, &c.mem.spr, &c.mem.vu0d), h0);
    }

    /// b118 K1: skinff_gen.py moves each operand clamp out of the op and inside the lane broadcast
    /// (`op::<true>(bc::<k>(v))` -> `op::<false>(bc::<k>(clamp4(v)))`); exact because `clamp4` is lane-wise: checked for
    /// every lane on the special values (zeros, denormals, the largest finite, Inf, NaNs, sign bits) and random words.
    /// The op with the flag set equals the op on the clamped operand (`cl::<true>` is `clamp4`).
    #[test]
    fn clamp_inside_broadcast_is_exact() {
        use crate::vu0aot::{bc, clamp4, mul4};
        let sp: [u32; 20] = [
            0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff, 0x807f_ffff, 0x0080_0000, 0x3f80_0000, 0xbf80_0000, 0x7f7f_fffe,
            0x7f7f_ffff, 0xff7f_ffff, 0x7f80_0000, 0xff80_0000, 0x7f80_0001, 0x7fc0_0000, 0xffc0_0000, 0x7fff_ffff,
            0xffff_ffff, 0x4000_0000,
        ];
        let mut s = 0x1234_5678_9abc_def0u64;
        let mut words: Vec<u32> = Vec::new();
        for w in sp.windows(4) {
            words.extend_from_slice(w);
        }
        for i in 0..sp.len() {
            for j in 0..sp.len() {
                words.extend_from_slice(&[sp[i], sp[j], sp[(i + j) % 20], sp[(i * 7 + j) % 20]]);
            }
        }
        for _ in 0..100_000 {
            words.push(rnd(&mut s) as u32);
        }
        let _g = crate::fpu::ChopGuard::new();
        let ld = |c: &[u32]| unsafe { _mm_setr_epi32(c[0] as i32, c[1] as i32, c[2] as i32, c[3] as i32) };
        for c in words.chunks_exact(8) {
            let (v, w) = (ld(&c[..4]), ld(&c[4..]));
            macro_rules! lanes {
                ($($k:literal)*) => {$(
                    assert_eq!(u(bc::<$k>(clamp4(v))), u(clamp4(bc::<$k>(v))), "{c:08x?}");
                    assert_eq!(u(mul4::<true, true>(w, bc::<$k>(v))), u(mul4::<false, false>(clamp4(w), bc::<$k>(clamp4(v)))), "{c:08x?}");
                )*};
            }
            lanes!(0 1 2 3);
        }
    }

    #[test]
    fn itof_ftoi_match_scalar() {
        use crate::fpu::{cvt_w, cvtsi2ss_nc, fin, fout, mulss_nc};
        let _g = crate::fpu::ChopGuard::new();
        let mut s = 0x1234_5678_9abc_def1u64;
        let edge = [0u32, 1, 0x7f_ffff, 0x80_0000, 0x8000_0000, 0x8000_0001, 0x3f80_0000, 0x4e7f_ffff, 0x4e80_0000, 0x4e80_0001, 0x4efe_ffff,
            0x4eff_ffff, 0x4f00_0000, 0x4f00_0001, 0xcf00_0000, 0xcf00_0001, 0x7f7f_ffff, 0x7f80_0000, 0x7f80_0001, 0x7fc0_0000, 0xff80_0000,
            0xffff_ffff, 0xce80_0000, 0x7fff_ffff, 0x4d00_0000, 0x4cff_ffff, 0x4b80_0000, 0x4900_0000];
        let mut vals: Vec<u32> = edge.to_vec();
        for _ in 0..200000 {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            vals.push(s as u32);
            // exponents around the saturation boundary and small values
            vals.push(((s >> 40) as u32 & 0x80ff_ffff) | ((0x90 + (s >> 33) as u32 % 24) << 23 & 0x7f80_0000));
            vals.push((s >> 20) as u32 % 100000);
        }
        for c in vals.chunks(4) {
            if c.len() < 4 {
                break;
            }
            let v = unsafe { _mm_loadu_si128(c.as_ptr() as *const V) };
            let mut a = [0u32; 4];
            macro_rules! chk {
                ($k:literal, $sc_f:expr, $sc_i:expr) => {
                    unsafe { _mm_storeu_si128(a.as_mut_ptr() as *mut V, crate::vu0aot::ftoi4::<$k>(v)) };
                    for l in 0..4 {
                        assert_eq!(a[l], cvt_w(fout(mulss_nc(fin(c[l]), $sc_f))), "ftoi{} {:08x}", $k, c[l]);
                    }
                    unsafe { _mm_storeu_si128(a.as_mut_ptr() as *mut V, crate::vu0aot::itof4::<$k>(v)) };
                    for l in 0..4 {
                        assert_eq!(a[l], fout(mulss_nc(cvtsi2ss_nc(c[l] as i32), $sc_i)), "itof{} {:08x}", $k, c[l]);
                    }
                };
            }
            chk!(0, 1.0f32, 1.0f32);
            chk!(1, 16.0f32, 0.0625f32);
            chk!(2, 4096.0f32, 1.0f32 / 4096.0);
            chk!(3, 32768.0f32, 1.0f32 / 32768.0);
        }
    }

    /// b118 F (RV117 m1): `avx2_copy_ok` detects exactly the features `skin_ff_avx2` is compiled with.
    #[test]
    fn avx2_copy_detects_every_enabled_feature() {
        let src = include_str!("skinff.rs");
        let key = "#[target_feature(enable = \"";
        let at = src.find(key).expect("the AVX2 copy");
        let list = &src[at + key.len()..];
        let list = &list[..list.find('"').unwrap()];
        let det = &src[src.find("fn avx2_copy_ok() -> bool {").unwrap()..];
        let det = &det[..det.find("\n}\n").unwrap()];
        let want: Vec<&str> = list.split(',').collect();
        let got: Vec<&str> = det.split("is_x86_feature_detected!(\"").skip(1).map(|x| &x[..x.find('"').unwrap()]).collect();
        assert_eq!(want, got);
        assert!(!want.contains(&"fma"), "never FMA in PS2-exact maths");
        assert!([None, Some("0"), Some(""), Some("true"), Some("1 ")].into_iter().all(|v| !use_avx2(v)));
        assert_eq!(use_avx2(Some("1")), avx2_copy_ok());
        if avx2_copy_ok() {
            assert!(std::is_x86_feature_detected!("avx2") && std::is_x86_feature_detected!("bmi2"));
        }
    }
}
