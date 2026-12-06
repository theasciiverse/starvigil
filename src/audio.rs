//! All sound is synthesised here; Starvigil ships no audio files.
//!
//! One-shot effects are rendered once at start-up into sample buffers. One
//! endless source plays your engines, a hum that rises with the setting.
//! The layout is tspace's (from Panzer).
//!
//! Without an audio device, or with `--mute`, every call does nothing.

use rodio::buffer::SamplesBuffer;
use rodio::{MixerDeviceSink, Source};
use std::f32::consts::TAU;
use std::num::NonZero;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::{Duration, Instant};

const SR: u32 = 44_100;
const SRF: f32 = SR as f32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sfx {
    Lance,
    Spark,
    Boom,
    BigBoom,
    ShieldHit,
    HullHit,
    Struck,
    Alert,
    Warp,
    Arrive,
    Dock,
    Select,
    Win,
    Lose,
}

const ALL_SFX: [Sfx; 14] = [Sfx::Lance, Sfx::Spark, Sfx::Boom, Sfx::BigBoom, Sfx::ShieldHit, Sfx::HullHit, Sfx::Struck, Sfx::Alert, Sfx::Warp, Sfx::Arrive, Sfx::Dock, Sfx::Select, Sfx::Win, Sfx::Lose];

pub struct Audio {
    // the sink must outlive everything playing on its mixer
    sink: Option<MixerDeviceSink>,
    bank: Vec<SamplesBuffer>,
    engine: Arc<AtomicU8>,
    silent: Arc<AtomicBool>,
    pub muted: bool,
    last: [Option<Instant>; ALL_SFX.len()],
}

impl Audio {
    pub fn new(muted: bool) -> Audio {
        // never any sound in tests
        let muted = muted || cfg!(test);
        let sink = if muted {
            None
        } else {
            match rodio::DeviceSinkBuilder::open_default_sink() {
                Ok(mut s) => {
                    s.log_on_drop(false);
                    Some(s)
                }
                Err(e) => {
                    log::warn!("no audio: {e}");
                    None
                }
            }
        };
        let engine = Arc::new(AtomicU8::new(0));
        let silent = Arc::new(AtomicBool::new(false));
        let bank = if sink.is_some() { ALL_SFX.iter().map(|&s| buffer(render_sfx(s))).collect() } else { Vec::new() };
        if let Some(s) = &sink {
            s.mixer().add(Engine::new(engine.clone(), silent.clone()));
        }
        Audio { sink, bank, engine, silent, muted, last: [None; ALL_SFX.len()] }
    }

    pub fn available(&self) -> bool {
        self.sink.is_some()
    }

    pub fn play(&mut self, sfx: Sfx, volume: f32) {
        if self.muted {
            return;
        }
        let Some(sink) = &self.sink else { return };
        let i = ALL_SFX.iter().position(|&s| s == sfx).unwrap_or(0);
        let now = Instant::now();
        if self.last[i].is_some_and(|t| now.duration_since(t) < Duration::from_millis(40)) {
            return;
        }
        self.last[i] = Some(now);
        sink.mixer().add(self.bank[i].clone().amplify(volume));
    }

    /// Your engines, 0 (off) to 9.
    pub fn set_engine(&mut self, level: u8) {
        self.engine.store(level, Ordering::Relaxed);
    }

    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        self.silent.store(self.muted, Ordering::Relaxed);
    }
}

fn buffer(samples: Vec<f32>) -> SamplesBuffer {
    SamplesBuffer::new(NonZero::new(1).unwrap(), NonZero::new(SR).unwrap(), samples)
}

struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

fn midi(n: f32) -> f32 {
    440.0 * 2f32.powf((n - 69.0) / 12.0)
}

fn tri(ph: f32) -> f32 {
    let p = ph - ph.floor();
    4.0 * (p - 0.5).abs() - 1.0
}

fn square(ph: f32) -> f32 {
    if ph - ph.floor() < 0.5 { 1.0 } else { -1.0 }
}

/// `dur` seconds of samples from `f(t, noise)`.
fn synth(dur: f32, mut f: impl FnMut(f32, &mut Noise) -> f32) -> Vec<f32> {
    let mut n = Noise(0x1234_5678);
    (0..(dur * SRF) as usize).map(|i| f(i as f32 / SRF, &mut n)).collect()
}

/// A little tune: (midi note, seconds) with a soft attack.
fn tune(notes: &[(f32, f32)], gain: f32, wave: fn(f32) -> f32) -> Vec<f32> {
    let mut out = Vec::new();
    let mut ph = 0.0f32;
    for &(n, d) in notes {
        let len = (d * SRF) as usize;
        for i in 0..len {
            let t = i as f32 / SRF;
            if n <= 0.0 {
                out.push(0.0); // a rest
                continue;
            }
            ph += midi(n) / SRF;
            let env = (t / 0.01).min(1.0) * ((d - t) / 0.03).clamp(0.0, 1.0);
            out.push(wave(ph) * env * gain);
        }
    }
    out
}

fn render_sfx(s: Sfx) -> Vec<f32> {
    match s {
        // a bright falling zip
        Sfx::Lance => {
            let mut ph = 0.0f32;
            synth(0.14, |t, _| {
                ph += (2400.0 * (-t * 16.0).exp() + 500.0) / SRF;
                (tri(ph) * 0.6 + square(ph * 0.5) * 0.2) * (-t * 22.0).exp() * 0.2
            })
        }
        // the Shoal's sparks crackle
        Sfx::Spark => synth(0.12, |t, n| ((TAU * 300.0 * t).sin() * 0.4 + n.next() * 0.6) * (-t * 30.0).exp() * 0.12),
        Sfx::Boom | Sfx::BigBoom => {
            let big = s == Sfx::BigBoom;
            let (mut ph, mut lp, mut lp2) = (0.0f32, 0.0f32, 0.0f32);
            synth(if big { 1.6 } else { 1.0 }, |t, n| {
                ph += (30.0 + 80.0 * (-t * 7.0).exp()) / SRF;
                lp += (n.next() - lp) * (0.03 + 0.35 * (-t * 6.0).exp());
                lp2 += (lp - lp2) * 0.5;
                let fall = if big { 2.2 } else { 3.5 };
                (lp2 * 1.7 * (-t * fall).exp() + (ph * TAU).sin() * 0.6 * (-t * 5.0).exp()).clamp(-1.0, 1.0) * 0.8
            })
        }
        Sfx::ShieldHit => {
            let mut ph = 0.0f32;
            synth(0.35, |t, n| {
                ph += (180.0 + 60.0 * (TAU * 30.0 * t).sin()) / SRF;
                ((ph * TAU).sin() * 0.6 + n.next() * 0.3) * (-t * 9.0).exp() * 0.45
            })
        }
        Sfx::HullHit => {
            let mut lp = 0.0f32;
            synth(0.5, |t, n| {
                lp += (n.next() - lp) * 0.2;
                ((TAU * 70.0 * t).sin() * 0.5 + lp * 1.2).clamp(-1.0, 1.0) * (-t * 6.0).exp() * 0.7
            })
        }
        Sfx::Struck => synth(0.08, |t, n| (n.next() * 0.5 + (TAU * 900.0 * t).sin() * 0.5) * (-t * 50.0).exp() * 0.3),
        // the red alert: two rising whoops
        Sfx::Alert => {
            let mut ph = 0.0f32;
            synth(0.9, |t, _| {
                let k = (t % 0.45) / 0.45;
                ph += (500.0 + 500.0 * k) / SRF;
                square(ph) * (1.0 - k).min(k * 20.0).min(1.0) * 0.12
            })
        }
        // hyperspace: a long rising rush
        Sfx::Warp => {
            let (mut ph, mut lp) = (0.0f32, 0.0f32);
            synth(2.4, |t, n| {
                ph += (60.0 + 400.0 * (t / 2.4).powi(2)) / SRF;
                lp += (n.next() - lp) * (0.02 + 0.2 * t / 2.4);
                (tri(ph) * 0.4 + lp * 0.9) * (t / 0.4).min(1.0) * ((2.4 - t) / 0.3).clamp(0.0, 1.0) * 0.4
            })
        }
        Sfx::Arrive => {
            let mut ph = 0.0f32;
            synth(0.4, |t, _| {
                ph += (900.0 * (-t * 6.0).exp() + 120.0) / SRF;
                tri(ph) * (-t * 7.0).exp() * 0.3
            })
        }
        Sfx::Dock => tune(&[(67.0, 0.1), (71.0, 0.1), (74.0, 0.1), (79.0, 0.3)], 0.2, tri),
        Sfx::Select => tune(&[(81.0, 0.04)], 0.18, tri),
        Sfx::Win => tune(&[(72.0, 0.15), (76.0, 0.15), (79.0, 0.15), (84.0, 0.2), (79.0, 0.12), (84.0, 0.6)], 0.22, square),
        Sfx::Lose => tune(&[(67.0, 0.3), (63.0, 0.3), (60.0, 0.3), (55.0, 0.9)], 0.2, tri),
    }
}

/// The endless engine voice: filtered noise plus a low tone, following
/// the engine setting.
struct Engine {
    level: Arc<AtomicU8>,
    silent: Arc<AtomicBool>,
    noise: Noise,
    lp: f32,
    ph: f32,
    gain: f32,
}

impl Engine {
    fn new(level: Arc<AtomicU8>, silent: Arc<AtomicBool>) -> Engine {
        Engine { level, silent, noise: Noise(0x0bad_cafe), lp: 0.0, ph: 0.0, gain: 0.0 }
    }
}

impl Iterator for Engine {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let level = if self.silent.load(Ordering::Relaxed) { 0 } else { self.level.load(Ordering::Relaxed) };
        let l = level.min(9) as f32 / 9.0;
        let target = if level == 0 { 0.0 } else { 0.05 + 0.12 * l };
        self.gain += (target - self.gain) * 0.0008;
        let cutoff = 0.03 + 0.08 * l;
        self.lp += (self.noise.next() - self.lp) * cutoff;
        self.ph += (45.0 + 40.0 * l) / SRF;
        Some((self.lp * 1.4 + (self.ph * TAU).sin() * 0.3) * self.gain)
    }
}

impl Source for Engine {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> rodio::ChannelCount {
        NonZero::new(1).unwrap()
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        NonZero::new(SR).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_render_and_stay_in_range() {
        for s in ALL_SFX {
            let v = render_sfx(s);
            assert!(!v.is_empty(), "{s:?}");
            assert!(v.iter().all(|x| x.is_finite() && x.abs() <= 1.0), "{s:?} out of range");
        }
        let mut e = Engine::new(Arc::new(AtomicU8::new(9)), Arc::new(AtomicBool::new(false)));
        assert!((0..SR).filter_map(|_| e.next()).all(|x| x.abs() <= 1.0));
        assert!(!Audio::new(false).available(), "tests stay silent");
    }
}
