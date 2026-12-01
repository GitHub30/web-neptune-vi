//! Streaming terrain: a toroidal window of fixed-size chunks around the camera.
use crate::math::*;
use crate::mesh::*;
use crate::noise::*;
use crate::world::*;

/// Cells per chunk side.
pub const CN: usize = 32;
/// Cell size in metres.
pub const CS: f32 = GRID;
pub const CHUNK: f32 = CN as f32 * CS;
/// Chunk radius of the loaded window.
pub const CR: i32 = 7;
pub const CW: i32 = CR * 2 + 1;
pub const SLOTS: usize = (CW * CW) as usize;
pub const VERTS: usize = (CN + 1) * (CN + 1);
/// u32 words per terrain vertex: pos(3 f32) normal(3 f32) rgba8.
pub const VWORDS: usize = 7;

#[derive(Clone, Copy)]
pub struct Prop {
    pub mesh: usize,
    pub pos: V3,
    pub scale: V3,
    pub yaw: f32,
    pub color: [f32; 3],
    /// 0 for scenery, otherwise the crystal id.
    pub crystal: u32,
    pub col_r: f32,
    pub col_top: f32,
}

pub struct Slot {
    pub cx: i32,
    pub cz: i32,
    pub valid: bool,
    pub ready: bool,
    pub ymin: f32,
    pub ymax: f32,
    pub props: Vec<Prop>,
}

pub struct Chunks {
    pub slots: Vec<Slot>,
    pub scratch: Vec<u32>,
    pub grid_indices: Vec<u32>,
    pub center: Option<(i32, i32)>,
}

pub fn chunk_of(x: f32, z: f32) -> (i32, i32) {
    ((x / CHUNK).floor() as i32, (z / CHUNK).floor() as i32)
}

pub fn slot_index(cx: i32, cz: i32) -> usize {
    (cx.rem_euclid(CW) + cz.rem_euclid(CW) * CW) as usize
}

fn pack(c: V3) -> u32 {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    q(c.x) | (q(c.y) << 8) | (q(c.z) << 16) | 0xFF00_0000
}

pub fn terrain_color(w: &World, x: f32, z: f32, h: f32, n: V3) -> V3 {
    let s = w.seed;
    let biome = fbm(x / 520.0, z / 520.0, 3, s.wrapping_add(40));
    let patch = fbm(x / 60.0, z / 60.0, 3, s.wrapping_add(41));
    let regolith = v3(0.33, 0.35, 0.40);
    let tholin = v3(0.46, 0.29, 0.22);
    let dark = v3(0.15, 0.16, 0.20);
    let ice = v3(0.70, 0.80, 0.90);
    let mut c = regolith.lerp(tholin, smoothstep(0.02, 0.32, biome + patch * 0.25));
    c = c.lerp(dark, smoothstep(0.1, 0.5, -biome + patch * 0.3) * 0.8);
    // exposed ice on steep faces and high ground
    let steep = smoothstep(0.80, 0.55, n.y);
    let high = smoothstep(45.0, 95.0, h + patch * 20.0);
    c = c.lerp(ice, (steep * 0.75 + high * 0.8).min(1.0));
    c = c * (0.85 + 0.5 * patch);
    let (t, _) = w.site_blend(x, z);
    c.lerp(v3(0.30, 0.31, 0.34), t * 0.85)
}

impl Chunks {
    pub fn new() -> Chunks {
        let mut slots = Vec::with_capacity(SLOTS);
        for _ in 0..SLOTS {
            slots.push(Slot {
                cx: 0,
                cz: 0,
                valid: false,
                ready: false,
                ymin: 0.0,
                ymax: 0.0,
                props: Vec::new(),
            });
        }
        let mut grid_indices = Vec::with_capacity(CN * CN * 6);
        let w = (CN + 1) as u32;
        for z in 0..CN as u32 {
            for x in 0..CN as u32 {
                let a = z * w + x;
                let b = a + 1;
                let c = a + w;
                let d = c + 1;
                // +Y facing, counter-clockwise seen from above (x right, z toward viewer)
                grid_indices.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }
        Chunks {
            slots,
            scratch: vec![0; VERTS * VWORDS],
            grid_indices,
            center: None,
        }
    }

    pub fn in_window(&self, cx: i32, cz: i32) -> bool {
        match self.center {
            Some((ox, oz)) => cx.abs_diff(ox) <= CR as u32 && cz.abs_diff(oz) <= CR as u32,
            None => false,
        }
    }

    /// Re-target the window. Slots whose coordinate changed are invalidated.
    pub fn recenter(&mut self, x: f32, z: f32) {
        let c = chunk_of(x, z);
        if Some(c) == self.center {
            return;
        }
        self.center = Some(c);
        for dz in -CR..=CR {
            for dx in -CR..=CR {
                let (cx, cz) = (c.0 + dx, c.1 + dz);
                let s = &mut self.slots[slot_index(cx, cz)];
                if !s.valid || s.cx != cx || s.cz != cz {
                    s.cx = cx;
                    s.cz = cz;
                    s.valid = true;
                    s.ready = false;
                    s.props.clear();
                }
            }
        }
    }

    pub fn slot(&self, cx: i32, cz: i32) -> Option<&Slot> {
        if !self.in_window(cx, cz) {
            return None;
        }
        let s = &self.slots[slot_index(cx, cz)];
        (s.valid && s.ready && s.cx == cx && s.cz == cz).then_some(s)
    }

    pub fn counts(&self) -> (u32, u32) {
        let ready = self.slots.iter().filter(|s| s.valid && s.ready).count();
        (ready as u32, SLOTS as u32)
    }

    /// Build the pending chunk nearest to the window centre into `scratch`.
    /// Returns its slot index, or -1 when nothing is pending.
    pub fn gen_next(&mut self, w: &World) -> i32 {
        let Some(center) = self.center else { return -1 };
        let mut best: Option<(usize, i32)> = None;
        for (i, s) in self.slots.iter().enumerate() {
            if s.valid && !s.ready {
                // valid slots are always inside the window, so these differences are tiny
                let d = (s.cx - center.0).pow(2) + (s.cz - center.1).pow(2);
                if best.map_or(true, |b| d < b.1) {
                    best = Some((i, d));
                }
            }
        }
        let Some((idx, _)) = best else { return -1 };
        let (cx, cz) = (self.slots[idx].cx, self.slots[idx].cz);
        let ox = cx as f32 * CHUNK;
        let oz = cz as f32 * CHUNK;

        // heights with a one-cell apron so normals match across chunk borders
        const HW: usize = CN + 3;
        let mut hs = [0.0f32; HW * HW];
        for j in 0..HW {
            for i in 0..HW {
                hs[j * HW + i] = w.height_exact(ox + (i as f32 - 1.0) * CS, oz + (j as f32 - 1.0) * CS);
            }
        }
        let (mut ymin, mut ymax) = (f32::MAX, f32::MIN);
        for j in 0..=CN {
            for i in 0..=CN {
                let k = (j + 1) * HW + i + 1;
                let h = hs[k];
                let n = v3(hs[k - 1] - hs[k + 1], 2.0 * CS, hs[k - HW] - hs[k + HW]).norm();
                let x = ox + i as f32 * CS;
                let z = oz + j as f32 * CS;
                let col = terrain_color(w, x, z, h, n);
                let o = (j * (CN + 1) + i) * VWORDS;
                let v = &mut self.scratch[o..o + VWORDS];
                v[0] = x.to_bits();
                v[1] = h.to_bits();
                v[2] = z.to_bits();
                v[3] = n.x.to_bits();
                v[4] = n.y.to_bits();
                v[5] = n.z.to_bits();
                v[6] = pack(col);
                ymin = ymin.min(h);
                ymax = ymax.max(h);
            }
        }

        let props = scatter(w, cx, cz);
        let s = &mut self.slots[idx];
        s.props = props;
        s.ymin = ymin;
        s.ymax = ymax + 6.0;
        s.ready = true;
        idx as i32
    }
}

/// Unique id of the crystal a chunk may hold: derived from the coordinates (not a hash), so
/// two chunks inside the world limit can never share one. The high bit keeps these apart
/// from wreck crystal ids and makes the id non-zero.
pub fn chunk_crystal_id(cx: i32, cz: i32) -> u32 {
    0x8000_0000 | (((cx + 1024) as u32 & 0x7FF) << 11) | ((cz + 1024) as u32 & 0x7FF)
}

/// Deterministic rocks and crystals for one chunk.
pub fn scatter(w: &World, cx: i32, cz: i32) -> Vec<Prop> {
    let s = w.seed.wrapping_add(500);
    let mut out = Vec::new();
    let ox = cx as f32 * CHUNK;
    let oz = cz as f32 * CHUNK;
    let n_rocks = 4 + hash(cx, cz, s) % 7;
    for i in 0..n_rocks {
        let k = s.wrapping_add(10 + i * 7);
        let kk = |n: u32| k.wrapping_add(n);
        let x = ox + rnd(cx, cz, k) * CHUNK;
        let z = oz + rnd(cx, cz, kk(1)) * CHUNK;
        if w.site_blend(x, z).0 > 0.0 {
            continue;
        }
        let r = rnd(cx, cz, kk(2));
        let sc = 0.35 + r * r * r * 3.4;
        let g = 0.26 + rnd(cx, cz, kk(3)) * 0.2;
        let y = w.height(x, z);
        let big = sc > 1.1;
        out.push(Prop {
            mesh: ROCK_A + (hash(cx, cz, kk(4)) % 3) as usize,
            pos: v3(x, y - sc * 0.2, z),
            scale: v3(sc, sc * (0.7 + rnd(cx, cz, kk(5)) * 0.6), sc),
            yaw: rnd(cx, cz, kk(6)) * TAU,
            color: [g, g * 1.03, g * 1.12],
            crystal: 0,
            col_r: if big { sc * 0.82 } else { 0.0 },
            col_top: y + sc * 0.5,
        });
    }
    if hash(cx, cz, s ^ 0xC0FFEE) % 100 < 40 {
        let k = s.wrapping_add(900);
        let x = ox + rnd(cx, cz, k) * CHUNK;
        let z = oz + rnd(cx, cz, k.wrapping_add(1)) * CHUNK;
        if w.site_blend(x, z).0 <= 0.0 {
            let y = w.height(x, z);
            let hue = rnd(cx, cz, k.wrapping_add(2));
            out.push(Prop {
                mesh: CRYSTAL,
                pos: v3(x, y, z),
                scale: v3(0.55, 1.7, 0.55),
                yaw: hue * TAU,
                color: if hue < 0.5 { [0.25, 0.95, 1.0] } else { [0.85, 0.4, 1.0] },
                crystal: chunk_crystal_id(cx, cz),
                col_r: 0.0,
                col_top: 0.0,
            });
        }
    }
    out
}
