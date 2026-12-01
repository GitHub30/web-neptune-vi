//! Compact save format (little-endian u32 words). Loading validates everything before
//! touching game state, so a corrupt or hostile blob can only be rejected, never half-applied.
use crate::game::*;
use crate::math::*;
use crate::physics::Rover;
use crate::world::WORLD_LIMIT;

pub const MAGIC: u32 = 0x3654_504E; // "NPT6"
pub const VERSION: u32 = 1;
pub const HEADER: usize = 22;
pub const MAX_WORDS: usize = HEADER + 2 * MAX_IDS;

fn coord(bits: u32, limit: f32) -> Option<f32> {
    let v = f32::from_bits(bits);
    (v.is_finite() && v.abs() <= limit).then_some(v)
}

impl Game {
    pub fn save(&mut self) -> usize {
        let p = self.focus();
        let pyaw = self.player.yaw;
        let r = self.rovers[0];
        let b = &mut self.save_buf;
        b.clear();
        b.extend_from_slice(&[MAGIC, VERSION, self.world.seed, self.credits, self.crystals, self.upgrade]);
        for v in [p.x, p.y, p.z, pyaw, r.pos.x, r.pos.y, r.pos.z, r.yaw, self.tod, self.o2] {
            b.push(v.to_bits());
        }
        for v in [self.respawn.x, self.respawn.y, self.respawn.z, self.cam_yaw] {
            b.push(v.to_bits());
        }
        b.push(self.collected.len() as u32);
        b.push(self.relays.len() as u32);
        b.extend_from_slice(&self.collected);
        b.extend_from_slice(&self.relays);
        debug_assert_eq!(b.len(), HEADER + self.collected.len() + self.relays.len());
        b.len()
    }

    /// Applies the first `len` words of `save_buf`. Returns false (state untouched) if invalid.
    pub fn load(&mut self, len: usize) -> bool {
        if len < HEADER || len > self.save_buf.len() || len > MAX_WORDS {
            return false;
        }
        let b = &self.save_buf[..len];
        if b[0] != MAGIC || b[1] != VERSION || b[2] != self.world.seed {
            return false;
        }
        let (nc, nr) = (b[20] as usize, b[21] as usize);
        if nc > MAX_IDS || nr > MAX_IDS || len != HEADER + nc + nr {
            return false;
        }
        let upgrade = b[5];
        if upgrade > MAX_UPGRADE {
            return false;
        }
        let xz = |i: usize| coord(b[i], WORLD_LIMIT);
        let y = |i: usize| coord(b[i], 20_000.0);
        let ang = |i: usize| coord(b[i], 1.0e4);
        let (Some(px), Some(py), Some(pz), Some(pyaw)) = (xz(6), y(7), xz(8), ang(9)) else { return false };
        let (Some(rx), Some(ry), Some(rz), Some(ryaw)) = (xz(10), y(11), xz(12), ang(13)) else { return false };
        let (Some(tod), Some(o2)) = (coord(b[14], 1.0), coord(b[15], 1.0)) else { return false };
        let (Some(sx), Some(sy), Some(sz), Some(cyaw)) = (xz(16), y(17), xz(18), ang(19)) else { return false };
        if tod < 0.0 || o2 < 0.0 {
            return false;
        }
        let collected = b[HEADER..HEADER + nc].to_vec();
        let relays = b[HEADER + nc..HEADER + nc + nr].to_vec();
        let credits = b[3];
        let crystals = b[4].min(1_000_000);

        self.credits = credits;
        self.crystals = crystals;
        self.upgrade = upgrade;
        self.collected = collected;
        self.relays = relays;
        self.mode = Mode::Foot;
        self.player.pos = v3(px, py, pz);
        self.player.vel = V3::ZERO;
        self.player.yaw = wrap_angle(pyaw);
        self.player.grounded = false;
        for r in self.rovers.iter_mut() {
            r.active = false;
        }
        self.rovers[0] = Rover::parked(0, v3(rx, ry, rz), wrap_angle(ryaw));
        self.tod = tod.fract();
        // never resume straight into suffocation
        self.o2 = o2.max(0.15);
        self.respawn = v3(sx, sy, sz);
        self.cam_yaw = wrap_angle(cyaw);
        self.settle();
        true
    }
}
