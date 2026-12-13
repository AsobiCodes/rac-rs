//! Build 123 V: proofs and a micro bench for the VU0 AOT runs with the VI registers in place (`vu0_prog*.rs`, the
//! generator change is in b123\V\gen\vu0gen.py). The before side is the frozen build 122 code (`vu0_old_*.rs`, test
//! only: `vu0_prog0_run_old` etc., the VI registers copied in and out per run).
//!
//! - `inplace_runs_match_build122_runs`: old and new run from the same random VU0 state (wild values too: exponent 255,
//!   denormals, any VI bits) must leave the same VF / VI / ACC / data memory / coverage and return the same
//!   (cycles, pairs, last pc, parked).
//! - `native_runs_match_interpreter_in_diff_mode`: VU0AOT=diff (`vu0_exec_diff`) over every entry of the four programs
//!   from game-like random states: 0 differences.
//! - `bench_vu0_runs` (`--ignored --nocapture`): ns per run, old vs new, per entry.
use super::*;
use std::hint::black_box;
use std::time::Instant;

type RunFn = for<'a> fn(&'a mut Cpu, u32) -> Result<(u64, u64, usize, bool), String>;

struct Pg {
    name: &'static str,
    /// The low program placed at micro address 0 (prog9hi sits at its BASE in every machine).
    low: &'static [u8],
    entries: &'static [usize],
    node: fn(usize) -> Option<u32>,
    /// The register the entry's wait loop tests (`park_reg`), None for an entry that is not a wait loop.
    park: fn(usize) -> Option<usize>,
    /// [COV = false, COV = true]
    new: [RunFn; 2],
    old: Option<[RunFn; 2]>,
}

fn progs() -> Vec<Pg> {
    let p0_new: [RunFn; 2] = [|c: &mut Cpu, n: u32| c.vu0_prog0_run::<false>(n), |c: &mut Cpu, n: u32| c.vu0_prog0_run::<true>(n)];
    let p0_old: [RunFn; 2] = [|c: &mut Cpu, n: u32| c.vu0_prog0_run_old::<false>(n), |c: &mut Cpu, n: u32| c.vu0_prog0_run_old::<true>(n)];
    let p1_new: [RunFn; 2] = [|c: &mut Cpu, n: u32| c.vu0_prog1_run::<false>(n), |c: &mut Cpu, n: u32| c.vu0_prog1_run::<true>(n)];
    let p1b_new: [RunFn; 2] = [|c: &mut Cpu, n: u32| c.vu0_prog1b_run::<false>(n), |c: &mut Cpu, n: u32| c.vu0_prog1b_run::<true>(n)];
    let p1b_old: [RunFn; 2] = [|c: &mut Cpu, n: u32| c.vu0_prog1b_run_old::<false>(n), |c: &mut Cpu, n: u32| c.vu0_prog1b_run_old::<true>(n)];
    let hi_new: [RunFn; 2] = [|c: &mut Cpu, n: u32| c.vu0_prog9hi_run::<false>(n), |c: &mut Cpu, n: u32| c.vu0_prog9hi_run::<true>(n)];
    let hi_old: [RunFn; 2] = [|c: &mut Cpu, n: u32| c.vu0_prog9hi_run_old::<false>(n), |c: &mut Cpu, n: u32| c.vu0_prog9hi_run_old::<true>(n)];
    vec![
        Pg {
            name: "prog0",
            low: &crate::vu0_prog0::PROG0,
            entries: &[0x000, 0x888, 0x908, 0x968, 0x0f0, 0x1c8, 0x2f0, 0x418, 0x560, 0x6a8, 0x780, 0x858],
            node: crate::vu0_prog0::entry_node,
            park: crate::vu0_prog0::park_reg,
            new: p0_new,
            old: Some(p0_old),
        },
        Pg { name: "prog1", low: &crate::vu0_prog1::PROG1, entries: &[0x000, 0x160, 0x2c0, 0x420], node: crate::vu0_prog1::entry_node, park: crate::vu0_prog1::park_reg, new: p1_new, old: None },
        Pg {
            name: "prog1b",
            low: &crate::vu0_prog1b::PROG1B,
            entries: &[0x000, 0x160, 0x2c0, 0x420, 0x580],
            node: crate::vu0_prog1b::entry_node,
            park: crate::vu0_prog1b::park_reg,
            new: p1b_new,
            old: Some(p1b_old),
        },
        Pg { name: "prog9hi", low: &crate::vu0_prog0::PROG0, entries: &[0xc80, 0xc90, 0xd18], node: crate::vu0_prog9hi::entry_node, park: crate::vu0_prog9hi::park_reg, new: hi_new, old: Some(hi_old) },
    ]
}

/// A machine whose micro memory holds `low` at 0 and prog9hi at its BASE, verdict taken, native code on.
fn machine(low: &[u8]) -> Cpu {
    let mut c = Cpu::new(crate::mem::Mem::new());
    c.vu0_aot = Vu0Aot { mode: MODE_ON, ..Default::default() };
    c.vu0_aot.cov = vec![0; crate::vu0_prog0::NODES.max(crate::vu0_prog1::NODES).max(crate::vu0_prog1b::NODES).max(crate::vu0_prog9hi::NODES)];
    c.mem.vu0m.fill(0);
    c.mem.vu0m[..low.len()].copy_from_slice(low);
    let (b, p9) = (crate::vu0_prog9hi::BASE, &crate::vu0_prog9hi::PROG9HI);
    c.mem.vu0m[b..b + p9.len()].copy_from_slice(&p9[..]);
    c.mem.vu0m_gen = c.mem.vu0m_gen.wrapping_add(1);
    c.vu0_aot.checked = false;
    c.vu0_aot_check();
    c
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn u32(&mut self) -> u32 {
        (self.next() >> 32) as u32
    }
    fn below(&mut self, n: u32) -> u32 {
        ((self.u32() as u64 * n as u64) >> 32) as u32
    }
    /// A float's bits: mostly normal numbers near 1, some signed zeros and denormals; `wild` adds exponent-255
    /// patterns and any bits.
    fn float(&mut self, wild: bool) -> u32 {
        let r = self.below(100);
        let s = self.u32() & 0x8000_0000;
        let m = self.u32() & 0x7f_ffff;
        if r < 5 {
            s
        } else if r < 10 {
            s | m
        } else if wild && r < 16 {
            s | 0x7f80_0000 | m
        } else if wild && r < 22 {
            self.u32()
        } else {
            s | (118 + self.below(18)) << 23 | m
        }
    }
}

/// A random VU0 state. Tame (game-like): VF00 = (0, 0, 0, 1), VI00 = 0, small VI loop / address values, special
/// registers clear but R / I / Q; wild: any bits everywhere (the old / new compare only).
fn randomize(c: &mut Cpu, r: &mut Rng, wild: bool) {
    for k in 0..32 {
        for l in 0..4 {
            c.vf[k][l] = r.float(wild);
        }
    }
    for l in 0..4 {
        c.vacc[l] = r.float(wild);
    }
    for k in 0..c.mem.vu0d.len() / 4 {
        let v = r.float(wild);
        c.mem.vu0d[4 * k..4 * k + 4].copy_from_slice(&v.to_le_bytes());
    }
    c.vi = [0; 32];
    if wild {
        for k in 0..32 {
            c.vi[k] = if k < 16 && r.below(2) == 0 { r.u32() & 0xffff } else { r.u32() };
        }
        c.vi[29] = 0;
    } else {
        c.vf[0] = [0, 0, 0, 0x3f80_0000];
        for k in 1..16 {
            c.vi[k] = r.below(48);
        }
        c.vi[20] = r.u32() & 0x7f_ffff;
        c.vi[21] = r.float(false);
        c.vi[22] = r.float(false);
    }
    c.vu0_stats = [0; 6];
}

/// b124 m1: a wait-loop entry leaves its wait only when `vi[r]` equals `vi[0]` (low 16 bits); random VI hits that in about
/// 1 of 48 tame states, so for 3 of 4 `seed`s the register is set to `vi[0]` and the run goes past the wait.
/// Returns whether the entry is released.
fn release_wait(c: &mut Cpu, pg: &Pg, pc: usize, seed: u32) -> bool {
    match (pg.park)(pc) {
        Some(r) if seed % 4 != 0 => {
            c.vi[r] = c.vi[0];
            true
        }
        Some(r) => (c.vi[r] as u16) == (c.vi[0] as u16),
        None => true,
    }
}

/// First difference between two VU0 states (VI only when `with_vi`), or None.
fn state_diff(a: &VuState, b: &VuState, with_vi: bool) -> Option<String> {
    for r in 0..32 {
        if a.vf[r] != b.vf[r] {
            return Some(format!("vf{r} {:08x?} vs {:08x?}", a.vf[r], b.vf[r]));
        }
        if with_vi && a.vi[r] != b.vi[r] {
            return Some(format!("vi{r} {:08x} vs {:08x}", a.vi[r], b.vi[r]));
        }
    }
    if a.vacc != b.vacc {
        return Some(format!("ACC {:08x?} vs {:08x?}", a.vacc, b.vacc));
    }
    if a.d != b.d {
        let k = (0..a.d.len()).find(|&k| a.d[k] != b.d[k]).unwrap();
        return Some(format!("data memory at {k:#x}"));
    }
    if a.stats != b.stats {
        return Some(format!("stats {:?} vs {:?}", a.stats, b.stats));
    }
    None
}

#[test]
fn inplace_runs_match_build122_runs() {
    let (mut runs, mut pairs_all, mut parked_n, mut errs) = (0u64, 0u64, 0u64, 0u64);
    let mut real: std::collections::BTreeMap<(&'static str, usize), u64> = Default::default();
    for pg in progs() {
        let Some(old) = pg.old else { continue };
        let mut c = machine(pg.low);
        let mut r = Rng(0x9e37_79b9_7f4a_7c15 ^ pg.name.len() as u64 * 0x1000_0001);
        for seed in 0..96u32 {
            let wild = seed % 2 == 0;
            let cov = (seed % 8 == 1) as usize;
            for &pc in pg.entries {
                let node = (pg.node)(pc).unwrap_or_else(|| panic!("{} {pc:#x}: no entry", pg.name));
                randomize(&mut c, &mut r, wild);
                let released = release_wait(&mut c, &pg, pc, seed);
                let s0 = c.vu0_state();
                c.vu0_aot.cov.fill(0);
                let ra = {
                    let _g = crate::fpu::ChopGuard::new();
                    (old[cov])(&mut c, node)
                };
                let (sa, ca) = (c.vu0_state(), c.vu0_aot.cov.clone());
                c.vu0_set_state(&s0);
                c.vu0_aot.cov.fill(0);
                let rb = {
                    let _g = crate::fpu::ChopGuard::new();
                    (pg.new[cov])(&mut c, node)
                };
                let (sb, cb) = (c.vu0_state(), c.vu0_aot.cov.clone());
                let at = format!("{} pc {pc:#x} seed {seed} wild {wild} cov {cov}", pg.name);
                let ok = match (&ra, &rb) {
                    (Ok(a), Ok(b)) => {
                        assert_eq!(a, b, "{at}: result");
                        pairs_all += a.1;
                        if (pg.park)(pc).is_some() && released && a.1 > 3 {
                            *real.entry((pg.name, pc)).or_default() += 1;
                        }
                        parked_n += a.3 as u64;
                        true
                    }
                    // The pair cap: the machine halts; the old code left VI as before the run, the new one part-run.
                    (Err(a), Err(b)) => {
                        assert_eq!(a, b, "{at}: error");
                        errs += 1;
                        false
                    }
                    _ => panic!("{at}: old {ra:?} new {rb:?}"),
                };
                if let Some(d) = state_diff(&sa, &sb, ok) {
                    panic!("{at}: {d}");
                }
                assert!(ca == cb, "{at}: coverage counts differ");
                runs += 1;
            }
        }
    }
    eprintln!("vu0 in-place vs build 122: {runs} runs, {pairs_all} pairs, {parked_n} parked, {errs} pair-cap errors: identical");
    assert!(runs >= 96 * 20 && pairs_all > runs * 4);
    // b124 m1: every wait-loop entry of the programs with a frozen copy really ran its body past the wait.
    for pg in progs().iter().filter(|p| p.old.is_some()) {
        for &pc in pg.entries.iter().filter(|&&pc| (pg.park)(pc).is_some()) {
            let n = real.get(&(pg.name, pc)).copied().unwrap_or(0);
            assert!(n >= 4, "{} wait entry {pc:#x}: only {n} runs went past the wait", pg.name);
        }
    }
}

#[test]
fn native_runs_match_interpreter_in_diff_mode() {
    for pg in progs() {
        let mut c = machine(pg.low);
        c.vu0_aot.mode = MODE_DIFF;
        let mut r = Rng(0x0123_4567_89ab_cdef ^ pg.name.len() as u64);
        let (mut n, mut past) = (0u64, 0u64);
        for seed in 0..48u32 {
            for &pc in pg.entries {
                // b124 n1: COV = false (what the game runs) and COV = true alternate per run.
                c.vu0_aot.cov_on = (seed + (pc >> 3) as u32) % 2 == 0;
                randomize(&mut c, &mut r, false);
                past += release_wait(&mut c, &pg, pc, seed) as u64;
                let _ = c.vu0_exec(pc);
                n += 1;
            }
        }
        let a = &c.vu0_aot;
        assert_eq!(a.diff_runs, n, "{}: every run went through the diff (verdict ok {} hi9 {})", pg.name, a.ok, a.hi9);
        // b124 m1: the native code really ran (the park shortcut counts in n_noop), as often as the entries were released.
        assert!(a.n_native >= past, "{}: native runs {} < released runs {past} (noop {})", pg.name, a.n_native, a.n_noop);
        assert!(a.diff_bad == 0, "{}: {} of {} runs differ: {:?}", pg.name, a.diff_bad, n, a.diff_msgs);
    }
}

/// ns per run of `f` over `iters` runs from `base` (VI put back before each run, as the EE's CTC2 / VCALLMS would).
fn time_runs(c: &mut Cpu, base: &VuState, f: RunFn, node: u32, iters: u32) -> f64 {
    // b124 n3: the whole state (VF, ACC, data memory, VI) goes back to `base` before every chunk of 256 runs, outside the
    // timed span, so the numbers do not drift into Inf / NaN states; VI goes back before every run (as the EE's CTC2 does).
    let vi0 = base.vi;
    let _g = crate::fpu::ChopGuard::new();
    let (mut ns, mut left) = (0u128, iters);
    while left > 0 {
        let k = left.min(256);
        c.vu0_set_state(base);
        let t = Instant::now();
        for _ in 0..k {
            c.vi = black_box(vi0);
            let _ = black_box(f(c, black_box(node)));
        }
        ns += t.elapsed().as_nanos();
        left -= k;
    }
    ns as f64 / iters as f64
}

#[test]
#[ignore]
fn bench_vu0_runs() {
    let mut lines = Vec::new();
    for pg in progs() {
        let Some(old) = pg.old else { continue };
        let mut c = machine(pg.low);
        let mut r = Rng(0x5eed_0000_0000_0001);
        randomize(&mut c, &mut r, false);
        let base = c.vu0_state();
        let (mut so, mut sn) = (0f64, 0f64);
        for &pc in pg.entries {
            let node = (pg.node)(pc).unwrap();
            c.vu0_set_state(&base);
            let pairs = {
                let _g = crate::fpu::ChopGuard::new();
                (pg.new[0])(&mut c, node).map(|x| x.1).unwrap_or(0)
            };
            let iters = (4_000_000 / pairs.max(1)).clamp(20_000, 2_000_000) as u32;
            let (mut bo, mut bn) = (f64::MAX, f64::MAX);
            for _ in 0..7 {
                bo = bo.min(time_runs(&mut c, &base, old[0], node, iters));
                bn = bn.min(time_runs(&mut c, &base, pg.new[0], node, iters));
            }
            // The whole path the EE takes (dispatch, park shortcut, ChopGuard, stats), new code only.
            c.vu0_set_state(&base);
            let vi0 = base.vi;
            let mut be = f64::MAX;
            for _ in 0..7 {
                let (mut ns, mut left) = (0u128, iters);
                while left > 0 {
                    let k = left.min(256);
                    c.vu0_set_state(&base);
                    let t = Instant::now();
                    for _ in 0..k {
                        c.vi = black_box(vi0);
                        let _ = black_box(c.vu0_exec(black_box(pc)));
                    }
                    ns += t.elapsed().as_nanos();
                    left -= k;
                }
                be = be.min(ns as f64 / iters as f64);
            }
            so += bo;
            sn += bn;
            lines.push(format!(
                "{:8} pc {pc:#05x} pairs {pairs:5}: old {bo:8.1} ns  new {bn:8.1} ns  ({:+5.1} %)  whole vu0_exec {be:8.1} ns",
                pg.name,
                (bn / bo - 1.0) * 100.0
            ));
        }
        lines.push(format!("{:8} sum over entries: old {so:.1} ns new {sn:.1} ns ({:+.1} %)", pg.name, (sn / so - 1.0) * 100.0));
    }
    eprintln!("VU0 run bench (best of 7, ns per run):\n{}", lines.join("\n"));
}
