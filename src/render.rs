//! Drawing. Space is drawn twice over: stars, lances, sparks and far ships
//! as Braille dots (eight to a cell), and near ships and starbases through
//! the half-block rasteriser, laid over the Braille only in the cells they
//! cover. Then the chart, the sector scan, the instrument panel and the
//! screens around the mission.

use crate::galaxy::{self, Kind, Level};
use crate::game::{Game, Phase, rank};
use crate::input::View;
use crate::models::{Mesh, Models};
use crate::raster::{self, Mat3, Projection, Tri, Vec3};
use crate::world::{FULL_HULL, Health, LOCK_RANGE, Sys, World};
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use std::sync::OnceLock;

pub const MIN_COLS: u16 = 80;
pub const MIN_ROWS: u16 = 24;
const HUD_ROWS: u16 = 3;

const BLACK: Color = Color::Rgb(0, 0, 0);
const AMBER: Color = Color::Rgb(255, 176, 0);
const GREEN: Color = Color::Rgb(90, 230, 120);
const DIM: Color = Color::Rgb(110, 120, 130);
const RED: Color = Color::Rgb(255, 70, 60);
const CYAN: Color = Color::Rgb(110, 210, 255);
const WHITE: Color = Color::Rgb(235, 235, 235);
const YELLOW: Color = Color::Rgb(255, 230, 90);

fn models() -> &'static Models {
    static M: OnceLock<Models> = OnceLock::new();
    M.get_or_init(Models::new)
}

pub fn kind_colour(k: Kind) -> Color {
    match k {
        Kind::Darter => Color::Rgb(255, 130, 70),
        Kind::Pike => Color::Rgb(200, 130, 255),
        Kind::Gulper => Color::Rgb(150, 230, 110),
    }
}

fn mesh_of(k: Kind) -> &'static Mesh {
    let m = models();
    match k {
        Kind::Darter => &m.darter,
        Kind::Pike => &m.pike,
        Kind::Gulper => &m.gulper,
    }
}

// ---------------------------------------------------------------- Braille

struct Braille {
    cols: usize,
    rows: usize,
    bits: Vec<u8>,
    colour: Vec<Color>,
    prio: Vec<u8>,
}

impl Braille {
    fn new(cols: u16, rows: u16) -> Braille {
        let n = cols as usize * rows as usize;
        Braille { cols: cols as usize, rows: rows as usize, bits: vec![0; n], colour: vec![BLACK; n], prio: vec![0; n] }
    }
    fn w(&self) -> i32 {
        self.cols as i32 * 2
    }
    fn h(&self) -> i32 {
        self.rows as i32 * 4
    }
    fn dot(&mut self, x: i32, y: i32, c: Color, prio: u8) {
        if x < 0 || y < 0 || x >= self.w() || y >= self.h() {
            return;
        }
        let i = (y / 4) as usize * self.cols + (x / 2) as usize;
        const BIT: [[u8; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
        self.bits[i] |= BIT[(x % 2) as usize][(y % 4) as usize];
        if prio >= self.prio[i] {
            self.prio[i] = prio;
            self.colour[i] = c;
        }
    }
    fn line(&mut self, (x0, y0): (f32, f32), (x1, y1): (f32, f32), c: Color, prio: u8) {
        let n = ((x1 - x0).abs().max((y1 - y0).abs()) as i32).clamp(1, 400);
        for k in 0..=n {
            let t = k as f32 / n as f32;
            self.dot((x0 + (x1 - x0) * t) as i32, (y0 + (y1 - y0) * t) as i32, c, prio);
        }
    }
    fn blit(&self, buf: &mut Buffer, area: Rect) {
        for cy in 0..self.rows.min(area.height as usize) {
            for cx in 0..self.cols.min(area.width as usize) {
                let i = cy * self.cols + cx;
                if self.bits[i] == 0 {
                    continue;
                }
                if let Some(cell) = buf.cell_mut((area.x + cx as u16, area.y + cy as u16)) {
                    let ch = char::from_u32(0x2800 + self.bits[i] as u32).unwrap_or(' ');
                    cell.set_char(ch).set_fg(self.colour[i]);
                }
            }
        }
    }
}

fn fill(buf: &mut Buffer, area: Rect, bg: Color) {
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            if let Some(c) = buf.cell_mut((x, y)) {
                c.reset();
                c.set_bg(bg);
            }
        }
    }
}

fn text(buf: &mut Buffer, x: u16, y: u16, s: &str, st: Style) {
    buf.set_string(x, y, s, st);
}

fn centre(buf: &mut Buffer, area: Rect, y: u16, s: &str, st: Style) {
    let w = s.chars().count() as u16;
    let x = area.x + area.width.saturating_sub(w) / 2;
    buf.set_string(x, y, s, st);
}

fn dim(c: Color, k: f32) -> Color {
    match c {
        Color::Rgb(r, g, b) => Color::Rgb((r as f32 * k) as u8, (g as f32 * k) as u8, (b as f32 * k) as u8),
        other => other,
    }
}

// ---------------------------------------------------------------- 3D view

/// The camera: your ship, looking ahead or back.
struct Cam {
    pos: Vec3,
    right: Vec3,
    up: Vec3,
    back: Vec3,
    /// focal length in Braille dots
    f: f32,
    cx: f32,
    cy: f32,
}

impl Cam {
    fn new(pos: Vec3, ori: Mat3, rear: bool, b: &Braille) -> Cam {
        let (mut right, up, mut back) = (ori.col(0), ori.col(1), ori.col(2));
        if rear {
            right = right.scale(-1.0);
            back = back.scale(-1.0);
        }
        let f = (b.w() as f32 / 2.0) / (37.5f32.to_radians()).tan();
        Cam { pos, right, up, back, f, cx: b.w() as f32 / 2.0, cy: b.h() as f32 / 2.0 }
    }
    fn view(&self, p: Vec3) -> Vec3 {
        let d = p.sub(self.pos);
        Vec3::new(d.dot(self.right), d.dot(self.up), d.dot(self.back))
    }
    /// A view point in Braille dots, if in front.
    fn dots(&self, v: Vec3) -> Option<(f32, f32)> {
        if v.z > -0.5 {
            return None;
        }
        let d = -v.z;
        Some((self.cx + self.f * v.x / d, self.cy - self.f * v.y / d))
    }
    fn raster_proj(&self) -> Projection {
        Projection { dist: 0.0, focal: self.f / 2.0, cx: self.cx / 2.0, cy: self.cy / 2.0, y_scale: 1.0 }
    }
}

const LIGHT: Vec3 = Vec3::new(-0.45, 0.65, 0.6);

/// A mesh into the rasteriser, placed at `pos` turned by `ori`.
fn draw_mesh(canvas: &mut raster::Canvas, cam: &Cam, mesh: &Mesh, pos: Vec3, ori: Mat3, tint: Option<[f32; 3]>, fade: f32) {
    let proj = cam.raster_proj();
    let light = LIGHT.norm();
    let vs: Vec<Vec3> = mesh.verts.iter().map(|&v| cam.view(pos.add(ori.mul(v)))).collect();
    for &(f, rgb) in &mesh.faces {
        let (a, b, c) = (vs[f[0]], vs[f[1]], vs[f[2]]);
        if a.z > -0.8 || b.z > -0.8 || c.z > -0.8 {
            continue;
        }
        let n = b.sub(a).cross(c.sub(a)).norm();
        let lit = (0.3 + 0.7 * n.dot(light).abs()) * fade;
        let base = tint.unwrap_or(rgb);
        canvas.draw(&proj, &Tri { v: [a, b, c], rgb: [base[0] * lit, base[1] * lit, base[2] * lit], pick: 0 });
    }
}

/// Space as seen from the cockpit (or out of the back).
fn draw_space(buf: &mut Buffer, area: Rect, w: &World, rear: bool, warp: Option<f32>, title_spin: Option<f32>) {
    fill(buf, area, BLACK);
    let mut b = Braille::new(area.width, area.height);
    let p = &w.player;
    let cam = Cam::new(p.pos, p.ori, rear, &b);
    let fwd = p.forward();
    // stars, streaking with speed, or hard in hyperspace
    let streak = match warp {
        Some(k) => 4.0 + 160.0 * k,
        None => p.speed * 0.12,
    };
    for s in &w.stars {
        let v = cam.view(*s);
        let Some(a) = cam.dots(v) else { continue };
        let d = v.len();
        let k = (1.2 - d / 300.0).clamp(0.25, 1.0);
        let c = if warp.is_some() { Color::Rgb((180.0 * k) as u8 + 60, (200.0 * k) as u8 + 50, 255) } else { dim(WHITE, k) };
        if streak > 2.0 {
            let tail = cam.view(s.sub(fwd.scale(if rear { -streak } else { streak })));
            if let Some(t) = cam.dots(tail) {
                b.line(a, t, c, 1);
                continue;
            }
        }
        b.dot(a.0 as i32, a.1 as i32, c, 1);
    }
    let mut canvas = raster::Canvas::new(area.width as usize, area.height as usize * 2);
    canvas.clear([0.0; 3], [0.0; 3]);
    // the title screen's starbase, turning slowly
    if let Some(t) = title_spin {
        let ori = Mat3::rot_y(t * 0.25).then(Mat3::rot_x(0.35));
        let pos = p.pos.add(fwd.scale(62.0)).add(p.ori.col(1).scale(1.5));
        draw_mesh(&mut canvas, &cam, &models().starbase, pos, ori, None, 1.0);
        let dpos = pos.add(Vec3::new((t * 0.6).cos() * 22.0, 4.0, (t * 0.6).sin() * 22.0));
        let dori = Mat3::facing(Vec3::new(-(t * 0.6).sin(), 0.0, (t * 0.6).cos()), Vec3::new(0.0, 1.0, 0.0));
        draw_mesh(&mut canvas, &cam, &models().darter, dpos, dori, None, 1.0);
    }
    // the starbase
    if let Some(base) = w.base {
        let v = cam.view(base);
        let mesh = &models().starbase;
        if let Some(a) = cam.dots(v) {
            if cam.f * mesh.radius / -v.z < 4.0 {
                b.dot(a.0 as i32, a.1 as i32, CYAN, 5);
                b.dot(a.0 as i32 + 1, a.1 as i32, CYAN, 5);
            } else {
                draw_mesh(&mut canvas, &cam, mesh, base, Mat3::rot_y(w.time * 0.1), None, 1.0);
            }
        }
    }
    // the Shoal
    for s in &w.ships {
        let v = cam.view(s.pos);
        let Some(a) = cam.dots(v) else { continue };
        let mesh = mesh_of(s.kind);
        let r = cam.f * mesh.radius / -v.z;
        let c = kind_colour(s.kind);
        if r < 3.0 {
            b.dot(a.0 as i32, a.1 as i32, c, 6);
            if r > 1.2 {
                b.dot(a.0 as i32 + 1, a.1 as i32, c, 6);
                b.dot(a.0 as i32, a.1 as i32 + 1, c, 6);
            }
        } else {
            let fade = (1.3 - v.len() / 600.0).clamp(0.5, 1.0);
            let tint = (s.flash > 0.0).then_some([255.0, 255.0, 255.0]);
            draw_mesh(&mut canvas, &cam, mesh, s.pos, s.ori, tint, fade);
        }
    }
    // lances and sparks
    for sh in &w.shots {
        let v = cam.view(sh.pos);
        let Some(a) = cam.dots(v) else { continue };
        if sh.enemy {
            let blink = ((w.time * 20.0) as i32 + (sh.pos.x as i32)) % 2 == 0;
            let c = if blink { Color::Rgb(255, 90, 200) } else { Color::Rgb(255, 220, 255) };
            let (x, y) = (a.0 as i32, a.1 as i32);
            for (dx, dy) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                b.dot(x + dx, y + dy, c, 8);
            }
        } else {
            let tail = cam.view(sh.pos.sub(sh.vel.scale(0.03)));
            let t = cam.dots(tail).unwrap_or(a);
            b.line(a, t, YELLOW, 7);
        }
    }
    for pt in &w.parts {
        let v = cam.view(pt.pos);
        if let Some(a) = cam.dots(v) {
            let k = (pt.life / pt.max).clamp(0.2, 1.0);
            let [r, g, bl] = pt.rgb;
            b.dot(a.0 as i32, a.1 as i32, Color::Rgb((r as f32 * k) as u8, (g as f32 * k * k) as u8, (bl as f32 * k * k * k) as u8), 4);
        }
    }
    b.blit(buf, area);
    canvas.blit_covered(buf, area);

    if title_spin.is_some() || warp.is_some() {
        return;
    }
    // the crosshair
    let (mx, my) = (area.x + area.width / 2, area.y + area.height / 2);
    let cross = Style::default().fg(if rear { CYAN } else { GREEN });
    if rear {
        text(buf, mx - 6, my, "──", cross);
        text(buf, mx + 5, my, "──", cross);
        text(buf, mx, my, "×", cross);
    } else {
        text(buf, mx - 6, my, "──", cross);
        text(buf, mx + 5, my, "──", cross);
        text(buf, mx, my - 3, "│", cross);
        text(buf, mx, my + 3, "│", cross);
    }
    // target brackets, or an arrow toward it
    if let Some((s, _, locked)) = w.lock() {
        let v = cam.view(s.pos);
        let col = if locked { RED } else { YELLOW };
        let st = Style::default().fg(col).add_modifier(Modifier::BOLD);
        let on = cam.dots(v).filter(|&(x, y)| x >= 0.0 && y >= 0.0 && x < cam.cx * 2.0 && y < cam.cy * 2.0);
        match on {
            Some((x, y)) => {
                let r = (cam.f * mesh_of(s.kind).radius / -v.z / 2.0).clamp(1.0, 12.0) as i32 + 1;
                let (cx, cy) = ((x / 2.0) as i32 + area.x as i32, (y / 4.0) as i32 + area.y as i32);
                let rows = (r / 2).max(1);
                for (dx, dy, ch) in [(-r, -rows, "┌"), (r, -rows, "┐"), (-r, rows, "└"), (r, rows, "┘")] {
                    let (px, py) = (cx + dx, cy + dy);
                    if px >= area.x as i32 && py >= area.y as i32 && px < area.right() as i32 && py < area.bottom() as i32 {
                        text(buf, px as u16, py as u16, ch, st);
                    }
                }
            }
            None => {
                // point from the middle toward it
                let (dx, dy) = (v.x, v.y);
                let behind = v.z > 0.0;
                let (ax, ay) = if dx.abs() < 1e-3 && dy.abs() < 1e-3 { (0.0, if behind { -1.0 } else { 1.0 }) } else { (dx, dy) };
                let k = ((area.width as f32 / 2.0 - 3.0) / ax.abs().max(1e-3)).min((area.height as f32 / 2.0 - 2.0) / ay.abs().max(1e-3));
                let (px, py) = (mx as f32 + ax * k, my as f32 - ay * k * 0.5);
                let arrow = if ax.abs() * 0.5 > ay.abs() { if ax > 0.0 { "▶" } else { "◀" } } else if ay > 0.0 { "▲" } else { "▼" };
                text(buf, px.clamp(area.x as f32, area.right() as f32 - 1.0) as u16, py.clamp(area.y as f32, area.bottom() as f32 - 1.0) as u16, arrow, st);
            }
        }
    }
    // a hit flashes the frame red
    if w.player.hit_flash > 0.0 {
        let st = Style::default().fg(RED);
        for x in area.left()..area.right() {
            text(buf, x, area.top(), "▀", st);
            text(buf, x, area.bottom() - 1, "▄", st);
        }
        for y in area.top()..area.bottom() {
            text(buf, area.left(), y, "▌", st);
            text(buf, area.right() - 1, y, "▐", st);
        }
    }
}

// ---------------------------------------------------------------- scan

fn draw_scan(buf: &mut Buffer, area: Rect, w: &World) {
    fill(buf, area, BLACK);
    let p = &w.player;
    let scanner = p.health(Sys::Scanner);
    let label = Style::default().fg(AMBER);
    text(buf, area.x + 2, area.y + 1, "SECTOR SCAN", label.add_modifier(Modifier::BOLD));
    text(buf, area.x + 2, area.y + 2, "seen from above, nose up", Style::default().fg(DIM));
    if scanner == Health::Destroyed {
        centre(buf, area, area.y + area.height / 2, "SCANNER WRECKED: DOCK TO REPAIR", Style::default().fg(RED));
        return;
    }
    let mut b = Braille::new(area.width, area.height);
    let (cx, cy) = (b.w() as f32 / 2.0, b.h() as f32 / 2.0);
    let range = 500.0;
    let scale = cx.min(cy) / range * 0.95;
    // range rings at 100, 250 and 500
    for r in [100.0, 250.0, 500.0] {
        let n = (r * scale * 0.8) as i32 + 12;
        for k in 0..n {
            let a = k as f32 / n as f32 * std::f32::consts::TAU;
            b.dot((cx + a.cos() * r * scale) as i32, (cy + a.sin() * r * scale) as i32, Color::Rgb(40, 70, 50), 1);
        }
    }
    let plot = |b: &mut Braille, pos: Vec3, c: Color, big: bool, prio: u8, ghost: bool| {
        let v = p.to_view(pos);
        let (mut x, y) = (v.x, v.z);
        if ghost {
            x = -x;
        }
        let (sx, sy) = (cx + x * scale, cy + y * scale);
        if (sx - cx).abs() > cx || (sy - cy).abs() > cy {
            return;
        }
        b.dot(sx as i32, sy as i32, c, prio);
        if big {
            b.dot(sx as i32 + 1, sy as i32, c, prio);
            b.dot(sx as i32, sy as i32 + 1, c, prio);
            b.dot(sx as i32 + 1, sy as i32 + 1, c, prio);
        }
    };
    for s in &w.ships {
        plot(&mut b, s.pos, kind_colour(s.kind), true, 6, false);
        if scanner == Health::Damaged {
            plot(&mut b, s.pos, dim(kind_colour(s.kind), 0.6), true, 5, true);
        }
    }
    for sh in &w.shots {
        plot(&mut b, sh.pos, if sh.enemy { Color::Rgb(255, 90, 200) } else { YELLOW }, false, 7, false);
    }
    if let Some(base) = w.base {
        plot(&mut b, base, CYAN, true, 6, false);
    }
    b.blit(buf, area);
    let (mx, my) = (area.x + area.width / 2, area.y + area.height / 2);
    text(buf, mx, my, "▲", Style::default().fg(GREEN).add_modifier(Modifier::BOLD));
    let st = Style::default().fg(DIM);
    text(buf, area.x + 2, area.bottom() - 2, "rings at 100, 250 and 500", st);
    if scanner == Health::Damaged {
        text(buf, area.x + 2, area.bottom() - 3, "SCANNER DAMAGED: GHOST ECHOES", Style::default().fg(YELLOW));
    }
}

// ---------------------------------------------------------------- chart

fn draw_chart(buf: &mut Buffer, area: Rect, g: &Game) {
    fill(buf, area, Color::Rgb(0, 0, 10));
    let gal = &g.galaxy;
    let side = 26u16;
    let cw = ((area.width.saturating_sub(side + 4)) / galaxy::W as u16).clamp(4, 7);
    let ch = ((area.height.saturating_sub(4)) / galaxy::H as u16).clamp(2, 3);
    let gw = cw * galaxy::W as u16;
    let ox = area.x + 3;
    let oy = area.y + 2;
    let label = Style::default().fg(AMBER);
    text(buf, area.x + 1, area.y, "GALACTIC CHART", label.add_modifier(Modifier::BOLD));
    for x in 0..galaxy::W {
        let s = ((b'A' + x as u8) as char).to_string();
        text(buf, ox + x as u16 * cw + 1, oy - 1, &s, Style::default().fg(DIM));
    }
    let blink = (g.time * 3.0) as i32 % 2 == 0;
    for y in 0..galaxy::H {
        text(buf, area.x + 1, oy + y as u16 * ch, &(y + 1).to_string(), Style::default().fg(DIM));
        for x in 0..galaxy::W {
            let rx = ox + x as u16 * cw;
            let ry = oy + y as u16 * ch;
            let here = g.sector == (x, y);
            let cur = g.cursor == (x, y);
            let bg = if cur { Color::Rgb(70, 60, 0) } else if here { Color::Rgb(0, 40, 70) } else if (x + y) % 2 == 0 { Color::Rgb(8, 10, 24) } else { Color::Rgb(4, 6, 16) };
            fill(buf, Rect::new(rx, ry, cw, ch), bg);
            let mut line = 0;
            if let Some(b) = gal.bases.iter().find(|b| b.x == x && b.y == y) {
                let (s, c) = if !b.alive {
                    ("ruin".to_string(), DIM)
                } else if b.siege > 0.0 {
                    (format!("<{}>", &b.name[..1]), if blink { RED } else { YELLOW })
                } else {
                    (format!("<{}>", &b.name[..1]), CYAN)
                };
                text(buf, rx + 1, ry, &s, Style::default().fg(c).bg(bg).add_modifier(Modifier::BOLD));
                line = 1;
            }
            if let Some(&(_, _, n)) = g.chart_fleets.iter().find(|f| f.0 == x && f.1 == y) {
                let s = format!("x{n}");
                let yy = if line < ch { ry + line } else { ry };
                text(buf, rx + 1, yy, &s, Style::default().fg(RED).bg(bg).add_modifier(Modifier::BOLD));
            }
            if here {
                text(buf, rx + cw - 2, ry + ch - 1, "@", Style::default().fg(GREEN).bg(bg).add_modifier(Modifier::BOLD));
            }
        }
    }
    // the side panel
    let sx = ox + gw + 2;
    let mut y = area.y + 1;
    let line = |buf: &mut Buffer, y: &mut u16, s: &str, st: Style| {
        if *y < area.bottom() {
            text(buf, sx, *y, s, st);
        }
        *y += 1;
    };
    let v = Style::default().fg(GREEN);
    let c = g.cursor;
    line(buf, &mut y, &format!("SECTOR {}", crate::game::Game::sector_name(c.0, c.1)), label.add_modifier(Modifier::BOLD));
    if c == g.sector {
        line(buf, &mut y, "you are here", v);
    } else {
        let d = galaxy::dist(g.sector.0, g.sector.1, c.0, c.1);
        line(buf, &mut y, &format!("jump {:.1}  energy {:.0}", d, g.jump_cost(c)), v);
    }
    if let Some(&(_, _, n)) = g.chart_fleets.iter().find(|f| (f.0, f.1) == c) {
        line(buf, &mut y, &format!("Shoal fleet: {n} {}", if n == 1 { "ship" } else { "ships" }), Style::default().fg(RED));
    } else {
        line(buf, &mut y, "", v);
    }
    y += 1;
    line(buf, &mut y, "STARBASES", label.add_modifier(Modifier::BOLD));
    for b in &gal.bases {
        let at = crate::game::Game::sector_name(b.x, b.y);
        let (s, st) = if !b.alive {
            (format!("{:<7}{at:<4}fallen", b.name), Style::default().fg(DIM))
        } else if b.siege > 0.0 {
            let left = (gal.level.siege_time() - b.siege).max(0.0);
            (format!("{:<7}{at:<4}ATTACK {left:.0}s", b.name), Style::default().fg(RED))
        } else {
            (format!("{:<7}{at:<4}holding", b.name), Style::default().fg(CYAN))
        };
        line(buf, &mut y, &s, st);
    }
    y += 1;
    line(buf, &mut y, &format!("Shoal ships left {}", gal.ships_left()), v);
    line(buf, &mut y, &format!("fleets move in {:.0}s", gal.next_move.max(0.0)), v);
    match g.world.player.health(Sys::Radio) {
        Health::Ok => {}
        Health::Damaged => line(buf, &mut y, "RADIO DAMAGED: stale", Style::default().fg(YELLOW)),
        Health::Destroyed => line(buf, &mut y, "RADIO WRECKED: frozen", Style::default().fg(RED)),
    }
    y += 1;
    let k = Style::default().fg(DIM);
    line(buf, &mut y, "arrows choose a sector", k);
    line(buf, &mut y, "H or Enter: hyperspace", k);
    line(buf, &mut y, "G or Esc: back", k);
}

// ---------------------------------------------------------------- panel

fn health_colour(h: Health) -> Color {
    match h {
        Health::Ok => GREEN,
        Health::Damaged => YELLOW,
        Health::Destroyed => RED,
    }
}

fn draw_hud(buf: &mut Buffer, area: Rect, g: &Game) {
    fill(buf, area, Color::Rgb(14, 12, 6));
    let p = &g.world.player;
    let l = Style::default().fg(AMBER);
    let v = Style::default().fg(GREEN).add_modifier(Modifier::BOLD);
    let scope_w = 14u16;
    let x0 = area.x + 1;
    // row 1: flight
    let mut x = x0;
    let put = |buf: &mut Buffer, x: &mut u16, y: u16, s: &str, st: Style| {
        text(buf, *x, y, s, st);
        *x += s.chars().count() as u16;
    };
    let y = area.y;
    put(buf, &mut x, y, "SPD ", l);
    put(buf, &mut x, y, &format!("{}", p.setting), v);
    put(buf, &mut x, y, "  ENERGY ", l);
    let ec = if p.energy < 1500.0 { RED } else if p.energy < 4000.0 { YELLOW } else { GREEN };
    put(buf, &mut x, y, &format!("{:>4.0}", p.energy), v.fg(ec));
    put(buf, &mut x, y, "  KILLS ", l);
    put(buf, &mut x, y, &format!("{}", g.kills), v);
    put(buf, &mut x, y, "  SHIELDS ", l);
    let (s, c) = if p.shields_up() { ("UP", CYAN) } else if p.health(Sys::Shields) == Health::Destroyed { ("OUT", RED) } else { ("DOWN", DIM) };
    put(buf, &mut x, y, s, v.fg(c));
    put(buf, &mut x, y, "  SECTOR ", l);
    put(buf, &mut x, y, &crate::game::Game::sector_name(g.sector.0, g.sector.1), v);
    let mins = g.time as u32;
    put(buf, &mut x, y, &format!("  {:02}:{:02}", mins / 60, mins % 60), Style::default().fg(DIM));
    // row 2: systems and hull
    let y = area.y + 1;
    let mut x = x0;
    for s in Sys::ALL {
        let h = p.health(s);
        put(buf, &mut x, y, s.short(), Style::default().fg(health_colour(h)).add_modifier(Modifier::BOLD));
        put(buf, &mut x, y, " ", l);
    }
    put(buf, &mut x, y, " HULL ", l);
    for i in 0..FULL_HULL {
        put(buf, &mut x, y, if i < p.hull { "■" } else { "□" }, Style::default().fg(if p.hull >= 2 { GREEN } else { RED }));
    }
    put(buf, &mut x, y, "  CMP ", l);
    put(buf, &mut x, y, if p.computer_works() { "ON" } else { "OFF" }, v.fg(if p.computer_works() { GREEN } else { DIM }));
    // row 3: target, docking or hyperspace
    let y = area.y + 2;
    let mut x = x0;
    if let Some(w) = &g.warp {
        put(buf, &mut x, y, "HYPERSPACE ", l.add_modifier(Modifier::BOLD));
        let n = 20;
        let k = ((w.t / w.total) * n as f32) as usize;
        put(buf, &mut x, y, &"▮".repeat(k.min(n)), v.fg(CYAN));
        put(buf, &mut x, y, &"▯".repeat(n - k.min(n)), Style::default().fg(DIM));
    } else if g.dock > 0.0 && g.world.ships.is_empty() {
        put(buf, &mut x, y, "DOCKING ", l.add_modifier(Modifier::BOLD));
        let k = ((g.dock / 3.0) * 20.0) as usize;
        put(buf, &mut x, y, &"▮".repeat(k.min(20)), v.fg(CYAN));
    } else if let Some((s, view, locked)) = g.world.lock() {
        put(buf, &mut x, y, "TARGET ", l);
        put(buf, &mut x, y, s.kind.name(), v.fg(kind_colour(s.kind)));
        put(buf, &mut x, y, "  RANGE ", l);
        put(buf, &mut x, y, &format!("{:.0}", view.len()), v);
        if locked {
            put(buf, &mut x, y, "  LOCKED", v.fg(RED));
        } else if view.len() > LOCK_RANGE {
            put(buf, &mut x, y, "  out of range", Style::default().fg(DIM));
        }
    } else if let Some(base) = g.world.base {
        put(buf, &mut x, y, "STARBASE ", l);
        put(buf, &mut x, y, &format!("{:.0}", base.sub(p.pos).len()), v);
        put(buf, &mut x, y, "  come in slow (1) to dock", Style::default().fg(DIM));
    } else if g.world.ships.is_empty() {
        put(buf, &mut x, y, "sector quiet: G for the chart", Style::default().fg(DIM));
    } else if !p.computer_works() {
        put(buf, &mut x, y, "computer off: no tracking", Style::default().fg(DIM));
    }
    // the tracking scope, at the right
    if area.width > scope_w + 60 {
        let r = Rect::new(area.right() - scope_w - 1, area.y, scope_w, area.height);
        draw_scope(buf, r, g);
    }
}

/// Where the target sits from your nose: a dot in a small box, centred
/// when it is dead ahead.
fn draw_scope(buf: &mut Buffer, r: Rect, g: &Game) {
    fill(buf, r, Color::Rgb(0, 18, 8));
    let mut b = Braille::new(r.width, r.height);
    let (w, h) = (b.w(), b.h());
    for x in 0..w {
        b.dot(x, h / 2, Color::Rgb(30, 90, 50), 1);
    }
    for y in 0..h {
        b.dot(w / 2, y, Color::Rgb(30, 90, 50), 1);
    }
    if let Some((s, v, locked)) = g.world.lock() {
        let yaw = v.x.atan2(-v.z);
        let pitch = v.y.atan2((v.x * v.x + v.z * v.z).sqrt());
        let sx = (w as f32 / 2.0 + yaw / 0.8 * w as f32 / 2.0).clamp(0.0, w as f32 - 2.0) as i32;
        let sy = (h as f32 / 2.0 - pitch / 0.8 * h as f32 / 2.0).clamp(0.0, h as f32 - 2.0) as i32;
        let c = if locked { RED } else { kind_colour(s.kind) };
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            b.dot(sx + dx, sy + dy, c, 5);
        }
    }
    b.blit(buf, r);
}

// ---------------------------------------------------------------- screens

/// A small block font for the title: 3x5 per letter.
fn big_word(buf: &mut Buffer, area: Rect, y: u16, word: &str, c: Color) {
    fn glyph(ch: char) -> [u8; 5] {
        match ch {
            'S' => [0b111, 0b100, 0b111, 0b001, 0b111],
            'T' => [0b111, 0b010, 0b010, 0b010, 0b010],
            'A' => [0b010, 0b101, 0b111, 0b101, 0b101],
            'R' => [0b110, 0b101, 0b110, 0b101, 0b101],
            'V' => [0b101, 0b101, 0b101, 0b101, 0b010],
            'I' => [0b111, 0b010, 0b010, 0b010, 0b111],
            'G' => [0b111, 0b100, 0b101, 0b101, 0b111],
            'L' => [0b100, 0b100, 0b100, 0b100, 0b111],
            _ => [0; 5],
        }
    }
    let n = word.chars().count() as u16;
    // each pixel two cells wide and one row tall
    let total = n * 8 - 2;
    let x0 = area.x + area.width.saturating_sub(total) / 2;
    for (i, ch) in word.chars().enumerate() {
        let gph = glyph(ch);
        for (row, bits) in gph.iter().enumerate() {
            for col in 0..3u16 {
                if bits & (0b100 >> col) != 0 {
                    let shade = dim(c, 1.0 - row as f32 * 0.12);
                    text(buf, x0 + i as u16 * 8 + col * 2, y + row as u16, "██", Style::default().fg(shade));
                }
            }
        }
    }
}

fn draw_title(buf: &mut Buffer, area: Rect, g: &Game) {
    draw_space(buf, area, &g.world, false, None, Some(g.time));
    let top = area.y + 1;
    big_word(buf, area, top, "STARVIGIL", AMBER);
    centre(buf, area, top + 6, "hold the line for your starbases", Style::default().fg(DIM));
    let items = [
        "Start mission".to_string(),
        format!("Level      < {} >", g.settings.level.name()),
        format!("Up arrow   {}", if g.settings.flight_pitch { "nose down (flight)" } else { "nose up" }),
        format!("Sound      {}", if g.settings.mute { "off" } else { "on" }),
        "Quit".to_string(),
    ];
    let y0 = area.bottom().saturating_sub(10);
    for (i, it) in items.iter().enumerate() {
        let sel = i == g.title_sel;
        let s = if sel { format!("> {it:<26}") } else { format!("  {it:<26}") };
        let st = if sel { Style::default().fg(BLACK).bg(AMBER).add_modifier(Modifier::BOLD) } else { Style::default().fg(GREEN).bg(BLACK) };
        centre(buf, area, y0 + i as u16, &s, st);
    }
    let lvl = g.settings.level;
    let best = g.best[lvl.index()];
    let blurb = match lvl {
        Level::Cadet => "six fleets, four starbases, a forgiving Shoal",
        Level::Line => "nine fleets, four starbases",
        Level::Veteran => "twelve fleets, four starbases, sharper aim",
        Level::Ace => "fifteen fleets, three starbases, no mercy",
    };
    centre(buf, area, y0 + 6, blurb, Style::default().fg(DIM).bg(BLACK));
    if best > 0 {
        centre(buf, area, y0 + 7, &format!("best on {}: {} ({})", lvl.name(), best, rank(best)), Style::default().fg(DIM).bg(BLACK));
    }
    centre(buf, area, area.bottom() - 1, "arrows choose   Enter starts   ? keys   Esc quits", Style::default().fg(DIM).bg(BLACK));
}

const HELP: [(&str, &str); 16] = [
    ("Arrows", "steer (hold)"),
    ("Space", "fire lances (hold)"),
    ("0 to 9, + -", "engine setting"),
    ("F  R", "front view, rear view"),
    ("G", "galactic chart; arrows pick a sector"),
    ("H or Enter", "hyperspace to the chosen sector"),
    ("L", "sector scan from above"),
    ("Tab", "next view"),
    ("S", "shields up or down"),
    ("C  T", "tracking computer, next target"),
    ("P  M", "pause, sound"),
    ("Esc", "menu"),
    ("", ""),
    ("Docking", "at a starbase, with the sector clear,"),
    ("", "come within 30 at speed 1 or less"),
    ("Gamepad", "stick steers, A fires, bumpers speed, Y chart"),
];

fn draw_help(buf: &mut Buffer, area: Rect) {
    let w = 62.min(area.width);
    let h = (HELP.len() as u16 + 4).min(area.height);
    let r = Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 2, w, h);
    fill(buf, r, Color::Rgb(10, 14, 10));
    text(buf, r.x + 2, r.y + 1, "STARVIGIL: THE KEYS", Style::default().fg(AMBER).add_modifier(Modifier::BOLD));
    for (i, (k, d)) in HELP.iter().enumerate() {
        let y = r.y + 2 + i as u16;
        if y >= r.bottom() {
            break;
        }
        text(buf, r.x + 2, y, k, Style::default().fg(GREEN).add_modifier(Modifier::BOLD));
        text(buf, r.x + 16, y, d, Style::default().fg(WHITE));
    }
}

fn panel(buf: &mut Buffer, area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    let r = Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 2, w, h);
    fill(buf, r, Color::Rgb(10, 12, 18));
    r
}

fn draw_over(buf: &mut Buffer, area: Rect, g: &Game) {
    let Some(o) = g.outcome else { return };
    let r = panel(buf, area, 56, 12);
    let won = o == crate::game::Outcome::Won;
    let head = Style::default().fg(if won { GREEN } else { RED }).add_modifier(Modifier::BOLD);
    centre(buf, r, r.y + 1, o.headline(), head);
    let v = Style::default().fg(WHITE);
    let l = Style::default().fg(AMBER);
    centre(buf, r, r.y + 3, &format!("Shoal ships destroyed: {}", g.kills), v);
    centre(buf, r, r.y + 4, &format!("Starbases standing: {} of {}", g.galaxy.bases_alive(), g.galaxy.bases.len()), v);
    let mins = g.time as u32;
    centre(buf, r, r.y + 5, &format!("Mission time {:02}:{:02}   energy used {:.0}", mins / 60, mins % 60, g.world.player.used), v);
    centre(buf, r, r.y + 7, &format!("Score {}   Rank: {}", g.score, rank(g.score)), l.add_modifier(Modifier::BOLD));
    if g.new_best {
        centre(buf, r, r.y + 8, &format!("a new best for {}!", g.settings.level.name()), Style::default().fg(YELLOW));
    }
    let k = if g.demo.is_some() { "demo: a new mission starts soon" } else { "Enter: new mission   Esc: title" };
    centre(buf, r, r.y + 10, k, Style::default().fg(DIM));
}

fn draw_menu(buf: &mut Buffer, area: Rect, sel: usize) {
    let r = panel(buf, area, 34, 6);
    centre(buf, r, r.y + 1, "PAUSED", Style::default().fg(AMBER).add_modifier(Modifier::BOLD));
    for (i, s) in ["Back to the fight", "Abandon the mission"].iter().enumerate() {
        let st = if i == sel { Style::default().fg(BLACK).bg(AMBER) } else { Style::default().fg(GREEN) };
        centre(buf, r, r.y + 3 + i as u16, &format!(" {s:<20}"), st);
    }
}

fn draw_messages(buf: &mut Buffer, area: Rect, g: &Game) {
    let shown: Vec<_> = g.msgs.iter().rev().take(2).collect();
    for (i, m) in shown.iter().rev().enumerate() {
        let st = if m.urgent { Style::default().fg(RED).bg(BLACK).add_modifier(Modifier::BOLD) } else { Style::default().fg(GREEN).bg(BLACK) };
        let s: String = m.text.chars().take(area.width as usize - 2).collect();
        text(buf, area.x + 1, area.y + i as u16, &s, st);
    }
}

pub fn draw(f: &mut Frame, g: &Game) {
    let area = f.area();
    let buf = f.buffer_mut();
    if area.width < MIN_COLS || area.height < MIN_ROWS {
        fill(buf, area, BLACK);
        let s = format!("Starvigil needs {MIN_COLS}x{MIN_ROWS}; this is {}x{}", area.width, area.height);
        centre(buf, area, area.y + area.height / 2, &s, Style::default().fg(AMBER));
        return;
    }
    if g.phase == Phase::Title {
        draw_title(buf, area, g);
        if g.help {
            draw_help(buf, area);
        }
        return;
    }
    let view = Rect::new(area.x, area.y, area.width, area.height - HUD_ROWS);
    let hud = Rect::new(area.x, area.bottom() - HUD_ROWS, area.width, HUD_ROWS);
    match (&g.warp, g.view) {
        (Some(w), _) => {
            let k = (w.t / w.total * std::f32::consts::PI).sin();
            draw_space(buf, view, &g.world, false, Some(k), None);
            centre(buf, view, view.y + view.height / 2, "H Y P E R S P A C E", Style::default().fg(CYAN).add_modifier(Modifier::BOLD));
        }
        (None, View::Front) => draw_space(buf, view, &g.world, false, None, None),
        (None, View::Rear) => {
            draw_space(buf, view, &g.world, true, None, None);
            text(buf, view.right() - 11, view.y + 2, "REAR VIEW", Style::default().fg(CYAN));
        }
        (None, View::Chart) => draw_chart(buf, view, g),
        (None, View::Scan) => draw_scan(buf, view, &g.world),
    }
    if g.view != View::Chart || g.warp.is_some() {
        draw_messages(buf, view, g);
    } else if let Some(m) = g.msgs.last() {
        let st = if m.urgent { Style::default().fg(RED) } else { Style::default().fg(GREEN) };
        let s: String = m.text.chars().take(view.width as usize - 2).collect();
        text(buf, view.x + 1, view.bottom() - 1, &s, st);
    }
    draw_hud(buf, hud, g);
    if g.paused && g.menu.is_none() {
        let r = panel(buf, view, 30, 3);
        centre(buf, r, r.y + 1, "PAUSED: P to go on", Style::default().fg(AMBER));
    }
    if let Some(sel) = g.menu {
        draw_menu(buf, view, sel);
    }
    if g.phase == Phase::Over {
        draw_over(buf, view, g);
    }
    if g.help {
        draw_help(buf, area);
    }
    if g.demo.is_some() {
        text(buf, area.right() - 6, area.y, "DEMO", Style::default().fg(BLACK).bg(AMBER));
    }
}
