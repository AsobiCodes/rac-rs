//! The four inspection rows occupy the unused center of the title atlas.
//! Resolve an anchor once, then track the same vertex through each motion.
use super::{Callout, Vertex};

pub(super) fn attach(
    src: &[Vertex],
    basis: fn([f32; 3]) -> [f32; 3],
    parts: &[Callout; 4],
) -> [usize; 4] {
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for v in src {
        let p = basis(v.pos);
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    let mut pins = [0; 4];
    for (row, part) in parts.iter().enumerate() {
        let mut best = f32::INFINITY;
        for (index, v) in src.iter().enumerate() {
            let p = basis(v.pos);
            let d = (0..3)
                .map(|i| {
                    let axis = (p[i] - lo[i]) / (hi[i] - lo[i]).max(0.00001);
                    (axis - part.point[i]).powi(2) * if i == 2 { 0.44 } else { 1. }
                })
                .sum::<f32>();
            if d < best && !pins[..row].contains(&index) {
                best = d;
                pins[row] = index;
            }
        }
    }
    pins
}

// The inspection texture is RGBA8 without mips. The spare columns after
// each row store the pen position (including spaces) after each keypress.
// Index 31 is the catch-all for longer future strings. The shader uses
// the same 32 entries and 30 keys per second.
const KEYS: usize = 32;
const PEN_X: usize = 672;
fn pen_table(row: &mut [[u8; 4]], chars: &[(char, f32)], x: f32, width: f32, scale: f32) {
    for step in 0..KEYS {
        let pen = chars.get(step).map_or(width, |&(_, pos)| pos);
        let [lo, hi] = ((x + pen * scale).round() as u16).to_le_bytes();
        row[PEN_X + step] = [lo, hi, chars.len().min(KEYS - 1) as u8, 0];
    }
}

pub(super) fn lettering(tex: &mut crate::level::Texture, parts: &[Callout; 4]) {
    use crate::ui::{font::FontSet, prim::FontRole};
    let font = FontSet::get();
    use crate::ui::kit::skin2::col;
    for (i, p) in parts.iter().enumerate() {
        let base = 152 + i * 128;
        let mut draw = |typing: bool,
                        text: &str,
                        x: f32,
                        y: i32,
                        size: f32,
                        max_width: f32,
                        color: crate::ui::prim::Rgba| {
            let role = if typing {
                FontRole::SemiBold
            } else {
                FontRole::Condensed
            };
            let run = font.place(role, size, 0.013, text);
            let scale = (max_width / run.width.max(1.)).min(1.);
            if typing {
                pen_table(
                    &mut tex.rgba[base * 2048..][..2048],
                    &run.chars,
                    x,
                    run.width,
                    scale,
                );
            }
            for (key, (ch, offset)) in run.chars.into_iter().enumerate() {
                let Some(g) = font.outline(role, ch, size, scale, 0.) else {
                    continue;
                };
                let bounds = g.px_bounds();
                g.draw(|u, v, coverage| {
                    let px = (x + offset * scale + bounds.min.x + u as f32).round() as i32;
                    let py = y + bounds.min.y as i32 + v as i32;
                    if (0..640).contains(&px) && (0..128).contains(&py) {
                        let dst = &mut tex.rgba[(base + py as usize) * 2048 + px as usize];
                        let alpha = (coverage * 255.).round() as u8;
                        if alpha > dst[3] {
                            // Associate the key with coverage so filtered glyph
                            // edges arrive with the rest of the character.
                            let r = if typing {
                                (alpha as f32 * (key + 1).min(KEYS - 1) as f32 / KEYS as f32)
                                    .round() as u8
                            } else {
                                color.r
                            };
                            *dst = [r, color.g, color.b, alpha];
                        }
                    }
                });
            }
        };
        draw(
            false,
            &format!("{:02}", i + 1),
            54.,
            79,
            41.,
            50.,
            col::GOLD,
        );
        draw(false, &p.title, 144., 54, 53., 453., col::GOLD);
        draw(true, p.detail, 144., 105, 38., 448., col::BODY);
    }
}
#[test]
fn upgrade_motion_pins() {
    let mut src = vec![<Vertex as bytemuck::Zeroable>::zeroed(); 4];
    for (i, v) in src.iter_mut().enumerate() {
        v.pos = [(i % 2) as f32, (i / 2) as f32, 0.];
    }
    let parts = std::array::from_fn(|i| Callout {
        title: "COBALT CREST".into(),
        detail: "Raised top plate",
        point: src[3 - i].pos,
    });
    assert_eq!(attach(&src, |v| v, &parts), [3, 2, 1, 0]);
}

#[test]
fn upgrade_motion_typewriter() {
    let mut row = vec![[0u8; 4]; 2048];
    let chars = [('W', 0.), ('i', 37.), (' ', 44.), ('T', 55.)];
    pen_table(&mut row, &chars, 83., 80., 0.8);
    let at = |i: usize| {
        let [lo, hi, n, a] = row[PEN_X + i];
        assert_eq!((n, a), (4, 0));
        u16::from_le_bytes([lo, hi])
    };
    assert_eq!(
        [at(0), at(1), at(2), at(3), at(4), at(31)],
        [83, 113, 118, 127, 147, 147]
    );
    pen_table(&mut row, &chars, 410., 80., 1.);
    assert_eq!(row[PEN_X + 2], [198, 1, 4, 0]);
}
