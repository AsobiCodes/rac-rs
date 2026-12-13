//! The fitted shell and original mesh sections use the same camera and clock.
pub(super) mod segments;
use super::{ease, Vertex};
use std::f32::consts::{FRAC_PI_4, TAU};

type V = [f32; 3];
fn add(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] + b[i])
}
fn sub(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}
fn mul(a: V, k: f32) -> V {
    a.map(|x| x * k)
}
fn rx([x, y, z]: V, a: f32) -> V {
    let (s, c) = a.sin_cos();
    [x, c * y - s * z, s * y + c * z]
}
fn rz([x, y, z]: V, a: f32) -> V {
    let (s, c) = a.sin_cos();
    [x * c - y * s, x * s + y * c, z]
}
fn ramp(t: f32, a: f32, b: f32) -> f32 {
    ease((t - a) / (b - a))
}
fn hit(t: f32, a: f32) -> f32 {
    let x = (t - a).max(0.);
    (x * 54.).sin() * (-x * 16.).exp()
}

#[derive(Clone, Copy)]
struct Pose {
    at: V,
    x: V,
    y: V,
    z: V,
}
impl Pose {
    fn new(f: impl Fn(V) -> V) -> Self {
        let at = f([0.; 3]);
        let col = |v| sub(f(v), at);
        Self {
            at,
            x: col([1., 0., 0.]),
            y: col([0., 1., 0.]),
            z: col([0., 0., 1.]),
        }
    }
    fn vector(&self, [x, y, z]: V) -> V {
        add(add(mul(self.x, x), mul(self.y, y)), mul(self.z, z))
    }
    fn point(&self, p: V) -> V {
        add(self.at, self.vector(p))
    }
}

// Each motion is defined in its own local frame and evaluated once per part.
fn joint(mut p: V, g: u8, t: f32) -> V {
    let k = g % 10;
    let u = t - ((k as i32 - 4).abs() as f32) * 0.041;
    let swing = ramp(u, 0.54, 1.31) - ramp(u, 2.52, 3.04);
    let crank = ramp(t, 1.04, 2.41);
    let pull = ramp(t, 0.82, 1.68) - ramp(t, 2.22, 2.66);
    let snap = hit(t, 3.48);
    match g {
        1 => {
            p = rx(p, -TAU * crank);
            p[0] += 2.1 * (1. - ramp(t, 0.10, 0.39));
        }
        2 | 3 => {
            let drive = if g == 2 { 1. } else { -1.5 };
            p = rx(p, drive * TAU * (crank + 0.12 * pull));
            p[0] += 0.165 * pull + 0.012 * hit(t, 2.66) + 0.065 * (1. - ramp(t, 3.25, 3.48))
                - 0.021 * snap
                + 2.45 * (1. - ramp(t, 0.20, 0.69));
        }
        10..=37 => {
            let a = k as f32 * FRAC_PI_4;
            let turn = FRAC_PI_4 * 2. * crank;
            p = rx(p, -a);
            let close = ramp(u, 2.82, 3.28);
            let open = ramp(u, 0.34, 0.83) - close;
            let (pivot, angle, dx, dy) = match g / 10 {
                2 => (
                    [0.395, 0.179, 0.],
                    0.66 * swing,
                    -0.061 * open,
                    0.046 * open,
                ),
                3 => (
                    [0.652, 0.181, 0.],
                    -0.83 * (ramp(u, 0.86, 1.44) - ramp(u, 2.13, 2.63)),
                    0.089 * open + 0.09 * pull,
                    0.059 * open,
                ),
                _ => ([0.; 3], 0., 0.045 * pull, 0.028 * open),
            };
            p = add(rz(sub(p, pivot), angle), pivot);
            p[0] += dx;
            p[1] += dy - 0.009 * hit(u, 3.28);
            let inlay = 1. - ramp(u, 0.22, 0.59);
            p[1] -= 0.11 * inlay;
            p[0] -= 0.095 * inlay;
            p = rx(p, a + turn);
        }
        40..=43 => {
            let side = if g % 2 == 0 { -1. } else { 1. };
            let dial = g >= 42;
            let pivot = [0.262, 0.006, 0.];
            let stage = ramp(t, 0.70, 1.39) - ramp(t, 2.28, 2.84);
            let lock = ramp(t, 2.75, if dial { 3.48 } else { 3.11 });
            let spin = if dial {
                TAU * side * ramp(t, 1.46, 3.42)
            } else {
                0.
            };
            p = add(rz(sub(p, pivot), spin + 0.21 * stage), pivot);
            p[0] -= 0.078 * stage;
            p[2] += side
                * (0.059 * stage
                    + if dial {
                        0.072 * (1. - lock) - 0.02 * snap
                    } else {
                        0.028 * (1. - lock)
                    });
            p[2] *= ramp(t, 0.65, 1.23);
        }
        44 => p[1] -= 0.094 * (ramp(t, 0.56, 1.32) - ramp(t, 2.12, 2.49)),
        45 => p[1] += 0.089 * (ramp(t, 0.82, 1.33) - ramp(t, 2.44, 2.83)),
        _ => {}
    }
    p
}

pub(super) struct Camera {
    view: Pose,
    zoom: f32,
    lift: f32,
    aspect: f32,
    t: f32,
}
impl Camera {
    pub fn new(t: f32, aspect: f32, mounted: bool, matrix: bool) -> Self {
        let start = ramp(t, 0., 0.47);
        let push = ramp(t, 0.45, 1.95);
        let sweep = ramp(t, 1.45, 3.39);
        let land = ramp(t, 3.12, 3.72);
        let drift = ramp(t, 3.59, 5.83);
        let out = ramp(t, 5.46, 5.85);
        let shock = hit(t, 3.48) + 0.42 * hit(t, 2.66);
        let yaw = -0.91 + 0.70 * start - 1.21 * push + 1.50 * sweep - 0.35 * land - 0.29 * drift
            + 0.49 * out;
        let pitch = 0.30 - 0.18 * push - 0.34 * sweep + 0.38 * land + 0.06 * drift;
        let roll = -0.24 + 0.33 * start + 0.31 * push - 0.50 * sweep
            + 0.24 * land
            + 0.04 * drift
            + 0.014 * shock;
        let focus = if mounted {
            [
                0.288 + 0.253 * push - 0.349 * sweep + 0.103 * land,
                -0.037 + 0.037 * push - 0.051 * land,
                0.,
            ]
        } else if matrix {
            let focus = push - ramp(t, 2.1, 3.54);
            [0.193 * focus, 0.102 * focus, 0.051 * focus]
        } else {
            [0.; 3]
        };
        let view = Pose::new(|p| {
            let [x, y, z] = sub(p, focus);
            let (s, c) = yaw.sin_cos();
            rz(rx([x * c - z * s, y, x * s + z * c], -pitch), roll)
        });
        let zoom = if mounted {
            1.91 + 0.54 * push + 0.61 * sweep - 1.49 * land + 0.068 * drift
        } else {
            2.17 + (if matrix { 0.64 } else { 0.20 }) * (push - sweep) - 0.22 * land + 0.06 * drift
        };
        let zoom =
            zoom * (0.57 + 0.43 * start - 0.49 * out + 0.036 * shock) * (aspect / 1.26).min(1.0);
        // Leave the outside columns clear during inspection, including 4:3.
        let inspect = ramp(t, 0.12, 0.57) - ramp(t, 3.32, 3.77);
        let room = if mounted { 0.73 - 0.16 * sweep } else { 0.87 };
        let zoom = zoom * (1. - inspect * (1. - room * (aspect / 1.76).min(1.)));
        Self {
            view,
            zoom,
            lift: 0.135 * land + 0.015 * shock + 0.009 * (t * 3.).sin(),
            aspect,
            t,
        }
    }
    pub(super) fn shell_pins(&self) -> [[f32; 2]; 4] {
        let t = self.t;
        // The circular trim is rotationally symmetric. Follow its carriage
        // and keep the pointer on its upper rim as it spins.
        let x = joint([0.673, 0., 0.], 2, t)[0];
        let fin = rx([0.643, 0.207, 0.], 3. * FRAC_PI_4);
        [
            joint([0.102, 0.281, -0.064], 45, t),
            [x, 0.094, 0.087],
            joint([0.262, 0.006, -0.216], 42, t),
            joint(fin, 33, t),
        ]
        .map(|p| {
            let mut v = <Vertex as bytemuck::Zeroable>::zeroed();
            self.apply(&mut v, p, [0.; 3], 0.);
            [v.pos[0] * self.aspect, v.pos[1]]
        })
    }
    fn apply(&self, v: &mut Vertex, p: V, n: V, mat: f32) {
        let [x, y, z] = self.view.point(p);
        let f = self.zoom / (1. + 0.46 * z).max(0.46);
        v.pos = [x * f / self.aspect, y * f + self.lift, 0.5 + z * 0.39];
        v.colour = [p[0], p[1], p[2], 1.];
        v.normal = self.view.vector(n);
        v.light = [self.t, self.aspect, mat, 0.];
    }
    pub fn model(
        &self,
        src: &[Vertex],
        centre: V,
        radius: f32,
        basis: fn(V) -> V,
        mount: Option<V>,
        sections: Option<&segments::Sections>,
    ) -> Vec<Vertex> {
        let joints = sections.map(|s| (s, s.poses(self.t)));
        let mut result: Vec<Vertex> = src
            .iter()
            .enumerate()
            .map(|(i, &original)| {
                let mut v = original;
                let p = if let Some(origin) = mount {
                    sub(basis(v.pos), origin)
                } else {
                    mul(basis(sub(v.pos, centre)), 0.415 / radius.max(0.001))
                };
                let n = basis(v.normal);
                if let Some((s, poses)) = &joints {
                    let pose = &poses[s.owner(i)];
                    self.apply(&mut v, pose.point(p), pose.vector(n), 0.);
                } else {
                    self.apply(&mut v, p, n, 0.);
                }
                v
            })
            .collect();
        if mount.is_none() && self.t > 3.32 {
            self.frame_item(&mut result);
        }
        result
    }

    // After the sections lock, fit the projected silhouette between the captions.
    fn frame_item(&self, verts: &mut [Vertex]) {
        let mut lo = [f32::INFINITY; 2];
        let mut hi = [f32::NEG_INFINITY; 2];
        for v in verts.iter() {
            for j in 0..2 {
                lo[j] = lo[j].min(v.pos[j]);
                hi[j] = hi[j].max(v.pos[j]);
            }
        }
        let exit = ramp(self.t, 5.46, 5.85);
        let width = (1.74 / self.aspect).min(1.48);
        let scale = (width / (hi[0] - lo[0]).max(0.01)).min(1.10 / (hi[1] - lo[1]).max(0.01))
            * (1. - 0.49 * exit);
        let weight = ramp(self.t, 3.32, 3.84);
        for v in verts {
            for j in 0..2 {
                let centre = (lo[j] + hi[j]) * 0.5;
                let target = (v.pos[j] - centre) * scale + if j == 1 { self.lift } else { 0. };
                v.pos[j] += (target - v.pos[j]) * weight;
            }
        }
    }
}

struct Part {
    p: V,
    n: V,
    group: u8,
    mat: u8,
}
pub(super) struct Rig {
    parts: Vec<Part>,
    vertices: Vec<Vertex>,
    vb: wgpu::Buffer,
    ib: wgpu::Buffer,
    count: u32,
}
fn decode(data: &[u8]) -> (Vec<Part>, Vec<u32>) {
    let u32_at = |b: &[u8]| u32::from_le_bytes(b[..4].try_into().unwrap());
    let n = u32_at(data) as usize;
    let (verts, indices) = data[8..].split_at(n * 20);
    assert_eq!(indices.len(), u32_at(&data[4..]) as usize * 4);
    let parts = verts
        .chunks_exact(20)
        .map(|p| {
            let pos = std::array::from_fn(|i| f32::from_bits(u32_at(&p[i * 4..])));
            let normal = std::array::from_fn(|i| {
                i16::from_le_bytes([p[12 + 2 * i], p[13 + 2 * i]]) as f32 / 32767.
            });
            Part {
                p: pos,
                n: normal,
                group: p[18],
                mat: p[19],
            }
        })
        .collect();
    (parts, indices.chunks_exact(4).map(u32_at).collect())
}
impl Rig {
    pub fn new(gpu: &super::Gpu, bytes: &[u8]) -> Self {
        let (parts, ix) = decode(bytes);
        let vertices = vec![<Vertex as bytemuck::Zeroable>::zeroed(); parts.len()];
        let buffer =
            |data, usage| super::super::targets::buffer(&gpu.device, "assembly", data, usage);
        let vb = buffer(bytemuck::cast_slice(&vertices), wgpu::BufferUsages::VERTEX);
        let ib = buffer(bytemuck::cast_slice(&ix), wgpu::BufferUsages::INDEX);
        gpu.queue.write_buffer(&ib, 0, bytemuck::cast_slice(&ix));
        Self {
            parts,
            vertices,
            vb,
            ib,
            count: ix.len() as u32,
        }
    }
    pub fn draw(&mut self, gpu: &super::Gpu, pass: &mut wgpu::RenderPass<'_>, cam: &Camera) {
        let poses: [Pose; 46] = std::array::from_fn(|i| Pose::new(|p| joint(p, i as u8, cam.t)));
        for (part, v) in self.parts.iter().zip(&mut self.vertices) {
            let pose = &poses[part.group as usize];
            cam.apply(
                v,
                pose.point(part.p),
                pose.vector(part.n),
                1. + part.mat as f32,
            );
        }
        gpu.queue
            .write_buffer(&self.vb, 0, bytemuck::cast_slice(&self.vertices));
        pass.set_vertex_buffer(0, self.vb.slice(..));
        pass.set_index_buffer(self.ib.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..self.count, 0, 0..1);
    }
}
#[test]
fn upgrade_motion() {
    for step in 0..352 {
        let t = step as f32 / 60.;
        {
            for g in 10..38 {
                let p = Pose::new(|v| joint(v, g, t));
                for v in [p.x, p.y, p.z] {
                    assert!((v.iter().map(|x| x * x).sum::<f32>() - 1.).abs() < 0.00001);
                }
            }
        }
    }
}

#[test]
fn upgrade_motion_fit() {
    for aspect in [1.33, 1.77, 2.38] {
        let c = Camera::new(4.4, aspect, false, false);
        for bounds in [[0.35, 0.79], [0.68, 0.20]] {
            let mut verts = [<Vertex as bytemuck::Zeroable>::zeroed(); 2];
            verts[0].pos = [-bounds[0], -bounds[1], 0.5];
            verts[1].pos = [bounds[0], bounds[1], 0.5];
            c.frame_item(&mut verts);
            for v in verts {
                assert!(v.pos[0].abs() < 0.8);
                assert!((-0.45..0.74).contains(&v.pos[1]));
            }
        }
    }
}
