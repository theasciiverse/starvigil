//! The demo pilot (`--demo`, and the catalog preview): it flies the whole
//! mission the way a person would, through the same commands: picks a
//! fleet on the chart, jumps, fights with shields up and the computer on,
//! and goes home to a starbase to refuel and repair.

use crate::game::Game;
use crate::galaxy::{self, dist};
use crate::input::{Act, Steer, View};
use crate::world::{Health, Sys};

pub struct Pilot {
    /// where it means to jump, once chosen
    dest: Option<(i32, i32)>,
    /// seconds until it may act again (so a viewer can follow)
    wait: f32,
    /// it looks again only now and then, like a person
    look: f32,
    held: Steer,
}

impl Pilot {
    pub fn new() -> Pilot {
        Pilot { dest: None, wait: 1.5, look: 0.0, held: Steer::default() }
    }

    /// Steering and commands for one step.
    pub fn drive(&mut self, g: &Game) -> (Steer, Vec<Act>) {
        let mut acts = Vec::new();
        let mut steer = Steer::default();
        self.wait -= crate::world::DT;
        if g.warp.is_some() {
            self.dest = None;
            return (steer, acts);
        }
        let w = &g.world;
        let p = &w.player;
        let enemies = !w.ships.is_empty();

        // on the chart: walk the cursor to the destination, then jump
        if g.view == View::Chart {
            let Some(d) = self.dest else {
                acts.push(Act::View(View::Front));
                return (steer, acts);
            };
            if self.wait > 0.0 {
                return (steer, acts);
            }
            self.wait = 0.3;
            let c = g.cursor;
            if c == d {
                self.wait = 1.0;
                acts.push(Act::Jump);
            } else if c.0 != d.0 {
                acts.push(if d.0 > c.0 { Act::Right } else { Act::Left });
            } else {
                acts.push(if d.1 > c.1 { Act::Down } else { Act::Up });
            }
            return (steer, acts);
        }
        if g.view != View::Front {
            acts.push(Act::View(View::Front));
        }

        if enemies {
            if !p.shields && p.health(Sys::Shields) != Health::Destroyed && self.wait <= 0.0 {
                acts.push(Act::Shields);
                self.wait = 0.3;
            }
            if !p.computer {
                acts.push(Act::Computer);
            }
            let target = w.target.and_then(|t| w.ship(t)).or_else(|| w.ships.first());
            self.look -= crate::world::DT;
            if self.look > 0.0 {
                return (self.held, acts);
            }
            self.look = 0.2;
            if let Some(t) = target {
                let v = p.to_view(t.pos);
                let range = v.len();
                let (yaw, pitch) = aim(v);
                steer.yaw = (yaw * 2.0).clamp(-1.0, 1.0);
                steer.pitch = (pitch * 2.0).clamp(-1.0, 1.0);
                steer.fire = yaw.abs() < 0.06 && pitch.abs() < 0.06 && range < 170.0;
                let want = if range > 200.0 { 6 } else if range > 80.0 { 4 } else { 2 };
                if p.setting != want {
                    acts.push(Act::Speed(want));
                }
            }
            self.held = steer;
            return (steer, acts);
        }

        let needs_dock = p.energy < 4000.0 || p.hull < 3 || p.sys.iter().any(|&h| h == Health::Destroyed) || p.sys.iter().filter(|&&h| h != Health::Ok).count() >= 2;
        // a starbase here and a reason to visit: fly in and stop
        if let Some(b) = w.base
            && (needs_dock || p.energy < 7500.0 || p.sys.iter().any(|&h| h != Health::Ok))
        {
            if p.shields {
                acts.push(Act::Shields);
            }
            let v = p.to_view(b);
            let range = v.len();
            let (yaw, pitch) = aim(v);
            steer.yaw = (yaw * 3.0).clamp(-1.0, 1.0);
            steer.pitch = (pitch * 3.0).clamp(-1.0, 1.0);
            let lined_up = yaw.abs() < 0.15 && pitch.abs() < 0.15;
            let want = if range > 90.0 && lined_up { 6 } else if range > 40.0 && lined_up { 3 } else { 1 };
            if p.setting != want {
                acts.push(Act::Speed(want));
            }
            return (steer, acts);
        }

        // nothing here: choose where to go
        if p.shields {
            acts.push(Act::Shields);
        }
        if p.setting != 0 {
            acts.push(Act::Speed(0));
        }
        if self.wait > 0.0 {
            return (steer, acts);
        }
        let here = g.sector;
        let gal = &g.galaxy;
        let dest = if needs_dock {
            gal.bases.iter().filter(|b| b.alive).map(|b| (b.x, b.y)).min_by(|a, b| dist(here.0, here.1, a.0, a.1).total_cmp(&dist(here.0, here.1, b.0, b.1)))
        } else {
            // the fleet nearest any starbase, then the nearest to us
            g.chart_fleets
                .iter()
                .map(|&(x, y, _)| {
                    let threat = gal.bases.iter().filter(|b| b.alive).map(|b| dist(x, y, b.x, b.y)).fold(f32::MAX, f32::min);
                    ((x, y), threat * 2.0 + dist(here.0, here.1, x, y))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|f| f.0)
        };
        if let Some(d) = dest.filter(|&d| d != here && p.energy > g.jump_cost(d) + 300.0) {
            let d = if p.health(Sys::Hyperdrive) == Health::Destroyed {
                ((here.0 + (d.0 - here.0).signum()).clamp(0, galaxy::W - 1), (here.1 + (d.1 - here.1).signum()).clamp(0, galaxy::H - 1))
            } else {
                d
            };
            self.dest = Some(d);
            // linger on the chart, so a watcher can read it
            self.wait = 2.2;
            acts.push(Act::View(View::Chart));
        }
        (steer, acts)
    }
}

/// Yaw and pitch angles to a point in view space.
fn aim(v: crate::raster::Vec3) -> (f32, f32) {
    (v.x.atan2(-v.z), v.y.atan2((v.x * v.x + v.z * v.z).sqrt()))
}
