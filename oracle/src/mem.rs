//! EE address space: 32 MB RAM (+ uncached mirrors and kseg0/1), scratchpad,
//! VU memories, hardware registers and GS privileged registers.
//! Most DMA channels finish as soon as they start, and only scratchpad DMA
//! and VIF0 (see vif.rs) move data (game logic depends on them, rendering
//! does not). VIF1 walks its
//! tag chain without moving data and completes `dma_delay` instructions after
//! the kick, so the game's DMAC handler sees the real stop points (IRQ tags).

use std::collections::HashMap;

/// [PC] (speed) Whether the report counters count: `Mem::hw_reads` / `hw_writes` / `dma_kicks` / `kick_pcs` and
/// `Cpu::stub_hits` / `vu_calls`. Only reports read them (the gate tool, examples coldboot / gsstat / travel, which switch it
/// on); in the game the hash-map update on every hardware access, stub call and VU0 micro call was pure overhead.
pub static STATS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[inline(always)]
pub fn stats() -> bool {
    STATS.load(std::sync::atomic::Ordering::Relaxed)
}

pub use ee_core::mem::RAM;

/// b120 P2: the shared poller of the write-watched RAM's OS write watch (pending check + mirror).
#[path = "mem_ww.rs"]
pub mod ww;

/// T1_COUNT counts in one PAL field (BUSCLK / 256 / 50).
pub const T1_FIELD: u32 = 11520;

/// `#[repr(C)]`: the first fields are ee-core's `Mem` (the generated code's memory fast path).
#[repr(C)]
pub struct Mem {
    pub ram: Vec<u8>,
    pub spr: Vec<u8>,
    pub vu0d: Vec<u8>,
    /// Debug: log CPU writes into VU0 data memory too (env COLD_WATCH_VU0D); `vu0d_cpu_writes` counts them (all of
    /// them while the log is on; otherwise recompiled code stores there directly, see rec/mod.rs `fbuf`).
    pub watch_vu: bool,
    /// An interrupt line may be asserted: the CPU re-tests INTC/DMAC.
    pub irq_dirty: bool,
    /// When the pending VIF1 stop becomes visible (u64::MAX: none).
    pub due: u64,
    /// Poll limit: 0 while `irq_dirty`, else `due` (the generated code's block-entry test is `icount + n <= limit`).
    /// Written only through `mark_dirty`, `clear_dirty`, `set_due`.
    pub limit: u64,
    pub vu0m: Vec<u8>,
    /// Changes (`vu0m_changed`) with every write to VU0 micro memory: VIF0 MPG, EE stores, state loads and restores;
    /// code that writes `vu0m` directly calls `vu0m_changed` itself. Not machine state (never saved).
    pub vu0m_gen: u32,
    pub vu1m: Vec<u8>,
    pub vu1d: Vec<u8>,
    pub hw: Vec<u8>,
    pub gs: Vec<u8>,
    /// Value returned for T1_COUNT (frame-time meter, long-frame catch-up test): 0x1000 after a write (the time
    /// within a field), plus `T1_FIELD` for every vblank since.
    pub rcnt1: u32,
    pub hw_reads: HashMap<u32, u64>,
    pub hw_writes: HashMap<u32, u64>,
    pub dma_kicks: HashMap<u32, u64>,
    /// PC of the instruction being executed (set by the CPU).
    pub pc: u32,
    pub kick_pcs: HashMap<(u32, u32), u64>,
    pub fault: Option<String>,
    /// b126 Q5b (rac-rs#132): vblanks since the machine started (`Cpu::vblank`), named by the first fault (`note_fault`).
    pub vblanks: u64,
    /// b126 Q5b: the owning `Cpu::mark` stack (set by `Cpu::new`), read only by the first fault to name the host call it came from.
    pub marks: Option<std::sync::Arc<crate::hostmark::Marks>>,
    /// Debug: scratchpad byte range (lo, hi) whose writes (CPU and SPR DMA) are logged into `watch_log` (last 64).
    pub watch: Option<(usize, usize)>,
    pub watch_log: std::collections::VecDeque<String>,
    pub vu0d_cpu_writes: u64,
    pub gs_field: u32,
    /// Instruction count (set by the CPU every step).
    pub now: u64,
    /// Cold boot field timer (EE instruction count of the next forced vblank; u64::MAX: none, savestate runs).
    pub tick: u64,
    /// When the pending VIF1 stop (`vif1_pend`) is due; `due` is the earlier of this and `tick`.
    pub dma_due: u64,
    pub dma_delay: u64,
    /// The transfer behind `due` (set together with it, taken when it matures).
    pub vif1_pend: Option<[u32; 5]>,
    pub vif1_stops: u64,
    pub vif0: crate::vif::Vif,
    /// GS capture (VIF1 DIRECT and GIF DMA packets), off unless enabled.
    pub gsc: Option<Box<crate::gs::Gs>>,
    /// The GS capture on its own thread (`Machine::capture_gs_async`): the packets go there instead.
    pub gsq: Option<std::sync::mpsc::Sender<crate::gs::Job>>,
    /// [PC] (speed) Words the last captured VIF1 chain copied: the next one's buffer starts that large instead of
    /// growing (and recopying) from empty. Only a capacity, never state.
    pub vif1_words: usize,
    /// [PC] (speed, b106 FPS2) Marks of the last captured VIF1 chain: the next chain's mark Vec starts that large. Only a capacity.
    pub vif1_marks: usize,
    /// [PC] (speed, b118 K2) The captured VIF1 chain's pieces in stream order: the tag walk records them, `vif1_fill` copies
    /// them after it. Scratch only (emptied per chain, kept for its capacity), never state.
    vif1_segs: Vec<Seg>,
}

/// [PC] (speed, b118 K2) One piece of a captured VIF1 word stream: a tag's upper two words (TTE) or a data block (source, qwords).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Seg {
    Tag(u32, u32),
    Data(u32, u32),
}

/// [PC] (speed, b118 K2) `vif1_fill`: pieces whose source is prefetched ahead of the copy, and bytes prefetched per piece (the
/// hardware prefetcher follows a longer block by itself).
const SEG_PF_BYTES: usize = 256;

pub const INTC_STAT: u32 = 0x1000_f000;
pub const INTC_MASK: u32 = 0x1000_f010;
pub const D_STAT: u32 = 0x1000_e010;
const VIF1: u32 = 0x1000_9000;

enum Loc {
    Ram(usize),
    Spr(usize),
    Hw(u32),
    Vu(u8, usize),
    Gs(usize),
    Rom,
    Bad,
}

#[inline(always)]
/// [PC] (speed) The scratchpad offset of an `n`-byte access at `a` that lies wholly inside it (`map`'s `Loc::Spr`).
#[inline(always)]
fn spr_at(a: u32, n: usize) -> Option<usize> {
    let i = (a & 0x3fff) as usize;
    (a & 0xffff_c000 == 0x7000_0000 && i + n <= 0x4000).then_some(i)
}

/// [PC] (speed, b118 K2) The little-endian value of `src` (at most 8 bytes, zero above): what `b[..len].copy_from_slice(src)` into
/// a zeroed `[u8; 8]` gave, without a memcpy call for the usual sizes (`Mem::rd` takes its size at run time).
#[inline(always)]
fn le_get(src: &[u8]) -> u64 {
    match src.len() {
        1 => src[0] as u64,
        2 => u16::from_le_bytes([src[0], src[1]]) as u64,
        4 => u32::from_le_bytes(src.try_into().unwrap()) as u64,
        8 => u64::from_le_bytes(src.try_into().unwrap()),
        n => {
            let mut b = [0u8; 8];
            b[..n].copy_from_slice(src);
            u64::from_le_bytes(b)
        }
    }
}

/// [PC] (speed, b118 K2) `dst.copy_from_slice(&v.to_le_bytes()[..dst.len()])` (at most 8 bytes) without a memcpy call for the
/// usual sizes.
#[inline(always)]
fn le_put(dst: &mut [u8], v: u64) {
    match dst.len() {
        1 => dst[0] = v as u8,
        2 => dst.copy_from_slice(&(v as u16).to_le_bytes()),
        4 => dst.copy_from_slice(&(v as u32).to_le_bytes()),
        8 => dst.copy_from_slice(&v.to_le_bytes()),
        n => dst.copy_from_slice(&v.to_le_bytes()[..n]),
    }
}

fn map(a: u32) -> Loc {
    if a & 0xf000_0000 == 0x7000_0000 {
        return if a & 0x0fff_ffff < 0x4000 { Loc::Spr((a & 0x3fff) as usize) } else { Loc::Bad };
    }
    let p = if (0x8000_0000..0xc000_0000).contains(&a) { a & 0x1fff_ffff } else { a };
    match p {
        0..=0x01ff_ffff => Loc::Ram(p as usize),
        0x2000_0000..=0x21ff_ffff | 0x3000_0000..=0x31ff_ffff => Loc::Ram((p & 0x01ff_ffff) as usize),
        0x1000_0000..=0x1000_ffff => Loc::Hw(p),
        0x1100_0000..=0x1100_ffff => {
            let o = (p & 0xffff) as usize;
            match o >> 14 {
                0 => Loc::Vu(0, o & 0xfff),
                1 => Loc::Vu(1, o & 0xfff),
                2 => Loc::Vu(2, o & 0x3fff),
                _ => Loc::Vu(3, o & 0x3fff),
            }
        }
        0x1200_0000..=0x1200_1fff => Loc::Gs((p & 0x1fff) as usize),
        0x1fc0_0000..=0x1fff_ffff => Loc::Rom,
        _ => Loc::Bad,
    }
}

/// Write-watched RAM for the picture thread's mirror (speed lane A, rac-rs `retail/snap_pipe.rs`).
///
/// `watch_next()` makes the next `Mem::new` allocate its RAM with `VirtualAlloc(MEM_WRITE_WATCH)`; the OS then records which
/// 4 KB pages any write touched (CPU stores of the recompiled code, `memcpy`, file reads into the buffer), and `Mem::mirror_to`
/// copies exactly those pages into a second machine. The Vec is built from the VirtualAlloc pointer: it must never be grown
/// or dropped as a Vec (b120 P2: `Mem`'s Drop releases it with VirtualFree). Without Windows, or when the flag is not
/// set, RAM is an ordinary Vec and `mirror_to` copies it whole. b120 P2: R&C2 also uses it for the pending check of
/// `rec::Table` (`watch_for_stale`); both read the OS write watch through one poller (`ww`).
pub mod watch {
    use std::sync::atomic::{AtomicUsize, Ordering};
    thread_local! {
        /// "The next RAM of THIS thread is write-watched": another thread's `Mem::new` (a ghost, a tool) cannot take it.
        static NEXT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    /// Start address of the write-watched RAM (0: none).
    pub static BASE: AtomicUsize = AtomicUsize::new(0);

    /// Every write-watched allocation still alive (`new_ram`; released by `Mem`'s Drop, never by the Vec).
    static LIVE: std::sync::Mutex<Vec<usize>> = std::sync::Mutex::new(Vec::new());

    /// The next `Mem::new` gets write-watched RAM (consumed by it).
    pub fn watch_next() {
        NEXT.with(|n| n.set(true));
    }

    /// A cold boot that fails before its `Mem::new` leaves no pending request behind (b122 A3).
    pub fn clear_next() {
        NEXT.with(|n| n.set(false));
    }

    /// b120 P2: the next `Mem::new` gets write-watched RAM for the pending check of `rec::Table` (`rec/stale.rs`), where the
    /// write watch is cheap (`available`: native Windows) and ORACLE_STALE_WW is not "0". Else nothing changes: the check
    /// compares every pending byte as before.
    pub fn watch_for_stale() {
        if available() && !std::env::var("ORACLE_STALE_WW").is_ok_and(|v| v == "0") {
            watch_next();
        }
    }

    /// Takes the RAM out of a dropped `Mem`: a write-watched allocation is released with VirtualFree (a Vec from VirtualAlloc
    /// must never reach the heap's free); any other Vec drops normally.
    pub(super) fn drop_ram(ram: &mut Vec<u8>) {
        let p = ram.as_ptr() as usize;
        let mut live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
        let Some(i) = live.iter().position(|&a| a == p) else { return };
        live.swap_remove(i);
        let _ = BASE.compare_exchange(p, 0, Ordering::SeqCst, Ordering::SeqCst);
        super::ww::forget(p);
        std::mem::forget(std::mem::take(ram));
        // SAFETY: `p` came from VirtualAlloc in `new_ram` and its Vec was forgotten above: nothing refers to it any more.
        #[cfg(windows)]
        let _ = unsafe { sys::VirtualFree(p as *mut u8, 0, 0x8000) };
    }

    #[cfg(windows)]
    mod sys {
        extern "system" {
            pub fn VirtualAlloc(addr: *mut u8, size: usize, ty: u32, prot: u32) -> *mut u8;
            pub fn VirtualFree(addr: *mut u8, size: usize, ty: u32) -> i32;
            pub fn GetModuleHandleA(name: *const u8) -> *mut u8;
            pub fn GetProcAddress(module: *mut u8, name: *const u8) -> *mut u8;
        }
    }

    /// Running under Wine / Proton (the Windows exe on Linux, the Steam Deck): ntdll exports `wine_get_version` there.
    /// Wine emulates MEM_WRITE_WATCH with page protection and a fault on the first write to each watched page, so on Wine the
    /// write watch costs the EE thread about one fault per dirty page and field: not worth it, see `available`.
    pub fn is_wine() -> bool {
        #[cfg(windows)]
        unsafe {
            let h = sys::GetModuleHandleA(b"ntdll.dll\0".as_ptr());
            return !h.is_null() && !sys::GetProcAddress(h, b"wine_get_version\0".as_ptr()).is_null();
        }
        #[allow(unreachable_code)]
        false
    }

    /// The OS write watch is cheap here: native Windows only (not Wine, not Linux/macOS builds).
    pub fn available() -> bool {
        cfg!(windows) && !is_wine()
    }

    pub(super) fn new_ram() -> Vec<u8> {
        #[cfg(windows)]
        if NEXT.with(|n| n.replace(false)) {
            // MEM_COMMIT | MEM_RESERVE | MEM_WRITE_WATCH, PAGE_READWRITE: zeroed, like `vec![0; RAM]`.
            let p = unsafe { sys::VirtualAlloc(std::ptr::null_mut(), super::RAM, 0x1000 | 0x2000 | 0x20_0000, 4) };
            if !p.is_null() {
                LIVE.lock().unwrap_or_else(|e| e.into_inner()).push(p as usize);
                BASE.store(p as usize, Ordering::SeqCst);
                return unsafe { Vec::from_raw_parts(p, super::RAM, super::RAM) };
            }
        }
        vec![0; super::RAM]
    }

    /// The 4 KB page indexes of `ram` written since the last call (or since `new_ram`). None: this RAM is not write-watched:
    /// the caller copies everything. b120 P2: a reader of the shared poller (`ww`), so the pending check and the mirror never
    /// take written pages from each other (every page of RAM is reset at this call, as before).
    pub fn dirty_pages(ram: &[u8]) -> Option<Vec<u32>> {
        static SEEN: std::sync::Mutex<u64> = std::sync::Mutex::new(0);
        let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
        let mut out = Vec::new();
        super::ww::poll_since(ram, 0, super::RAM / 4096, false, &mut seen, &mut out).then_some(out)
    }
}

impl Drop for Mem {
    fn drop(&mut self) {
        watch::drop_ram(&mut self.ram);
    }
}

impl Mem {
    /// Brings the mirror `dst` to this memory's RAM, scratchpad and GS registers (the only memories the picture path reads).
    /// `fresh`: the first call (or a mirror that was not kept in step): all of RAM is copied, and the write watch is reset
    /// first so the next call starts from this state. Else only the pages written since the previous call are copied
    /// (the whole RAM when the write watch is not available). Returns the RAM bytes copied.
    /// The host must have this machine parked (between `Machine::frame` calls).
    pub fn mirror_to(&self, dst: &mut Mem, fresh: &mut bool) -> usize {
        let pages = watch::dirty_pages(&self.ram);
        dst.spr.copy_from_slice(&self.spr);
        dst.gs.copy_from_slice(&self.gs);
        match pages {
            Some(p) if !*fresh => {
                for &pg in &p {
                    let o = pg as usize * 4096;
                    dst.ram[o..o + 4096].copy_from_slice(&self.ram[o..o + 4096]);
                }
                p.len() * 4096
            }
            _ => {
                dst.ram.copy_from_slice(&self.ram);
                *fresh = false;
                self.ram.len()
            }
        }
    }
}

impl Mem {
    /// Call after writing `vu0m` directly (the native prog0's "this is prog0" verdict is dropped, see vu0aot.rs).
    pub fn vu0m_changed(&mut self) {
        self.vu0m_gen = self.vu0m_gen.wrapping_add(1);
    }

    pub fn new() -> Mem {
        Mem {
            ram: watch::new_ram(),
            spr: vec![0; 0x4000],
            vu0m: vec![0; 0x1000],
            vu0m_gen: 0,
            vu0d: vec![0; 0x1000],
            vu1m: vec![0; 0x4000],
            vu1d: vec![0; 0x4000],
            hw: vec![0; 0x10000],
            gs: vec![0; 0x2000],
            rcnt1: 0x1000,
            hw_reads: HashMap::new(),
            hw_writes: HashMap::new(),
            dma_kicks: HashMap::new(),
            pc: 0,
            kick_pcs: HashMap::new(),
            fault: None,
            vblanks: 0,
            marks: None,
            watch: None,
            watch_log: Default::default(),
            watch_vu: false,
            vu0d_cpu_writes: 0,
            now: 0,
            irq_dirty: true,
            due: u64::MAX,
            limit: 0,
            tick: u64::MAX,
            dma_due: 0,
            dma_delay: 20_000,
            vif1_pend: None,
            vif1_stops: 0,
            vif0: Default::default(),
            gsc: None,
            gsq: None,
            gs_field: 0,
            vif1_words: 0,
            vif1_marks: 0,
            vif1_segs: Vec::new(),
        }
    }

    #[inline(always)]
    pub fn fetch(&mut self, a: u32) -> u32 {
        if a < RAM as u32 {
            let i = a as usize;
            return u32::from_le_bytes(self.ram[i..i + 4].try_into().unwrap());
        }
        self.rd(a, 4) as u32
    }

    #[inline(always)]
    pub fn rd8(&mut self, a: u32) -> u8 {
        if a < RAM as u32 { self.ram[a as usize] } else { self.rd(a, 1) as u8 }
    }
    #[inline(always)]
    pub fn rd16(&mut self, a: u32) -> u16 {
        if a < RAM as u32 - 1 {
            let i = a as usize;
            u16::from_le_bytes(self.ram[i..i + 2].try_into().unwrap())
        } else {
            match spr_at(a, 2) {
                Some(i) => u16::from_le_bytes(self.spr[i..i + 2].try_into().unwrap()),
                None => self.rd(a, 2) as u16,
            }
        }
    }
    #[inline(always)]
    pub fn rd32(&mut self, a: u32) -> u32 {
        if a < RAM as u32 - 3 {
            let i = a as usize;
            u32::from_le_bytes(self.ram[i..i + 4].try_into().unwrap())
        } else {
            match spr_at(a, 4) {
                Some(i) => u32::from_le_bytes(self.spr[i..i + 4].try_into().unwrap()),
                None => self.rd(a, 4) as u32,
            }
        }
    }
    #[inline(always)]
    pub fn rd64(&mut self, a: u32) -> u64 {
        if a < RAM as u32 - 7 {
            let i = a as usize;
            u64::from_le_bytes(self.ram[i..i + 8].try_into().unwrap())
        } else {
            match spr_at(a, 8) {
                Some(i) => u64::from_le_bytes(self.spr[i..i + 8].try_into().unwrap()),
                None => self.rd(a, 8),
            }
        }
    }
    pub fn rd128(&mut self, a: u32) -> u128 {
        let lo = self.rd64(a) as u128;
        let hi = self.rd64(a.wrapping_add(8)) as u128;
        lo | (hi << 64)
    }

    #[inline(always)]
    pub fn wr8(&mut self, a: u32, v: u8) {
        if a < RAM as u32 { self.ram[a as usize] = v } else { self.wr(a, v as u64, 1) }
    }
    #[inline(always)]
    pub fn wr16(&mut self, a: u32, v: u16) {
        if a < RAM as u32 - 1 {
            let i = a as usize;
            self.ram[i..i + 2].copy_from_slice(&v.to_le_bytes());
        } else if let (Some(i), None) = (spr_at(a, 2), self.watch) {
            self.spr[i..i + 2].copy_from_slice(&v.to_le_bytes());
        } else {
            self.wr(a, v as u64, 2)
        }
    }
    #[inline(always)]
    pub fn wr32(&mut self, a: u32, v: u32) {
        if a < RAM as u32 - 3 {
            let i = a as usize;
            self.ram[i..i + 4].copy_from_slice(&v.to_le_bytes());
        } else if let (Some(i), None) = (spr_at(a, 4), self.watch) {
            self.spr[i..i + 4].copy_from_slice(&v.to_le_bytes());
        } else {
            self.wr(a, v as u64, 4)
        }
    }
    #[inline(always)]
    pub fn wr64(&mut self, a: u32, v: u64) {
        if a < RAM as u32 - 7 {
            let i = a as usize;
            self.ram[i..i + 8].copy_from_slice(&v.to_le_bytes());
        } else if let (Some(i), None) = (spr_at(a, 8), self.watch) {
            self.spr[i..i + 8].copy_from_slice(&v.to_le_bytes());
        } else {
            self.wr(a, v, 8)
        }
    }
    pub fn wr128(&mut self, a: u32, v: u128) {
        self.wr64(a, v as u64);
        self.wr64(a.wrapping_add(8), (v >> 64) as u64);
    }

    fn slice(&mut self, loc: &Loc) -> Option<(&mut Vec<u8>, usize)> {
        match *loc {
            Loc::Ram(i) => Some((&mut self.ram, i)),
            Loc::Spr(i) => Some((&mut self.spr, i)),
            Loc::Vu(0, i) => Some((&mut self.vu0m, i)),
            Loc::Vu(1, i) => Some((&mut self.vu0d, i)),
            Loc::Vu(2, i) => Some((&mut self.vu1m, i)),
            Loc::Vu(_, i) => Some((&mut self.vu1d, i)),
            Loc::Gs(i) => Some((&mut self.gs, i)),
            _ => None,
        }
    }

    fn rd(&mut self, a: u32, n: usize) -> u64 {
        // [PC] (speed) Scratchpad first: the same bytes as the `Loc::Spr` arm below, without the address decode.
        if a & 0xffff_c000 == 0x7000_0000 {
            let i = (a & 0x3fff) as usize;
            let e = (i + n).min(self.spr.len());
            return le_get(&self.spr[i..e]);
        }
        let loc = map(a);
        match loc {
            Loc::Hw(p) => self.hw_rd(p, n),
            Loc::Gs(o) if (o & !7) == 0x1000 => {
                // CSR: FINISH and VSINT set, FIELD toggles per read.
                self.gs_field ^= 0x2000;
                (0x0000_000a | self.gs_field) as u64
            }
            Loc::Rom => 0,
            Loc::Bad => {
                if self.fault.is_none() {
                    self.note_fault(format!("read{} from unmapped {:08x}", n * 8, a), n);
                }
                0
            }
            _ => {
                let (buf, i) = self.slice(&loc).unwrap();
                let e = (i + n).min(buf.len());
                le_get(&buf[i..e])
            }
        }
    }

    fn wr(&mut self, a: u32, v: u64, n: usize) {
        if a & 0xffff_c000 == 0x7000_0000 && self.watch.is_none() {
            let i = (a & 0x3fff) as usize;
            let e = (i + n).min(self.spr.len());
            le_put(&mut self.spr[i..e], v);
            return;
        }
        let loc = map(a);
        match loc {
            Loc::Hw(p) => self.hw_wr(p, v, n),
            Loc::Rom => {}
            Loc::Bad => {
                if self.fault.is_none() {
                    self.note_fault(format!("write{} to unmapped {:08x}", n * 8, a), n);
                }
            }
            _ => {
                if let Loc::Vu(0, _) = loc {
                    self.vu0m_changed();
                }
                if let Loc::Vu(1, i) = loc {
                    self.vu0d_cpu_writes += 1;
                    if self.watch_vu {
                        self.watch_note(format!("cpu pc {:08x} vu0d {:03x} n {} val {:x} @{}", self.pc, i, n, v, self.now));
                    }
                }
                if let (Loc::Spr(i), Some((lo, hi))) = (&loc, self.watch) {
                    if *i < hi && *i + n > lo {
                        self.watch_note(format!("cpu pc {:08x} spr {:04x} n {} val {:x} @{}", self.pc, i, n, v, self.now));
                    }
                }
                let (buf, i) = self.slice(&loc).unwrap();
                let e = (i + n).min(buf.len());
                le_put(&mut buf[i..e], v);
            }
        }
    }

    pub fn hw32(&self, p: u32) -> u32 {
        let o = (p & 0xfffc) as usize;
        u32::from_le_bytes(self.hw[o..o + 4].try_into().unwrap())
    }
    pub fn set_hw32(&mut self, p: u32, v: u32) {
        let o = (p & 0xfffc) as usize;
        self.hw[o..o + 4].copy_from_slice(&v.to_le_bytes());
    }

    fn hw_rd(&mut self, p: u32, n: usize) -> u64 {
        if stats() {
            *self.hw_reads.entry(p).or_insert(0) += 1;
        }
        let v = match p & !3 {
            0x1000_0800 => self.rcnt1,
            0x1000_0000 | 0x1000_1000 | 0x1000_1800 => (self.now as u32 >> 1) & 0xffff,
            0x1000_3020 | 0x1000_3800 | 0x1000_3c00 => 0,
            0x1000_8000 | 0x1000_a000 | 0x1000_b000 | 0x1000_b400 | 0x1000_c000 | 0x1000_c400
            | 0x1000_c800 | 0x1000_d000 | 0x1000_d400 => self.hw32(p) & !0x100,
            _ => {
                let o = (p & 0xffff) as usize;
                let e = (o + n).min(0x10000);
                return le_get(&self.hw[o..e]);
            }
        };
        v as u64
    }

    fn hw_wr(&mut self, p: u32, v: u64, n: usize) {
        if stats() {
            *self.hw_writes.entry(p).or_insert(0) += 1;
        }
        match p & !3 {
            0x1000_0800 => self.rcnt1 = 0x1000,
            0x1000_e010 => {
                let s = self.hw32(p);
                let v = v as u32;
                self.set_hw32(p, (s & !(v & 0xffff)) ^ (v & 0xffff_0000));
                self.mark_dirty();
            }
            0x1000_f000 => {
                let s = self.hw32(p);
                self.set_hw32(p, s & !(v as u32));
                self.mark_dirty();
            }
            0x1000_f010 => {
                let s = self.hw32(p);
                self.set_hw32(p, s ^ (v as u32));
                self.mark_dirty();
            }
            0x1000_8000 | 0x1000_9000 | 0x1000_a000 | 0x1000_b000 | 0x1000_b400 | 0x1000_c000
            | 0x1000_c400 | 0x1000_c800 | 0x1000_d000 | 0x1000_d400 => {
                self.set_hw32(p, v as u32);
                if v & 0x100 != 0 {
                    if stats() {
                        *self.dma_kicks.entry(p).or_insert(0) += 1;
                        *self.kick_pcs.entry((p, self.pc)).or_insert(0) += 1;
                    }
                    let ch = match p {
                        0x1000_8000 => 0,
                        0x1000_9000 => 1,
                        0x1000_a000 => 2,
                        0x1000_b000 => 3,
                        0x1000_b400 => 4,
                        0x1000_c000 => 5,
                        0x1000_c400 => 6,
                        0x1000_c800 => 7,
                        0x1000_d000 => 8,
                        _ => 9,
                    };
                    match ch {
                        0 => self.vif0_kick(),
                        1 => return self.vif1_kick(),
                        2 => self.gif_kick(),
                        8 => self.spr_dma(false),
                        9 => self.spr_dma(true),
                        _ => {}
                    }
                    let c = self.hw32(p);
                    self.set_hw32(p, c & !0x100);
                    // SIF0/SIF2 are fed by the IOP, which is not emulated.
                    if ch != 5 && ch != 7 {
                        let s = self.hw32(D_STAT);
                        self.set_hw32(D_STAT, s | 1 << ch);
                        self.mark_dirty();
                    }
                }
            }
            _ => {
                let o = (p & 0xffff) as usize;
                let e = (o + n).min(0x10000);
                le_put(&mut self.hw[o..e], v);
            }
        }
    }

    pub fn watch_note(&mut self, line: String) {
        static CAP: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        let cap = *CAP.get_or_init(|| std::env::var("COLD_WATCH_N").ok().and_then(|v| v.parse().ok()).unwrap_or(64));
        if self.watch_log.len() >= cap {
            self.watch_log.pop_front();
        }
        self.watch_log.push_back(line);
    }

    /// Debug (env COLD_SPRLOG=FROM:CAP): log SPR DMA transfers from icount FROM, at most CAP lines.
    // [PC] (speed) The line is built only when it prints (it was formatted for every transfer).
    fn sprlog(&self, line: impl FnOnce() -> String) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static CFG: std::sync::OnceLock<(u64, u64)> = std::sync::OnceLock::new();
        static N: AtomicU64 = AtomicU64::new(0);
        let (from, cap) = *CFG.get_or_init(|| {
            std::env::var("COLD_SPRLOG")
                .ok()
                .and_then(|v| v.split_once(':').map(|(a, b)| (a.parse().unwrap_or(u64::MAX), b.parse().unwrap_or(0))))
                .unwrap_or((u64::MAX, 0))
        });
        if self.now >= from && N.fetch_add(1, Ordering::Relaxed) < cap {
            eprintln!("sprdma {} pc {:08x} @{}", line(), self.pc, self.now);
        }
    }

    /// Scratchpad DMA (SPR_TO: RAM -> scratchpad, SPR_FROM: scratchpad -> RAM).
    /// Normal mode, plus source chain mode for SPR_TO.
    fn spr_dma(&mut self, to: bool) {
        let base = if to { 0x1000_d400 } else { 0x1000_d000 };
        let chcr = self.hw32(base);
        let mode = (chcr >> 2) & 3;
        let mut sadr = self.hw32(base + 0x80) & 0x3ff0;
        let copy = |m: &mut Mem, madr: u32, sadr: u32, qwc: u32| {
            // [PC] (speed) Without a watch: the same quadwords as the loop below, copied in runs up to the scratchpad's
            // wrap (in order, so a transfer above 16 KB overwrites the same way). The game moves ~1500 blocks a field.
            if m.watch.is_none() {
                let base = (madr & 0x01ff_fff0) as usize;
                let mut left = (qwc as usize).min(RAM.saturating_sub(base) / 16);
                let (mut ra, mut sa) = (base, (sadr & 0x3ff0) as usize);
                while left > 0 {
                    let k = left.min((0x4000 - sa) / 16);
                    if to {
                        m.spr[sa..sa + k * 16].copy_from_slice(&m.ram[ra..ra + k * 16]);
                    } else {
                        m.ram[ra..ra + k * 16].copy_from_slice(&m.spr[sa..sa + k * 16]);
                    }
                    (ra, sa, left) = (ra + k * 16, 0, left - k);
                }
                return;
            }
            for q in 0..qwc {
                let ra = (madr & 0x01ff_fff0).wrapping_add(q * 16) as usize;
                let sa = ((sadr + q * 16) & 0x3ff0) as usize;
                if ra + 16 > RAM {
                    break;
                }
                if let Some((lo, hi)) = m.watch {
                    if to && sa < hi && sa + 16 > lo {
                        m.watch_note(format!("dma-to-spr spr {:04x} from ram {:08x} {:08x?} (pc {:08x}) @{}", sa, ra, &m.ram[ra..ra + 16], m.pc, m.now));
                    }
                }
                if to {
                    let (src, dst) = (&m.ram[ra..ra + 16], sa);
                    let tmp: [u8; 16] = src.try_into().unwrap();
                    m.spr[dst..dst + 16].copy_from_slice(&tmp);
                } else {
                    let tmp: [u8; 16] = m.spr[sa..sa + 16].try_into().unwrap();
                    m.ram[ra..ra + 16].copy_from_slice(&tmp);
                }
            }
        };
        if mode == 0 || !to {
            if mode != 0 && self.fault.is_none() {
                self.fault = Some(format!("SPR_FROM chain mode chcr {:08x}", chcr));
            }
            let madr = self.hw32(base + 0x10);
            let qwc = self.hw32(base + 0x20) & 0xffff;
            self.sprlog(|| format!("{} normal chcr {chcr:08x} madr {madr:08x} sadr {sadr:04x} qwc {qwc}", if to { "to" } else { "from" }));
            copy(self, madr, sadr, qwc);
            self.set_hw32(base + 0x10, madr.wrapping_add(qwc * 16));
            self.set_hw32(base + 0x80, (sadr + qwc * 16) & 0x3ff0);
            self.set_hw32(base + 0x20, 0);
            return;
        }
        // Source chain (SPR_TO).
        let tte = chcr & 0x40 != 0;
        let mut tadr = self.hw32(base + 0x30);
        let mut asr = [0u32; 2];
        let mut asp = 0usize;
        for _ in 0..4096 {
            let tag = self.rd64(tadr & 0x01ff_fff0);
            let qwc = (tag & 0xffff) as u32;
            let id = ((tag >> 28) & 7) as u32;
            let addr = ((tag >> 32) as u32) & 0x7fff_fff0;
            if tte {
                let t = self.rd128(tadr & 0x01ff_fff0);
                let sa = sadr as usize & 0x3ff0;
                self.spr[sa..sa + 16].copy_from_slice(&t.to_le_bytes());
                sadr = (sadr + 16) & 0x3ff0;
            }
            let (data, next, end) = match id {
                0 => (addr, 0, true),
                1 => (tadr + 16, tadr + 16 + qwc * 16, false),
                2 => (tadr + 16, addr, false),
                3 | 4 => (addr, tadr + 16, false),
                5 => {
                    if asp < 2 {
                        asr[asp] = tadr + 16 + qwc * 16;
                        asp += 1;
                    }
                    (tadr + 16, addr, false)
                }
                6 => {
                    if asp > 0 {
                        asp -= 1;
                        (tadr + 16, asr[asp], false)
                    } else {
                        (tadr + 16, 0, true)
                    }
                }
                _ => (tadr + 16, 0, true),
            };
            self.sprlog(|| format!("to chain chcr {chcr:08x} tadr {tadr:08x} tag {tag:016x} data {data:08x} sadr {sadr:04x} qwc {qwc}"));
            copy(self, data, sadr, qwc);
            sadr = (sadr + qwc * 16) & 0x3ff0;
            if end || (tag >> 31) & 1 != 0 && chcr & 0x80 != 0 {
                break;
            }
            tadr = next;
        }
        self.set_hw32(base + 0x30, tadr);
        self.set_hw32(base + 0x80, sadr);
        self.set_hw32(base + 0x20, 0);
    }

    /// VIF1 kick: walk the source chain (no data moves) to the next stop
    /// (end tag, or an IRQ tag with TIE) and schedule it.
    fn vif1_kick(&mut self) {
        let mut kt = mem_kicktime::start();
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
        kt.lap(0);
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
                let t128 = self.dma_qw(tadr);
                let tag = t128 as u64;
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
                // [PC] (speed, b124 K) The next tag's cache line is requested now, before the pieces of this one are recorded (a hint, no value).
                self.prefetch_tag(next);
                if cap {
                    if chcr & 0x40 != 0 {
                        marks.push((vlen, 2));
                        let t = t128;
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
                    // [PC] (speed, b124 K2) The piece's source lines are requested here, while the walk still chases the next tags: the
                    // two cache misses overlap (the fill used to prefetch SEG_AHEAD pieces on, too late for the first ones).
                    self.prefetch_seg(Seg::Data(src, q));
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
        kt.lap(1);
        let nsegs = segs.len();
        if cap && mode == 1 {
            self.vif1_fill(&segs, &mut words, vlen);
            kt.lap(2);
            self.vif1_words = words.len();
            self.vif1_marks = marks.len();
            self.gsc_vif1(words, marks);
            kt.lap(3);
        }
        self.vif1_segs = segs;
        if let Some(t) = tie {
            crate::rc2::tiecap::kick_end(t);
        }
        let fin = (chcr & 0xffcf) | (asp as u32) << 4 | tag_hi;
        self.vif1_pend = Some([fin, madr, tadr, asr[0], asr[1]]);
        self.dma_due = self.now + self.dma_delay;
        self.set_due(self.dma_due.min(self.tick));
        kt.done(vlen, nsegs);
    }

    /// [PC] (speed, b124 K) Cache hint for the tag at `a` (RAM only); reads nothing, changes no value.
    #[inline(always)]
    fn prefetch_tag(&self, a: u32) {
        #[cfg(target_arch = "x86_64")]
        {
            let o = (a & 0x01ff_fff0) as usize;
            if a & 0x8000_0000 == 0 && o < RAM {
                // SAFETY: o < RAM <= self.ram.len(); a prefetch only hints the cache.
                #[allow(unused_unsafe)]
                unsafe {
                    std::arch::x86_64::_mm_prefetch::<{ std::arch::x86_64::_MM_HINT_T0 }>(self.ram.as_ptr().add(o) as *const i8)
                };
            }
        }
        #[cfg(not(target_arch = "x86_64"))]
        let _ = a;
    }

    /// A DMA qword (RAM, or scratchpad when bit 31 is set); no side effects.
    fn dma_qw(&self, a: u32) -> u128 {
        let b: &[u8] = if a & 0x8000_0000 != 0 {
            let o = (a & 0x3ff0) as usize;
            &self.spr[o..o + 16]
        } else {
            let o = (a & 0x01ff_fff0) as usize;
            if o + 16 > RAM {
                return 0;
            }
            &self.ram[o..o + 16]
        };
        u128::from_le_bytes(b.try_into().unwrap())
    }

    pub(crate) fn dma_words(&self, a: u32, q: u32, out: &mut Vec<u32>) {
        // [PC] (speed) RAM data that does not wrap: the same words in one pass (the game sends ~800K words a field).
        let o = (a & 0x01ff_fff0) as usize;
        if a & 0x8000_0000 == 0 && o + q as usize * 16 <= RAM {
            let b = &self.ram[o..o + q as usize * 16];
            // [PC] (speed) little-endian host: one block copy of the RAM bytes into the word Vec (same words as the from_le_bytes loop).
            #[cfg(target_endian = "little")]
            {
                let n = b.len() / 4;
                out.reserve(n);
                // SAFETY: `reserve` made room for n more u32 (4n bytes) behind len; the source is a disjoint &[u8] of exactly 4n bytes
                // (q*16); every bit pattern is a valid u32; set_len follows the copy.
                unsafe {
                    let len = out.len();
                    std::ptr::copy_nonoverlapping(b.as_ptr(), out.as_mut_ptr().add(len) as *mut u8, n * 4);
                    out.set_len(len + n);
                }
            }
            #[cfg(not(target_endian = "little"))]
            out.extend(b.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())));
            return;
        }
        for k in 0..q {
            let v = self.dma_qw(a.wrapping_add(k * 16));
            out.extend([v as u32, (v >> 32) as u32, (v >> 64) as u32, (v >> 96) as u32]);
        }
    }

    /// [PC] (speed, b118 K2) A captured VIF1 chain's words: the walk's pieces copied in their order (the same words, in the same
    /// order, as copying each during the walk: `vif1_segs_are_the_old_stream`), with one reserve for the whole stream and the source
    /// of each piece prefetched by the walk (b124 K2; the REF data a chain points at is mostly not in the cache, and each copy waited for
    /// its block's first lines). A prefetch changes no value.
    fn vif1_fill(&self, segs: &[Seg], words: &mut Vec<u32>, vlen: usize) {
        words.reserve(vlen.saturating_sub(words.len()));
        // [PC] (speed, b130 V) One reserve covers the whole stream (`vlen`), so the pieces are written through one running pointer:
        // no per-piece capacity check / `set_len`, and a piece of up to `SMALL_COPY` bytes (the usual 40-word skin-stream block) is
        // moved by an inline 16-byte loop instead of a `memcpy` call. The same words in the same order as `dma_words` per piece;
        // scratchpad / wrapping pieces take the `dma_words` path (`vif1_fill_is_the_old_fill`).
        let mut len = words.len();
        for s in segs.iter() {
            match *s {
                // b131 H2 (review RV130 A1 n5): the room is tested in release builds too (one predictable compare per tag); a
                // `vlen` short of the walk's real length then takes the checked path (`push`) instead of writing past the buffer.
                Seg::Tag(a, b) if len + 2 <= vlen => {
                    // SAFETY: len + 2 <= vlen <= capacity (tested above; vlen was reserved above).
                    unsafe {
                        let d = words.as_mut_ptr().add(len);
                        *d = a;
                        *d.add(1) = b;
                    }
                    len += 2;
                }
                Seg::Tag(a, b) => {
                    // SAFETY: len words are initialised (written above) and len <= capacity.
                    unsafe { words.set_len(len) };
                    words.extend([a, b]);
                    len = words.len();
                }
                Seg::Data(src, q) => {
                    let o = (src & 0x01ff_fff0) as usize;
                    let n = q as usize * 16;
                    if src & 0x8000_0000 == 0 && o + n <= RAM && len + n / 4 <= vlen {
                        // SAFETY: the source is inside the RAM buffer (o + n <= RAM), the destination has room for n / 4 more words
                        // (len + n / 4 <= vlen <= capacity); the two buffers are disjoint (a Vec and `self.ram`).
                        unsafe { copy_blocks(self.ram.as_ptr().add(o), words.as_mut_ptr().add(len) as *mut u8, n) };
                        len += n / 4;
                    } else {
                        // SAFETY: len words are initialised (written above) and len <= capacity.
                        unsafe { words.set_len(len) };
                        self.dma_words(src, q, words);
                        len = words.len();
                    }
                }
            }
        }
        // SAFETY: words [0, len) were all written above (or by `dma_words`), len <= capacity.
        unsafe { words.set_len(len) };
        debug_assert_eq!(words.len(), vlen);
    }

    /// [PC] (speed, b118 K2) Cache hint for a RAM data piece's first `SEG_PF_BYTES` (scratchpad data is hot); reads nothing.
    #[inline(always)]
    fn prefetch_seg(&self, s: Seg) {
        #[cfg(target_arch = "x86_64")]
        if let Seg::Data(src, q) = s {
            let o = (src & 0x01ff_fff0) as usize;
            if src & 0x8000_0000 == 0 && o < RAM {
                let end = (o + (q as usize * 16).min(SEG_PF_BYTES)).min(RAM);
                let mut a = o & !63;
                while a < end {
                    // SAFETY: a < RAM <= self.ram.len(), so the pointer stays inside the RAM buffer; a prefetch only hints the cache.
                    #[allow(unused_unsafe)]
                    unsafe {
                        std::arch::x86_64::_mm_prefetch::<{ std::arch::x86_64::_MM_HINT_T0 }>(self.ram.as_ptr().add(a) as *const i8)
                    };
                    a += 64;
                }
            }
        }
        #[cfg(not(target_arch = "x86_64"))]
        let _ = s;
    }

    /// DISPFB of the displayed read circuit (PMODE EN2 only: circuit 2).
    fn dispfb(&self) -> u64 {
        let r = |o: usize| u64::from_le_bytes(self.gs[o..o + 8].try_into().unwrap());
        if r(0) & 3 == 2 { r(0x90) } else { r(0x70) }
    }

    fn gsc_vif1(&mut self, w: Vec<u32>, marks: Vec<(usize, u32)>) {
        let job = crate::gs::Job::Vif1(w, marks, self.dispfb());
        self.gs_job(job);
    }

    fn gs_job(&mut self, job: crate::gs::Job) {
        if let Some(q) = &self.gsq {
            if q.send(job).is_err() {
                self.gsq = None;
            }
        } else if let Some(g) = self.gsc.as_mut() {
            g.run(job);
        }
    }

    /// GIF DMA (path 3) kick: only feeds the GS capture; the channel finishes at once.
    fn gif_kick(&mut self) {
        if self.gsc.is_none() && self.gsq.is_none() {
            return;
        }
        let mut qs = Vec::new();
        const GIF: u32 = 0x1000_a000;
        let chcr = self.hw32(GIF);
        let qwc = self.hw32(GIF + 0x20) & 0xffff;
        let madr = self.hw32(GIF + 0x10);
        for k in 0..qwc {
            qs.push(self.dma_qw(madr.wrapping_add(k * 16)));
        }
        if (chcr >> 2) & 3 == 1 {
            let mut tadr = self.hw32(GIF + 0x30);
            let mut asr = [0u32; 2];
            let mut asp = 0usize;
            for _ in 0..100_000 {
                let tag = self.dma_qw(tadr) as u64;
                let q = (tag & 0xffff) as u32;
                let id = ((tag >> 28) & 7) as u32;
                let addr = ((tag >> 32) as u32) & 0x7fff_fff0 | ((tag >> 32) as u32) & 0x8000_0000;
                let (data, next, end) = match id {
                    0 => (addr, 0, true),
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
                            (tadr + 16, 0, true)
                        }
                    }
                    _ => (tadr + 16, 0, true),
                };
                for k in 0..q {
                    qs.push(self.dma_qw(data.wrapping_add(k * 16)));
                }
                if end || id == 7 {
                    break;
                }
                tadr = next;
            }
        }
        let job = crate::gs::Job::Gif(qs, self.dispfb());
        self.gs_job(job);
    }

    /// An interrupt line may be asserted (the CPU re-tests INTC/DMAC); the poll limit drops to 0.
    #[inline(always)]
    pub fn mark_dirty(&mut self) {
        self.irq_dirty = true;
        self.limit = 0;
    }

    /// The lines were re-tested and are low.
    #[inline(always)]
    pub fn clear_dirty(&mut self) {
        self.irq_dirty = false;
        self.limit = self.due;
    }

    #[inline(always)]
    pub fn set_due(&mut self, d: u64) {
        self.due = d;
        self.limit = if self.irq_dirty { 0 } else { d };
    }

    /// `limit` follows `irq_dirty` and `due` (test: the writers above keep it).
    pub fn limit_ok(&self) -> bool {
        self.limit == if self.irq_dirty { 0 } else { self.due }
    }

    /// The scheduled VIF1 stop becomes visible: registers, CIS1, interrupt.
    pub fn mature(&mut self, ic: u64) {
        if self.vif1_pend.is_some() && ic < self.dma_due {
            self.set_due(self.dma_due.min(self.tick));
            return;
        }
        self.set_due(self.tick);
        let Some([chcr, madr, tadr, a0, a1]) = self.vif1_pend.take() else { return };
        self.vif1_stops += 1;
        self.set_hw32(VIF1, chcr & !0x100);
        self.set_hw32(VIF1 + 0x10, madr);
        self.set_hw32(VIF1 + 0x20, 0);
        self.set_hw32(VIF1 + 0x30, tadr);
        self.set_hw32(VIF1 + 0x40, a0);
        self.set_hw32(VIF1 + 0x50, a1);
        let s = self.hw32(D_STAT);
        self.set_hw32(D_STAT, s | 2);
        self.mark_dirty();
    }

    /// Cold boot: the next forced vblank is one field of instructions after `now`.
    pub fn rearm_tick(&mut self, now: u64) {
        self.tick = now + crate::ver::period();
        self.set_due(if self.vif1_pend.is_some() { self.dma_due.min(self.tick) } else { self.tick });
    }

    /// Interrupt lines: (INT0 = INTC, INT1 = DMAC).
    pub fn irq_lines(&self) -> (bool, bool) {
        let intc = self.hw32(INTC_STAT) & self.hw32(INTC_MASK) & 0x7fff != 0;
        let d = self.hw32(D_STAT);
        let dmac = (d & 0x3ff) & (d >> 16) & 0x3ff != 0
            || (d >> 13) & (d >> 29) & 3 != 0
            || d & 0x8000 != 0;
        (intc, dmac)
    }
}

// b126 Q5b (rac-rs#132): the first unmapped access names its reader (`note_fault`).
#[path = "mem_fault.rs"]
mod mem_fault;

/// [PC] (speed, b130 V) Pieces up to this size (bytes) are copied by `copy_blocks`' inline loop, bigger ones by `memcpy`.
const SMALL_COPY: usize = 1024;

/// Copies `n` bytes (a multiple of 16) from `src` to `dst`: an inline 16-byte loop up to `SMALL_COPY`, else `memcpy`.
///
/// # Safety
/// `src..src + n` and `dst..dst + n` must be valid and must not overlap; `n % 16 == 0`.
#[inline(always)]
unsafe fn copy_blocks(src: *const u8, dst: *mut u8, n: usize) {
    #[cfg(target_arch = "x86_64")]
    if n <= SMALL_COPY {
        use std::arch::x86_64::{__m128i, _mm_loadu_si128, _mm_storeu_si128};
        let mut i = 0;
        while i < n {
            // SAFETY: i + 16 <= n, so both 16-byte accesses stay inside the caller's ranges (unaligned load / store).
            unsafe { _mm_storeu_si128(dst.add(i) as *mut __m128i, _mm_loadu_si128(src.add(i) as *const __m128i)) };
            i += 16;
        }
        return;
    }
    // SAFETY: the caller's contract (valid, disjoint ranges of n bytes).
    unsafe { std::ptr::copy_nonoverlapping(src, dst, n) };
}

// b130 V: find-out timing of the VIF1 kick phases (ORACLE_KICKTIME=1).
#[path = "mem_kicktime.rs"]
mod mem_kicktime;

#[cfg(test)]
#[path = "mem_dma_tests.rs"]
mod mem_dma_tests;

#[cfg(test)]
mod vif1_seg_tests {
    use super::*;

    fn put(m: &mut Mem, a: u32, v: u128) {
        m.ram[a as usize..a as usize + 16].copy_from_slice(&v.to_le_bytes());
    }
    fn tag(q: u32, id: u32, addr: u32, hi: u64) -> u128 {
        (q as u128 | (id as u128) << 28 | (addr as u128) << 32) | (hi as u128) << 64
    }
    fn words(b: &[u8]) -> Vec<u32> {
        b.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect()
    }

    /// b131 H2 (RV130 A1 n5): a `vlen` short of the pieces' real length gives the same words as the right one (the tag and data
    /// pieces past it take the checked paths; release tests, the debug build's closing assert would name the short count).
    #[cfg(not(debug_assertions))]
    #[test]
    fn vif1_fill_short_vlen_is_safe_and_the_same() {
        let mut m = Mem::new();
        for a in (0x1000u32..0x3000).step_by(16) {
            put(&mut m, a, (a as u128) * 0x0003_0005_0007_0009_000b_000d_000f_0011 + 7);
        }
        let segs = [Seg::Tag(1, 2), Seg::Data(0x1000, 3), Seg::Tag(3, 4), Seg::Data(0x1400, 40), Seg::Tag(5, 6), Seg::Data(0x2000, 1)];
        let full = 2 + 12 + 2 + 160 + 2 + 4;
        let mut want = vec![9u32];
        m.vif1_fill(&segs, &mut want, 1 + full);
        assert_eq!(want.len(), 1 + full);
        for short in [0usize, 1, 3, 15, 17, 100, full] {
            let mut got = vec![9u32];
            m.vif1_fill(&segs, &mut got, short);
            assert_eq!(got, want, "vlen {short}");
        }
    }

    /// `le_get` / `le_put` are the old zero-padded `copy_from_slice` forms for every length 0..=8.
    #[test]
    fn le_get_put_are_the_old_copies() {
        let src: Vec<u8> = (0..8u8).map(|i| 0x91u8.wrapping_add(i.wrapping_mul(0x17))).collect();
        let v = 0x0123_4567_89ab_cdefu64;
        for n in 0..=8 {
            let mut b = [0u8; 8];
            b[..n].copy_from_slice(&src[..n]);
            assert_eq!(le_get(&src[..n]), u64::from_le_bytes(b), "get {n}");
            let (mut x, mut y) = ([0x5au8; 8], [0x5au8; 8]);
            x[..n].copy_from_slice(&v.to_le_bytes()[..n]);
            le_put(&mut y[..n], v);
            assert_eq!(x, y, "put {n}");
        }
    }

    /// One captured chain (normal head, CNT, a long REF, a scratchpad REF, CALL / RET, REFE end): the words and marks are the old
    /// walk's (each piece copied while it was walked), written out here from the chain; twice on one Mem (the scratch is reused).
    #[test]
    fn vif1_segs_are_the_old_stream() {
        for tte in [false, true] {
            let mut m = Mem::new();
            let (tx, rx) = std::sync::mpsc::channel();
            m.gsq = Some(tx);
            for a in (0x1000u32..0x8000).step_by(16) {
                put(&mut m, a, (a as u128) * 0x0001_0003_0005_0007_0009_000b_000d_000f + 1);
            }
            for (i, b) in m.spr.iter_mut().enumerate() {
                *b = (i * 13 + 5) as u8;
            }
            let chain = [
                (0x1000, tag(2, 1, 0, 0x1111_0000_2222_0001)),
                (0x1030, tag(40, 3, 0x5000, 0x1111_0000_2222_0002)),
                (0x1040, tag(2, 3, 0x8000_0100, 0x1111_0000_2222_0003)),
                (0x1050, tag(1, 5, 0x2000, 0x1111_0000_2222_0004)),
                (0x2000, tag(1, 6, 0, 0x1111_0000_2222_0005)),
                (0x1070, tag(1, 0, 0x7000, 0x1111_0000_2222_0006)),
            ];
            for &(a, t) in &chain {
                put(&mut m, a, t);
            }
            let ram = |m: &Mem, a: usize, q: usize| words(&m.ram[a..a + q * 16]);
            let mut exp = ram(&m, 0x4000, 2);
            let mut emk = vec![(0usize, 0u32)];
            let blocks: [(u32, Vec<u32>); 6] = [
                (0x1000, ram(&m, 0x1010, 2)),
                (0x1030, ram(&m, 0x5000, 40)),
                (0x1040, words(&m.spr[0x100..0x120])),
                (0x1050, ram(&m, 0x1060, 1)),
                (0x2000, ram(&m, 0x2010, 1)),
                (0x1070, ram(&m, 0x7000, 1)),
            ];
            for (ta, data) in &blocks {
                if tte {
                    emk.push((exp.len(), 2));
                    let t = chain.iter().find(|c| c.0 == *ta).unwrap().1;
                    exp.extend([(t >> 64) as u32, (t >> 96) as u32]);
                }
                emk.push((exp.len(), 0));
                exp.extend(data);
            }
            for _ in 0..2 {
                m.set_hw32(VIF1 + 0x10, 0x4000);
                m.set_hw32(VIF1 + 0x20, 2);
                m.set_hw32(VIF1 + 0x30, 0x1000);
                m.wr(VIF1, (0x105 | if tte { 0x40 } else { 0 }) as u64, 4);
                match rx.try_recv() {
                    Ok(crate::gs::Job::Vif1(w, mk, _)) => {
                        assert_eq!(w, exp, "tte {tte}");
                        assert_eq!(mk, emk, "tte {tte}");
                    }
                    _ => panic!("no VIF1 job"),
                }
                assert_eq!(m.vif1_pend.map(|p| p[2]), Some(0x1080));
                m.vif1_pend = None;
            }
        }
    }
}
