//! One sector in 3D: your ship, the Shoal ships in it, lances and sparks in
//! flight, a starbase if the sector has one, and the stars streaming by.
//! The world moves in fixed steps of `DT` and reports what happened as
//! events, for the sound and the messages.

use crate::galaxy::{Kind, Level};
use crate::raster::{Mat3, Vec3};
use crate::rng::Rng;

pub const DT: f32 = 1.0 / 60.0;
/// units a second at each engine setting, 0 to 9
pub const SPEEDS: [f32; 10] = [0.0, 3.0, 6.0, 10.0, 15.0, 22.0, 30.0, 40.0, 52.0, 65.0];
/// energy a second at each engine setting
const SPEED_COST: [f32; 10] = [0.0, 1.5, 2.5, 4.0, 6.0, 8.0, 11.0, 15.0, 20.0, 26.0];
pub const FULL_ENERGY: f32 = 9999.0;
pub const FULL_HULL: u8 = 3;
const LANCE_SPEED: f32 = 330.0;
const LANCE_LIFE: f32 = 0.8;
const LANCE_COST: f32 = 8.0;
const STAR_BOX: f32 = 250.0;
/// how far a lock reaches, and how close to the nose it must be
pub const LOCK_RANGE: f32 = 240.0;
pub const LOCK_ANGLE: f32 = 0.09;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sys {
    Engines,
    Shields,
    Lances,
    Computer,
    Scanner,
    Radio,
    Hyperdrive,
}

impl Sys {
    pub const ALL: [Sys; 7] = [Sys::Engines, Sys::Shields, Sys::Lances, Sys::Computer, Sys::Scanner, Sys::Radio, Sys::Hyperdrive];
    pub fn short(self) -> &'static str {
        match self {
            Sys::Engines => "ENG",
            Sys::Shields => "SHD",
            Sys::Lances => "LNC",
            Sys::Computer => "CMP",
            Sys::Scanner => "SCN",
            Sys::Radio => "RAD",
            Sys::Hyperdrive => "HYP",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Sys::Engines => "engines",
            Sys::Shields => "shields",
            Sys::Lances => "lances",
            Sys::Computer => "tracking computer",
            Sys::Scanner => "sector scanner",
            Sys::Radio => "subspace radio",
            Sys::Hyperdrive => "hyperdrive",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Health {
    Ok,
    Damaged,
    Destroyed,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ev {
    Fire,
    EnemyFire,
    /// a spark hit you; true when the shields took it
    Hit(bool),
    Boom(Kind),
    Struck,
    SparkDown,
    SysDamaged(Sys, Health),
    Destroyed,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Close,
    Attack,
    Break,
}

pub struct Ship {
    pub id: u32,
    pub kind: Kind,
    pub pos: Vec3,
    pub ori: Mat3,
    pub hp: u8,
    cool: f32,
    mode: Mode,
    timer: f32,
    wp: Vec3,
    /// a flash when hit
    pub flash: f32,
}

impl Ship {
    pub fn forward(&self) -> Vec3 {
        self.ori.col(2).scale(-1.0)
    }
    pub fn radius(&self) -> f32 {
        match self.kind {
            Kind::Darter => 3.6,
            Kind::Pike => 5.0,
            Kind::Gulper => 6.8,
        }
    }
    fn stats(kind: Kind) -> (f32, f32, f32, u8) {
        // speed, turn rate, seconds between shots, hit points
        match kind {
            Kind::Darter => (42.0, 1.9, 2.0, 1),
            Kind::Pike => (30.0, 1.1, 1.8, 3),
            Kind::Gulper => (18.0, 0.7, 1.1, 6),
        }
    }
}

pub struct Shot {
    pub pos: Vec3,
    pub prev: Vec3,
    pub vel: Vec3,
    pub life: f32,
    /// a spark from the Shoal, else one of your lances
    pub enemy: bool,
}

pub struct Particle {
    pub pos: Vec3,
    pub vel: Vec3,
    pub life: f32,
    pub max: f32,
    pub rgb: [u8; 3],
}

pub struct Player {
    pub pos: Vec3,
    pub ori: Mat3,
    pub setting: u8,
    pub speed: f32,
    yaw_rate: f32,
    pitch_rate: f32,
    pub energy: f32,
    pub used: f32,
    pub hull: u8,
    pub shields: bool,
    pub computer: bool,
    pub sys: [Health; 7],
    fire_cool: f32,
    side: bool,
    /// seconds the screen flashes after a hit
    pub hit_flash: f32,
}

impl Player {
    pub fn new() -> Player {
        Player {
            pos: Vec3::new(0.0, 0.0, 0.0),
            ori: Mat3::IDENTITY,
            setting: 0,
            speed: 0.0,
            yaw_rate: 0.0,
            pitch_rate: 0.0,
            energy: FULL_ENERGY,
            used: 0.0,
            hull: FULL_HULL,
            shields: false,
            computer: true,
            sys: [Health::Ok; 7],
            fire_cool: 0.0,
            side: false,
            hit_flash: 0.0,
        }
    }
    pub fn health(&self, s: Sys) -> Health {
        self.sys[s as usize]
    }
    pub fn forward(&self) -> Vec3 {
        self.ori.col(2).scale(-1.0)
    }
    pub fn max_setting(&self) -> u8 {
        match self.health(Sys::Engines) {
            Health::Ok => 9,
            Health::Damaged => 5,
            Health::Destroyed => 2,
        }
    }
    pub fn computer_works(&self) -> bool {
        self.computer && self.health(Sys::Computer) != Health::Destroyed
    }
    pub fn shields_up(&self) -> bool {
        self.shields && self.health(Sys::Shields) != Health::Destroyed
    }
    pub fn repair(&mut self) {
        self.sys = [Health::Ok; 7];
        self.hull = FULL_HULL;
        self.energy = FULL_ENERGY;
    }
    /// A world point in the ship's own frame: x right, y up, z back (the
    /// nose looks down -z).
    pub fn to_view(&self, p: Vec3) -> Vec3 {
        let d = p.sub(self.pos);
        Vec3::new(d.dot(self.ori.col(0)), d.dot(self.ori.col(1)), d.dot(self.ori.col(2)))
    }
    pub fn spend(&mut self, e: f32) {
        self.energy = (self.energy - e).max(0.0);
        self.used += e;
    }
}

/// What the pilot asks for in one step.
#[derive(Clone, Copy, Default, Debug)]
pub struct Controls {
    /// -1 left to 1 right
    pub yaw: f32,
    /// -1 nose down to 1 nose up
    pub pitch: f32,
    pub fire: bool,
    /// fire out of the back (the aft view is up)
    pub aft: bool,
}

pub struct World {
    pub player: Player,
    pub ships: Vec<Ship>,
    pub shots: Vec<Shot>,
    pub parts: Vec<Particle>,
    pub stars: Vec<Vec3>,
    pub base: Option<Vec3>,
    pub target: Option<u32>,
    pub events: Vec<Ev>,
    pub level: Level,
    pub rng: Rng,
    next_id: u32,
    pub time: f32,
}

/// Distance from `p` to the segment a-b.
fn seg_dist(a: Vec3, b: Vec3, p: Vec3) -> f32 {
    let ab = b.sub(a);
    let l2 = ab.dot(ab);
    let t = if l2 > 0.0 { (p.sub(a).dot(ab) / l2).clamp(0.0, 1.0) } else { 0.0 };
    a.add(ab.scale(t)).sub(p).len()
}

/// Turn `cur` toward `want` (both unit) by at most `max` radians.
fn turn_toward(cur: Vec3, want: Vec3, max: f32) -> Vec3 {
    let c = cur.dot(want).clamp(-1.0, 1.0);
    let ang = c.acos();
    if ang <= max || ang < 1e-4 {
        return want;
    }
    let k = max / ang;
    cur.add(want.sub(cur).scale(k)).norm()
}

impl World {
    pub fn new(level: Level, seed: u64) -> World {
        let mut rng = Rng::new(seed);
        let stars = (0..420).map(|_| Vec3::new(rng.signed() * STAR_BOX, rng.signed() * STAR_BOX, rng.signed() * STAR_BOX)).collect();
        World {
            player: Player::new(),
            ships: Vec::new(),
            shots: Vec::new(),
            parts: Vec::new(),
            stars,
            base: None,
            target: None,
            events: Vec::new(),
            level,
            rng,
            next_id: 1,
            time: 0.0,
        }
    }

    /// Arrive in a sector: the old one's ships and shots are gone, the new
    /// one's are placed around you, and a starbase ahead if it has one.
    pub fn enter(&mut self, ships: &[Kind], base: bool) {
        self.ships.clear();
        self.shots.clear();
        self.parts.clear();
        self.target = None;
        let p = &self.player;
        let (fwd, right, up) = (p.forward(), p.ori.col(0), p.ori.col(1));
        self.base = base.then(|| p.pos.add(fwd.scale(160.0)).add(up.scale(-12.0)).add(right.scale(18.0)));
        for &kind in ships {
            // mostly ahead, some to the sides and behind
            let a = self.rng.signed() * 2.2;
            let e = self.rng.signed() * 0.6;
            let d = 320.0 + self.rng.unit() * 260.0;
            let dir = fwd.scale(a.cos() * e.cos()).add(right.scale(a.sin() * e.cos())).add(up.scale(e.sin())).norm();
            let pos = self.player.pos.add(dir.scale(d));
            self.spawn(kind, pos);
        }
        log::info!("entered sector: {} ships, base {}", ships.len(), base);
    }

    pub fn spawn(&mut self, kind: Kind, pos: Vec3) {
        let to_player = self.player.pos.sub(pos).norm();
        let (_, _, cool, hp) = Ship::stats(kind);
        self.ships.push(Ship {
            id: self.next_id,
            kind,
            pos,
            ori: Mat3::facing(to_player, Vec3::new(0.0, 1.0, 0.0)),
            hp,
            cool: cool * (1.0 + self.rng.unit()),
            mode: Mode::Close,
            timer: 0.0,
            wp: self.player.pos,
            flash: 0.0,
        });
        self.next_id += 1;
    }

    pub fn ship(&self, id: u32) -> Option<&Ship> {
        self.ships.iter().find(|s| s.id == id)
    }

    /// Lock on to the next Shoal ship, nearest the nose first.
    pub fn next_target(&mut self) {
        let mut order: Vec<(u32, f32)> = self.ships.iter().map(|s| (s.id, self.nose_angle(s.pos))).collect();
        order.sort_by(|a, b| a.1.total_cmp(&b.1));
        self.target = match self.target.and_then(|t| order.iter().position(|o| o.0 == t)) {
            Some(i) if order.len() > 1 => Some(order[(i + 1) % order.len()].0),
            _ => order.first().map(|o| o.0),
        };
    }

    /// Radians between the nose and a point.
    pub fn nose_angle(&self, p: Vec3) -> f32 {
        let v = self.player.to_view(p);
        let l = v.len().max(1e-3);
        (-v.z / l).clamp(-1.0, 1.0).acos()
    }

    /// The target, its view position, and whether it is locked.
    pub fn lock(&self) -> Option<(&Ship, Vec3, bool)> {
        if !self.player.computer_works() {
            return None;
        }
        let s = self.ship(self.target?)?;
        let v = self.player.to_view(s.pos);
        let locked = self.player.health(Sys::Computer) == Health::Ok && v.len() < LOCK_RANGE && self.nose_angle(s.pos) < LOCK_ANGLE;
        Some((s, v, locked))
    }

    pub fn step(&mut self, c: Controls) {
        self.time += DT;
        self.events.clear();
        self.step_player(c);
        self.step_ships();
        self.step_shots();
        for p in &mut self.parts {
            p.pos = p.pos.add(p.vel.scale(DT));
            p.life -= DT;
        }
        self.parts.retain(|p| p.life > 0.0);
        // the starfield wraps around you
        let pp = self.player.pos;
        for s in &mut self.stars {
            for (a, b) in [(&mut s.x, pp.x), (&mut s.y, pp.y), (&mut s.z, pp.z)] {
                if *a - b > STAR_BOX {
                    *a -= 2.0 * STAR_BOX;
                } else if *a - b < -STAR_BOX {
                    *a += 2.0 * STAR_BOX;
                }
            }
        }
        // keep a target while there is one
        if self.player.computer_works() && self.target.and_then(|t| self.ship(t)).is_none() && !self.ships.is_empty() {
            self.next_target();
        }
    }

    fn step_player(&mut self, c: Controls) {
        let p = &mut self.player;
        let max = 1.25;
        let k = (DT * 7.0).min(1.0);
        p.yaw_rate += (c.yaw.clamp(-1.0, 1.0) * max - p.yaw_rate) * k;
        p.pitch_rate += (c.pitch.clamp(-1.0, 1.0) * max - p.pitch_rate) * k;
        let r = Mat3::rot_y(-p.yaw_rate * DT).then(Mat3::rot_x(p.pitch_rate * DT));
        p.ori = r.then(p.ori).orthonormal();
        p.setting = p.setting.min(p.max_setting());
        let want = SPEEDS[p.setting as usize];
        let acc = 18.0 * DT;
        p.speed += (want - p.speed).clamp(-acc * 1.5, acc);
        p.pos = p.pos.add(p.forward().scale(p.speed * DT));
        let mut drain = 0.5 + SPEED_COST[p.setting as usize];
        if p.shields_up() {
            drain += 3.0;
        }
        if p.computer_works() {
            drain += 0.5;
        }
        p.spend(drain * DT);
        p.hit_flash = (p.hit_flash - DT).max(0.0);
        p.fire_cool -= DT;
        if c.fire && p.fire_cool <= 0.0 && p.health(Sys::Lances) != Health::Destroyed && p.energy > LANCE_COST {
            let one_side = p.health(Sys::Lances) == Health::Damaged;
            p.fire_cool = if one_side { 0.5 } else { 0.25 };
            p.side = !p.side;
            let side = if one_side || p.side { 1.0 } else { -1.0 };
            let dir = if c.aft { p.forward().scale(-1.0) } else { p.forward() };
            let from = p.pos.add(p.ori.col(0).scale(1.4 * side)).add(p.ori.col(1).scale(-0.9)).add(dir.scale(2.0));
            let vel = dir.scale(LANCE_SPEED + p.speed);
            p.spend(LANCE_COST);
            self.shots.push(Shot { pos: from, prev: from, vel, life: LANCE_LIFE, enemy: false });
            self.events.push(Ev::Fire);
        }
    }

    fn step_ships(&mut self) {
        let fierce = self.level.fierce();
        let pp = self.player.pos;
        let pv = self.player.forward().scale(self.player.speed);
        let mut new_shots = Vec::new();
        for s in &mut self.ships {
            let (speed, turn, cool, _) = Ship::stats(s.kind);
            s.flash = (s.flash - DT).max(0.0);
            s.timer -= DT;
            let to_p = pp.sub(s.pos);
            let d = to_p.len();
            let want = match s.mode {
                Mode::Close => {
                    if d < 130.0 {
                        s.mode = Mode::Attack;
                        s.timer = 4.0 + self.rng.unit() * 5.0;
                    }
                    // come in at a slant, not straight down your sights
                    let side = Vec3::new(to_p.z, 0.0, -to_p.x).norm().scale(if s.id % 2 == 0 { 45.0 } else { -45.0 });
                    to_p.add(side).norm()
                }
                Mode::Attack => {
                    if d < 28.0 || s.timer <= 0.0 {
                        s.mode = Mode::Break;
                        s.timer = 2.5 + self.rng.unit() * 3.0;
                        let r = Vec3::new(self.rng.signed(), self.rng.signed() * 0.6, self.rng.signed()).norm();
                        s.wp = pp.add(r.scale(120.0 + self.rng.unit() * 80.0));
                    }
                    to_p.norm()
                }
                Mode::Break => {
                    if s.timer <= 0.0 || s.wp.sub(s.pos).len() < 15.0 {
                        s.mode = Mode::Close;
                    }
                    s.wp.sub(s.pos).norm()
                }
            };
            let fwd = turn_toward(s.forward(), want, turn * DT);
            s.ori = Mat3::facing(fwd, s.ori.col(1));
            // slow down near you while attacking, so they hang in view
            let v = if s.mode == Mode::Attack && d < 70.0 { speed * 0.55 } else { speed };
            s.pos = s.pos.add(fwd.scale(v * DT));
            // in close they weave, which spoils a careless aim
            let agile = if s.kind == Kind::Darter { 0.9 } else { 0.5 };
            let weave = (self.time * (1.3 + (s.id % 5) as f32 * 0.25) + s.id as f32).sin();
            let bob = (self.time * (0.9 + (s.id % 3) as f32 * 0.3) + s.id as f32 * 2.0).sin();
            s.pos = s.pos.add(s.ori.col(0).scale(weave * speed * agile * DT)).add(s.ori.col(1).scale(bob * speed * agile * 0.5 * DT));
            s.cool -= DT * fierce;
            if s.cool <= 0.0 && s.mode != Mode::Break && d < 260.0 && fwd.dot(to_p.norm()) > 0.7 {
                s.cool = cool * (0.7 + self.rng.unit() * 0.8);
                let spark_speed = 140.0;
                let lead = pp.add(pv.scale(d / spark_speed * 0.8));
                let miss = 5.0 / fierce;
                let aim = lead.add(Vec3::new(self.rng.signed() * miss, self.rng.signed() * miss, self.rng.signed() * miss));
                let from = s.pos.add(fwd.scale(s.radius()));
                let vel = aim.sub(from).norm().scale(spark_speed);
                new_shots.push(Shot { pos: from, prev: from, vel, life: 3.5, enemy: true });
            }
        }
        if !new_shots.is_empty() {
            self.events.push(Ev::EnemyFire);
        }
        self.shots.extend(new_shots);
    }

    fn step_shots(&mut self) {
        let locked = self.lock().filter(|l| l.2).map(|l| l.0.id);
        for i in 0..self.shots.len() {
            let sh = &mut self.shots[i];
            sh.prev = sh.pos;
            // a lock bends lances onto the target
            if !sh.enemy
                && let Some(t) = locked.and_then(|id| self.ships.iter().find(|s| s.id == id))
            {
                let to = t.pos.sub(sh.pos).norm();
                let sp = sh.vel.len();
                if sh.vel.norm().dot(to) > 0.97 {
                    sh.vel = turn_toward(sh.vel.norm(), to, 0.9 * DT).scale(sp);
                }
            }
            sh.pos = sh.pos.add(sh.vel.scale(DT));
            sh.life -= DT;
        }
        // lances against ships and sparks
        let mut dead_ships = Vec::new();
        for i in 0..self.shots.len() {
            if self.shots[i].enemy || self.shots[i].life <= 0.0 {
                continue;
            }
            let (a, b) = (self.shots[i].prev, self.shots[i].pos);
            if let Some(s) = self.ships.iter_mut().find(|s| s.hp > 0 && seg_dist(a, b, s.pos) < s.radius()) {
                self.shots[i].life = 0.0;
                s.hp -= 1;
                s.flash = 0.15;
                if s.hp == 0 {
                    dead_ships.push(s.id);
                } else {
                    self.events.push(Ev::Struck);
                }
                continue;
            }
            for j in 0..self.shots.len() {
                if self.shots[j].enemy && self.shots[j].life > 0.0 && seg_dist(a, b, self.shots[j].pos) < 2.2 {
                    self.shots[i].life = 0.0;
                    self.shots[j].life = 0.0;
                    let at = self.shots[j].pos;
                    self.burst(at, 8, 12.0, [255, 200, 255]);
                    self.events.push(Ev::SparkDown);
                    break;
                }
            }
        }
        for id in dead_ships {
            if let Some(k) = self.ships.iter().position(|s| s.id == id) {
                let s = self.ships.remove(k);
                let n = match s.kind {
                    Kind::Darter => 40,
                    Kind::Pike => 60,
                    Kind::Gulper => 90,
                };
                self.burst(s.pos, n, 22.0, [255, 170, 60]);
                self.burst(s.pos, n / 2, 10.0, [255, 255, 200]);
                self.events.push(Ev::Boom(s.kind));
                log::info!("destroyed a {} at {:.0}", s.kind.name(), s.pos.sub(self.player.pos).len());
            }
        }
        // sparks against you
        let pp = self.player.pos;
        let mut hits = 0;
        for sh in &mut self.shots {
            if sh.enemy && sh.life > 0.0 && seg_dist(sh.prev, sh.pos, pp) < 2.8 {
                sh.life = 0.0;
                hits += 1;
            }
        }
        self.shots.retain(|s| s.life > 0.0);
        for _ in 0..hits {
            self.hit_player();
        }
    }

    pub fn burst(&mut self, at: Vec3, n: usize, speed: f32, rgb: [u8; 3]) {
        for _ in 0..n {
            let v = Vec3::new(self.rng.signed(), self.rng.signed(), self.rng.signed()).norm().scale(speed * (0.3 + self.rng.unit()));
            let life = 0.5 + self.rng.unit() * 0.9;
            self.parts.push(Particle { pos: at, vel: v, life, max: life, rgb });
        }
    }

    fn hit_player(&mut self) {
        let fierce = self.level.fierce();
        let p = &mut self.player;
        let held = p.shields_up() && !(p.health(Sys::Shields) == Health::Damaged && self.rng.unit() < 0.35);
        p.hit_flash = 0.35;
        let damage_chance = if held {
            p.spend(200.0 * fierce);
            0.14 * fierce
        } else {
            p.hull = p.hull.saturating_sub(1);
            0.6
        };
        self.events.push(Ev::Hit(held));
        log::info!("hit, shields held {held}, hull {}, energy {:.0}", p.hull, p.energy);
        if p.hull == 0 {
            self.events.push(Ev::Destroyed);
            return;
        }
        if self.rng.unit() < damage_chance {
            let s = Sys::ALL[self.rng.below(Sys::ALL.len() as u32) as usize];
            let h = &mut self.player.sys[s as usize];
            *h = match *h {
                Health::Ok => Health::Damaged,
                _ => Health::Destroyed,
            };
            let h = *h;
            self.events.push(Ev::SysDamaged(s, h));
            log::info!("{} now {:?}", s.name(), h);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lance_down_the_nose_kills_a_darter() {
        let mut w = World::new(Level::Line, 1);
        w.spawn(Kind::Darter, Vec3::new(0.0, 0.0, -80.0));
        let mut killed = false;
        for _ in 0..120 {
            // held dead ahead, however it weaves
            for s in &mut w.ships {
                s.pos = Vec3::new(0.0, 0.0, -80.0);
            }
            w.step(Controls { fire: true, ..Default::default() });
            killed |= w.events.contains(&Ev::Boom(Kind::Darter));
        }
        assert!(killed);
        assert!(w.ships.is_empty());
    }

    #[test]
    fn turning_right_swings_the_nose_right() {
        let mut w = World::new(Level::Line, 1);
        for _ in 0..30 {
            w.step(Controls { yaw: 1.0, ..Default::default() });
        }
        assert!(w.player.forward().x > 0.1, "{:?}", w.player.forward());
        let mut w = World::new(Level::Line, 1);
        for _ in 0..30 {
            w.step(Controls { pitch: 1.0, ..Default::default() });
        }
        assert!(w.player.forward().y > 0.1);
    }

    #[test]
    fn the_shoal_shoots_back() {
        let mut w = World::new(Level::Ace, 5);
        w.enter(&[Kind::Darter, Kind::Pike, Kind::Gulper], false);
        let mut hits = 0;
        for _ in 0..60 * 60 {
            w.step(Controls::default());
            hits += w.events.iter().filter(|e| matches!(e, Ev::Hit(_))).count();
        }
        assert!(hits > 0);
    }
}
