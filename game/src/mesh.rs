//! Primitive meshes shared by every instanced object. Vertex = position(3) + normal(3).
use crate::math::*;
use crate::noise::hash;

pub const BOX: usize = 0;
pub const CYL: usize = 1;
pub const SPHERE: usize = 2;
pub const ROCK_A: usize = 3;
pub const ROCK_B: usize = 4;
pub const ROCK_C: usize = 5;
pub const CRYSTAL: usize = 6;
pub const CONE: usize = 7;
pub const MESH_COUNT: usize = 8;

#[derive(Default)]
pub struct Meshes {
    pub verts: Vec<f32>,
    pub indices: Vec<u32>,
    /// (first_index, index_count, base_vertex) per mesh
    pub ranges: Vec<u32>,
}

struct B<'a> {
    m: &'a mut Meshes,
    base: u32,
    first: u32,
}

impl<'a> B<'a> {
    fn begin(m: &'a mut Meshes) -> B<'a> {
        let base = (m.verts.len() / 6) as u32;
        let first = m.indices.len() as u32;
        B { m, base, first }
    }
    fn v(&mut self, p: V3, n: V3) -> u32 {
        self.m.verts.extend_from_slice(&[p.x, p.y, p.z, n.x, n.y, n.z]);
        (self.m.verts.len() / 6) as u32 - 1 - self.base
    }
    fn tri(&mut self, a: u32, b: u32, c: u32) {
        self.m.indices.extend_from_slice(&[a, b, c]);
    }
    /// Flat-shaded triangle (counter-clockwise seen from outside).
    fn flat(&mut self, a: V3, b: V3, c: V3) {
        let n = (b - a).cross(c - a).norm();
        let i = self.v(a, n);
        self.v(b, n);
        self.v(c, n);
        self.tri(i, i + 1, i + 2);
    }
    fn end(self) {
        let count = self.m.indices.len() as u32 - self.first;
        self.m.ranges.extend_from_slice(&[self.first, count, self.base]);
    }
}

fn build_box(m: &mut Meshes) {
    let mut b = B::begin(m);
    let faces: [(V3, V3, V3); 6] = [
        (v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)),
        (v3(-1.0, 0.0, 0.0), v3(0.0, 0.0, 1.0), v3(0.0, 1.0, 0.0)),
        (v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0), v3(1.0, 0.0, 0.0)),
        (v3(0.0, -1.0, 0.0), v3(1.0, 0.0, 0.0), v3(0.0, 0.0, 1.0)),
        (v3(0.0, 0.0, 1.0), v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)),
        (v3(0.0, 0.0, -1.0), v3(0.0, 1.0, 0.0), v3(1.0, 0.0, 0.0)),
    ];
    for (n, u, w) in faces {
        // u x w == n, so (−u−w, +u−w, +u+w, −u+w) winds counter-clockwise from outside
        let c = n * 0.5;
        let i = b.v(c - u * 0.5 - w * 0.5, n);
        b.v(c + u * 0.5 - w * 0.5, n);
        b.v(c + u * 0.5 + w * 0.5, n);
        b.v(c - u * 0.5 + w * 0.5, n);
        b.tri(i, i + 1, i + 2);
        b.tri(i, i + 2, i + 3);
    }
    b.end();
}

/// Y-axis cylinder / cone, radius 1 at the bottom, `top_r` at the top, y in [-0.5, 0.5].
fn build_cyl(m: &mut Meshes, top_r: f32) {
    let mut b = B::begin(m);
    const N: u32 = 18;
    let slope = (1.0 - top_r).atan2(1.0);
    let (ns, nc) = slope.sin_cos();
    for i in 0..=N {
        let a = i as f32 / N as f32 * TAU;
        let (s, c) = a.sin_cos();
        let n = v3(c * nc, ns, s * nc);
        b.v(v3(c, -0.5, s), n);
        b.v(v3(c * top_r, 0.5, s * top_r), n);
    }
    for i in 0..N {
        let k = i * 2;
        // bottom(i), top(i), bottom(i+1), top(i+1)
        b.tri(k, k + 1, k + 3);
        b.tri(k, k + 3, k + 2);
    }
    // caps
    let bc = b.v(v3(0.0, -0.5, 0.0), v3(0.0, -1.0, 0.0));
    let b0 = bc + 1;
    for i in 0..=N {
        let a = i as f32 / N as f32 * TAU;
        b.v(v3(a.cos(), -0.5, a.sin()), v3(0.0, -1.0, 0.0));
    }
    for i in 0..N {
        b.tri(bc, b0 + i, b0 + i + 1);
    }
    if top_r > 0.0 {
        let tc = b.v(v3(0.0, 0.5, 0.0), V3::UP);
        let t0 = tc + 1;
        for i in 0..=N {
            let a = i as f32 / N as f32 * TAU;
            b.v(v3(a.cos() * top_r, 0.5, a.sin() * top_r), V3::UP);
        }
        for i in 0..N {
            b.tri(tc, t0 + i + 1, t0 + i);
        }
    }
    b.end();
}

fn build_sphere(m: &mut Meshes) {
    let mut b = B::begin(m);
    const SEG: u32 = 20;
    const RING: u32 = 12;
    for r in 0..=RING {
        let phi = r as f32 / RING as f32 * PI;
        for s in 0..=SEG {
            let th = s as f32 / SEG as f32 * TAU;
            let p = v3(phi.sin() * th.cos(), phi.cos(), phi.sin() * th.sin());
            b.v(p, p);
        }
    }
    for r in 0..RING {
        for s in 0..SEG {
            let a = r * (SEG + 1) + s;
            let c = a + SEG + 1;
            b.tri(a, a + 1, c + 1);
            b.tri(a, c + 1, c);
        }
    }
    b.end();
}

fn icosa() -> (Vec<V3>, Vec<[usize; 3]>) {
    let t = (1.0 + 5.0f32.sqrt()) * 0.5;
    let p = [
        v3(-1.0, t, 0.0),
        v3(1.0, t, 0.0),
        v3(-1.0, -t, 0.0),
        v3(1.0, -t, 0.0),
        v3(0.0, -1.0, t),
        v3(0.0, 1.0, t),
        v3(0.0, -1.0, -t),
        v3(0.0, 1.0, -t),
        v3(t, 0.0, -1.0),
        v3(t, 0.0, 1.0),
        v3(-t, 0.0, -1.0),
        v3(-t, 0.0, 1.0),
    ];
    let f = [
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    (p.iter().map(|v| v.norm()).collect(), f.to_vec())
}

/// Faceted boulder: subdivided icosahedron pushed around by a hash of the vertex position.
fn build_rock(m: &mut Meshes, seed: u32) {
    let (p, f) = icosa();
    let warp = |v: V3| -> V3 {
        let v = v.norm();
        let q = |a: f32| (a * 7.0).round() as i32;
        let h = hash(q(v.x) * 31 + q(v.y), q(v.z), seed);
        let r = 0.72 + (h & 0xFFFF) as f32 / 65535.0 * 0.5;
        v3(v.x * r, v.y * r * 0.8, v.z * r)
    };
    let mut b = B::begin(m);
    for t in f {
        let (a, bb, c) = (p[t[0]], p[t[1]], p[t[2]]);
        let ab = (a + bb) * 0.5;
        let bc = (bb + c) * 0.5;
        let ca = (c + a) * 0.5;
        for (x, y, z) in [(a, ab, ca), (ab, bb, bc), (ca, bc, c), (ab, bc, ca)] {
            b.flat(warp(x), warp(y), warp(z));
        }
    }
    b.end();
}

fn build_crystal(m: &mut Meshes) {
    let mut b = B::begin(m);
    let top = v3(0.0, 1.0, 0.0);
    let bot = v3(0.0, -0.35, 0.0);
    for i in 0..6 {
        let a0 = i as f32 / 6.0 * TAU;
        let a1 = (i + 1) as f32 / 6.0 * TAU;
        let p0 = v3(a0.cos(), 0.0, a0.sin());
        let p1 = v3(a1.cos(), 0.0, a1.sin());
        let q0 = v3(p0.x * 0.85, 0.55, p0.z * 0.85);
        let q1 = v3(p1.x * 0.85, 0.55, p1.z * 0.85);
        b.flat(top, q1, q0);
        b.flat(q0, q1, p1);
        b.flat(q0, p1, p0);
        b.flat(bot, p0, p1);
    }
    b.end();
}

impl Meshes {
    pub fn build() -> Meshes {
        let mut m = Meshes::default();
        build_box(&mut m);
        build_cyl(&mut m, 1.0);
        build_sphere(&mut m);
        build_rock(&mut m, 11);
        build_rock(&mut m, 23);
        build_rock(&mut m, 37);
        build_crystal(&mut m);
        build_cyl(&mut m, 0.0);
        debug_assert_eq!(m.ranges.len(), MESH_COUNT * 3);
        m
    }
}
