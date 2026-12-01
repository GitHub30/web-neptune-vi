// WGSL for the Galatea renderer. The uniform block layout mirrors `fill_uniforms` in game.rs.

const GLOBALS = /* wgsl */ `
struct Globals {
  viewProj: mat4x4f,
  shadowVP: mat4x4f,
  camPos: vec4f,    // w: time
  camRight: vec4f,  // scaled by tan(fov/2) * aspect
  camUp: vec4f,     // scaled by tan(fov/2)
  camFwd: vec4f,
  keyDir: vec4f,    // dominant light direction (sun by day, Neptune by night); w: horizon bend
  keyColor: vec4f,  // w: ambient scale
  nep: vec4f,       // direction to Neptune; w: angular radius
  fog: vec4f,       // rgb: horizon colour; w: 1 / fade distance
  lightPos: vec4f,  // headlight; w: range (0 = off)
  lightDir: vec4f,  // w: cos(cone)
  sun: vec4f,       // true sun direction; w: day factor
  misc: vec4f,      // x: night factor, y: blackout
};
@group(0) @binding(0) var<uniform> g: Globals;

// The moon is tiny: the ground falls away with the square of the distance from the camera.
fn bend(p: vec3f) -> vec3f {
  let d = p.xz - g.camPos.xz;
  return vec3f(p.x, p.y - dot(d, d) * g.keyDir.w, p.z);
}
`;

const LIGHTING = /* wgsl */ `
@group(0) @binding(1) var shadowTex: texture_depth_2d;
@group(0) @binding(2) var shadowSamp: sampler_comparison;

fn shadow(wp: vec3f, n: vec3f) -> f32 {
  let p = g.shadowVP * vec4f(wp + n * 0.12, 1.0);
  let uv = p.xy * vec2f(0.5, -0.5) + 0.5;
  let texel = 1.0 / 2048.0;
  var s = 0.0;
  for (var y = -1; y <= 1; y++) {
    for (var x = -1; x <= 1; x++) {
      s += textureSampleCompareLevel(shadowTex, shadowSamp, uv + vec2f(f32(x), f32(y)) * texel, p.z - 0.0008);
    }
  }
  s /= 9.0;
  // fade to "lit" at the border of the shadow box
  let e = max(abs(p.x), abs(p.y));
  let edge = smoothstep(0.86, 0.98, e);
  let outside = f32(p.z <= 0.0 || p.z >= 1.0);
  return mix(s, 1.0, max(edge, outside));
}

fn lit(albedo: vec3f, n: vec3f, wp: vec3f, spec: f32) -> vec3f {
  let L = g.keyDir.xyz;
  let V = normalize(g.camPos.xyz - wp);
  let ndl = max(dot(n, L), 0.0);
  var sh = 1.0;
  if (ndl > 0.0) { sh = shadow(wp, n); }
  var c = albedo * g.keyColor.rgb * ndl * sh;
  let H = normalize(L + V);
  c += g.keyColor.rgb * pow(max(dot(n, H), 0.0), 48.0) * spec * sh * step(0.0001, ndl);
  // ambient: faint sky bounce plus the glow of Neptune
  let nepShine = max(dot(n, g.nep.xyz), 0.0) * 0.7 + 0.3;
  let up = n.y * 0.5 + 0.5;
  c += albedo * (vec3f(0.06, 0.11, 0.24) * nepShine + vec3f(0.05, 0.055, 0.07) * up) * g.keyColor.w;
  c += albedo * vec3f(0.012, 0.016, 0.026);
  if (g.lightPos.w > 0.0) {
    let d = wp - g.lightPos.xyz;
    let dist = max(length(d), 0.001);
    let dir = d / dist;
    let cone = smoothstep(g.lightDir.w, g.lightDir.w + 0.14, dot(dir, g.lightDir.xyz));
    let fall = clamp(1.0 - dist / g.lightPos.w, 0.0, 1.0);
    let a = cone * fall * (0.25 + 0.75 * max(dot(n, -dir), 0.0)) / (1.0 + 0.0012 * dist * dist);
    c += albedo * vec3f(1.0, 0.94, 0.8) * a * 2.4;
  }
  return c;
}

fn fogged(c: vec3f, wp: vec3f) -> vec3f {
  let d = distance(wp.xz, g.camPos.xz) * g.fog.w;
  let d2 = d * d;
  return mix(g.fog.rgb, c, exp(-d2 * d2));
}

fn tonemap(c: vec3f) -> vec4f {
  let x = max(c, vec3f(0.0)) * (1.0 - g.misc.y);
  let m = (x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14);
  return vec4f(pow(clamp(m, vec3f(0.0), vec3f(1.0)), vec3f(1.0 / 2.2)), 1.0);
}

fn hash12(p: vec2f) -> f32 {
  var p3 = fract(vec3f(p.x, p.y, p.x) * 0.1031);
  p3 += dot(p3, p3.yzx + 33.33);
  return fract((p3.x + p3.y) * p3.z);
}
fn vnoise(p: vec2f) -> f32 {
  let i = floor(p);
  let f = fract(p);
  let u = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash12(i), hash12(i + vec2f(1.0, 0.0)), u.x),
             mix(hash12(i + vec2f(0.0, 1.0)), hash12(i + vec2f(1.0, 1.0)), u.x), u.y);
}
`;

export const terrainShader = GLOBALS + LIGHTING + /* wgsl */ `
struct VOut {
  @builtin(position) pos: vec4f,
  @location(0) wp: vec3f,
  @location(1) n: vec3f,
  @location(2) color: vec3f,
  @location(3) raw: vec3f,
};
@vertex fn vs(@location(0) pos: vec3f, @location(1) n: vec3f, @location(2) color: vec4f) -> VOut {
  var o: VOut;
  let b = bend(pos);
  o.pos = g.viewProj * vec4f(b, 1.0);
  o.wp = b;
  o.raw = pos;
  o.n = n;
  o.color = color.rgb;
  return o;
}
@fragment fn fs(i: VOut) -> @location(0) vec4f {
  let dist = distance(i.raw, g.camPos.xyz);
  let near = 1.0 - smoothstep(40.0, 220.0, dist);
  let p = i.raw.xz;
  // procedural regolith: grain up close, blotches further out
  let fine = vnoise(p * 1.7) - 0.5;
  let mid = vnoise(p * 0.31) - 0.5;
  let e = 0.35;
  let gx = vnoise((p + vec2f(e, 0.0)) * 2.6) - vnoise((p - vec2f(e, 0.0)) * 2.6);
  let gz = vnoise((p + vec2f(0.0, e)) * 2.6) - vnoise((p - vec2f(0.0, e)) * 2.6);
  let close = 1.0 - smoothstep(15.0, 90.0, dist);
  let n = normalize(i.n + vec3f(-gx, 0.0, -gz) * 0.3 * close);
  let coarse = vnoise(p * 0.045) - 0.5;
  let albedo = i.color * (1.0 + fine * 0.3 * near + mid * 0.3 + coarse * 0.35);
  return tonemap(fogged(lit(albedo, n, i.wp, 0.04), i.wp));
}
`;

export const instanceShader = GLOBALS + LIGHTING + /* wgsl */ `
struct VOut {
  @builtin(position) pos: vec4f,
  @location(0) wp: vec3f,
  @location(1) n: vec3f,
  @location(2) color: vec4f,
};
@vertex fn vs(@location(0) pos: vec3f, @location(1) n: vec3f,
              @location(2) m0: vec4f, @location(3) m1: vec4f, @location(4) m2: vec4f, @location(5) m3: vec4f,
              @location(6) color: vec4f) -> VOut {
  var o: VOut;
  let w = (mat4x4f(m0, m1, m2, m3) * vec4f(pos, 1.0)).xyz;
  // beacons (emissive > 20) ignore the horizon bend so they stay visible from far away
  let b = select(bend(w), w, color.a > 20.0);
  o.pos = g.viewProj * vec4f(b, 1.0);
  o.wp = b;
  // exact normal transform for rotation * non-uniform scale
  let s = vec3f(dot(m0.xyz, m0.xyz), dot(m1.xyz, m1.xyz), dot(m2.xyz, m2.xyz));
  o.n = mat3x3f(m0.xyz, m1.xyz, m2.xyz) * (n / max(s, vec3f(1e-12)));
  o.color = color;
  return o;
}
@fragment fn fs(i: VOut) -> @location(0) vec4f {
  let n = normalize(i.n);
  if (i.color.a > 20.0) {
    // objective beam: soft, unfogged, brighter toward the core
    let pulse = 0.75 + 0.25 * sin(g.camPos.w * 3.0 - i.wp.y * 0.02);
    return tonemap(i.color.rgb * 1.6 * pulse);
  }
  let c = lit(i.color.rgb, n, i.wp, 0.35) + i.color.rgb * i.color.a;
  return tonemap(fogged(c, i.wp));
}
`;

export const skyShader = GLOBALS + LIGHTING + /* wgsl */ `
struct VOut { @builtin(position) pos: vec4f, @location(0) ndc: vec2f };
@vertex fn vs(@builtin(vertex_index) i: u32) -> VOut {
  var o: VOut;
  let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
  o.pos = vec4f(p, 1.0, 1.0);
  o.ndc = p;
  return o;
}
fn hash31(p: vec3f) -> f32 {
  var q = fract(p * vec3f(0.1031, 0.1030, 0.0973));
  q += dot(q, q.yxz + 33.33);
  return fract((q.x + q.y) * q.z);
}
fn stars(d: vec3f) -> f32 {
  let p = d * 140.0;
  let c = floor(p);
  let h = hash31(c);
  if (h < 0.93) { return 0.0; }
  let off = vec3f(hash31(c + 7.1), hash31(c + 13.7), hash31(c + 29.3)) - 0.5;
  let r = length(fract(p) - 0.5 - off * 0.5);
  return (1.0 - smoothstep(0.0, 0.16, r)) * (h - 0.93) * 14.0;
}
@fragment fn fs(i: VOut) -> @location(0) vec4f {
  let dir = normalize(g.camFwd.xyz + i.ndc.x * g.camRight.xyz + i.ndc.y * g.camUp.xyz);
  let day = g.sun.w;
  let sun = g.sun.xyz;
  // thin haze hugging the horizon, black above
  let hz = pow(1.0 - clamp(dir.y, 0.0, 1.0), 6.0);
  var c = g.fog.rgb * hz;
  if (dir.y < 0.0) { c = g.fog.rgb; }
  c += vec3f(1.0, 0.98, 0.95) * stars(dir) * (1.0 - 0.75 * day) * smoothstep(-0.02, 0.12, dir.y);

  // Neptune: a lit sphere with banding, a soft limb and its ring plane edge-on
  let nd = g.nep.xyz;
  let u = normalize(cross(vec3f(0.0, 1.0, 0.0), nd));
  let v = cross(nd, u);
  let sa = sin(g.nep.w);
  let q = vec2f(dot(dir, u), dot(dir, v)) / sa;
  let r2 = dot(q, q);
  let facing = dot(dir, nd) > 0.0;
  if (facing && r2 < 1.0) {
    let z = sqrt(1.0 - r2);
    let nrm = normalize(u * q.x + v * q.y - nd * z);
    let lam = max(dot(nrm, sun), 0.0);
    let band = sin(q.y * 21.0 + sin(q.x * 3.0 + q.y * 9.0) * 0.6) * 0.5 + 0.5;
    let storm = 1.0 - smoothstep(0.0, 0.045, distance(q, vec2f(-0.28, -0.33)));
    var col = mix(vec3f(0.10, 0.25, 0.75), vec3f(0.22, 0.48, 0.95), band);
    col = mix(col, vec3f(0.04, 0.10, 0.38), storm * 0.7);
    col *= (0.25 + 0.75 * pow(z, 0.45));
    c = col * (lam * 1.25 + 0.035) ;
  } else if (facing) {
    let rr = sqrt(r2);
    let lim = exp(-(rr - 1.0) * 26.0);
    c += vec3f(0.10, 0.28, 0.75) * lim * (0.25 + 0.75 * max(dot(normalize(u * q.x + v * q.y), sun) * 0.5 + 0.5, 0.0)) * 0.55;
    let ax = abs(q.x);
    let ring = (smoothstep(1.18, 1.30, ax) * (1.0 - smoothstep(1.9, 2.9, ax)) * 0.35
              + smoothstep(2.05, 2.08, ax) * (1.0 - smoothstep(2.16, 2.22, ax)) * 0.5)
              * (1.0 - smoothstep(0.001, 0.006, abs(q.y - q.x * 0.035)));
    c += vec3f(0.55, 0.62, 0.8) * ring * 0.3;
  }

  // the Sun is small and fierce out here
  let sd = max(dot(dir, sun), 0.0);
  let visible = smoothstep(-0.03, 0.02, sun.y);
  c += vec3f(1.0, 0.95, 0.85) * (smoothstep(0.99996, 0.99999, sd) * 40.0 + pow(sd, 900.0) * 1.2 + pow(sd, 24.0) * 0.10) * visible;
  return tonemap(c);
}
`;

// Depth-only pass. Uses the same bend as the main pass so shadows line up with what is drawn.
export const shadowShader = GLOBALS + /* wgsl */ `
@vertex fn vsTerrain(@location(0) pos: vec3f) -> @builtin(position) vec4f {
  return g.shadowVP * vec4f(bend(pos), 1.0);
}
@vertex fn vsInstance(@location(0) pos: vec3f,
                      @location(2) m0: vec4f, @location(3) m1: vec4f, @location(4) m2: vec4f, @location(5) m3: vec4f)
                      -> @builtin(position) vec4f {
  let w = (mat4x4f(m0, m1, m2, m3) * vec4f(pos, 1.0)).xyz;
  return g.shadowVP * vec4f(bend(w), 1.0);
}
`;
