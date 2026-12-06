//! The game: title, the mission (a galaxy and the sector you are in), and
//! the end of it. Hyperspace, docking, damage reports and the score live
//! here; the fighting itself is in `world`, the chart in `galaxy`.

use crate::audio::{Audio, Sfx};
use crate::galaxy::{self, Galaxy, Level, News};
use crate::input::{Act, Input, Steer, View};
use crate::pilot::Pilot;
use crate::world::{Controls, DT, Ev, Health, SPEEDS, Sys, World};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Title,
    Play,
    Over,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Start {
    Title,
    Play,
    Demo,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Won,
    BasesLost,
    Destroyed,
    Stranded,
    Abandoned,
}

impl Outcome {
    pub fn headline(self) -> &'static str {
        match self {
            Outcome::Won => "THE SHOAL IS BROKEN",
            Outcome::BasesLost => "THE LAST STARBASE HAS FALLEN",
            Outcome::Destroyed => "YOUR SHIP IS LOST",
            Outcome::Stranded => "OUT OF ENERGY, ADRIFT",
            Outcome::Abandoned => "MISSION ABANDONED",
        }
    }
}

/// A message on the top line, for a few seconds.
pub struct Msg {
    pub text: String,
    pub urgent: bool,
    pub ttl: f32,
}

pub struct Warp {
    pub to: (i32, i32),
    pub t: f32,
    pub total: f32,
}

#[derive(Clone)]
pub struct Settings {
    pub level: Level,
    pub mute: bool,
    pub flight_pitch: bool,
}

impl Settings {
    fn path() -> Option<PathBuf> {
        crate::state_dir().map(|d| d.join("settings.txt"))
    }
    pub fn load() -> Settings {
        let mut s = Settings { level: Level::Line, mute: false, flight_pitch: false };
        if let Some(text) = Settings::path().and_then(|p| std::fs::read_to_string(p).ok()) {
            for line in text.lines() {
                match line.split_once('=') {
                    Some(("level", v)) => s.level = Level::ALL.into_iter().find(|l| l.name().eq_ignore_ascii_case(v.trim())).unwrap_or(s.level),
                    Some(("mute", v)) => s.mute = v.trim() == "true",
                    Some(("flight_pitch", v)) => s.flight_pitch = v.trim() == "true",
                    _ => {}
                }
            }
        }
        s
    }
    pub fn save(&self) {
        if let Some(p) = Settings::path() {
            let _ = std::fs::write(p, format!("level={}\nmute={}\nflight_pitch={}\n", self.level.name(), self.mute, self.flight_pitch));
        }
    }
}

/// Best score for each level, in the state folder.
pub fn load_best() -> [i32; 4] {
    let mut best = [0; 4];
    if let Some(text) = crate::state_dir().and_then(|d| std::fs::read_to_string(d.join("best.txt")).ok()) {
        for (i, v) in text.split_whitespace().take(4).enumerate() {
            best[i] = v.parse().unwrap_or(0);
        }
    }
    best
}

fn save_best(best: &[i32; 4]) {
    if let Some(d) = crate::state_dir() {
        let _ = std::fs::write(d.join("best.txt"), format!("{} {} {} {}\n", best[0], best[1], best[2], best[3]));
    }
}

pub const RANKS: [(i32, &str); 9] = [
    (i32::MIN, "Hangar Sweeper"),
    (60, "Cargo Hauler"),
    (130, "Star Tourist"),
    (220, "Patrol Pilot"),
    (330, "Flight Leader"),
    (460, "Picket Captain"),
    (610, "Sector Warden"),
    (780, "Vigil Keeper"),
    (980, "Star Marshal"),
];

pub fn rank(score: i32) -> &'static str {
    RANKS.iter().rev().find(|r| score >= r.0).map_or(RANKS[0].1, |r| r.1)
}

pub struct Game {
    pub phase: Phase,
    pub view: View,
    pub world: World,
    pub galaxy: Galaxy,
    pub sector: (i32, i32),
    pub cursor: (i32, i32),
    pub settings: Settings,
    pub msgs: Vec<Msg>,
    pub warp: Option<Warp>,
    pub dock: f32,
    docked: bool,
    /// what the chart shows of the fleets: (x, y, ships); stale when the
    /// radio is damaged
    pub chart_fleets: Vec<(i32, i32, usize)>,
    chart_age: f32,
    pub score_kills: i32,
    pub kills: u32,
    pub hits: u32,
    pub outcome: Option<Outcome>,
    pub score: i32,
    pub best: [i32; 4],
    pub new_best: bool,
    pub paused: bool,
    pub help: bool,
    pub menu: Option<usize>,
    pub title_sel: usize,
    pub demo: Option<Pilot>,
    pub exit: bool,
    pub time: f32,
    pub over_t: f32,
    adrift: f32,
    seed: u64,
}

impl Game {
    pub fn new(start: Start, settings: Settings, seed: u64) -> Game {
        let level = settings.level;
        let mut rng = crate::rng::Rng::new(seed);
        let (galaxy, at) = Galaxy::new(level, &mut rng);
        let mut g = Game {
            phase: Phase::Title,
            view: View::Front,
            world: World::new(level, seed ^ 0x5eed),
            galaxy,
            sector: at,
            cursor: at,
            settings,
            msgs: Vec::new(),
            warp: None,
            dock: 0.0,
            docked: false,
            chart_fleets: Vec::new(),
            chart_age: 0.0,
            score_kills: 0,
            kills: 0,
            hits: 0,
            outcome: None,
            score: 0,
            best: load_best(),
            new_best: false,
            paused: false,
            help: false,
            menu: None,
            title_sel: 0,
            demo: None,
            exit: false,
            time: 0.0,
            over_t: 0.0,
            adrift: 0.0,
            seed,
        };
        match start {
            Start::Title => g.world.player.setting = 2,
            Start::Play => g.new_mission(),
            Start::Demo => {
                g.demo = Some(Pilot::new());
                g.new_mission();
            }
        }
        g
    }

    pub fn new_mission(&mut self) {
        self.seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let level = self.settings.level;
        let mut rng = crate::rng::Rng::new(self.seed);
        let (galaxy, at) = Galaxy::new(level, &mut rng);
        self.galaxy = galaxy;
        self.world = World::new(level, self.seed ^ 0x5eed);
        self.sector = at;
        self.cursor = at;
        self.phase = Phase::Play;
        self.view = View::Front;
        self.msgs.clear();
        self.warp = None;
        self.dock = 0.0;
        self.docked = true;
        self.score_kills = 0;
        self.kills = 0;
        self.hits = 0;
        self.outcome = None;
        self.paused = false;
        self.help = false;
        self.menu = None;
        self.adrift = 0.0;
        self.time = 0.0;
        self.chart_age = 0.0;
        self.refresh_chart();
        self.enter_sector();
        let n = self.galaxy.ships_left();
        let base = self.galaxy.bases[0].name;
        self.say(&format!("Starbase {base}: {n} Shoal ships are closing on our bases. Hold the line, pilot."), false);
        self.say("G opens the galactic chart. ? shows every key.", false);
        log::info!("new mission at level {}, {} fleets, {} ships, start {:?}", level.name(), self.galaxy.fleets.len(), n, at);
    }

    pub fn say(&mut self, text: &str, urgent: bool) {
        log::info!("message: {text}");
        self.msgs.push(Msg { text: text.to_string(), urgent, ttl: if urgent { 5.0 } else { 4.0 } });
        if self.msgs.len() > 4 {
            self.msgs.remove(0);
        }
    }

    pub fn sector_name(x: i32, y: i32) -> String {
        format!("{}{}", (b'A' + x as u8) as char, y + 1)
    }

    fn enter_sector(&mut self) {
        let (x, y) = self.sector;
        let ships = self.galaxy.fleet_at(x, y).map(|i| self.galaxy.fleets[i].ships.clone()).unwrap_or_default();
        let base = self.galaxy.base_at(x, y).is_some();
        self.world.enter(&ships, base);
        self.dock = 0.0;
        if !ships.is_empty() {
            self.say(&format!("RED ALERT: {} Shoal ships in sector {}", ships.len(), Game::sector_name(x, y)), true);
        }
    }

    /// Energy for a jump to (x, y).
    pub fn jump_cost(&self, to: (i32, i32)) -> f32 {
        let d = galaxy::dist(self.sector.0, self.sector.1, to.0, to.1);
        if d == 0.0 { 0.0 } else { 100.0 + 75.0 * d }
    }

    fn jump(&mut self, audio: &mut Audio) {
        let to = self.cursor;
        if self.warp.is_some() {
            return;
        }
        if to == self.sector {
            self.say("Choose another sector on the chart first (G, then the arrows).", false);
            return;
        }
        let p = &self.world.player;
        let d = galaxy::dist(self.sector.0, self.sector.1, to.0, to.1);
        if p.health(Sys::Hyperdrive) == Health::Destroyed && d > 1.5 {
            self.say("The hyperdrive is wrecked: only a hop to the next sector.", true);
            return;
        }
        let cost = self.jump_cost(to);
        if p.energy < cost + 50.0 {
            self.say("Not enough energy for that jump.", true);
            return;
        }
        self.world.player.spend(cost);
        // a damaged hyperdrive drifts off course
        let mut dest = to;
        if self.world.player.health(Sys::Hyperdrive) == Health::Damaged && self.world.rng.unit() < 0.5 {
            let (dx, dy) = [(1, 0), (-1, 0), (0, 1), (0, -1)][self.world.rng.below(4) as usize];
            dest = ((to.0 + dx).clamp(0, galaxy::W - 1), (to.1 + dy).clamp(0, galaxy::H - 1));
        }
        let total = 2.5 + 0.35 * d;
        self.warp = Some(Warp { to: dest, t: 0.0, total });
        self.view = View::Front;
        self.world.ships.clear();
        self.world.shots.clear();
        self.world.base = None;
        self.world.target = None;
        audio.play(Sfx::Warp, 0.8);
        log::info!("hyperspace {:?} -> {:?} (aimed {:?}), cost {cost:.0}", self.sector, dest, to);
    }

    fn refresh_chart(&mut self) {
        self.chart_fleets = self.galaxy.fleets.iter().map(|f| (f.x, f.y, f.ships.len())).collect();
        self.chart_age = 0.0;
    }

    /// One fixed step.
    pub fn tick(&mut self, input: &mut Input, steer: Steer, audio: &mut Audio) {
        let mut acts = std::mem::take(&mut input.acts);
        if self.help {
            if !acts.is_empty() {
                self.help = false;
            }
            return;
        }
        match self.phase {
            Phase::Title => self.tick_title(&acts, audio),
            Phase::Over => {
                self.over_t += DT;
                // the wreckage drifts on behind the report
                self.world.step(Controls::default());
                if self.demo.is_some() {
                    if self.over_t > 6.0 {
                        self.new_mission();
                    }
                    if acts.iter().any(|a| matches!(a, Act::Back | Act::Exit)) {
                        self.exit = true;
                    }
                    return;
                }
                for a in acts {
                    match a {
                        Act::Confirm if self.over_t > 1.0 => self.new_mission(),
                        Act::Back => self.phase = Phase::Title,
                        Act::Exit => self.exit = true,
                        _ => {}
                    }
                }
            }
            Phase::Play => {
                let mut steer = steer;
                if let Some(mut p) = self.demo.take() {
                    if acts.iter().any(|a| matches!(a, Act::Back | Act::Exit)) {
                        self.exit = true;
                        return;
                    }
                    (steer, acts) = p.drive(self);
                    self.demo = Some(p);
                }
                self.tick_play(&acts, steer, audio);
            }
        }
    }

    fn tick_title(&mut self, acts: &[Act], audio: &mut Audio) {
        self.time += DT;
        self.world.step(Controls { yaw: 0.08, ..Default::default() });
        for &a in acts {
            match a {
                Act::Up => self.title_sel = (self.title_sel + 4) % 5,
                Act::Down => self.title_sel = (self.title_sel + 1) % 5,
                Act::Left | Act::Right | Act::Confirm => {
                    let fwd = a != Act::Left;
                    match self.title_sel {
                        0 if a == Act::Confirm => self.new_mission(),
                        1 => {
                            let i = self.settings.level.index() as i32 + if fwd { 1 } else { -1 };
                            self.settings.level = Level::ALL[i.rem_euclid(4) as usize];
                            self.settings.save();
                        }
                        2 => {
                            self.settings.flight_pitch = !self.settings.flight_pitch;
                            self.settings.save();
                        }
                        3 => {
                            audio.toggle_mute();
                            self.settings.mute = audio.muted;
                            self.settings.save();
                        }
                        4 if a == Act::Confirm => self.exit = true,
                        _ => {}
                    }
                    audio.play(Sfx::Select, 0.6);
                }
                Act::Speed(_) | Act::Jump if self.title_sel == 0 => self.new_mission(),
                Act::Help => self.help = true,
                Act::Mute => {
                    audio.toggle_mute();
                    self.settings.mute = audio.muted;
                    self.settings.save();
                }
                Act::Back | Act::Exit => self.exit = true,
                _ => {}
            }
        }
    }

    fn tick_play(&mut self, acts: &[Act], steer: Steer, audio: &mut Audio) {
        for &a in acts {
            if let Some(sel) = self.menu {
                match a {
                    Act::Up | Act::Down => self.menu = Some(1 - sel),
                    Act::Confirm if sel == 0 => self.menu = None,
                    Act::Confirm => self.finish(Outcome::Abandoned, audio),
                    Act::Back => self.menu = None,
                    Act::Exit => self.exit = true,
                    _ => {}
                }
                continue;
            }
            match a {
                Act::Exit => self.exit = true,
                Act::Back if self.view == View::Chart => self.view = View::Front,
                Act::Back => self.menu = Some(0),
                Act::Pause => self.paused = !self.paused,
                Act::Help => self.help = true,
                Act::Mute => {
                    audio.toggle_mute();
                    self.settings.mute = audio.muted;
                    self.settings.save();
                }
                _ if self.paused => {}
                _ if self.warp.is_some() => {}
                Act::Speed(n) => self.world.player.setting = n.min(self.world.player.max_setting()),
                Act::Faster => self.world.player.setting = (self.world.player.setting + 1).min(self.world.player.max_setting()),
                Act::Slower => self.world.player.setting = self.world.player.setting.saturating_sub(1),
                Act::Shields => {
                    let p = &mut self.world.player;
                    p.shields = !p.shields;
                    let on = p.shields;
                    let wrecked = p.health(Sys::Shields) == Health::Destroyed;
                    self.say(if wrecked { "The shields are wrecked: dock to repair them." } else if on { "Shields up." } else { "Shields down." }, wrecked);
                }
                Act::Computer => {
                    let p = &mut self.world.player;
                    p.computer = !p.computer;
                    let on = p.computer;
                    self.say(if on { "Tracking computer on." } else { "Tracking computer off." }, false);
                }
                Act::Target => {
                    if self.world.player.computer_works() {
                        self.world.next_target();
                    }
                }
                Act::View(v) => self.view = if self.view == View::Chart && v == View::Chart { View::Front } else { v },
                Act::NextView => {
                    self.view = match self.view {
                        View::Front => View::Rear,
                        View::Rear => View::Scan,
                        View::Scan => View::Chart,
                        View::Chart => View::Front,
                    }
                }
                Act::Jump => self.jump(audio),
                Act::Confirm if self.view == View::Chart => self.jump(audio),
                Act::Up | Act::Down | Act::Left | Act::Right if self.view == View::Chart => {
                    let (dx, dy) = match a {
                        Act::Up => (0, -1),
                        Act::Down => (0, 1),
                        Act::Left => (-1, 0),
                        _ => (1, 0),
                    };
                    self.cursor = ((self.cursor.0 + dx).clamp(0, galaxy::W - 1), (self.cursor.1 + dy).clamp(0, galaxy::H - 1));
                }
                _ => {}
            }
        }
        if self.paused || self.menu.is_some() || self.outcome.is_some() {
            return;
        }
        self.time += DT;
        for m in &mut self.msgs {
            m.ttl -= DT;
        }
        self.msgs.retain(|m| m.ttl > 0.0);

        // the galaxy goes on while you fight
        let frozen = if self.warp.is_some() { None } else { Some(self.sector) };
        let news = self.galaxy.step(DT, frozen, &mut self.world.rng);
        for n in news {
            match n {
                News::UnderAttack(name) => {
                    self.say(&format!("Starbase {name} is under attack!"), true);
                    audio.play(Sfx::Alert, 0.7);
                }
                News::BaseLost(name) => {
                    self.say(&format!("Starbase {name} has fallen to the Shoal."), true);
                    audio.play(Sfx::Alert, 0.9);
                }
            }
        }
        self.chart_age += DT;
        match self.world.player.health(Sys::Radio) {
            Health::Ok => self.refresh_chart(),
            Health::Damaged if self.chart_age > 30.0 => self.refresh_chart(),
            _ => {}
        }

        // hyperspace
        if let Some(w) = &mut self.warp {
            w.t += DT;
            self.world.step(Controls::default());
            if w.t >= w.total {
                let to = w.to;
                self.warp = None;
                self.sector = to;
                self.cursor = to;
                self.world.player.setting = self.world.player.setting.min(3);
                self.world.player.speed = SPEEDS[self.world.player.setting as usize];
                audio.play(Sfx::Arrive, 0.7);
                self.say(&format!("Arrived in sector {}.", Game::sector_name(to.0, to.1)), false);
                self.enter_sector();
            }
            self.check_end(audio);
            return;
        }

        let fire = steer.fire && self.view != View::Chart;
        let (yaw, pitch) = if self.view == View::Chart { (0.0, 0.0) } else { (steer.yaw, if self.settings.flight_pitch { -steer.pitch } else { steer.pitch }) };
        if self.world.player.energy <= 0.0 {
            self.world.player.setting = 0;
            self.world.player.shields = false;
        }
        self.world.step(Controls { yaw, pitch, fire, aft: self.view == View::Rear });
        audio.set_engine(self.world.player.setting);
        let events = std::mem::take(&mut self.world.events);
        for e in &events {
            match *e {
                Ev::Fire => audio.play(Sfx::Lance, 0.5),
                Ev::EnemyFire => audio.play(Sfx::Spark, 0.4),
                Ev::Struck => audio.play(Sfx::Struck, 0.5),
                Ev::SparkDown => audio.play(Sfx::Struck, 0.3),
                Ev::Hit(true) => {
                    self.hits += 1;
                    audio.play(Sfx::ShieldHit, 0.7);
                }
                Ev::Hit(false) => {
                    self.hits += 1;
                    audio.play(Sfx::HullHit, 0.9);
                    let hull = self.world.player.hull;
                    self.say(&format!("Hull breach! The shields were down. Hull {hull} of 3."), true);
                }
                Ev::SysDamaged(s, h) => {
                    let what = if h == Health::Destroyed { "wrecked" } else { "damaged" };
                    self.say(&format!("Damage report: {} {what}.", s.name()), true);
                }
                Ev::Boom(kind) => {
                    audio.play(if kind == galaxy::Kind::Gulper { Sfx::BigBoom } else { Sfx::Boom }, 0.9);
                    self.kills += 1;
                    self.score_kills += match kind {
                        galaxy::Kind::Darter => 10,
                        galaxy::Kind::Pike => 20,
                        galaxy::Kind::Gulper => 40,
                    };
                    let (x, y) = self.sector;
                    if let Some(i) = self.galaxy.fleet_at(x, y) {
                        let f = &mut self.galaxy.fleets[i];
                        if let Some(k) = f.ships.iter().position(|&s| s == kind) {
                            f.ships.remove(k);
                        }
                        if f.ships.is_empty() {
                            self.galaxy.fleets.remove(i);
                            let left = self.galaxy.ships_left();
                            if left > 0 {
                                self.say(&format!("Sector {} is clear. {left} Shoal ships left.", Game::sector_name(x, y)), false);
                            }
                        }
                    }
                }
                Ev::Destroyed => {}
            }
        }
        if events.contains(&Ev::Destroyed) {
            self.world.burst(self.world.player.pos, 120, 30.0, [255, 140, 60]);
            self.finish(Outcome::Destroyed, audio);
            return;
        }
        self.step_dock(audio);
        if self.world.player.energy <= 0.0 {
            self.adrift += DT;
            if self.adrift > 6.0 {
                self.finish(Outcome::Stranded, audio);
                return;
            }
        }
        self.check_end(audio);
    }

    fn step_dock(&mut self, audio: &mut Audio) {
        let Some(base) = self.world.base else { return };
        let d = base.sub(self.world.player.pos).len();
        if d > 60.0 {
            self.docked = false;
        }
        let close = d < 32.0 && self.world.player.speed <= SPEEDS[1] + 0.5;
        if !close || self.docked {
            self.dock = 0.0;
            return;
        }
        if !self.world.ships.is_empty() {
            if self.dock == 0.0 {
                self.say("The starbase cannot dock you while the Shoal is in the sector.", false);
            }
            self.dock = 0.01;
            return;
        }
        self.dock += DT;
        if self.dock >= 3.0 {
            self.dock = 0.0;
            self.docked = true;
            self.world.player.repair();
            let name = self.galaxy.base_at(self.sector.0, self.sector.1).map_or("", |i| self.galaxy.bases[i].name);
            self.say(&format!("Docked at {name}: energy full, every system repaired."), false);
            audio.play(Sfx::Dock, 0.7);
            log::info!("docked at {name}");
        }
    }

    fn check_end(&mut self, audio: &mut Audio) {
        if self.outcome.is_some() {
            return;
        }
        if self.galaxy.fleets.is_empty() {
            self.finish(Outcome::Won, audio);
        } else if self.galaxy.bases_alive() == 0 {
            self.finish(Outcome::BasesLost, audio);
        }
    }

    fn finish(&mut self, o: Outcome, audio: &mut Audio) {
        self.outcome = Some(o);
        self.menu = None;
        audio.set_engine(0);
        audio.play(if o == Outcome::Won { Sfx::Win } else { Sfx::Lose }, 0.8);
        let minutes = self.time / 60.0;
        let raw = self.score_kills + 50 * self.galaxy.bases_alive() as i32 + if o == Outcome::Won { 150 } else { 0 } - (minutes * 2.0) as i32 - (self.world.player.used / 500.0) as i32;
        let scale = [0.6, 1.0, 1.4, 1.8][self.settings.level.index()];
        self.score = (raw as f32 * scale) as i32;
        let i = self.settings.level.index();
        self.new_best = false;
        if self.demo.is_none() && o != Outcome::Abandoned && self.score > self.best[i] {
            self.best[i] = self.score;
            self.new_best = true;
            save_best(&self.best);
        }
        self.phase = Phase::Over;
        self.over_t = 0.0;
        log::info!("mission over: {o:?}, score {}, rank {}, kills {}, minutes {minutes:.1}", self.score, rank(self.score), self.kills);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_demo_pilot_flies_whole_missions() {
        for level in Level::ALL {
            let settings = Settings { level, mute: true, flight_pitch: false };
            let mut g = Game::new(Start::Demo, settings, 7 + level.index() as u64);
            let mut input = Input::new(false);
            let mut audio = Audio::new(true);
            for _ in 0..(60.0 * 60.0 / DT) as usize {
                g.tick(&mut input, Steer::default(), &mut audio);
                if g.outcome.is_some() {
                    break;
                }
            }
            eprintln!(
                "{}: {:?} after {:.0}s, kills {}, hits taken {}, energy used {:.0}, bases {}, ships left {}, score {}, hull {}",
                level.name(),
                g.outcome,
                g.time,
                g.kills,
                g.hits,
                g.world.player.used,
                g.galaxy.bases_alive(),
                g.galaxy.ships_left(),
                g.score,
                g.world.player.hull
            );
            assert!(g.kills > 0);
        }
    }

    #[test]
    fn ranks_climb_with_the_score() {
        assert_eq!(rank(-50), "Hangar Sweeper");
        assert_eq!(rank(1000), "Star Marshal");
    }
}
