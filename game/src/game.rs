//! Game state, rules, camera and per-frame render data.
use crate::chunk::*;
use crate::math::*;
use crate::mesh::*;
use crate::physics::*;
use crate::sites::*;
use crate::world::*;

pub const MAX_ROVERS: usize = 8;
pub const IN_LEN: usize = 16;
pub const UNI_LEN: usize = 80;
pub const HUD_LEN: usize = 128;
pub const HUD_SITES: usize = 32;
pub const HUD_MAX_SITES: usize = 24;
/// Remembered crystal ids. When full the oldest is forgotten, i.e. that crystal regrows.
pub const MAX_IDS: usize = 4096;
/// Activated relays. Larger than the number of relays that fit inside the world limit,
/// so a relay is never forgotten and can never pay out twice.
pub const MAX_RELAYS: usize = 16384;
pub const DAY_LEN: f32 = 600.0;
pub const MAX_UPGRADE: u32 = 5;
pub const CRYSTAL_VALUE: u32 = 25;
pub const RELAY_REWARD: u32 = 200;
/// Horizon bend: y -= d^2 * CURV_K. Galatea is tiny, so the ground visibly falls away.
pub const CURV_K: f32 = 1.0 / (2.0 * 4500.0);
pub const SHADOW_EXTENT: f32 = 110.0;
pub const SHADOW_RES: f32 = 2048.0;
/// Neptune never moves in the sky (the moon is tidally locked): it hangs in the north.
pub const NEPTUNE_DIR: V3 = v3(0.3538, 0.5560, -0.7521);
pub const NEPTUNE_ANG: f32 = 0.40;

// input slots (written by the host each frame)
pub const IN_MX: usize = 0;
pub const IN_MY: usize = 1;
pub const IN_LOOK_X: usize = 2;
pub const IN_LOOK_Y: usize = 3;
pub const IN_JUMP: usize = 4;
pub const IN_SPRINT: usize = 5;
pub const IN_INTERACT: usize = 6;
pub const IN_UPGRADE: usize = 7;
pub const IN_RECALL: usize = 8;
pub const IN_ASPECT: usize = 9;
pub const IN_ZOOM: usize = 10;
pub const IN_LIGHT: usize = 11;

// messages shown as toasts by the host
pub const MSG_CRYSTAL: u32 = 1;
pub const MSG_RELAY: u32 = 2;
pub const MSG_SOLD: u32 = 3;
pub const MSG_UPGRADE: u32 = 4;
pub const MSG_NO_CREDITS: u32 = 5;
pub const MSG_O2_LOW: u32 = 6;
pub const MSG_RESCUED: u32 = 7;
pub const MSG_RECALLED: u32 = 8;
pub const MSG_RECALL_WAIT: u32 = 9;
pub const MSG_EDGE: u32 = 10;
pub const MSG_REFILLED: u32 = 11;
pub const MSG_MAXED: u32 = 12;

pub const SND_PICKUP: u32 = 1;
pub const SND_RELAY: u32 = 2;
pub const SND_THUD: u32 = 4;
pub const SND_JET: u32 = 8;
pub const SND_SELL: u32 = 16;
pub const SND_DENY: u32 = 32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Foot,
    Drive(usize),
}

pub struct Game {
    pub world: World,
    pub chunks: Chunks,
    pub meshes: Meshes,
    pub batches: Batches,
    pub player: Player,
    pub rovers: [Rover; MAX_ROVERS],
    pub mode: Mode,
    pub cam_yaw: f32,
    pub cam_pitch: f32,
    pub cam_dist: f32,
    pub cam_pos: V3,
    pub cam_target: V3,
    look_idle: f32,
    pub time: f32,
    pub tod: f32,
    prev_keys: [bool; 4],
    pub credits: u32,
    pub crystals: u32,
    pub upgrade: u32,
    pub o2: f32,
    pub fuel: f32,
    pub collected: Vec<u32>,
    pub relays: Vec<u32>,
    pub objective: Option<Site>,
    objective_retry: f32,
    pub respawn: V3,
    pub input: [f32; IN_LEN],
    pub uniforms: [f32; UNI_LEN],
    pub hud: [f32; HUD_LEN],
    pub inst_out: Vec<f32>,
    pub inst_ranges: [u32; (MESH_COUNT + 1) * 2],
    pub draw_list: Vec<u32>,
    colliders: Vec<Collider>,
    cols_foot: Vec<Collider>,
    near_sites: Vec<Site>,
    msg_seq: u32,
    msg_id: u32,
    msg_param: f32,
    sound: u32,
    pub headlight: bool,
    recall_cd: f32,
    dead: f32,
    o2_warned: bool,
    edge_cd: f32,
    prompt: u32,
    speed: f32,
    pub save_buf: Vec<u32>,
}

fn push_id(v: &mut Vec<u32>, id: u32, cap: usize, evict: bool) {
    if v.contains(&id) {
        return;
    }
    if v.len() >= cap {
        if !evict {
            return;
        }
        v.remove(0);
    }
    v.push(id);
}

fn dist_xz(a: V3, b: V3) -> f32 {
    ((a.x - b.x) * (a.x - b.x) + (a.z - b.z) * (a.z - b.z)).sqrt()
}

impl Game {
    pub fn new(seed: u32) -> Game {
        let world = World::new(seed);
        let home = world.site(0, 0);
        let spawn = home.local(4.5, 0.0, 15.0);
        let mut rovers = [Rover::EMPTY; MAX_ROVERS];
        rovers[0] = Rover::parked(0, home.local(17.0, 0.0, 19.0), home.rot + 0.6);
        let mut g = Game {
            world,
            chunks: Chunks::new(),
            meshes: Meshes::build(),
            batches: Batches::new(),
            player: Player {
                pos: spawn,
                vel: V3::ZERO,
                yaw: home.rot + PI,
                grounded: true,
                phase: 0.0,
                air: 0.0,
                jet: false,
            },
            rovers,
            mode: Mode::Foot,
            cam_yaw: home.rot + PI,
            cam_pitch: 0.22,
            cam_dist: 7.0,
            cam_pos: spawn + v3(0.0, 4.0, 8.0),
            cam_target: spawn,
            look_idle: 0.0,
            time: 0.0,
            tod: 0.07,
            prev_keys: [false; 4],
            credits: 0,
            crystals: 0,
            upgrade: 0,
            o2: 1.0,
            fuel: 1.0,
            collected: Vec::new(),
            relays: Vec::new(),
            objective: None,
            objective_retry: 0.0,
            respawn: spawn,
            input: [0.0; IN_LEN],
            uniforms: [0.0; UNI_LEN],
            hud: [0.0; HUD_LEN],
            inst_out: Vec::new(),
            inst_ranges: [0; (MESH_COUNT + 1) * 2],
            draw_list: Vec::new(),
            colliders: Vec::new(),
            cols_foot: Vec::new(),
            near_sites: Vec::new(),
            msg_seq: 0,
            msg_id: 0,
            msg_param: 0.0,
            sound: 0,
            headlight: false,
            recall_cd: 0.0,
            dead: 0.0,
            o2_warned: false,
            edge_cd: 0.0,
            prompt: 0,
            speed: 0.0,
            save_buf: Vec::new(),
        };
        g.settle();
        g
    }

    /// Put every body on the ground and aim the camera; used after new game and load.
    pub fn settle(&mut self) {
        let p = &mut self.player;
        p.pos.y = p.pos.y.max(self.world.height(p.pos.x, p.pos.z));
        for r in self.rovers.iter_mut().filter(|r| r.active) {
            r.pos.y = self.world.height(r.pos.x, r.pos.z);
            r.vel = V3::ZERO;
            r.grounded = true;
        }
        self.cam_target = self.focus() + v3(0.0, 1.7, 0.0);
        self.cam_pos = self.cam_target - self.look_dir() * self.cam_dist;
        self.prev_keys = [false; 4];
        self.dead = 0.0;
        self.objective = None;
        self.objective_retry = 0.0;
    }

    /// Clears per-session timers and latches (used when a save is applied).
    pub fn reset_transients(&mut self) {
        self.recall_cd = 0.0;
        self.edge_cd = 0.0;
        self.o2_warned = false;
        self.look_idle = 0.0;
        self.prev_keys = [false; 4];
    }

    /// A point near `around` where a body of `radius` overlaps no collider, preferring
    /// heading `yaw` and the shortest distance. Falls back to the preferred point.
    fn free_spot(&self, around: V3, yaw: f32, radius: f32, dists: &[f32]) -> V3 {
        const TURNS: [f32; 8] = [0.0, 0.785, -0.785, 1.571, -1.571, 2.356, -2.356, PI];
        for &d in dists {
            for t in TURNS {
                let p = around + fwd(yaw + t) * d;
                let clear = self.colliders.iter().all(|c| {
                    let rr = c.r + radius;
                    (p.x - c.x) * (p.x - c.x) + (p.z - c.z) * (p.z - c.z) >= rr * rr
                });
                if clear {
                    return p;
                }
            }
        }
        around + fwd(yaw) * dists[0]
    }

    pub fn focus(&self) -> V3 {
        match self.mode {
            Mode::Foot => self.player.pos,
            Mode::Drive(i) => self.rovers[i].pos,
        }
    }

    fn look_dir(&self) -> V3 {
        let (s, c) = self.cam_pitch.sin_cos();
        fwd(self.cam_yaw) * c + v3(0.0, -s, 0.0)
    }

    fn say(&mut self, id: u32, param: f32) {
        self.msg_id = id;
        self.msg_param = param;
        self.msg_seq = self.msg_seq.wrapping_add(1);
    }

    pub fn upgrade_cost(&self) -> u32 {
        300 * (self.upgrade + 1)
    }
    fn cap_scale(&self) -> f32 {
        1.0 + 0.15 * self.upgrade as f32
    }
    fn rover_speed(&self) -> f32 {
        ROVER_BASE_SPEED * (1.0 + 0.08 * self.upgrade as f32)
    }

    pub fn frame(&mut self, dt_in: f32) {
        let dt = sane(dt_in, 0.0, 0.1);
        let inp = self.input;
        let live = dt > 0.0 && self.dead <= 0.0;
        let pressed = |i: usize| inp[i] > 0.5;
        // one-shot actions fire on the rising edge, even if the host keeps the key held
        let mut hit = [false; 4];
        for (k, slot) in [IN_INTERACT, IN_UPGRADE, IN_RECALL, IN_LIGHT].into_iter().enumerate() {
            let down = pressed(slot);
            hit[k] = down && !self.prev_keys[k];
            if dt > 0.0 {
                self.prev_keys[k] = down;
            }
        }
        self.sound = 0;
        self.time = (self.time + dt) % 36_000.0;
        self.tod = (self.tod + dt / DAY_LEN).fract();
        self.recall_cd = (self.recall_cd - dt).max(0.0);
        self.edge_cd = (self.edge_cd - dt).max(0.0);

        // ---- camera look
        let lx = sane(inp[IN_LOOK_X], -4000.0, 4000.0);
        let ly = sane(inp[IN_LOOK_Y], -4000.0, 4000.0);
        if dt > 0.0 {
            self.cam_yaw = wrap_angle(self.cam_yaw + lx * 0.0025);
            self.cam_pitch = (self.cam_pitch + ly * 0.0025).clamp(-1.15, 1.35);
            self.cam_dist = (self.cam_dist * (1.0 + sane(inp[IN_ZOOM], -1.0, 1.0) * 0.12)).clamp(3.0, 28.0);
            self.look_idle = if lx != 0.0 || ly != 0.0 { 0.0 } else { self.look_idle + dt };
        }

        // ---- world around the player
        self.batches.clear();
        self.colliders.clear();
        self.near_sites.clear();
        let focus = self.focus();
        let home = self.world.site_at(focus.x, focus.z);
        // 5x5 cells: tall structures must already exist when they come over the horizon
        for dz in -2..=2 {
            for dx in -2..=2 {
                let s = self.world.site(home.cx + dx, home.cz + dz);
                if s.kind != SiteKind::None {
                    self.near_sites.push(s);
                }
            }
        }
        for i in 0..self.near_sites.len() {
            let s = self.near_sites[i];
            let d = dist_xz(focus, s.pos());
            let ctx = SiteCtx {
                time: self.time,
                activated: self.relays.contains(&s.id()),
                collected: &self.collected,
                seed: self.world.seed,
                inst: d < 1000.0,
                col: d < 150.0,
            };
            build_site(&mut self.batches, &mut self.colliders, &s, &ctx);
        }
        self.manage_site_rovers(focus);
        let (pcx, pcz) = chunk_of(focus.x, focus.z);
        for dz in -1..=1 {
            for dx in -1..=1 {
                if let Some(s) = self.chunks.slot(pcx + dx, pcz + dz) {
                    for p in s.props.iter().filter(|p| p.col_r > 0.0) {
                        self.colliders.push(Collider { x: p.pos.x, z: p.pos.z, r: p.col_r, top: p.col_top });
                    }
                }
            }
        }
        self.cols_foot.clear();
        self.cols_foot.extend_from_slice(&self.colliders);
        for r in self.rovers.iter().filter(|r| r.active) {
            self.cols_foot.push(Collider { x: r.pos.x, z: r.pos.z, r: 1.7, top: r.pos.y + 2.1 });
        }

        // ---- simulation
        let ctl = Ctl {
            mx: if live { sane(inp[IN_MX], -1.0, 1.0) } else { 0.0 },
            my: if live { sane(inp[IN_MY], -1.0, 1.0) } else { 0.0 },
            jump: live && pressed(IN_JUMP),
            sprint: live && pressed(IN_SPRINT),
            cam_yaw: self.cam_yaw,
            jet_drain: 0.2 / self.cap_scale(),
        };
        // Split the frame into equal slices of at most STEP. Every frame advances by exactly
        // its own dt, so motion stays smooth at any refresh rate (no accumulator beat).
        if dt > 0.0 {
            let n = (dt / STEP).ceil().clamp(1.0, 16.0);
            let h = dt / n;
            for _ in 0..n as u32 {
                self.step_once(&ctl, h);
            }
        }
        self.enforce_world_edge();

        if live {
            self.interact(hit[0], hit[1], hit[2]);
            if hit[3] {
                self.headlight = !self.headlight;
            }
            self.pickups();
        }
        self.life_support(dt);
        self.update_objective(dt);
        self.update_camera(dt);
        self.chunks.recenter(self.cam_pos.x, self.cam_pos.z);

        // ---- render data
        let aspect = sane(inp[IN_ASPECT], 0.2, 8.0).max(0.2);
        let (vp, shadow_center) = self.fill_uniforms(aspect);
        self.emit_dynamic();
        self.cull_and_emit_props(&vp, shadow_center);
        self.pack_instances();
        self.fill_hud();
    }

    fn manage_site_rovers(&mut self, focus: V3) {
        for i in 1..MAX_ROVERS {
            let r = self.rovers[i];
            if r.active && self.mode != Mode::Drive(i) && dist_xz(r.pos, focus) > 1100.0 {
                self.rovers[i].active = false;
            }
        }
        for k in 0..self.near_sites.len() {
            let s = self.near_sites[k];
            if s.kind != SiteKind::Outpost || dist_xz(s.pos(), focus) > 700.0 {
                continue;
            }
            let id = s.id();
            if self.rovers.iter().any(|r| r.active && r.site_id == id) {
                continue;
            }
            if let Some(slot) = (1..MAX_ROVERS).find(|&i| !self.rovers[i].active) {
                let p = s.local(PAD_LOCAL.0, 0.0, PAD_LOCAL.1);
                self.rovers[slot] = Rover::parked(id, p, s.rot);
            }
        }
    }

    fn step_once(&mut self, ctl: &Ctl, h: f32) {
        let top = self.rover_speed();
        let mut thud = false;
        if self.mode == Mode::Foot {
            let mut fuel = self.fuel;
            thud |= player_step(&self.world, &self.cols_foot, &mut self.player, ctl, h, &mut fuel);
            self.fuel = fuel;
            if self.player.jet {
                self.sound |= SND_JET;
            }
        }
        for i in 0..MAX_ROVERS {
            if !self.rovers[i].active {
                continue;
            }
            let driven = self.mode == Mode::Drive(i);
            let c = if driven {
                DriveCtl { throttle: ctl.my, steer: ctl.mx, brake: ctl.jump, boost: ctl.sprint }
            } else {
                DriveCtl { throttle: 0.0, steer: 0.0, brake: true, boost: false }
            };
            let r = &mut self.rovers[i];
            if !driven && r.grounded && r.vel.len() < 0.01 {
                continue;
            }
            let hard = rover_step(&self.world, &self.colliders, r, &c, h, top);
            if !r.pos.is_finite() || !r.vel.is_finite() {
                // never let a bad number poison the save or the renderer
                *r = Rover::parked(r.site_id, self.respawn + v3(5.0, 0.0, 0.0), 0.0);
                r.pos.y = self.world.height(r.pos.x, r.pos.z);
            }
            thud |= hard && driven;
        }
        if !self.player.pos.is_finite() || !self.player.vel.is_finite() {
            self.player.pos = self.respawn;
            self.player.vel = V3::ZERO;
        }
        if thud {
            self.sound |= SND_THUD;
        }
    }

    fn enforce_world_edge(&mut self) {
        let lim = WORLD_LIMIT;
        let mut hit = false;
        let mut clamp = |p: &mut V3, v: &mut V3| {
            if p.x.abs() > lim || p.z.abs() > lim {
                p.x = p.x.clamp(-lim, lim);
                p.z = p.z.clamp(-lim, lim);
                v.x = 0.0;
                v.z = 0.0;
                hit = true;
            }
        };
        clamp(&mut self.player.pos, &mut self.player.vel);
        for r in self.rovers.iter_mut().filter(|r| r.active) {
            clamp(&mut r.pos, &mut r.vel);
        }
        if hit && self.edge_cd <= 0.0 {
            self.edge_cd = 4.0;
            self.say(MSG_EDGE, 0.0);
        }
    }

    fn interact(&mut self, use_key: bool, upgrade_key: bool, recall_key: bool) {
        self.prompt = 0;
        match self.mode {
            Mode::Drive(i) => {
                self.prompt = 4;
                if use_key {
                    let r = self.rovers[i];
                    // never step out into a wall: try right, left, behind, ahead, then further out
                    let mut p = self.free_spot(r.pos, r.yaw + PI * 0.5, 0.45, &[2.9, 4.5, 7.0]);
                    p.y = self.world.height(p.x, p.z).max(r.pos.y);
                    self.player.pos = p;
                    self.player.vel = v3(r.vel.x, 0.0, r.vel.z) * 0.5;
                    self.player.yaw = r.yaw;
                    self.player.grounded = false;
                    self.player.air = 0.0;
                    self.mode = Mode::Foot;
                }
            }
            Mode::Foot => {
                let pp = self.player.pos;
                // (distance, prompt, index)
                let mut best: Option<(f32, u32, usize)> = None;
                let mut consider = |d: f32, max: f32, prompt: u32, idx: usize| {
                    if d < max && best.map_or(true, |b| d < b.0) {
                        best = Some((d, prompt, idx));
                    }
                };
                for (i, r) in self.rovers.iter().enumerate().filter(|(_, r)| r.active) {
                    consider((r.pos - pp).len(), 4.6, 1, i);
                }
                for (i, s) in self.near_sites.iter().enumerate() {
                    match s.kind {
                        SiteKind::Outpost => {
                            let t = s.local(TERMINAL_LOCAL.0, 0.0, TERMINAL_LOCAL.1);
                            consider((t - pp).len(), 3.2, 2, i);
                        }
                        SiteKind::Relay if !self.relays.contains(&s.id()) => {
                            let t = s.local(CONSOLE_LOCAL.0, 0.4, CONSOLE_LOCAL.1);
                            consider((t - pp).len(), 3.6, 3, i);
                        }
                        _ => {}
                    }
                }
                if let Some((_, prompt, idx)) = best {
                    self.prompt = prompt;
                    if use_key {
                        match prompt {
                            1 => {
                                self.mode = Mode::Drive(idx);
                                self.player.vel = V3::ZERO;
                            }
                            2 => self.use_terminal(),
                            3 => {
                                let id = self.near_sites[idx].id();
                                push_id(&mut self.relays, id, MAX_RELAYS, false);
                                self.credits = self.credits.saturating_add(RELAY_REWARD);
                                self.objective = None;
                                self.objective_retry = 0.0;
                                self.sound |= SND_RELAY;
                                self.say(MSG_RELAY, RELAY_REWARD as f32);
                            }
                            _ => {}
                        }
                    }
                    if upgrade_key && prompt == 2 {
                        self.buy_upgrade();
                    }
                }
                if recall_key {
                    if self.recall_cd > 0.0 {
                        self.say(MSG_RECALL_WAIT, self.recall_cd.ceil());
                    } else {
                        // never drop the rover inside a building or boulder
                        let mut p = self.free_spot(pp, self.cam_yaw + PI * 0.5, 2.0, &[4.5, 7.5, 11.0, 16.0, 24.0]);
                        p.y = self.world.height(p.x, p.z);
                        self.rovers[0] = Rover::parked(0, p, self.cam_yaw);
                        self.recall_cd = 30.0;
                        self.say(MSG_RECALLED, 0.0);
                    }
                }
            }
        }
    }

    fn use_terminal(&mut self) {
        self.respawn = self.player.pos;
        self.o2 = 1.0;
        self.fuel = 1.0;
        if self.crystals > 0 {
            let earn = self.crystals.saturating_mul(CRYSTAL_VALUE);
            self.credits = self.credits.saturating_add(earn);
            self.crystals = 0;
            self.sound |= SND_SELL;
            self.say(MSG_SOLD, earn as f32);
        } else {
            self.say(MSG_REFILLED, 0.0);
        }
    }

    fn buy_upgrade(&mut self) {
        if self.upgrade >= MAX_UPGRADE {
            self.say(MSG_MAXED, 0.0);
            return;
        }
        let cost = self.upgrade_cost();
        if self.credits < cost {
            self.sound |= SND_DENY;
            self.say(MSG_NO_CREDITS, cost as f32);
            return;
        }
        self.credits -= cost;
        self.upgrade += 1;
        self.sound |= SND_SELL;
        self.say(MSG_UPGRADE, self.upgrade as f32);
    }

    fn pickups(&mut self) {
        let p = self.focus();
        let reach = if self.mode == Mode::Foot { 2.6 } else { 3.8 };
        let mut found: Vec<u32> = Vec::new();
        let (cx, cz) = chunk_of(p.x, p.z);
        for dz in -1..=1 {
            for dx in -1..=1 {
                if let Some(s) = self.chunks.slot(cx + dx, cz + dz) {
                    for pr in s.props.iter().filter(|q| q.crystal != 0) {
                        if (pr.pos - p).len() < reach && !self.collected.contains(&pr.crystal) {
                            found.push(pr.crystal);
                        }
                    }
                }
            }
        }
        for s in self.near_sites.iter().filter(|s| s.kind == SiteKind::Wreck) {
            if dist_xz(s.pos(), p) > 40.0 {
                continue;
            }
            for (pos, id) in wreck_crystals(s, self.world.seed) {
                if (pos - p).len() < reach && !self.collected.contains(&id) {
                    found.push(id);
                }
            }
        }
        for id in found {
            push_id(&mut self.collected, id, MAX_IDS, true);
            self.crystals = self.crystals.saturating_add(1);
            self.sound |= SND_PICKUP;
            self.say(MSG_CRYSTAL, self.crystals as f32);
        }
    }

    fn life_support(&mut self, dt: f32) {
        if self.dead > 0.0 {
            self.dead += dt;
            if self.dead >= 1.6 {
                self.mode = Mode::Foot;
                self.player.pos = self.respawn;
                self.player.pos.y = self.world.height(self.respawn.x, self.respawn.z);
                self.player.vel = V3::ZERO;
                self.player.grounded = true;
                self.o2 = 1.0;
                self.fuel = 1.0;
                self.crystals /= 2;
                self.dead = 0.0;
                self.o2_warned = false;
                self.say(MSG_RESCUED, 0.0);
            }
            return;
        }
        match self.mode {
            Mode::Drive(_) => {
                self.o2 = (self.o2 + dt * 0.12).min(1.0);
                self.fuel = (self.fuel + dt / 6.0).min(1.0);
            }
            Mode::Foot => {
                let p = self.player.pos;
                let sheltered = self
                    .near_sites
                    .iter()
                    .any(|s| s.kind == SiteKind::Outpost && dist_xz(s.pos(), p) < 34.0);
                if sheltered {
                    self.o2 = (self.o2 + dt * 0.25).min(1.0);
                } else {
                    self.o2 = (self.o2 - dt / (300.0 * self.cap_scale())).max(0.0);
                }
                if self.player.grounded {
                    self.fuel = (self.fuel + dt / 6.0).min(1.0);
                }
            }
        }
        if self.o2 < 0.2 && !self.o2_warned {
            self.o2_warned = true;
            self.say(MSG_O2_LOW, 0.0);
        } else if self.o2 > 0.3 {
            self.o2_warned = false;
        }
        if self.o2 <= 0.0 {
            self.dead = 1e-3;
        }
    }

    fn update_objective(&mut self, dt: f32) {
        if let Some(o) = self.objective {
            if self.relays.contains(&o.id()) {
                self.objective = None;
                self.objective_retry = 0.0;
            }
        }
        // rescan periodically so the goal follows the player across the map
        self.objective_retry -= dt;
        if self.objective_retry > 0.0 {
            return;
        }
        self.objective_retry = 5.0;
        let p = self.focus();
        let c = self.world.site_at(p.x, p.z);
        let max_cell = (WORLD_LIMIT / SITE_CELL) as i32 - 1;
        let mut best: Option<(f32, Site)> = None;
        for dz in -6..=6 {
            for dx in -6..=6 {
                let (cx, cz) = (c.cx + dx, c.cz + dz);
                if cx.abs() > max_cell || cz.abs() > max_cell {
                    continue;
                }
                let s = self.world.site(cx, cz);
                if s.kind != SiteKind::Relay || self.relays.contains(&s.id()) {
                    continue;
                }
                let d = dist_xz(s.pos(), p);
                if best.map_or(true, |b| d < b.0) {
                    best = Some((d, s));
                }
            }
        }
        self.objective = match (self.objective, best) {
            // hysteresis: only switch to a clearly nearer relay
            (Some(cur), Some((d, s))) if s.id() != cur.id() && d > 0.75 * dist_xz(cur.pos(), p) => Some(cur),
            (_, b) => b.map(|b| b.1),
        };
    }

    fn update_camera(&mut self, dt: f32) {
        let (focus, lift, min_dist) = match self.mode {
            Mode::Foot => (self.player.pos, 1.7, 0.0),
            Mode::Drive(i) => {
                let r = &self.rovers[i];
                let hv = v3(r.vel.x, 0.0, r.vel.z);
                // drift back behind the rover when the player leaves the mouse alone
                if self.look_idle > 1.4 && hv.len() > 4.0 && dt > 0.0 {
                    let want = hv.x.atan2(-hv.z);
                    let k = 1.0 - (-1.6 * dt).exp();
                    self.cam_yaw = wrap_angle(self.cam_yaw + wrap_angle(want - self.cam_yaw) * k);
                }
                (r.pos, 2.6, 4.0)
            }
        };
        self.speed = match self.mode {
            Mode::Foot => self.player.vel.len(),
            Mode::Drive(i) => self.rovers[i].vel.len(),
        };
        let want = focus + v3(0.0, lift, 0.0);
        if (want - self.cam_target).len() > 40.0 || dt <= 0.0 {
            self.cam_target = want;
        } else {
            self.cam_target = self.cam_target.lerp(want, 1.0 - (-22.0 * dt).exp());
        }
        let dist = self.cam_dist + min_dist;
        let mut pos = self.cam_target - self.look_dir() * dist;
        let ground = self.world.height(pos.x, pos.z) + 0.6;
        if pos.y < ground {
            pos.y = ground;
        }
        self.cam_pos = pos;
    }

    /// Fills the uniform block; returns the view-projection and the shadow focus point.
    fn fill_uniforms(&mut self, aspect: f32) -> (M4, V3) {
        let fov = 1.06 + (self.speed / 40.0).min(1.0) * 0.16;
        let proj = M4::perspective(fov, aspect, 0.3, 6000.0);
        let view = M4::look_at(self.cam_pos, self.cam_target, V3::UP);
        let vp = proj.mul(&view);
        let f = (self.cam_target - self.cam_pos).norm();
        let mut r = f.cross(V3::UP);
        if r.len() < 1e-4 {
            r = right(self.cam_yaw);
        }
        let r = r.norm();
        let u = r.cross(f);
        let th = (fov * 0.5).tan();

        let t = self.tod * TAU;
        let sun = v3(t.cos(), t.sin() * 0.9, t.sin() * 0.42).norm();
        let day = smoothstep(-0.06, 0.14, sun.y);
        let night = smoothstep(-0.04, -0.22, sun.y);
        let (key, key_col) = if sun.y > -0.05 {
            (sun, v3(1.0, 0.96, 0.88) * (1.9 * day))
        } else {
            (NEPTUNE_DIR, v3(0.22, 0.38, 0.9) * (0.42 * night))
        };
        let fog = v3(0.012, 0.018, 0.04).lerp(v3(0.10, 0.15, 0.30), day);

        // shadow map: orthographic box around the camera target, snapped to texels
        let center = self.cam_target;
        let lv = M4::look_at(key * 400.0, V3::ZERO, V3::UP);
        let texel = 2.0 * SHADOW_EXTENT / SHADOW_RES;
        let c = lv.point(center);
        let sx = (c.x / texel).round() * texel;
        let sy = (c.y / texel).round() * texel;
        let e = SHADOW_EXTENT;
        let lp = M4::ortho(sx - e, sx + e, sy - e, sy + e, -c.z - 500.0, -c.z + 500.0);
        let svp = lp.mul(&lv);

        let light_on = self.headlight ^ (day < 0.4);
        let (lpos, ldir, lrange, lcone) = match self.mode {
            Mode::Drive(i) => {
                let rv = &self.rovers[i];
                let ff = (fwd(rv.yaw) - rv.up * fwd(rv.yaw).dot(rv.up)).norm();
                (rv.pos + rv.up * 1.3 + ff * 2.2, (ff - rv.up * 0.12).norm(), 80.0, 0.78)
            }
            Mode::Foot => {
                let ff = fwd(self.player.yaw);
                (self.player.pos + v3(0.0, 1.75, 0.0) + ff * 0.3, (ff - V3::UP * 0.2).norm(), 30.0, 0.72)
            }
        };

        let fade = self.dead_fade();
        let (cam_pos, time) = (self.cam_pos, self.time);
        let un = &mut self.uniforms;
        un[0..16].copy_from_slice(&vp.0);
        un[16..32].copy_from_slice(&svp.0);
        let mut put = |o: usize, v: V3, w: f32| {
            un[o] = v.x;
            un[o + 1] = v.y;
            un[o + 2] = v.z;
            un[o + 3] = w;
        };
        put(32, cam_pos, time);
        put(36, r * (th * aspect), 0.0);
        put(40, u * th, 0.0);
        put(44, f, 0.0);
        put(48, key, CURV_K);
        put(52, key_col, 0.3 + 0.7 * day);
        put(56, NEPTUNE_DIR, NEPTUNE_ANG);
        put(60, fog, 1.0 / 470.0);
        put(64, lpos, if light_on { lrange } else { 0.0 });
        put(68, ldir, lcone);
        put(72, sun, day);
        put(76, v3(1.0 - day, fade, 0.0), 0.0);
        (vp, center)
    }

    fn dead_fade(&self) -> f32 {
        (self.dead / 1.5).clamp(0.0, 1.0)
    }

    fn emit_dynamic(&mut self) {
        let day = self.uniforms[75];
        let lights = self.headlight ^ (day < 0.4);
        if self.mode == Mode::Foot {
            emit_astronaut(&mut self.batches, &self.player, lights);
        }
        for (i, r) in self.rovers.iter().enumerate().filter(|(_, r)| r.active) {
            let driven = self.mode == Mode::Drive(i);
            emit_rover(&mut self.batches, r, driven && lights, driven && self.input[IN_JUMP] > 0.5, self.time);
        }
        if let Some(o) = self.objective {
            if dist_xz(o.pos(), self.focus()) > 45.0 {
                let m = M4::ts(o.pos() + v3(0.0, 700.0, 0.0), v3(1.3, 1400.0, 1.3));
                self.batches.put(MESH_COUNT, &m, BEAM);
            }
        }
    }

    fn cull_and_emit_props(&mut self, vp: &M4, shadow_center: V3) {
        // frustum side planes (Gribb-Hartmann), normalised
        let m = &vp.0;
        let row = |i: usize| [m[i], m[4 + i], m[8 + i], m[12 + i]];
        let (r0, r1, r3) = (row(0), row(1), row(3));
        let mut planes = [[0.0f32; 4]; 4];
        for (k, (rw, sgn)) in [(r0, 1.0), (r0, -1.0), (r1, 1.0), (r1, -1.0)].iter().enumerate() {
            let p = [r3[0] + sgn * rw[0], r3[1] + sgn * rw[1], r3[2] + sgn * rw[2], r3[3] + sgn * rw[3]];
            let l = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt().max(1e-9);
            planes[k] = [p[0] / l, p[1] / l, p[2] / l, p[3] / l];
        }
        let visible = |c: V3, rad: f32| planes.iter().all(|p| p[0] * c.x + p[1] * c.y + p[2] * c.z + p[3] > -rad);

        self.draw_list.clear();
        let cam = self.cam_pos;
        let time = self.time;
        for (i, s) in self.chunks.slots.iter().enumerate() {
            if !(s.valid && s.ready && self.chunks.in_window(s.cx, s.cz)) {
                continue;
            }
            let cx = (s.cx as f32 + 0.5) * CHUNK;
            let cz = (s.cz as f32 + 0.5) * CHUNK;
            let d2 = (cx - cam.x) * (cx - cam.x) + (cz - cam.z) * (cz - cam.z);
            let half = (s.ymax - s.ymin) * 0.5;
            let centre = v3(cx, s.ymin + half - d2 * CURV_K, cz);
            // generous radius: covers the diagonal, the height span and the bend across the chunk
            let rad = CHUNK * 0.71 + half + 2.0 * d2.sqrt() * CHUNK * 0.71 * CURV_K + 4.0;
            let mut flags = 0u32;
            if visible(centre, rad) {
                flags |= 1 << 16;
            }
            let sd = (cx - shadow_center.x).abs().max((cz - shadow_center.z).abs());
            if sd < SHADOW_EXTENT + CHUNK * 0.5 + 160.0 {
                flags |= 1 << 17;
            }
            self.draw_list.push(i as u32 | flags);
            // shadow casters must stay even when their chunk leaves the screen
            if flags == 0 || d2 > 460.0 * 460.0 {
                continue;
            }
            for p in &s.props {
                let pd2 = (p.pos.x - cam.x).powi(2) + (p.pos.z - cam.z).powi(2);
                if p.crystal != 0 {
                    if !self.collected.contains(&p.crystal) && pd2 < 400.0 * 400.0 {
                        crystal_instances(&mut self.batches, p.pos, p.yaw, p.color, time, p.crystal);
                    }
                    continue;
                }
                // small stones only matter up close
                let reach = 90.0 + p.scale.x * 110.0;
                if pd2 > reach * reach {
                    continue;
                }
                let mm = M4::yaw_at(p.pos, p.yaw).mul(&M4::scale(p.scale));
                self.batches.put(p.mesh, &mm, [p.color[0], p.color[1], p.color[2], 0.0]);
            }
        }
    }

    fn pack_instances(&mut self) {
        self.inst_out.clear();
        for (i, l) in self.batches.lists.iter().enumerate() {
            self.inst_ranges[i * 2] = (self.inst_out.len() / INST_F32) as u32;
            self.inst_ranges[i * 2 + 1] = (l.len() / INST_F32) as u32;
            self.inst_out.extend_from_slice(l);
        }
    }

    fn fill_hud(&mut self) {
        let focus = self.focus();
        let (ready, total) = self.chunks.counts();
        let cost = if self.upgrade >= MAX_UPGRADE { 0 } else { self.upgrade_cost() };
        let h = &mut self.hud;
        h[0] = if self.mode == Mode::Foot { 0.0 } else { 1.0 };
        h[1] = self.o2;
        h[2] = self.fuel;
        h[3] = self.speed;
        h[4] = self.credits as f32;
        h[5] = self.crystals as f32;
        h[6] = self.upgrade as f32;
        h[7] = self.prompt as f32;
        match self.objective {
            Some(o) => {
                let d = o.pos() - focus;
                h[8] = dist_xz(o.pos(), focus);
                h[9] = wrap_angle(d.x.atan2(-d.z) - self.cam_yaw);
                h[25] = o.x;
                h[26] = o.z;
            }
            None => {
                h[8] = -1.0;
                h[9] = 0.0;
            }
        }
        h[10] = self.cam_yaw;
        h[11] = self.tod;
        h[12] = self.msg_id as f32;
        h[13] = (self.msg_seq & 0xFFFF) as f32;
        h[14] = self.msg_param;
        h[15] = focus.x;
        h[16] = focus.z;
        h[17] = match self.mode {
            Mode::Foot => self.player.yaw,
            Mode::Drive(i) => self.rovers[i].yaw,
        };
        h[18] = self.relays.len() as f32;
        h[19] = self.sound as f32;
        h[20] = ready as f32;
        h[21] = total as f32;
        h[22] = cost as f32;
        h[23] = focus.y;
        h[27] = (self.speed / (ROVER_BASE_SPEED * 1.45)).min(1.5);
        h[28] = (self.dead / 1.5).clamp(0.0, 1.0);
        h[29] = if self.headlight { 1.0 } else { 0.0 };
        h[30] = self.recall_cd;
        // minimap markers: x, z, kind, state
        let mut n = 0;
        let mut mark = |x: f32, z: f32, kind: f32, state: f32| {
            if n < HUD_MAX_SITES {
                let o = HUD_SITES + n * 4;
                h[o] = x;
                h[o + 1] = z;
                h[o + 2] = kind;
                h[o + 3] = state;
                n += 1;
            }
        };
        for s in &self.near_sites {
            let st = if self.relays.contains(&s.id()) { 1.0 } else { 0.0 };
            mark(s.x, s.z, s.kind as u32 as f32, st);
        }
        for (i, r) in self.rovers.iter().enumerate().filter(|(_, r)| r.active) {
            if self.mode != Mode::Drive(i) {
                mark(r.pos.x, r.pos.z, 4.0, if r.site_id == 0 { 1.0 } else { 0.0 });
            }
        }
        h[24] = n as f32;
    }
}

fn emit_astronaut(b: &mut Batches, p: &Player, lamp: bool) {
    let base = M4::yaw_at(p.pos, p.yaw);
    let moving = v3(p.vel.x, 0.0, p.vel.z).len().min(6.0) / 6.0;
    let swing = if p.grounded { p.phase.sin() * 0.75 * moving } else { 0.25 };
    let suit: Col4 = [0.9, 0.9, 0.93, 0.0];
    let limb = |b: &mut Batches, x: f32, hip: f32, a: f32, s: V3, c: Col4| {
        let m = base
            .mul(&M4::translate(v3(x, hip, 0.0)))
            .mul(&M4::rot_x(a))
            .mul(&M4::ts(v3(0.0, -s.y * 0.5, 0.0), s));
        b.put(BOX, &m, c);
    };
    limb(b, 0.16, 0.86, swing, v3(0.2, 0.86, 0.24), suit);
    limb(b, -0.16, 0.86, -swing, v3(0.2, 0.86, 0.24), suit);
    limb(b, 0.38, 1.52, -swing * 0.8, v3(0.16, 0.66, 0.18), suit);
    limb(b, -0.38, 1.52, swing * 0.8, v3(0.16, 0.66, 0.18), suit);
    let mut put = |mesh: usize, t: V3, s: V3, c: Col4| b.put(mesh, &base.mul(&M4::ts(t, s)), c);
    put(BOX, v3(0.0, 1.2, 0.0), v3(0.56, 0.72, 0.34), suit);
    put(BOX, v3(0.0, 1.22, 0.27), v3(0.44, 0.62, 0.22), HULL);
    put(BOX, v3(0.0, 1.38, -0.18), v3(0.3, 0.12, 0.03), ORANGE);
    put(SPHERE, v3(0.0, 1.8, 0.0), v3(0.27, 0.27, 0.27), suit);
    put(SPHERE, v3(0.0, 1.8, -0.1), v3(0.215, 0.18, 0.2), [0.9, 0.62, 0.15, 0.35]);
    put(BOX, v3(0.2, 1.93, -0.16), v3(0.07, 0.07, 0.1), if lamp { WARM } else { DARK });
    if p.jet {
        for x in [-0.13, 0.13] {
            let m = base
                .mul(&M4::translate(v3(x, 0.62, 0.3)))
                .mul(&M4::rot_x(PI))
                .mul(&M4::scale(v3(0.09, 0.7, 0.09)));
            b.put(CONE, &m, [1.0, 0.55, 0.15, 5.0]);
        }
    }
}

fn emit_rover(b: &mut Batches, r: &Rover, lights: bool, braking: bool, time: f32) {
    let f0 = fwd(r.yaw);
    let f = (f0 - r.up * f0.dot(r.up)).norm();
    let rt = f.cross(r.up).norm();
    let base = M4::from_basis(rt, r.up, -f, r.pos);
    let own = r.site_id == 0;
    let body: Col4 = if own { ORANGE } else { [0.2, 0.55, 0.85, 0.0] };
    {
        let mut put = |mesh: usize, t: V3, s: V3, c: Col4| b.put(mesh, &base.mul(&M4::ts(t, s)), c);
        put(BOX, v3(0.0, 0.95, 0.0), v3(2.2, 0.5, 4.1), WHITE);
        put(BOX, v3(0.0, 1.6, -0.5), v3(1.8, 0.9, 1.9), body);
        put(BOX, v3(0.0, 1.68, -1.47), v3(1.56, 0.56, 0.06), [0.05, 0.09, 0.16, 0.0]);
        put(BOX, v3(0.0, 1.38, 1.25), v3(1.9, 0.42, 1.4), HULL);
        put(BOX, v3(0.0, 2.09, -0.4), v3(1.7, 0.06, 1.6), PANEL);
        put(BOX, v3(0.0, 0.62, 0.0), v3(2.5, 0.16, 0.3), DARK);
        put(BOX, v3(0.0, 0.62, 1.5), v3(2.5, 0.16, 0.3), DARK);
        put(BOX, v3(0.0, 0.62, -1.5), v3(2.5, 0.16, 0.3), DARK);
        let head: Col4 = if lights { [1.0, 0.95, 0.8, 5.0] } else { [0.6, 0.6, 0.55, 0.0] };
        put(BOX, v3(0.75, 1.0, -2.07), v3(0.34, 0.2, 0.06), head);
        put(BOX, v3(-0.75, 1.0, -2.07), v3(0.34, 0.2, 0.06), head);
        let tail: Col4 = if braking { [1.0, 0.1, 0.08, 4.0] } else { [0.5, 0.05, 0.04, 0.4] };
        put(BOX, v3(0.8, 1.0, 2.07), v3(0.3, 0.16, 0.06), tail);
        put(BOX, v3(-0.8, 1.0, 2.07), v3(0.3, 0.16, 0.06), tail);
        put(CYL, v3(0.8, 2.3, 1.2), v3(0.03, 1.5, 0.03), HULL);
        let blink = (time * 0.9).fract() < 0.15;
        put(SPHERE, v3(0.8, 3.08, 1.2), v3(0.07, 0.07, 0.07), if blink { RED } else { DARK });
    }
    for x in [-1.3f32, 1.3] {
        for z in [-1.5f32, 0.0, 1.5] {
            let steer = if z < -1.0 { -r.steer * 0.45 } else { 0.0 };
            let hub = base
                .mul(&M4::translate(v3(x, 0.6, z)))
                .mul(&M4::rot_y(steer))
                .mul(&M4::rot_x(-r.spin));
            b.put(CYL, &hub.mul(&M4::rot_z(PI * 0.5)).mul(&M4::scale(v3(0.6, 0.46, 0.6))), DARK);
            b.put(BOX, &hub.mul(&M4::scale(v3(0.5, 0.95, 0.2))), HULL);
            b.put(BOX, &hub.mul(&M4::scale(v3(0.5, 0.2, 0.95))), HULL);
        }
    }
}
