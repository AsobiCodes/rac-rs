//! Tests of the path_spline_lengths memo hand. The real-code test runs the retail call tree of the Eudora twin (0x268a10) from
//! the local RAM dump `oracle/states/s07/eeMemory.bin` (skipped with a note when the file is absent: game data is never in git):
//! every call through the hand (record, then replays with other cars' varying inputs) must leave exactly the RAM, register
//! file and instruction count of a plain interpreted run of the same call.
use super::*;
use crate::mem::Mem;

#[test]
fn spec_parses_and_masks_the_eight_calls() {
    let r = reloc();
    assert_eq!(r.entry, 0x264358);
    assert_eq!(r.len, LEN);
    assert_eq!(r.mhash, 0x4665_972c_2c08_ed4f);
}

#[test]
fn lanes_are_independent() {
    let mut c = Cpu::new(Mem::new());
    for l in 0..NREG {
        rset(&mut c, l, 0x1000_0000 + l as u32);
    }
    for l in 0..NREG {
        assert_eq!(rget(&c, l), 0x1000_0000 + l as u32, "lane {l}");
    }
    assert_eq!(c.r[1] >> 96, 0x1000_0007);
    assert_eq!(c.vf[2][3], 0x1000_0000 + 171 + 11);
    assert_eq!(c.div_csr, 0x1000_0000 + 335);
}

fn run3(inp: [Vec<u32>; 3], out: [Vec<u32>; 3]) -> Vec<Run> {
    let [i0, i1, i2] = inp;
    let [o0, o1, o2] = out;
    vec![Run { inp: i0, out: o0, delta: 5 }, Run { inp: i1, out: o1, delta: 5 }, Run { inp: i2, out: o2, delta: 5 }]
}

#[test]
fn classify_identity_constant_copy_and_refusal() {
    // inputs: lane k gets marker m_x(k); B = !A
    let a: Vec<u32> = (0..NIN as u32).map(|k| k.wrapping_mul(0x9e37_79b9) ^ 0x5a5a_0000).collect();
    let b: Vec<u32> = a.iter().map(|v| !v).collect();
    let cc: Vec<u32> = (0..NIN as u32).map(|k| k.wrapping_mul(0x85eb_ca6b) ^ 0x1234_5678).collect();
    let mk = |f: &dyn Fn(&Vec<u32>) -> Vec<u32>| [f(&a), f(&b), f(&cc)];
    let q = vec![7u32; 4];
    let nout = O_Q + 4;
    // identity everywhere
    let out = mk(&|i| {
        let mut o = i[..O_Q].to_vec();
        o.extend_from_slice(&q);
        o
    });
    assert!(classify(&run3([a.clone(), b.clone(), cc.clone()], out), &q).unwrap().is_empty());
    // lane 9 = constant, lane 40 = copy of lane 300, window word 0 = copy of P (lane I_P), lane 12 = low byte constant + rest pass-through
    let (aa, bb, c2) = (a.clone(), b.clone(), cc.clone());
    let out = mk(&|i| {
        let mut o = i[..O_Q].to_vec();
        o.extend_from_slice(&q);
        o[9] = 0xdead_beef;
        o[40] = i[300];
        o[I_WIN] = i[I_P];
        o[12] = (i[12] & !0xff) | 0x42;
        o
    });
    let rules = classify(&run3([aa, bb, c2], out), &q).unwrap();
    let get = |o: usize| *rules.iter().find(|r| r.out == o as u32).unwrap();
    assert_eq!((get(9).src, get(9).det), (NONE, 0xdead_beef));
    assert_eq!((get(40).src, get(40).mask), (300, !0));
    assert_eq!((get(I_WIN).src, get(I_WIN).mask), (I_P as u32, !0));
    assert_eq!((get(12).src, get(12).mask, get(12).det), (12, !0xff, 0x42));
    assert_eq!(rules.len(), 4);
    // an output that is not a copy (a sum of two inputs) refuses
    let out = mk(&|i| {
        let mut o = i[..O_Q].to_vec();
        o.extend_from_slice(&q);
        o[50] = i[60].wrapping_add(i[61]);
        o
    });
    assert!(classify(&run3([a.clone(), b.clone(), cc.clone()], out), &q).is_err());
    // a pointer copy that only matches in some bits refuses (P is only ever copied whole)
    let out = mk(&|i| {
        let mut o = i[..O_Q].to_vec();
        o.extend_from_slice(&q);
        o[70] = i[I_P] & 0xffff_ff00;
        o
    });
    assert!(classify(&run3([a, b, cc], out), &q).is_err());
    let _ = nout;
}

// ---------------- the real code (Eudora twin) ----------------

const EUDORA: u32 = 0x268a10;
const S: u32 = 0x01e0_0000;
const Q: u32 = 0x01c0_0000;
const RA: u32 = 0x0100_0000;

fn load() -> Option<Vec<u8>> {
    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/states/s07/eeMemory.bin");
    match std::fs::read(p) {
        Ok(b) if b.len() == 32 << 20 => Some(b),
        _ => {
            eprintln!("path_memo real-code test SKIPPED: {p} not found (local game RAM dump)");
            None
        }
    }
}

struct Rng(u64);
impl Rng {
    fn u32(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as u32
    }
    fn u128(&mut self) -> u128 {
        (0..4).fold(0u128, |a, _| a << 32 | self.u32() as u128)
    }
    fn f(&mut self, r: f32) -> u32 {
        ((self.u32() as f32 / u32::MAX as f32 * 2.0 - 1.0) * r).to_bits()
    }
}

/// A shared point array at Q: n points, some far apart (the tangent clamp path), random w lanes.
fn put_points(ram: &mut [u8], rng: &mut Rng, n: u32) {
    let w = |ram: &mut [u8], a: u32, v: u32| ram[a as usize..a as usize + 4].copy_from_slice(&v.to_le_bytes());
    w(ram, Q, n);
    for k in 0..n {
        let a = Q + 0x10 + 16 * k;
        let far = if k % 7 == 3 { 40.0 } else { 6.0 };
        for j in 0..3 {
            w(ram, a + 4 * j, rng.f(far));
        }
        w(ram, a + 12, rng.f(3.0));
    }
}

/// One car's entry state: cursor at `p` (index `idx`, loop byte `lp`), all non-key registers random (the key ones fixed).
fn enter(c: &mut Cpu, rng: &mut Rng, p: u32, idx: u32, lp: u8, t0_hi: u64, f12: f32) {
    let w = |c: &mut Cpu, a: u32, v: u32| c.mem.ram[a as usize..a as usize + 4].copy_from_slice(&v.to_le_bytes());
    w(c, p, idx);
    w(c, p + 4, rng.u32() & !0xff | lp as u32);
    w(c, p + 8, rng.u32());
    w(c, p + 0xc, rng.u32());
    w(c, p + 0x10, Q);
    for r in 1..32 {
        c.r[r] = rng.u128();
    }
    c.r[4] = (rng.u128() << 64) | p as u128;
    c.r[5] = rng.u128() << 64;
    c.r[29] = (rng.u128() << 64) | S as u128;
    c.r[31] = (rng.u128() << 64) | RA as u128;
    c.r[8] = (t0_hi as u128) << 64 | (rng.u128() & 0xffff_ffff_ffff_ffff);
    for f in 0..32 {
        c.f[f] = rng.u32();
    }
    c.f[12] = f12.to_bits();
    c.f[13] = (-0.25f32).to_bits();
    c.facc = rng.u32();
    c.fcr31 = rng.u32() & 0x0183_ffff;
    c.hi = rng.u128();
    c.lo = rng.u128();
    c.sa = rng.u32() & 0x7f;
    for v in 1..32 {
        c.vf[v] = [rng.u32(), rng.u32(), rng.u32(), rng.u32()];
    }
    c.vf[0] = [0, 0, 0, 1.0f32.to_bits()];
    c.vacc = [rng.u32(), rng.u32(), rng.u32(), rng.u32()];
    for v in 1..23 {
        c.vi[v] = rng.u32();
    }
    c.vi[0] = 0;
    // the stack below sp holds old frames
    for a in (S - 0x800..S).step_by(4) {
        w(c, a, rng.u32());
    }
    c.pc = EUDORA;
    c.npc = EUDORA + 4;
    c.mem.set_due(u64::MAX);
}

fn cpu(ram: &[u8]) -> Cpu {
    let mut c = Cpu::new(Mem::new());
    c.mem.ram.copy_from_slice(ram);
    c
}

/// Reference: the call interpreted instruction by instruction.
fn reference(c: &mut Cpu) {
    let fr = Frame::enter(c);
    hs::run_from(c, &fr, EUDORA, c.icount, true);
    assert!(fr.done(c), "reference run did not return");
}

fn same(a: &Cpu, b: &Cpu, what: &str) {
    for l in 0..NREG {
        assert_eq!(rget(a, l), rget(b, l), "{what}: register lane {l}");
    }
    assert_eq!((a.icount, a.pc, a.npc), (b.icount, b.pc, b.npc), "{what}: icount / pc");
    if let Some(i) = a.mem.ram.iter().zip(&b.mem.ram).position(|(x, y)| x != y) {
        panic!("{what}: RAM differs at {i:#x}");
    }
}

#[test]
fn real_code_replays_equal_the_interpreter() {
    let Some(img) = load() else { return };
    clear();
    let mut rng = Rng(0x1234_5678_9abc_def1);
    let mut ram = img.clone();
    put_points(&mut ram, &mut rng, 40);
    // the tree is found and matches the golden hashes
    let probe = cpu(&ram);
    let t = tree(&probe, EUDORA).expect("call tree");
    assert_eq!(t.len(), 12, "{t:x?}");
    let t0_hi = 0x0000_1111_2222_3333u64;
    let mut ic = 1000u64;
    let mut bench = (std::time::Duration::ZERO, 0u32, std::time::Duration::ZERO, 0u64);
    for car in 0..12u32 {
        let p = 0x01d0_0000 + 0x40 * car + 4 * (car % 3);
        let mut a = cpu(&ram);
        let mut b = cpu(&ram);
        let seed = rng.u32() as u64 | 1;
        for c in [&mut a, &mut b] {
            enter(c, &mut Rng(seed), p, car * 3 % 40, 0, t0_hi, 0.0);
            c.icount = ic;
            c.mem.now = ic;
        }
        let t = std::time::Instant::now();
        reference(&mut a);
        bench.2 += t.elapsed();
        bench.3 = a.icount - ic;
        let before = cache_counts().0;
        let t = std::time::Instant::now();
        assert!(hand(&mut b));
        let el = t.elapsed();
        if cache_counts().0 == before {
            bench.0 += el; // a replay (calls that recorded are not counted)
            bench.1 += 1;
        }
        same(&a, &b, &format!("car {car}"));
        ram = a.mem.ram.clone(); // the next car sees this one's w lanes (the real game's order)
        ic += 5_000_000;
    }
    let (recs, refused) = cache_counts();
    // first call records; the second sees the w lanes of the first (a new key) and records again; then they are stable
    assert!(recs <= 3 && refused == 0, "records {recs} refused {refused}");
    eprintln!(
        "path_memo bench (n 40): retail call {} insns, interpreted {:?} per call; replay {:?} per call ({} replays)",
        bench.3,
        bench.2 / 12,
        bench.0 / bench.1.max(1),
        bench.1
    );
}

#[test]
fn real_code_other_keys_record_or_run_retail() {
    let Some(img) = load() else { return };
    clear();
    let mut rng = Rng(0x0fed_cba9_8765_4321);
    let mut ram = img.clone();
    put_points(&mut ram, &mut rng, 9);
    // a closed path (loop byte negative), another tension, a moved point: each its own record, each exact
    let cases: [(u8, f32, bool); 4] = [(0x80, 0.0, false), (0x80, 0.5, false), (0x00, 0.5, true), (0x80, 0.0, false)];
    for (k, &(lp, f12, mv)) in cases.iter().enumerate() {
        if mv {
            let a = (Q + 0x10 + 16 * 4) as usize;
            ram[a..a + 4].copy_from_slice(&123.5f32.to_bits().to_le_bytes());
        }
        let mut a = cpu(&ram);
        let mut b = cpu(&ram);
        let seed = rng.u32() as u64 | 1;
        for c in [&mut a, &mut b] {
            enter(c, &mut Rng(seed), 0x01d0_1000, 2, lp, 7, f12);
            c.icount = 50;
            c.mem.now = 50;
        }
        reference(&mut a);
        assert!(hand(&mut b));
        same(&a, &b, &format!("case {k}"));
        ram = a.mem.ram.clone();
    }
    let (recs, refused) = cache_counts();
    assert!(recs >= 3 && refused == 0, "records {recs} refused {refused}");
    // a debug call (a1 != 0) and a one-point path are not memo cases
    let mut c = cpu(&ram);
    enter(&mut c, &mut rng, 0x01d0_2000, 0, 0, 7, 0.0);
    c.r[5] = 1;
    assert!(shape(&c, EUDORA).is_none());
    c.r[5] = 0;
    assert!(shape(&c, EUDORA).is_some());
    c.mem.ram[Q as usize..Q as usize + 4].copy_from_slice(&1u32.to_le_bytes());
    assert!(shape(&c, EUDORA).is_none());
}

#[test]
fn real_code_check_mode_compares_and_keeps_retail() {
    let Some(img) = load() else { return };
    clear();
    let mut rng = Rng(0x5555_aaaa_1234_9876);
    let mut ram = img.clone();
    put_points(&mut ram, &mut rng, 17);
    // two calls make a stable record (the first writes the w lanes)
    for _ in 0..2 {
        let mut c = cpu(&ram);
        enter(&mut c, &mut rng, 0x01d0_3000, 1, 0x80, 9, 0.0);
        assert!(hand(&mut c));
        ram = c.mem.ram.clone();
    }
    let seed = rng.u32() as u64 | 1;
    let mut a = cpu(&ram);
    let mut b = cpu(&ram);
    for c in [&mut a, &mut b] {
        enter(c, &mut Rng(seed), 0x01d0_3040, 5, 0x80, 9, 0.0);
    }
    reference(&mut a);
    let sh = shape(&b, EUDORA).unwrap();
    let r = CACHE.with(|k| k.borrow().iter().find(|r| key_matches(&b, r, &sh)).cloned()).expect("record");
    let fr = Frame::enter(&b);
    let bad = CHECK_BAD.load(Relaxed);
    check(&mut b, &r, &sh, &fr);
    assert_eq!(CHECK_BAD.load(Relaxed), bad);
    same(&a, &b, "check mode");
}

// ---------------- build 131 H2: cache, thrash guard, compiled path ----------------

fn dummy_rec(q: u32) -> Rec {
    Rec { base: 0x1000, sp: 0x10_0000, q, n: 2, key_regs: Vec::new(), p4: 0, code: Vec::new(), qbytes: Vec::new(), delta: 1, rules: Vec::new(), refused: false, used: 0, field: 0 }
}

/// The least recently used record goes first; dropping one used in an earlier field is no thrash; dropping one used in this
/// field starts a cool-down of `COOL_MIN` fields, doubled at the next one.
#[test]
fn cache_drops_least_recently_used_and_guards_thrash() {
    clear();
    for k in 0..MAX_RECS as u32 {
        insert(dummy_rec(0x2000 + 0x100 * k), 7);
    }
    // record 0 used again (field 8): record 1 is now the least recently used
    let t = next_tick();
    CACHE.with(|k| (k.borrow_mut()[0].used, k.borrow_mut()[0].field) = (t, 8));
    insert(dummy_rec(0x9000), 8);
    let qs: Vec<u32> = CACHE.with(|k| k.borrow().iter().map(|r| r.q).collect());
    assert_eq!(qs.len(), MAX_RECS);
    assert!(qs.contains(&0x2000) && !qs.contains(&0x2100) && qs.contains(&0x9000), "{qs:x?}");
    assert!(!cooling(8), "the dropped record was last used in field 7: no thrash");
    // mark every record as used in field 9: the next record drops one of this field = thrash
    CACHE.with(|k| k.borrow_mut().iter_mut().for_each(|r| r.field = 9));
    insert(dummy_rec(0xa000), 9);
    assert!(cooling(9) && cooling(9 + COOL_MIN - 1) && !cooling(9 + COOL_MIN));
    CACHE.with(|k| k.borrow_mut().iter_mut().for_each(|r| r.field = 100));
    insert(dummy_rec(0xb000), 100);
    assert!(cooling(100 + 2 * COOL_MIN - 1) && !cooling(100 + 2 * COOL_MIN), "the second cool-down is twice as long");
    for _ in 0..20 {
        CACHE.with(|k| k.borrow_mut().iter_mut().for_each(|r| r.field = 5000));
        insert(dummy_rec(0xc000), 5000);
    }
    assert!(cooling(5000 + COOL_MAX - 1) && !cooling(5000 + COOL_MAX), "capped");
    clear();
}

/// RV131 n1: the cool-down length decays: halved once per whole cool-down length of quiet fields since the last one ended, then
/// doubled; a long quiet stretch brings it back to `COOL_MIN`.
#[test]
fn thrash_backoff_decays_after_quiet_fields() {
    assert_eq!(next_backoff(0, 0, 9), COOL_MIN, "first");
    assert_eq!(next_backoff(COOL_MIN, 69, 100), 2 * COOL_MIN, "a repeat inside one length doubles");
    assert_eq!(next_backoff(COOL_MAX, 10_000, 10_000), COOL_MAX, "capped");
    assert_eq!(next_backoff(COOL_MAX, 10_000, 10_000 + COOL_MAX - 1), COOL_MAX, "less than one quiet length: no decay");
    assert_eq!(next_backoff(COOL_MAX, 10_000, 10_000 + COOL_MAX), COOL_MAX, "one quiet length: halved, then doubled");
    assert_eq!(next_backoff(COOL_MAX, 10_000, 10_000 + COOL_MAX + COOL_MAX / 2), COOL_MAX / 2, "two halvings");
    assert_eq!(next_backoff(COOL_MAX, 10_000, 10_000 + 2 * COOL_MAX), COOL_MIN, "a long quiet stretch: back to the start");
    assert_eq!(next_backoff(COOL_MAX, 10_000, 1_000_000), COOL_MIN);
    // through `insert`: capped at field 5000, then a thrash long after the cool-down ended starts with COOL_MIN again
    clear();
    for _ in 0..8 {
        for k in 0..=MAX_RECS as u32 {
            CACHE.with(|c| c.borrow_mut().iter_mut().for_each(|r| r.field = 5000));
            insert(dummy_rec(0x2000 + 0x100 * k), 5000);
        }
    }
    assert!(cooling(5000 + COOL_MAX - 1), "capped");
    let late = 5000 + COOL_MAX + 2 * COOL_MAX;
    CACHE.with(|c| c.borrow_mut().iter_mut().for_each(|r| r.field = late));
    insert(dummy_rec(0x9000), late);
    assert!(cooling(late + COOL_MIN - 1) && !cooling(late + COOL_MIN), "decayed to the first length");
    clear();
}

/// Compiled body runs of `fake_compiled`, on any thread (build 132 M: records run two of their three runs on worker threads).
/// Only `real_code_compiled_record_path_and_callee_hook` calls `fake_compiled`.
static BODIES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
fn bodies() -> u32 {
    BODIES.load(std::sync::atomic::Ordering::SeqCst)
}

/// RV131 n3: the compiled-path test registers a level set and a hand in the process-wide registry; both are made to match only its
/// own memory: main's `jal dist3` (+0x20c, a masked field) points at a copy of dist3 here (same golden masked hash), so the set's
/// hash covers the patched main and the hook sits on the copy. No other test has this code at this address (inside the table's
/// range, which ends at 0x400000 on R&C1; the last bytes of it, outside the Eudora call tree).
const UNIQ: u32 = 0x003f_ff00;

/// Stand-in for the recompiled function at the Eudora twin: the prologue asks for a hand (as generated code does), else the body
/// runs (here interpreted: same results as the compiled code; `BODIES` counts how often the body ran).
fn fake_compiled(c: &mut ee_core::cpu::Cpu) {
    let c = Cpu::full(c);
    if c.hand(EUDORA) {
        return;
    }
    BODIES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let fr = Frame::enter(c);
    hs::run_from(c, &fr, EUDORA, c.icount, true);
}

fn never(_: &mut Cpu) -> bool {
    false
}

/// One call through the dispatcher (the way the game calls it: the compiled entry, which asks the hand first).
fn dispatch(c: &mut Cpu) {
    let fr = Frame::enter(c);
    c.step_rec();
    assert!(fr.done(c), "the call did not return");
}

/// The compiled path (review RV130 A1 n4): the hand bound in a real table, the record runs through the compiled function's own
/// body (`run_call` / `BYPASS`: 3 body runs, the hand not entered again), replays run no body, a refused case leaves the call to
/// the compiled body; a callee that gets a real hand later: the old record is not replayed and no new key is recorded. Every
/// call leaves the interpreter's result.
#[test]
fn real_code_compiled_record_path_and_callee_hook() {
    let Some(img) = load() else { return };
    clear();
    // b133 M2: the parallel path is off by default; this test keeps proving it (worker runs = game-thread runs)
    par::force(Some(true));
    let mut rng = Rng(0x7777_1234_abcd_0001);
    let mut ram = img.clone();
    put_points(&mut ram, &mut rng, 23);
    // the unique copy of dist3 (RV131 n3): main's own call goes there, tangent's calls stay on the original
    let rd = |ram: &[u8], a: u32| u32::from_le_bytes(ram[a as usize..a as usize + 4].try_into().unwrap());
    let jw = rd(&ram, EUDORA + 0x20c);
    let orig = (jw & 0x03ff_ffff) << 2;
    let body = ram[orig as usize..(orig + DIST3.len) as usize].to_vec();
    ram[UNIQ as usize..(UNIQ + DIST3.len) as usize].copy_from_slice(&body);
    ram[(EUDORA + 0x20c) as usize..(EUDORA + 0x210) as usize].copy_from_slice(&((jw & 0xfc00_0000) | (UNIQ >> 2)).to_le_bytes());
    let probe = cpu(&ram);
    let t = tree(&probe, EUDORA).expect("call tree");
    assert!(t.contains(&(UNIQ, DIST3.len)) && t.contains(&(orig, DIST3.len)), "main calls the copy, tangent the original");
    let dist3 = UNIQ;
    let par0 = par::PAR_RUNS.load(Relaxed);
    let set: &'static [crate::rec::Fn] = Box::leak(Box::new([crate::rec::Fn {
        entry: EUDORA,
        end: EUDORA + LEN,
        hash: crate::rec::hash(&probe.mem, EUDORA, EUDORA + LEN),
        labels: &[EUDORA],
        f: fake_compiled,
    }]));
    crate::rec::register_level(16, set);
    let mut t1 = Some(Box::new(crate::rec::Table::build(&probe.mem, 16)));
    assert!(t1.as_ref().unwrap().has_real_hand(EUDORA), "the memo hand is bound at the compiled entry");
    // one car's call through table `t` on a copy of `ram`: the same as the interpreter; returns the compiled body runs
    let mut call = |ram: &mut Vec<u8>, t: &mut Option<Box<crate::rec::Table>>, car: u32, f12: f32, what: &str| -> u32 {
        let seed = rng.u32() as u64 | 1;
        let mut a = cpu(ram);
        let mut b = cpu(ram);
        let p = 0x01d0_4000 + 0x40 * car;
        for c in [&mut a, &mut b] {
            enter(c, &mut Rng(seed), p, car % 23, 0x80, 5, f12);
            c.icount = 900 + 1000 * car as u64;
            c.mem.now = c.icount;
        }
        reference(&mut a);
        b.rec = t.take();
        let n0 = bodies();
        dispatch(&mut b);
        *t = b.rec.take();
        same(&a, &b, what);
        *ram = a.mem.ram.clone();
        bodies() - n0
    };
    // the 1st call records (3 runs of the compiled body, the hand not entered again) and replays; the 2nd sees the 1st's w
    // lanes (a new key: records again); then the key is stable and calls replay without running the body
    assert_eq!(call(&mut ram, &mut t1, 0, 0.0, "car 0"), 3, "car 0 records through the compiled body");
    if par::par_on() {
        assert!(par::PAR_RUNS.load(Relaxed) >= par0 + 2, "runs 1 and 2 of the record ran on workers");
    }
    let runs: Vec<u32> = (1..6).map(|k| call(&mut ram, &mut t1, k, 0.0, &format!("car {k}"))).collect();
    assert!(runs.iter().all(|&r| r == 0 || r == 3) && runs[3..] == [0, 0], "{runs:?}");
    let recs = cache_counts().0;
    // a real hand on dist3 from now on (table t2): the recorded key is not replayed, a new key is not recorded
    let hook: &'static [crate::rec::Hand] = Box::leak(Box::new([crate::rec::Hand {
        entry: dist3,
        end: dist3 + DIST3.len,
        hash: crate::rec::hash(&probe.mem, dist3, dist3 + DIST3.len),
        est: 0,
        f: never,
    }]));
    crate::rec::register_hand(hook);
    let mut t2 = Some(Box::new(crate::rec::Table::build(&probe.mem, 16)));
    assert!(t2.as_ref().unwrap().has_real_hand(dist3));
    assert_eq!(call(&mut ram, &mut t2, 6, 0.0, "car 6 (recorded key, hooked callee)"), 1);
    assert_eq!(call(&mut ram, &mut t2, 7, 0.25, "car 7 (new key, hooked callee)"), 1);
    assert_eq!(cache_counts().0, recs, "no record with a hooked callee");
    // a thrash cool-down (table t1, no hook): a new key runs the compiled body once and is not recorded; after it, it records
    GUARD.with(|g| g.borrow_mut().cool_until = u64::MAX);
    assert_eq!(call(&mut ram, &mut t1, 8, 0.5, "car 8 (cooling)"), 1);
    assert_eq!(cache_counts().0, recs);
    GUARD.with(|g| g.borrow_mut().cool_until = 0);
    assert_eq!(call(&mut ram, &mut t1, 9, 0.75, "car 9 (records again)"), 3);
    assert_eq!(cache_counts().0, recs + 1);
    // build 132 M: the three record runs with runs 1 and 2 on workers equal the three runs on this thread (inputs, every output
    // lane, the instruction count), and the entry state is left as it was; wall time printed (interpreted bodies here)
    if par::par_on() {
        let mk = |t: &mut Option<Box<crate::rec::Table>>| {
            let mut c = cpu(&ram);
            enter(&mut c, &mut Rng(0x5151), 0x01d0_4000 + 0x40 * 11, 11, 0x80, 5, 0.9);
            c.icount = 77_000;
            c.mem.now = c.icount;
            c.rec = t.take();
            c
        };
        let (mut a, mut b) = (mk(&mut t1), mk(&mut None));
        let sh = shape(&a, EUDORA).expect("shape");
        let code = tree(&a, EUDORA).expect("tree");
        let t = std::time::Instant::now();
        let pr = par::runs(&mut a, &sh, &code).expect("parallel path used").expect("runs returned");
        let tp = t.elapsed();
        let t = std::time::Instant::now();
        let sr: Vec<Run> = (0..3).map(|x| run_once(&mut b, &sh, x).expect("serial run")).collect();
        let ts = t.elapsed();
        for x in 0..3 {
            assert_eq!(pr[x].inp, sr[x].inp, "run {x} inputs");
            assert_eq!(pr[x].delta, sr[x].delta, "run {x} instruction count");
            if let Some(l) = (0..pr[x].out.len()).find(|&l| pr[x].out[l] != sr[x].out[l]) {
                panic!("run {x} output lane {l}: parallel {:#x} serial {:#x}", pr[x].out[l], sr[x].out[l]);
            }
        }
        b.rec = a.rec.take();
        same(&a, &b, "entry state after the runs");
        eprintln!("path_memo record runs (23 points, interpreted bodies): parallel {tp:?}, serial {ts:?}");
    }
    par::force(None);
    clear();
}

/// b133 M2 (review RV132 A M1): the worker-thread record runs are off unless `RAC_HS_MEMO_PAR=1`; a test can force them.
#[test]
fn par_default_off() {
    par::force(None);
    if std::env::var_os("RAC_HS_MEMO_PAR").is_none() {
        assert!(!par::par_on(), "RAC_HS_MEMO_PAR default off");
    }
    par::force(Some(true));
    assert!(par::par_on());
    par::force(None);
}

/// b133 M2 (review RV132 A m2): a record worker stopped by its owner (`QUIT_QUIET`) stops as a quit does, with its own reason
/// (no "host ended the game" line), and `run_call` reports the call as not finished.
#[test]
fn quiet_quit_stops_without_the_abort_reason() {
    let mut c = Cpu::new(Mem::new());
    c.quit.store(crate::rec::QUIT_QUIET, Relaxed);
    assert!(c.quit_asked());
    let why = c.stop.clone().expect("stopped");
    assert!(why.starts_with("stopped by its owner") && !why.contains("host ended"), "{why}");
    let mut d = Cpu::new(Mem::new());
    d.quit.store(crate::rec::QUIT_QUIET, Relaxed);
    d.r[29] = 0x0100_0000; // a call frame; the stop ends it before any step
    assert!(!run_call(&mut d, 0x0010_0000));
}

/// Item 1 numbers: how many of the call's instructions are main's own (interpreted in build 130's record runs, compiled now)
/// and the interpreter's time per instruction here (`cargo test --release --lib -p ee-oracle -- --nocapture main_share`).
#[test]
fn real_code_main_share() {
    let Some(img) = load() else { return };
    let mut rng = Rng(0x2468_ace0_1357_9bdf);
    let mut ram = img.clone();
    for n in [40u32, 199] {
        put_points(&mut ram, &mut rng, n);
        let mut c = cpu(&ram);
        enter(&mut c, &mut rng, 0x01d0_5000, 1, 0x80, 3, 0.0);
        let fr = Frame::enter(&c);
        let (ic0, mut own) = (c.icount, 0u64);
        let t = std::time::Instant::now();
        while !fr.done(&c) {
            own += (c.pc.wrapping_sub(EUDORA) < LEN) as u64;
            c.step();
        }
        let el = t.elapsed();
        let all = c.icount - ic0;
        assert!(own > 0 && own < all);
        eprintln!(
            "path_memo main share (n {n}): {all} insns, main's own {own} ({:.1} %), interpreter {:.1} ns per insn",
            100.0 * own as f64 / all as f64,
            el.as_nanos() as f64 / all as f64
        );
    }
}
