//! Deterministic integer-hash gradient noise. No tables, no global state.
use crate::math::TAU;

pub fn hash(x: i32, z: i32, s: u32) -> u32 {
    // Mix the three inputs one after another. XOR-ing independent products is not enough:
    // negating x and z together would then cancel out for odd coordinates (mirror worlds).
    let mut h = (x as u32).wrapping_mul(0x85EB_CA6B);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h ^= (z as u32).wrapping_mul(0xC2B2_AE35);
    h = (h ^ (h >> 13)).wrapping_mul(0x297A_2D39);
    h ^= s.wrapping_mul(0x27D4_EB2F);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    h
}

/// Uniform in [0, 1).
pub fn rnd(x: i32, z: i32, s: u32) -> f32 {
    (hash(x, z, s) >> 8) as f32 / 16_777_216.0
}

fn grad(ix: i32, iz: i32, s: u32, dx: f32, dz: f32) -> f32 {
    let a = rnd(ix, iz, s) * TAU;
    a.cos() * dx + a.sin() * dz
}

/// Gradient noise, roughly in [-1, 1].
pub fn gnoise(x: f32, z: f32, s: u32) -> f32 {
    let fx = x.floor();
    let fz = z.floor();
    let ix = fx as i32;
    let iz = fz as i32;
    let tx = x - fx;
    let tz = z - fz;
    let ux = tx * tx * tx * (tx * (tx * 6.0 - 15.0) + 10.0);
    let uz = tz * tz * tz * (tz * (tz * 6.0 - 15.0) + 10.0);
    let a = grad(ix, iz, s, tx, tz);
    let b = grad(ix.wrapping_add(1), iz, s, tx - 1.0, tz);
    let c = grad(ix, iz.wrapping_add(1), s, tx, tz - 1.0);
    let d = grad(ix.wrapping_add(1), iz.wrapping_add(1), s, tx - 1.0, tz - 1.0);
    let ab = a + (b - a) * ux;
    let cd = c + (d - c) * ux;
    (ab + (cd - ab) * uz) * 1.41
}

pub fn fbm(mut x: f32, mut z: f32, oct: u32, s: u32) -> f32 {
    let mut amp = 0.5;
    let mut sum = 0.0;
    let mut norm = 0.0;
    for i in 0..oct {
        sum += gnoise(x, z, s.wrapping_add(i * 131)) * amp;
        norm += amp;
        amp *= 0.5;
        // rotate + scale each octave to hide the lattice
        let nx = x * 1.6 - z * 1.2;
        let nz = x * 1.2 + z * 1.6;
        x = nx + 17.3;
        z = nz - 9.1;
    }
    sum / norm
}
