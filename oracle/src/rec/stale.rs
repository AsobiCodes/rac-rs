//! The pending check of `Table::stale` (b118 S2): whether the FNV hash (`super::hash`) of a watched range equals one of its
//! hashes now, at the cost of the bytes that changed since the last check instead of the whole range.
//!
//! `Table::pending` holds, per set that does not match, the first function that fails: (entry, end, hash). The answer is
//! `exists (e, en, h): FNV(RAM[e..en]) == h` (`fits_ref`). Before b118 every range that differed from a snapshot was hashed
//! and copied whole: R&C2 watches ~965 ranges (700 KB) of live data on the current level, about 8.5 FlushCaches a field, and
//! this cost ~15 % of the ee thread (hs2\hostprof). (corrected 2026-12-06 by b118 S2c: was "almost every one changes between
//! two FlushCaches"; only ~1.1 range differs per check, so the rest of the cost is the compare itself.)
//! b118 R2: ranges whose bytes overlap or touch share one snapshot (`Union`), compared once per check (536 KB instead of
//! 697 KB on R&C2 0357); a union's new checkpoints and snapshot bytes are written only when none of its ranges fits.
//!
//! Exact shortcut: one FNV step x -> (x ^ w) * P is a bijection (P odd; inverse y -> (y * P^-1) ^ w). Per range keep the
//! snapshot S (the RAM the last check saw), forward states F_j (the state after the words before checkpoint j) and per hash
//! backward states B_j (the state from which the words from checkpoint j to the end lead to h). Then for ANY j:
//! FNV(S) == h <=> F_j == B_j(h). A check compares the RAM with S (whole range, then by block from both ends), and runs
//! FNV only over the changed blocks [x, y) (widened to the point m where both F and B are known): forward from F_x to
//! y and compare with B_y, or backward from B_y to x and compare with F_x. No fit: S, F and B are updated over [x, y)
//! only. A fit returns true and changes nothing (the table is rebuilt; if not, the state still describes S, which never
//! fits: it is the build RAM, which did not fit, or RAM a check found not fitting).
//!
//! b120 P2: on write-watched RAM (`crate::mem::watch::watch_for_stale`, native Windows) a check first asks the OS which 4 KB
//! pages were written since this watch's last check (`crate::mem::ww`, one poller shared with the R&C1 mirror) and compares
//! only the unions with a written page, over [first, last written page] of each. Exact: after a check that finds no fit every
//! union equals its snapshot, so an unwritten union still does; an early fit leaves later unions unread, so the next check
//! compares every union whole (`Ww::full`). Without the write watch (Wine / Linux / tests / ORACLE_STALE_WW=0) every union is
//! compared whole, as before.
//!
//! b121 S3: the entry probes of `Table::stale` go through the same poll (`PendWatch::stale`): only the probes on written pages
//! are read, except at the first check after the build (the probe words were read before its first poll) and after a probe
//! that differed (the check stopped there); ORACLE_STALE_PROBE_WW=0 reads every probe at every check.
//!
//! b124 W: the poll walks only the page runs that hold a union or a probe word (`need_runs`, gaps of >= `GAP` pages skipped:
//! GetWriteWatch costs per page walked), and a check finds the probes and unions of the written pages through page indexes
//! (`probe_written_ix`, `fits_written_ix`) instead of binary searches and a loop over every union; same reads, same order.
//! ORACLE_WW_SEGS=0: one span and the scans of b121. Tests: `stale_ww_tests.rs` (both modes on the same RAM, step by step).
//!
//! Self-check: ORACLE_STALE_CHECK=1 (`Cpu::rec_flushed`) compares every answer with `fits_ref` and, after a check without a
//! fit, every union with its snapshot (`verify_clean`: catches a write the write watch did not report). ORACLE_STALE_STATS=1
//! prints the words hashed against the words the old whole-range check hashed, and the written pages, unions and bytes
//! compared per check (every 4096 checks, stderr).

/// The FNV-1a 64 prime and offset basis of `super::hash` (word-wise).
const P: u64 = 0x100_0000_01b3;
const BASIS: u64 = 0xcbf2_9ce4_8422_2325;
/// P^-1 mod 2^64 (Newton: each step doubles the correct low bits; P*P == 1 mod 8 gives 3 to start).
const PINV: u64 = {
    let mut x = P;
    let mut i = 0;
    while i < 6 {
        x = x.wrapping_mul(2u64.wrapping_sub(P.wrapping_mul(x)));
        i += 1;
    }
    x
};
/// Words per checkpoint block.
const K: usize = 64;
/// Bytes per page of the OS write watch.
const PAGE: usize = 4096;

/// A source of written pages (`crate::mem::ww::poll_segs`; tests use a fake): (RAM, page runs [a, b) ascending and disjoint,
/// the reader's last poll, out) appends the pages of the runs written since `seen` (ascending) and moves `seen`, in ONE poll.
/// False: no write watch on this RAM (the caller compares everything).
pub type PollFn = fn(&[u8], &[(usize, usize)], &mut u64, &mut Vec<u32>) -> bool;

fn poll_os(ram: &[u8], segs: &[(usize, usize)], seen: &mut u64, out: &mut Vec<u32>) -> bool {
    crate::mem::ww::poll_segs(ram, segs, true, seen, out)
}

/// ORACLE_STALE_WW=0: never use the write watch (every check compares every union, as before b120).
fn ww_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("ORACLE_STALE_WW").is_ok_and(|v| v == "0"))
}

/// b124 W: ORACLE_WW_SEGS=0: one poll span from the first to the last watched page and the scans of b121 (no page indexes).
fn segs_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("ORACLE_WW_SEGS").is_ok_and(|v| v == "0"))
}

/// b124 W: a gap of unwatched pages splits the poll into two calls only from this many pages on (GetWriteWatch: ~4.5 ns per
/// page walked, ~0.5 us per call; `crate::mem::ww` bench). R&C2: the boot code's probes (0x115000..0x134000) and the overlay
/// (0x26e000..0x4af000) are two runs; the 314 pages between them are no longer walked.
const GAP: usize = 96;

/// The page runs a watch must poll: every page of a range's words and of a probe word, runs closer than `GAP` pages merged
/// (`narrow` false: one run from the first to the last such page, as b121). Ascending and disjoint.
fn need_runs(ranges: &[(u32, u32)], probes: &[(u32, u32)], narrow: bool) -> Vec<(usize, usize)> {
    let mut v: Vec<(usize, usize)> = Vec::with_capacity(ranges.len() + probes.len());
    for &(e, en) in ranges {
        let (e, nw) = (e as usize, (en.saturating_sub(e) as usize).div_ceil(4));
        if nw > 0 {
            v.push((e / PAGE, (e + nw * 4 - 1) / PAGE + 1));
        }
    }
    for &(a, _) in probes {
        let a = a as usize;
        v.push((a / PAGE, (a + 3) / PAGE + 1));
    }
    v.sort_unstable();
    let gap = if narrow { GAP } else { usize::MAX / 2 };
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (a, b) in v {
        match out.last_mut() {
            Some(l) if a <= l.1.saturating_add(gap) => l.1 = l.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// b122 A3: the OS write watch is used only where it is cheap (not on Wine: one fault per dirty page); else the full compare.
#[cfg(test)]
fn pw_src() -> bool {
    pw_src_if(crate::mem::watch::available())
}

fn pw_src_if(available: bool) -> bool {
    ww_on() && available
}

/// b121 S3: ORACLE_STALE_PROBE_WW=0: every probe read at every check (the probes then ignore the write watch, as before b121).
fn probe_ww_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("ORACLE_STALE_PROBE_WW").is_ok_and(|v| v == "0"))
}

/// Whether a probe word differs from RAM now (every probe); the probes read.
fn probe_any(ram: &[u8], probes: &[(u32, u32)]) -> (bool, usize) {
    (probes.iter().any(|&(a, w)| word(ram, a as usize) as u32 != w), probes.len())
}

/// Whether a probe on a page of `pages` (ascending) differs from RAM now (`probes` sorted by address); the probes read.
fn probe_written(ram: &[u8], probes: &[(u32, u32)], pages: &[u32]) -> (bool, usize) {
    let (mut k, mut n) = (0, 0);
    for &p in pages {
        let (a, b) = (p as usize * PAGE, (p as usize + 1) * PAGE);
        k += probes[k..].partition_point(|q| (q.0 as usize) < a);
        let m = probes[k..].partition_point(|q| (q.0 as usize) < b);
        n += m;
        if probes[k..k + m].iter().any(|&(a, w)| word(ram, a as usize) as u32 != w) {
            return (true, n);
        }
        k += m;
    }
    (false, n)
}

/// b124 W: `probe_written` with the page index `pidx` (`pidx[p - p0]` = the first probe at or above page p's start, for p in
/// p0..=p1): the same probes read in the same order and the same answer, without two binary searches per written page.
/// Every page of `pages` lies in [p0, p1) (checked by the caller).
fn probe_written_ix(ram: &[u8], probes: &[(u32, u32)], pages: &[u32], pidx: &[u32], p0: usize) -> (bool, usize) {
    let mut n = 0;
    for &p in pages {
        let i = p as usize - p0;
        let (k, m) = (pidx[i] as usize, pidx[i + 1] as usize);
        n += m - k;
        if probes[k..m].iter().any(|&(a, w)| word(ram, a as usize) as u32 != w) {
            return (true, n);
        }
    }
    (false, n)
}

/// `pidx` of `probe_written_ix` for probes sorted by address.
fn probe_index(probes: &[(u32, u32)], p0: usize, p1: usize) -> Vec<u32> {
    let mut k = 0;
    (p0..=p1)
        .map(|p| {
            while k < probes.len() && (probes[k].0 as usize) < p * PAGE {
                k += 1;
            }
            k as u32
        })
        .collect()
}

/// The last page of a union (an empty one: the page of its start).
fn union_last_page(u: &Union) -> usize {
    if u.len == 0 {
        u.s / PAGE
    } else {
        (u.s + u.len - 1) / PAGE
    }
}

/// b124 W: `uidx[p - p0]` = the first union whose last page is >= p, for p in p0..=p1 (`unions.len()`: none). The unions are
/// sorted and disjoint (a union starts after the previous one's end), so their last pages never decrease and one sweep builds it.
fn union_index(unions: &[Union], p0: usize, p1: usize) -> Vec<u32> {
    let mut u = 0;
    (p0..=p1)
        .map(|p| {
            while u < unions.len() && union_last_page(&unions[u]) < p {
                u += 1;
            }
            u as u32
        })
        .collect()
}

/// The write-watch state of one `PendWatch` (b120 P2).
#[derive(Clone, Debug)]
struct Ww {
    /// Pages [p0, p1) hold every union and probe.
    p0: usize,
    p1: usize,
    /// b124 W: the page runs polled (`need_runs`: inside [p0, p1), every page of a union or a probe).
    segs: Vec<(usize, usize)>,
    /// b124 W: page indexes over p0..=p1 (`probe_written_ix`, `PendWatch::fits_written_ix`); empty: the scans of b121
    /// (ORACLE_WW_SEGS=0). `pidx` holds for the probe list of the build only (`np` entries at `pptr`).
    pidx: Vec<u32>,
    uidx: Vec<u32>,
    np: usize,
    pptr: usize,
    /// This watch's last poll (`PollFn`).
    seen: u64,
    /// The last check returned a fit before it read every union: the next one compares every union whole.
    full: bool,
    /// b121 S3: the next check reads every probe (the first one after the build: the probe words were read before its first
    /// poll; and after a probe that differed: the check stopped there, so the pages it took were not all looked at).
    probe_full: bool,
    pages: Vec<u32>,
    src: PollFn,
}

impl Ww {
    /// Whether the written pages of the last poll lie in [p0, p1) (always, for a source that keeps to `segs`).
    fn pages_in(&self) -> bool {
        self.pages.first().map_or(true, |&p| p as usize >= self.p0) && self.pages.last().map_or(true, |&p| (p as usize) < self.p1)
    }

    /// Whether the written pages of the last poll lie inside the probe index.
    fn pages_in_ix(&self) -> bool {
        !self.pidx.is_empty() && self.pages_in()
    }

    /// Whether the written pages of the last poll lie inside the union index (`PendWatch::fits_written_ix`).
    fn pages_in_uix(&self) -> bool {
        !self.uidx.is_empty() && self.pages_in()
    }

    /// The probe test of a check that may skip unwritten pages: `probe_written`, through the page index when `probes` is the
    /// list of the build.
    fn probe_written(&self, ram: &[u8], probes: &[(u32, u32)]) -> (bool, usize) {
        let same = probes.len() == self.np && (self.np == 0 || probes.as_ptr() as usize == self.pptr);
        if same && self.pages_in_ix() {
            probe_written_ix(ram, probes, &self.pages, &self.pidx, self.p0)
        } else {
            probe_written(ram, probes, &self.pages)
        }
    }
}

#[inline(always)]
fn word(b: &[u8], i: usize) -> u64 {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as u64
}

/// FNV from state `x` over the words of `b` (`b.len()` a multiple of 4).
#[inline]
fn fwd(mut x: u64, b: &[u8]) -> u64 {
    for c in b.chunks_exact(4) {
        x = (x ^ u32::from_le_bytes(c.try_into().unwrap()) as u64).wrapping_mul(P);
    }
    x
}

/// The state that `fwd` over `b` maps to `y`.
#[inline]
fn bwd(mut y: u64, b: &[u8]) -> u64 {
    for c in b.rchunks_exact(4) {
        y = y.wrapping_mul(PINV) ^ u32::from_le_bytes(c.try_into().unwrap()) as u64;
    }
    y
}

/// `super::hash` over a RAM slice: the words at lo, lo + 4, .. while below hi (the last one may reach past hi).
pub fn hash_ram(ram: &[u8], lo: u32, hi: u32) -> u64 {
    let mut h = BASIS;
    for a in (lo..hi).step_by(4) {
        h = (h ^ word(ram, a as usize)).wrapping_mul(P);
    }
    h
}

/// The definition: a pending function whose hash fits RAM now (the self-check's reference).
pub fn fits_ref(ram: &[u8], pend: &[(u32, u32, u64)]) -> bool {
    pend.iter().any(|&(e, en, h)| hash_ram(ram, e, en) == h)
}

/// Equal blocks (u64 lanes, no early exit: the compiler vectorizes it; a block of an odd word count ends in one word).
#[inline]
fn same(a: &[u8], b: &[u8]) -> bool {
    let (ca, cb) = (a.chunks_exact(8), b.chunks_exact(8));
    let tail = ca.remainder() == cb.remainder();
    tail && ca.zip(cb).fold(0u64, |o, (x, y)| o | (u64::from_le_bytes(x.try_into().unwrap()) ^ u64::from_le_bytes(y.try_into().unwrap()))) == 0
}

/// One watched range (all pending entries with the same entry and end).
#[derive(Clone, Debug)]
struct Range {
    /// First byte, and the words the hash reads.
    e: usize,
    nw: usize,
    /// Byte offset of its snapshot in `snap` (inside its union's snapshot).
    off: usize,
    /// Blocks of K words (the last one may be shorter); checkpoints 0..=nblk sit at word min(j*K, nw).
    nblk: usize,
    /// F checkpoints at `fcp[f0..=f0 + nblk]`.
    f0: usize,
    /// Hashes `hs[h0..h0 + nh]`; B checkpoints of hash i at `bcp[h0 * .. ]` = `bcp[b0 + i * (nblk + 1) + j]`.
    h0: usize,
    nh: usize,
    b0: usize,
    /// F_j is valid for j <= fv, B_j for j >= bv (bv <= fv; both nblk / 0 after the build, equal after a check).
    fv: usize,
    bv: usize,
}

impl Range {
    /// Byte bounds of block j within the range.
    #[inline]
    fn blk(&self, j: usize) -> std::ops::Range<usize> {
        (j * K * 4)..((j + 1) * K).min(self.nw) * 4
    }
}

/// b118 R2: the ranges whose bytes overlap or touch share one snapshot (a union interval), so a check reads each watched
/// byte once (R&C2 0357: 964 ranges = 697 KB, 724 unions = 536 KB; sets of different levels repeat functions).
#[derive(Clone, Debug)]
struct Union {
    /// First RAM byte, length in bytes (whole words), byte offset of its snapshot in `snap`.
    s: usize,
    len: usize,
    off: usize,
    /// Its ranges: `ranges[r0..r1]`.
    r0: usize,
    r1: usize,
}

/// The new checkpoints of one changed range of a union, kept until no range of the union fits (`PendWatch::check_union`).
#[derive(Clone, Copy, Debug)]
struct Plan {
    /// Range index, checkpoint span [x, y), forward pass (else backward), first value in `scratch`.
    i: usize,
    x: usize,
    y: usize,
    fwd: bool,
    s0: usize,
}

/// Bytes per block of the union-level search for the changed span (= one checkpoint block).
const UB: usize = K * 4;

/// The watched ranges of one table (`Table::pend`).
#[derive(Clone, Default, Debug)]
pub struct PendWatch {
    ranges: Vec<Range>,
    unions: Vec<Union>,
    snap: Vec<u8>,
    fcp: Vec<u64>,
    bcp: Vec<u64>,
    hs: Vec<u64>,
    scratch: Vec<u64>,
    plan: Vec<Plan>,
    /// b120 P2: the written-page source (None: every check compares every union).
    ww: Option<Ww>,
    /// Unions compared (`check_union` calls), for the tests.
    compared: u64,
    /// b121 S3: probe words read, for the tests.
    probes_read: u64,
}

impl PendWatch {
    /// The watch over `pend` (`Table::pending`) with RAM as it is now. No hash in `pend` fits RAM now (`build_sets` adds only
    /// a function that fails), which is what makes an unchanged range a "no".
    /// b121 S3: `probes` (`Table::probe`: (address, word), sorted by address) are the words `stale` tests first; the poll
    /// span covers their pages too. Built after the last probe word was read.
    pub fn build(ram: &[u8], pend: &[(u32, u32, u64)], probes: &[(u32, u32)]) -> PendWatch {
        PendWatch::build_avail(ram, pend, probes, crate::mem::watch::available(), poll_os)
    }

    /// `build` with the host's write-watch availability and the written-page source `poll` given (the test passes `false`
    /// for a host without the watch, and a fake source for RAM that is watched).
    fn build_avail(ram: &[u8], pend: &[(u32, u32, u64)], probes: &[(u32, u32)], available: bool, poll: PollFn) -> PendWatch {
        PendWatch::build_probes(ram, pend, probes, pw_src_if(available).then_some(poll))
    }

    /// `build` without probes, with the written-page source `src` (None: compare everything at every check).
    #[cfg(test)]
    fn build_with(ram: &[u8], pend: &[(u32, u32, u64)], src: Option<PollFn>) -> PendWatch {
        PendWatch::build_probes(ram, pend, &[], src)
    }

    /// `build` with the written-page source `src`.
    fn build_probes(ram: &[u8], pend: &[(u32, u32, u64)], probes: &[(u32, u32)], src: Option<PollFn>) -> PendWatch {
        PendWatch::build_mode(ram, pend, probes, src, segs_on())
    }

    /// `build_probes` with the poll runs and page indexes of b124 W (`narrow`) or the one span and scans of b121 (the tests
    /// build both on the same RAM: `stale_ww_tests.rs`).
    fn build_mode(ram: &[u8], pend: &[(u32, u32, u64)], probes: &[(u32, u32)], src: Option<PollFn>, narrow: bool) -> PendWatch {
        let mut groups: Vec<((u32, u32), Vec<u64>)> = Vec::new();
        let mut at = std::collections::HashMap::new();
        for &(e, en, h) in pend {
            let i = *at.entry((e, en)).or_insert_with(|| {
                groups.push(((e, en), Vec::new()));
                groups.len() - 1
            });
            if !groups[i].1.contains(&h) {
                groups[i].1.push(h);
            }
        }
        // By address, so overlapping ranges are neighbours (the answer is an `any`: the order does not change it).
        groups.sort_unstable_by_key(|g| g.0);
        let mut w = PendWatch::default();
        // The write watch's first poll comes BEFORE the snapshot is read: every later write is reported to the next poll.
        // b121 S3: the span covers the probe words too; b124 W: only the runs of pages that hold a range or a probe word.
        let keys: Vec<(u32, u32)> = groups.iter().map(|g| g.0).collect();
        let segs = need_runs(&keys, probes, narrow);
        if let (Some(src), Some(&(p0, _)), Some(&(_, p1))) = (src, segs.first(), segs.last()) {
            let pidx = if narrow { probe_index(probes, p0, p1) } else { Vec::new() };
            let pptr = probes.as_ptr() as usize;
            let mut ww = Ww { p0, p1, segs, pidx, uidx: Vec::new(), np: probes.len(), pptr, seen: 0, full: false, probe_full: true, pages: Vec::new(), src };
            if src(ram, &ww.segs, &mut ww.seen, &mut ww.pages) {
                ww.pages.clear();
                w.ww = Some(ww);
            }
        }
        for ((e, en), hs) in groups {
            let (e, nw) = (e as usize, (en.saturating_sub(e) as usize).div_ceil(4));
            let nblk = nw.div_ceil(K);
            let off = w.union_for(ram, e, nw * 4);
            let r = Range { e, nw, off, nblk, f0: w.fcp.len(), h0: w.hs.len(), nh: hs.len(), b0: w.bcp.len(), fv: nblk, bv: 0 };
            let s = &ram[e..e + nw * 4];
            let mut x = BASIS;
            w.fcp.push(x);
            for j in 0..nblk {
                x = fwd(x, &s[r.blk(j)]);
                w.fcp.push(x);
            }
            for &h in &hs {
                let b = w.bcp.len();
                w.bcp.resize(b + nblk + 1, 0);
                let mut y = h;
                w.bcp[b + nblk] = y;
                for j in (0..nblk).rev() {
                    y = bwd(y, &s[r.blk(j)]);
                    w.bcp[b + j] = y;
                }
            }
            w.hs.extend_from_slice(&hs);
            w.ranges.push(r);
        }
        if narrow {
            if let Some(ww) = w.ww.as_mut() {
                ww.uidx = union_index(&w.unions, ww.p0, ww.p1);
            }
        }
        w
    }

    /// The snapshot offset of a range at RAM bytes [e, e + len) about to be pushed (ranges come by address): the last union
    /// grows over it when they overlap or touch, else it starts a new union.
    fn union_for(&mut self, ram: &[u8], e: usize, len: usize) -> usize {
        let n = self.ranges.len();
        if let Some(u) = self.unions.last_mut().filter(|u| e <= u.s + u.len) {
            let (old, new) = (u.s + u.len, (u.s + u.len).max(e + len));
            self.snap.extend_from_slice(&ram[old..new]);
            u.len = new - u.s;
            u.r1 = n + 1;
            return u.off + (e - u.s);
        }
        self.unions.push(Union { s: e, len, off: self.snap.len(), r0: n, r1: n + 1 });
        self.snap.extend_from_slice(&ram[e..e + len]);
        self.snap.len() - len
    }

    /// Whether a watched hash fits RAM now: the same answer as `fits_ref(ram, pend)` for the `pend` of `build`.
    #[cfg(test)]
    pub fn fits(&mut self, ram: &[u8]) -> bool {
        self.stale(ram, &[])
    }

    /// `Table::stale`: a probe word differs from `probes` (the list of `build`), or a watched hash fits RAM now (the same
    /// answer as `fits_ref(ram, pend)`). b121 S3: with the write watch only the probes on pages written since the last check
    /// are read (exact: a probe on an unwritten page still holds the word the last check, or the build, saw), except at the
    /// first check after the build and after a probe that differed (`Ww::probe_full`); ORACLE_STALE_PROBE_WW=0 reads every probe.
    pub fn stale(&mut self, ram: &[u8], probes: &[(u32, u32)]) -> bool {
        let st = stats_on();
        let fit = match self.ww.take() {
            None => self.probes(probe_any(ram, probes), st) || self.fits_all(ram, st),
            Some(mut w) => {
                w.pages.clear();
                let t0 = st.then(std::time::Instant::now);
                let ok = (w.src)(ram, &w.segs, &mut w.seen, &mut w.pages);
                if let Some(t0) = t0 {
                    stats_poll(t0.elapsed().as_nanos() as u64);
                }
                if !ok {
                    // The write watch is gone (not expected): compare everything from now on (exact in any state).
                    self.probes(probe_any(ram, probes), st) || self.fits_all(ram, st)
                } else {
                    if st {
                        stats_ww(w.pages.len());
                    }
                    let r = if w.probe_full || !probe_ww_on() { probe_any(ram, probes) } else { w.probe_written(ram, probes) };
                    let differs = self.probes(r, st);
                    let fit = if differs {
                        // The pending part is skipped: its pages are taken, so the next check compares every union and probe.
                        (w.full, w.probe_full) = (true, true);
                        true
                    } else {
                        w.probe_full = false;
                        let fit = if w.full {
                            self.fits_all(ram, st)
                        } else if w.pages_in_uix() {
                            self.fits_written_ix(ram, st, &w.pages, &w.uidx, w.p0)
                        } else {
                            self.fits_written(ram, st, &w.pages)
                        };
                        w.full = fit;
                        fit
                    };
                    self.ww = Some(w);
                    fit
                }
            }
        };
        stats_done(st);
        fit
    }

    /// A probe test's answer (differs, probes read): counts the reads.
    fn probes(&mut self, (differs, n): (bool, usize), st: bool) -> bool {
        self.probes_read += n as u64;
        if st {
            stats_probes(n);
        }
        differs
    }

    /// Every union compared whole (the check before b120).
    fn fits_all(&mut self, ram: &[u8], st: bool) -> bool {
        (0..self.unions.len()).any(|u| self.check_union(u, ram, st, 0, self.unions[u].len))
    }

    /// Only the unions with a page in `pages` (written since the last check, ascending), each over [first, last written page]:
    /// the rest equals the snapshot (the last check found no fit, so every union equalled its snapshot after it).
    fn fits_written(&mut self, ram: &[u8], st: bool, pages: &[u32]) -> bool {
        let mut k = 0;
        for u in 0..self.unions.len() {
            let (s, len) = (self.unions[u].s, self.unions[u].len);
            if len == 0 {
                continue;
            }
            let (a, b) = (s / PAGE, (s + len - 1) / PAGE);
            // Unions are sorted and disjoint, but one page may hold the end of one and the start of the next: `k` only skips
            // pages below this union's first page.
            while k < pages.len() && (pages[k] as usize) < a {
                k += 1;
            }
            let n = pages[k..].iter().take_while(|&&p| p as usize <= b).count();
            if n == 0 {
                continue;
            }
            let (first, last) = (pages[k] as usize, pages[k + n - 1] as usize);
            let (ws, we) = ((first * PAGE).max(s) - s, ((last + 1) * PAGE).min(s + len) - s);
            if self.check_union(u, ram, st, ws, we) {
                return true;
            }
        }
        false
    }

    /// b124 W: `fits_written` through the union index `uidx` (`union_index`, over p0..=p1; every page of `pages` in [p0, p1)):
    /// the same unions compared, with the same windows, in the same order, without a loop over every union. A union skipped by
    /// the jump to `uidx[pages[k]]` ends before pages[k], and every page below k lies below the first page of the union `k`
    /// was moved for (union starts never decrease), so it holds no page of `pages`, as in the scan. `k` is never moved past a
    /// page of a union it compared: one page may hold the end of one union and the start of the next.
    fn fits_written_ix(&mut self, ram: &[u8], st: bool, pages: &[u32], uidx: &[u32], p0: usize) -> bool {
        let (mut k, mut u) = (0, 0);
        while k < pages.len() {
            u = u.max(uidx[pages[k] as usize - p0] as usize);
            let Some(un) = self.unions.get(u) else {
                break;
            };
            let (s, len) = (un.s, un.len);
            if len == 0 {
                u += 1;
                continue;
            }
            let (a, b) = (s / PAGE, (s + len - 1) / PAGE);
            while k < pages.len() && (pages[k] as usize) < a {
                k += 1;
            }
            let n = pages[k..].iter().take_while(|&&p| p as usize <= b).count();
            if n > 0 {
                let (first, last) = (pages[k] as usize, pages[k + n - 1] as usize);
                let (ws, we) = ((first * PAGE).max(s) - s, ((last + 1) * PAGE).min(s + len) - s);
                if self.check_union(u, ram, st, ws, we) {
                    return true;
                }
            }
            u += 1;
        }
        false
    }

    /// The first RAM byte where a union differs from its snapshot (None: all equal). After a check that found no fit there is
    /// none (ORACLE_STALE_CHECK=1 checks it: a write the write watch did not report would show here).
    pub fn verify_clean(&self, ram: &[u8]) -> Option<usize> {
        self.unions.iter().find_map(|u| {
            let (cur, snap) = (&ram[u.s..u.s + u.len], &self.snap[u.off..u.off + u.len]);
            cur.iter().zip(snap).position(|(a, b)| a != b).map(|i| u.s + i)
        })
    }

    /// One union: true when a hash of one of its ranges fits RAM. All its bytes outside [ws, we) (offsets in the union) equal
    /// the snapshot (b120 P2: unwritten pages; (0, len) = the whole union). The window is compared once; every difference lies
    /// in [d, l) (whole UB blocks from both ends of the window). Each range that has a changed block gets its new checkpoints in `plan` /
    /// `scratch`; they and the snapshot are written only when no range of the union fits, so on a fit (or before any change)
    /// every range's checkpoints still describe the snapshot, which fits none of them.
    fn check_union(&mut self, u: usize, ram: &[u8], st: bool, ws: usize, we: usize) -> bool {
        let un = self.unions[u].clone();
        self.compared += 1;
        if st {
            stats_cmp(we - ws);
        }
        let cur = &ram[un.s..un.s + un.len];
        let snap = &self.snap[un.off..un.off + un.len];
        if cur[ws..we] == snap[ws..we] {
            return false;
        }
        let (b0, b1) = (ws / UB, (we - 1) / UB);
        let ub = |j: usize| j * UB..((j + 1) * UB).min(un.len);
        let jd = (b0..=b1).find(|&j| !same(&cur[ub(j)], &snap[ub(j)])).unwrap();
        let jl = (jd..=b1).rev().find(|&j| !same(&cur[ub(j)], &snap[ub(j)])).unwrap();
        let (d, l) = (un.s + ub(jd).start, un.s + ub(jl).end);
        self.plan.clear();
        self.scratch.clear();
        for i in un.r0..un.r1 {
            if self.plan_range(i, ram, d, l, st) {
                return true;
            }
        }
        for k in 0..self.plan.len() {
            self.commit(k);
        }
        self.snap[un.off + (d - un.s)..un.off + (l - un.s)].copy_from_slice(&ram[d..l]);
        false
    }

    /// One range of a union whose differences all lie in RAM [d, l): true when one of its hashes fits RAM; else, if a block
    /// of it changed, its new checkpoints go to `plan` / `scratch` (the same pass as the per-range check of S2b).
    fn plan_range(&mut self, i: usize, ram: &[u8], d: usize, l: usize, st: bool) -> bool {
        let r = self.ranges[i].clone();
        let rend = r.e + r.nw * 4;
        if r.nw == 0 || rend <= d || r.e >= l {
            return false;
        }
        let cur = &ram[r.e..rend];
        let snap = &self.snap[r.off..r.off + r.nw * 4];
        let (j0, j1) = ((d.max(r.e) - r.e) / UB, (l.min(rend) - 1 - r.e) / UB);
        let Some(bd) = (j0..=j1).find(|&j| !same(&cur[r.blk(j)], &snap[r.blk(j)])) else {
            return false;
        };
        let bl = (bd..=j1).rev().find(|&j| !same(&cur[r.blk(j)], &snap[r.blk(j)])).unwrap();
        let (x, y) = (bd.min(r.fv), (bl + 1).max(r.bv));
        if st {
            stats_add(r.nw, (y - x) * K);
        }
        let bc = |h: usize, j: usize| r.b0 + h * (r.nblk + 1) + j;
        let s0 = self.scratch.len();
        // Forward when the pass ends at the changed blocks' end (the meeting point then sits at a boundary of the change,
        // where the next change most likely is too); else backward.
        let fwd_pass = y == bl + 1;
        if fwd_pass {
            let mut s = self.fcp[r.f0 + x];
            for j in x..y {
                s = fwd(s, &cur[r.blk(j)]);
                self.scratch.push(s);
            }
            if (0..r.nh).any(|h| self.bcp[bc(h, y)] == s) {
                return true;
            }
        } else {
            let fx = self.fcp[r.f0 + x];
            for h in 0..r.nh {
                let mut s = self.bcp[bc(h, y)];
                for j in (x..y).rev() {
                    s = bwd(s, &cur[r.blk(j)]);
                    self.scratch.push(s);
                }
                if s == fx {
                    return true;
                }
            }
        }
        self.plan.push(Plan { i, x, y, fwd: fwd_pass, s0 });
        false
    }

    /// Writes planned checkpoints `plan[k]`; F and B then meet at the pass's end point.
    fn commit(&mut self, k: usize) {
        let Plan { i, x, y, fwd, s0 } = self.plan[k];
        let r = &mut self.ranges[i];
        if fwd {
            self.fcp[r.f0 + x + 1..=r.f0 + y].copy_from_slice(&self.scratch[s0..s0 + (y - x)]);
            (r.fv, r.bv) = (y, y);
        } else {
            for h in 0..r.nh {
                for (q, j) in (x..y).rev().enumerate() {
                    self.bcp[r.b0 + h * (r.nblk + 1) + j] = self.scratch[s0 + h * (y - x) + q];
                }
            }
            (r.fv, r.bv) = (x, x);
        }
    }

    /// Bytes held (snapshot + checkpoints), for the handoff's memory note.
    pub fn bytes(&self) -> usize {
        self.snap.len() + 8 * (self.fcp.len() + self.bcp.len() + self.hs.len())
    }
}

fn stats_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("ORACLE_STALE_STATS").is_ok_and(|v| v == "1"))
}

/// checks, changed ranges, old words, new words; b120 P2: write-watch checks, written pages, unions compared, bytes compared.
/// b121 S3: poll ns (the written-page source), probes read.
static ST: [std::sync::atomic::AtomicU64; 10] = [const { std::sync::atomic::AtomicU64::new(0) }; 10];

/// One poll of the written-page source that took `ns`.
fn stats_poll(ns: u64) {
    ST[8].fetch_add(ns, std::sync::atomic::Ordering::Relaxed);
}

/// `n` probe words read.
fn stats_probes(n: usize) {
    ST[9].fetch_add(n as u64, std::sync::atomic::Ordering::Relaxed);
}

/// A check on write-watched RAM that found `pages` written pages in its span.
fn stats_ww(pages: usize) {
    use std::sync::atomic::Ordering::Relaxed;
    ST[4].fetch_add(1, Relaxed);
    ST[5].fetch_add(pages as u64, Relaxed);
}

/// A union compared over `bytes` bytes.
fn stats_cmp(bytes: usize) {
    use std::sync::atomic::Ordering::Relaxed;
    ST[6].fetch_add(1, Relaxed);
    ST[7].fetch_add(bytes as u64, Relaxed);
}

/// A changed range: the words the old check hashed (all) and the words hashed now.
fn stats_add(old: usize, new: usize) {
    use std::sync::atomic::Ordering::Relaxed;
    ST[1].fetch_add(1, Relaxed);
    ST[2].fetch_add(old as u64, Relaxed);
    ST[3].fetch_add(new as u64, Relaxed);
}

fn stats_done(st: bool) {
    use std::sync::atomic::Ordering::Relaxed;
    if st && ST[0].fetch_add(1, Relaxed) % 4096 == 4095 {
        let v: Vec<u64> = ST.iter().map(|a| a.load(Relaxed)).collect();
        eprintln!("stale_stats checks {} changed_ranges {} old_words {} new_words {} ({:.1} %)", v[0], v[1], v[2], v[3], 100.0 * v[3] as f64 / v[2].max(1) as f64);
        let per = |x: u64| x as f64 / v[0].max(1) as f64;
        eprintln!(
            "stale_stats_ww ww_checks {} written_pages/ww_check {:.1} unions_compared/check {:.1} bytes_compared/check {:.0} hot_pages {} poll_ns/ww_check {:.0} probes_read/check {:.1}",
            v[4],
            v[5] as f64 / v[4].max(1) as f64,
            per(v[6]),
            per(v[7]),
            crate::mem::ww::hot_pages(),
            v[8] as f64 / v[4].max(1) as f64,
            per(v[9])
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// b122 A3 m1: the OS write watch is never the source where it is not available (Wine, non-Windows).
    #[test]
    fn write_watch_source_needs_availability() {
        if !crate::mem::watch::available() {
            assert!(!pw_src());
        }
        // The real build path with an unavailable host: no watch, whatever the environment says.
        let ram = vec![0u8; 1 << 16];
        let w = PendWatch::build_avail(&ram, &[(0x100, 0x200, 1)], &[(0x300, 0)], false, fake_poll);
        assert!(w.ww.is_none());
        // b124 n2: a source that says "watched" (the 64 KB Vec is not the registered RAM, so `poll_os` would say no): the
        // availability alone decides, so a build that ignores it fails here.
        fake_reset(7, None);
        let w = PendWatch::build_avail(&ram, &[(0x100, 0x200, 1)], &[(0x300, 0)], false, fake_poll);
        assert!(w.ww.is_none(), "unavailable host: no watch even with a watched source");
        fake_reset(7, None);
        let w = PendWatch::build_avail(&ram, &[(0x100, 0x200, 1)], &[(0x300, 0)], true, fake_poll);
        assert_eq!(w.ww.is_some(), ww_on(), "available host: the watch is on exactly when ORACLE_STALE_WW allows it");
    }

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next() % n.max(1) as u64) as usize
        }
    }

    /// The check before b118 (a snapshot per pending entry, a changed range hashed and copied whole).
    struct OldCheck {
        snap: Vec<Vec<u8>>,
    }
    impl OldCheck {
        fn build(ram: &[u8], pend: &[(u32, u32, u64)]) -> OldCheck {
            OldCheck { snap: pend.iter().map(|&(e, en, _)| ram[e as usize..en as usize].to_vec()).collect() }
        }
        fn fits(&mut self, ram: &[u8], pend: &[(u32, u32, u64)]) -> bool {
            pend.iter().zip(&mut self.snap).any(|(&(e, en, h), old)| {
                let cur = &ram[e as usize..en as usize];
                if *old == *cur {
                    return false;
                }
                if hash_ram(ram, e, en) == h {
                    return true;
                }
                old.copy_from_slice(cur);
                false
            })
        }
    }

    #[test]
    fn the_inverse_step_undoes_the_fnv_step() {
        assert_eq!(P.wrapping_mul(PINV), 1);
        let mut r = Rng(0x1234_5678_9abc_def1);
        for _ in 0..1000 {
            let x = r.next();
            let b: Vec<u8> = (0..4 * (1 + r.below(40))).map(|_| r.next() as u8).collect();
            assert_eq!(bwd(fwd(x, &b), &b), x);
            assert_eq!(fwd(bwd(x, &b), &b), x);
        }
        let b: Vec<u8> = (0..64u8).collect();
        assert_eq!(fwd(BASIS, &b), hash_ram(&b, 0, 64));
    }

    /// Random RAM, overlapping ranges (some sharing entry and end with several hashes), random write bursts: the new check,
    /// the old one and the definition agree at every step, including planted contents that make a range fit.
    fn run_random(seed: u64, aligned: bool) {
        run_random_in(seed, aligned, 1 << 16, None);
    }

    /// The fake write watch of the tests (per thread): a page counts as written when its bytes changed since the previous poll
    /// (of any reader), plus random extra pages unless `exact` (as hot pages and failed calls of the real one); `hide` = one
    /// page it never reports (a missed write, for `verify_clean`). Same epoch rule as `crate::mem::ww::Hub`.
    #[derive(Default)]
    struct Fake {
        prev: Vec<u8>,
        epoch: u64,
        wr: Vec<u64>,
        rng: u64,
        hide: Option<usize>,
        /// No random extra pages.
        exact: bool,
    }

    thread_local! {
        static FAKE: std::cell::RefCell<Fake> = std::cell::RefCell::new(Fake::default());
    }

    fn fake_reset(seed: u64, hide: Option<usize>) {
        FAKE.with(|f| *f.borrow_mut() = Fake { rng: seed | 1, hide, ..Fake::default() });
    }

    fn fake_poll(ram: &[u8], segs: &[(usize, usize)], seen: &mut u64, out: &mut Vec<u32>) -> bool {
        FAKE.with(|f| {
            let f = &mut *f.borrow_mut();
            let np = ram.len().div_ceil(PAGE);
            if f.prev.len() != ram.len() {
                (f.prev, f.wr) = (ram.to_vec(), vec![0; np]);
            }
            f.epoch += 1;
            for p in segs.iter().flat_map(|&(a, b)| a..b.min(np)) {
                let b = p * PAGE..((p + 1) * PAGE).min(ram.len());
                let mut r = Rng(f.rng);
                let extra = !f.exact && r.below(8) == 0;
                f.rng = r.0;
                if (ram[b.clone()] != f.prev[b.clone()] || extra) && f.hide != Some(p) {
                    f.wr[p] = f.epoch;
                }
                f.prev[b.clone()].copy_from_slice(&ram[b]);
            }
            out.extend(segs.iter().flat_map(|&(a, b)| a..b.min(np)).filter(|&p| f.wr[p] > *seen).map(|p| p as u32));
            *seen = f.epoch;
            true
        })
    }

    /// `run_random` in `n` bytes of RAM (1 << 14: the 24 ranges overlap densely, so the unions hold several ranges each);
    /// `src`: the written-page source (the fake write watch, or None: every union compared at every check).
    fn run_random_in(seed: u64, aligned: bool, n: usize, src: Option<PollFn>) {
        fake_reset(seed, None);
        let mut r = Rng(seed);
        let mut ram: Vec<u8> = (0..n).map(|_| r.next() as u8).collect();
        let mut pend = Vec::new();
        let mut plant: Vec<(usize, Vec<u8>)> = Vec::new();
        for _ in 0..24 {
            let e = 4 * r.below(n / 4 - 3000);
            let len = if r.below(5) == 0 { 4 * r.below(3) } else { 4 * (1 + r.below(700)) };
            let len = if aligned || len == 0 { len } else { len - 1 - r.below(3) };
            let en = e + len;
            // A planted fitting content: its hash is one of the range's hashes (the RAM now does not hold it).
            let c: Vec<u8> = (0..len.div_ceil(4) * 4).map(|_| r.next() as u8).collect();
            // (An empty range hashes to the basis: it never fits, as in `build_sets`, whose functions are never empty.)
            if c.is_empty() {
                pend.push((e as u32, en as u32, r.next()));
            } else {
                pend.push((e as u32, en as u32, fwd(BASIS, &c)));
                plant.push((e, c));
            }
            for _ in 0..r.below(3) {
                pend.push((e as u32, en as u32, r.next()));
            }
        }
        // Precondition of `build` (as `build_sets`): nothing fits now.
        assert!(!fits_ref(&ram, &pend));
        let mut w = PendWatch::build_with(&ram, &pend, src);
        assert_eq!(w.ww.is_some(), src.is_some());
        let mut old = OldCheck::build(&ram, &pend);
        let mut hits = 0;
        for step in 0..4000 {
            match r.below(10) {
                0 => {}
                1 => {
                    let (e, c) = &plant[r.below(plant.len())];
                    ram[*e..*e + c.len()].copy_from_slice(c);
                }
                2 => {
                    let p = pend[r.below(pend.len())];
                    let a = p.0 as usize + 4 * r.below(((p.1 - p.0) as usize).div_ceil(4).max(1));
                    ram[a] ^= 1 + r.below(255) as u8;
                }
                3 => {
                    let p = pend[r.below(pend.len())];
                    let a = (p.1 as usize).saturating_sub(1 + r.below(4)).max(p.0 as usize);
                    ram[a] = r.next() as u8;
                }
                4 => {
                    let p = pend[r.below(pend.len())];
                    for b in &mut ram[p.0 as usize..p.1 as usize] {
                        *b = r.next() as u8;
                    }
                }
                5 => {
                    let a = r.below(n - 8);
                    let v = ram[a];
                    ram[a] = v;
                }
                _ => {
                    for _ in 0..1 + r.below(6) {
                        let a = r.below(n - 600);
                        let l = r.below(512);
                        for b in &mut ram[a..a + l] {
                            *b = r.next() as u8;
                        }
                    }
                }
            }
            let want = fits_ref(&ram, &pend);
            hits += want as u32;
            assert_eq!(w.fits(&ram), want, "seed {seed} step {step}");
            if !want {
                assert_eq!(w.verify_clean(&ram), None, "seed {seed} step {step}: a union differs from its snapshot after no fit");
            }
            if aligned {
                assert_eq!(old.fits(&ram, &pend), want, "old, seed {seed} step {step}");
            }
            // As the table: a fit is followed by a rebuild most of the time (sometimes not, which must stay exact too).
            if want && r.below(3) != 0 {
                let e = plant.iter().position(|(e, c)| ram[*e..*e + c.len()] == c[..]).unwrap();
                ram[plant[e].0] ^= 0x5a;
                if !fits_ref(&ram, &pend) {
                    w = PendWatch::build_with(&ram, &pend, src);
                    old = OldCheck::build(&ram, &pend);
                }
            }
        }
        assert!(hits > 50, "seed {seed}: the planted contents fit {hits} times");
    }

    #[test]
    fn random_edits_give_the_same_answer_as_the_definition_and_the_old_check() {
        for seed in 1..=12u64 {
            run_random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15), true);
        }
    }

    #[test]
    fn unaligned_ends_hash_the_whole_last_word_like_the_table() {
        for seed in 1..=6u64 {
            run_random(seed.wrapping_mul(0x2545_f491_4f6c_dd1d), false);
        }
    }

    /// b118 R2: dense overlaps (unions of several ranges, nested and touching ranges, fits inside a union with or without a
    /// rebuild after them): the same answer as the definition and the old check at every step.
    #[test]
    fn overlapping_ranges_in_unions_give_the_same_answer_as_the_definition() {
        for seed in 1..=16u64 {
            run_random_in(seed.wrapping_mul(0x6a09_e667_f3bc_c909), seed % 2 == 0, 1 << 14, None);
        }
    }

    /// b120 P2: with the (fake) write watch, only unions with a written page are compared; the answers equal the definition and
    /// the old check at every step (also with several unions per page and ranges across pages: 1 << 14 .. 1 << 18 bytes).
    #[test]
    fn written_pages_give_the_same_answer_as_the_definition() {
        for seed in 1..=8u64 {
            run_random_in(seed.wrapping_mul(0x3c6e_f372_fe94_f82b), true, 1 << 16, Some(fake_poll));
            run_random_in(seed.wrapping_mul(0xa54f_f53a_5f1d_36f1), seed % 2 == 0, 1 << 14, Some(fake_poll));
            run_random_in(seed.wrapping_mul(0x510e_527f_ade6_82d1), seed % 2 == 1, 1 << 18, Some(fake_poll));
        }
    }

    /// b120 P2: a union without a written page is not compared; one written page compares only the unions on it; a fit before
    /// the last union makes the next check compare every union; a write the watch misses is caught by `verify_clean`.
    #[test]
    fn unwritten_unions_are_skipped_and_a_missed_write_shows_in_verify_clean() {
        fake_reset(7, None);
        FAKE.with(|f| f.borrow_mut().exact = true);
        let mut ram = vec![3u8; 8 * PAGE];
        let mut fit = ram[5 * PAGE..5 * PAGE + 64].to_vec();
        fit[8] = 4;
        let pend = [(100u32, 200, 1u64), (PAGE as u32 + 8, PAGE as u32 + 100, 2), (5 * PAGE as u32, 5 * PAGE as u32 + 64, fwd(BASIS, &fit)), (7 * PAGE as u32, 7 * PAGE as u32 + 40, 3)];
        let mut w = PendWatch::build_with(&ram, &pend, Some(fake_poll));
        assert_eq!(w.unions.len(), 4);
        assert!(!w.fits(&ram));
        assert_eq!(w.compared, 0, "nothing written");
        ram[PAGE + 50] = 9;
        assert!(!w.fits(&ram));
        assert_eq!(w.compared, 1, "only the union on page 1");
        ram[5 * PAGE + 8] = 4;
        ram[7 * PAGE + 4] = 1;
        assert!(w.fits(&ram) && fits_ref(&ram, &pend));
        assert_eq!(w.compared, 2, "the fit on page 5 ends the check before page 7");
        ram[5 * PAGE + 8] = 3;
        assert!(!w.fits(&ram));
        assert_eq!(w.compared, 6, "after a fit: every union");
        assert_eq!(w.verify_clean(&ram), None);
        // A missed write: the answer may stay right, but the self-check sees it.
        fake_reset(7, Some(7));
        FAKE.with(|f| f.borrow_mut().exact = true);
        let mut w = PendWatch::build_with(&ram, &pend, Some(fake_poll));
        ram[7 * PAGE + 4] = 2;
        assert!(!w.fits(&ram));
        assert_eq!(w.verify_clean(&ram), Some(7 * PAGE + 4));
    }

    /// b121 S3: random probe words (some on the pages of the ranges) and pending ranges through one (fake) poll: `stale` equals
    /// the definition (a probe differs, or `fits_ref`) at every step, with and without a rebuild after a true answer.
    fn run_probes(seed: u64, n: usize, src: Option<PollFn>) {
        fake_reset(seed, None);
        let mut r = Rng(seed);
        let mut ram: Vec<u8> = (0..n).map(|_| r.next() as u8).collect();
        let mut pend = Vec::new();
        for _ in 0..8 {
            let e = 4 * r.below(n / 4 - 600);
            pend.push((e as u32, (e + 4 * (1 + r.below(500))) as u32, r.next()));
        }
        let mut addrs: Vec<u32> = (0..64).map(|_| 4 * r.below(n / 4 - 1) as u32).collect();
        addrs.sort_unstable();
        addrs.dedup();
        let read = |ram: &[u8]| addrs.iter().map(|&a| (a, word(ram, a as usize) as u32)).collect::<Vec<_>>();
        let def = |ram: &[u8], probes: &[(u32, u32)]| probes.iter().any(|&(a, w)| word(ram, a as usize) as u32 != w) || fits_ref(ram, &pend);
        let mut probes = read(&ram);
        let mut w = PendWatch::build_probes(&ram, &pend, &probes, src);
        assert_eq!(w.ww.is_some(), src.is_some());
        let mut hits = 0;
        for step in 0..3000 {
            match r.below(6) {
                0 => {}
                1 | 2 => {
                    let a = addrs[r.below(addrs.len())] as usize + r.below(4);
                    ram[a] = r.next() as u8;
                }
                3 => {
                    // A probe word written with the same value (written page, no difference).
                    let a = addrs[r.below(addrs.len())] as usize;
                    let v = ram[a];
                    ram[a] = v;
                }
                _ => {
                    let a = r.below(n - 64);
                    for b in &mut ram[a..a + 1 + r.below(63)] {
                        *b = r.next() as u8;
                    }
                }
            }
            let want = def(&ram, &probes);
            hits += want as u32;
            assert_eq!(w.stale(&ram, &probes), want, "seed {seed} step {step}");
            if want && r.below(4) != 0 && !fits_ref(&ram, &pend) {
                probes = read(&ram);
                w = PendWatch::build_probes(&ram, &pend, &probes, src);
            }
        }
        assert!(hits > 50, "seed {seed}: {hits} true answers");
    }

    #[test]
    fn probes_through_the_poll_give_the_same_answer_as_the_definition() {
        for seed in 1..=8u64 {
            run_probes(seed.wrapping_mul(0x1f83_d9ab_fb41_bd6b), 1 << 16, Some(fake_poll));
            run_probes(seed.wrapping_mul(0x5be0_cd19_137e_2179), 1 << 14, Some(fake_poll));
            run_probes(seed.wrapping_mul(0x9b05_688c_2b3e_6c1f), 1 << 16, None);
        }
    }

    /// b121 S3: the first check reads every probe; then only the probes on written pages; a differing probe makes the next
    /// check read every probe; a probe write the watch misses is not seen (that is what ORACLE_STALE_CHECK=1 catches).
    #[test]
    fn probes_on_unwritten_pages_are_skipped() {
        fake_reset(11, None);
        FAKE.with(|f| f.borrow_mut().exact = true);
        let mut ram = vec![3u8; 8 * PAGE];
        let probes = [(PAGE as u32, 0x0303_0303u32), (PAGE as u32 + 8, 0x0303_0303), (3 * PAGE as u32, 0x0303_0303), (6 * PAGE as u32 + 4, 0x0303_0303)];
        let pend = [(5 * PAGE as u32, 5 * PAGE as u32 + 64, 1u64)];
        let mut w = PendWatch::build_probes(&ram, &pend, &probes, Some(fake_poll));
        assert_eq!((w.ww.as_ref().unwrap().p0, w.ww.as_ref().unwrap().p1), (1, 7), "the span covers the probes");
        assert!(!w.stale(&ram, &probes));
        assert_eq!(w.probes_read, 4, "first check: every probe");
        assert!(!w.stale(&ram, &probes));
        assert_eq!(w.probes_read, 4, "nothing written: no probe read");
        ram[PAGE + 100] = 9;
        assert!(!w.stale(&ram, &probes));
        assert_eq!(w.probes_read, 6, "page 1: its two probes");
        ram[3 * PAGE + 1] = 9;
        assert!(w.stale(&ram, &probes));
        assert_eq!(w.probes_read, 7);
        ram[3 * PAGE + 1] = 3;
        assert!(!w.stale(&ram, &probes));
        assert_eq!(w.probes_read, 11, "after a differing probe: every probe");
        assert_eq!(w.compared, 1, "and every union");
        // A missed write: page 6 never reported.
        fake_reset(11, Some(6));
        FAKE.with(|f| f.borrow_mut().exact = true);
        let mut w = PendWatch::build_probes(&ram, &pend, &probes, Some(fake_poll));
        assert!(!w.stale(&ram, &probes));
        ram[6 * PAGE + 4] = 1;
        assert!(!w.stale(&ram, &probes), "the watch hides it");
        fake_reset(11, None);
        let mut w = PendWatch::build_probes(&ram, &pend, &probes, Some(fake_poll));
        assert!(w.stale(&ram, &probes), "the first check after a build reads every probe");
    }

    /// b118 R2: the unions of the build (overlapping and touching ranges share one; a gap starts a new one) and the snapshot.
    #[test]
    fn ranges_that_overlap_or_touch_share_one_snapshot() {
        let ram: Vec<u8> = (0..4096u32).map(|i| (i * 7 + 3) as u8).collect();
        let pend = [(400u32, 800, 1u64), (0, 100, 2), (96, 200, 3), (200, 300, 4), (0, 100, 5), (1000, 1004, 6), (500, 600, 7)];
        let w = PendWatch::build(&ram, &pend, &[]);
        assert!(w.ww.is_none(), "an ordinary Vec is not write-watched");
        let spans: Vec<_> = w.unions.iter().map(|u| (u.s, u.len, u.r1 - u.r0)).collect();
        assert_eq!(spans, [(0, 300, 3), (400, 400, 2), (1000, 4, 1)]);
        assert_eq!(w.snap.len(), 704, "each byte once");
        for r in &w.ranges {
            assert_eq!(w.snap[r.off..r.off + r.nw * 4], ram[r.e..r.e + r.nw * 4], "range at {}", r.e);
        }
    }

    /// b118 R2: in one union a range that changed but does not fit comes before one that fits: the answer is a fit and nothing
    /// of the union is written, so without a rebuild the next checks stay exact (and the first range's change is seen again).
    #[test]
    fn a_fit_later_in_a_union_leaves_the_earlier_ranges_unwritten() {
        let mut ram = vec![1u8; 8192];
        let mut fit = ram[2048..4096].to_vec();
        fit[1000] = 9;
        let pend = [(0u32, 4096, 11u64), (2048, 4096, fwd(BASIS, &fit))];
        let mut w = PendWatch::build(&ram, &pend, &[]);
        assert_eq!(w.unions.len(), 1);
        ram[100] = 5;
        ram[2048 + 1000] = 9;
        assert!(w.fits(&ram) && fits_ref(&ram, &pend));
        assert_eq!((w.ranges[0].fv, w.ranges[0].bv), (16, 0), "range 0 not written");
        assert_eq!(w.snap[100], 1, "snapshot not written");
        ram[2048 + 1000] = 1;
        assert!(!w.fits(&ram) && !fits_ref(&ram, &pend));
        assert_eq!(w.snap[100], 5, "now written");
        ram[2048 + 1000] = 9;
        assert!(w.fits(&ram));
    }

    /// Changes at both ends, then only at the start, then only at the end: each check hashes only up to the meeting point.
    #[test]
    fn a_check_hashes_only_the_changed_blocks_and_the_meeting_point() {
        let mut ram = vec![7u8; 4096 * 4];
        let pend = [(0u32, 4096 * 4, 1u64)];
        let mut w = PendWatch::build(&ram, &pend, &[]);
        ram[5] = 1;
        assert!(!w.fits(&ram));
        assert_eq!((w.ranges[0].fv, w.ranges[0].bv), (1, 1), "a change in block 0: forward to its end");
        ram[4096 * 4 - 1] = 1;
        assert!(!w.fits(&ram));
        assert_eq!((w.ranges[0].fv, w.ranges[0].bv), (64, 64), "the last block: forward from the meeting point 1");
        ram[300 * 4] = 9;
        assert!(!w.fits(&ram));
        assert_eq!((w.ranges[0].fv, w.ranges[0].bv), (4, 4), "block 4 below the meeting point: backward from 64 to 4");
        assert!(!w.fits(&ram), "nothing changed");
        let want = hash_ram(&ram, 0, 4096 * 4);
        let pend2 = [(0u32, 4096 * 4, 1u64), (0, 4096 * 4, want ^ 1)];
        let mut w2 = PendWatch::build(&ram, &pend2, &[]);
        ram[100] ^= 3;
        assert_eq!(w2.fits(&ram), fits_ref(&ram, &pend2));
        assert!(w.bytes() >= 4096 * 4);
    }
}

/// b124 W: the poll runs and page indexes against the one span and scans of b121 (`build_mode`), `need_runs`.
#[cfg(test)]
#[path = "stale_ww_tests.rs"]
mod ww_tests;
