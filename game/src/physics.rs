//! Fixed-step character and rover physics over the heightfield.
use crate::math::*;
use crate::sites::Collider;
use crate::world::World;

pub const G: f32 = 3.1;
/// Longest physics sub-step; frames are split into equal slices no longer than this.
pub const STEP: f32 = 1.0 / 120.0;

#[derive(Clone, Copy)]
pub struct Player {
    pub pos: V3,
    pub vel: V3,
    pub yaw: f32,
    pub grounded: bool,
    pub phase: f32,
    pub air: f32,
    pub jet: bool,
}

#[derive(Clone, Copy)]
pub struct Rover {
    pub active: bool,
    /// 0 for the player's own rover, otherwise the owning outpost's site id.
    pub site_id: u32,
    pub pos: V3,
    pub vel: V3,
    pub yaw: f32,
    pub steer: f32,
    pub grounded: bool,
    pub up: V3,
    pub spin: f32,
}

impl Rover {
    pub fn parked(site_id: u32, pos: V3, yaw: f32) -> Rover {
        Rover {
            active: true,
            site_id,
            pos,
            vel: V3::ZERO,
            yaw,
            steer: 0.0,
            grounded: true,
            up: V3::UP,
            spin: 0.0,
        }
    }
    pub const EMPTY: Rover = Rover {
        active: false,
        site_id: 0,
        pos: V3::ZERO,
        vel: V3::ZERO,
        yaw: 0.0,
        steer: 0.0,
        grounded: true,
        up: V3::UP,
        spin: 0.0,
    };
}

#[derive(Clone, Copy, Default)]
pub struct Ctl {
    pub mx: f32,
    pub my: f32,
    pub jump: bool,
    pub sprint: bool,
    pub cam_yaw: f32,
    /// Jetpack fuel (0..1) burned per second of thrust.
    pub jet_drain: f32,
}

fn approach(v: V3, target: V3, max_delta: f32) -> V3 {
    let d = target - v;
    let l = d.len();
    if l <= max_delta || l < 1e-6 {
        target
    } else {
        v + d * (max_delta / l)
    }
}
fn approach1(v: f32, target: f32, max_delta: f32) -> f32 {
    if (target - v).abs() <= max_delta {
        target
    } else {
        v + (target - v).signum() * max_delta
    }
}

/// Push a vertical capsule of `radius` out of the colliders.
/// With `walk_on_top`, returns the highest collider top under the feet (or f32::MIN).
pub fn resolve(cols: &[Collider], pos: &mut V3, vel: &mut V3, radius: f32, walk_on_top: bool) -> f32 {
    let mut floor = f32::MIN;
    for c in cols {
        let dx = pos.x - c.x;
        let dz = pos.z - c.z;
        let rr = c.r + radius;
        let d2 = dx * dx + dz * dz;
        if d2 >= rr * rr {
            continue;
        }
        if walk_on_top {
            if pos.y >= c.top - 0.45 {
                if d2 < c.r * c.r {
                    floor = floor.max(c.top);
                }
                continue;
            }
        } else if pos.y >= c.top {
            continue;
        }
        let d = d2.sqrt();
        let (nx, nz) = if d > 1e-4 { (dx / d, dz / d) } else { (1.0, 0.0) };
        pos.x = c.x + nx * rr;
        pos.z = c.z + nz * rr;
        let vn = vel.x * nx + vel.z * nz;
        if vn < 0.0 {
            vel.x -= nx * vn;
            vel.z -= nz * vn;
        }
    }
    floor
}

/// Returns true on a hard landing.
pub fn player_step(w: &World, cols: &[Collider], p: &mut Player, c: &Ctl, dt: f32, fuel: &mut f32) -> bool {
    let mut wish = fwd(c.cam_yaw) * c.my + right(c.cam_yaw) * c.mx;
    let wl = wish.len();
    if wl > 1.0 {
        wish = wish * (1.0 / wl);
    }
    let maxs = if c.sprint { 8.5 } else { 5.0 };
    let mut hv = p.vel.flat();
    p.jet = false;
    if p.grounded {
        let n = w.normal(p.pos.x, p.pos.z);
        let mut target = wish * maxs;
        if n.y < 0.74 {
            // too steep to stand on: slide down and cancel uphill effort
            let s = smoothstep(0.74, 0.52, n.y);
            let down = v3(n.x, 0.0, n.z).norm();
            let uphill = -target.dot(down);
            if uphill > 0.0 {
                target = target + down * (uphill * s);
            }
            target = target + down * (6.5 * s);
        }
        hv = approach(hv, target, 34.0 * dt);
        if c.jump {
            p.vel.y = 4.3;
            p.grounded = false;
            p.air = 0.0;
        }
    } else {
        hv = hv + wish * (5.0 * dt);
        let l = hv.len();
        if l > 10.0 {
            hv = hv * (10.0 / l);
        }
        p.vel.y -= G * dt;
        p.air += dt;
        if c.jump && p.air > 0.25 && *fuel > 0.0 {
            p.vel.y += 8.5 * dt;
            *fuel = (*fuel - dt * c.jet_drain).max(0.0);
            p.jet = true;
        }
        p.vel.y = p.vel.y.clamp(-40.0, 7.5);
    }
    p.vel.x = hv.x;
    p.vel.z = hv.z;
    p.pos = p.pos + p.vel * dt;
    let floor = resolve(cols, &mut p.pos, &mut p.vel, 0.45, true);
    let h = w.height(p.pos.x, p.pos.z).max(floor);
    let mut hard = false;
    if p.pos.y <= h {
        hard = !p.grounded && p.vel.y < -5.0;
        p.pos.y = h;
        p.vel.y = 0.0;
        p.grounded = true;
        p.air = 0.0;
    } else if p.grounded {
        if p.pos.y - h < 0.4 {
            p.pos.y = h;
        } else {
            p.grounded = false;
            p.air = 0.0;
        }
    }
    let speed = v3(p.vel.x, 0.0, p.vel.z).len();
    if speed > 0.5 {
        let target = p.vel.x.atan2(-p.vel.z);
        p.yaw = wrap_angle(p.yaw + wrap_angle(target - p.yaw) * (1.0 - (-12.0 * dt).exp()));
    }
    if p.grounded {
        p.phase = (p.phase + speed * dt * 1.9) % TAU;
    }
    hard
}

#[derive(Clone, Copy, Default)]
pub struct DriveCtl {
    pub throttle: f32,
    pub steer: f32,
    pub brake: bool,
    pub boost: bool,
}

pub const ROVER_BASE_SPEED: f32 = 24.0;

/// Returns true on a hard landing.
pub fn rover_step(w: &World, cols: &[Collider], r: &mut Rover, c: &DriveCtl, dt: f32, top_speed: f32) -> bool {
    let f0 = fwd(r.yaw);
    let r0 = right(r.yaw);
    let hx = 1.3;
    let hz = 1.7;
    let hgt = |p: V3| w.height(p.x, p.z);
    let fl = hgt(r.pos + f0 * hz - r0 * hx);
    let fr = hgt(r.pos + f0 * hz + r0 * hx);
    let bl = hgt(r.pos - f0 * hz - r0 * hx);
    let br = hgt(r.pos - f0 * hz + r0 * hx);
    let tf = f0 * (2.0 * hz) + V3::UP * ((fl + fr - bl - br) * 0.5);
    let tr = r0 * (2.0 * hx) + V3::UP * ((fr + br - fl - bl) * 0.5);
    let n = tr.cross(tf).norm();
    r.steer = approach1(r.steer, c.steer, 4.0 * dt);
    let mut hard = false;

    if r.grounded {
        let f = (f0 - n * f0.dot(n)).norm();
        let rt = f.cross(n);
        let mut vf = r.vel.dot(f);
        let mut vr = r.vel.dot(rt);
        let maxv = if c.boost { top_speed * 1.45 } else { top_speed };
        let grip = n.y.max(0.0);
        if c.brake {
            vf = approach1(vf, 0.0, 11.0 * dt);
        } else if c.throttle > 0.0 {
            if vf < maxv {
                vf += c.throttle * if c.boost { 12.0 } else { 8.5 } * grip * dt;
            }
        } else if c.throttle < 0.0 {
            if vf > 0.5 {
                vf -= 13.0 * dt;
            } else if vf > -9.0 {
                vf += c.throttle * 6.0 * grip * dt;
            }
        }
        vf -= vf * 0.22 * dt;
        vr *= (-(if c.brake { 3.0 } else { 9.0 }) * dt).exp();
        let gv = v3(0.0, -G, 0.0);
        let gt = gv - n * gv.dot(n);
        vf += gt.dot(f) * dt;
        vr += gt.dot(rt) * dt;
        // static friction: hold still on gentle slopes when not driving
        if (c.brake || c.throttle == 0.0) && n.y > 0.8 && vf.abs() < 0.35 && vr.abs() < 0.6 {
            vf = 0.0;
            vr = 0.0;
        }
        r.vel = f * vf + rt * vr;
        r.yaw = wrap_angle(r.yaw + r.steer * 1.9 * (vf / 7.0).clamp(-1.0, 1.0) / (1.0 + vf.abs() / 22.0) * dt);
        r.spin = (r.spin + vf * dt / 0.6) % TAU;
        let mut np = r.pos + r.vel * dt;
        resolve(cols, &mut np, &mut r.vel, 2.0, false);
        let h = w.height(np.x, np.z);
        if np.y > h + 0.08 {
            r.grounded = false;
        } else {
            np.y = h;
        }
        r.pos = np;
        r.up = r.up.lerp(n, 1.0 - (-10.0 * dt).exp()).norm();
    } else {
        r.vel.y = (r.vel.y - G * dt).max(-60.0);
        // a little air control so jumps are steerable
        r.yaw = wrap_angle(r.yaw + r.steer * 0.5 * dt);
        let mut np = r.pos + r.vel * dt;
        resolve(cols, &mut np, &mut r.vel, 2.0, false);
        let h = w.height(np.x, np.z);
        if np.y <= h {
            np.y = h;
            let into = r.vel.dot(n);
            hard = into < -5.0;
            if into < 0.0 {
                r.vel = r.vel - n * into;
            }
            r.grounded = true;
        }
        r.pos = np;
        r.up = r.up.lerp(V3::UP.lerp(n, 0.5), 1.0 - (-2.0 * dt).exp()).norm();
    }
    hard
}
