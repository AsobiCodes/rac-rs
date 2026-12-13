//! [PC] (b124 K) `vif1_kick` against the b123 original (copied below as `old_vif1_kick`) on built chains: the same VIF1 job (words,
//! marks), the same pending DMA state and the same Mem. The walk now reads each tag once and prefetches the next one (a hint).
use super::*;
use std::sync::mpsc::channel;

impl Mem {
    fn old_vif1_kick(&mut self) {
        let chcr = self.hw32(VIF1);
        let mode = (chcr >> 2) & 3;
        let qwc = self.hw32(VIF1 + 0x20) & 0xffff;
        let mut madr = self.hw32(VIF1 + 0x10).wrapping_add(qwc * 16);
        let mut tadr = self.hw32(VIF1 + 0x30);
        let mut asr = [self.hw32(VIF1 + 0x40), self.hw32(VIF1 + 0x50)];
        let mut asp = ((chcr >> 4) & 3) as usize;
        let mut tag_hi = chcr & 0xffff_0000;
        // DIR = 0 is a GS -> memory download (the pause menu grabs the frame), not a VIF code stream.
        let cap = (self.gsc.is_some() || self.gsq.is_some()) && chcr & 1 != 0;
        let madr0 = self.hw32(VIF1 + 0x10);
        if let Some(g) = self.gsc.as_mut().filter(|g| g.log && chcr & 1 == 0) {
            *g.stats.entry(format!("vif1 download qwc {qwc:x} madr {madr0:x} mode {mode}")).or_insert(0) += 1;
            if std::env::var("ORACLE_GSSEQ").is_ok() {
                eprintln!("seq download qwc {qwc:x} madr {madr0:x}");
            }
        }
        let mut words = if cap { crate::gs::take_words(self.vif1_words) } else { Vec::new() };
        // [PC] (speed, b106 FPS2, review b104 RV7-F5) The marks are read only with the capture on; a chain's start that large as the
        // last chain's (no regrowth per kick), a normal (mode 0) kick's one mark as before.
        let mut marks = Vec::new();
        if cap {
            marks.reserve_exact(if mode == 1 { self.vif1_marks.max(1) } else { 1 });
            marks.push((0usize, 0u32));
        }
        let mut tie = if cap { crate::rc2::tiecap::kick_start(self) } else { None };
        if cap {
            self.dma_words(self.hw32(VIF1 + 0x10), qwc, &mut words);
            if mode == 0 {
                self.gsc_vif1(std::mem::take(&mut words), std::mem::take(&mut marks));
            }
        }
        // [PC] (speed, b118 K2) The walk records the pieces and the stream length they make (`vlen`: a data block is always 4 words
        // per qword, a TTE tag 2); the marks and block log take their positions from it, `vif1_fill` copies them after the walk.
        // The walk writes no memory, so the copies read the same bytes as copies made during it.
        let mut segs = std::mem::take(&mut self.vif1_segs);
        segs.clear();
        let mut vlen = words.len();
        let glog = self.gsc.as_ref().is_some_and(|g| g.log);
        if mode == 1 {
            let mut n = 0;
            loop {
                n += 1;
                if n > 1_000_000 {
                    self.fault = Some(format!("VIF1 chain does not end (tadr {tadr:08x})"));
                    break;
                }
                // The same reader as the capture path and `gif_kick` (RV7-B3): a tag in scratchpad (tadr bit 31) is read there;
                // a RAM tag gives the same bytes as the old `rd64(tadr & 0x01ff_fff0)`.
                let tag = self.dma_qw(tadr) as u64;
                let q = (tag & 0xffff) as u32;
                let id = ((tag >> 28) & 7) as u32;
                let addr = ((tag >> 32) as u32) & 0x7fff_fff0;
                tag_hi = tag as u32 & 0xffff_0000;
                let (data, next, end) = match id {
                    0 => (addr, tadr + 16, true),
                    1 => (tadr + 16, tadr + 16 + q * 16, false),
                    2 => (tadr + 16, addr, false),
                    3 | 4 => (addr, tadr + 16, false),
                    5 => {
                        if asp < 2 {
                            asr[asp] = tadr + 16 + q * 16;
                            asp += 1;
                        }
                        (tadr + 16, addr, false)
                    }
                    6 => {
                        if asp > 0 {
                            asp -= 1;
                            (tadr + 16, asr[asp], false)
                        } else {
                            (tadr + 16, tadr + 16 + q * 16, true)
                        }
                    }
                    _ => (tadr + 16, tadr + 16 + q * 16, true),
                };
                if cap {
                    if chcr & 0x40 != 0 {
                        marks.push((vlen, 2));
                        let t = self.dma_qw(tadr);
                        segs.push(Seg::Tag((t >> 64) as u32, (t >> 96) as u32));
                        vlen += 2;
                    }
                    // REF data may sit in scratchpad (address bit 31), which the walk above masks off.
                    let src = if id == 3 || id == 4 { (tag >> 32) as u32 & 0xffff_fff0 } else { data };
                    if glog {
                        if let Some(g) = self.gsc.as_mut() {
                            g.blocks.push((vlen, src, q, id));
                        }
                    }
                    marks.push((vlen, 0));
                    if let Some(t) = tie.as_mut() {
                        crate::rc2::tiecap::block(self, t, src, q);
                    }
                    segs.push(Seg::Data(src, q));
                    vlen += q as usize * 4;
                }
                madr = data.wrapping_add(q * 16);
                tadr = next;
                if end || (tag >> 31) & 1 != 0 && chcr & 0x80 != 0 {
                    break;
                }
            }
        }
        if cap && mode == 1 {
            self.vif1_fill(&segs, &mut words, vlen);
            self.vif1_words = words.len();
            self.vif1_marks = marks.len();
            self.gsc_vif1(words, marks);
        }
        self.vif1_segs = segs;
        if let Some(t) = tie {
            crate::rc2::tiecap::kick_end(t);
        }
        let fin = (chcr & 0xffcf) | (asp as u32) << 4 | tag_hi;
        self.vif1_pend = Some([fin, madr, tadr, asr[0], asr[1]]);
        self.dma_due = self.now + self.dma_delay;
        self.set_due(self.dma_due.min(self.tick));
    }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn put(m: &mut Mem, spr: bool, a: u32, v: u128) {
    if spr {
        let o = (a & 0x3ff0) as usize;
        m.spr[o..o + 16].copy_from_slice(&v.to_le_bytes());
    } else {
        let o = (a & 0x01ff_fff0) as usize;
        m.ram[o..o + 16].copy_from_slice(&v.to_le_bytes());
    }
}

fn tag(q: u32, id: u32, addr: u32, irq: bool, hi: u64) -> u128 {
    (q as u128 | (id as u128) << 28 | (addr as u128) << 32 | (irq as u128) << 31) | (hi as u128) << 64
}

/// A random chain (all tag ids, calls with returns, IRQ bits, REF data in RAM and scratchpad); returns the start tadr.
fn build(m: &mut Mem, r: &mut Rng, spr: bool) -> u32 {
    let base = if spr { 0x8000_0000u32 | 0x100 } else { 0x1_0000 + (r.below(0x400) as u32) * 16 };
    let mut a = base;
    let n = 1 + r.below(40);
    for k in 0..n {
        let hi = r.next() & 0xffff_ffff_ffff;
        let irq = r.below(12) == 0;
        let last = k + 1 == n;
        let dref = if r.below(3) == 0 { 0x8000_0000 | (r.below(0x400) as u32) * 16 } else { 0x20_0000 + (r.below(0x1000) as u32) * 16 };
        let id = if last { [0, 7, 0, 6, 4][r.below(5) as usize] } else { [1, 1, 2, 3, 4, 5, 1, 2][r.below(8) as usize] };
        match id {
            1 => {
                let q = r.below(9) as u32;
                put(m, spr, a, tag(q, 1, 0, irq, hi));
                a += 16 + q * 16;
            }
            2 => {
                let q = r.below(5) as u32;
                let nx = a + 16 + q * 16 + 16 * r.below(3) as u32;
                put(m, spr, a, tag(q, 2, nx & if spr { 0xffff_ffff } else { 0x7fff_fff0 }, irq, hi));
                a = nx;
            }
            3 | 4 => {
                let q = r.below(70) as u32;
                put(m, spr, a, tag(q, id, dref, irq, hi));
                a += 16;
            }
            5 => {
                let q = r.below(4) as u32;
                let sub = 0x30_0000 + (k as u32) * 0x100;
                put(m, false, sub, tag(r.below(3) as u32, 6, 0, false, hi));
                put(m, spr, a, tag(q, 5, sub, irq, hi));
                a += 16 + q * 16;
            }
            0 => put(m, spr, a, tag(r.below(30) as u32, 0, dref, irq, hi)),
            _ => put(m, spr, a, tag(r.below(30) as u32, id, dref, irq, hi)),
        }
    }
    base
}

fn kick_regs(m: &mut Mem, chcr: u32, madr: u32, qwc: u32, tadr: u32, asr: [u32; 2]) {
    m.set_hw32(VIF1, chcr);
    m.set_hw32(VIF1 + 0x10, madr);
    m.set_hw32(VIF1 + 0x20, qwc);
    m.set_hw32(VIF1 + 0x30, tadr);
    m.set_hw32(VIF1 + 0x40, asr[0]);
    m.set_hw32(VIF1 + 0x50, asr[1]);
}

fn pair(r: &mut Rng) -> Mem {
    let mut m = Mem::new();
    for (i, b) in m.ram[..0x40_0000].iter_mut().enumerate() {
        *b = (i as u32).wrapping_mul(2654435761).rotate_left(7) as u8;
    }
    for (i, b) in m.spr.iter_mut().enumerate() {
        *b = (i as u32 * 31 + r.below(256) as u32) as u8;
    }
    m
}

fn job(rx: &std::sync::mpsc::Receiver<crate::gs::Job>) -> Option<(Vec<u32>, Vec<(usize, u32)>)> {
    match rx.try_recv() {
        Ok(crate::gs::Job::Vif1(w, mk, _)) => Some((w, mk)),
        _ => None,
    }
}

fn run_case(seed: u64, cap: bool) {
    let mut r = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15).wrapping_add(1));
    let mut a = pair(&mut r);
    let mut b = Mem::new();
    let (txa, rxa) = channel();
    let (txb, rxb) = channel();
    if cap {
        a.gsq = Some(txa);
        b.gsq = Some(txb);
    }
    for round in 0..3 {
        let spr = r.below(4) == 0;
        let (ma, mb) = (&mut a, &mut b);
        let tadr = build(ma, &mut r, spr);
        // the same chain bytes in the second Mem
        mb.ram.copy_from_slice(&ma.ram);
        mb.spr.copy_from_slice(&ma.spr);
        let mode = [1u32, 1, 1, 0][r.below(4) as usize];
        let chcr = 0x100 | 1 | (mode << 2) | if r.below(2) == 0 { 0x40 } else { 0 } | if r.below(2) == 0 { 0x80 } else { 0 } | (r.below(3) as u32) << 4;
        let madr = 0x5_0000 + (r.below(0x100) as u32) * 16;
        let qwc = r.below(6) as u32;
        let asr = [0x2_0000 + (r.below(9) as u32) * 16, 0x2_1000];
        kick_regs(ma, chcr, madr, qwc, tadr, asr);
        kick_regs(mb, chcr, madr, qwc, tadr, asr);
        ma.old_vif1_kick();
        mb.vif1_kick();
        assert_eq!(job(&rxa), job(&rxb), "seed {seed} cap {cap} round {round}");
        assert_eq!(ma.vif1_pend, mb.vif1_pend, "seed {seed} cap {cap} round {round}");
        assert_eq!((ma.vif1_words, ma.vif1_marks, ma.dma_due), (mb.vif1_words, mb.vif1_marks, mb.dma_due), "seed {seed} round {round}");
        assert_eq!(ma.fault, mb.fault, "seed {seed} round {round}");
        assert!(ma.ram == mb.ram && ma.spr == mb.spr, "seed {seed} round {round}: memory");
        ma.vif1_pend = None;
        mb.vif1_pend = None;
    }
}

#[test]
fn vif1_kick_new_is_the_old_one_captured() {
    for seed in 1..=60 {
        run_case(seed, true);
    }
}

#[test]
fn vif1_kick_new_is_the_old_one_uncaptured() {
    for seed in 1..=40 {
        run_case(seed, false);
    }
}

/// A cache-hostile chain: `n` hops to random places over ~28 MB, each a REF tag (data `q` qwords elsewhere) then a NEXT tag.
fn bench_chain(m: &mut Mem, r: &mut Rng, n: usize, q: u32) -> u32 {
    let place = |r: &mut Rng| 0x40_0000 + (r.below(0x1a0_0000 / 64) as u32) * 64;
    let start = place(r);
    let mut a = start;
    for k in 0..n {
        let d = place(r);
        put(m, false, a, tag(q, 3, d, false, 0));
        if k + 1 == n {
            put(m, false, a + 16, tag(0, 0, 0, false, 0));
        } else {
            let nx = place(r);
            put(m, false, a + 16, tag(0, 2, nx, false, 0));
            a = nx;
        }
    }
    start
}

/// `cargo test --release --lib -p ee-oracle -- --ignored --nocapture bench_vif1_kick`: ns per kick, b123 original vs the current kick.
#[test]
#[ignore]
fn bench_vif1_kick() {
    let mut r = Rng(0x1234_5678_9abc_def1);
    for &(n, q) in &[(100usize, 4u32), (400, 8), (400, 32)] {
        let mut m = Mem::new();
        let (tx, rx) = channel();
        m.gsq = Some(tx);
        let tadr = bench_chain(&mut m, &mut r, n, q);
        let mut evict = vec![1u8; 96 << 20];
        let mut tot = [0u128; 2];
        let mut sink = 0u64;
        let reps = 40;
        for rep in 0..reps * 2 {
            let which = rep & 1;
            // flush the caches by streaming a buffer larger than the L3
            for c in evict.chunks_mut(64) {
                c[0] = c[0].wrapping_add(1);
                sink += c[0] as u64;
            }
            kick_regs(&mut m, 0x100 | 1 | (1 << 2) | 0x40, 0x5_0000, 0, tadr, [0; 2]);
            let t = std::time::Instant::now();
            if which == 0 { m.old_vif1_kick() } else { m.vif1_kick() }
            tot[which] += t.elapsed().as_nanos();
            m.vif1_pend = None;
            while rx.try_recv().is_ok() {}
        }
        eprintln!("bench n={n} q={q}: old {} ns/kick, new {} ns/kick (sink {sink})", tot[0] / reps as u128, tot[1] / reps as u128);
    }
}

/// [b130 V] The b124 K2 `vif1_fill` (per-piece `dma_words`), kept for the fill bench / equality test.
fn fill_k2(m: &Mem, segs: &[Seg], words: &mut Vec<u32>, vlen: usize) {
    words.reserve(vlen.saturating_sub(words.len()));
    for s in segs.iter() {
        match *s {
            Seg::Tag(a, b) => words.extend([a, b]),
            Seg::Data(src, q) => m.dma_words(src, q, words),
        }
    }
}

fn fill_segs(r: &mut Rng, n: usize, ram_hi: u32) -> (Vec<Seg>, usize) {
    let mut segs = Vec::new();
    let mut vlen = 0usize;
    for _ in 0..n {
        if r.below(7) == 0 {
            segs.push(Seg::Tag(r.next() as u32, r.next() as u32));
            vlen += 2;
        }
        let q = 1 + r.below(70) as u32;
        let src = match r.below(12) {
            0 => 0x8000_0000 | (r.below(0x3f0) as u32 & !15),  // scratchpad piece
            1 => ram_hi - 16,                                   // runs past the RAM end: the `dma_words` fallback
            _ => 0x4_0000 + (r.below(0x10_0000 / 16) as u32) * 16,
        };
        segs.push(Seg::Data(src, q));
        vlen += q as usize * 4;
    }
    (segs, vlen)
}

#[test]
fn vif1_fill_is_the_old_fill() {
    let mut r = Rng(77);
    let mut m = pair(&mut r);
    for round in 0..40 {
        let (segs, vlen) = fill_segs(&mut r, 1 + round * 7, super::RAM as u32);
        let (mut a, mut b) = (vec![9u32; round % 3], vec![9u32; round % 3]);
        let total = vlen + a.len();
        fill_k2(&m, &segs, &mut a, total);
        m.vif1_fill(&segs, &mut b, total);
        assert_eq!(a, b, "round {round}");
    }
}

/// Warm-cache fill bench (the usual R&C1 stream: ~3000 pieces of ~40 words): `cargo test --release --lib -p ee-oracle -- --ignored --nocapture bench_vif1_fill`.
#[test]
#[ignore]
fn bench_vif1_fill() {
    let mut r = Rng(5);
    let mut m = pair(&mut r);
    let mut segs = Vec::new();
    let mut vlen = 0usize;
    for i in 0..3000u32 {
        segs.push(Seg::Data(0x4_0000 + i * (41 * 16 + 16), 41));
        vlen += 41 * 4;
    }
    let mut w = Vec::with_capacity(vlen);
    let mut tot = [0u128; 2];
    let mut sink = 0u64;
    for rep in 0..400 {
        let which = rep & 1;
        w.clear();
        let t = std::time::Instant::now();
        if which == 0 { fill_k2(&m, &segs, &mut w, vlen) } else { m.vif1_fill(&segs, &mut w, vlen) }
        tot[which] += t.elapsed().as_nanos();
        sink += w[rep] as u64;
    }
    m.vif1_pend = None;
    eprintln!("fill bench 3000 x 41 words: k2 {} ns, new {} ns (sink {sink})", tot[0] / 200, tot[1] / 200);
}

/// [b130 V] Same as `Mem::vif1_fill` but pieces over 128 bytes go out with non-temporal stores (16-byte aligned destination only).
#[cfg(target_arch = "x86_64")]
fn fill_nt(m: &Mem, segs: &[Seg], words: &mut Vec<u32>, vlen: usize) {
    use std::arch::x86_64::*;
    words.reserve(vlen.saturating_sub(words.len()));
    let mut len = words.len();
    for s in segs.iter() {
        let Seg::Data(src, q) = *s else { continue };
        let o = (src & 0x01ff_fff0) as usize;
        let n = q as usize * 16;
        unsafe {
            let d = words.as_mut_ptr().add(len) as *mut u8;
            let sp = m.ram.as_ptr().add(o);
            if n > 128 && (d as usize) % 16 == 0 {
                let mut i = 0;
                while i < n {
                    _mm_stream_si128(d.add(i) as *mut __m128i, _mm_loadu_si128(sp.add(i) as *const __m128i));
                    i += 16;
                }
            } else {
                std::ptr::copy_nonoverlapping(sp, d, n);
            }
        }
        len += n / 4;
    }
    unsafe { _mm_sfence() };
    unsafe { words.set_len(len) };
}

/// A consumer thread that reads every word of each buffer it gets (the gs thread's job, lower bound) and hands it back.
/// `cargo test --release --lib -p ee-oracle -- --ignored --nocapture bench_fill_cross_core`.
#[test]
#[ignore]
fn bench_fill_cross_core() {
    use std::sync::mpsc::channel;
    let mut r = Rng(5);
    let m = pair(&mut r);
    let mut segs = Vec::new();
    let mut vlen = 0usize;
    for i in 0..3000u32 {
        segs.push(Seg::Data(0x4_0000 + i * (41 * 16 + 16), 41));
        vlen += 41 * 4;
    }
    let (tx, rx) = channel::<Vec<u32>>();
    let (btx, brx) = channel::<Vec<u32>>();
    let th = std::thread::spawn(move || {
        let mut s = 0u64;
        while let Ok(v) = rx.recv() {
            if std::env::var_os("FILLBENCH_NOREAD").is_none() {
                for c in v.chunks(1024) {
                    s = s.wrapping_add(c.iter().map(|&x| x as u64).sum::<u64>());
                }
            }
            if std::env::var_os("FILLBENCH_FLUSH").is_some() {
                #[cfg(target_arch = "x86_64")]
                for c in v.chunks(16) {
                    unsafe { std::arch::x86_64::_mm_clflush(c.as_ptr() as *const u8) };
                }
            }
            if btx.send(v).is_err() {
                break;
            }
        }
        s
    });
    for _ in 0..3 {
        tx.send(Vec::with_capacity(vlen)).unwrap();
        // prime: buffers come back through brx
    }
    let mut pool: Vec<Vec<u32>> = Vec::new();
    for _ in 0..3 {
        pool.push(brx.recv().unwrap());
    }
    for v in pool.drain(..) {
        tx.send(v).unwrap();
    }
    let mut tot = [0u128; 3];
    let reps = 300;
    for rep in 0..reps * 3 {
        let which = rep % 3;
        let mut w = brx.recv().unwrap();
        w.clear();
        let t = std::time::Instant::now();
        match which {
            0 => fill_k2(&m, &segs, &mut w, vlen),
            1 => m.vif1_fill(&segs, &mut w, vlen),
            _ => fill_nt(&m, &segs, &mut w, vlen),
        }
        tot[which] += t.elapsed().as_nanos();
        tx.send(w).unwrap();
    }
    drop(tx);
    let _ = th.join();
    eprintln!("cross-core fill 3000 x 41 words: k2 {} ns, new {} ns, nt {} ns", tot[0] / reps as u128, tot[1] / reps as u128, tot[2] / reps as u128);
}