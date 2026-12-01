use galatea::chunk::*;
use galatea::game::*;
use galatea::math::*;
use galatea::mesh::*;
use galatea::save::*;
use galatea::world::*;

const SEED: u32 = galatea::DEFAULT_SEED;

fn drive(g: &mut Game, frames: usize, f: impl Fn(&mut [f32; IN_LEN], usize)) {
    for i in 0..frames {
        g.input = [0.0; IN_LEN];
        g.input[IN_ASPECT] = 16.0 / 9.0;
        f(&mut g.input, i);
        g.frame(1.0 / 60.0);
        while g.chunks.gen_next(&g.world) >= 0 {}
    }
}

fn all_finite(v: &[f32]) -> bool {
    v.iter().all(|x| x.is_finite())
}

#[test]
fn terrain_is_deterministic_and_bounded() {
    let (a, b) = (World::new(SEED), World::new(SEED));
    let mut lo = f32::MAX;
    let mut hi = f32::MIN;
    for i in 0..4000 {
        let x = (i as f32 * 37.7) % 9000.0 - 4500.0;
        let z = (i as f32 * 91.3) % 9000.0 - 4500.0;
        let h = a.height(x, z);
        assert_eq!(h.to_bits(), b.height(x, z).to_bits());
        assert!(h.is_finite());
        lo = lo.min(h);
        hi = hi.max(h);
    }
    assert!(hi - lo > 40.0, "terrain should have relief, got {lo}..{hi}");
    assert!(lo > -400.0 && hi < 400.0);
    assert_ne!(World::new(SEED + 1).height(100.0, 100.0), a.height(100.0, 100.0));
}

#[test]
fn terrain_survives_hostile_coordinates() {
    let w = World::new(SEED);
    for v in [f32::NAN, f32::INFINITY, -f32::INFINITY, 1e30, -1e30, 3e9] {
        let _ = w.height(v, 0.0);
        let _ = w.height(0.0, v);
        let _ = w.site_at(v, v);
        let _ = chunk_of(v, v);
    }
    assert_eq!(slot_index(i32::MIN, i32::MAX) < SLOTS, true);
}

#[test]
fn sites_are_flat_and_inside_their_cell() {
    let w = World::new(SEED);
    assert_eq!(w.site(0, 0).kind, SiteKind::Outpost);
    let mut kinds = [0; 4];
    for cz in -6..6 {
        for cx in -6..6 {
            let s = w.site(cx, cz);
            kinds[s.kind as usize] += 1;
            if s.kind == SiteKind::None {
                continue;
            }
            let (lx, lz) = (s.x - cx as f32 * SITE_CELL, s.z - cz as f32 * SITE_CELL);
            assert!(lx >= SITE_FLAT_OUT && lx <= SITE_CELL - SITE_FLAT_OUT);
            assert!(lz >= SITE_FLAT_OUT && lz <= SITE_CELL - SITE_FLAT_OUT);
            for (dx, dz) in [(0.0, 0.0), (30.0, 0.0), (0.0, -30.0), (-20.0, 20.0)] {
                assert!((w.height(s.x + dx, s.z + dz) - s.y).abs() < 1e-3);
            }
            assert_eq!(w.site_at(s.x, s.z).id(), s.id());
        }
    }
    assert!(kinds[1] > 5 && kinds[2] > 5 && kinds[3] > 3, "{kinds:?}");
}

#[test]
fn meshes_wind_outward() {
    let m = Meshes::build();
    assert_eq!(m.ranges.len(), MESH_COUNT * 3);
    for k in 0..MESH_COUNT {
        let (first, count, base) = (m.ranges[k * 3] as usize, m.ranges[k * 3 + 1] as usize, m.ranges[k * 3 + 2] as usize);
        assert!(count > 0 && count % 3 == 0);
        let vert = |i: usize| {
            let o = (base + m.indices[i] as usize) * 6;
            (v3(m.verts[o], m.verts[o + 1], m.verts[o + 2]), v3(m.verts[o + 3], m.verts[o + 4], m.verts[o + 5]))
        };
        for t in (first..first + count).step_by(3) {
            let ((a, na), (b, nb), (c, nc)) = (vert(t), vert(t + 1), vert(t + 2));
            let face = (b - a).cross(c - a);
            if face.len() < 1e-7 {
                continue; // degenerate pole triangles
            }
            assert!(face.dot(na + nb + nc) > 0.0, "mesh {k} triangle {t} winds inward");
        }
    }
}

#[test]
fn chunk_window_streams_and_borders_match() {
    let w = World::new(SEED);
    let mut c = Chunks::new();
    c.recenter(10.0, 10.0);
    let mut n = 0;
    let mut edge: Option<Vec<u32>> = None;
    loop {
        let s = c.gen_next(&w);
        if s < 0 {
            break;
        }
        n += 1;
        let sl = &c.slots[s as usize];
        if (sl.cx, sl.cz) == (0, 0) {
            // right-hand column of chunk (0,0)
            edge = Some((0..=CN).map(|j| c.scratch[(j * (CN + 1) + CN) * VWORDS + 1]).collect());
        }
        if (sl.cx, sl.cz) == (1, 0) {
            let left: Vec<u32> = (0..=CN).map(|j| c.scratch[(j * (CN + 1)) * VWORDS + 1]).collect();
            assert_eq!(edge.as_ref().unwrap(), &left, "seam between chunks");
        }
    }
    assert_eq!(n, SLOTS);
    assert_eq!(c.counts(), (SLOTS as u32, SLOTS as u32));
    // moving one chunk invalidates exactly one column
    c.recenter(10.0 + CHUNK, 10.0);
    let mut m = 0;
    while c.gen_next(&w) >= 0 {
        m += 1;
    }
    assert_eq!(m, CW as usize);
    assert!(c.slot(0, 0).is_some());
    assert!(c.slot(-CR, 0).is_none());
    assert!(c.grid_indices.iter().all(|&i| (i as usize) < VERTS));
}

#[test]
fn player_walks_and_stays_on_the_ground() {
    let mut g = Game::new(SEED);
    let start = g.player.pos;
    drive(&mut g, 600, |i, _| {
        i[IN_MY] = 1.0;
        i[IN_SPRINT] = 1.0;
    });
    let p = g.player.pos;
    assert!((p - start).len() > 20.0, "player barely moved: {:?}", p - start);
    assert!(p.y >= g.world.height(p.x, p.z) - 1e-3);
    assert!(all_finite(&g.uniforms) && all_finite(&g.hud) && all_finite(&g.inst_out));
    assert!(!g.draw_list.is_empty());
}

#[test]
fn rover_can_be_boarded_driven_and_left() {
    let mut g = Game::new(SEED);
    g.player.pos = g.rovers[0].pos + v3(3.0, 0.0, 0.0);
    drive(&mut g, 2, |i, f| i[IN_INTERACT] = if f == 1 { 1.0 } else { 0.0 });
    assert_eq!(g.mode, Mode::Drive(0));
    let start = g.rovers[0].pos;
    drive(&mut g, 900, |i, _| {
        i[IN_MY] = 1.0;
        i[IN_MX] = 0.2;
    });
    let r = g.rovers[0];
    assert!((r.pos - start).len() > 60.0, "rover moved {}", (r.pos - start).len());
    assert!(r.pos.is_finite() && r.vel.is_finite());
    assert!(r.pos.y >= g.world.height(r.pos.x, r.pos.z) - 1e-3);
    assert!(r.vel.len() < 60.0);
    drive(&mut g, 1, |i, _| i[IN_INTERACT] = 1.0);
    assert_eq!(g.mode, Mode::Foot);
    assert!((g.player.pos - g.rovers[0].pos).len() < 6.0);
}

#[test]
fn hostile_input_cannot_break_the_simulation() {
    let mut g = Game::new(SEED);
    let bad = [f32::NAN, f32::INFINITY, -f32::INFINITY, 1e38, -1e38, f32::MIN_POSITIVE];
    for round in 0..200 {
        for k in 0..IN_LEN {
            g.input[k] = bad[(round + k) % bad.len()];
        }
        g.frame(bad[round % bad.len()]);
        g.chunks.gen_next(&g.world);
        assert!(g.player.pos.is_finite(), "round {round}");
        assert!(all_finite(&g.uniforms), "round {round}");
        assert!(all_finite(&g.hud), "round {round}");
        assert!(all_finite(&g.inst_out), "round {round}");
    }
}

#[test]
fn world_edge_is_enforced() {
    let mut g = Game::new(SEED);
    g.player.pos = v3(WORLD_LIMIT + 500.0, 0.0, -WORLD_LIMIT - 500.0);
    drive(&mut g, 2, |_, _| {});
    assert!(g.player.pos.x <= WORLD_LIMIT && g.player.pos.z >= -WORLD_LIMIT);
}

#[test]
fn oxygen_runs_out_and_the_player_is_rescued() {
    let mut g = Game::new(SEED);
    g.player.pos = v3(2000.0, 0.0, 2000.0);
    g.player.pos.y = g.world.height(2000.0, 2000.0);
    g.o2 = 0.001;
    g.crystals = 9;
    drive(&mut g, 400, |_, _| {});
    assert!((g.player.pos - g.respawn).len() < 3.0);
    assert_eq!(g.crystals, 4);
    assert!(g.o2 > 0.9);
}

#[test]
fn relay_mission_loop() {
    let mut g = Game::new(SEED);
    drive(&mut g, 2, |_, _| {});
    let target = g.objective.expect("an objective relay should be found");
    assert_eq!(target.kind, SiteKind::Relay);
    g.player.pos = target.local(galatea::sites::CONSOLE_LOCAL.0, 0.4, galatea::sites::CONSOLE_LOCAL.1 + 1.0);
    drive(&mut g, 3, |i, f| i[IN_INTERACT] = if f == 2 { 1.0 } else { 0.0 });
    assert_eq!(g.credits, RELAY_REWARD);
    assert!(g.relays.contains(&target.id()));
    drive(&mut g, 2, |_, _| {});
    assert_ne!(g.objective.map(|o| o.id()), Some(target.id()));
    // a second press must not pay twice
    drive(&mut g, 3, |i, _| i[IN_INTERACT] = 1.0);
    assert_eq!(g.credits, RELAY_REWARD);
}

#[test]
fn terminal_sells_and_upgrades() {
    let mut g = Game::new(SEED);
    let home = g.world.site(0, 0);
    g.player.pos = home.local(galatea::sites::TERMINAL_LOCAL.0, 0.0, galatea::sites::TERMINAL_LOCAL.1);
    g.crystals = 20;
    drive(&mut g, 2, |i, f| i[IN_INTERACT] = if f == 1 { 1.0 } else { 0.0 });
    assert_eq!((g.crystals, g.credits), (0, 20 * CRYSTAL_VALUE));
    drive(&mut g, 1, |i, _| i[IN_UPGRADE] = 1.0);
    assert_eq!((g.upgrade, g.credits), (1, 200));
    drive(&mut g, 1, |i, _| i[IN_UPGRADE] = 1.0);
    assert_eq!((g.upgrade, g.credits), (1, 200), "cannot afford level 2");
}

#[test]
fn save_round_trips() {
    let mut g = Game::new(SEED);
    drive(&mut g, 120, |i, _| i[IN_MY] = 1.0);
    g.credits = 1234;
    g.crystals = 7;
    g.upgrade = 3;
    g.collected = vec![5, 0x8000_0001, 77];
    g.relays = vec![42];
    let n = g.save();
    let blob = g.save_buf.clone();
    let pos = g.player.pos;

    let mut h = Game::new(SEED);
    h.save_buf = blob.clone();
    assert!(h.load(n));
    assert_eq!((h.credits, h.crystals, h.upgrade), (1234, 7, 3));
    assert_eq!(h.collected, vec![5, 0x8000_0001, 77]);
    assert_eq!(h.relays, vec![42]);
    assert!((h.player.pos - pos).len() < 0.5);
    drive(&mut h, 30, |_, _| {});
    assert!(h.player.pos.is_finite());

    // wrong seed is refused
    let mut other = Game::new(SEED + 1);
    other.save_buf = blob;
    assert!(!other.load(n));
}

#[test]
fn corrupt_saves_are_rejected_without_side_effects() {
    let mut g = Game::new(SEED);
    g.credits = 5;
    let n = g.save();
    let good = g.save_buf.clone();
    let try_load = |blob: Vec<u32>, len: usize| {
        let mut h = Game::new(SEED);
        h.credits = 99;
        h.save_buf = blob;
        let ok = h.load(len);
        if !ok {
            assert_eq!(h.credits, 99, "rejected load must not change state");
        }
        ok
    };
    assert!(try_load(good.clone(), n));
    assert!(!try_load(good.clone(), n - 1));
    assert!(!try_load(good.clone(), n + 1));
    assert!(!try_load(vec![], 0));
    assert!(!try_load(good.clone(), usize::MAX));
    for (idx, val) in [
        (0, 0u32),
        (1, 99),
        (5, 1000),
        (6, f32::NAN.to_bits()),
        (7, f32::INFINITY.to_bits()),
        (8, 1e9f32.to_bits()),
        (14, (-0.5f32).to_bits()),
        (15, 7.0f32.to_bits()),
        (20, u32::MAX),
        (21, 1),
    ] {
        let mut bad = good.clone();
        bad[idx] = val;
        assert!(!try_load(bad, n), "word {idx} = {val:#x} should be rejected");
    }
    // pseudo-random garbage never panics
    let mut x = 0x1234_5678u32;
    for _ in 0..500 {
        let mut bad = good.clone();
        for _ in 0..3 {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            let i = x as usize % bad.len();
            bad[i] = x.rotate_left(7);
        }
        let mut h = Game::new(SEED);
        h.save_buf = bad;
        if h.load(n) {
            h.input[IN_ASPECT] = 1.5;
            h.frame(0.016);
            assert!(h.player.pos.is_finite() && all_finite(&h.uniforms));
        }
    }
}

#[test]
fn id_lists_are_capped() {
    let mut g = Game::new(SEED);
    g.collected = (1..=MAX_IDS as u32).collect();
    g.relays = (1..=MAX_RELAYS as u32).collect();
    let n = g.save();
    assert_eq!(n, MAX_WORDS);
    let blob = g.save_buf.clone();
    let mut h = Game::new(SEED);
    h.save_buf = blob;
    assert!(h.load(n));    assert_eq!((h.collected.len(), h.relays.len()), (MAX_IDS, MAX_RELAYS));
}

// ---- regressions found by adversarial review

#[test]
fn hash_has_no_mirror_symmetry() {
    use galatea::noise::hash;
    let mut same = 0;
    let mut n = 0;
    for s in [0u32, 1, SEED, u32::MAX] {
        for z in (-101..=101i32).step_by(2) {
            for x in (-101..=101i32).step_by(2) {
                n += 1;
                same += (hash(x, z, s) == hash(-x, -z, s)) as u32;
            }
        }
    }
    assert!(same < 4, "{same} of {n} odd lattice points hash like their mirror image");
    let w = World::new(SEED);
    let (a, b) = (w.site(1, 1), w.site(-1, -1));
    assert!(a.rot != b.rot || a.kind != b.kind, "sites mirrored through the origin");
}

#[test]
fn crystal_ids_are_unique_across_the_world() {
    let lim = (WORLD_LIMIT / CHUNK) as i32 + 1;
    let mut seen = std::collections::HashSet::new();
    for cz in -lim..=lim {
        for cx in -lim..=lim {
            let id = chunk_crystal_id(cx, cz);
            assert!(id & 0x8000_0000 != 0);
            assert!(seen.insert(id), "chunk crystal id collision at {cx},{cz}");
        }
    }
    let w = World::new(SEED);
    let cells = (WORLD_LIMIT / SITE_CELL) as i32;
    for cz in -cells..=cells {
        for cx in -cells..=cells {
            let s = w.site(cx, cz);
            if s.kind == SiteKind::Wreck {
                for (_, id) in galatea::sites::wreck_crystals(&s, SEED) {
                    assert!(id != 0 && id & 0x8000_0000 == 0);
                    assert!(seen.insert(id), "wreck crystal id collision at {cx},{cz}");
                }
            }
        }
    }
}

#[test]
fn physics_ground_is_the_rendered_mesh() {
    let w = World::new(SEED);
    let mut c = Chunks::new();
    c.recenter(2743.0, 1450.0); // a knife ridge the 3 m grid cannot resolve
    let center = c.center.unwrap();
    loop {
        let s = c.gen_next(&w);
        if s < 0 {
            break;
        }
        let sl = &c.slots[s as usize];
        if (sl.cx, sl.cz) != center {
            continue;
        }
        let (ox, oz) = (sl.cx as f32 * CHUNK, sl.cz as f32 * CHUNK);
        let hv = |i: usize, j: usize| f32::from_bits(c.scratch[(j * (CN + 1) + i) * VWORDS + 1]);
        for k in 0..4000 {
            let (u, v) = ((k as f32 * 0.6180) % 1.0, (k as f32 * 0.7548) % 1.0);
            let (fx, fz) = (u * (CN as f32 - 0.001), v * (CN as f32 - 0.001));
            let (i, j) = (fx as usize, fz as usize);
            let (lu, lv) = (fx - i as f32, fz - j as f32);
            let (a, b, cc, d) = (hv(i, j), hv(i + 1, j), hv(i, j + 1), hv(i + 1, j + 1));
            let mesh = if lu + lv <= 1.0 { a + (b - a) * lu + (cc - a) * lv } else { d + (cc - d) * (1.0 - lu) + (b - d) * (1.0 - lv) };
            let phys = w.height(ox + fx * CS, oz + fz * CS);
            assert!((mesh - phys).abs() < 0.02, "physics {phys} vs mesh {mesh} at cell {i},{j}");
        }
        return;
    }
    panic!("centre chunk was never generated");
}

#[test]
fn motion_is_smooth_at_high_refresh_rates() {
    for hz in [30.0f32, 144.0, 240.0, 1000.0] {
        let mut g = Game::new(SEED);
        let mut still = 0;
        for f in 0..400 {
            g.input = [0.0; IN_LEN];
            g.input[IN_ASPECT] = 1.6;
            g.input[IN_MY] = 1.0;
            let before = g.player.pos;
            g.frame(1.0 / hz);
            if f > 100 && (g.player.pos - before).len() == 0.0 {
                still += 1;
            }
        }
        assert_eq!(still, 0, "{still} frozen frames at {hz} Hz");
    }
}

#[test]
fn objective_follows_the_player() {
    let mut g = Game::new(SEED);
    drive(&mut g, 2, |_, _| {});
    let first = g.objective.unwrap().id();
    g.player.pos = v3(15_000.0, 0.0, 9_000.0);
    drive(&mut g, 400, |_, _| {});
    let o = g.objective.unwrap();
    assert_ne!(o.id(), first);
    assert!(((o.x - 15_000.0).powi(2) + (o.z - 9_000.0).powi(2)).sqrt() < 3_000.0);
}

#[test]
fn recall_never_parks_inside_a_building() {
    let home = World::new(SEED).site(0, 0);
    for k in 0..16 {
        let a = k as f32 / 16.0 * TAU;
        for yaw in [0.0f32, 1.5, 3.0, 4.5] {
            let mut g = Game::new(SEED);
            g.player.pos = home.local(a.cos() * 11.0, 0.0, a.sin() * 11.0);
            g.cam_yaw = yaw;
            // plain frames: this test does not need terrain chunks streamed in
            g.input[IN_ASPECT] = 1.6;
            g.frame(1.0 / 60.0);
            g.input[IN_RECALL] = 1.0;
            g.frame(1.0 / 60.0);
            let r = g.rovers[0].pos;
            let d = ((r.x - home.x).powi(2) + (r.z - home.z).powi(2)).sqrt();
            assert!(d >= 9.3 + 2.0 - 1e-3, "rover parked {d} m from the dome centre");
            assert!((r - g.player.pos).len() < 30.0);
        }
    }
}

#[test]
fn held_keys_act_once() {
    let mut g = Game::new(SEED);
    let home = g.world.site(0, 0);
    g.player.pos = home.local(galatea::sites::TERMINAL_LOCAL.0, 0.0, galatea::sites::TERMINAL_LOCAL.1);
    g.credits = 100_000;
    drive(&mut g, 30, |i, _| i[IN_UPGRADE] = 1.0);
    assert_eq!(g.upgrade, 1, "a held key must not buy every level");
    g.player.pos = g.rovers[0].pos + v3(3.0, 0.0, 0.0);
    drive(&mut g, 30, |i, _| i[IN_INTERACT] = 1.0);
    assert_eq!(g.mode, Mode::Drive(0), "a held key must not toggle in and out");
    // paused frames do not swallow or invent presses
    g.input[IN_INTERACT] = 0.0;
    g.frame(0.0);
    g.input[IN_INTERACT] = 1.0;
    g.frame(0.0);
    assert_eq!(g.mode, Mode::Drive(0));
}

#[test]
fn relays_never_pay_twice_and_loads_are_sanitised() {
    let mut g = Game::new(SEED);
    g.relays = (1..=MAX_RELAYS as u32 - 1).collect();
    drive(&mut g, 2, |_, _| {});
    let t = g.objective.unwrap();
    let at = t.local(galatea::sites::CONSOLE_LOCAL.0, 0.4, galatea::sites::CONSOLE_LOCAL.1 + 1.0);
    g.player.pos = at;
    drive(&mut g, 3, |i, f| i[IN_INTERACT] = if f == 2 { 1.0 } else { 0.0 });
    assert_eq!(g.credits, RELAY_REWARD);
    assert_eq!(g.relays[0], 1, "old relays are never forgotten");

    // a blob claiming a huge altitude, duplicate ids and zero ids
    let mut g = Game::new(SEED);
    g.collected = vec![7, 7, 0, 9];
    g.relays = vec![3, 3];
    let n = g.save();
    g.save_buf[7] = 19_000.0f32.to_bits();
    let blob = g.save_buf.clone();
    let mut h = Game::new(SEED);
    h.save_buf = blob;
    assert!(h.load(n));
    assert_eq!((h.collected.clone(), h.relays.clone()), (vec![7, 9], vec![3]));
    assert!(h.player.pos.y - h.world.height(h.player.pos.x, h.player.pos.z) <= 30.01);
}

#[test]
fn seeds_near_the_integer_limits_work() {
    for seed in [u32::MAX, u32::MAX - 1, 0, 0x8000_0000] {
        let mut g = Game::new(seed);
        drive(&mut g, 3, |i, _| i[IN_MY] = 1.0);
        assert!(g.player.pos.is_finite());
    }
}
