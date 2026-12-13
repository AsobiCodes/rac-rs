//! Split the disc mesh at disconnected boundaries, including duplicated UV seams.
//! Each source triangle must stay on a single rigid transform.
use super::super::Pattern;
use super::*;
use std::collections::HashMap;

pub(in crate::viewer::reveal) struct Sections {
    owners: Vec<usize>,
    pivots: Vec<V>,
    primary: usize,
    pattern: Pattern,
}

fn components(points: &[V], faces: &[[u32; 3]], weld: bool) -> Vec<usize> {
    fn root(a: &mut [usize], mut i: usize) -> usize {
        while a[i] != i {
            a[i] = a[a[i]];
            i = a[i];
        }
        i
    }
    let mut a: Vec<_> = (0..points.len()).collect();
    if weld {
        let mut table = HashMap::new();
        for (i, p) in points.iter().enumerate() {
            let key = p.map(|x| (x * 10000.).round() as i32);
            a[i] = *table.entry(key).or_insert(i);
        }
    }
    for &tri in faces {
        let [i, j, k] = tri.map(|v| root(&mut a, v as usize));
        a[i] = j;
        a[k] = j;
    }
    (0..points.len()).map(|i| root(&mut a, i)).collect()
}

fn bounds(p: &[V], owners: &[usize]) -> Vec<(V, V, usize)> {
    let mut spans = vec![([f32::INFINITY; 3], [f32::NEG_INFINITY; 3], 0); p.len()];
    for (&group, pt) in owners.iter().zip(p) {
        let (lo, hi, n) = &mut spans[group];
        for i in 0..3 {
            lo[i] = lo[i].min(pt[i]);
            hi[i] = hi[i].max(pt[i]);
        }
        *n += 1;
    }
    spans
}
impl Sections {
    pub(in crate::viewer::reveal) fn new(
        src: &[Vertex],
        faces: &[[u32; 3]],
        centre: V,
        radius: f32,
        basis: fn(V) -> V,
        pattern: Pattern,
    ) -> Self {
        let points: Vec<_> = src.iter().map(|v| basis(v.pos)).collect();
        let scale = 0.415 / radius.max(0.001);
        let norm = |p| mul(sub(p, basis(centre)), scale);
        let mut islands = components(&points, faces, true);
        let spans = bounds(&points, &islands);
        // A welded shell such as a glove uses the original disconnected strips.
        // Assign whole strips to a small set of slabs. Never tear a triangle.
        if matches!(pattern, Pattern::Wrench) {
            // Held pose, in camera coordinates. Keep the hub, hand guard and
            // fasteners attached. Both cheeks travel on the same lateral axis.
            for g in &mut islands {
                let (lo, hi, _) = spans[*g];
                let [x, y, _] = norm(mul(add(lo, hi), 0.5));
                *g = if y > 0.14 && x.abs() > 0.065 {
                    1 + usize::from(x > 0.)
                } else {
                    0
                };
            }
        } else if spans.iter().any(|s| s.2 * 4 > points.len() * 3) {
            islands = components(&points, faces, false);
            let strip = bounds(&points, &islands);
            for g in &mut islands {
                let (lo, hi, _) = strip[*g];
                let [x, y, z] = norm(mul(add(lo, hi), 0.5));
                let slab = if x < -0.084 {
                    0
                } else if x < 0.064 {
                    1
                } else {
                    2
                };
                *g = (slab * 4 + 2 * usize::from(y > 0.) + usize::from(z > 0.))
                    .min(points.len() - 1);
            }
        }
        let spans = bounds(&points, &islands);
        let mut lookup = HashMap::new();
        let mut pivots = vec![];
        let mut primary = 0;
        let mut largest = 0;
        let owners = islands
            .iter()
            .map(|&g| {
                *lookup.entry(g).or_insert_with(|| {
                    let (lo, hi, n) = spans[g];
                    let i = pivots.len();
                    if n > largest {
                        largest = n;
                        primary = i;
                    }
                    pivots.push(norm(mul(add(lo, hi), 0.5)));
                    i
                })
            })
            .collect();
        if matches!(pattern, Pattern::Wrench) {
            primary = lookup.get(&0).copied().unwrap_or(usize::MAX);
        }
        eprintln!("upgrade parts: {} sections", pivots.len());
        Self {
            owners,
            pivots,
            primary,
            pattern,
        }
    }

    pub(super) fn poses(&self, t: f32) -> Vec<Pose> {
        self.pivots
            .iter()
            .enumerate()
            .map(|(i, &pivot)| {
                if i == self.primary || (matches!(self.pattern, Pattern::Wrench) && t >= 3.65) {
                    return Pose::new(|p| p);
                }
                let [x, y, z] = pivot;
                let grid = matches!(self.pattern, Pattern::Matrix);
                if grid && x > 0.226 {
                    // Three rows open out from their measured centroid. The centre
                    // moves last, then all nine return in reverse order.
                    let origin = [x, 0.130, 0.055];
                    let radial = sub(pivot, origin);
                    let ring = (radial[1].hypot(radial[2]) / 0.105).min(1.);
                    let phase = (1. - ring) * 0.20 + (y + z) * 0.28;
                    let travel =
                        ramp(t, 0.58 + phase, 1.29 + phase) - ramp(t, 2.24 - phase, 2.68 - phase);
                    let turn = ramp(t, 1.23, 1.97) - ramp(t, 1.99, 2.62);
                    let mut centre = add(origin, rx(mul(radial, 1. + 0.66 * travel), 1.57 * turn));
                    centre[0] += travel * (0.133 - 0.058 * ring) + 0.009 * hit(t, 2.68 - phase);
                    return Pose::new(|p| add(centre, rx(sub(p, pivot), -turn * 3.14)));
                }
                let side = if z > 0. { 1. } else { -1. };
                let phase = (x + 0.38) * 0.50 + z.abs() * 0.43;
                let open = ramp(t, 0.46 + phase, 1.12 + phase) - ramp(t, 2.37 + phase, 3.0 + phase);
                let twist =
                    ramp(t, 1.02 + phase, 1.84 + phase) - ramp(t, 1.94 + phase, 2.77 + phase);
                let length = (x * x + y * y + z * z).sqrt().max(0.09);
                let dir = mul(pivot, 1. / length);
                let (offset, roll, tilt) = match self.pattern {
                    Pattern::Wrench => {
                        let slide = ramp(t, 0.54, 1.22) - ramp(t, 2.38, 2.97);
                        let seat = ramp(t, 1.27, 1.55) - ramp(t, 2.1, 2.35);
                        return Pose::new(|p| {
                            add(
                                p,
                                [
                                    x.signum()
                                        * (0.058 * slide - 0.012 * seat + 0.004 * hit(t, 2.97)),
                                    0.,
                                    0.,
                                ],
                            )
                        });
                    }
                    Pattern::Matrix => {
                        if y < 0. {
                            ([0., -0.048 * open, 0.], 0., -0.11 * twist)
                        } else if x < -0.19 {
                            (
                                [-0.093 * open, 0.042 * open * y.signum(), 0.],
                                0.,
                                0.17 * twist,
                            )
                        } else {
                            (
                                [0.026 * twist, 0.025 * open, side * 0.071 * open],
                                side * 0.51 * twist,
                                0.,
                            )
                        }
                    }
                    Pattern::Shell => (
                        mul(dir, 0.068 * open),
                        side * 0.24 * twist,
                        dir[0] * 0.26 * twist,
                    ),
                    Pattern::Fan => (
                        [0.025 * open, dir[1] * 0.092 * open, side * 0.058 * open],
                        side * 0.71 * twist,
                        dir[1] * 0.41 * twist,
                    ),
                    Pattern::Axial => (
                        [
                            dir[0] * 0.112 * open,
                            dir[1] * 0.06 * open,
                            dir[2] * 0.062 * open,
                        ],
                        dir[0] * 1.57 * twist,
                        0.14 * twist * dir[1],
                    ),
                };
                let at = add(add(pivot, offset), mul(dir, 0.007 * hit(t, 3. + phase)));
                Pose::new(|p| add(at, rz(rx(sub(p, pivot), roll), tilt)))
            })
            .collect()
    }
    pub(super) fn owner(&self, i: usize) -> usize {
        self.owners[i]
    }
}

#[test]
fn upgrade_motion_sections() {
    let mut src = vec![<Vertex as bytemuck::Zeroable>::zeroed(); 12];
    for (i, v) in src.iter_mut().enumerate() {
        v.pos = [(i / 3) as f32 * 0.23, i as f32 * 0.02, 0.05];
    }
    let faces = [[0, 1, 2], [3, 4, 5], [6, 7, 8], [9, 10, 11]];
    for pattern in [
        Pattern::Shell,
        Pattern::Fan,
        Pattern::Matrix,
        Pattern::Axial,
    ] {
        let sections = Sections::new(&src, &faces, [0.; 3], 1., |p| p, pattern);
        assert_eq!(sections.pivots.len(), 4);
        for f in faces {
            let [a, b, c] = f.map(|i| sections.owner(i as usize));
            assert!(a == b && b == c);
        }
        for pose in sections.poses(4.5) {
            for d in sub(pose.point([0.2; 3]), [0.2; 3]) {
                assert!(d.abs() < 0.00001);
            }
        }
    }
}

#[test]
fn upgrade_motion_wrench() {
    let mut src = vec![<Vertex as bytemuck::Zeroable>::zeroed(); 12];
    for (tri, pt) in src.chunks_mut(3).zip([
        [0., -0.3, 0.],
        [0.12, -0.2, 0.],
        [-0.14, 0.25, 0.],
        [0.14, 0.25, 0.],
    ]) {
        for v in tri {
            v.pos = pt;
        }
    }
    let sections = Sections::new(
        &src,
        &[[0, 1, 2], [3, 4, 5], [6, 7, 8], [9, 10, 11]],
        [0.; 3],
        0.415,
        |p| p,
        Pattern::Wrench,
    );
    assert_eq!(sections.owner(0), sections.owner(3));
    let poses = sections.poses(1.7);
    for (i, d) in [(0, 0.), (3, 0.), (6, -0.046), (9, 0.046)] {
        assert!((poses[sections.owner(i)].point([0.; 3])[0] - d).abs() < 0.00001);
        assert_eq!(
            sections.poses(4.5)[sections.owner(i)].point([0.; 3]),
            [0.; 3]
        );
    }
}
