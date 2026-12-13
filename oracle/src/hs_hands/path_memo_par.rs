//! Build 132 M: a record's runs 1 and 2 (markers !A and C) on two worker threads while run 0 (markers A) runs on the game thread
//! exactly as before (`run_once`). Why: tour b131 B item 8 / F2: the first Kerwan death from a savestate (in real play: the level
//! start, b132 M find-out run `trav1`) records 13 keys = 39 compiled runs of the whole call (~23 M instructions), most of that
//! field's extra time; the three runs of a record are independent (same entry state, other markers), so two of them can run
//! beside the game thread.
//!
//! DEFAULT OFF since build 133 M2 (`RAC_HS_MEMO_PAR=1` = on). Review RV132 A M1 [C] + tour b132 B: a worker is a second `Cpu`
//! with no recompiled table (`rec` None) and no cold-boot hooks, so no hand runs there, but also every callee in ANOTHER crate:
//! the generated code calls those through `call_dyn`, which without a table steps the INTERPRETER to the return (Kerwan: main
//! and its same-crate callees are direct calls; hermite's VSCALE / VADD, dist3 and tangent's helpers go through `call_dyn`,
//! ~40 % of a call's instructions, ~12 ns each interpreted vs ~1 ns compiled). A worker run takes ~5-6x run 0, so the record
//! waits for the workers: tour b132 B death-1 worst ee median b131 139 / b132 156 / b132 PAR=0 157 ms, no gain. Giving the
//! workers the compiled callees needs a worker-side table (`rec::Table` keeps `Cell` caches, so it cannot be shared) and a
//! bench on real generated bodies (ee-oracle's tests have none): not done.
//!
//! What a worker gets: all 336 register lanes (the run's inputs), the stack area sp-0x700..sp as it is with the run's window
//! lanes and cursor copy written over it, the point region, the code of the call tree, the scratchpad and the VU0 memories; the
//! instruction count, pc / npc and `now` as `run_call` starts them, no event inside the call (due = count + `GUARD_INSNS`). It
//! calls the table's compiled function at the hand's entry (`get_dyn`); its compiled blocks and same-crate direct callees run
//! compiled, the rest interpreted (above). The call tree reads nothing but code, registers, the stack, the cursor and the points
//! (b130 H [C]), and compiled and interpreted code give the same state, so a worker run leaves the same output lanes and
//! instruction count as the game-thread run with the same inputs; a difference could only turn the record into a refusal (the
//! classification needs all three runs), never a wrong rule. `RAC_HS_MEMO_CHECK=1` proves every replay against the retail call.
//! A worker run that does not hand back a finished call (the compiled function left early, a stop, a panic, not finished within
//! `WAIT`) is run again on the game thread (`run_once`, counted `par_back`). The game thread waits on a channel (parked, no spin).
//!
//! Stopping a slow worker (review RV132 A m1, said truthfully): its quit mark (`rec::QUIT_QUIET`, no log line) is read only by
//! INTERPRETED code (`call_dyn_frame`'s loop, `run_call`); past its guard a compiled block's `poll` keeps answering true (the
//! worker's field tick is `u64::MAX`, so `Mem::mature` never brings the due back). A worker stuck in a loop that never leaves
//! compiled code would therefore not stop: after `2 * WAIT` it is abandoned (its run goes to the game thread) and keeps a core
//! until the process ends. In this call tree every hermite step makes `call_dyn` calls, which the worker interprets, so a
//! stuck worker stops at the next one.
use super::*;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed as R};
use std::time::Duration;

/// A worker never takes longer than this for one run (a 4096-point path is ~13 M instructions, ~50 ms); past it the worker is
/// told to stop and its run goes to the game thread.
const WAIT: Duration = Duration::from_secs(2);
/// Stack of a worker thread (the compiled call nests a few Rust frames per retail call level).
const STACK: usize = 16 << 20;

pub(super) fn par_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if let Some(f) = FORCE.with(|f| f.get()) {
        return f;
    }
    *ON.get_or_init(|| env_flag("RAC_HS_MEMO_PAR", false))
}

thread_local! {
    /// Tests: the parallel path on / off on this thread whatever `RAC_HS_MEMO_PAR` says (None = the switch).
    static FORCE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
pub(super) fn force(on: Option<bool>) {
    FORCE.with(|f| f.set(on));
}

/// Worker runs started / runs done on the game thread instead (a failed spawn, a run not handed back) (stats line).
pub static PAR_RUNS: AtomicU64 = AtomicU64::new(0);
pub static PAR_BACK: AtomicU64 = AtomicU64::new(0);

/// A worker CPU, moved to its thread for one run and back.
struct Worker(Box<Cpu>);
// SAFETY: the worker's Cpu has no recompiled table (`rec` None, the core view's hot pointer None) and no cold-boot hooks, so it
// holds no pointer into the game thread's state; it is used by one thread at a time (moved into the worker thread, back by join).
unsafe impl Send for Worker {}

thread_local! {
    static POOL: std::cell::RefCell<Vec<Worker>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn take_worker() -> Worker {
    POOL.with(|p| p.borrow_mut().pop()).unwrap_or_else(|| Worker(Box::new(Cpu::new(crate::mem::Mem::new()))))
}

/// The entry state of one worker run (copied on the game thread before any run starts).
struct Job {
    sh: Shape,
    inp: Vec<u32>,
    px: u32,
    stack: Vec<u8>,
    q: Vec<u8>,
    code: Vec<(u32, Vec<u8>)>,
    spr: Vec<u8>,
    vu0m: Vec<u8>,
    vu0d: Vec<u8>,
    ic0: u64,
    f: fn(&mut ee_core::cpu::Cpu),
}

/// One run on worker `w` (state written in the order the game-thread run has it: code, stack area, points, then the inputs).
fn work(w: &mut Cpu, j: &Job) -> Option<Run> {
    let s = j.sh.sp;
    w.stop = None;
    for (a, b) in &j.code {
        w.mem.ram[*a as usize..*a as usize + b.len()].copy_from_slice(b);
    }
    let lo = (s - LOW) as usize;
    w.mem.ram[lo..s as usize].copy_from_slice(&j.stack);
    let qa = j.sh.q as usize;
    w.mem.ram[qa..qa + j.q.len()].copy_from_slice(&j.q);
    w.mem.spr.copy_from_slice(&j.spr);
    w.mem.vu0m.copy_from_slice(&j.vu0m);
    w.mem.vu0m_changed();
    w.mem.vu0d.copy_from_slice(&j.vu0d);
    put_inputs(w, &j.sh, &j.inp, j.px);
    (w.icount, w.pc, w.npc) = (j.ic0, j.sh.base, j.sh.base.wrapping_add(4));
    w.mem.now = j.ic0;
    w.mem.set_due(j.ic0 + GUARD_INSNS);
    let fr = Frame::enter(w);
    (j.f)(w.core_mut());
    if w.stop.is_some() || !fr.done(w) || w.icount.wrapping_sub(j.ic0) > GUARD_INSNS {
        return None;
    }
    let shx = Shape { p: j.px, ..j.sh };
    Some(Run { inp: j.inp.clone(), out: (0..nout(j.sh.n)).map(|l| output(w, l, &shx)).collect(), delta: w.icount.wrapping_sub(j.ic0) })
}

/// Waits (parked) for a worker's run; None when it did not hand one back in time (abandoned with its Cpu) or panicked.
fn join(rx: &std::sync::mpsc::Receiver<(Worker, Option<Run>)>, quit: &AtomicU8) -> Option<Option<Run>> {
    use std::sync::mpsc::RecvTimeoutError::Timeout;
    let (w, r, told) = match rx.recv_timeout(WAIT) {
        Ok((w, r)) => (w, r, false),
        Err(Timeout) => {
            // only interpreted code reads the mark (module doc): a worker in a compiled loop does not stop
            quit.store(crate::rec::QUIT_QUIET, R);
            match rx.recv_timeout(WAIT) {
                Ok((w, r)) => (w, r, true),
                Err(Timeout) => {
                    eprintln!("hs memo path_spline_lengths: a record worker did not finish: its run goes to the game thread");
                    return None;
                }
                Err(_) => return None,
            }
        }
        Err(_) => return None, // the worker panicked (its sender dropped)
    };
    if !told {
        POOL.with(|p| p.borrow_mut().push(w));
    }
    Some(r)
}

/// The three record runs with runs 1 and 2 on workers. None: the parallel path is off or cannot run here (no table or no compiled
/// function at the entry: the unit tests without a table; a stubbed entry), the caller runs all three on the game thread.
/// Some(None): a run did not come back (no record, as before).
pub(super) fn runs(c: &mut Cpu, sh: &Shape, code: &[(u32, u32)]) -> Option<Option<Vec<Run>>> {
    if !par_on() {
        return None;
    }
    let f = c.rec.as_ref()?.get_dyn(sh.base)?;
    let i = ((sh.base & 0x01ff_ffff) >> 2) as usize;
    if c.stub_bits.get(i >> 6).map_or(true, |w| w >> (i & 63) & 1 != 0) {
        return None;
    }
    let s = sh.sp;
    let qlen = 0x10 + 16 * sh.n as usize;
    let job = |c: &Cpu, x: usize| {
        let (inp, px) = run_inputs(c, sh, x);
        Job {
            sh: *sh,
            inp,
            px,
            stack: c.mem.ram[(s - LOW) as usize..s as usize].to_vec(),
            q: c.mem.ram[sh.q as usize..sh.q as usize + qlen].to_vec(),
            code: code.iter().map(|&(a, n)| (a, c.mem.ram[a as usize..(a + n) as usize].to_vec())).collect(),
            spr: c.mem.spr.clone(),
            vu0m: c.mem.vu0m.clone(),
            vu0d: c.mem.vu0d.clone(),
            ic0: c.icount,
            f,
        }
    };
    let mut handles = Vec::with_capacity(2);
    for x in 1..3 {
        let j = job(c, x);
        let mut w = take_worker();
        let quit = w.0.quit.clone();
        quit.store(0, R);
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let h = std::thread::Builder::new().name("hs-memo-rec".into()).stack_size(STACK).spawn(move || {
            let r = work(&mut w.0, &j);
            let _ = tx.send((w, r)); // the game thread may have given up on this run
        });
        // review RV132 A n3: only a worker that runs counts (a failed spawn is run on the game thread: `par_back`)
        let rx = h.ok().map(|_| {
            PAR_RUNS.fetch_add(1, R);
            rx
        });
        handles.push((x, rx, quit));
    }
    let mut runs = vec![run_once(c, sh, 0)];
    for (x, rx, quit) in handles {
        let r = rx.and_then(|rx| join(&rx, &quit)).flatten();
        runs.push(match r {
            Some(r) => Some(r),
            None => {
                PAR_BACK.fetch_add(1, R);
                run_once(c, sh, x)
            }
        });
    }
    Some(runs.into_iter().collect())
}
