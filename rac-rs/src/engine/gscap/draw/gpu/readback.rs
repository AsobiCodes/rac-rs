//! [b104 RV3-F1 / F2] The GPU capture's readback (moved out of gpu.rs): what a `submit` reads, the map requests and their
//! wait (`gpu_shared::wait_maps` for the lazy and the blocking path alike).
use super::{Gpu, PLANE};

/// What a `submit` reads back: buffer `b` (1 = VRAM, 2 = overlay planes) from byte `off`, the first `len` bytes (<= PLANE; the
/// returned Vec is PLANE / 4 words, zero past `len`). `opt`: [b104 RV3-F2] the plane is not read at all when the sharp picture goes
/// along (every reader takes the sharp picture then; the Vec comes back empty), unless a debug hash wants it (`keep_plane`).
#[derive(Clone, Copy)]
pub(super) struct Rd {
    pub b: usize,
    pub off: u64,
    pub len: u64,
    pub opt: bool,
}

/// [b104 RV3-F2] The published plane's bytes for `rows` rows: 512 texels of 16 bytes per row (the plane's stride is at most 512),
/// the whole plane while a debug hash (RAC_GSCAP_OVHASH / RAC_GSCAP_OVHASH8, R&C1 capture.rs) reads all of it.
pub(super) fn publish_len(rows: u32) -> u64 {
    if keep_plane() {
        return PLANE;
    }
    (rows.max(1) as u64 * 512 * 16).min(PLANE)
}

pub(super) fn keep_plane() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("RAC_GSCAP_OVHASH").is_some() || std::env::var_os("RAC_GSCAP_OVHASH8").is_some())
}

/// A lazy readback in flight: how many map callbacks have run, how many it needs, and the sharp picture's size.
pub(super) struct RbPend {
    pub done: std::sync::Arc<std::sync::atomic::AtomicU32>,
    pub want: u32,
    pub plane: u64, // bytes of the plane read back (0: none, the sharp picture went along)
    pub hd: Option<(u32, u32)>,
    pub sub: wgpu::SubmissionIndex, // the submission with the copy: a blocking wait waits for it, not for later work (`wait_maps`)
}

impl Gpu {
    /// Asks for the maps of a `submit`'s readback (`plane` bytes of the plane, the sharp picture `hd`) and keeps them in `rb_pend`.
    pub(super) fn rb_ask(&mut self, plane: u64, hd: Option<(u32, u32)>, sub: wgpu::SubmissionIndex) {
        let n = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        if plane > 0 {
            let c = n.clone();
            self.rb.slice(0..plane).map_async(wgpu::MapMode::Read, move |_| {
                c.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            });
        }
        let hd = hd.filter(|_| self.hd_rb.is_some()).map(|(w, rows)| {
            let rbh = self.hd_rb.as_ref().unwrap();
            let c = n.clone();
            rbh.slice(0..w as u64 * rows as u64 * 4).map_async(wgpu::MapMode::Read, move |_| {
                c.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            });
            (w, rows)
        });
        self.rb_pend = Some(RbPend { done: n, want: (plane > 0) as u32 + hd.is_some() as u32, plane, hd, sub });
    }

    /// [PC] (speed) The lazy readback's picture (stage plane; the sharp picture goes to `hd_out`): `block` waits for the GPU,
    /// else None while it is still copying.
    pub(super) fn rb_finish(&mut self, block: bool) -> Option<Vec<u32>> {
        let w = (block && self.rb_pend.is_some()).then(|| crate::runlog::waiting("the GS capture GPU's picture (lazy readback)"));
        let v = self.rb_finish_wait(block);
        drop(w);
        v
    }

    /// The readback in `rb_pend` once its maps are done (`block`: waits for them). The plane as PLANE / 4 words (zero past the bytes
    /// read; empty when only the sharp picture was read), the sharp picture into `hd_out`.
    pub(super) fn rb_finish_wait(&mut self, block: bool) -> Option<Vec<u32>> {
        let (done, want, plane, hd, sub) = self.rb_pend.as_ref().map(|p| (p.done.clone(), p.want, p.plane, p.hd, p.sub.clone()))?;
        super::super::gpu_shared::wait_maps(&self.dev, &done, want, block, sub);
        if done.load(std::sync::atomic::Ordering::SeqCst) < want {
            return None;
        }
        self.rb_pend = None;
        let mut v = Vec::new();
        if plane > 0 {
            v = vec![0u32; PLANE as usize / 4];
            let n = plane as usize / 4;
            v[..n].copy_from_slice(bytemuck::cast_slice(&self.rb.slice(0..plane).get_mapped_range().ok()?));
            self.rb.unmap();
        }
        if let (Some((w, rows)), Some(rbh)) = (hd, self.hd_rb.as_ref()) {
            let px: Vec<[u8; 4]> = crate::gscap::hd_buf(bytemuck::cast_slice(&rbh.slice(0..w as u64 * rows as u64 * 4).get_mapped_range().ok()?)); // [b56 P2]
            rbh.unmap();
            self.hd_out = Some((w, rows, px));
        }
        Some(v)
    }

    /// A lazy readback still in flight is waited for and dropped (the buffers go to the next capture).
    pub(super) fn rb_drop(&mut self) {
        if self.rb_pend.is_some() {
            self.rb_finish(true);
            self.hd_out = None;
        }
    }
}
