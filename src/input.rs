//! Keyboard and gamepad.
//!
//! - Arrows: steer (held); Space: fire lances (held)
//! - 0-9: engine setting; + and -: one step up or down
//! - F front view, R rear view, G galactic chart, L sector scan, Tab: next view
//! - S shields, C tracking computer, T next target
//! - H hyperspace to the sector chosen on the chart (Enter on the chart too)
//! - P pause, M sound, ? help, Esc menu
//!
//! Gamepad (gilrs, as tspace): left stick or d-pad steers (the d-pad moves
//! the chart cursor on the chart), A or right trigger fires, A also
//! confirms, bumpers change the engine setting, left trigger picks the
//! next target, X shields, Y chart, Back next view, B jumps on the chart,
//! Start menu. Only pads in SDL's controller database count;
//! `STARVIGIL_ANY_PAD=1` accepts everything.
//!
//! With the kitty keyboard protocol presses and releases are exact.
//! Elsewhere a key counts as held while press/repeat events keep arriving
//! (Panzer's rule).

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::time::{Duration, Instant};

#[cfg(feature = "gamepad")]
const STICK: f32 = 0.2;

#[cfg(feature = "gamepad")]
fn usable_pad(p: &gilrs::Gamepad) -> bool {
    p.mapping_source() == gilrs::MappingSource::SdlMappings || std::env::var("STARVIGIL_ANY_PAD").is_ok_and(|v| v == "1")
}

const PRE_REPEAT: Duration = Duration::from_millis(300);
const REPEAT_GAP: Duration = Duration::from_millis(110);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Key {
    Up,
    Down,
    Left,
    Right,
    Fire,
}
const KEYS: usize = 5;

#[derive(Clone, Copy, Default)]
struct Hold {
    down: bool,
    last: Option<Instant>,
    repeats: u32,
}

impl Hold {
    fn held(&self, exact: bool, now: Instant) -> bool {
        if exact {
            return self.down;
        }
        let Some(last) = self.last else { return false };
        let window = if self.repeats == 0 { PRE_REPEAT } else { REPEAT_GAP };
        now.duration_since(last) <= window
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Front,
    Rear,
    Chart,
    Scan,
}

/// Commands, as edges.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Speed(u8),
    Faster,
    Slower,
    Shields,
    Computer,
    Target,
    View(View),
    NextView,
    Jump,
    Confirm,
    Back,
    Up,
    Down,
    Left,
    Right,
    Pause,
    Help,
    Mute,
    Exit,
}

pub struct Input {
    pub exact: bool,
    holds: [Hold; KEYS],
    pub acts: Vec<Act>,
    #[cfg(feature = "gamepad")]
    gilrs: Option<gilrs::Gilrs>,
    #[cfg(feature = "gamepad")]
    pad: Option<gilrs::GamepadId>,
    pub pad_name: Option<String>,
}

/// Held steering for one step.
#[derive(Clone, Copy, Default, Debug)]
pub struct Steer {
    pub yaw: f32,
    pub pitch: f32,
    pub fire: bool,
}

impl Input {
    pub fn new(exact: bool) -> Input {
        Input {
            exact,
            holds: [Hold::default(); KEYS],
            acts: Vec::new(),
            #[cfg(feature = "gamepad")]
            gilrs: None,
            #[cfg(feature = "gamepad")]
            pad: None,
            pad_name: None,
        }
    }

    pub fn open_pad(&mut self) {
        #[cfg(feature = "gamepad")]
        match gilrs::Gilrs::new() {
            Ok(g) => {
                let all: Vec<_> = g.gamepads().map(|(id, p)| (id, p.name().to_string(), usable_pad(&p))).collect();
                log::info!("gamepads (name, used): {:?}", all.iter().map(|(_, n, u)| (n, u)).collect::<Vec<_>>());
                if let Some((id, name, _)) = all.into_iter().find(|(_, _, used)| *used) {
                    self.pad = Some(id);
                    self.pad_name = Some(name);
                }
                self.gilrs = Some(g);
            }
            Err(e) => log::warn!("gamepad support unavailable: {e}"),
        }
    }

    /// Drain gamepad events into commands; call once per frame.
    pub fn poll_pad(&mut self) {
        #[cfg(feature = "gamepad")]
        {
            use gilrs::{Button, EventType};
            let Some(g) = &mut self.gilrs else { return };
            let mut events = Vec::new();
            while let Some(ev) = g.next_event() {
                events.push(ev);
            }
            for ev in events {
                let g = self.gilrs.as_ref().unwrap();
                let pad = g.gamepad(ev.id);
                if !usable_pad(&pad) {
                    continue;
                }
                match ev.event {
                    EventType::Connected => {
                        self.pad = Some(ev.id);
                        self.pad_name = Some(pad.name().to_string());
                        log::info!("gamepad connected: {:?}", self.pad_name);
                    }
                    EventType::Disconnected if self.pad == Some(ev.id) => {
                        log::info!("gamepad disconnected");
                        self.pad = None;
                        self.pad_name = None;
                    }
                    EventType::ButtonPressed(b, _) => {
                        self.pad = Some(ev.id);
                        log::debug!("pad button {b:?}");
                        let act = match b {
                            Button::South => Some(Act::Confirm),
                            Button::East => Some(Act::Jump),
                            Button::West => Some(Act::Shields),
                            Button::North => Some(Act::View(View::Chart)),
                            Button::LeftTrigger => Some(Act::Slower),
                            Button::RightTrigger => Some(Act::Faster),
                            Button::LeftTrigger2 => Some(Act::Target),
                            Button::Start => Some(Act::Back),
                            Button::Select => Some(Act::NextView),
                            Button::DPadUp => Some(Act::Up),
                            Button::DPadDown => Some(Act::Down),
                            Button::DPadLeft => Some(Act::Left),
                            Button::DPadRight => Some(Act::Right),
                            _ => None,
                        };
                        self.acts.extend(act);
                    }
                    _ => {}
                }
            }
        }
    }

    /// What the pad holds right now: (yaw, pitch, fire).
    fn pad_held(&self) -> (f32, f32, bool) {
        #[cfg(feature = "gamepad")]
        if let (Some(g), Some(id)) = (&self.gilrs, self.pad) {
            use gilrs::{Axis, Button};
            let p = g.gamepad(id);
            let axis = |a: Axis| p.axis_data(a).map_or(0.0, |d| d.value());
            let button = |b: Button| p.is_pressed(b);
            let dead = |v: f32| if v.abs() < STICK { 0.0 } else { v };
            let mut yaw = dead(axis(Axis::LeftStickX));
            let mut pitch = dead(axis(Axis::LeftStickY));
            if button(Button::DPadLeft) {
                yaw = -1.0;
            }
            if button(Button::DPadRight) {
                yaw = 1.0;
            }
            if button(Button::DPadUp) {
                pitch = 1.0;
            }
            if button(Button::DPadDown) {
                pitch = -1.0;
            }
            let fire = button(Button::South) || p.button_data(Button::RightTrigger2).is_some_and(|d| d.value() > 0.3);
            return (yaw, pitch, fire);
        }
        (0.0, 0.0, false)
    }

    pub fn on_key(&mut self, k: KeyEvent, now: Instant) {
        let press = k.kind != KeyEventKind::Release;
        let fresh = k.kind == KeyEventKind::Press;
        let held = match k.code {
            KeyCode::Up => Some(Key::Up),
            KeyCode::Down => Some(Key::Down),
            KeyCode::Left => Some(Key::Left),
            KeyCode::Right => Some(Key::Right),
            KeyCode::Char(' ') => Some(Key::Fire),
            _ => None,
        };
        if let Some(key) = held {
            let h = &mut self.holds[key as usize];
            if self.exact {
                h.down = press;
            } else {
                // without release events every repeat arrives as a press
                if h.held(false, now) {
                    h.repeats += 1;
                } else {
                    h.repeats = 0;
                }
                h.last = Some(now);
            }
            if fresh {
                // the same keys move through menus and the chart
                self.acts.push(match key {
                    Key::Up => Act::Up,
                    Key::Down => Act::Down,
                    Key::Left => Act::Left,
                    Key::Right => Act::Right,
                    Key::Fire => Act::Confirm,
                });
            }
            return;
        }
        if !fresh {
            return;
        }
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let act = match k.code {
            KeyCode::Char('c') if ctrl => Act::Exit,
            KeyCode::Char(c @ '0'..='9') => Act::Speed(c as u8 - b'0'),
            KeyCode::Char('+' | '=') => Act::Faster,
            KeyCode::Char('-' | '_') => Act::Slower,
            KeyCode::Char('f' | 'F') => Act::View(View::Front),
            KeyCode::Char('r' | 'R') => Act::View(View::Rear),
            KeyCode::Char('g' | 'G') => Act::View(View::Chart),
            KeyCode::Char('l' | 'L') => Act::View(View::Scan),
            KeyCode::Tab => Act::NextView,
            KeyCode::Char('s' | 'S') => Act::Shields,
            KeyCode::Char('c' | 'C') => Act::Computer,
            KeyCode::Char('t' | 'T') => Act::Target,
            KeyCode::Char('h' | 'H') => Act::Jump,
            KeyCode::Enter => Act::Confirm,
            KeyCode::Esc => Act::Back,
            KeyCode::Char('p' | 'P') => Act::Pause,
            KeyCode::Char('m' | 'M') => Act::Mute,
            KeyCode::Char('?') | KeyCode::F(1) => Act::Help,
            KeyCode::Char('q' | 'Q') => Act::Back,
            _ => return,
        };
        self.acts.push(act);
    }


    pub fn steer(&self, now: Instant) -> Steer {
        let (py, pp, pf) = self.pad_held();
        let held = |k: Key| self.holds[k as usize].held(self.exact, now);
        let mut yaw = py;
        let mut pitch = pp;
        if held(Key::Left) {
            yaw -= 1.0;
        }
        if held(Key::Right) {
            yaw += 1.0;
        }
        if held(Key::Up) {
            pitch += 1.0;
        }
        if held(Key::Down) {
            pitch -= 1.0;
        }
        Steer { yaw: yaw.clamp(-1.0, 1.0), pitch: pitch.clamp(-1.0, 1.0), fire: held(Key::Fire) || pf }
    }
}
