//! b117 P: a function profile for the recompiled retail code (R&C2 and R&C1), off by default.
//!
//! `ORACLE_FNPROF=<path>` (read once): `ORACLE_FNPROF_SKIP` seconds (default 8) after the first recompiled table build (`init`), two things run:
//!  * every compiled function's prologue (`Cpu::hand`) counts its calls per entry address (one relaxed load + branch when off);
//!  * a sampler thread reads the game thread's `pc` and `icount` (racy reads, never written) about every 40 us and builds a
//!    histogram per block pc: samples (wall time) and instructions (icount delta between two samples, attributed to the later pc).
//!    The sampler reads through a pointer to the Cpu that last entered a compiled function (`CPU_P`); `Cpu`'s Drop calls `forget`,
//!    which clears it and waits for a read in flight (b118 F, review RV117 m3), so a dropped Cpu is never read.
//! Both are written as TSV every 3 s (`<path>.hist.tsv`: pc samples ins; `<path>.calls.tsv`: entry calls), tmp file + rename. Game RAM
//! and timing of the game are not touched (no writes into the machine).
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, Ordering::Relaxed, Ordering::SeqCst};
use std::sync::OnceLock;

pub static ACTIVE: AtomicBool = AtomicBool::new(false);
/// The Cpu whose `pc` / `icount` the sampler reads (the last one that entered a compiled function); null = none.
static CPU_P: AtomicPtr<crate::cpu::Cpu> = AtomicPtr::new(std::ptr::null_mut());
/// The sampler is between loading `CPU_P` and its last read through it (`forget` waits for false).
static READING: AtomicBool = AtomicBool::new(false);
static CALLS: OnceLock<Box<[AtomicU32]>> = OnceLock::new();
static CALL_TOTAL: AtomicU64 = AtomicU64::new(0);

/// Reads the environment once and starts the sampler. Idempotent.
pub fn init() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        let Ok(path) = std::env::var("ORACLE_FNPROF") else { return };
        if path.is_empty() {
            return;
        }
        let skip: f64 = std::env::var("ORACLE_FNPROF_SKIP").ok().and_then(|v| v.parse().ok()).unwrap_or(8.0);
        let _ = CALLS.set((0..(0x200_0000usize >> 2)).map(|_| AtomicU32::new(0)).collect());
        let _ = std::thread::Builder::new().name("fnprof".into()).spawn(move || sampler(path, skip));
    });
}

/// Is the profile switched on (the table build then gives every entry a hand bit)?
pub fn enabled() -> bool {
    CALLS.get().is_some()
}

/// Called from `run_hand` while `ACTIVE`: counts the call and remembers which Cpu the sampler reads.
/// A Cpu that is MOVED (not dropped) after its last `enter` leaves `CPU_P` stale until the next `enter` (Drop does not run for a
/// moved-from value); profile mode only, the pointer is re-stored at every enter from the Cpu's new address.
#[cold]
#[inline(never)]
pub fn enter(entry: u32, cpu: *const crate::cpu::Cpu) {
    if let Some(c) = CALLS.get() {
        let i = ((entry & 0x01ff_ffff) >> 2) as usize;
        let a = &c[i];
        a.store(a.load(Relaxed).wrapping_add(1), Relaxed);
        CALL_TOTAL.store(CALL_TOTAL.load(Relaxed).wrapping_add(1), Relaxed);
    }
    if CPU_P.load(Relaxed) != cpu as *mut _ {
        CPU_P.store(cpu as *mut _, SeqCst);
    }
}

/// `Cpu`'s Drop: if the sampler reads this Cpu, stop it (clear `CPU_P`) and wait until a read in flight is done. Nothing to do
/// (one load) when the profile is off. SeqCst on both sides: either the sampler sees the null, or this sees its `READING`.
pub fn forget(cpu: *const crate::cpu::Cpu) {
    if CPU_P.load(Relaxed).is_null() {
        return;
    }
    if CPU_P.compare_exchange(cpu as *mut _, std::ptr::null_mut(), SeqCst, SeqCst).is_ok() {
        while READING.load(SeqCst) {
            std::hint::spin_loop();
        }
    }
}

/// One racy read of the sampled Cpu's (pc, icount); None when no Cpu is set.
fn read_cpu() -> Option<(u32, u64)> {
    READING.store(true, SeqCst);
    let p = CPU_P.load(SeqCst);
    let v = if p.is_null() {
        None
    } else {
        // SAFETY: `p` was a live Cpu when stored; its Drop (`forget`) clears CPU_P and waits while READING, so it stays live until
        // READING is false again. Volatile reads of plain fields the game thread writes: racy by design, never written here.
        Some(unsafe { (std::ptr::addr_of!((*p).pc).read_volatile(), std::ptr::addr_of!((*p).icount).read_volatile()) })
    };
    READING.store(false, SeqCst);
    v
}

fn sampler(path: String, skip: f64) {
    use std::time::{Duration, Instant};
    // wait the skip time from the first table build (`init`); the call counters start with ACTIVE
    let t0 = Instant::now();
    while Instant::now().duration_since(t0) < Duration::from_secs_f64(skip.max(0.0)) {
        std::thread::sleep(Duration::from_millis(20));
    }
    ACTIVE.store(true, Relaxed);
    let mut hist: HashMap<u32, [u64; 2]> = HashMap::with_capacity(1 << 16);
    let (mut last_ic, mut last_dump, mut total) = (0u64, Instant::now(), 0u64);
    let mut tick = Instant::now();
    loop {
        let Some((pc, ic)) = read_cpu() else {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        };
        let d = ic.wrapping_sub(last_ic);
        let e = hist.entry(pc).or_insert([0, 0]);
        e[0] += 1;
        if last_ic != 0 && d < 1_000_000 {
            e[1] += d;
        }
        last_ic = ic;
        total += 1;
        if Instant::now().duration_since(last_dump) >= Duration::from_secs(3) {
            last_dump = Instant::now();
            dump(&path, &hist, total, ic);
        }
        // ~40 us between samples: a short spin (a sleep would round up to the timer tick)
        tick += Duration::from_micros(40);
        while Instant::now() < tick {
            std::hint::spin_loop();
        }
        if Instant::now().duration_since(tick) > Duration::from_millis(5) {
            tick = Instant::now();
        }
    }
}

fn dump(path: &str, hist: &HashMap<u32, [u64; 2]>, total: u64, ic: u64) {
    use std::io::Write;
    let mut h: Vec<_> = hist.iter().collect();
    h.sort_by_key(|x| *x.0);
    let mut s = String::with_capacity(h.len() * 24 + 64);
    s.push_str(&format!("# samples {} icount {} calls {}\n", total, ic, CALL_TOTAL.load(Relaxed)));
    for (pc, v) in h {
        s.push_str(&format!("{:x}\t{}\t{}\n", pc, v[0], v[1]));
    }
    let mut c = String::new();
    if let Some(calls) = CALLS.get() {
        for (i, a) in calls.iter().enumerate() {
            let n = a.load(Relaxed);
            if n != 0 {
                c.push_str(&format!("{:x}\t{}\n", i << 2, n));
            }
        }
    }
    for (name, body) in [("hist", &s), ("calls", &c)] {
        let (tmp, fin) = (format!("{path}.{name}.tmp"), format!("{path}.{name}.tsv"));
        if std::fs::File::create(&tmp).and_then(|mut f| f.write_all(body.as_bytes())).is_ok() {
            let _ = std::fs::rename(&tmp, &fin);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// b118 F (RV117 m3): a dropped Cpu is no longer read; dropping another Cpu leaves the sampled one alone.
    #[test]
    fn drop_clears_the_sampled_cpu() {
        let a = Box::new(crate::cpu::Cpu::new(crate::mem::Mem::new()));
        let b = Box::new(crate::cpu::Cpu::new(crate::mem::Mem::new()));
        enter(0x10_0000, &*a);
        assert_eq!(read_cpu().map(|x| x.0), Some(a.pc));
        drop(b);
        assert!(read_cpu().is_some(), "another Cpu's drop keeps the pointer");
        drop(a);
        assert!(read_cpu().is_none(), "the sampled Cpu's drop clears it");
        assert!(!READING.load(SeqCst));
    }
}
