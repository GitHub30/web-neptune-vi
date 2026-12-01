//! Geometry, colliders and interaction points for outposts, relay towers and wrecks.
use crate::math::*;
use crate::mesh::*;
use crate::noise::*;
use crate::world::*;

/// Vertical circle collider: blocks below `top`, walkable on `top`.
#[derive(Clone, Copy, Debug)]
pub struct Collider {
    pub x: f32,
    pub z: f32,
    pub r: f32,
    pub top: f32,
}

/// Per-mesh instance lists. One instance = mat4 (16 f32) + rgb + emissive.
pub const INST_F32: usize = 20;
pub struct Batches {
    pub lists: Vec<Vec<f32>>,
}

impl Batches {
    pub fn new() -> Batches {
        // last list: CYL instances that must not cast shadows (beacon beams)
        Batches {
            lists: (0..=MESH_COUNT).map(|_| Vec::new()).collect(),
        }
    }
    pub fn clear(&mut self) {
        for l in &mut self.lists {
            l.clear();
        }
    }
    pub fn put(&mut self, mesh: usize, m: &M4, c: [f32; 4]) {
        let l = &mut self.lists[mesh];
        l.extend_from_slice(&m.0);
        l.extend_from_slice(&c);
    }
}

pub type Col4 = [f32; 4];
pub const WHITE: Col4 = [0.86, 0.87, 0.9, 0.0];
pub const HULL: Col4 = [0.55, 0.57, 0.62, 0.0];
pub const DARK: Col4 = [0.13, 0.14, 0.17, 0.0];
pub const ORANGE: Col4 = [0.95, 0.5, 0.12, 0.0];
pub const PANEL: Col4 = [0.04, 0.07, 0.22, 0.0];
pub const SCORCH: Col4 = [0.22, 0.2, 0.19, 0.0];
pub const WARM: Col4 = [1.0, 0.82, 0.5, 1.6];
pub const CYAN: Col4 = [0.25, 0.95, 1.0, 2.6];
pub const RED: Col4 = [1.0, 0.16, 0.1, 3.0];
/// Emissive above 20 marks a beacon: drawn without fog or horizon bend.
pub const BEAM: Col4 = [0.35, 0.95, 1.0, 60.0];

pub struct SiteCtx<'a> {
    pub time: f32,
    pub activated: bool,
    pub collected: &'a [u32],
    pub seed: u32,
    pub inst: bool,
    pub col: bool,
}

pub const TERMINAL_LOCAL: (f32, f32) = (2.2, 11.8);
pub const PAD_LOCAL: (f32, f32) = (0.0, 22.0);
pub const CONSOLE_LOCAL: (f32, f32) = (3.2, 1.1);
pub const WRECK_CRYSTALS: usize = 6;

/// World positions and ids of the crystals strewn around a wreck.
pub fn wreck_crystals(site: &Site, seed: u32) -> [(V3, u32); WRECK_CRYSTALS] {
    let mut out = [(V3::ZERO, 0u32); WRECK_CRYSTALS];
    // ids come from the cell coordinates, so no two wrecks share them: high bit clear
    // (chunk crystals have it set), low byte 1..=6 so never zero
    let base = (((site.cx + 128) as u32 & 0xFF) << 16) | (((site.cz + 128) as u32 & 0xFF) << 8);
    for (i, o) in out.iter_mut().enumerate() {
        let a = i as f32 / WRECK_CRYSTALS as f32 * TAU + rnd(site.cx, site.cz, seed.wrapping_add(i as u32)) * 0.7;
        let r = 9.0 + rnd(site.cx, site.cz, seed.wrapping_add(50 + i as u32)) * 9.0;
        *o = (site.local(a.cos() * r, 0.0, a.sin() * r), base | (i as u32 + 1));
    }
    out
}

pub fn crystal_instances(b: &mut Batches, pos: V3, yaw: f32, color: [f32; 3], time: f32, id: u32) {
    let ph = (id & 0xFF) as f32 * 0.37;
    let bob = (time * 1.7 + ph).sin() * 0.12;
    let pulse = 2.2 + (time * 3.1 + ph).sin() * 0.7;
    let c = [color[0], color[1], color[2], pulse];
    let m = M4::yaw_at(pos + v3(0.0, 0.55 + bob, 0.0), yaw + time * 0.6);
    b.put(CRYSTAL, &m.mul(&M4::scale(v3(0.5, 1.5, 0.5))), c);
    let m2 = M4::yaw_at(pos + v3(0.0, 0.1, 0.0), yaw);
    b.put(CRYSTAL, &m2.mul(&M4::translate(v3(0.55, 0.0, 0.1))).mul(&M4::rot_z(-0.5)).mul(&M4::scale(v3(0.25, 0.8, 0.25))), c);
    b.put(CRYSTAL, &m2.mul(&M4::translate(v3(-0.4, 0.0, -0.3))).mul(&M4::rot_z(0.6)).mul(&M4::scale(v3(0.2, 0.6, 0.2))), c);
}

pub fn build_site(b: &mut Batches, cols: &mut Vec<Collider>, site: &Site, cx: &SiteCtx) {
    let base = M4::from_basis(right(site.rot), V3::UP, -fwd(site.rot), site.pos());
    let y0 = site.y;
    let mut col = |lx: f32, lz: f32, r: f32, top: f32| {
        if cx.col {
            let p = site.local(lx, 0.0, lz);
            cols.push(Collider { x: p.x, z: p.z, r, top: y0 + top });
        }
    };
    let quarter = PI * 0.5;
    match site.kind {
        SiteKind::None => {}
        SiteKind::Outpost => {
            col(0.0, 0.0, 9.3, 3.2);
            col(0.0, 0.0, 7.8, 6.0);
            col(0.0, 0.0, 5.6, 7.9);
            col(0.0, 0.0, 3.0, 8.9);
            col(0.0, 9.6, 1.5, 2.7);
            col(2.2, 10.9, 0.5, 1.8);
            for x in [11.0, 13.5, 16.0, 18.5] {
                col(x, 0.0, 2.7, 5.2);
            }
            col(-13.0, 8.0, 5.6, 3.0);
            col(-13.0, 8.0, 3.8, 5.0);
            for i in 0..3 {
                col(-12.0 - i as f32 * 3.4, -7.0, 1.5, 4.0);
            }
            col(7.0, -14.0, 0.4, 18.0);
            for i in 0..4 {
                col(-17.0 + i as f32 * 5.0, -20.0, 0.9, 2.8);
            }
            if !cx.inst {
                return;
            }
            let mut p = |mesh: usize, t: V3, s: V3, c: Col4| b.put(mesh, &base.mul(&M4::ts(t, s)), c);
            p(CYL, v3(0.0, 0.2, 0.0), v3(10.0, 0.4, 10.0), DARK);
            p(SPHERE, v3(0.0, 0.3, 0.0), v3(9.0, 9.0, 9.0), WHITE);
            p(CYL, v3(0.0, 1.0, 0.0), v3(9.08, 0.25, 9.08), ORANGE);
            p(BOX, v3(0.0, 1.3, 9.4), v3(2.6, 2.6, 2.6), HULL);
            p(BOX, v3(0.0, 1.15, 10.72), v3(1.3, 2.1, 0.06), DARK);
            p(BOX, v3(0.0, 2.45, 10.74), v3(1.3, 0.12, 0.06), WARM);
            p(BOX, v3(2.2, 0.9, 10.9), v3(0.7, 1.8, 0.5), DARK);
            p(BOX, v3(2.2, 1.35, 11.17), v3(0.52, 0.5, 0.04), CYAN);
            p(SPHERE, v3(-13.0, 0.2, 8.0), v3(5.4, 5.4, 5.4), WHITE);
            p(CYL, v3(-13.0, 0.15, 8.0), v3(6.0, 0.3, 6.0), DARK);
            p(SPHERE, v3(9.6, 2.6, 0.0), v3(2.6, 2.6, 2.6), HULL);
            p(SPHERE, v3(20.4, 2.6, 0.0), v3(2.6, 2.6, 2.6), HULL);
            p(BOX, v3(12.0, 0.5, 0.0), v3(0.5, 1.0, 4.6), DARK);
            p(BOX, v3(18.0, 0.5, 0.0), v3(0.5, 1.0, 4.6), DARK);
            for i in 0..3 {
                let x = -12.0 - i as f32 * 3.4;
                p(CYL, v3(x, 2.0, -7.0), v3(1.4, 4.0, 1.4), ORANGE);
                p(SPHERE, v3(x, 4.0, -7.0), v3(1.4, 0.7, 1.4), ORANGE);
            }
            p(CYL, v3(7.0, 9.0, -14.0), v3(0.18, 18.0, 0.18), HULL);
            p(BOX, v3(7.0, 14.0, -14.0), v3(2.6, 0.12, 0.12), HULL);
            p(SPHERE, v3(7.0, 16.0, -14.0), v3(1.5, 0.35, 1.5), WHITE);
            let blink = (cx.time * 1.2).fract() < 0.18;
            p(SPHERE, v3(7.0, 18.2, -14.0), v3(0.3, 0.3, 0.3), if blink { RED } else { DARK });
            for i in 0..4 {
                let x = -17.0 + i as f32 * 5.0;
                p(CYL, v3(x, 1.1, -20.0), v3(0.12, 2.2, 0.12), HULL);
            }
            p(CYL, v3(PAD_LOCAL.0, 0.06, PAD_LOCAL.1), v3(8.0, 0.12, 8.0), DARK);
            p(BOX, v3(-1.6, 0.13, 22.0), v3(0.5, 0.02, 4.6), ORANGE);
            p(BOX, v3(1.6, 0.13, 22.0), v3(0.5, 0.02, 4.6), ORANGE);
            p(BOX, v3(0.0, 0.13, 22.0), v3(3.0, 0.02, 0.5), ORANGE);
            for i in 0..10 {
                let a = i as f32 / 10.0 * TAU;
                let on = ((cx.time * 2.0) as i32 + i).rem_euclid(5) == 0;
                p(BOX, v3(a.cos() * 7.5, 0.16, 22.0 + a.sin() * 7.5), v3(0.3, 0.12, 0.3), if on { CYAN } else { DARK });
            }
            // rotated parts
            b.put(CYL, &base.mul(&M4::translate(v3(15.0, 2.6, 0.0))).mul(&M4::rot_z(quarter)).mul(&M4::scale(v3(2.6, 10.8, 2.6))), WHITE);
            b.put(CYL, &base.mul(&M4::translate(v3(15.0, 2.6, 0.0))).mul(&M4::rot_z(quarter)).mul(&M4::scale(v3(2.66, 0.5, 2.66))), ORANGE);
            for i in 0..8 {
                let a = i as f32 / 8.0 * TAU + 0.39;
                let m = base
                    .mul(&M4::translate(v3(0.0, 3.2, 0.0)))
                    .mul(&M4::rot_y(a))
                    .mul(&M4::ts(v3(0.0, 0.0, 8.42), v3(1.3, 0.7, 0.25)));
                b.put(BOX, &m, WARM);
            }
            for i in 0..4 {
                let x = -17.0 + i as f32 * 5.0;
                let m = base.mul(&M4::translate(v3(x, 2.3, -20.0))).mul(&M4::rot_x(0.55)).mul(&M4::scale(v3(4.4, 0.08, 2.5)));
                b.put(BOX, &m, PANEL);
            }
        }
        SiteKind::Relay => {
            col(0.0, 0.0, 4.5, 0.4);
            col(0.0, 0.0, 1.0, 30.0);
            col(3.2, 0.0, 0.5, 1.7);
            if !cx.inst {
                return;
            }
            let lamp = if cx.activated {
                CYAN
            } else if (cx.time * 1.5).fract() < 0.25 {
                RED
            } else {
                DARK
            };
            let trim = if cx.activated { CYAN } else { ORANGE };
            let mut p = |mesh: usize, t: V3, s: V3, c: Col4| b.put(mesh, &base.mul(&M4::ts(t, s)), c);
            p(CYL, v3(0.0, 0.2, 0.0), v3(4.5, 0.4, 4.5), DARK);
            p(CYL, v3(0.0, 6.0, 0.0), v3(0.9, 11.2, 0.9), HULL);
            p(CYL, v3(0.0, 16.0, 0.0), v3(0.6, 10.0, 0.6), WHITE);
            p(CYL, v3(0.0, 25.0, 0.0), v3(0.3, 9.0, 0.3), HULL);
            p(CYL, v3(0.0, 11.5, 0.0), v3(1.4, 0.3, 1.4), trim);
            p(CYL, v3(0.0, 21.0, 0.0), v3(1.0, 0.3, 1.0), trim);
            p(SPHERE, v3(0.0, 30.0, 0.0), v3(0.7, 0.7, 0.7), lamp);
            p(BOX, v3(3.2, 1.0, 0.0), v3(0.7, 1.3, 0.7), DARK);
            p(BOX, v3(3.2, 1.3, 0.37), v3(0.5, 0.4, 0.04), lamp);
            for i in 0..3 {
                let m = base
                    .mul(&M4::rot_y(i as f32 / 3.0 * TAU + 0.5))
                    .mul(&M4::translate(v3(2.2, 3.4, 0.0)))
                    .mul(&M4::rot_z(0.52))
                    .mul(&M4::scale(v3(0.22, 7.6, 0.22)));
                b.put(BOX, &m, HULL);
            }
            let dish = base.mul(&M4::translate(v3(1.3, 22.8, 0.0))).mul(&M4::rot_z(-0.9)).mul(&M4::scale(v3(2.3, 0.45, 2.3)));
            b.put(SPHERE, &dish, WHITE);
        }
        SiteKind::Wreck => {
            for x in [-6.0, -3.0, 0.0, 3.0, 6.0] {
                col(x, 0.0, 3.1, 3.6);
            }
            if !cx.inst {
                return;
            }
            let hull = base.mul(&M4::translate(v3(0.0, 0.9, 0.0))).mul(&M4::rot_z(1.5)).mul(&M4::scale(v3(3.4, 15.0, 3.4)));
            b.put(CYL, &hull, SCORCH);
            let nose = base.mul(&M4::translate(v3(-9.6, 1.5, 0.0))).mul(&M4::rot_z(1.5)).mul(&M4::scale(v3(3.4, 4.4, 3.4)));
            b.put(CONE, &nose, HULL);
            let wing = base.mul(&M4::translate(v3(1.5, 0.9, 5.5))).mul(&M4::rot_x(0.35)).mul(&M4::rot_y(0.3)).mul(&M4::scale(v3(5.0, 0.25, 7.5)));
            b.put(BOX, &wing, HULL);
            b.put(BOX, &base.mul(&M4::translate(v3(7.4, 2.4, 0.0))).mul(&M4::rot_z(0.4)).mul(&M4::scale(v3(0.3, 4.6, 3.2))), ORANGE);
            for i in 0..7u32 {
                let r = |k: u32| rnd(site.cx, site.cz, cx.seed.wrapping_add(300 + i * 5 + k));
                let a = r(0) * TAU;
                let d = 6.0 + r(1) * 14.0;
                let m = base
                    .mul(&M4::translate(v3(a.cos() * d, 0.2, a.sin() * d)))
                    .mul(&M4::rot_y(r(2) * TAU))
                    .mul(&M4::rot_x(r(3) * 1.2))
                    .mul(&M4::scale(v3(0.6 + r(4) * 1.8, 0.15, 0.5 + r(2) * 1.4)));
                b.put(BOX, &m, if i % 2 == 0 { SCORCH } else { HULL });
            }
            let blink = (cx.time * 0.6).fract() < 0.12;
            b.put(SPHERE, &base.mul(&M4::ts(v3(7.6, 4.9, 0.0), v3(0.25, 0.25, 0.25))), if blink { [1.0, 0.6, 0.1, 3.0] } else { DARK });
            for (pos, id) in wreck_crystals(site, cx.seed) {
                if !cx.collected.contains(&id) {
                    crystal_instances(b, pos, (id & 0xFF) as f32, [0.85, 0.4, 1.0], cx.time, id);
                }
            }
        }
    }
}
