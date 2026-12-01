//! Procedural terrain and site placement. Everything is a pure function of (seed, x, z).
use crate::math::*;
use crate::noise::*;
use core::cell::Cell;

/// Side of the square cell that owns at most one site.
pub const SITE_CELL: f32 = 480.0;
/// Inside this radius the ground is flattened to the site's base height.
pub const SITE_FLAT_IN: f32 = 36.0;
pub const SITE_FLAT_OUT: f32 = 80.0;
/// Hard world boundary (keeps f32 precision comfortable and site ids unique).
pub const WORLD_LIMIT: f32 = 30_000.0;
/// Spacing of the render grid (one terrain cell); `chunk::CS` must equal this.
pub const GRID: f32 = 3.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SiteKind {
    None = 0,
    Outpost = 1,
    Relay = 2,
    Wreck = 3,
}

#[derive(Clone, Copy, Debug)]
pub struct Site {
    pub cx: i32,
    pub cz: i32,
    pub kind: SiteKind,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub rot: f32,
}

impl Site {
    /// Stable id for save data. Unique within WORLD_LIMIT (|cell| <= 63).
    pub fn id(&self) -> u32 {
        (((self.cx + 32768) as u32 & 0xFFFF) << 16) | ((self.cz + 32768) as u32 & 0xFFFF)
    }
    /// Site-local (x right, z back) to world, on the flattened pad.
    pub fn local(&self, lx: f32, ly: f32, lz: f32) -> V3 {
        let r = right(self.rot);
        let b = -fwd(self.rot);
        v3(self.x, self.y + ly, self.z) + r * lx + b * lz
    }
    pub fn pos(&self) -> V3 {
        v3(self.x, self.y, self.z)
    }
}

const CACHE: usize = 256;

pub struct World {
    pub seed: u32,
    cache: [Cell<Option<Site>>; CACHE],
}

fn crater_layer(x: f32, z: f32, cell: f32, rmin: f32, rmax: f32, prob: f32, s: u32) -> f32 {
    let cx = (x / cell).floor() as i32;
    let cz = (z / cell).floor() as i32;
    let mut h = 0.0;
    for dz in -1..=1 {
        for dx in -1..=1 {
            let ix = cx.wrapping_add(dx);
            let iz = cz.wrapping_add(dz);
            if rnd(ix, iz, s) > prob {
                continue;
            }
            let px = (ix as f32 + rnd(ix, iz, s ^ 0x11)) * cell;
            let pz = (iz as f32 + rnd(ix, iz, s ^ 0x22)) * cell;
            let r = rmin + (rmax - rmin) * rnd(ix, iz, s ^ 0x33).powi(2);
            let d = ((x - px) * (x - px) + (z - pz) * (z - pz)).sqrt() / r;
            if d >= 1.6 {
                continue;
            }
            let depth = r * 0.26;
            // bowl inside, raised rim that decays outside
            let bowl = if d < 1.0 { depth * (d * d - 1.0) } else { 0.0 };
            let e = (d - 1.0) / 0.24;
            let rim = r * 0.075 * (-e * e).exp();
            h += bowl + rim;
        }
    }
    h
}

impl World {
    pub fn new(seed: u32) -> World {
        World {
            seed,
            cache: [const { Cell::new(None) }; CACHE],
        }
    }

    /// Terrain before sites flatten it.
    pub fn raw_height(&self, x: f32, z: f32) -> f32 {
        let s = self.seed;
        let cont = fbm(x / 900.0, z / 900.0, 3, s.wrapping_add(1));
        let mtn = smoothstep(0.02, 0.38, cont);
        let hills = fbm(x / 210.0, z / 210.0, 4, s.wrapping_add(2)) * 34.0;
        let rn = fbm(x / 360.0, z / 360.0, 4, s.wrapping_add(3));
        let ridge = (1.0 - rn.abs() * 2.2).max(0.0);
        let detail = fbm(x / 31.0, z / 31.0, 3, s.wrapping_add(4)) * 2.4;
        let mut h = cont * 46.0 + hills * (0.4 + 0.6 * mtn) + ridge * ridge * 120.0 * mtn + detail;
        h += crater_layer(x, z, 200.0, 22.0, 90.0, 0.55, s.wrapping_add(5));
        h += crater_layer(x, z, 50.0, 4.0, 14.0, 0.45, s.wrapping_add(6));
        h
    }

    /// The site owned by cell (cx, cz). Cached; `kind == None` means the cell is empty.
    pub fn site(&self, cx: i32, cz: i32) -> Site {
        let slot = (hash(cx, cz, 0x51ED) as usize) % CACHE;
        if let Some(s) = self.cache[slot].get() {
            if s.cx == cx && s.cz == cz {
                return s;
            }
        }
        let s = self.seed.wrapping_add(77);
        let kind = if cx == 0 && cz == 0 {
            SiteKind::Outpost
        } else {
            match hash(cx, cz, s) % 10 {
                0..=2 => SiteKind::Outpost,
                3..=6 => SiteKind::Relay,
                7..=8 => SiteKind::Wreck,
                _ => SiteKind::None,
            }
        };
        // Keep the whole flattened disc inside the owning cell so only one cell matters per sample.
        let x = (cx as f32 + 0.25 + 0.5 * rnd(cx, cz, s ^ 1)) * SITE_CELL;
        let z = (cz as f32 + 0.25 + 0.5 * rnd(cx, cz, s ^ 2)) * SITE_CELL;
        let mut y = 0.0;
        if kind != SiteKind::None {
            const O: [(f32, f32); 5] = [(0.0, 0.0), (18.0, 0.0), (-18.0, 0.0), (0.0, 18.0), (0.0, -18.0)];
            for (ox, oz) in O {
                y += self.raw_height(x + ox, z + oz);
            }
            y /= 5.0;
        }
        let site = Site {
            cx,
            cz,
            kind,
            x,
            y,
            z,
            rot: rnd(cx, cz, s ^ 3) * TAU,
        };
        self.cache[slot].set(Some(site));
        site
    }

    pub fn site_at(&self, x: f32, z: f32) -> Site {
        self.site((x / SITE_CELL).floor() as i32, (z / SITE_CELL).floor() as i32)
    }

    /// 1 on a site pad, 0 away from it.
    pub fn site_blend(&self, x: f32, z: f32) -> (f32, Site) {
        let site = self.site_at(x, z);
        if site.kind == SiteKind::None {
            return (0.0, site);
        }
        let d = ((x - site.x) * (x - site.x) + (z - site.z) * (z - site.z)).sqrt();
        (1.0 - smoothstep(SITE_FLAT_IN, SITE_FLAT_OUT, d), site)
    }

    /// Ground height as drawn and as walked on: the analytic terrain sampled on the render
    /// grid and interpolated over the same two triangles per cell that the mesh uses, so
    /// bodies stand exactly on the visible surface.
    pub fn height(&self, x: f32, z: f32) -> f32 {
        let gx = (x / GRID).floor();
        let gz = (z / GRID).floor();
        let u = (x / GRID - gx).clamp(0.0, 1.0);
        let v = (z / GRID - gz).clamp(0.0, 1.0);
        let (x0, z0) = (gx * GRID, gz * GRID);
        let b = self.height_exact(x0 + GRID, z0);
        let c = self.height_exact(x0, z0 + GRID);
        if u + v <= 1.0 {
            let a = self.height_exact(x0, z0);
            a + (b - a) * u + (c - a) * v
        } else {
            let d = self.height_exact(x0 + GRID, z0 + GRID);
            d + (c - d) * (1.0 - u) + (b - d) * (1.0 - v)
        }
    }

    /// Analytic terrain with sites flattened in. The mesh samples this at grid points.
    pub fn height_exact(&self, x: f32, z: f32) -> f32 {
        let raw = self.raw_height(x, z);
        let (t, site) = self.site_blend(x, z);
        if t <= 0.0 {
            raw
        } else {
            lerp(raw, site.y, t)
        }
    }

    pub fn normal(&self, x: f32, z: f32) -> V3 {
        let e = 0.75;
        let dx = self.height(x + e, z) - self.height(x - e, z);
        let dz = self.height(x, z + e) - self.height(x, z - e);
        v3(-dx, 2.0 * e, -dz).norm()
    }
}
