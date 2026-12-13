//! Which retail disc runs, and the video mode the game chose: R&C1 PAL v1.00 (SCES-50916, boot ELF SCES_509.16) or USA
//! v1.00 (SCUS-97199, boot ELF SCUS_971.99). Both are the same program; the USA build only moves the level code and data
//! (address maps: tools/vermap.py) and changes a few functions. The game picks 50 or 60 Hz itself: its engine init reads
//! SYSTEM.CNF (sector 0x121) and sets the PAL flag 0x15ed80 when byte 0x33 is not 'N' (VMODE = PAL / NTSC); see
//! decomp/notes/region_versions.md. Defaults are PAL, so nothing changes for the PAL disc. The PAL disc's 50/60 Hz option
//! switches it at run time: every switch resets the GS through SetGsCrt (hle.rs syscall 0x02), which sets the mode here.
//! R&C2 PAL (SCES-51607, boot ELF SCES_516.07) is a third disc: another program on the same engine and SDK, with its own
//! boot addresses (`Addrs`, rc2/mod.rs) and IOP replies (rc2/hle.rs). Every R&C2 path is behind `rc2()`; R&C1 is unchanged.
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disc {
    Pal,
    Usa,
    /// Ratchet & Clank 2 PAL v1.00 (SCES-51607).
    Rc2,
    /// Ratchet & Clank 2 USA v2.00 (SCUS-97268, "Going Commando"): the same program as `Rc2` at other addresses
    /// (rac2/notes_usa.md); NTSC from its SYSTEM.CNF. `rc2()` is true for both R&C2 discs, `rc2_usa()` only for this one.
    Rc2Usa,
    /// Ratchet & Clank 1 Japan v1.02 (SCPS-15037): unlike USA its CORE moves too (library code +0x144..+0x300, core data
    /// +0x100, overlay start 0x15f000; scratch_jp/rc1/NOTES_JP.md); NTSC. `jp()` only for this one.
    Jp,
    /// Ratchet & Clank 2 Japan v1.00 (SCPS-15056): USA's build line (boot ELF byte-equal to USA below 0x131db0, the same
    /// core hooks), level overlays moved again (scratch_jp/rc2/NOTES_JP.md); NTSC. `rc2()` true, `rc2_jp()` only for this one.
    Rc2Jp,
}

static DISC: AtomicU8 = AtomicU8::new(0);
static NTSC: AtomicBool = AtomicBool::new(false);

impl Disc {
    /// The boot ELF on the disc (ISO9660 root, without the ";1" version).
    pub fn boot_file(self) -> &'static str {
        match self {
            Disc::Pal => "SCES_509.16",
            Disc::Usa => "SCUS_971.99",
            Disc::Rc2 => "SCES_516.07",
            Disc::Rc2Usa => "SCUS_972.68",
            Disc::Jp => "SCPS_150.37",
            Disc::Rc2Jp => "SCPS_150.56",
        }
    }
    /// The serial as the memory card directory and the setup check name it.
    pub fn serial(self) -> &'static str {
        match self {
            Disc::Pal => "SCES-50916",
            Disc::Usa => "SCUS-97199",
            Disc::Rc2 => "SCES-51607",
            Disc::Rc2Usa => "SCUS-97268",
            Disc::Jp => "SCPS-15037",
            Disc::Rc2Jp => "SCPS-15056",
        }
    }
    /// Short tag for logs and file names.
    pub fn tag(self) -> &'static str {
        match self {
            Disc::Pal => "pal",
            Disc::Usa => "usa",
            Disc::Rc2 => "rc2",
            Disc::Rc2Usa => "rc2usa",
            Disc::Jp => "jp",
            Disc::Rc2Jp => "rc2jp",
        }
    }
}

/// The disc of this process (set by `Machine::cold` / `Machine::load` from the disc image; PAL until then).
pub fn disc() -> Disc {
    match DISC.load(Ordering::Relaxed) {
        1 => Disc::Usa,
        2 => Disc::Rc2,
        3 => Disc::Rc2Usa,
        4 => Disc::Jp,
        5 => Disc::Rc2Jp,
        _ => Disc::Pal,
    }
}

pub fn set_disc(d: Disc) {
    DISC.store(d as u8, Ordering::Relaxed);
}

/// True while an R&C2 disc runs, PAL, USA or Japan (every R&C2-only path checks this).
#[inline]
pub fn rc2() -> bool {
    matches!(DISC.load(Ordering::Relaxed), 2 | 3 | 5)
}

/// True while the R&C2 Japan disc (SCPS-15056) runs.
#[inline]
pub fn rc2_jp() -> bool {
    DISC.load(Ordering::Relaxed) == 5
}

/// True while the R&C1 Japan disc (SCPS-15037) runs.
#[inline]
pub fn jp() -> bool {
    DISC.load(Ordering::Relaxed) == 4
}

/// True while the R&C2 USA disc (SCUS-97268) runs; the R&C2 pack picks its USA addresses with this.
#[inline]
pub fn rc2_usa() -> bool {
    DISC.load(Ordering::Relaxed) == 3
}

/// The boot-ELF addresses the oracle itself hooks (SDK functions and loops), per game.
#[derive(Clone, Copy, Debug)]
pub struct Addrs {
    /// The vblank poll loop the game waits in (sceGsSyncV).
    pub vblank_wait: u32,
    /// sceGsSyncV's INTC_STAT poll while no vsync callback is registered (`Cpu::poll_ff`); R&C2: none known (never hit).
    pub poll_head: u32,
    /// Pad read: copies the pad DMA reply into a1, returns its length.
    pub pad_read: u32,
    /// libsif sceSifCallRpc / sceSifBindRpc (stubs.txt entries the HLE answers).
    pub sif_call_rpc: u32,
    pub sif_bind_rpc: u32,
}

/// R&C1, PAL and USA (the boot ELF code is the same on both).
pub const RC1_ADDRS: Addrs = Addrs { vblank_wait: 0x118cb0, poll_head: 0x118c10, pad_read: 0x124bd8, sif_call_rpc: 0x11b1c8, sif_bind_rpc: 0x11aff8 };

/// R&C1 Japan v1.02: the core library sits higher (scratch_jp/rc1/NOTES_JP.md, [C] the JP boot ELF).
pub const RC1_ADDRS_JP: Addrs = Addrs { vblank_wait: 0x118fb0, poll_head: 0x118f10, pad_read: 0x124d18, sif_call_rpc: 0x11b4c8, sif_bind_rpc: 0x11b2f8 };

/// The addresses of the disc of this process.
#[inline]
pub fn addrs() -> &'static Addrs {
    if rc2() {
        crate::rc2::addrs()
    } else if jp() {
        &RC1_ADDRS_JP
    } else {
        &RC1_ADDRS
    }
}

/// True while the game runs in NTSC mode (60 fields a second).
pub fn ntsc() -> bool {
    NTSC.load(Ordering::Relaxed)
}

pub fn set_ntsc(on: bool) {
    NTSC.store(on, Ordering::Relaxed);
}

/// One field in EE instructions (294.912 MHz / 50, or / 59.94) when nothing waits at the vblank poll.
pub fn period() -> u64 {
    if ntsc() { 4_920_000 } else { 5_900_000 }
}

/// T1_COUNT counts in one field (BUSCLK / 256 / 50 = 11520; NTSC 147456000 / 256 / 59.94 = 9609.6 -> 9610).
pub fn t1_field() -> u32 {
    if ntsc() { 9610 } else { 11520 }
}

/// Fields per second of the current video mode (50, or 59.94 for NTSC).
pub fn field_hz() -> f64 {
    if ntsc() { 60000.0 / 1001.0 } else { 50.0 }
}

/// Called with the RAM on every rec table rebuild (after each overlay load), before any code of the new overlay runs.
static ON_REBUILD: std::sync::OnceLock<fn(&[u8])> = std::sync::OnceLock::new();

/// Sets the rebuild callback (rac-rs: which overlay is in RAM, for its address map on the USA disc). Once per process.
pub fn on_rebuild(f: fn(&[u8])) {
    let _ = ON_REBUILD.set(f);
}

pub(crate) fn rebuilt(ram: &[u8]) {
    if let Some(f) = ON_REBUILD.get() {
        f(ram);
    }
}

/// The disc in an image: whichever boot ELF its root directory holds (None: neither, or unreadable).
pub fn detect(iso: &str) -> Option<Disc> {
    let mut f = std::fs::File::open(iso).ok()?;
    for d in [Disc::Pal, Disc::Usa, Disc::Rc2, Disc::Rc2Usa, Disc::Jp, Disc::Rc2Jp] {
        if crate::cold::iso_find(&mut f, &format!("{};1", d.boot_file())).is_some() {
            return Some(d);
        }
    }
    None
}

/// VMODE of the image's SYSTEM.CNF as the game reads it (sector 0x121, byte 0x33 'N' = NTSC); None if unreadable.
pub fn vmode_ntsc(iso: &str) -> Option<bool> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(iso).ok()?;
    f.seek(SeekFrom::Start(0x121 * 2048 + 0x33)).ok()?;
    let mut b = [0u8; 1];
    f.read_exact(&mut b).ok()?;
    Some(b[0] == b'N')
}

/// VMODE of the image's SYSTEM.CNF found through the ISO9660 root ("VMODE = NTSC" / "PAL"); None if unreadable.
pub fn vmode_ntsc_cnf(iso: &str) -> Option<bool> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(iso).ok()?;
    let (lba, size) = crate::cold::iso_find(&mut f, "SYSTEM.CNF;1")?;
    f.seek(SeekFrom::Start(lba as u64 * 2048)).ok()?;
    let mut b = vec![0u8; (size as usize).min(2048)];
    f.read_exact(&mut b).ok()?;
    cnf_ntsc(&String::from_utf8_lossy(&b))
}

/// "VMODE = NTSC" in a SYSTEM.CNF text: Some(true); "VMODE = PAL": Some(false); no VMODE line: None.
pub fn cnf_ntsc(t: &str) -> Option<bool> {
    let v = t.lines().find_map(|l| l.split_once('=').filter(|(k, _)| k.trim() == "VMODE").map(|(_, v)| v.trim_matches(|c: char| c.is_whitespace() || c == '\0').to_string()))?;
    Some(v.eq_ignore_ascii_case("NTSC"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cnf_vmode() {
        assert_eq!(cnf_ntsc("BOOT2 = cdrom0:\\SCUS_972.68;1\r\nVER = 2.00\r\nVMODE = NTSC\r\n"), Some(true));
        assert_eq!(cnf_ntsc("BOOT2 = cdrom0:\\SCES_516.07;1\r\nVER = 1.00\r\nVMODE = PAL\r\n\0\0"), Some(false));
        assert_eq!(cnf_ntsc("BOOT2 = cdrom0:\\X;1\n"), None);
    }

    #[test]
    fn rc2_usa_names() {
        assert_eq!((Disc::Rc2Usa.boot_file(), Disc::Rc2Usa.serial(), Disc::Rc2Usa.tag()), ("SCUS_972.68", "SCUS-97268", "rc2usa"));
        assert_eq!(Disc::Rc2Usa as u8, 3);
    }
}

/// Sets the disc and the video mode from an image (cold boot: the mode the game will pick from SYSTEM.CNF).
pub fn from_iso(iso: &str) {
    if let Some(d) = detect(iso) {
        set_disc(d);
    }
    // R&C2's SYSTEM.CNF sits elsewhere (PAL: LBA 0x3e8) and says VMODE = PAL (rac2/NOTES.md "Disc"); the USA disc's says
    // NTSC: read through the root directory (rac2/notes_usa.md "Disc").
    if rc2_usa() || rc2_jp() {
        set_ntsc(vmode_ntsc_cnf(iso).unwrap_or(true));
    } else if rc2() {
        set_ntsc(false);
    } else if let Some(n) = vmode_ntsc(iso) {
        set_ntsc(n);
    }
}
