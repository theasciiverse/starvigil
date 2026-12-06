//! The galactic chart: a grid of sectors, your starbases, and the Shoal's
//! fleets closing on them. The galaxy keeps its own clock; every few
//! seconds each fleet moves one sector toward the nearest starbase it can
//! reach. A fleet that sits on a starbase long enough takes it.

use crate::rng::Rng;

pub const W: i32 = 12;
pub const H: i32 = 7;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Darter,
    Pike,
    Gulper,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Darter => "Darter",
            Kind::Pike => "Pike",
            Kind::Gulper => "Gulper",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Fleet {
    pub x: i32,
    pub y: i32,
    pub ships: Vec<Kind>,
}

#[derive(Clone, Debug)]
pub struct Base {
    pub name: &'static str,
    pub x: i32,
    pub y: i32,
    pub alive: bool,
    /// seconds a fleet has sat on it
    pub siege: f32,
}

pub const BASE_NAMES: [&str; 6] = ["Halden", "Ostra", "Kerrow", "Amsel", "Tamsin", "Vey"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Cadet,
    Line,
    Veteran,
    Ace,
}

impl Level {
    pub const ALL: [Level; 4] = [Level::Cadet, Level::Line, Level::Veteran, Level::Ace];
    pub fn name(self) -> &'static str {
        match self {
            Level::Cadet => "Cadet",
            Level::Line => "Line",
            Level::Veteran => "Veteran",
            Level::Ace => "Ace",
        }
    }
    pub fn index(self) -> usize {
        Level::ALL.iter().position(|&l| l == self).unwrap_or(0)
    }
    pub fn fleets(self) -> usize {
        [6, 9, 12, 15][self.index()]
    }
    pub fn bases(self) -> usize {
        [4, 4, 4, 3][self.index()]
    }
    /// seconds between fleet moves
    pub fn move_every(self) -> f32 {
        [60.0, 48.0, 40.0, 32.0][self.index()]
    }
    /// seconds a fleet must sit on a starbase to take it
    pub fn siege_time(self) -> f32 {
        [90.0, 75.0, 60.0, 50.0][self.index()]
    }
    /// how hard the Shoal fights: fire rate and aim
    pub fn fierce(self) -> f32 {
        [0.55, 0.8, 1.0, 1.25][self.index()]
    }
}

/// What happened on the chart in one step.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    UnderAttack(&'static str),
    BaseLost(&'static str),
}

pub struct Galaxy {
    pub fleets: Vec<Fleet>,
    pub bases: Vec<Base>,
    pub level: Level,
    /// seconds to the next fleet move
    pub next_move: f32,
    pub clock: f32,
}

pub fn dist(ax: i32, ay: i32, bx: i32, by: i32) -> f32 {
    let (dx, dy) = ((ax - bx) as f32, (ay - by) as f32);
    (dx * dx + dy * dy).sqrt()
}

impl Galaxy {
    pub fn new(level: Level, rng: &mut Rng) -> (Galaxy, (i32, i32)) {
        let mut taken: Vec<(i32, i32)> = Vec::new();
        let mut bases = Vec::new();
        // starbases spread over the middle of the chart, not touching
        let mut tries = 0;
        while bases.len() < level.bases() && tries < 1000 {
            tries += 1;
            let (x, y) = (1 + rng.below(W as u32 - 2) as i32, rng.below(H as u32) as i32);
            if taken.iter().any(|&(tx, ty)| (tx - x).abs() <= 2 && (ty - y).abs() <= 1) {
                continue;
            }
            taken.push((x, y));
            bases.push(Base { name: BASE_NAMES[bases.len()], x, y, alive: true, siege: 0.0 });
        }
        // the player starts on the first base
        let start = (bases[0].x, bases[0].y);
        let mut fleets = Vec::new();
        tries = 0;
        while fleets.len() < level.fleets() && tries < 5000 {
            tries += 1;
            let (x, y) = (rng.below(W as u32) as i32, rng.below(H as u32) as i32);
            // far from the starbases at first, closer only if the chart is crowded
            let room = if tries < 2500 { 3.0 } else { 2.0 };
            if taken.contains(&(x, y)) || bases.iter().any(|b| dist(b.x, b.y, x, y) < room) {
                continue;
            }
            taken.push((x, y));
            let n = 1 + rng.below(if level.index() >= 2 { 4 } else { 3 }) as usize;
            let mut ships = Vec::new();
            for k in 0..n {
                let roll = rng.below(10);
                ships.push(if k == 0 && rng.below(4) == 0 && level != Level::Cadet {
                    Kind::Gulper
                } else if roll < 3 {
                    Kind::Pike
                } else {
                    Kind::Darter
                });
            }
            fleets.push(Fleet { x, y, ships });
        }
        let g = Galaxy { fleets, bases, level, next_move: level.move_every(), clock: 0.0 };
        (g, start)
    }

    pub fn fleet_at(&self, x: i32, y: i32) -> Option<usize> {
        self.fleets.iter().position(|f| f.x == x && f.y == y)
    }

    pub fn base_at(&self, x: i32, y: i32) -> Option<usize> {
        self.bases.iter().position(|b| b.alive && b.x == x && b.y == y)
    }

    pub fn bases_alive(&self) -> usize {
        self.bases.iter().filter(|b| b.alive).count()
    }

    pub fn ships_left(&self) -> usize {
        self.fleets.iter().map(|f| f.ships.len()).sum()
    }

    /// Advance the clock. Fleets in `frozen` (the player's sector, while
    /// the player is there) stay put: they are busy fighting.
    pub fn step(&mut self, dt: f32, frozen: Option<(i32, i32)>, rng: &mut Rng) -> Vec<News> {
        let mut news = Vec::new();
        self.clock += dt;
        // sieges
        for b in self.bases.iter_mut().filter(|b| b.alive) {
            let besieged = self.fleets.iter().any(|f| f.x == b.x && f.y == b.y);
            if besieged {
                if b.siege == 0.0 {
                    news.push(News::UnderAttack(b.name));
                }
                // the player at the base holds the Shoal off it
                if frozen != Some((b.x, b.y)) {
                    b.siege += dt;
                }
                if b.siege >= self.level.siege_time() {
                    b.alive = false;
                    news.push(News::BaseLost(b.name));
                    log::info!("starbase {} lost at {},{}", b.name, b.x, b.y);
                }
            } else {
                b.siege = 0.0;
            }
        }
        // a fleet that takes a base grows
        for n in &news {
            if let News::BaseLost(name) = n
                && let Some(b) = self.bases.iter().find(|b| b.name == *name)
                && let Some(i) = self.fleet_at(b.x, b.y)
                && self.fleets[i].ships.len() < 5
            {
                self.fleets[i].ships.push(Kind::Darter);
            }
        }
        self.next_move -= dt;
        if self.next_move <= 0.0 {
            self.next_move += self.level.move_every();
            self.move_fleets(frozen, rng);
        }
        news
    }

    fn move_fleets(&mut self, frozen: Option<(i32, i32)>, rng: &mut Rng) {
        let alive: Vec<(i32, i32)> = self.bases.iter().filter(|b| b.alive).map(|b| (b.x, b.y)).collect();
        if alive.is_empty() {
            return;
        }
        for i in 0..self.fleets.len() {
            let (fx, fy) = (self.fleets[i].x, self.fleets[i].y);
            if Some((fx, fy)) == frozen || alive.contains(&(fx, fy)) {
                continue;
            }
            // not every fleet moves every time, so they arrive spread out
            if rng.below(4) == 0 {
                continue;
            }
            let target = *alive.iter().min_by(|a, b| dist(fx, fy, a.0, a.1).total_cmp(&dist(fx, fy, b.0, b.1))).unwrap();
            let (dx, dy) = ((target.0 - fx).signum(), (target.1 - fy).signum());
            let mut options = vec![(fx + dx, fy + dy)];
            if dx != 0 && dy != 0 {
                options.push((fx + dx, fy));
                options.push((fx, fy + dy));
            }
            for (nx, ny) in options {
                if self.fleet_at(nx, ny).is_none() && Some((nx, ny)) != frozen {
                    self.fleets[i].x = nx;
                    self.fleets[i].y = ny;
                    break;
                }
            }
        }
        log::debug!("fleets moved: {:?}", self.fleets.iter().map(|f| (f.x, f.y, f.ships.len())).collect::<Vec<_>>());
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fleets_close_in_and_take_an_undefended_base() {
        let mut rng = Rng::new(3);
        let (mut g, _) = Galaxy::new(Level::Ace, &mut rng);
        let mut lost = false;
        for _ in 0..20_000 {
            for n in g.step(0.1, None, &mut rng) {
                if matches!(n, News::BaseLost(_)) {
                    lost = true;
                }
            }
            if lost {
                break;
            }
        }
        assert!(lost, "no base fell in half an hour of galaxy time");
    }

    #[test]
    fn every_level_sets_up_bases_and_fleets() {
        for level in Level::ALL {
            let mut rng = Rng::new(level.index() as u64 + 11);
            let (g, start) = Galaxy::new(level, &mut rng);
            assert_eq!(g.bases.len(), level.bases());
            assert_eq!(g.fleets.len(), level.fleets());
            assert!(g.base_at(start.0, start.1).is_some());
        }
    }
}
