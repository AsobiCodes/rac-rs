//! Reuse Modern's cached, premultiplied menu art. The title atlas has space
//! beside the four text rows, so the reveal needs no extra bind or draw.
use crate::ui::skin_art::{self, Art};

// Source is the left half of the nine-slice frame, split at the waist.
// Mirror it horizontally in the shader. Keep both distinct notch lights.
// Panel and badge are small enough here to start at the first mip.
const PIECES: [(Art, usize, usize, usize, usize, usize, usize); 6] = [
    // Art, mip, first source row, width, height, atlas x, atlas y
    (Art::Frame, 0, 0, 388, 388, 720, 152),
    (Art::Frame, 0, 388, 388, 388, 1112, 152),
    (Art::FrameNotchTop, 0, 0, 600, 90, 720, 552),
    (Art::FrameNotchBottom, 0, 0, 600, 90, 1328, 552),
    (Art::SidePanel, 1, 0, 177, 177, 1512, 152),
    (Art::Badge, 1, 0, 128, 128, 1704, 152),
];

pub(super) fn decorate(tex: &mut crate::level::Texture) {
    let cache = skin_art::take();
    for (art, mip, row, w, h, x, y) in PIECES {
        let Some(pic) = cache[art.id() as usize].as_ref() else {
            continue;
        };
        let (sw, sh) = pic.level_size(mip);
        if w > sw as usize || row + h > sh as usize {
            continue;
        }
        let src: &[[u8; 4]] = bytemuck::cast_slice(&pic.levels[mip]);
        for dy in 0..h {
            let from = (row + dy) * sw as usize;
            let to = (y + dy) * tex.w + x;
            tex.rgba[to..to + w].copy_from_slice(&src[from..from + w]);
        }
    }
}

#[test]
fn upgrade_motion_modern_atlas() {
    let mut tex = crate::level::Texture {
        w: 2048,
        h: 1024,
        rgba: vec![[0; 4]; 2048 * 1024],
    };
    decorate(&mut tex);
    let mut used = vec![false; tex.rgba.len()];
    for (_, _, _, w, h, x, y) in PIECES {
        assert!(x > 703 && x + w <= tex.w && y >= 152 && y + h <= 664);
        let mut lit = false;
        for dy in 0..h {
            let start = (y + dy) * tex.w + x;
            for k in start..start + w {
                assert!(!std::mem::replace(&mut used[k], true));
                lit |= tex.rgba[k][3] > 128;
            }
        }
        assert!(lit);
    }
}
