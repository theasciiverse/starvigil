//! Starvigil: a first-person space fight in the terminal. The Shoal's
//! fleets are closing on your starbases across a chart of sectors; jump
//! in, fight them from the cockpit, and get home to refuel and repair.

mod audio;
mod galaxy;
mod game;
mod input;
mod models;
mod pilot;
mod raster;
mod render;
mod rng;
mod world;

use game::{Game, Settings, Start};
use input::Input;
use ratatui::crossterm::event::{self, Event, KeyboardEnhancementFlags, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::supports_keyboard_enhancement;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

const HELP: &str = "starvigil [options]

A first-person space fight in the terminal. The Shoal's fleets are closing
on your starbases: jump across the galactic chart, fight them from the
cockpit, and dock to refuel and repair. In the game, ? shows every key.

  --play            straight into a mission
  --demo            watch the demo pilot fly missions (any key ends it)
  --level NAME      cadet, line, veteran or ace (remembered)
  --mute            no sound
  --seed N          the same galaxy every time
  --fps N           frames drawn a second (default 30)
  --version

Settings, best scores and the session log are in $XDG_STATE_HOME/starvigil
(~/.local/state/starvigil); STARVIGIL_LOG sets the log level (default info).";

/// The state folder: settings, best scores, the session log. Never the
/// real one in tests.
pub fn state_dir() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    let dir = std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))?
        .join("starvigil");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

fn init_logging() -> Option<PathBuf> {
    let path = state_dir()?.join("session.log");
    let file = std::fs::File::create(&path).ok()?;
    env_logger::Builder::new()
        .filter_level(log::LevelFilter::Info)
        .parse_env("STARVIGIL_LOG")
        .target(env_logger::Target::Pipe(Box::new(file)))
        .format(|buf, rec| writeln!(buf, "{} {:<5} {}", buf.timestamp_millis(), rec.level(), rec.args()))
        .init();
    Some(path)
}

struct Args {
    start: Start,
    settings: Settings,
    mute: bool,
    seed: Option<u64>,
    fps: u32,
}

fn parse_args() -> Result<Option<Args>, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut a = Args { start: Start::Title, settings: Settings::load(), mute: false, seed: None, fps: 30 };
    let mut i = 0;
    let value = |i: usize, flag: &str| args.get(i + 1).cloned().ok_or(format!("{flag} needs a value"));
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(None);
            }
            "--version" | "-V" => {
                println!("starvigil {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            "--play" => a.start = Start::Play,
            "--demo" => a.start = Start::Demo,
            "--mute" => a.mute = true,
            "--level" => {
                let v = value(i, "--level")?;
                a.settings.level = galaxy::Level::ALL.into_iter().find(|l| l.name().eq_ignore_ascii_case(&v)).ok_or(format!("--level {v}: try cadet, line, veteran or ace"))?;
                a.settings.save();
                i += 1;
            }
            "--seed" => {
                let v = value(i, "--seed")?;
                a.seed = Some(v.parse().map_err(|_| format!("--seed {v}: not a number"))?);
                i += 1;
            }
            "--fps" => {
                let v = value(i, "--fps")?;
                a.fps = v.parse::<u32>().map_err(|_| format!("--fps {v}: not a number"))?.clamp(5, 60);
                i += 1;
            }
            other => return Err(format!("unknown option {other} (try --help)")),
        }
        i += 1;
    }
    Ok(Some(a))
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(Some(a)) => a,
        Ok(None) => return ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("starvigil: {e}");
            return ExitCode::from(2);
        }
    };
    let log_path = init_logging();
    log::info!("starvigil {} starting", env!("CARGO_PKG_VERSION"));
    let mute = args.mute || args.settings.mute || args.start == Start::Demo && std::env::var_os("STARVIGIL_DEMO_SOUND").is_none();
    // open audio before the alternate screen, so any ALSA chatter lands above it
    let mut audio = audio::Audio::new(false);
    if mute {
        audio.toggle_mute();
    }
    log::info!("audio available {} muted {}", audio.available(), audio.muted);
    let seed = args.seed.unwrap_or_else(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64));
    let mut terminal = ratatui::init();
    let kitty = supports_keyboard_enhancement().unwrap_or(false);
    if kitty {
        let flags = KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES | KeyboardEnhancementFlags::REPORT_EVENT_TYPES;
        let _ = execute!(io::stdout(), PushKeyboardEnhancementFlags(flags));
    }
    log::info!("kitty keyboard protocol: {kitty}");
    let mut input = Input::new(kitty);
    input.open_pad();
    let mut settings = args.settings;
    settings.mute = audio.muted;
    let mut game = Game::new(args.start, settings, seed);
    let result = run(&mut terminal, &mut game, &mut input, &mut audio, args.fps);
    if kitty {
        let _ = execute!(io::stdout(), PopKeyboardEnhancementFlags);
    }
    ratatui::restore();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            log::error!("{e}");
            eprintln!("starvigil: {e}");
            if let Some(p) = log_path {
                eprintln!("session log: {}", p.display());
            }
            ExitCode::FAILURE
        }
    }
}

fn run(terminal: &mut ratatui::DefaultTerminal, game: &mut Game, input: &mut Input, audio: &mut audio::Audio, fps: u32) -> io::Result<()> {
    let frame = Duration::from_secs_f32(1.0 / fps as f32);
    let mut last = Instant::now();
    let mut acc = 0.0f32;
    let mut snapshot = Instant::now();
    loop {
        let frame_start = Instant::now();
        input.poll_pad();
        while event::poll(Duration::ZERO)? {
            match event::read()? {
                Event::Key(k) => {
                    log::debug!("key {:?} {:?} {:?}", k.code, k.kind, k.modifiers);
                    input.on_key(k, Instant::now());
                }
                Event::Resize(w, h) => log::info!("resize {w}x{h}"),
                _ => {}
            }
        }
        let now = Instant::now();
        acc += now.duration_since(last).as_secs_f32().min(0.1);
        last = now;
        while acc >= world::DT {
            acc -= world::DT;
            let steer = input.steer(Instant::now());
            game.tick(input, steer, audio);
            if game.exit {
                return Ok(());
            }
        }
        terminal.draw(|f| render::draw(f, game))?;
        if snapshot.elapsed() >= Duration::from_secs(1) {
            snapshot = Instant::now();
            let p = &game.world.player;
            log::debug!(
                "snapshot phase {:?} view {:?} sector {:?} cursor {:?} speed {} energy {:.0} hull {} shields {} sys {:?} ships {} shots {} fleets {} bases {} warp {}",
                game.phase,
                game.view,
                game.sector,
                game.cursor,
                p.setting,
                p.energy,
                p.hull,
                p.shields_up(),
                p.sys,
                game.world.ships.len(),
                game.world.shots.len(),
                game.galaxy.fleets.len(),
                game.galaxy.bases_alive(),
                game.warp.is_some()
            );
        }
        let spent = frame_start.elapsed();
        if spent < frame {
            let _ = event::poll(frame - spent)?;
        }
    }
}
