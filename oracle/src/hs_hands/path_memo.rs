//! Speed hand path_spline_lengths (R&C1; Kerwan 0x264358, the same masked code on Novalis 0x28b4a8, Eudora 0x268a10, Oltanis
//! 0x27def8): a MEMO hand, written by hand (build 130 H), not generated.
//!
//! Why: after a death retail respawns every placed moby in one field; on Kerwan each of the ~248 cars runs its init, which
//! calls path_spline_lengths(f12, f13, a0 = the car's path cursor, a1 = debug flag, a2 = car) once. Each call walks the whole
//! SHARED point array (~215 segments x 20 hermite steps, ~2.1 M instructions) and writes the segment lengths into the points'
//! w lanes: the same work 248 times (373..437 ms on the black fade, b130 handoff_D).
//!
//! What: the first call per distinct input records what the call leaves behind; later calls with equal inputs replay the
//! record instead of the walk. Exactness by construction of the record:
//! - KEY (must be equal for a replay): the code of the whole call tree (golden masked hashes, then byte-equal to the record),
//!   sp, ra, a1 = 0 (debug draws off), f12, f13, the cursor's loop byte P+4 and point pointer Q = [P+0x10], Q's 16-byte
//!   header, all 16*n point bytes (w lanes included), the upper half of t0 (memset's `pcpyh` spreads it into v1), vf0, vi0,
//!   the VU0 control registers vi23..vi31, div_csr.
//! - Everything else that the call could read is VARIED: the record runs the retail call three times from the same entry
//!   state (events held off, time and every touched byte rolled back afterwards) with all other register lanes, the stack
//!   window below sp and a copy of the cursor struct filled with markers (run B = the bitwise complement of run A, run C a
//!   second random set; the cursor P sits at a different stack address in each run). Per 32-bit output lane (every
//!   register lane, the stack window, the cursor words, the point region) the three results classify each bit: equal in
//!   all runs = a constant of the key; else it must be a bit-for-bit copy of ONE input lane in all three runs (a saved
//!   register in a frame, a pass-through register, the cursor index P[0], the pointer P itself); anything else refuses the
//!   memo for that key (the call stays retail), as does a different instruction count between the runs.
//! - Replay = the rules applied to the current entry values (all read before any write), the recorded instruction count,
//!   return to ra. A replay is done only when no event (interrupt, DMA stop, field tick) is due within that count
//!   (`hs::due_within`); otherwise the call runs retail. The debug arm (a1 != 0) and every unexpected shape run retail.
//! `RAC_HS=0` (all built-in speed hands) or `RAC_HS_MEMO=0` (this one) = retail. `RAC_HS_MEMO_CHECK=1`: every replay is also
//! run as retail from a snapshot and compared over the whole RAM, the register file, the instruction count and the event times;
//! the retail result is kept and a mismatch is logged (proof runs).
//!
//! Build 131 H2:
//! - RETAIL = the COMPILED function: the hand returns false and the compiled prologue that called it runs its own body (build
//!   130 ran it through `hs::deopt` from the entry, which interprets every instruction of main itself, only the callees ran
//!   compiled: ~1/5 of the call's instructions at interpreter speed). The three record runs and the check mode's retail run
//!   go the same way (`run_call`: the hand steps aside once through `BYPASS`). Same code, same results, ~3x less time for a
//!   record (tour b130 item 7: the first Kerwan death's 13 records were most of its 150..225 ms).
//! - Cache: least recently used record dropped first, 64 records per thread; a thrash guard (review RV130 A1 m1): a record
//!   that has to drop a record used in the same field means more live keys than the cache holds, so no key is recorded for
//!   a cool-down (60 fields, doubled at each repeat up to 3840): those calls run retail instead of paying 3 record runs each.
//! - A replay is refused (retail) while any callee of the record has a real hand (a PC / mod hook installed after the record).
//!
//! Build 132 M: a record's runs 1 and 2 can run on two worker threads beside run 0 (`path_memo_par.rs`; build 133 M2: default
//! OFF, `RAC_HS_MEMO_PAR=1` = on: the workers interpret every cross-crate callee, no gain measured);
//! the thrash cool-down decays after quiet fields (`next_backoff`); `run_call` also stops at the host's quit and the vblank wait.
#![allow(clippy::needless_range_loop)]
use crate::cpu::Cpu;
use crate::hs::{self, Frame};
use crate::hs_reloc::{Reloc, RelocHand};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// The template length in bytes.
pub const LEN: u32 = 0x2a0;

/// Masked fields: the eight `jal` targets (debug draw 0xb0 / 0x134 / 0x1e0, tangent 0xcc / 0x188, index 0x150, hermite 0x1fc,
/// dist3 0x20c). mhash = the same fold as `Reloc::masked_hash` (computed from the four levels' overlay.elf, all equal).
const SPEC: &str = "reloc path_spline_lengths entry 0x264358 len 0x2a0
mhash 0x4665972c2c08ed4f
mask 0xb0 0x3ffffff
mask 0xcc 0x3ffffff
mask 0x134 0x3ffffff
mask 0x150 0x3ffffff
mask 0x188 0x3ffffff
mask 0x1e0 0x3ffffff
mask 0x1fc 0x3ffffff
mask 0x20c 0x3ffffff";

fn reloc() -> &'static Reloc {
    static R: std::sync::OnceLock<Reloc> = std::sync::OnceLock::new();
    R.get_or_init(|| Reloc::parse(SPEC).expect("path_memo reloc spec"))
}

pub static RELOC_HAND: RelocHand = RelocHand { name: "path_spline_lengths_memo", reloc, est: hs::EXACT, f: hand };

// ---------------- the call tree ----------------

/// A callee: its length and golden masked hash (`jal` words at `jals` masked to the opcode), equal on all four levels.
struct Body {
    len: u32,
    hash: u64,
    jals: &'static [u32],
}
const TANGENT: Body = Body { len: 0x1b8, hash: 0xe410_681e_1600_d91b, jals: &[0x44, 0x58, 0x6c, 0x84, 0xc0, 0xd0, 0xf8, 0x108, 0x11c, 0x12c, 0x140, 0x158, 0x174] };
const HERMITE: Body = Body { len: 0x10c, hash: 0xf86c_b0b9_399e_da2a, jals: &[0x6c, 0x80, 0x90, 0xa0, 0xb0, 0xc0, 0xd0] };
const INDEX: Body = Body { len: 0x50, hash: 0xa0b9_e9cf_88eb_7424, jals: &[] };
const POINT: Body = Body { len: 0x78, hash: 0x3798_ce23_cadf_fc00, jals: &[] };
const DIST3: Body = Body { len: 0x38, hash: 0x5dbf_bfc7_d590_61a9, jals: &[] };
const VSUB: Body = Body { len: 0x18, hash: 0xa450_0788_8206_42c9, jals: &[] };
const VSCALE: Body = Body { len: 0x18, hash: 0xcbf2_d873_f030_e55d, jals: &[] };
const VADD: Body = Body { len: 0x18, hash: 0x243a_b775_2ddd_350d, jals: &[] };
const LENGTH: Body = Body { len: 0x30, hash: 0x8d7d_3c7f_fd66_29df, jals: &[] };
const SCALELEN: Body = Body { len: 0x50, hash: 0xee34_454c_38ca_84cb, jals: &[] };
const MEMSET: Body = Body { len: 0xc0, hash: 0x65b0_c918_a0e1_f3bf, jals: &[] };
/// Main's non-debug calls (offset, callee) and the callees' own calls, in the order of their `jals`.
const MAIN_CALLS: [(u32, &Body); 5] = [(0xcc, &TANGENT), (0x150, &INDEX), (0x188, &TANGENT), (0x1fc, &HERMITE), (0x20c, &DIST3)];
const TANGENT_CALLS: [&Body; 13] = [&MEMSET, &POINT, &POINT, &POINT, &DIST3, &DIST3, &VSUB, &VSCALE, &VSUB, &VSCALE, &VADD, &LENGTH, &SCALELEN];
const HERMITE_CALLS: [&Body; 7] = [&VSCALE, &VSCALE, &VADD, &VSCALE, &VADD, &VSCALE, &VADD];

#[inline(always)]
fn rd32(c: &Cpu, a: u32) -> u32 {
    u32::from_le_bytes(c.mem.ram[a as usize..a as usize + 4].try_into().unwrap())
}
#[inline(always)]
fn wr32(c: &mut Cpu, a: u32, v: u32) {
    c.mem.ram[a as usize..a as usize + 4].copy_from_slice(&v.to_le_bytes());
}
const RAM: u32 = 32 << 20;

fn masked_hash(c: &Cpu, base: u32, b: &Body) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for i in 0..b.len / 4 {
        let mut w = rd32(c, base + 4 * i);
        if b.jals.contains(&(4 * i)) {
            w &= 0xfc00_0000;
        }
        h = (h ^ w as u64).wrapping_mul(0x100_0000_01b3);
    }
    h
}

/// The code ranges (address, length) of the whole non-debug call tree at `base`, when every body is the analysed one.
pub fn tree(c: &Cpu, base: u32) -> Option<Vec<(u32, u32)>> {
    let jt = |c: &Cpu, a: u32| -> Option<u32> {
        let w = rd32(c, a);
        let t = (w & 0x03ff_ffff) << 2;
        (w >> 26 == 3 && t >= 0x1000 && t < RAM).then_some(t)
    };
    let fits = |a: u32, b: &Body| a % 4 == 0 && a.checked_add(b.len).is_some_and(|e| e <= RAM);
    if !fits(base, &Body { len: LEN, hash: 0, jals: &[] }) || !reloc().matches(&c.mem, base) {
        return None;
    }
    let mut out = vec![(base, LEN)];
    let mut add = |out: &mut Vec<(u32, u32)>, a: u32, b: &Body| -> bool {
        if !fits(a, b) || masked_hash(c, a, b) != b.hash {
            return false;
        }
        if !out.contains(&(a, b.len)) {
            out.push((a, b.len));
        }
        true
    };
    for (off, b) in MAIN_CALLS {
        let t = jt(c, base + off)?;
        if !add(&mut out, t, b) {
            return None;
        }
        let calls: &[&Body] = if b.hash == TANGENT.hash { &TANGENT_CALLS } else if b.hash == HERMITE.hash { &HERMITE_CALLS } else { &[] };
        for (k, cb) in calls.iter().enumerate() {
            let tt = jt(c, t + b.jals[k])?;
            if !add(&mut out, tt, cb) {
                return None;
            }
        }
    }
    Some(out)
}

// ---------------- lanes ----------------

/// Register lanes (32 bits each): r 0..128, hi 128..132, lo 132..136, sa 136, f 137..169, facc 169, fcr31 170, vf 171..299,
/// vacc 299..303, vi 303..335, div_csr 335.
pub const NREG: usize = 336;
/// Stack window below sp (outputs and varied inputs).
pub const WIN: u32 = 0x400;
const NWIN: usize = (WIN / 4) as usize;
/// The cursor struct words P..P+0x14 (P[0] index, P+4 loop byte, P+0x10 point pointer).
const NSTRUCT: usize = 5;
const I_WIN: usize = NREG;
const I_STRUCT: usize = I_WIN + NWIN;
/// The pointer P itself (a0 lane 0) as an input.
const I_P: usize = I_STRUCT + NSTRUCT;
/// Number of input lanes; output lanes go on with the point region words from `I_P` (header 4 words + 4 per point).
pub const NIN: usize = I_P + 1;
const O_Q: usize = I_P;
/// Cursor copies of the record runs (below the window; the call's own frames reach sp - 0x200).
const SCRATCH: [u32; 3] = [0x500, 0x580, 0x600];
const LOW: u32 = 0x700;

pub fn rget(c: &Cpu, l: usize) -> u32 {
    match l {
        0..=127 => (c.r[l / 4] >> (32 * (l % 4))) as u32,
        128..=131 => (c.hi >> (32 * (l - 128))) as u32,
        132..=135 => (c.lo >> (32 * (l - 132))) as u32,
        136 => c.sa,
        137..=168 => c.f[l - 137],
        169 => c.facc,
        170 => c.fcr31,
        171..=298 => c.vf[(l - 171) / 4][(l - 171) % 4],
        299..=302 => c.vacc[l - 299],
        303..=334 => c.vi[l - 303],
        _ => c.div_csr,
    }
}
pub fn rset(c: &mut Cpu, l: usize, v: u32) {
    fn put(x: &mut u128, k: usize, v: u32) {
        *x = (*x & !(0xffff_ffffu128 << (32 * k))) | (v as u128) << (32 * k);
    }
    match l {
        0..=127 => put(&mut c.r[l / 4], l % 4, v),
        128..=131 => put(&mut c.hi, l - 128, v),
        132..=135 => put(&mut c.lo, l - 132, v),
        136 => c.sa = v,
        137..=168 => c.f[l - 137] = v,
        169 => c.facc = v,
        170 => c.fcr31 = v,
        171..=298 => c.vf[(l - 171) / 4][(l - 171) % 4] = v,
        299..=302 => c.vacc[l - 299] = v,
        303..=334 => c.vi[l - 303] = v,
        _ => c.div_csr = v,
    }
}
const fn rl(r: usize, k: usize) -> usize {
    r * 4 + k
}
const F0: usize = 137;
const VF0: usize = 171;
const VI0: usize = 303;
/// Bits of input lane `l` that keep their real value in the record runs (the key); the other bits get markers.
fn fixed_mask(l: usize) -> u32 {
    let key = matches!(l, 0..=3)
        || l == rl(4, 1)
        || l == rl(5, 0)
        || l == rl(5, 1)
        || l == rl(29, 0)
        || l == rl(29, 1)
        || l == rl(31, 0)
        || l == rl(31, 1)
        || l == rl(8, 2)
        || l == rl(8, 3)
        || l == F0 + 12
        || l == F0 + 13
        || (VF0..VF0 + 4).contains(&l)
        || l == VI0
        || (VI0 + 23..VI0 + 32).contains(&l)
        || l == NREG - 1
        || l == I_STRUCT + 4;
    if key {
        !0
    } else if l == I_STRUCT + 1 {
        0xff // the loop byte P+4 (lb); the other three bytes of that word are varied
    } else {
        0
    }
}

/// Address of memory lane `l` (window, struct or point region) for stack `s`, cursor `p`, points `q`.
#[inline(always)]
fn maddr(l: usize, s: u32, p: u32, q: u32) -> u32 {
    if l < I_STRUCT {
        s - WIN + 4 * (l - I_WIN) as u32
    } else if l < I_P {
        p + 4 * (l - I_STRUCT) as u32
    } else {
        q + 4 * (l - O_Q) as u32
    }
}

// ---------------- records ----------------

#[derive(Clone, Copy, Debug)]
pub struct Rule {
    pub out: u32,
    /// Input lane whose bits under `mask` are copied (`NONE`: constant).
    pub src: u32,
    pub mask: u32,
    pub det: u32,
    /// The source's bit 31 spread over the lane (the upper word of a sign-extended 32-bit load / result).
    pub sx: bool,
}
const NONE: u32 = u32::MAX;

#[derive(Clone)]
pub struct Rec {
    base: u32,
    sp: u32,
    q: u32,
    n: u32,
    /// (lane, value) of every fully or partly fixed register lane (`fixed_mask`).
    key_regs: Vec<(u16, u32)>,
    p4: u8,
    code: Vec<(u32, Vec<u8>)>,
    /// Q header + points as they were at the record (inputs).
    qbytes: Vec<u8>,
    pub delta: u64,
    pub rules: Vec<Rule>,
    /// The key refused a memo: calls with it run retail without a new record.
    refused: bool,
    /// Last use: the thread's use counter (least recently used is dropped first) and the field (`Mem::vblanks`).
    used: u64,
    field: u64,
}

/// Counters (one stats line, `hs::stats_line`).
pub static HITS: AtomicU64 = AtomicU64::new(0);
pub static RECORDS: AtomicU64 = AtomicU64::new(0);
pub static REFUSED: AtomicU64 = AtomicU64::new(0);
pub static RETAIL: AtomicU64 = AtomicU64::new(0);
pub static EVENT: AtomicU64 = AtomicU64::new(0);
pub static CHECK_OK: AtomicU64 = AtomicU64::new(0);
pub static CHECK_BAD: AtomicU64 = AtomicU64::new(0);
/// Thrash cool-downs started, misses run retail during one, replays refused for a hooked callee.
pub static THRASH: AtomicU64 = AtomicU64::new(0);
pub static COOL: AtomicU64 = AtomicU64::new(0);
pub static HOOKED: AtomicU64 = AtomicU64::new(0);

pub fn stats_line() -> String {
    format!(
        "hs memo path_spline_lengths: hits {} records {} refused {} retail {} event_due {} check_ok {} check_bad {} thrash {} cool {} hooked {} par {} par_back {}",
        HITS.load(Relaxed),
        RECORDS.load(Relaxed),
        REFUSED.load(Relaxed),
        RETAIL.load(Relaxed),
        EVENT.load(Relaxed),
        CHECK_OK.load(Relaxed),
        CHECK_BAD.load(Relaxed),
        THRASH.load(Relaxed),
        COOL.load(Relaxed),
        HOOKED.load(Relaxed),
        par::PAR_RUNS.load(Relaxed),
        par::PAR_BACK.load(Relaxed)
    )
}

/// Records kept (least recently used dropped first) and records per (base, q, n) before a path stops being recorded.
pub const MAX_RECS: usize = 64;
const MAX_PER_PATH: usize = 4;
/// Thrash cool-down in fields: the first one, and the most after doubling.
pub const COOL_MIN: u64 = 60;
pub const COOL_MAX: u64 = 3840;
/// A record or check run that has not returned after this many instructions is abandoned (the longest path, 4096 points, is
/// ~13 M).
const GUARD_INSNS: u64 = 64_000_000;

/// Per-thread use counter and thrash guard.
#[derive(Default)]
struct Guard {
    tick: u64,
    cool_until: u64,
    backoff: u64,
}

thread_local! {
    static CACHE: std::cell::RefCell<Vec<Rec>> = const { std::cell::RefCell::new(Vec::new()) };
    static GUARD: std::cell::RefCell<Guard> = std::cell::RefCell::new(Guard::default());
    /// (entry, sp) of the one call whose hand steps aside (`run_call`): the compiled function then runs its own body.
    static BYPASS: std::cell::Cell<Option<(u32, u32)>> = const { std::cell::Cell::new(None) };
}

/// Drops every record and the guard state (tests).
pub fn clear() {
    CACHE.with(|k| k.borrow_mut().clear());
    GUARD.with(|g| *g.borrow_mut() = Guard::default());
}

/// The next value of this thread's use counter.
fn next_tick() -> u64 {
    GUARD.with(|g| {
        let mut g = g.borrow_mut();
        g.tick += 1;
        g.tick
    })
}

/// True while a thrash cool-down runs at `field`.
fn cooling(field: u64) -> bool {
    GUARD.with(|g| g.borrow().cool_until > field)
}

/// Puts a new record into the cache (dropping the least recently used one when full) and returns its index. Dropping a record
/// used in this same field starts a thrash cool-down.
fn insert(mut rec: Rec, field: u64) -> usize {
    rec.used = next_tick();
    rec.field = field;
    CACHE.with(|k| {
        let mut k = k.borrow_mut();
        if k.len() >= MAX_RECS {
            let v = (0..k.len()).min_by_key(|&i| k[i].used).unwrap_or(0);
            if k[v].field == field {
                THRASH.fetch_add(1, Relaxed);
                GUARD.with(|g| {
                    let mut g = g.borrow_mut();
                    g.backoff = next_backoff(g.backoff, g.cool_until, field);
                    g.cool_until = field + g.backoff;
                });
            }
            k.remove(v);
        }
        k.push(rec);
        k.len() - 1
    })
}

/// The next thrash cool-down length: the last one halved once for each whole cool-down length of quiet fields since it ended
/// (build 132 M, review RV131 n1: it used to stay at the longest for the rest of the session), then doubled, kept within
/// `COOL_MIN..=COOL_MAX`.
pub fn next_backoff(prev: u64, prev_until: u64, field: u64) -> u64 {
    let (mut b, mut quiet) = (prev, field.saturating_sub(prev_until));
    while b >= COOL_MIN && quiet >= b {
        quiet -= b;
        b /= 2;
    }
    (b * 2).clamp(COOL_MIN, COOL_MAX)
}

/// A callee of the record has a real hand now (a PC / mod hook installed after the record): a replay would skip it.
fn callee_hooked(c: &Cpu, r: &Rec) -> bool {
    c.rec.as_ref().is_some_and(|t| r.code.iter().any(|(a, _)| *a != r.base && t.has_real_hand(*a)))
}

/// Runs the call at `base` (entry state in place) to its return as the COMPILED retail function: its hand steps aside once
/// (`BYPASS`), so main's own instructions run compiled too (`hs::run_from` from the entry interprets them). Without a table
/// (unit tests) the interpreter runs it. False: the call did not come back (a stop, or over `GUARD_INSNS`).
fn run_call(c: &mut Cpu, base: u32) -> bool {
    let fr = Frame::enter(c);
    let ic0 = c.icount;
    c.pc = base;
    c.npc = base.wrapping_add(4);
    c.mem.now = ic0;
    BYPASS.with(|b| b.set(Some((base, fr.sp))));
    c.step_rec();
    BYPASS.with(|b| b.set(None));
    while !fr.done(c) {
        // Build 132 M (review RV131 n2): also the host's quit (sets `stop`) and the vblank wait with no frame callback (the host
        // unwinds there, as `rec::call_dyn_frame` / `hs::run_from` stop), so a quit never waits for a whole guard's worth of steps.
        if c.stop.is_some() || c.icount.wrapping_sub(ic0) > GUARD_INSNS || (c.pc == c.vblank_pc && c.vblank_cb.is_none()) || c.quit_asked() {
            return false;
        }
        c.step_rec();
    }
    c.stop.is_none()
}

/// (records, refused) in this thread's cache (tests: the global counters are shared by parallel test threads).
pub fn cache_counts() -> (usize, usize) {
    CACHE.with(|k| {
        let k = k.borrow();
        (k.len(), k.iter().filter(|r| r.refused).count())
    })
}

fn env_flag(name: &str, default: bool) -> bool {
    std::env::var(name).map(|v| v != "0").unwrap_or(default)
}
fn memo_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| env_flag("RAC_HS_MEMO", true))
}
fn check_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("RAC_HS_MEMO_CHECK").is_ok_and(|v| v == "1"))
}

/// The call's shape, read at the entry: None = not a memo case (retail).
#[derive(Clone, Copy)]
struct Shape {
    base: u32,
    sp: u32,
    p: u32,
    q: u32,
    n: u32,
}

fn shape(c: &Cpu, base: u32) -> Option<Shape> {
    let sp = c.r[29] as u32;
    let p = c.r[4] as u32;
    if c.r[5] as u64 != 0 || (c.r[4] as u64) >> 32 != 0 || (c.r[29] as u64) >> 32 != 0 {
        return None; // debug draws, or a pointer that is not a plain 32-bit RAM address
    }
    if sp % 16 != 0 || sp < LOW + 0x1000 || sp > RAM || p % 4 != 0 || p >= RAM - 0x14 {
        return None;
    }
    let q = rd32(c, p + 0x10);
    if q % 16 != 0 || q >= RAM - 0x10 {
        return None;
    }
    let n = rd32(c, q);
    if !(2..=4096).contains(&n) || q + 0x10 + 16 * n > RAM {
        return None;
    }
    // The stack area, the cursor and the points must not overlap (each is rolled back / written as its own region).
    let (s0, s1) = (sp - LOW, sp);
    let disjoint = |a0: u32, a1: u32, b0: u32, b1: u32| a1 <= b0 || b1 <= a0;
    if !disjoint(s0, s1, p, p + 0x14) || !disjoint(s0, s1, q, q + 0x10 + 16 * n) || !disjoint(p, p + 0x14, q, q + 0x10 + 16 * n) {
        return None;
    }
    Some(Shape { base, sp, p, q, n })
}

fn nout(n: u32) -> usize {
    O_Q + 4 + 4 * n as usize
}

/// Current value of input lane `l` (registers, window, cursor words, the pointer P).
#[inline(always)]
fn input(c: &Cpu, l: usize, sh: &Shape) -> u32 {
    if l < NREG {
        rget(c, l)
    } else if l == I_P {
        sh.p
    } else {
        rd32(c, maddr(l, sh.sp, sh.p, sh.q))
    }
}

/// Current value of output lane `l`.
#[inline(always)]
fn output(c: &Cpu, l: usize, sh: &Shape) -> u32 {
    if l < NREG {
        rget(c, l)
    } else {
        rd32(c, maddr(l, sh.sp, sh.p, sh.q))
    }
}

fn set_output(c: &mut Cpu, l: usize, sh: &Shape, v: u32) {
    if l < NREG {
        rset(c, l, v)
    } else {
        wr32(c, maddr(l, sh.sp, sh.p, sh.q), v)
    }
}

fn key_matches(c: &Cpu, r: &Rec, sh: &Shape) -> bool {
    r.base == sh.base
        && r.sp == sh.sp
        && r.q == sh.q
        && r.n == sh.n
        && r.p4 == c.mem.ram[(sh.p + 4) as usize]
        && r.key_regs.iter().all(|&(l, v)| (rget(c, l as usize) & fixed_mask(l as usize)) == v)
        && r.code.iter().all(|(a, b)| c.mem.ram[*a as usize..*a as usize + b.len()] == b[..])
        && c.mem.ram[sh.q as usize..sh.q as usize + r.qbytes.len()] == r.qbytes[..]
}

/// The replay: every source read first, then every output written, the recorded count, the return.
fn apply(c: &mut Cpu, r: &Rec, sh: &Shape, fr: &Frame) {
    let vals: Vec<u32> = r
        .rules
        .iter()
        .map(|u| {
            if u.src == NONE {
                return u.det;
            }
            let v = input(c, u.src as usize, sh);
            let v = if u.sx { ((v as i32) >> 31) as u32 } else { v };
            (v & u.mask) | u.det
        })
        .collect();
    for (u, v) in r.rules.iter().zip(vals) {
        set_output(c, u.out as usize, sh, v);
    }
    c.icount += r.delta;
    hs::ret(c, fr);
}

/// The hand: replay a record, record a new key, or leave the call to the compiled function (false: the compiled prologue that
/// called the hand runs its own body, exactly as without the hand; nothing was changed before that answer).
fn hand(c: &mut Cpu) -> bool {
    if BYPASS.with(|b| b.take()) == Some((c.pc, c.r[29] as u32)) {
        return false; // a record or check run (`run_call`)
    }
    let base = c.pc;
    let retail = || {
        RETAIL.fetch_add(1, Relaxed);
        false
    };
    if !memo_on() {
        return retail();
    }
    let Some(sh) = shape(c, base) else { return retail() };
    let field = c.mem.vblanks;
    let found = CACHE.with(|k| k.borrow().iter().position(|r| key_matches(c, r, &sh)));
    let idx = match found {
        Some(i) => i,
        None => match record(c, &sh) {
            Some(i) => i,
            None => return retail(),
        },
    };
    // No cache borrow across a retail run: decide first.
    let tick = next_tick();
    let (refused, delta, hooked) = CACHE.with(|k| {
        let mut k = k.borrow_mut();
        let r = &mut k[idx];
        (r.used, r.field) = (tick, field);
        (r.refused, r.delta, callee_hooked(c, r))
    });
    if refused {
        return retail();
    }
    if hooked {
        HOOKED.fetch_add(1, Relaxed);
        return false;
    }
    if hs::due_within(c, delta) {
        EVENT.fetch_add(1, Relaxed);
        return false;
    }
    HITS.fetch_add(1, Relaxed);
    let fr = Frame::enter(c);
    if check_on() {
        let r = CACHE.with(|k| k.borrow()[idx].clone());
        check(c, &r, &sh, &fr);
    } else {
        CACHE.with(|k| apply(c, &k.borrow()[idx], &sh, &fr));
    }
    true
}

/// The event state a call must leave as retail does: VIF1 stop / field tick times, the poll limit, the interrupt mark, and the
/// pc / npc after the return.
fn events(c: &Cpu) -> (u64, u64, u64, u64, bool, u32, u32) {
    (c.mem.due, c.mem.tick, c.mem.limit, c.mem.dma_due, c.mem.irq_dirty, c.pc, c.npc)
}

/// RAC_HS_MEMO_CHECK=1: the replay and a retail (compiled) run of the same call from the same state, compared over the whole
/// RAM, the register file, the instruction count and `events`; the retail state is kept. `now`: the replay sets it to the
/// count (`hs::ret`, as every hand); compiled retail code moves it only at a hardware access (each passes its own count), so
/// the check asks only that neither is past its count.
fn check(c: &mut Cpu, r: &Rec, sh: &Shape, fr: &Frame) {
    hs::settle(c); // as `hand` (its `due_within`) before a replay: both sides start from the settled interrupt mark
    let (ram0, regs0, ic0) = (c.mem.ram.clone(), (0..NREG).map(|l| rget(c, l)).collect::<Vec<_>>(), c.icount);
    let (pc0, npc0, now0) = (c.pc, c.npc, c.mem.now);
    apply(c, r, sh, fr);
    let (ram1, regs1, ic1) = (c.mem.ram.clone(), (0..NREG).map(|l| rget(c, l)).collect::<Vec<_>>(), c.icount);
    let (ev1, now1) = (events(c), c.mem.now);
    c.mem.ram.copy_from_slice(&ram0);
    for (l, v) in regs0.iter().enumerate() {
        rset(c, l, *v);
    }
    (c.icount, c.pc, c.npc, c.mem.now) = (ic0, pc0, npc0, now0);
    let came_back = run_call(c, sh.base);
    // b133 M2 (review RV132 A n1): the retail run stopped for the host (its quit: the game ends; the vblank wait with no frame
    // callback: the host unwinds there), so there is nothing to compare: not counted as a mismatch
    if !came_back && c.quit.load(Relaxed) != 0 {
        return;
    }
    if !came_back && c.pc == c.vblank_pc && c.vblank_cb.is_none() {
        eprintln!("hs memo CHECK at {:#x}: the retail run stopped at the vblank wait (host unwind), not compared", sh.base);
        return;
    }
    let regs2: Vec<u32> = (0..NREG).map(|l| rget(c, l)).collect();
    let bad_reg = (0..NREG).find(|&l| regs1[l] != regs2[l]);
    let bad_ram = c.mem.ram.iter().zip(&ram1).position(|(a, b)| a != b);
    let bad_ev = events(c) != ev1 || now1 > ic1 || c.mem.now > c.icount;
    if came_back && bad_reg.is_none() && bad_ram.is_none() && ic1 == c.icount && !bad_ev {
        CHECK_OK.fetch_add(1, Relaxed);
    } else {
        let k = CHECK_BAD.fetch_add(1, Relaxed);
        if k < 8 {
            eprintln!(
                "hs memo CHECK MISMATCH at {:#x} (sp {:#x} p {:#x}): returned {} reg lane {:?} ram byte {:?} icount replay {} retail {} events replay {:x?} retail {:x?}",
                sh.base,
                sh.sp,
                sh.p,
                came_back,
                bad_reg,
                bad_ram.map(|a| format!("{a:#x}")),
                ic1 - ic0,
                c.icount.wrapping_sub(ic0),
                ev1,
                events(c)
            );
        }
    }
    if (CHECK_OK.load(Relaxed) + CHECK_BAD.load(Relaxed)) % 64 == 0 {
        eprintln!("{}", stats_line());
    }
}

// ---------------- recording ----------------

/// Deterministic marker values (xorshift).
struct Xs(u64);
impl Xs {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as u32
    }
}

/// One record run's values: inputs (as set) and outputs (as left), plus its instruction count.
struct Run {
    inp: Vec<u32>,
    out: Vec<u32>,
    delta: u64,
}

/// Records the call at the current entry state (state unchanged afterwards). Returns the cache index of the new record
/// (refused keys get a refused record), None when this call cannot be recorded now (retail).
fn record(c: &mut Cpu, sh: &Shape) -> Option<usize> {
    let field = c.mem.vblanks;
    if cooling(field) {
        COOL.fetch_add(1, Relaxed);
        return None;
    }
    let same_path = CACHE.with(|k| k.borrow().iter().filter(|r| r.base == sh.base && r.q == sh.q && r.n == sh.n).count());
    if same_path >= MAX_PER_PATH {
        return None;
    }
    let code = tree(c, sh.base)?;
    // A real hand on a callee (PC / mod hook): the record runs would call it and replays would skip it. `has_real_hand`: the
    // profile mode's (ORACLE_FNPROF) hand bits on every compiled entry are no hooks.
    if code.iter().any(|&(a, _)| c.rec.as_ref().is_some_and(|t| a != sh.base && t.has_real_hand(a))) {
        return None;
    }
    hs::settle(c);
    if c.mem.irq_dirty || c.stop.is_some() {
        return None;
    }
    // Build 132 M: runs 1 and 2 on two worker threads while run 0 runs here (`par`); serial when that path is off or unusable.
    let runs: Vec<Run> = match par::runs(c, sh, &code) {
        Some(r) => r?,
        None => (0..3).map(|x| run_once(c, sh, x)).collect::<Option<_>>()?,
    };
    let qlen = 0x10 + 16 * sh.n as usize;
    let mut rec = Rec {
        base: sh.base,
        sp: sh.sp,
        q: sh.q,
        n: sh.n,
        key_regs: (0..NREG).filter(|&l| fixed_mask(l) != 0).map(|l| (l as u16, rget(c, l) & fixed_mask(l))).collect(),
        p4: c.mem.ram[(sh.p + 4) as usize],
        code: code.iter().map(|&(a, n)| (a, c.mem.ram[a as usize..(a + n) as usize].to_vec())).collect(),
        qbytes: c.mem.ram[sh.q as usize..sh.q as usize + qlen].to_vec(),
        delta: runs[0].delta,
        rules: Vec::new(),
        refused: false,
        used: 0,
        field: 0,
    };
    let q_real: Vec<u32> = (0..4 + 4 * sh.n as usize).map(|j| rd32(c, sh.q + 4 * j as u32)).collect();
    match classify(&runs, &q_real) {
        Ok(rules) if runs.iter().all(|r| r.delta == runs[0].delta) => {
            RECORDS.fetch_add(1, Relaxed);
            eprintln!(
                "hs memo path_spline_lengths: recorded {:#x} sp {:#x} points {:#x} n {} insns {} rules {}",
                sh.base,
                sh.sp,
                sh.q,
                sh.n,
                runs[0].delta,
                rules.len()
            );
            rec.rules = rules;
        }
        e => {
            REFUSED.fetch_add(1, Relaxed);
            let why = match e {
                Err(o) => format!("output lane {o} = {:#x} / {:#x} / {:#x}", runs[0].out[o], runs[1].out[o], runs[2].out[o]),
                Ok(_) => format!("instruction counts {} / {} / {}", runs[0].delta, runs[1].delta, runs[2].delta),
            };
            eprintln!("hs memo path_spline_lengths: refused {:#x} points {:#x} n {} ({why})", sh.base, sh.q, sh.n);
            rec.refused = true;
        }
    }
    Some(insert(rec, field))
}

/// The input lanes of record run `x` (0 = markers A, 1 = complement of A, 2 = markers C) at the current entry state (real values
/// under `fixed_mask`, markers elsewhere; a0 and `I_P` = the cursor copy of this run), and that copy's address.
fn run_inputs(c: &Cpu, sh: &Shape, x: usize) -> (Vec<u32>, u32) {
    let (s, p) = (sh.sp, sh.p);
    let px = s - SCRATCH[x];
    let mut xs = Xs(if x == 2 { 0x9e37_79b9_7f4a_7c15 } else { 0x2545_f491_4f6c_dd1d });
    let mut inp = vec![0u32; NIN];
    for l in 0..I_P {
        let real = if l < NREG { rget(c, l) } else if l < I_STRUCT { rd32(c, maddr(l, s, p, sh.q)) } else { rd32(c, p + 4 * (l - I_STRUCT) as u32) };
        let m = xs.next();
        let m = if x == 1 { !m } else { m };
        let fm = fixed_mask(l);
        inp[l] = (real & fm) | (m & !fm);
    }
    inp[I_P] = px;
    inp[rl(4, 0)] = px; // a0 = the cursor copy of this run
    (inp, px)
}

/// Writes the input lanes of a record run into `c` (registers, the stack window, the cursor copy at `px`).
fn put_inputs(c: &mut Cpu, sh: &Shape, inp: &[u32], px: u32) {
    for l in 0..I_P {
        if l < NREG {
            rset(c, l, inp[l]);
        } else {
            wr32(c, maddr(l, sh.sp, px, sh.q), inp[l]);
        }
    }
}

/// Record run `x` (0 = markers A, 1 = complement of A, 2 = markers C) from the current entry state; everything is rolled back.
fn run_once(c: &mut Cpu, sh: &Shape, x: usize) -> Option<Run> {
    let s = sh.sp;
    let regs0: Vec<u32> = (0..NREG).map(|l| rget(c, l)).collect();
    let (ic0, pc0, npc0, now0, due0, ring0, ri0) = (c.icount, c.pc, c.npc, c.mem.now, c.mem.due, c.ring, c.ri);
    let lo = (s - LOW) as usize;
    let stack0 = c.mem.ram[lo..s as usize].to_vec();
    let qlen = 0x10 + 16 * sh.n as usize;
    let q0 = c.mem.ram[sh.q as usize..sh.q as usize + qlen].to_vec();
    let (inp, px) = run_inputs(c, sh, x);
    let shx = Shape { p: px, ..*sh };
    put_inputs(c, sh, &inp, px);
    c.mem.set_due(u64::MAX);
    let ok = run_call(c, sh.base);
    let delta = c.icount.wrapping_sub(ic0);
    let out: Vec<u32> = (0..nout(sh.n)).map(|l| output(c, l, &shx)).collect();
    // roll back
    c.stop = None;
    for (l, v) in regs0.iter().enumerate() {
        rset(c, l, *v);
    }
    c.mem.ram[lo..s as usize].copy_from_slice(&stack0);
    c.mem.ram[sh.q as usize..sh.q as usize + qlen].copy_from_slice(&q0);
    c.mem.set_due(due0);
    (c.icount, c.pc, c.npc, c.mem.now, c.ring, c.ri) = (ic0, pc0, npc0, now0, ring0, ri0);
    ok.then_some(Run { inp, out, delta })
}

/// Per output lane: identity (no rule), a constant, or a masked copy of one input lane; None = some bits are explained by
/// neither (the key cannot be memoised). `q_real` = the point region's words before the call (the outputs `O_Q..`).
fn classify(runs: &[Run], q_real: &[u32]) -> Result<Vec<Rule>, usize> {
    let mut rules = Vec::new();
    let nout = runs[0].out.len();
    for o in 0..nout {
        let ov = [runs[0].out[o], runs[1].out[o], runs[2].out[o]];
        let own = |x: usize| if o < O_Q { runs[x].inp[o] } else { q_real[o - O_Q] };
        if (0..3).all(|x| ov[x] == own(x)) {
            continue;
        }
        let det = !(ov[0] ^ ov[1]) & !(ov[0] ^ ov[2]);
        let var = !det;
        if var == 0 {
            rules.push(Rule { out: o as u32, src: NONE, mask: 0, det: ov[0], sx: false });
            continue;
        }
        let fits = |s: usize| {
            let full = (0..3).all(|x| ov[x] == runs[x].inp[s]);
            if s == I_P || s == rl(4, 0) {
                return full.then_some(!0u32); // the pointer P (= a0 lane 0): only a whole copy (its runs share bits)
            }
            (0..3).all(|x| (ov[x] ^ runs[x].inp[s]) & var == 0).then_some(if full { !0 } else { var })
        };
        let first = if o < O_Q { o } else { I_P };
        let src = std::iter::once(first).chain(0..NIN).find_map(|s| fits(s).map(|m| (s, m)));
        if let Some((s, m)) = src {
            rules.push(Rule { out: o as u32, src: s as u32, mask: m, det: ov[0] & !m, sx: false });
            continue;
        }
        // The upper word of a GPR's low doubleword as the sign of the word below it: only from that word's own source.
        let below = (o < 128 && o % 4 == 1).then(|| match rules.iter().find(|r| r.out as usize == o - 1) {
            Some(r) if r.src != NONE && r.mask == !0 && !r.sx => Some(r.src as usize),
            Some(_) => None,
            None => Some(o - 1),
        });
        let sxt = |v: u32| ((v as i32) >> 31) as u32;
        match below.flatten() {
            Some(s) if (0..3).all(|x| (ov[x] ^ sxt(runs[x].inp[s])) & var == 0) => {
                rules.push(Rule { out: o as u32, src: s as u32, mask: var, det: ov[0] & !var, sx: true })
            }
            _ => return Err(o),
        }
    }
    Ok(rules)
}

#[path = "path_memo_par.rs"]
mod par;

#[cfg(test)]
#[path = "path_memo_tests.rs"]
mod tests;
