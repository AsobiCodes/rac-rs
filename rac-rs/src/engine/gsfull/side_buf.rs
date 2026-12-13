//! Side-buffer moby runs in HUD overlay mode (overlay.rs `side_target`). The overlay skips the moby program (`overlay::MENU_PROG`)
//! because the pack draws the mobies natively. A game can also draw mobies with that program into a frame buffer of its own and then
//! show that buffer as a texture inside the world (a cockpit or comm monitor): those runs are not the world the native picture
//! replaces, and skipped they leave the monitor black. Told by the GS FRAME word the stream set last before the run: a buffer narrower
//! than the displayed one (DISPFB FBW). Such a run runs as an effect (`SIDE_PROG`); its pixels go to its own buffer in GS memory (the
//! overlay draws only into the HUD target), where the native picture's texture requests (texreq.rs) read the monitor's texture.
//! Rule first written for R&C3's comm monitors (scratch_rc3 overlay.rs `side_target`). Off until a pack calls `enable(true)`
//! (R&C1 never: its fields never use overlay mode); RAC_SIDEBUF=0 = off, RAC_SIDEBUF_LOG=1 = each side buffer once, by its FRAME word.

use std::sync::atomic::{AtomicBool, Ordering};

/// The segment program id a side-buffer moby run is tagged with (free in R&C2's numbering 0..12, 15 = unknown): `overlay::progs`
/// runs it as an effect.
pub const SIDE_PROG: u8 = 14;

static ON: AtomicBool = AtomicBool::new(false);

fn allowed() -> bool {
    static A: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *A.get_or_init(|| std::env::var("RAC_SIDEBUF").map_or(true, |v| v.trim() != "0"))
}

/// A pack turns the rule on (or off).
pub fn enable(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

/// Is the rule on (a pack enabled it and RAC_SIDEBUF is not 0)?
pub(super) fn on() -> bool {
    ON.load(Ordering::Relaxed) && allowed()
}

/// Is GS FRAME word `frame` a buffer narrower than the displayed one (`disp_fbw`, both in 64-pixel units)? Width 0 = never set.
pub(super) fn is_side(frame: u64, disp_fbw: u32) -> bool {
    let fbw = (frame >> 16 & 0x3f) as u32;
    fbw != 0 && fbw < disp_fbw
}

/// Is a frame buffer of `fbw` 64-pixel units narrower than the shown picture (`shown_w` pixels)? Such a buffer is never the HUD overlay
/// (R&C3's rule; the HUD buffers of R&C2 are 512 wide = FBW 8).
pub(super) fn narrower_than_shown(fbw: u32, shown_w: u32) -> bool {
    fbw != 0 && fbw * 64 < shown_w
}

/// The displayed buffer's width (64-pixel units) of a field: the wider of the two DISPFB words' FBW (bits 9..14).
pub(super) fn disp_fbw(dispfb: &[u64; 2]) -> u32 {
    dispfb.iter().map(|d| (d >> 9 & 0x3f) as u32).max().unwrap_or(0)
}

/// RAC_SIDEBUF_LOG: each side buffer once, by its FRAME word.
pub(super) fn log(frame: u64) {
    static LOG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*LOG.get_or_init(|| std::env::var_os("RAC_SIDEBUF_LOG").is_some()) {
        return;
    }
    static SEEN: std::sync::Mutex<Vec<u64>> = std::sync::Mutex::new(Vec::new());
    let Ok(mut seen) = SEEN.lock() else { return };
    if !seen.contains(&frame) && seen.len() < 32 {
        seen.push(frame);
        eprintln!("side buffer moby run: FRAME fbp {:#x} fbw {}", frame & 0x1ff, frame >> 16 & 0x3f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_side_buffer_is_narrower_than_the_displayed_one() {
        assert!(is_side(0x4 << 16 | 0x1df, 8));
        assert!(!is_side(0x8 << 16 | 0xf0, 8));
        assert!(!is_side(0x1df, 8), "no width: the register was never set");
        assert!(!is_side(0x4 << 16 | 0x1df, 0));
    }

    #[test]
    fn the_displayed_width_is_the_wider_dispfb() {
        assert_eq!(disp_fbw(&[0x8 << 9 | 0x70, 0]), 8);
        assert_eq!(disp_fbw(&[0x4 << 9, 0xa << 9]), 10);
        assert_eq!(disp_fbw(&[0, 0]), 0);
    }

    #[test]
    fn a_narrow_frame_is_never_the_hud_overlay() {
        assert!(narrower_than_shown(4, 512), "the 256 wide monitor buffer");
        assert!(!narrower_than_shown(8, 512), "the HUD buffer");
        assert!(!narrower_than_shown(0, 512));
    }
}
