//! b124 W: tests of the poll runs and page indexes of the pending check. The b124 watch (`need_runs` runs, `probe_written_ix`,
//! `fits_written_ix`) and the b121 watch (one span, the scans; = ORACLE_WW_SEGS=0) built on the same RAM give the same answers
//! as the definition, compare the same unions and read the same probes at every step; the union index walk equals the scan
//! for any page list; `need_runs` covers every watched page and splits only at wide gaps.

use super::*;
use std::cell::RefCell;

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

/// An exact fake write watch shared by every reader of the thread, with the epoch rule of `crate::mem::ww::Hub`: a page counts
/// as written (stamped with the poll's epoch) when its bytes changed since the previous poll that covered it; a reader gets
/// the pages of its runs stamped after its own last poll.
#[derive(Default)]
struct Fake {
    prev: Vec<u8>,
    epoch: u64,
    wr: Vec<u64>,
}

thread_local! {
    static F: RefCell<Fake> = RefCell::new(Fake::default());
}

fn fake_new() {
    F.with(|f| *f.borrow_mut() = Fake::default());
}

fn poll(ram: &[u8], segs: &[(usize, usize)], seen: &mut u64, out: &mut Vec<u32>) -> bool {
    assert!(!segs.is_empty() && segs.iter().all(|&(a, b)| a < b) && segs.windows(2).all(|w| w[0].1 < w[1].0), "runs {segs:?}");
    F.with(|f| {
        let f = &mut *f.borrow_mut();
        let np = ram.len().div_ceil(PAGE);
        if f.prev.len() != ram.len() {
            (f.prev, f.wr) = (ram.to_vec(), vec![0; np]);
        }
        f.epoch += 1;
        for p in segs.iter().flat_map(|&(a, b)| a..b) {
            let r = p * PAGE..((p + 1) * PAGE).min(ram.len());
            if ram[r.clone()] != f.prev[r.clone()] {
                f.wr[p] = f.epoch;
                f.prev[r.clone()].copy_from_slice(&ram[r]);
            }
        }
        out.extend(segs.iter().flat_map(|&(a, b)| a..b).filter(|&p| f.wr[p] > *seen).map(|p| p as u32));
        *seen = f.epoch;
        true
    })
}

/// RAM of 512 pages with 1..4 clusters of watched ranges (dense one-page clusters with several unions per page, wide ones
/// with ranges across pages; empty ranges, unaligned ends, several hashes per range, a planted fitting content per range) and
/// probe words mostly in the clusters, some anywhere. Clusters far apart make several poll runs, close ones merge.
struct Scene {
    ram: Vec<u8>,
    pend: Vec<(u32, u32, u64)>,
    plant: Vec<(usize, Vec<u8>)>,
    addrs: Vec<u32>,
}

const NPAGES: usize = 512;

fn scene(r: &mut Rng) -> Scene {
    let n = NPAGES * PAGE;
    let ram: Vec<u8> = (0..n).map(|_| r.next() as u8).collect();
    let (mut pend, mut plant, mut addrs) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..1 + r.below(4) {
        let c = r.below(NPAGES - 4);
        let w = if r.below(3) == 0 { 1 } else { 1 + r.below(40) };
        for _ in 0..2 + r.below(10) {
            let nw = match r.below(5) {
                0 => 0,
                1 | 2 => 1 + r.below(16),
                _ => 1 + r.below(3000),
            };
            let e = (c * PAGE + 4 * r.below(w * PAGE / 4)).min(n - 4 * nw - 4) & !3;
            let en = if nw > 0 && r.below(4) == 0 { e + 4 * nw - 1 - r.below(3) } else { e + 4 * nw };
            if nw == 0 {
                pend.push((e as u32, en as u32, r.next()));
            } else {
                let fit: Vec<u8> = (0..4 * nw).map(|_| r.next() as u8).collect();
                pend.push((e as u32, en as u32, fwd(BASIS, &fit)));
                plant.push((e, fit));
            }
            for _ in 0..r.below(3) {
                pend.push((e as u32, en as u32, r.next()));
            }
        }
        for _ in 0..12 {
            addrs.push(((c * PAGE + 4 * r.below(w * PAGE / 4)).min(n - 4)) as u32);
        }
    }
    for _ in 0..6 {
        addrs.push(4 * r.below(n / 4 - 1) as u32);
    }
    addrs.sort_unstable();
    addrs.dedup();
    Scene { ram, pend, plant, addrs }
}

fn read(ram: &[u8], addrs: &[u32]) -> Vec<(u32, u32)> {
    addrs.iter().map(|&a| (a, word(ram, a as usize) as u32)).collect()
}

/// Both watches on the same RAM, `steps` random edits (planted fits, range bytes, probe words changed or rewritten with the
/// same value, bursts anywhere, writes on pages outside every poll run of the b124 watch): per step the same answer as the
/// definition, the same unions compared and probes read, `verify_clean` None after no fit; a true answer is followed by a
/// rebuild of both most of the time. Returns the true answers.
fn run_both(seed: u64, steps: usize) -> u32 {
    fake_new();
    let mut r = Rng(seed);
    let Scene { mut ram, pend, plant, addrs } = scene(&mut r);
    let n = ram.len();
    let keys: Vec<(u32, u32)> = pend.iter().map(|&(e, en, _)| (e, en)).collect();
    let mut probes = read(&ram, &addrs);
    let runs = need_runs(&keys, &probes, true);
    let outside: Vec<usize> = (0..NPAGES).filter(|&p| !runs.iter().any(|&(a, b)| (a..b).contains(&p))).collect();
    let def = |ram: &[u8], probes: &[(u32, u32)]| probes.iter().any(|&(a, w)| word(ram, a as usize) as u32 != w) || fits_ref(ram, &pend);
    let build = |ram: &[u8], probes: &[(u32, u32)]| {
        let old = PendWatch::build_mode(ram, &pend, probes, Some(poll), false);
        let new = PendWatch::build_mode(ram, &pend, probes, Some(poll), true);
        let (o, w) = (old.ww.as_ref().unwrap(), new.ww.as_ref().unwrap());
        assert!(o.pidx.is_empty() && o.uidx.is_empty() && o.segs.len() == 1, "b121: one span, no index");
        assert!(!w.pidx.is_empty() && !w.uidx.is_empty() && (w.p0, w.p1) == (o.p0, o.p1));
        (old, new)
    };
    assert!(!def(&ram, &probes));
    let (mut old, mut new) = build(&ram, &probes);
    let mut hits = 0;
    for step in 0..steps {
        match r.below(12) {
            0 => {}
            1 | 2 if !plant.is_empty() => {
                let (e, c) = &plant[r.below(plant.len())];
                ram[*e..*e + c.len()].copy_from_slice(c);
            }
            3 => {
                let p = keys[r.below(keys.len())];
                let a = (p.0 as usize + r.below((p.1.saturating_sub(p.0) as usize).max(1))).min(n - 1);
                ram[a] ^= 1 + r.below(255) as u8;
            }
            4 => {
                let a = addrs[r.below(addrs.len())] as usize + r.below(4);
                ram[a] = r.next() as u8;
            }
            5 => {
                let a = addrs[r.below(addrs.len())] as usize;
                let v = ram[a];
                ram[a] = v;
            }
            6 | 7 if !outside.is_empty() => {
                let p = outside[r.below(outside.len())];
                for _ in 0..1 + r.below(8) {
                    ram[p * PAGE + r.below(PAGE)] = r.next() as u8;
                }
            }
            _ => {
                for _ in 0..1 + r.below(4) {
                    let a = r.below(n - 600);
                    for b in &mut ram[a..a + 1 + r.below(512)] {
                        *b = r.next() as u8;
                    }
                }
            }
        }
        let want = def(&ram, &probes);
        hits += want as u32;
        // Mostly the build's own probe list (the index path); now and then a copy (another pointer: the scan of b121).
        let copy = (r.below(8) == 0).then(|| probes.clone());
        let pl: &[(u32, u32)] = copy.as_deref().unwrap_or(&probes[..]);
        assert_eq!(old.stale(&ram, pl), want, "b121 watch, seed {seed:#x} step {step}");
        assert_eq!(new.stale(&ram, pl), want, "b124 watch, seed {seed:#x} step {step}");
        assert_eq!((old.compared, old.probes_read), (new.compared, new.probes_read), "seed {seed:#x} step {step}");
        let w = new.ww.as_ref().unwrap();
        assert!(w.pages_in_uix() && w.pages_in_ix(), "the b124 watch's pages lie in its indexes");
        if !want {
            assert_eq!(old.verify_clean(&ram), None, "b121 watch, seed {seed:#x} step {step}");
            assert_eq!(new.verify_clean(&ram), None, "b124 watch, seed {seed:#x} step {step}");
        }
        if want && r.below(4) != 0 {
            for (e, c) in &plant {
                if ram[*e..*e + c.len()] == c[..] {
                    ram[*e] ^= 0x5a;
                }
            }
            if !fits_ref(&ram, &pend) {
                probes = read(&ram, &addrs);
                (old, new) = build(&ram, &probes);
            }
        }
    }
    hits
}

#[test]
fn the_b124_watch_answers_compares_and_reads_like_the_b121_watch() {
    let (mut hits, mut multi) = (0, 0);
    for seed in 1..=24u64 {
        let s = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        let mut r = Rng(s);
        let sc = scene(&mut r);
        let keys: Vec<(u32, u32)> = sc.pend.iter().map(|&(e, en, _)| (e, en)).collect();
        multi += (need_runs(&keys, &read(&sc.ram, &sc.addrs), true).len() > 1) as u32;
        hits += run_both(s, 1500);
    }
    assert!(hits > 24 * 30, "{hits} true answers");
    assert!(multi >= 8, "only {multi} scenes polled several runs");
}

/// A copy of a watch's comparable state (snapshot, checkpoints, the valid checkpoint bounds).
fn state(w: &PendWatch) -> (Vec<u8>, Vec<u64>, Vec<u64>, Vec<(usize, usize)>, u64) {
    (w.snap.clone(), w.fcp.clone(), w.bcp.clone(), w.ranges.iter().map(|r| (r.fv, r.bv)).collect(), w.compared)
}

/// `fits_written_ix` against `fits_written` on clones of one watch, with the written pages of each step plus random other pages
/// (dense, sparse, pages around and between the unions; all in the poll runs' bounds [p0, p1)): the same answer and the same
/// state after (snapshot, checkpoints, unions compared). `union_index` is checked against its definition.
#[test]
fn the_union_index_walk_equals_the_scan_for_any_page_list() {
    for seed in 1..=40u64 {
        let mut r = Rng(seed.wrapping_mul(0x2545_f491_4f6c_dd1d) | 1);
        let Scene { mut ram, pend, plant, addrs } = scene(&mut r);
        let keys: Vec<(u32, u32)> = pend.iter().map(|&(e, en, _)| (e, en)).collect();
        let runs = need_runs(&keys, &read(&ram, &addrs), true);
        let (p0, p1) = (runs[0].0, runs.last().unwrap().1);
        let mut w = PendWatch::build_mode(&ram, &pend, &[], None, true);
        let uidx = union_index(&w.unions, p0, p1);
        for p in p0..=p1 {
            let want = w.unions.iter().position(|u| union_last_page(u) >= p).unwrap_or(w.unions.len());
            assert_eq!(uidx[p - p0] as usize, want, "seed {seed} page {p}");
        }
        for step in 0..300 {
            let mut written = Vec::new();
            for _ in 0..r.below(4) {
                match r.below(3) {
                    0 if !plant.is_empty() => {
                        let (e, c) = &plant[r.below(plant.len())];
                        ram[*e..*e + c.len()].copy_from_slice(c);
                        written.extend(*e / PAGE..=(*e + c.len() - 1) / PAGE);
                    }
                    _ => {
                        let p = keys[r.below(keys.len())];
                        let a = (p.0 as usize + r.below((p.1.saturating_sub(p.0) as usize).max(1))).min(ram.len() - 1);
                        ram[a] ^= 1 + r.below(255) as u8;
                        written.push(a / PAGE);
                    }
                }
            }
            let extra = match r.below(4) {
                0 => 0,
                1 => 3,
                2 => 40,
                _ => p1 - p0,
            };
            for _ in 0..extra {
                written.push(p0 + r.below(p1 - p0));
            }
            let mut pages: Vec<u32> = written.into_iter().filter(|&p| p >= p0 && p < p1).map(|p| p as u32).collect();
            pages.sort_unstable();
            pages.dedup();
            let (mut a, mut b) = (w.clone(), w.clone());
            let fa = a.fits_written(&ram, false, &pages);
            let fb = b.fits_written_ix(&ram, false, &pages, &uidx, p0);
            assert_eq!(fa, fb, "seed {seed} step {step}");
            assert!(state(&a) == state(&b), "seed {seed} step {step}: the state after differs");
            assert_eq!(fa, fits_ref(&ram, &pend), "seed {seed} step {step}: the written pages cover every change");
            if fa {
                for (e, c) in &plant {
                    if ram[*e..*e + c.len()] == c[..] {
                        ram[*e] ^= 0x5a;
                    }
                }
                w = PendWatch::build_mode(&ram, &pend, &[], None, true);
            } else {
                w = a;
            }
        }
    }
}

/// `need_runs`: ascending, disjoint and not touching; every page of a range's words and of a probe word in a run; each run
/// starts and ends on such a page; narrow: split only where more than `GAP` unneeded pages lie between, else one run from the
/// first to the last needed page. Empty and reversed ranges add nothing.
#[test]
fn need_runs_cover_every_watched_page_and_split_only_at_wide_gaps() {
    // R&C2 as measured: boot code probes, the overlay, 314 pages between them.
    let ranges = [(0x115200u32, 0x115300u32), (0x26e000, 0x26e010), (0x300000, 0x300000), (0x400000, 0x3ff000)];
    let probes = [(0x133ba8u32, 0u32), (0x26e004, 0)];
    assert_eq!(need_runs(&ranges, &probes, true), [(0x115, 0x134), (0x26e, 0x26f)]);
    assert_eq!(need_runs(&ranges, &probes, false), [(0x115, 0x26f)]);
    assert_eq!(need_runs(&[], &[(0xffe, 0)], true), [(0, 2)], "a word across a page end needs both pages");
    assert!(need_runs(&[(8, 8)], &[], true).is_empty());
    let mut r = Rng(0x5be0_cd19_137e_2179);
    for case in 0..400 {
        let span = [64usize, 512, 8192][case % 3] * PAGE;
        let ranges: Vec<(u32, u32)> = (0..r.below(20))
            .map(|_| {
                let e = r.below(span - 20000) as u32;
                let en = if r.below(6) == 0 { e.saturating_sub(r.below(8) as u32) } else { e + r.below(16000) as u32 };
                (e, en)
            })
            .collect();
        let probes: Vec<(u32, u32)> = (0..r.below(20)).map(|_| (r.below(span - 4) as u32, 0)).collect();
        let mut need = std::collections::BTreeSet::new();
        for &(e, en) in &ranges {
            let nw = (en.saturating_sub(e) as usize).div_ceil(4);
            if nw > 0 {
                need.extend(e as usize / PAGE..=(e as usize + 4 * nw - 1) / PAGE);
            }
        }
        for &(a, _) in &probes {
            need.extend(a as usize / PAGE..=(a as usize + 3) / PAGE);
        }
        for narrow in [false, true] {
            let runs = need_runs(&ranges, &probes, narrow);
            if need.is_empty() {
                assert!(runs.is_empty());
                continue;
            }
            assert!(runs.iter().all(|&(a, b)| a < b) && runs.windows(2).all(|w| w[0].1 < w[1].0), "case {case}: {runs:?}");
            for &p in &need {
                assert!(runs.iter().any(|&(a, b)| (a..b).contains(&p)), "case {case}: page {p} not polled: {runs:?}");
            }
            for &(a, b) in &runs {
                assert!(need.contains(&a) && need.contains(&(b - 1)), "case {case}: run ({a}, {b}) ends on an unneeded page");
                let inside: Vec<usize> = need.range(a..b).copied().collect();
                assert!(!narrow || inside.windows(2).all(|w| w[1] - w[0] <= GAP + 1), "case {case}: a gap above GAP inside ({a}, {b})");
            }
            if narrow {
                assert!(runs.windows(2).all(|w| w[1].0 - w[0].1 > GAP), "case {case}: runs split at a small gap: {runs:?}");
            } else {
                assert_eq!(runs, [(*need.first().unwrap(), *need.last().unwrap() + 1)]);
            }
        }
    }
}
