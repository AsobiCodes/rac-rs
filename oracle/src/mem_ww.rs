//! b120 P2: one poller of the OS write watch of the write-watched RAM (`mem::watch`), shared by every reader of it: the pending
//! check of `rec::Table` (`rec/stale.rs`) and the picture thread's mirror (`Mem::mirror_to`, rac-rs `snap_pipe.rs`).
//!
//! The OS keeps a page "written" from any write (CPU stores of any thread, memcpy, kernel file reads) until a GetWriteWatch call
//! with WRITE_WATCH_FLAG_RESET, which reports and resets in one call. Every reset goes through `Hub::poll`, which stamps each page it
//! finds written with the poll's epoch (`wr`). A reader keeps the epoch of its own last poll (`seen`): the pages written since
//! then are exactly those with `wr > seen` among the pages it polls now (the first poll covering a page after a write still finds
//! it written: only a poll resets it). So two readers never take pages from each other.
//!
//! Hot pages (cost only, never an answer): the first write to a page after a reset costs a fault (~0.46 us on Windows 11, b120
//! `P2\wwbench.rs`). A page found written at `HOT_AFTER` polls in a row is no longer reset: it stays "written" and is reported
//! at every poll (its bytes are compared every check instead of faulting every check). Every `RETEST` polls the hot pages are
//! reset again, so a page that went quiet becomes cold.
//!
//! b124 W: a reader polls several page runs in one poll (`poll_segs`: one epoch, one call per run), and when no other poll ran
//! since its last one its `out` list is the pages this poll stamped (`Hub::got`) instead of a scan of every polled page.
//! Tests: `mem_ww_tests.rs`.

use std::sync::Mutex;

const PAGE: usize = 4096;
const PAGES: usize = super::RAM / PAGE;
const HOT_AFTER: u8 = 4;
const RETEST: u64 = 64;

#[cfg(windows)]
mod sys {
    extern "system" {
        pub fn GetWriteWatch(flags: u32, base: *mut u8, size: usize, addrs: *mut *mut u8, count: *mut usize, gran: *mut u32) -> u32;
    }
}

/// The poll state of one write-watched RAM (`HUB`; tests make their own over their own allocation).
pub(crate) struct Hub {
    epoch: u64,
    /// Polls with `hot_ok` (the readers that may leave pages hot): the RETEST rhythm counts only these (b121 A2 m3).
    hot_polls: u64,
    /// The RAM start this hub was made for (`watch::BASE`); a different RAM resets the page state (b121 A2 m2).
    base: usize,
    /// Per page: the epoch of the last poll that found it written (0: none since the RAM was made).
    wr: Vec<u64>,
    /// Per page: polls in a row that found it written; hot = not reset.
    streak: Vec<u8>,
    hot: Vec<bool>,
    addrs: Vec<usize>,
    /// b121 S3: hot_ok polls reset only every this many (`reset_every`; 1 = every poll, with the hot pages of b120).
    reset_every: u64,
    /// b124 W: the pages this poll stamped, ascending (`got_ok`: every reported page lay in its call's run, in order).
    got: Vec<u32>,
    got_ok: bool,
    /// b124 W: the clamped page runs of the current poll (a reused buffer).
    segs: Vec<(usize, usize)>,
}

/// b121 S3: ORACLE_WW_RESET_EVERY=N: a hot_ok poll (the pending check) is ONE GetWriteWatch over its span, with the reset flag
/// only at every N-th one. A page not reset stays "written" and is reported (stamped) at every poll until a reset: a superset of
/// the pages written since a reader's last poll, so exact (a page written after a reader's poll is reported by the next poll,
/// or stamped by the reset poll in between). Cuts the resets (TLB flushes) and the re-faults of the first write after each
/// N-fold, at the cost of compares on pages that stay reported. N = 1: build 120 (a reset every poll, hot pages).
fn reset_every() -> u64 {
    static N: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *N.get_or_init(|| std::env::var("ORACLE_WW_RESET_EVERY").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(RESET_EVERY).max(1))
}

/// The default of ORACLE_WW_RESET_EVERY (b121 S3b A/B, ee ms per field, 3 reps: Dobbo 0357 N=1 8.66 / N=8 8.40 / N=32 8.24,
/// Tabora 0342 6.02 / 6.07 / 5.37; ee kernel 0.53 / 0.46 / 0.37 and 0.88 / 0.58 / 0.42; bytes compared per check at N=64 only
/// ~10 KB; the poll itself ~30 us at N=1, ~17 us at N>=8).
const RESET_EVERY: u64 = 32;

static HUB: Mutex<Option<Hub>> = Mutex::new(None);

/// b124 W: micro bench of the GetWriteWatch call pattern (#[ignore]).
#[cfg(all(test, windows))]
#[path = "mem_ww_bench.rs"]
mod bench;

/// b124 W: tests of the several-run poll and its `out` list (`Hub::poll_since_segs`).
#[cfg(test)]
#[path = "mem_ww_tests.rs"]
mod tests_segs;

/// The watched RAM at `base` is freed (`watch::drop_ram`): the hub forgets it, so a new allocation at the same address rebases.
pub fn forget(base: usize) {
    let mut g = HUB.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(h) = g.as_mut() {
        h.forget(base);
    }
}

/// Whether `ram` is the write-watched RAM (`watch::new_ram` after `watch_next`).
pub fn watched(ram: &[u8]) -> bool {
    let b = super::watch::BASE.load(std::sync::atomic::Ordering::SeqCst);
    cfg!(windows) && b != 0 && ram.len() == super::RAM && ram.as_ptr() as usize == b
}

/// Polls pages [p0, p1) of the write-watched RAM `ram`, appends the pages written since the reader's last poll `seen` (ascending)
/// to `out` and moves `seen` to this poll. `hot_ok`: hot pages are not reset (else every page of the span is). False (nothing
/// done): `ram` is not the write-watched RAM; the reader must compare everything.
pub fn poll_since(ram: &[u8], p0: usize, p1: usize, hot_ok: bool, seen: &mut u64, out: &mut Vec<u32>) -> bool {
    poll_segs(ram, &[(p0, p1)], hot_ok, seen, out)
}

/// b124 W: `poll_since` over several page runs `segs` ([a, b), ascending, disjoint) in ONE poll (one epoch, one lock): a reader
/// that needs only some pages of a wide span (the pending check: code at 0x115000.. and the overlay at 0x26e000..) walks only
/// those (GetWriteWatch costs ~4.5 ns per page walked + ~0.5 us per call, `mem_ww_bench.rs`). False: `ram` is not the
/// write-watched RAM, or `segs` is empty or not ascending and disjoint (the reader must compare everything).
pub fn poll_segs(ram: &[u8], segs: &[(usize, usize)], hot_ok: bool, seen: &mut u64, out: &mut Vec<u32>) -> bool {
    if !watched(ram) {
        return false;
    }
    let mut g = HUB.lock().unwrap_or_else(|e| e.into_inner());
    let hub = g.get_or_insert_with(|| Hub { reset_every: reset_every(), ..Hub::new(PAGES) });
    hub.rebase(ram.as_ptr() as usize);
    hub.poll_since_segs(ram, segs, hot_ok, seen, out)
}

impl Hub {
    pub(crate) fn new(pages: usize) -> Hub {
        Hub {
            epoch: 0,
            hot_polls: 0,
            base: 0,
            wr: vec![0; pages],
            streak: vec![0; pages],
            hot: vec![false; pages],
            addrs: Vec::new(),
            reset_every: 1,
            got: Vec::new(),
            got_ok: true,
            segs: Vec::new(),
        }
    }

    /// The RAM at `base` was freed: a new allocation at the same address must rebase.
    pub(crate) fn forget(&mut self, base: usize) {
        if self.base == base {
            self.base = 0;
        }
    }

    /// A different watched RAM than the one this hub knows: forget the page state (stamps, streaks, hot flags). The epoch keeps
    /// counting, so a reader's old `seen` never lies above a stamp of the new RAM.
    pub(crate) fn rebase(&mut self, base: usize) {
        if self.base != base {
            self.base = base;
            self.hot_polls = 0;
            self.wr.fill(0);
            self.streak.fill(0);
            self.hot.fill(false);
        }
    }

    /// `poll_since` on this hub (`ram` must be write-watched memory of at least `p1` pages; not checked here).
    #[cfg(test)]
    pub(crate) fn poll_since(&mut self, ram: &[u8], p0: usize, p1: usize, hot_ok: bool, seen: &mut u64, out: &mut Vec<u32>) -> bool {
        self.poll_since_segs(ram, &[(p0, p1)], hot_ok, seen, out)
    }

    /// `poll_segs` on this hub. Every run is clamped to the hub and the RAM; empty runs are dropped.
    ///
    /// b124 W, `out` without the scan of every polled page: when no other poll ran since this reader's last one
    /// (`*seen == epoch` before this poll), the pages with `wr > seen` are exactly the pages this poll stamped (no stamp lies above
    /// the current epoch, and only this poll has an epoch above `seen`), which `got` lists in ascending order. Otherwise (another
    /// reader polled in between, or `got_ok` is false) the scan of b120.
    pub(crate) fn poll_since_segs(&mut self, ram: &[u8], segs: &[(usize, usize)], hot_ok: bool, seen: &mut u64, out: &mut Vec<u32>) -> bool {
        let lim = self.wr.len().min(ram.len() / PAGE);
        let mut runs = std::mem::take(&mut self.segs);
        runs.clear();
        let mut end = 0;
        for &(a, b) in segs {
            let b = b.min(lim);
            if a >= b {
                continue;
            }
            if a < end {
                // Not ascending and disjoint: a page could be stamped twice or listed twice.
                self.segs = runs;
                return false;
            }
            runs.push((a, b));
            end = b;
        }
        if runs.is_empty() {
            self.segs = runs;
            return false;
        }
        let alone = *seen == self.epoch;
        self.poll(ram, &runs, hot_ok);
        if alone && self.got_ok {
            out.extend_from_slice(&self.got);
        } else {
            for &(a, b) in &runs {
                out.extend((a..b).filter(|&p| self.wr[p] > *seen).map(|p| p as u32));
            }
        }
        self.segs = runs;
        *seen = self.epoch;
        true
    }

    /// One poll of the runs `segs`: one GetWriteWatch per run of pages with the same hot flag (cold runs with reset). Every page
    /// it stamps is also pushed to `got`.
    fn poll(&mut self, ram: &[u8], segs: &[(usize, usize)], hot_ok: bool) {
        self.epoch += 1;
        if hot_ok {
            self.hot_polls += 1;
        }
        self.got.clear();
        self.got_ok = true;
        let e = self.epoch;
        if hot_ok && self.reset_every > 1 {
            // b121 S3 (`reset_every`): no hot pages, one call per run, a reset at every N-th poll.
            let reset = self.hot_polls % self.reset_every == 0;
            for &(p0, p1) in segs {
                if !self.segment(ram, p0, p1, reset) {
                    self.fill(p0, p1);
                }
            }
            return;
        }
        for &(p0, p1) in segs {
            self.poll_hot(ram, p0, p1, hot_ok, e);
        }
    }

    /// A failed call: every page of [a, b) counts as written (more compares, never a miss).
    fn fill(&mut self, a: usize, b: usize) {
        let e = self.epoch;
        self.wr[a..b].fill(e);
        self.got.retain(|&p| (p as usize) < a);
        self.got.extend((a..b).map(|p| p as u32));
    }

    /// One run [p0, p1) of a poll with the hot pages of b120 (`reset_every` 1, or a reader without `hot_ok`).
    fn poll_hot(&mut self, ram: &[u8], p0: usize, p1: usize, hot_ok: bool, e: u64) {
        if hot_ok && self.hot_polls % RETEST == 0 {
            for p in p0..p1 {
                (self.hot[p], self.streak[p]) = (false, 0);
            }
        }
        let mut a = p0;
        while a < p1 {
            let hot = hot_ok && self.hot[a];
            let b = (a + 1..p1).find(|&q| (hot_ok && self.hot[q]) != hot).unwrap_or(p1);
            if !self.segment(ram, a, b, !hot) {
                // The call failed: every page of the run counts as written (more compares, never a miss).
                self.fill(a, b);
            }
            a = b;
        }
        for p in p0..p1 {
            if self.wr[p] == e {
                self.streak[p] = self.streak[p].saturating_add(1);
                self.hot[p] |= self.streak[p] >= HOT_AFTER;
            } else {
                self.streak[p] = 0;
            }
        }
    }

    /// GetWriteWatch over pages [a, b) (`reset`: WRITE_WATCH_FLAG_RESET); stamps the pages it reports and pushes them to `got`
    /// (a page outside [a, b) or out of order clears `got_ok`). False: the call failed.
    #[cfg(windows)]
    fn segment(&mut self, ram: &[u8], a: usize, b: usize, reset: bool) -> bool {
        let n = b - a;
        self.addrs.resize(n, 0);
        let (mut cnt, mut gran) = (n, 0u32);
        let base = ram.as_ptr() as usize;
        // SAFETY: [a, b) pages lie inside `ram` (`poll_since_segs` clamps every run); the OS only reads the region and writes `addrs[..n]`.
        let r = unsafe { sys::GetWriteWatch(reset as u32, (base + a * PAGE) as *mut u8, n * PAGE, self.addrs.as_mut_ptr() as *mut *mut u8, &mut cnt, &mut gran) };
        if r != 0 || gran != PAGE as u32 || cnt > n {
            return false;
        }
        for k in 0..cnt {
            let p = self.addrs[k].wrapping_sub(base) / PAGE;
            if p < self.wr.len() {
                self.wr[p] = self.epoch;
            }
            self.stamped(p, a, b);
        }
        true
    }

    /// `got` bookkeeping of one page reported by the call over [a, b).
    #[inline]
    fn stamped(&mut self, p: usize, a: usize, b: usize) {
        if p >= a && p < b && self.got.last().map_or(true, |&l| (l as usize) < p) {
            self.got.push(p as u32);
        } else {
            self.got_ok = false;
        }
    }

    #[cfg(not(windows))]
    fn segment(&mut self, _ram: &[u8], _a: usize, _b: usize, _reset: bool) -> bool {
        false
    }

    #[cfg(test)]
    pub(crate) fn hot_pages(&self) -> usize {
        self.hot.iter().filter(|&&h| h).count()
    }
}

/// The number of hot pages of the shared hub (ORACLE_STALE_STATS).
pub fn hot_pages() -> usize {
    HUB.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(0, |h| h.hot.iter().filter(|&&x| x).count())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    extern "system" {
        fn VirtualAlloc(addr: *mut u8, size: usize, ty: u32, prot: u32) -> *mut u8;
        fn VirtualFree(addr: *mut u8, size: usize, ty: u32) -> i32;
    }

    /// Real write-watched memory (64 pages): every written page is reported once to each reader, also when another reader polled
    /// (and reset) it in between, also when it turned hot (no more resets), and an unwritten page never.
    #[test]
    fn two_readers_see_every_write_once_and_hot_pages_keep_reporting() {
        const N: usize = 64;
        let p = unsafe { VirtualAlloc(std::ptr::null_mut(), N * PAGE, 0x1000 | 0x2000 | 0x20_0000, 4) };
        assert!(!p.is_null());
        let ram = unsafe { std::slice::from_raw_parts_mut(p, N * PAGE) };
        let mut h = Hub::new(N);
        let (mut sa, mut sb) = (0u64, 0u64);
        let mut out = Vec::new();
        assert!(h.poll_since(ram, 0, N, true, &mut sa, &mut out));
        assert!(h.poll_since(ram, 0, N, true, &mut sb, &mut out));
        for round in 0..200usize {
            // Page 3 every round (turns hot), page 10 + round % 5 now and then, page 40 never.
            ram[3 * PAGE + round % 4000] = round as u8;
            let other = 10 + round % 5;
            if round % 3 == 0 {
                ram[other * PAGE + 8] = 1;
            }
            out.clear();
            assert!(h.poll_since(ram, 0, N, true, &mut sa, &mut out));
            assert!(out.contains(&3), "round {round}: {out:?}");
            assert_eq!(out.contains(&(other as u32)), round % 3 == 0, "round {round}: {out:?}");
            assert!(!out.contains(&40));
            if round % 7 == 0 {
                // Reader B every 7th round: everything written since its last poll (pages A's polls reset in between too).
                out.clear();
                assert!(h.poll_since(ram, 0, N, false, &mut sb, &mut out));
                assert!(out.contains(&3) && !out.contains(&40), "round {round}: {out:?}");
                if round >= 7 {
                    let want: Vec<u32> = (10..15).filter(|q| (round - 6..=round).any(|r| r % 3 == 0 && 10 + r % 5 == *q as usize)).collect();
                    for q in want {
                        assert!(out.contains(&q), "round {round}: B lost page {q}: {out:?}");
                    }
                }
            }
        }
        assert!(h.hot_pages() >= 1);
        unsafe { VirtualFree(p, 0, 0x8000) };
    }

    /// b121 S3: with `reset_every` N a written page is reported at every hot_ok poll until the N-th one resets it, then no more;
    /// a reader that polls more rarely (with or without hot_ok) still sees every write since its last poll.
    #[test]
    fn a_page_stays_reported_until_a_reset_poll_and_no_reader_misses_a_write() {
        const N: usize = 16;
        let p = unsafe { VirtualAlloc(std::ptr::null_mut(), N * PAGE, 0x1000 | 0x2000 | 0x20_0000, 4) };
        assert!(!p.is_null());
        let ram = unsafe { std::slice::from_raw_parts_mut(p, N * PAGE) };
        let mut h = Hub { reset_every: 4, ..Hub::new(N) };
        let (mut sa, mut sb) = (0u64, 0u64);
        let mut out = Vec::new();
        // hot_polls 1..=3 do not reset (a fresh committed page is reported only once written; a written page then stays reported until a resetting poll), the 4th does.
        for _ in 0..4 {
            h.poll_since(ram, 0, N, true, &mut sa, &mut out);
        }
        h.poll_since(ram, 0, N, false, &mut sb, &mut out);
        ram[5 * PAGE] = 1;
        for k in 1..=8u64 {
            out.clear();
            assert!(h.poll_since(ram, 0, N, true, &mut sa, &mut out));
            // Polls 5, 6, 7 keep reporting page 5; poll 8 (hot_polls 8) resets it after reporting; 9.. not.
            assert_eq!(out.contains(&5), k <= 4, "poll {k}: {out:?}");
            assert!(!out.contains(&9), "poll {k}: {out:?}");
        }
        out.clear();
        assert!(h.poll_since(ram, 0, N, false, &mut sb, &mut out));
        assert!(out.contains(&5), "the rare reader still sees it: {out:?}");
        // A write between two no-reset polls and a write right after a reset poll: both seen by the next poll.
        for round in 0..40usize {
            let pg = 1 + round % 14;
            ram[pg * PAGE + round] = round as u8;
            out.clear();
            assert!(h.poll_since(ram, 0, N, true, &mut sa, &mut out));
            assert!(out.contains(&(pg as u32)), "round {round}: {out:?}");
            if round % 5 == 0 {
                let want: Vec<u32> = (round.saturating_sub(4)..=round).map(|r| 1 + (r % 14) as u32).collect();
                out.clear();
                assert!(h.poll_since(ram, 0, N, false, &mut sb, &mut out));
                if round > 0 {
                    for q in want {
                        assert!(out.contains(&q), "round {round}: B lost page {q}: {out:?}");
                    }
                }
            }
        }
        assert_eq!(h.hot_pages(), 0, "no hot pages with reset_every > 1");
        unsafe { VirtualFree(p, 0, 0x8000) };
    }

    /// m2: a hub told about another RAM forgets hot pages and stamps; the epoch keeps counting.
    #[test]
    fn rebase_forgets_hot_pages_and_keeps_the_epoch() {
        let mut h = Hub::new(8);
        h.rebase(0x1000);
        h.hot[2] = true;
        h.streak[2] = 9;
        h.wr[2] = 5;
        h.epoch = 7;
        h.rebase(0x1000);
        assert_eq!(h.hot_pages(), 1);
        h.rebase(0x2000);
        assert_eq!((h.hot_pages(), h.streak[2], h.wr[2], h.epoch), (0, 0, 0, 7));
    }

    /// b122 A3: after the RAM is freed (`forget`), a new allocation at the same address rebases.
    #[test]
    fn forget_makes_a_reused_address_rebase() {
        let mut h = Hub::new(8);
        h.rebase(0x1000);
        h.hot[2] = true;
        h.forget(0x2000);
        h.rebase(0x1000);
        assert_eq!(h.hot_pages(), 1);
        h.forget(0x1000);
        h.rebase(0x1000);
        assert_eq!(h.hot_pages(), 0);
    }

    /// m3: only hot_ok polls count toward the retest, so other readers' polls cannot shift it.
    #[test]
    fn retest_counts_only_hot_ok_polls() {
        const N: usize = 8;
        let p = unsafe { VirtualAlloc(std::ptr::null_mut(), N * PAGE, 0x1000 | 0x2000 | 0x20_0000, 4) };
        let ram = unsafe { std::slice::from_raw_parts_mut(p, N * PAGE) };
        let mut h = Hub::new(N);
        let (mut sa, mut sb) = (0u64, 0u64);
        let mut out = Vec::new();
        for _ in 0..HOT_AFTER {
            ram[PAGE] ^= 1;
            h.poll_since(ram, 0, N, true, &mut sa, &mut out);
        }
        assert!(h.hot[1]);
        // Many mirror-style polls in between do not advance the retest.
        for _ in 0..3 * RETEST {
            h.poll_since(ram, 0, N, false, &mut sb, &mut out);
        }
        assert!(h.hot[1]);
        // The RETEST-th hot_ok poll resets it (the page is not written any more).
        let have = h.hot_polls;
        for _ in have..RETEST {
            h.poll_since(ram, 0, N, true, &mut sa, &mut out);
        }
        assert!(!h.hot[1]);
        unsafe { VirtualFree(p, 0, 0x8000) };
    }
}
