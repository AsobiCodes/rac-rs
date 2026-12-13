//! b124 W: micro bench of the GetWriteWatch call pattern of `mem::ww::Hub` (#[ignore]; run with
//! `cargo test --release -p ee-oracle --lib mem::ww::bench -- --ignored --nocapture --test-threads 1`).
//! It answers what one call costs as a function of the span (pages walked), the pages found written, the reset flag and the
//! number of calls a span is split into, in a process with busy threads (TLB shootdowns reach the CPUs that run them).

use super::{sys, PAGE};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

extern "system" {
    fn VirtualAlloc(addr: *mut u8, size: usize, ty: u32, prot: u32) -> *mut u8;
    fn VirtualFree(addr: *mut u8, size: usize, ty: u32) -> i32;
}

/// One GetWriteWatch over pages [a, b) of the region at `base`; the pages reported.
fn call(base: usize, a: usize, b: usize, reset: bool, addrs: &mut Vec<usize>) -> usize {
    let n = b - a;
    addrs.resize(n, 0);
    let (mut cnt, mut gran) = (n, 0u32);
    // SAFETY: [a, b) lies in the bench's own write-watched allocation; the OS writes `addrs[..n]`.
    let r = unsafe { sys::GetWriteWatch(reset as u32, (base + a * PAGE) as *mut u8, n * PAGE, addrs.as_mut_ptr() as *mut *mut u8, &mut cnt, &mut gran) };
    assert_eq!(r, 0);
    cnt
}

/// ns per poll: `iters` polls of `segs` (each a GetWriteWatch), `dirty` pages of `span` from `a0` written before each poll,
/// a reset at every `reset_every`-th poll (0: never).
fn run(ram: &mut [u8], a0: usize, span: usize, dirty: usize, segs: &[(usize, usize)], reset_every: usize, iters: usize) -> (f64, f64) {
    let base = ram.as_ptr() as usize;
    let mut addrs = Vec::new();
    let mut t = 0u128;
    let mut rep = 0usize;
    for it in 0..iters {
        for k in 0..dirty {
            let p = a0 + k * span / dirty.max(1);
            ram[p * PAGE + (it % 1024) * 4] = it as u8;
        }
        let reset = reset_every != 0 && it % reset_every == 0;
        let t0 = Instant::now();
        for &(a, b) in segs {
            rep += call(base, a, b, reset, &mut addrs);
        }
        t += t0.elapsed().as_nanos();
    }
    (t as f64 / iters as f64, rep as f64 / iters as f64)
}

#[test]
#[ignore]
fn getwritewatch_cost_model() {
    const N: usize = 8192;
    let p = unsafe { VirtualAlloc(std::ptr::null_mut(), N * PAGE, 0x1000 | 0x2000 | 0x20_0000, 4) };
    assert!(!p.is_null());
    let ram = unsafe { std::slice::from_raw_parts_mut(p, N * PAGE) };
    ram.fill(1);
    let busy: usize = std::env::var("W_BUSY").ok().and_then(|v| v.parse().ok()).unwrap_or(6);
    let stop = Arc::new(AtomicBool::new(false));
    let hs: Vec<_> = (0..busy)
        .map(|i| {
            let s = stop.clone();
            std::thread::spawn(move || {
                let mut v = vec![0u64; 4096];
                let mut x = i as u64;
                while !s.load(Ordering::Relaxed) {
                    for e in v.iter_mut() {
                        x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
                        *e ^= x;
                    }
                }
                std::hint::black_box(v);
            })
        })
        .collect();
    let a0 = 256;
    println!("busy threads {busy}");
    for &span in &[64usize, 256, 1024, 4096] {
        for &dirty in &[0usize, 16, 128] {
            if dirty > span {
                continue;
            }
            for &re in &[1usize, 32, 0] {
                let (ns, rep) = run(ram, a0, span, dirty, &[(a0, a0 + span)], re, 3000);
                println!("span {span:5} dirty {dirty:4} reset_every {re:2}: {ns:8.0} ns/poll, {rep:7.1} pages reported");
            }
        }
    }
    // The same 1024 pages split into k equal calls (128 dirty, reset every 32).
    for &k in &[1usize, 4, 16, 64] {
        let segs: Vec<(usize, usize)> = (0..k).map(|i| (a0 + i * 1024 / k, a0 + (i + 1) * 1024 / k)).collect();
        let (ns, _) = run(ram, a0, 1024, 128, &segs, 32, 3000);
        println!("1024 pages in {k:2} calls, dirty 128, reset_every 32: {ns:8.0} ns/poll");
    }
    // Only every 8th page needed: 128 one-page calls against one 1024-page call (128 dirty on those pages).
    let segs: Vec<(usize, usize)> = (0..128).map(|i| (a0 + i * 8, a0 + i * 8 + 1)).collect();
    let (ns, _) = run(ram, a0, 1024, 128, &segs, 32, 3000);
    println!("128 one-page calls, dirty 128, reset_every 32: {ns:8.0} ns/poll");
    // b124 W: the R&C2 pending check: the boot code's probes (31 pages) and the overlay (577 pages) with 314 pages between them,
    // as one 922-page span (b121) against the two runs of `need_runs` (110 pages written per poll across the span).
    let one = [(a0, a0 + 922)];
    let two = [(a0, a0 + 31), (a0 + 345, a0 + 922)];
    for (name, segs) in [("one 922-page span", &one[..]), ("two runs 31 + 577", &two[..])] {
        let (ns, rep) = run(ram, a0, 922, 110, segs, 32, 3000);
        println!("{name}, dirty 110, reset_every 32: {ns:8.0} ns/poll, {rep:6.1} pages reported");
    }
    stop.store(true, Ordering::Relaxed);
    for h in hs {
        h.join().unwrap();
    }
    unsafe { VirtualFree(p, 0, 0x8000) };
}
