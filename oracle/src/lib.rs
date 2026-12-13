//! ee-oracle: retail R&C1 EE code run from a PCSX2 savestate (interpreter).
//! The `ee-oracle` binary diffs a run against a second savestate; `Machine`
//! is the per-frame driver rac-rs uses to play from a savestate.

/// A debug switch read once per process (`std::env::var(name).is_ok()`): per-RPC, per-sound-command and per-vblank
/// paths took the environment lock and a UTF-16 conversion on every call (RV7-F3). Nothing sets these at run time.
macro_rules! env_on {
    ($name:literal) => {{
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| std::env::var($name).is_ok())
    }};
}

pub mod isolvl;
#[allow(dead_code)]
mod wad;
pub mod clock;
pub mod cold;
pub mod ver;
pub mod cpu;
pub use ee_core::fpu;
pub mod gate;
pub mod hs;
pub mod hs_fast;
pub mod hs_hands;
pub mod hs_reloc;
pub mod hostmark;
pub mod fnprof_rt;
pub mod gs;
pub mod hle;
pub mod mc;
pub mod mem;
pub mod snapfile;
pub mod statefile;
pub mod statedyn;
mod cold_save;
pub mod snd989;
pub mod spu2;
pub mod rec;
pub mod rc2;
pub mod rc1core;
pub mod vif;
mod vu;
mod vu0_prog0;
mod vu0_prog1;
mod vu0_prog1b;
mod vu0_prog9hi;
pub mod skinff;
pub mod vu0aot;

use cpu::Cpu;
use mem::Mem;

/// The R&C1 level byte (PAL / USA 0x15ed84; Japan 0x15ee84, `rc1core`).
#[inline]
pub(crate) fn level_addr() -> u32 {
    rc1core::c().level
}
// The vblank poll loop (boot 0x118cb0), sceGsSyncV's INTC_STAT poll head (FUN_00118bd0 +0x40, `Cpu::poll_ff`) and the pad
// read (FUN_00124bd8) are per game: `ver::Addrs` (R&C1 `ver::RC1_ADDRS`, R&C2 `rc2::ADDRS`); the vblank one is also `Cpu::vblank_pc`.

/// A savestate (p2s.py output) to run: `load_raw`, then the RPC calls in flight in it are completed
/// (`Cpu::finish_rpcs_in_flight`).
pub fn load(dir: &str) -> Cpu {
    let mut c = load_raw(dir);
    c.finish_rpcs_in_flight();
    c
}

/// A savestate exactly as retail left it (RAM untouched): for states that are only compared against, never run.
pub fn load_raw(dir: &str) -> Cpu {
    let rd = |n: &str| std::fs::read(format!("{dir}/{n}")).unwrap_or_else(|e| panic!("{dir}/{n}: {e}"));
    let mut m = Mem::new();
    let cp = |dst: &mut Vec<u8>, src: Vec<u8>| {
        let n = dst.len().min(src.len());
        dst[..n].copy_from_slice(&src[..n]);
    };
    cp(&mut m.ram, rd("eeMemory.bin"));
    cp(&mut m.spr, rd("Scratchpad.bin"));
    cp(&mut m.vu0d, rd("vu0Memory.bin"));
    cp(&mut m.vu0m, rd("vu0MicroMem.bin"));
    m.vu0m_changed();
    cp(&mut m.vu1d, rd("vu1Memory.bin"));
    cp(&mut m.vu1m, rd("vu1MicroMem.bin"));
    cp(&mut m.hw, rd("eeHwRegs.bin"));
    let r = rd("regs.bin");
    let u32a = |o: usize| u32::from_le_bytes(r[o..o + 4].try_into().unwrap());
    let u128a = |o: usize| u128::from_le_bytes(r[o..o + 16].try_into().unwrap());
    let mut c = Cpu::new(m);
    for i in 0..32 {
        c.r[i] = u128a(i * 16);
    }
    c.hi = u128a(512);
    c.lo = u128a(528);
    for i in 0..32 {
        c.cp0[i] = u32a(544 + i * 4);
    }
    c.sa = u32a(672);
    c.pc = u32a(676);
    c.npc = c.pc.wrapping_add(4);
    assert_eq!(u32a(680), 0, "state paused in a delay slot");
    for i in 0..32 {
        c.f[i] = u32a(684 + i * 4);
    }
    c.fcr31 = u32a(812);
    c.facc = u32a(816);
    for i in 0..32 {
        for k in 0..4 {
            c.vf[i][k] = u32a(820 + i * 16 + k * 4);
        }
    }
    for k in 0..4 {
        c.vacc[k] = u32a(1332 + k * 4);
    }
    for i in 0..32 {
        c.vi[i] = u32a(1348 + i * 4);
    }
    // VPU_STAT (vi29) is the oracle's parked-microprogram state (see vu.rs). The hardware's busy bit and micro address
    // in a PCSX2 state taken while VU0 ran have nothing to resume here: the program starts again with its next VCALLMS.
    c.vi[29] &= 0xfffe;
    // IOP RAM: the game parks level data there (pause-menu WADs) and copies it back over RPC 0x1c13a8.
    if let Ok(iop) = std::fs::read(format!("{dir}/iopMemory.bin")) {
        c.iop = iop;
    }
    // The SPU2 voices running at save time (oracle/p2s.py `spu_state`): next to the state, else under $ORACLE_SPUV_DIR/<kind>/<name>.
    let p = std::path::Path::new(dir);
    let alt = std::env::var("ORACLE_SPUV_DIR").ok().and_then(|d| Some(format!("{d}/{}/{}/spu_voices.bin", p.parent()?.file_name()?.to_str()?, p.file_name()?.to_str()?)));
    if let Some(b) = std::fs::read(format!("{dir}/spu_voices.bin")).ok().or_else(|| alt.and_then(|a| std::fs::read(a).ok())) {
        c.snd.spuv = b;
    }
    let iso = statefile::ISO.lock().ok().and_then(|g| g.clone()).or_else(|| std::env::var("ORACLE_ISO").ok()).unwrap_or_else(|| DEFAULT_ISO.into());
    // The disc and its video mode (USA: NTSC timing; PAL: unchanged).
    ver::from_iso(&iso);
    c.vblank_pc = ver::addrs().vblank_wait;
    c.iso = std::fs::File::open(iso).ok();
    c
}

/// The disc image read when ORACLE_ISO is not set: the retail file name next to this crate's folder (the dev tree root).
pub const DEFAULT_ISO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../Ratchet & Clank (Europe) (En,Fr,De,Es,It) (v1.00).iso");

/// Four words at `addr` of level `n`'s overlay, read from the disc image (isolvl::overlay_image).
fn overlay_words(n: u32, addr: u32) -> Option<[u32; 4]> {
    let (va, b) = crate::isolvl::overlay_image(n)?;
    if addr < *va || addr as usize + 16 > *va as usize + b.len() {
        return None;
    }
    let o = (addr - *va) as usize;
    let u = |k: usize| u32::from_le_bytes(b[o + k..o + k + 4].try_into().unwrap());
    Some([u(0), u(4), u(8), u(12)])
}

pub fn load_stubs(c: &mut Cpu, path: &str) {
    if let Ok(w) = std::env::var("ORACLE_WATCH") {
        for a in w.split(',') {
            c.add_watch(u32::from_str_radix(a.trim_start_matches("0x"), 16).unwrap());
        }
    }
    if let Ok(w) = std::env::var("ORACLE_CALL") {
        let a = u32::from_str_radix(w.trim_start_matches("0x"), 16).unwrap();
        c.trace_call = Some(a);
        c.trace_left = std::env::var("ORACLE_CALLN").ok().and_then(|n| n.parse().ok()).unwrap_or(40);
        c.add_watch(a);
    }
    // R&C2's stub rules are built in (rc2/stubs.txt); `path` names R&C1's file.
    let t = if ver::rc2() { crate::rc2::STUBS.to_string() } else if ver::jp() { rc1core::STUBS_JP.to_string() } else {
        let Ok(t) = std::fs::read_to_string(path) else { return };
        t
    };
    let lvl = rec::level_key(&c.mem);
    for l in t.lines() {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let mut it = l.split_whitespace().peekable();
        // "@N addr ret name": only while level N's overlay is loaded (Cpu::stub checks the code words).
        let mut level = None;
        if let Some(n) = it.peek().and_then(|w| w.strip_prefix('@')) {
            level = Some(n.parse::<u32>().unwrap());
            it.next();
        }
        let a = u32::from_str_radix(it.next().unwrap().trim_start_matches("0x"), 16).unwrap();
        let v = it.next().unwrap();
        let ret = if let Some(h) = v.strip_prefix("0x") {
            u64::from_str_radix(h, 16).unwrap()
        } else {
            v.parse::<i64>().unwrap() as u64
        };
        let name: Vec<&str> = it.collect();
        if c.stubs.contains_key(&a) {
            eprintln!("stubs.txt: {a:x} listed twice; keeping the first");
            continue;
        }
        c.add_stub(a, ret, &name.join(" "));
        c.stubs.get_mut(&a).unwrap().sig = match level {
            Some(n) => match overlay_words(n, a) {
                Some(s) => Some(s),
                None if n == lvl => Some(std::array::from_fn(|k| c.mem.rd32(a + 4 * k as u32))),
                None => continue,
            },
            None => None,
        };

    }
}

/// A retail game resumed from a savestate, stepped one vblank at a time. The game runs on its own thread, which
/// parks at each vblank wait (`Cpu::vblank_cb`) until the next `frame`; recompiled code nests a Rust frame per
/// retail call and stays on that thread's stack across vblanks. Between frames the thread is parked and `cpu` is
/// the host's.
pub struct Machine {
    pub cpu: std::mem::ManuallyDrop<Box<Cpu>>,
    game: Option<Game>,
    /// [PC] b115 F2 (RV114 M2): the host's "end the game now" question (the window closed), asked while `frame` waits for a field
    /// (`set_abort`; None: never).
    abort: Option<Box<dyn Fn() -> bool + Send + Sync>>,
}

struct Game {
    go: std::sync::mpsc::Sender<()>,
    done: std::sync::mpsc::Receiver<Result<(), String>>,
    join: Option<std::thread::JoinHandle<()>>,
    /// The thread did not reach a vblank in time and may still be running on `cpu` (leaked at drop).
    lost: bool,
    /// The game stopped (stop, fault, panic); later frames fail.
    over: Option<String>,
    /// `Cpu::quit` of the machine's cpu (RV7-B1), kept here so the host never touches `cpu` while the thread runs.
    quit: std::sync::Arc<std::sync::atomic::AtomicU8>,
    /// `Cpu::mark` of the machine's cpu (b114 F1): the host call the thread is in, read when a field times out.
    mark: std::sync::Arc<hostmark::Marks>,
}

/// Unwinds the game thread out of the retail code (the host dropped the machine).
struct Quit;

/// Unwinds the game thread's compiled frames after a recompiled-table rebuild (`Cpu::rec_unwind`); it goes on
/// interpreting from the vblank wait.
pub(crate) struct RecRebuilt;

struct CpuPtr(*mut Cpu);
unsafe impl Send for CpuPtr {}
impl CpuPtr {
    fn get(self) -> *mut Cpu {
        self.0
    }
}

/// How long `frame` waits for a vblank before it reports a spin.
const FRAME_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);
/// After a spin: how long `frame` waits for the game thread to see `Cpu::quit` and hand `cpu` back.
const QUIT_WAIT: std::time::Duration = std::time::Duration::from_secs(10);
/// `Cpu::quit` values (b116 F3, RV115 n4): 0 = go on; why `frame` stopped the game thread (its stop line says so, rec/mod.rs
/// `quit_stop`). Every "quit asked?" check tests nonzero.
pub(crate) const QUIT_SPIN: u8 = 1;
pub(crate) const QUIT_ABORT: u8 = 2;

/// b114 F1: the game thread's host-call marks (hostmark.rs) at a field timeout, five samples over one second, printed before the thread
/// is asked to stop (its pc and last pcs come after the stop, when it may have moved on). Unchanged samples with the same host-call
/// count = blocked there.
fn stall_report(m: &hostmark::Marks) {
    for k in 0..STALL_SAMPLES {
        if k > 0 {
            std::thread::sleep(STALL_GAP);
        }
        eprintln!("[oracle] stall sample {}/{STALL_SAMPLES}: game thread in {}", k + 1, m.report());
    }
}

const STALL_SAMPLES: u32 = 5;
const STALL_GAP: std::time::Duration = std::time::Duration::from_millis(250);

/// Why `wait_on_host` gave up on the field.
enum Waited {
    /// A guest spin or the cap (the field's whole wait so far; `host`: the last check before the stop still saw a host call, so the
    /// cap ended a host wait): the old stop path.
    Stop { waited: std::time::Duration, host: bool },
    /// b115 F2 (RV114 M2): the host ended the game (`Machine::set_abort`) during the wait: the stop path without the stall samples.
    Abort(std::time::Duration),
    /// The game thread ended (its channel closed).
    Ended,
}

/// b115 F2 (RV114 M2): the longest piece of a field wait between two looks at the host's abort question (`Machine::set_abort`).
const ABORT_SLICE: std::time::Duration = std::time::Duration::from_secs(1);
/// After an abort: how long `frame` waits for the game thread to see `Cpu::quit` (guest code sees it within a step; a host call that
/// the closing window releases returns in this time), instead of QUIT_WAIT.
const ABORT_QUIT_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// b116 F3 (RV115 m1): after an abort, what is left of the thread's wait for `Cpu::quit` after `waited`: QUIT_WAIT while its innermost
/// mark is host code that returns by itself (`hostmark::host_kind`: the R&C2 card write `mc::persist_after` under the sceSifCallRpc
/// Stub mark, `mc::retry_pending` under the Vblank mark, a hand), else ABORT_QUIT_WAIT (guest code sees the flag within a step).
/// Worst close: one ABORT_SLICE to see the abort + QUIT_WAIT.
fn abort_quit_left(waited: std::time::Duration, innermost: Option<(u8, u64)>) -> std::time::Duration {
    let cap = match innermost {
        Some((k, _)) if hostmark::host_kind(k) => QUIT_WAIT,
        _ => ABORT_QUIT_WAIT,
    };
    cap.saturating_sub(waited)
}

/// b116 F3 (RV115 m1): the game thread's answer to `Cpu::quit` (`recv` = a `recv_timeout`): waits `first`; after an abort it waits on
/// while `abort_quit_left` leaves time, so a thread that entered a host call after the first look still gets the rest of QUIT_WAIT.
/// `elapsed` = time since the first wait began. Not an abort: one wait, as before.
fn quit_answer<T>(
    first: std::time::Duration,
    abort: bool,
    innermost: impl Fn() -> Option<(u8, u64)>,
    elapsed: impl Fn() -> std::time::Duration,
    mut recv: impl FnMut(std::time::Duration) -> Result<T, std::sync::mpsc::RecvTimeoutError>,
) -> Result<T, std::sync::mpsc::RecvTimeoutError> {
    let mut r = recv(first);
    while abort && matches!(r, Err(std::sync::mpsc::RecvTimeoutError::Timeout)) {
        let left = abort_quit_left(elapsed(), innermost());
        if left.is_zero() {
            break;
        }
        r = recv(left);
    }
    r
}

/// What one `sliced` wait gave.
#[derive(Debug, PartialEq)]
enum Sliced<T> {
    Got(T),
    TimedOut,
    Aborted,
    Ended,
}

/// b115 F2 (RV114 M2): waits up to `d` for the field's answer (`recv` = a `recv_timeout`) in pieces of at most ABORT_SLICE; after a
/// piece that ran out, a yes from `abort` ends the wait at once. A field that answers within its piece is never cut, so a normal
/// field waits exactly as before (one `recv_timeout`).
fn sliced<T>(
    d: std::time::Duration,
    abort: &dyn Fn() -> bool,
    mut recv: impl FnMut(std::time::Duration) -> Result<T, std::sync::mpsc::RecvTimeoutError>,
) -> Sliced<T> {
    let mut left = d;
    loop {
        let piece = left.min(ABORT_SLICE);
        match recv(piece) {
            Ok(x) => return Sliced::Got(x),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Sliced::Ended,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
        }
        left = left.saturating_sub(piece);
        if abort() {
            return Sliced::Aborted;
        }
        if left.is_zero() {
            return Sliced::TimedOut;
        }
    }
}

/// b114 F1 safety net, after FRAME_TIMEOUT ran out: while the game thread's innermost host-call mark (hostmark.rs) is a host call older
/// than a second (it waits in host code: a hand, a stub, the frame callback, a table build; not a guest spin), wait on in slices,
/// one log line each, up to `hostmark::HOST_CAP` in all; guest code (no mark or a nested guest call) keeps its FRAME_TIMEOUT
/// (hostmark::field_wait). Reads only the marks: game RAM and the thread are untouched.
/// b115 F2: `abort` (Machine::set_abort) is asked after every second of the wait (`sliced`).
fn wait_on_host(done: &std::sync::mpsc::Receiver<Result<(), String>>, mark: &hostmark::Marks, abort: &dyn Fn() -> bool) -> Result<Result<(), String>, Waited> {
    use hostmark::FieldWait;
    let t0 = std::time::Instant::now();
    let mut host_seen: Option<std::time::Instant> = None;
    let mut last_host = false;
    loop {
        let waited = FRAME_TIMEOUT + t0.elapsed();
        let slice = match hostmark::field_wait(mark.innermost(), waited, host_seen.map(|t| t.elapsed()), FRAME_TIMEOUT) {
            FieldWait::Host(d) => {
                host_seen = Some(std::time::Instant::now());
                last_host = true;
                eprintln!("[oracle] field waits on a host call: {} (waited {} s, up to {} s)", mark.report(), waited.as_secs(), hostmark::HOST_CAP.as_secs());
                d
            }
            FieldWait::Guest(d) => {
                last_host = false;
                eprintln!("[oracle] host call over, guest code since: {} ({} s left)", mark.report(), d.as_secs());
                d
            }
            FieldWait::Stop => return Err(Waited::Stop { waited, host: last_host }),
        };
        match sliced(slice, abort, |p| done.recv_timeout(p)) {
            Sliced::Got(r) => {
                let s = (FRAME_TIMEOUT + t0.elapsed()).as_secs_f32();
                // b115 F2 (RV114 n1): an answer that is a stop / fault / panic is said as such.
                match &r {
                    Ok(()) => eprintln!("[oracle] the field ended after {s:.1} s (host-call wait)"),
                    Err(e) => eprintln!("[oracle] the field failed after {s:.1} s (host-call wait): {e}"),
                }
                return Ok(r);
            }
            Sliced::TimedOut => {}
            Sliced::Aborted => return Err(Waited::Abort(FRAME_TIMEOUT + t0.elapsed())),
            Sliced::Ended => return Err(Waited::Ended),
        }
    }
}

fn halted(c: &Cpu) -> Option<String> {
    if let Some(s) = &c.stop {
        return Some(format!("stop: {s}"));
    }
    // b126 Q5b: `pc` is where the stop was SEEN (often the vblank wait); the fault text itself names the reader (mem_fault.rs).
    c.mem.fault.as_ref().map(|f| format!("fault: {f} (pc {:08x} when seen)", c.pc))
}

impl Machine {
    /// An empty machine that is never run: the target of `mirror_to` (a view of RAM, scratchpad and GS registers for a
    /// reader thread; rac-rs `retail/snap_pipe.rs`). No game thread, no write watch.
    pub fn ghost() -> Machine {
        Machine { cpu: std::mem::ManuallyDrop::new(Box::new(Cpu::new(Mem::new()))), game: None, abort: None }
    }

    /// Copies what the picture path reads into `ghost` (`Mem::mirror_to`); call between frames. Returns the RAM bytes copied.
    pub fn mirror_to(&self, ghost: &mut Machine, fresh: &mut bool) -> usize {
        self.cpu.mem.mirror_to(&mut ghost.cpu.mem, fresh)
    }

    /// True when `ghost` holds the same RAM, scratchpad and GS registers as this machine (RAC_SNAP_CHECK).
    pub fn same_view(&self, ghost: &Machine) -> bool {
        let (a, b) = (&self.cpu.mem, &ghost.cpu.mem);
        a.ram == b.ram && a.spr == b.spr && a.gs == b.gs
    }

    /// Loads `dir` (p2s.py output) and the stubs file `stubs.txt` from `dir` or its parents.
    pub fn load(dir: &str) -> Machine {
        let mut cpu = load(dir);
        let mut d = std::path::PathBuf::from(dir);
        let mut stubs_done = false;
        for _ in 0..3 {
            let p = d.join("stubs.txt");
            if p.exists() {
                load_stubs(&mut cpu, &p.to_string_lossy());
                stubs_done = true;
                break;
            }
            if !d.pop() {
                break;
            }
        }
        // R&C2's stub rules are built in (rc2/stubs.txt): a state dir needs no stubs.txt next to it.
        if !stubs_done && ver::rc2() {
            load_stubs(&mut cpu, "");
        }
        // No SetVSyncFlag registration of the oracle's own yet. One the game made before the savestate is kernel
        // state in RAM (BIOS SetVSyncFlag 0x80001588 stores flag/csr at 0x80019444/0x80019448); the BIOS INTC handler
        // the oracle runs from RAM (0x80001660) writes it at the next VBLANK_S and clears it. The state may be anywhere
        // (a load's SIF poll, not only the vblank poll), so the outputs are never guessed from the stack pointer.
        cpu.vsync = None;
        cpu.add_stub(ver::addrs().pad_read, 18, "pad_read");
        // Debug: hook rules (stopif / tracer / stop / trace ...) on a savestate machine, env COLD_HOOKS=file; the BIOS in
        // RAM stays in charge (cold::Kernel::hooks_only).
        let hooks = std::env::var("COLD_HOOKS").ok().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| {
            let mut k = cold::Kernel::hooks_only(&t);
            if std::env::var("COLD_PROF").is_ok() {
                k.prof = Some(Default::default());
            }
            Box::new(k)
        });
        if hooks.is_some() {
            cpu.cold = hooks;
            cold::install(&mut cpu, false);
        }
        let mut m = Machine { cpu: std::mem::ManuallyDrop::new(Box::new(cpu)), game: None, abort: None };
        m.set_pad(0, [0x80; 4]);
        m
    }

    /// Cold boot of the retail game from the disc image: SCES_509.16 from the ISO into zeroed RAM, no savestate, no
    /// BIOS (see `cold`). `stubs` is oracle/stubs.txt, `hooks` an optional extra rule file (env COLD_HOOKS).
    pub fn cold(iso: &str, stubs: &str) -> Result<Machine, String> {
        let hooks = std::env::var("COLD_HOOKS").ok();
        let (mut cpu, mut k) = cold::boot(iso, stubs, hooks.as_deref())?;
        if std::env::var("COLD_PROF").is_ok() {
            k.prof = Some(Default::default());
        }
        cpu.cold = Some(Box::new(k));
        cold::install(&mut cpu, true);
        // A cold boot starts like a PS2 with a freshly formatted memory card, never a project card (see `Mc::base_cards`).
        cpu.mc.blank_default = true;
        let mut m = Machine { cpu: std::mem::ManuallyDrop::new(Box::new(cpu)), game: None, abort: None };
        m.set_pad(0, [0x80; 4]);
        Ok(m)
    }

    /// The cold kernel's counters (None for savestate machines). Only valid between frames.
    pub fn cold_kernel(&self) -> Option<&cold::Kernel> {
        self.cpu.cold.as_deref()
    }

    /// Same, mutable (between frames only).
    pub fn cold_kernel_mut(&mut self) -> Option<&mut cold::Kernel> {
        self.cpu.cold.as_deref_mut()
    }

    /// The pad report the game reads next: buttons (bit set = pressed; 0x10 Triangle, 0x20 Circle, 0x40 Cross,
    /// 0x80 Square, 1 L2, 2 R2, 4 L1, 8 R1, 0x100 Select, 0x800 Start, 0x1000 Up, 0x2000 Right, 0x4000 Down,
    /// 0x8000 Left) and sticks (rx, ry, lx, ly; 0x80 centre, 0 = left / up).
    pub fn set_pad(&mut self, buttons: u16, sticks: [u8; 4]) {
        let b = !buttons;
        let mut r = [0u8; 18];
        r[0] = (b >> 8) as u8;
        r[1] = b as u8;
        r[2..6].copy_from_slice(&sticks);
        // Pressure bytes (right, left, up, down, triangle, circle, cross, square, L1, R1, L2, R2).
        let order = [0x2000u16, 0x8000, 0x1000, 0x4000, 0x10, 0x20, 0x40, 0x80, 4, 8, 1, 2];
        for (k, m) in order.iter().enumerate() {
            r[6 + k] = if buttons & m != 0 { 0xff } else { 0 };
        }
        self.cpu.pad = Some(r);
    }

    /// [PC] b115 F2 (RV114 M2): the host's "end the game now" question (rac2: the window's quit flag; rac1: `Retail`'s drop).
    /// `frame` asks it after every second it waits for a field; a yes ends the field at once (no stall samples, `abort_quit_left` for
    /// the thread), also while the field waits in a host call that would otherwise get up to `hostmark::HOST_CAP`. Host state only.
    pub fn set_abort(&mut self, abort: impl Fn() -> bool + Send + Sync + 'static) {
        self.abort = Some(Box::new(abort));
    }

    /// [PC] b116 F3 (RV115 m2): the game thread did not hand `cpu` back after a failed field (`frame`'s error): it may still run on
    /// `cpu`, so the host must not read or write it (or the machine's RAM) any more; the machine leaks it at drop.
    pub fn is_lost(&self) -> bool {
        self.game.as_ref().is_some_and(|g| g.lost)
    }

    /// Runs the game to its next vblank wait and raises the vblank (one PAL field).
    pub fn frame(&mut self) -> Result<(), String> {
        if self.game.is_none() {
            self.start();
        }
        let g = self.game.as_mut().unwrap();
        if let Some(e) = &g.over {
            return Err(e.clone());
        }
        if g.lost {
            return Err("spin: no vblank wait reached".into());
        }
        // b115 F2 (RV114 M2): the host's abort question, asked every second of the wait (`sliced`).
        let never = || false;
        let abort: &dyn Fn() -> bool = match self.abort.as_deref() {
            Some(f) => f,
            None => &never,
        };
        let t0 = std::time::Instant::now();
        let r = match g.go.send(()).map(|_| sliced(FRAME_TIMEOUT, abort, |p| g.done.recv_timeout(p))).map(|r| match r {
            Sliced::Got(r) => Ok(r),
            // b114 F1 safety net: a thread that waits inside a host call (not a guest spin) gets more time, up to HOST_CAP.
            Sliced::TimedOut => wait_on_host(&g.done, &g.mark, abort),
            Sliced::Aborted => Err(Waited::Abort(t0.elapsed())),
            Sliced::Ended => Err(Waited::Ended),
        }) {
            Ok(Ok(r)) => r,
            Ok(Err(w @ (Waited::Stop { .. } | Waited::Abort(_)))) => {
                // RV7-B1: the thread still runs on `cpu`. Ask it to stop (it logs its pc and last pcs) and wait, bounded,
                // until it hands `cpu` back; only a thread that never answers is left running (`lost`, leaked at drop).
                use std::sync::atomic::Ordering::Relaxed;
                let aborted = matches!(w, Waited::Abort(_));
                let (spin, quit_wait, samples) = match w {
                    // b115 F2 (RV114 M2): the window closed: no stall samples, a short wait for the thread (b116 F3, RV115 m1: the
                    // full QUIT_WAIT while it is in a host call that returns by itself, e.g. the R&C2 card write).
                    Waited::Abort(waited) => (
                        format!("abort: the host ended the game during a field ({:.1}s)", waited.as_secs_f32()),
                        abort_quit_left(std::time::Duration::ZERO, g.mark.innermost()),
                        false,
                    ),
                    // b115 F2 (RV114 n2): the cap ended a host wait, not a guest spin.
                    Waited::Stop { waited, host: true } => (format!("host call did not return within {}s", waited.as_secs()), QUIT_WAIT, true),
                    Waited::Stop { waited, .. } => (format!("spin: no vblank wait within {}s", waited.as_secs()), QUIT_WAIT, true),
                    Waited::Ended => unreachable!(),
                };
                // b114 F1: where the thread is, sampled before the stop (a thread blocked in a host call shows it there).
                if samples {
                    stall_report(&g.mark);
                }
                g.quit.store(if aborted { QUIT_ABORT } else { QUIT_SPIN }, Relaxed);
                let t1 = std::time::Instant::now();
                let (done, mark) = (&g.done, &g.mark);
                match quit_answer(quit_wait, aborted, || mark.innermost(), || t1.elapsed(), |p| done.recv_timeout(p)) {
                    // It reached the vblank late, before it saw the flag: parked there, so the game goes on.
                    Ok(Ok(())) => {
                        g.quit.store(0, Relaxed);
                        Ok(())
                    }
                    Ok(Err(e)) => Err(format!("{spin} ({e})")),
                    Err(_) => {
                        g.lost = true;
                        return Err(spin);
                    }
                }
            }
            _ => Err("game thread ended".into()),
        };
        if let Err(e) = &r {
            g.over = Some(e.clone());
        }
        r
    }

    /// Starts the game thread; it waits for the first `frame`.
    fn start(&mut self) {
        let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let quit = self.cpu.quit.clone();
        let mark = self.cpu.mark.clone();
        quit.store(0, std::sync::atomic::Ordering::Relaxed);
        let p = CpuPtr(&mut **self.cpu as *mut Cpu);
        let join = std::thread::Builder::new()
            .name("ee".into())
            .stack_size(256 << 20)
            .spawn(move || {
                if go_rx.recv().is_err() {
                    return;
                }
                // Safety: the host touches `cpu` only while this thread is parked (between a done and the next go)
                // or after it ended, and the box is not freed while it may run (Machine::drop).
                let c = unsafe { &mut *p.get() };
                let cb_tx = done_tx.clone();
                c.vblank_cb = Some(Box::new(move |c: &mut Cpu| {
                    let m = c.mark.enter(hostmark::Kind::Vblank, c.pc);
                    c.vblank();
                    // A new level's overlay: its recompiled functions (none while the loader replaces the overlay).
                    let lvl = rec::level_key(&c.mem);
                    let ld = rec::loader(&c.mem);
                    if c.rec.as_ref().is_some_and(|t| t.level != lvl || t.loader != ld) {
                        c.rec = Some(Box::new(rec::Table::build(&c.mem, lvl)));
                        c.rec_unwind = true;
                    }
                    drop(m);
                    let _ = cb_tx.send(halted(c).map_or(Ok(()), Err));
                    if go_rx.recv().is_err() {
                        std::panic::resume_unwind(Box::new(Quit));
                    }
                }));
                c.rec_catch = true;
                let r = loop {
                    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| loop {
                        c.run_rec(4096);
                        c.quit_asked();
                        if let Some(e) = halted(c) {
                            return e;
                        }
                    }));
                    match r {
                        Err(x) if x.is::<RecRebuilt>() => continue,
                        r => break r,
                    }
                };
                c.vblank_cb = None;
                c.rec_catch = false;
                let e = match r {
                    Ok(e) => e,
                    Err(x) if x.is::<Quit>() => return,
                    Err(x) => format!(
                        "panic: {}",
                        x.downcast_ref::<String>().cloned().or(x.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()
                    ),
                };
                let _ = done_tx.send(Err(e));
            })
            .expect("game thread");
        self.game = Some(Game { go: go_tx, done: done_rx, join: Some(join), lost: false, over: None, quit, mark });
    }

    /// Starts the GS capture (VRAM from `dir`/GS.bin); returns false without it.
    pub fn capture_gs(&mut self, dir: &str) -> bool {
        let Some(v) = gs::Gs::load_vram(&format!("{dir}/GS.bin")) else { return false };
        self.cpu.mem.gsc = Some(Box::new(gs::Gs::new(v)));
        true
    }

    /// The GS capture on a thread of its own: each overlay it finishes replaces the one in the returned slot.
    pub fn capture_gs_async(&mut self, dir: &str) -> Option<std::sync::Arc<std::sync::Mutex<Option<gs::Overlay>>>> {
        let v = gs::Gs::load_vram(&format!("{dir}/GS.bin"))?;
        let slot = std::sync::Arc::new(std::sync::Mutex::new(None));
        let out = slot.clone();
        let (tx, rx) = std::sync::mpsc::channel::<gs::Job>();
        std::thread::Builder::new()
            .name("gs".into())
            .spawn(move || {
                let mut g = gs::Gs::new(v);
                while let Ok(j) = rx.recv() {
                    g.run(j);
                    if let Some(o) = g.done.take() {
                        *out.lock().unwrap() = Some(o);
                    }
                }
            })
            .ok()?;
        self.cpu.mem.gsq = Some(tx);
        Some(slot)
    }

    /// Runs the recompiled functions (rec/) whose code matches RAM; returns how many. ORACLE_REC=0 keeps the
    /// interpreter alone.
    pub fn enable_rec(&mut self) -> usize {
        if std::env::var("ORACLE_REC").is_ok_and(|v| v == "0") {
            return 0;
        }
        let t = rec::Table::build(&self.cpu.mem, self.level());
        let n = t.len();
        self.cpu.rec = Some(Box::new(t));
        n
    }

    /// Starts recording the SPU2 writes and stream events of the sound driver (off by default).
    pub fn record_sound(&mut self) {
        self.cpu.snd.set_record();
    }

    /// The SPU2 voice writes the exact 989snd driver made since the last call (needs `record_sound`).
    pub fn take_spu_events(&mut self) -> Vec<snd989::voices::SpuWrite> {
        let vb = self.cpu.mem.rd32(rc1core::c().vbcount);
        let c = &mut *self.cpu;
        let inner = c.snd.ensure(&c.iop, &c.mem.ram, c.cold.is_some(), vb);
        inner.advance_to(inner.vb);
        std::mem::take(&mut inner.out.writes)
    }

    /// The stream (VAG) events since the last call (needs `record_sound`).
    pub fn take_stream_events(&mut self) -> Vec<snd989::streams::StreamEv> {
        let vb = self.cpu.mem.rd32(rc1core::c().vbcount);
        let c = &mut *self.cpu;
        let inner = c.snd.ensure(&c.iop, &c.mem.ram, c.cold.is_some(), vb);
        inner.advance_to(inner.vb);
        std::mem::take(&mut inner.out.streams)
    }

    pub fn level(&self) -> u32 {
        rec::level_key(&self.cpu.mem)
    }
    pub fn rd8(&self, a: u32) -> u8 {
        self.cpu.mem.ram[(a & 0x01ff_ffff) as usize]
    }
    /// Host reads of pointers taken from game RAM: one that ends past the last RAM byte (a garbage or stale pointer
    /// near 0x01ffffff) wraps to the start of RAM per byte instead of panicking the host thread (RV7-B2); every other
    /// address reads the same bytes as before.
    pub fn rd16(&self, a: u32) -> u16 {
        u16::from_le_bytes([self.rd8(a), self.rd8(a.wrapping_add(1))])
    }
    pub fn rd32(&self, a: u32) -> u32 {
        let i = (a & 0x01ff_ffff) as usize;
        match self.cpu.mem.ram.get(i..i + 4) {
            Some(b) => u32::from_le_bytes(b.try_into().unwrap()),
            None => u32::from_le_bytes([self.rd8(a), self.rd8(a.wrapping_add(1)), self.rd8(a.wrapping_add(2)), self.rd8(a.wrapping_add(3))]),
        }
    }
    pub fn rdf(&self, a: u32) -> f32 {
        f32::from_bits(self.rd32(a))
    }
    pub fn rdv3(&self, a: u32) -> [f32; 3] {
        [self.rdf(a), self.rdf(a + 4), self.rdf(a + 8)]
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        if let Some(mut g) = self.game.take() {
            if g.lost {
                // Still running on `cpu`: leaked.
                return;
            }
            // A parked thread unwinds out of the retail code (Quit) when its go channel closes.
            drop(g.go);
            if let Some(j) = g.join.take() {
                let _ = j.join();
            }
        }
        // Safety: no thread uses it any more.
        unsafe { std::mem::ManuallyDrop::drop(&mut self.cpu) }
    }
}

#[cfg(test)]
mod abort_tests {
    use super::{abort_quit_left, quit_answer, sliced, Sliced, ABORT_QUIT_WAIT, ABORT_SLICE, QUIT_WAIT};
    use crate::hostmark::Kind;
    use std::sync::mpsc::RecvTimeoutError::{Disconnected, Timeout};
    use std::time::Duration;

    /// A fake `recv_timeout`: answers `at` (None: never) on its `n`th piece, else a time-out; records the pieces asked for.
    fn fake(pieces: &mut Vec<Duration>, at: Option<usize>) -> impl FnMut(Duration) -> Result<u8, std::sync::mpsc::RecvTimeoutError> + '_ {
        move |p| {
            pieces.push(p);
            if Some(pieces.len()) == at { Ok(7) } else { Err(Timeout) }
        }
    }

    #[test]
    fn a_field_that_answers_is_never_cut() {
        let mut p = Vec::new();
        assert_eq!(sliced(Duration::from_secs(20), &|| true, fake(&mut p, Some(1))), Sliced::Got(7), "answer in the first piece");
        assert_eq!(p, [ABORT_SLICE]);
    }

    #[test]
    fn the_wait_runs_in_one_second_pieces_up_to_its_length() {
        let mut p = Vec::new();
        assert_eq!(sliced(Duration::from_millis(2500), &|| false, fake(&mut p, None)), Sliced::TimedOut);
        assert_eq!(p, [ABORT_SLICE, ABORT_SLICE, Duration::from_millis(500)]);
        let mut p = Vec::new();
        assert_eq!(sliced(Duration::from_secs(10), &|| false, fake(&mut p, Some(4))), Sliced::Got(7));
        assert_eq!(p.len(), 4);
    }

    #[test]
    fn an_abort_ends_the_wait_after_the_piece_that_ran_out() {
        let asked = std::cell::Cell::new(0);
        let abort = || {
            asked.set(asked.get() + 1);
            asked.get() >= 3
        };
        let mut p = Vec::new();
        assert_eq!(sliced(Duration::from_secs(180), &abort, fake(&mut p, None)), Sliced::Aborted);
        assert_eq!(p.len(), 3, "one look per piece: 3 s, not 180 s");
        assert_eq!(sliced(Duration::from_secs(20), &|| false, |_| Err::<u8, _>(Disconnected)), Sliced::Ended);
    }

    #[test]
    fn an_abort_waits_the_full_quit_wait_only_for_a_host_call() {
        // b116 F3 (RV115 m1): guest code sees the flag within a step; a host call that returns by itself (the R&C2 card write under
        // the sceSifCallRpc Stub mark, retry_pending under the Vblank mark, a hand) gets the full QUIT_WAIT.
        assert_eq!(abort_quit_left(Duration::ZERO, None), ABORT_QUIT_WAIT);
        assert_eq!(abort_quit_left(Duration::ZERO, Some((Kind::Call as u8, 30_000))), ABORT_QUIT_WAIT);
        for k in [Kind::Stub, Kind::HostStub, Kind::Vblank, Kind::Cold, Kind::Hand, Kind::Rebuild] {
            assert_eq!(abort_quit_left(Duration::ZERO, Some((k as u8, 5))), QUIT_WAIT, "{k:?}");
        }
        let s = Some((Kind::Stub as u8, 3_000));
        assert_eq!(abort_quit_left(Duration::from_secs(3), s), Duration::from_secs(7));
        assert_eq!(abort_quit_left(Duration::from_secs(12), s), Duration::ZERO);
        assert_eq!(abort_quit_left(Duration::from_secs(3), None), Duration::ZERO);
    }

    /// Runs `quit_answer` on a fake clock: each piece asked for advances it; `seen(k)` = the innermost mark at the k-th look after the
    /// first wait. Returns the pieces.
    fn pieces(first: Duration, abort: bool, seen: impl Fn(usize) -> Option<(u8, u64)>) -> Vec<Duration> {
        let clock = std::cell::Cell::new(Duration::ZERO);
        let looks = std::cell::Cell::new(0);
        let mut p = Vec::new();
        let r = quit_answer(
            first,
            abort,
            || {
                looks.set(looks.get() + 1);
                seen(looks.get())
            },
            || clock.get(),
            |d| {
                p.push(d);
                clock.set(clock.get() + d);
                Err::<u8, _>(Timeout)
            },
        );
        assert_eq!(r, Err(Timeout));
        p
    }

    #[test]
    fn the_quit_answer_wait_follows_the_innermost_mark() {
        let s2 = Duration::from_secs(2);
        let stub = Some((Kind::Stub as u8, 1));
        // A spin / host stop: one wait, as before.
        assert_eq!(pieces(QUIT_WAIT, false, |_| stub), [QUIT_WAIT]);
        // An abort in guest code: the short wait only.
        assert_eq!(pieces(s2, true, |_| None), [s2]);
        // An abort that finds the thread in a card write: the full QUIT_WAIT in one piece.
        assert_eq!(pieces(QUIT_WAIT, true, |_| stub), [QUIT_WAIT]);
        // Guest code at the first look, a host call by the second: the rest of QUIT_WAIT.
        assert_eq!(pieces(s2, true, |_| stub), [s2, Duration::from_secs(8)]);
        // An answer ends the wait at once.
        let mut n = 0;
        let r = quit_answer(s2, true, || stub, || Duration::ZERO, |_| {
            n += 1;
            if n == 2 { Ok(7u8) } else { Err(Timeout) }
        });
        assert_eq!((r, n), (Ok(7), 2));
        assert_eq!(quit_answer(s2, true, || stub, || Duration::ZERO, |_| Err::<u8, _>(Disconnected)), Err(Disconnected));
    }
}

#[cfg(test)]
mod rv7_tests {
    use super::Machine;

    /// RV7-B2: host reads that end past the last RAM byte wrap per byte; reads inside RAM are unchanged.
    #[test]
    fn host_reads_wrap_at_ram_end() {
        let mut m = Machine::ghost();
        m.cpu.mem.ram[0x1ff_fffe] = 0x11;
        m.cpu.mem.ram[0x1ff_ffff] = 0x22;
        m.cpu.mem.ram[0] = 0x33;
        m.cpu.mem.ram[1] = 0x44;
        assert_eq!(m.rd16(0x01ff_ffff), 0x3322);
        assert_eq!(m.rd32(0x01ff_fffe), 0x4433_2211);
        assert_eq!(m.rd32(0x01ff_fffd), 0x3322_1100);
        assert_eq!(m.rd32(0x01ff_fffc), 0x2211_0000);
        assert_eq!(m.rd16(0x01ff_fffe), 0x2211);
        assert_eq!(m.rd32(0x2000_0000), 0x0000_4433);
    }
}
