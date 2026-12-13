//! [PC] Which host call the game thread is in (b114 F1, the field-1 stall "spin: no vblank wait within 20s"). The game thread marks
//! each host call a guest run makes (a PC hand, a host / HLE stub, the frame callback, a recompiled-table build, a nested guest call
//! from a hand) with a small stack of atomics: kind, guest pc and start time at entry, popped at exit. `Machine::frame` reads it when
//! its wall-clock timeout fires, before it asks the thread to stop, so the log names the call the thread was blocked in (the hang
//! report's pc samples are taken after the stop and say nothing). One writer at a time (whoever holds the `&mut Cpu`: the game thread,
//! or the host between fields while that thread is parked, the channel hand-off ordering the two), racy readers (`Machine::frame`'s
//! timeout): the depth is stored Release and loaded Acquire, so a reader that sees a level also sees that level's kind and start
//! (b115 F2, RV114 m1); the rest Relaxed, no lock, no allocation; game RAM is never touched. Kind and start share one word per level
//! (b116 F3, RV115 n3), so a reader never pairs one mark's kind with another mark's start.
//!
//! RULE (b115 F2, RV114 M1): every guest run started from host code is inside a `Kind::Call` mark (`Cpu::call`; rac-rs
//! `engine/omni/frame_wait.rs run_to_return` = a mod hook's `original` / `call_game`): the safety net (`field_wait`) reads the innermost
//! mark, and a guest spin under a host mark without its own `Call` would count as a host wait (up to HOST_CAP instead of FRAME_TIMEOUT).
//! The EXACT speed hands' `hs::call` stay unmarked: they run inside guest code, where the innermost mark is already the right one.
//! Unit tests that `step` a bare `Cpu` (no `Machine`, no field wait) are outside the rule (b116 F3, RV115 n1: rac1
//! `modcam/water_path.rs` tests; its game-side walk `run` goes through `Cpu::call`).
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::{Acquire, Relaxed, Release}};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// What the game thread is doing at one level of the mark stack.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Kind {
    /// The frame callback (`Machine::start` vblank_cb): `Cpu::vblank` and the table rebuild before the done / go hand-off.
    Vblank = 1,
    /// A registered hand (`Cpu::run_hand`): rac-rs PC hooks and mod hooks.
    Hand = 2,
    /// A host stub (`Cpu::add_host_stub`).
    HostStub = 3,
    /// A named HLE stub (`Cpu::stub`: sceSifCallRpc, sceSifBindRpc, the pad read, stubs.txt rules).
    Stub = 4,
    /// The cold-boot kernel's stub (`cold::stub`).
    Cold = 5,
    /// A recompiled-table build (`rec::Table::build`, with the `ver::on_rebuild` host callback).
    Rebuild = 6,
    /// Guest code run by a host call (`Cpu::call`, e.g. a hand running retail's body).
    Call = 7,
}

impl Kind {
    fn name(k: u8) -> &'static str {
        match k {
            1 => "vblank callback",
            2 => "hand",
            3 => "host stub",
            4 => "HLE stub",
            5 => "cold kernel stub",
            6 => "rec table build",
            7 => "nested guest call",
            _ => "?",
        }
    }
}

/// Levels kept; deeper marks only count the depth.
const DEPTH: usize = 8;

/// The mark stack of one machine (`Cpu::mark`, shared with `Machine` through the Arc).
#[derive(Default)]
pub struct Marks {
    depth: AtomicU32,
    /// kind << KIND_SHIFT | microseconds since `epoch` at entry, per level: one word, so `innermost` reads both from the same mark
    /// (b116 F3, RV115 n3; two words could pair a new mark's kind with the previous mark's older start).
    at: [AtomicU64; DEPTH],
    /// Guest pc at entry, per level (`report` only).
    pc: [AtomicU32; DEPTH],
    /// Host calls entered so far (shows progress between two samples). One writer at a time (module doc): a load and a store, no
    /// locked add (b115 F2, RV114 m2), as `depth` always did.
    seq: AtomicU64,
}

fn epoch() -> Instant {
    static E: OnceLock<Instant> = OnceLock::new();
    *E.get_or_init(Instant::now)
}

fn now_us() -> u64 {
    epoch().elapsed().as_micros() as u64
}

/// `Marks::at`: the kind's place in the word; the start (µs, 56 bits = 2,000+ years) below it.
const KIND_SHIFT: u32 = 56;
const START_MASK: u64 = (1 << KIND_SHIFT) - 1;

/// One `Marks::at` word: (kind, start µs).
#[inline]
fn unpack(a: u64) -> (u8, u64) {
    ((a >> KIND_SHIFT) as u8, a & START_MASK)
}

/// One mark; popped when dropped (also on an unwind through it). A raw pointer, so the caller's `Cpu` stays free to borrow: the stack
/// lives in an `Arc` the `Cpu` holds for its whole life, longer than any call it marks.
pub struct Mark(*const Marks);

impl Marks {
    /// Enters a host call of `kind` at guest pc `pc`.
    #[inline]
    pub fn enter(&self, kind: Kind, pc: u32) -> Mark {
        let d = self.depth.load(Relaxed) as usize;
        if d < DEPTH {
            self.pc[d].store(pc, Relaxed);
            self.at[d].store((kind as u64) << KIND_SHIFT | (now_us() & START_MASK), Relaxed);
        }
        // Release: a reader that loads this depth (Acquire) sees the `pc` / `at` above, never an older mark's at this level.
        self.depth.store(d as u32 + 1, Release);
        self.seq.store(self.seq.load(Relaxed).wrapping_add(1), Relaxed);
        Mark(self as *const Marks)
    }

    /// The stack as text, innermost last: "hand 0x2a71ac 19840 ms > nested guest call 0x2a71ac 19839 ms" (empty: in guest code).
    pub fn report(&self) -> String {
        let d = self.depth.load(Acquire) as usize;
        let now = now_us();
        let mut s = String::new();
        for k in 0..d.min(DEPTH) {
            let (kind, start) = unpack(self.at[k].load(Relaxed));
            let ms = now.saturating_sub(start) / 1000;
            if !s.is_empty() {
                s.push_str(" > ");
            }
            s.push_str(&format!("{} {:08x} {} ms", Kind::name(kind), self.pc[k].load(Relaxed), ms));
        }
        if d > DEPTH {
            s.push_str(&format!(" > ({} deeper)", d - DEPTH));
        }
        if s.is_empty() {
            s.push_str("guest code (no host call)");
        }
        format!("{s} [host calls {}]", self.seq.load(Relaxed))
    }

    /// The innermost mark's kind (None: in guest code).
    pub fn top(&self) -> Option<u8> {
        let d = self.depth.load(Acquire) as usize;
        (d > 0 && d <= DEPTH).then(|| unpack(self.at[d - 1].load(Relaxed)).0)
    }

    /// The innermost mark's kind and age in ms, from one read of the depth and one of that level's word, so kind and age belong to
    /// the same mark (None: in guest code, or deeper than the kept levels).
    pub fn innermost(&self) -> Option<(u8, u64)> {
        let d = self.depth.load(Acquire) as usize;
        (d > 0 && d <= DEPTH).then(|| {
            let (k, start) = unpack(self.at[d - 1].load(Relaxed));
            (k, now_us().saturating_sub(start) / 1000)
        })
    }

    /// b126 Q5b (rac-rs#132): the innermost mark's kind name and guest pc at entry (None: in guest code, or deeper than the kept
    /// levels). Only the first unmapped access asks (`Mem::note_fault`), so a fault message names the host call it came from.
    pub fn innermost_at(&self) -> Option<(&'static str, u32)> {
        let d = self.depth.load(Acquire) as usize;
        (d > 0 && d <= DEPTH).then(|| (Kind::name(unpack(self.at[d - 1].load(Relaxed)).0), self.pc[d - 1].load(Relaxed)))
    }
}

/// Whether a mark kind is host code that returns by itself (the frame callback, a hand, a stub, the cold kernel stub, a table build),
/// not guest code (`Call`, or no mark).
pub fn host_kind(k: u8) -> bool {
    (Kind::Vblank as u8..=Kind::Rebuild as u8).contains(&k)
}

/// b114 F1 safety net (lib.rs `Machine::frame`): a field that waits in a host call longer than this counts as a host wait.
pub const HOST_MIN_AGE_MS: u64 = 1000;
/// How long one more wait on a host call lasts (one log line each).
pub const HOST_SLICE: Duration = Duration::from_secs(10);
/// The whole field's wait, host waits included, never goes past this; then the old stop path.
pub const HOST_CAP: Duration = Duration::from_secs(180);

/// What `Machine::frame` does when its wait for the field ran out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FieldWait {
    /// The game thread sits in a host call (not a guest spin): wait this much more.
    Host(Duration),
    /// The thread left a long host call and runs guest code: the rest of the guest's own limit, counted from the last check that
    /// still saw the host call.
    Guest(Duration),
    /// A guest spin (no host call, a nested guest call, a short host call) or the cap: stop the thread.
    Stop,
}

/// The safety-net rule, pure. `innermost` = `Marks::innermost()` (kind, age ms); `waited` = the field's wait so far; `since_host` =
/// time since the last check that answered `Host` (None: none yet); `guest_limit` = FRAME_TIMEOUT. A guest spin keeps its old limit:
/// the first check (no host wait seen) stops it, and after a host wait it gets `guest_limit` from that host wait's last sighting.
pub fn field_wait(innermost: Option<(u8, u64)>, waited: Duration, since_host: Option<Duration>, guest_limit: Duration) -> FieldWait {
    let Some(left) = HOST_CAP.checked_sub(waited).filter(|d| !d.is_zero()) else {
        return FieldWait::Stop;
    };
    match (innermost, since_host) {
        (Some((k, age)), _) if host_kind(k) && age >= HOST_MIN_AGE_MS => FieldWait::Host(HOST_SLICE.min(left)),
        (_, Some(s)) if s < guest_limit => FieldWait::Guest((guest_limit - s).min(left)),
        _ => FieldWait::Stop,
    }
}

impl Drop for Mark {
    #[inline]
    fn drop(&mut self) {
        // Safety: see `Mark`.
        let m = unsafe { &*self.0 };
        let d = m.depth.load(Relaxed);
        m.depth.store(d.saturating_sub(1), Release);
    }
}

/// A new, empty mark stack.
pub fn new() -> Arc<Marks> {
    Arc::new(Marks::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_marks_pop_in_order_and_report_innermost_last() {
        let m = Marks::default();
        assert_eq!(m.top(), None);
        assert!(m.report().starts_with("guest code"));
        {
            let _a = m.enter(Kind::Hand, 0x2a71ac);
            {
                let _b = m.enter(Kind::Call, 0x2a71ac);
                assert_eq!(m.top(), Some(Kind::Call as u8));
                let r = m.report();
                assert!(r.starts_with("hand 002a71ac") && r.contains("> nested guest call 002a71ac"), "{r}");
            }
            assert_eq!(m.top(), Some(Kind::Hand as u8));
        }
        assert_eq!(m.top(), None);
        assert!(m.report().ends_with("[host calls 2]"));
    }

    #[test]
    fn a_mark_pops_on_unwind() {
        let m = Marks::default();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _a = m.enter(Kind::Stub, 0x1234);
            panic!("unwind");
        }));
        assert!(r.is_err());
        assert_eq!(m.top(), None);
    }

    const S20: Duration = Duration::from_secs(20);

    #[test]
    fn field_wait_stops_a_guest_spin_at_the_first_timeout() {
        // No host call, a nested guest call (a hand running retail's body), a short host call, a mark deeper than the kept levels.
        assert_eq!(field_wait(None, S20, None, S20), FieldWait::Stop);
        assert_eq!(field_wait(Some((Kind::Call as u8, 19_000)), S20, None, S20), FieldWait::Stop);
        assert_eq!(field_wait(Some((Kind::Stub as u8, 3)), S20, None, S20), FieldWait::Stop);
        assert_eq!(field_wait(Some((0, 19_000)), S20, None, S20), FieldWait::Stop);
        assert_eq!(field_wait(Some((99, 19_000)), S20, None, S20), FieldWait::Stop);
    }

    #[test]
    fn field_wait_keeps_waiting_on_a_long_host_call_up_to_the_cap() {
        for k in [Kind::Vblank, Kind::Hand, Kind::HostStub, Kind::Stub, Kind::Cold, Kind::Rebuild] {
            assert_eq!(field_wait(Some((k as u8, 19_500)), S20, None, S20), FieldWait::Host(HOST_SLICE), "{k:?}");
        }
        let near = HOST_CAP - Duration::from_secs(4);
        assert_eq!(field_wait(Some((Kind::Hand as u8, 170_000)), near, Some(HOST_SLICE), S20), FieldWait::Host(Duration::from_secs(4)));
        assert_eq!(field_wait(Some((Kind::Hand as u8, 180_000)), HOST_CAP, Some(HOST_SLICE), S20), FieldWait::Stop);
        assert_eq!(field_wait(Some((Kind::Hand as u8, 200_000)), HOST_CAP + S20, None, S20), FieldWait::Stop);
    }

    #[test]
    fn field_wait_gives_guest_code_its_own_limit_after_a_host_wait() {
        let w = Duration::from_secs(40);
        // The host call ended 10 s ago (last seen at the previous check): the guest has 10 s left of its 20 s.
        assert_eq!(field_wait(None, w, Some(HOST_SLICE), S20), FieldWait::Guest(HOST_SLICE));
        assert_eq!(field_wait(Some((Kind::Call as u8, 9_000)), w, Some(HOST_SLICE), S20), FieldWait::Guest(HOST_SLICE));
        // Its 20 s are used up: stop.
        assert_eq!(field_wait(None, w, Some(S20), S20), FieldWait::Stop);
        // Never past the cap.
        assert_eq!(field_wait(None, HOST_CAP - Duration::from_secs(3), Some(Duration::from_secs(1)), S20), FieldWait::Guest(Duration::from_secs(3)));
    }

    #[test]
    fn a_guest_run_under_a_hand_is_a_guest_spin() {
        // b115 F2 (RV114 M1): a mod hook (a hand) whose `original` runs retail code (frame_wait::run_to_return) pushes a Call mark,
        // so a spin in that retail code stops at the guest limit instead of waiting on as a host call.
        let m = Marks::default();
        let _hook = m.enter(Kind::Hand, 0x2a71ac);
        assert_eq!(field_wait(Some((Kind::Hand as u8, 20_000)), S20, None, S20), FieldWait::Host(HOST_SLICE), "unmarked: the old fault");
        let _run = m.enter(Kind::Call, 0x2a71ac);
        let (k, age) = m.innermost().unwrap();
        assert_eq!(k, Kind::Call as u8);
        assert_eq!(field_wait(Some((k, age)), S20, None, S20), FieldWait::Stop);
        assert_eq!(field_wait(Some((k, 20_000)), S20, None, S20), FieldWait::Stop, "however long the guest run");
    }

    #[test]
    fn innermost_reads_kind_and_age() {
        let m = Marks::default();
        assert_eq!(m.innermost(), None);
        let _a = m.enter(Kind::Hand, 0x1000);
        let _b = m.enter(Kind::Stub, 0x2000);
        let (k, age) = m.innermost().unwrap();
        assert_eq!(k, Kind::Stub as u8);
        assert!(age < 60_000);
    }

    #[test]
    fn the_at_word_keeps_each_kind_and_its_start() {
        // b116 F3 (RV115 n3): kind and start share one word; every kind round-trips and the start stays the entry time.
        let m = Marks::default();
        for k in [Kind::Vblank, Kind::Hand, Kind::HostStub, Kind::Stub, Kind::Cold, Kind::Rebuild, Kind::Call] {
            let _g = m.enter(k, 0x1234);
            assert_eq!(m.top(), Some(k as u8));
            let (kind, age) = m.innermost().unwrap();
            assert_eq!(kind, k as u8);
            assert!(age < 60_000, "{k:?} age {age}");
            assert_eq!(host_kind(kind), k != Kind::Call, "{k:?}");
        }
        assert_eq!(unpack((Kind::Rebuild as u64) << KIND_SHIFT | START_MASK), (Kind::Rebuild as u8, START_MASK));
        assert!(!host_kind(0) && !host_kind(99));
    }

    #[test]
    fn deep_stacks_count_without_overflow() {
        let m = Marks::default();
        let g: Vec<_> = (0..DEPTH as u32 + 3).map(|k| m.enter(Kind::Call, k)).collect();
        assert!(m.report().contains("(3 deeper)"));
        drop(g);
        assert_eq!(m.top(), None);
    }
}
