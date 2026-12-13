//! b124 W: tests of `Hub::poll_since_segs`: several page runs in one poll, and the `out` list taken from the poll's own stamps
//! (`got`) when no other poll ran since the reader's last one. Every poll is checked against the scan of b120.

use super::*;

/// One poll of `segs` for a reader, checked: `out` equals the scan of b120 (the run pages stamped after the reader's last poll),
/// strictly ascending, appended to what `out` held. Returns the pages and whether the poll's own list (`got`) was used.
fn poll_checked(h: &mut Hub, ram: &[u8], segs: &[(usize, usize)], hot_ok: bool, seen: &mut u64) -> (Vec<u32>, bool) {
    let before = *seen;
    let alone = before == h.epoch;
    let mut out = vec![0xdead_beef];
    assert!(h.poll_since_segs(ram, segs, hot_ok, seen, &mut out), "segs {segs:?}");
    assert_eq!(out.remove(0), 0xdead_beef, "appended, not replaced");
    assert_eq!(*seen, h.epoch);
    let lim = h.wr.len().min(ram.len() / PAGE);
    let scan: Vec<u32> = segs.iter().flat_map(|&(a, b)| a..b.min(lim)).filter(|&p| h.wr[p] > before).map(|p| p as u32).collect();
    assert_eq!(out, scan, "segs {segs:?} hot_ok {hot_ok} alone {alone} got_ok {}", h.got_ok);
    assert!(out.windows(2).all(|w| w[0] < w[1]), "{out:?}");
    (out, alone && h.got_ok)
}

/// Runs that overlap, go backwards or are all empty (also after clamping to the hub) are refused before any poll: false, and
/// the epoch, the reader's `seen` and `out` stay as they were.
#[test]
fn runs_that_overlap_or_go_backwards_or_are_empty_are_refused() {
    let ram = vec![0u8; 16 * PAGE];
    let mut h = Hub::new(16);
    let (mut seen, mut out) = (0u64, Vec::new());
    let bad: [&[(usize, usize)]; 8] = [&[], &[(2, 9), (5, 12)], &[(10, 12), (2, 4)], &[(5, 5)], &[(3, 2)], &[(20, 30)], &[(2, 9), (8, 9)], &[(4, 6), (4, 6)]];
    for segs in bad {
        let e = h.epoch;
        assert!(!h.poll_since_segs(&ram, segs, true, &mut seen, &mut out), "{segs:?}");
        assert_eq!((h.epoch, seen, out.len()), (e, 0, 0), "{segs:?}");
    }
    // Touching runs, an empty run between them and a run clamped at the hub's end are fine.
    let (o, _) = poll_checked(&mut h, &ram, &[(1, 3), (3, 3), (3, 5), (14, 40)], false, &mut seen);
    assert!(o.iter().all(|&p| (1..5).contains(&p) || (14..16).contains(&p)), "{o:?}");
}

/// Memory without a write watch (a Vec): every call fails, so every run page counts as written (`fill`) at every poll, and the
/// poll's own list equals the scan, for one reader alone and with a second reader in between.
#[test]
fn a_failed_call_reports_every_run_page_through_both_lists() {
    let ram = vec![0u8; 16 * PAGE];
    let segs = [(1, 3), (4, 4), (4, 6), (10, 16)];
    for re in [1u64, 4] {
        let mut h = Hub { reset_every: re, ..Hub::new(16) };
        let (mut sa, mut sb) = (0u64, 0u64);
        let (mut fast, mut slow) = (0, 0);
        for round in 0..12 {
            let (out, f) = poll_checked(&mut h, &ram, &segs, true, &mut sa);
            (fast, slow) = (fast + f as u32, slow + !f as u32);
            assert_eq!(out, [1, 2, 4, 5, 10, 11, 12, 13, 14, 15], "round {round}");
            if round % 3 == 0 {
                let (out, _) = poll_checked(&mut h, &ram, &[(0, 16)], false, &mut sb);
                assert_eq!(out, (0..16).collect::<Vec<u32>>());
            }
        }
        assert!(fast > 0 && slow > 0, "both lists used: fast {fast} slow {slow}");
    }
}

#[cfg(windows)]
extern "system" {
    fn VirtualAlloc(addr: *mut u8, size: usize, ty: u32, prot: u32) -> *mut u8;
    fn VirtualFree(addr: *mut u8, size: usize, ty: u32) -> i32;
}

/// Real write-watched memory (64 pages; skipped where it cannot be made): reader A polls three runs every round (as the
/// pending check), B the whole span every 3rd round without hot_ok (as the mirror), C two other runs every 5th round with
/// hot_ok, with random writes in runs, gaps and outside every run. Every poll lists exactly the pages of the scan (the fast
/// list when the reader polled alone, the scan otherwise; both happen), every page written in its runs since the reader's last
/// poll, and never a page that was never written. reset_every 1 (hot pages), 4 and 32.
#[cfg(windows)]
#[test]
fn several_runs_in_one_poll_list_the_scan_with_three_readers() {
    const N: usize = 64;
    let readers: [(&[(usize, usize)], bool, usize); 3] = [(&[(2, 9), (20, 21), (30, 50)], true, 1), (&[(0, N)], false, 3), (&[(0, 3), (9, 31)], true, 5)];
    for re in [1u64, 4, 32] {
        // MEM_COMMIT | MEM_RESERVE | MEM_WRITE_WATCH, PAGE_READWRITE.
        let p = unsafe { VirtualAlloc(std::ptr::null_mut(), N * PAGE, 0x1000 | 0x2000 | 0x20_0000, 4) };
        if p.is_null() {
            eprintln!("skipped: no write-watched memory on this host");
            return;
        }
        let ram = unsafe { std::slice::from_raw_parts_mut(p, N * PAGE) };
        let mut h = Hub { reset_every: re, ..Hub::new(N) };
        let mut seen = [0u64; 3];
        // The first polls: nothing written yet. A call that fails would report every page: then only the scan is checked.
        let mut works = true;
        for (i, &(segs, hot_ok, _)) in readers.iter().enumerate() {
            let (out, _) = poll_checked(&mut h, ram, segs, hot_ok, &mut seen[i]);
            works &= out.is_empty();
        }
        if !works {
            eprintln!("GetWriteWatch fails on this host: only the scan equality is checked");
        }
        let mut dirty = [[false; N]; 3];
        let (mut fast, mut slow) = (0u32, 0u32);
        let mut x = 0x9e37_79b9_7f4a_7c15u64 ^ re;
        let mut next = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        for round in 1..=300usize {
            // Pages 60..64 are never written.
            for _ in 0..next() % 6 {
                let pg = (next() % 60) as usize;
                ram[pg * PAGE + (next() % PAGE as u64) as usize] = round as u8;
                for d in &mut dirty {
                    d[pg] = true;
                }
            }
            for (i, &(segs, hot_ok, every)) in readers.iter().enumerate() {
                if round % every != 0 {
                    continue;
                }
                let (out, f) = poll_checked(&mut h, ram, segs, hot_ok, &mut seen[i]);
                (fast, slow) = (fast + f as u32, slow + !f as u32);
                assert!(out.iter().all(|&q| segs.iter().any(|&(a, b)| (a..b).contains(&(q as usize)))), "reader {i}: {out:?}");
                if works {
                    for &(a, b) in segs {
                        for q in a..b {
                            assert!(!dirty[i][q] || out.contains(&(q as u32)), "re {re} round {round} reader {i}: lost page {q}: {out:?}");
                        }
                    }
                    assert!(out.iter().all(|&q| q < 60), "re {re} round {round} reader {i}: a never-written page: {out:?}");
                }
                dirty[i] = [false; N];
            }
        }
        assert!(fast > 50 && slow > 50, "re {re}: fast {fast} slow {slow}");
        unsafe { VirtualFree(p, 0, 0x8000) };
    }
}
