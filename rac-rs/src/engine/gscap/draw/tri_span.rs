//! [RV3b-F2] `View::tri` row early-out for the CPU capture (gscap_gpu=off): a row stops at the first pixel past the drawn span
//! whose remaining pixels the f32 inside test is PROVEN to reject (exact f64 edge values with a margin over the f32 rounding), so
//! the same pixels are drawn as by the full bounding-box scan (was: every pixel of the box, also for long thin slivers).

/// The f32 inside test of `View::tri` (the barycentric weights, or None for a pixel outside).
/// w0 = n0 / area is negative exactly when n0 is nonzero with the sign opposite to the area's (no underflow: the numerators are
/// multiples of 2^-8 or zero), so the outside pixels skip the division.
#[inline(always)]
pub(super) fn bary(p: &[(f32, f32); 3], area: f32, neg: bool, fx: f32, fy: f32) -> Option<(f32, f32, f32)> {
    let n0 = (p[1].0 - fx) * (p[2].1 - fy) - (p[2].0 - fx) * (p[1].1 - fy);
    if n0 != 0.0 && n0.is_sign_negative() != neg {
        return None;
    }
    let n1 = (p[2].0 - fx) * (p[0].1 - fy) - (p[0].0 - fx) * (p[2].1 - fy);
    if n1 != 0.0 && n1.is_sign_negative() != neg {
        return None;
    }
    let w0 = n0 / area;
    let w1 = n1 / area;
    let w2 = 1.0 - w0 - w1;
    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
        return None;
    }
    Some((w0, w1, w2))
}

/// Exact edge values of one triangle (f64: the corners are multiples of 1/16 under 2^14, so every product and difference is exact).
pub(super) struct Edges {
    p: [(f64, f64); 3],
    /// Exact doubled signed area.
    a: f64,
    /// Sign of the area (+1 / -1): edge values times it are >= 0 inside.
    s: f64,
    /// Last x of the rows (the box's right end).
    xe: f64,
    /// The bounds the proof needs hold (else no early-out: the full scan as before).
    on: bool,
}

/// Bound of the f32 error of `bary`'s n0 / n1 (and of the area) for corners and pixels under 2^14 in size: each product < 2^28
/// rounds by <= 8, the difference < 2^29 by <= 16, so <= 32 in all; used with an 8x headroom.
const M01: f64 = 256.0;

impl Edges {
    /// `box_` = (minx, maxx, miny, maxy) of the scan.
    pub(super) fn new(p: &[(f32, f32); 3], box_: (i32, i32, i32, i32)) -> Self {
        let p = p.map(|q| (q.0 as f64, q.1 as f64));
        let a = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
        let grid = |v: f64| v.abs() <= 8192.0 && (v * 16.0).fract() == 0.0;
        let small = |v: i32| v.abs() <= 4096;
        let on = a.abs() > 4.0 * M01
            && p.iter().all(|q| grid(q.0) && grid(q.1))
            && small(box_.0)
            && small(box_.1)
            && small(box_.2)
            && small(box_.3);
        Edges { p, a, s: if a < 0.0 { -1.0 } else { 1.0 }, xe: box_.1 as f64, on }
    }

    /// Edge values (oriented: >= 0 inside) at pixel (x, y): N0 (corners 1, 2), N1 (2, 0), N2 (0, 1); N0 + N1 + N2 = |area|.
    #[inline]
    fn n(&self, x: f64, y: f64) -> [f64; 3] {
        let p = &self.p;
        let e = |a: (f64, f64), b: (f64, f64)| ((a.0 - x) * (b.1 - y) - (b.0 - x) * (a.1 - y)) * self.s;
        [e(p[1], p[2]), e(p[2], p[0]), e(p[0], p[1])]
    }

    /// Does `bary` reject pixel x of row y for sure (one edge beyond its margin)? Edges 0 / 1: their f32 sign test; edge 2: the
    /// f32 w2 = 1 - w0 - w1 < 0 (margin over the n0 / n1 / area errors and the division / subtraction rounding of w).
    #[inline]
    fn out(&self, n: [f64; 3]) -> [bool; 3] {
        let m2 = 2.0 * M01 + (self.a.abs() + n[0].abs() + n[1].abs()) / 65536.0;
        [n[0] < -M01, n[1] < -M01, n[2] < -m2]
    }

    /// May the row y stop at pixel x (the f32 test rejects x and every pixel after it up to the box's right end)? The test
    /// `-N - margin > 0` is concave in x per edge (linear minus convex), so holding at x and at the right end it holds between.
    pub(super) fn gone(&self, x: i32, y: i32) -> bool {
        if !self.on {
            return false;
        }
        let (fx, fy) = (x as f64, y as f64);
        let (a, b) = (self.out(self.n(fx, fy)), self.out(self.n(self.xe, fy)));
        (a[0] && b[0]) || (a[1] && b[1]) || (a[2] && b[2])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pixels of one row by the full scan and by the early-out scan, as `View::tri` walks them.
    fn rows(p: &[(f32, f32); 3], box_: (i32, i32, i32, i32)) -> (Vec<(i32, i32)>, Vec<(i32, i32)>, u64, u64) {
        let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
        let (mut full, mut fast, mut nf, mut nq) = (Vec::new(), Vec::new(), 0, 0);
        if area == 0.0 {
            return (full, fast, 0, 0);
        }
        let ed = Edges::new(p, box_);
        let neg = area < 0.0;
        for y in box_.2..=box_.3 {
            let fy = y as f32;
            for x in box_.0..=box_.1 {
                nf += 1;
                if bary(p, area, neg, x as f32, fy).is_some() {
                    full.push((x, y));
                }
            }
            let mut seen = false;
            for x in box_.0..=box_.1 {
                nq += 1;
                if bary(p, area, neg, x as f32, fy).is_none() {
                    if seen && ed.gone(x, y) {
                        break;
                    }
                    continue;
                }
                seen = true;
                fast.push((x, y));
            }
        }
        (full, fast, nf, nq)
    }

    fn bbox(p: &[(f32, f32); 3], sc: [i32; 4]) -> (i32, i32, i32, i32) {
        let minx = p.iter().map(|q| q.0).fold(f32::MAX, f32::min).ceil().max(sc[0] as f32) as i32;
        let maxx = p.iter().map(|q| q.0).fold(f32::MIN, f32::max).floor().min(sc[1] as f32) as i32;
        let miny = p.iter().map(|q| q.1).fold(f32::MAX, f32::min).ceil().max(sc[2] as f32) as i32;
        let maxy = p.iter().map(|q| q.1).fold(f32::MIN, f32::max).floor().min(sc[3] as f32) as i32;
        (minx, maxx, miny, maxy)
    }

    /// The vertices as `View::tri` makes them: 12.4 fixed point minus the GS offset.
    fn tri_pts(v: [(u16, u16); 3], of: (f32, f32)) -> [(f32, f32); 3] {
        v.map(|(x, y)| (x as f32 / 16.0 - of.0, y as f32 / 16.0 - of.1))
    }

    #[test]
    fn early_out_draws_the_same_pixels_on_random_triangles() {
        let mut r = 0x9e37_79b9_7f4a_7c15u64;
        let mut rnd = |n: u32| {
            r ^= r << 13;
            r ^= r >> 7;
            r ^= r << 17;
            (r % n as u64) as u32
        };
        let (mut nf, mut nq, mut px) = (0u64, 0u64, 0usize);
        for i in 0..3000 {
            let of = (2048.0 - 320.0, 2048.0 - 224.0);
            let sc = [0, 639, 0, 447];
            let base = (32768 - 640 * 8 + rnd(640 * 16) as i32, 32768 - 448 * 8 + rnd(448 * 16) as i32);
            // Big triangles, long thin slivers (one corner near another's line) and tiny ones.
            let span = [16 * 700, 16 * 64, 16 * 4][i % 3] as i32;
            let mut v = [(0u16, 0u16); 3];
            for k in 0..3 {
                let (dx, dy) = (rnd(2 * span as u32) as i32 - span, rnd(2 * span as u32) as i32 - span);
                v[k] = ((base.0 + dx).clamp(0, 65535) as u16, (base.1 + dy).clamp(0, 65535) as u16);
            }
            if i % 5 == 0 {
                // Sliver: the third corner on the first two corners' line, nudged by a few 1/16 px.
                let t = rnd(1000) as f32 / 1000.0;
                let lerp = |a: u16, b: u16| (a as f32 + (b as f32 - a as f32) * t) as i32;
                v[2] = ((lerp(v[0].0, v[1].0) + rnd(9) as i32 - 4).clamp(0, 65535) as u16, (lerp(v[0].1, v[1].1) + rnd(9) as i32 - 4).clamp(0, 65535) as u16);
            }
            let p = tri_pts(v, of);
            let b = bbox(&p, sc);
            if b.0 > b.1 || b.2 > b.3 {
                continue;
            }
            let (full, fast, f, q) = rows(&p, b);
            assert_eq!(full, fast, "triangle {i} {v:?}");
            (nf, nq, px) = (nf + f, nq + q, px + full.len());
        }
        assert!(px > 100_000, "the cases draw pixels ({px})");
        assert!(nq * 10 < nf * 8, "the early-out skips pixels ({nq} of {nf})");
    }

    #[test]
    fn rows_on_an_edge_line_are_never_cut_short() {
        // A horizontal edge exactly on a pixel row and a 45-degree sliver: the rounding band of the f32 test lies on the row.
        for p in [[(10.0, 20.0), (600.0, 20.0), (300.0, 300.0)], [(0.0, 0.0), (400.0, 400.0), (400.0625, 400.0)], [(5.5, 7.25), (630.0, 440.0), (630.0625, 439.9375)]] {
            let b = bbox(&p, [0, 639, 0, 447]);
            let (full, fast, _, _) = rows(&p, b);
            assert_eq!(full, fast);
        }
    }

    #[test]
    fn edge_values_sum_to_the_area() {
        let e = Edges::new(&[(3.0, 4.0), (500.5, 10.0), (100.0, 300.25)], (0, 600, 0, 400));
        assert!(e.on);
        let n = e.n(37.0, 91.0);
        assert_eq!(n[0] + n[1] + n[2], e.a.abs());
    }
}
