//! The whole chain: Wobble, Saturate, Degrade, Noise, Tone, Space, then the dry/wet mix and the
//! output gain (ADR 0003).
//!
//! Every module fades in and out over `FADE_SECONDS` when switched, and counts as off while its
//! amount is zero. A module that's fully off is skipped, so its signal passes through
//! untouched. The chain's latency is fixed by the wobble's centre delay plus the oversampler's
//! round trip; the dry signal, and Saturate when it's off, are delayed to match, so the mix
//! never combs.

use super::degrade::{Degrade, DegradeSettings};
use super::delay::FixedDelay;
use super::noise::{NoiseSettings, NoiseSource};
use super::oversampling::{Factor, Oversampler};
use super::saturate::{Saturate, SaturateSettings};
use super::space::{Space, SpaceSettings};
use super::tone::{Tone, ToneSettings};
use super::wobble::{Wobble, WobbleSettings};

pub const MAX_CHANNELS: usize = 2;
/// How long switching a module on or off takes.
pub const FADE_SECONDS: f32 = 0.01;

/// The modules, in the order the signal meets them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Module {
    Wobble,
    Saturate,
    Degrade,
    Noise,
    Tone,
    Space,
}

impl Module {
    pub const ALL: [Module; 6] = [Module::Wobble, Module::Saturate, Module::Degrade, Module::Noise, Module::Tone, Module::Space];
}

/// The chain's settings for one sample: every amount already scaled by the macro.
#[derive(Debug, Clone, Copy, Default)]
pub struct Settings {
    /// Each module's switch, in `Module::ALL` order.
    pub enabled: [bool; 6],
    pub wobble: WobbleSettings,
    pub saturate: SaturateSettings,
    pub degrade: DegradeSettings,
    pub noise: NoiseSettings,
    pub tone: ToneSettings,
    pub space: SpaceSettings,
    /// 0 (dry) to 1 (wet).
    pub mix: f32,
    /// The output gain, as a factor.
    pub output: f32,
}

impl Settings {
    /// The amount each module runs at, in `Module::ALL` order.
    pub fn amounts(&self) -> [f32; 6] {
        [
            self.wobble.amount,
            self.saturate.amount,
            self.degrade.amount,
            self.noise.amount,
            self.tone.amount,
            self.space.amount,
        ]
    }
}

/// A linear fade between 0 and 1.
#[derive(Debug, Clone, Copy)]
struct Fade {
    value: f32,
    step: f32,
}

impl Fade {
    #[inline]
    fn next(&mut self, on: bool) -> f32 {
        self.value = if on { (self.value + self.step).min(1.0) } else { (self.value - self.step).max(0.0) };
        self.value
    }
}

pub struct Engine {
    wobble: Wobble,
    saturate: Saturate,
    /// Saturate's stand-in while it's off: the oversampler's latency.
    saturate_bypass: [FixedDelay; MAX_CHANNELS],
    degrade: Degrade,
    noise: NoiseSource,
    tone: Tone,
    space: Space,
    dry: [FixedDelay; MAX_CHANNELS],
    fades: [Fade; 6],
}

impl Engine {
    pub fn new(sample_rate: f32, factor: Factor) -> Self {
        let wobble = Wobble::new(sample_rate);
        let most = wobble.center() + Oversampler::latency_for(Factor::X8);
        let step = 1.0 / (FADE_SECONDS * sample_rate).max(1.0);
        let mut engine = Self {
            wobble,
            saturate: Saturate::new(factor),
            saturate_bypass: std::array::from_fn(|_| FixedDelay::new(Oversampler::latency_for(Factor::X8))),
            degrade: Degrade::new(sample_rate),
            noise: NoiseSource::new(sample_rate),
            tone: Tone::new(sample_rate),
            space: Space::new(sample_rate),
            dry: std::array::from_fn(|_| FixedDelay::new(most)),
            fades: [Fade { value: 0.0, step }; 6],
        };
        engine.set_oversampling(factor);
        engine
    }

    /// The chain's delay in samples, which the plugin reports to the host.
    pub fn latency(&self) -> usize {
        self.wobble.center() + self.saturate.latency()
    }

    pub fn oversampling(&self) -> Factor {
        self.saturate.factor()
    }

    /// Changes the oversampling, and with it the latency. Clears the saturation's filters.
    pub fn set_oversampling(&mut self, factor: Factor) {
        self.saturate.set_factor(factor);
        let latency = self.saturate.latency();
        for d in &mut self.saturate_bypass {
            d.set_delay(latency);
        }
        let total = self.latency();
        for d in &mut self.dry {
            d.set_delay(total);
        }
    }

    /// Clears every module's state, and starts each module at its current switch, unfaded.
    pub fn reset(&mut self, settings: &Settings) {
        self.wobble.reset();
        self.saturate.reset();
        for d in self.saturate_bypass.iter_mut().chain(&mut self.dry) {
            d.reset();
        }
        self.degrade.reset();
        self.noise.reset();
        self.tone.reset();
        self.space.reset();
        let amounts = settings.amounts();
        for (i, fade) in self.fades.iter_mut().enumerate() {
            fade.value = if settings.enabled[i] && amounts[i] > 0.0 { 1.0 } else { 0.0 };
        }
    }

    /// Each module's fade, from 0 (off) to 1 (on).
    pub fn fades(&self) -> [f32; 6] {
        self.fades.map(|f| f.value)
    }

    /// How far the wobble has each channel's delay from the centre, in ms.
    pub fn wobble_ms(&self) -> [f32; MAX_CHANNELS] {
        self.wobble.excursion_ms()
    }

    /// The gain the noise follower gives the noise now.
    pub fn noise_follow_gain(&self) -> f32 {
        self.noise.follow_gain()
    }

    /// Processes one frame: `input` and `output` have one sample per channel, one or two.
    #[inline]
    pub fn process(&mut self, s: &Settings, input: &[f32], output: &mut [f32]) {
        let n = input.len().min(MAX_CHANNELS);
        let amounts = s.amounts();
        let mut w = [0.0f32; 6];
        for i in 0..6 {
            let was = self.fades[i].value;
            w[i] = self.fades[i].next(s.enabled[i] && amounts[i] > 0.0);
            // A module coming back on starts from silence, not from where it stopped.
            if was == 0.0 && w[i] > 0.0 {
                self.clear(Module::ALL[i]);
            }
        }
        // Non-finite input is treated as silence, so one bad sample can't poison the room.
        let mut x = [0.0f32; MAX_CHANNELS];
        for c in 0..n {
            x[c] = if input[c].is_finite() { input[c] } else { 0.0 };
        }
        let clean = x;
        let mut a = [0.0f32; MAX_CHANNELS];
        let mut b = [0.0f32; MAX_CHANNELS];

        // Wobble: always pushes through the line, so a still line keeps the latency.
        self.wobble.process(&s.wobble, w[0] > 0.0, &x[..n], &mut a[..n], &mut b[..n]);
        for c in 0..n {
            x[c] = if w[0] >= 1.0 { a[c] } else { b[c] + w[0] * (a[c] - b[c]) };
        }

        // Saturate: the bypass delay always runs, so switching never jumps in time.
        for c in 0..n {
            b[c] = self.saturate_bypass[c].process(x[c]);
        }
        if w[1] > 0.0 {
            a = x;
            self.saturate.process(&s.saturate, &mut a[..n]);
            for c in 0..n {
                x[c] = b[c] + w[1] * (a[c] - b[c]);
            }
        } else {
            x = b;
        }

        // The dry signal, delayed by the chain's latency.
        let mut dry = [0.0f32; MAX_CHANNELS];
        for c in 0..n {
            dry[c] = self.dry[c].process(clean[c]);
        }
        self.noise.track(&dry[..n], s.noise.follow);

        if w[2] > 0.0 {
            a = x;
            self.degrade.process(&s.degrade, &mut a[..n]);
            mix_into(&mut x[..n], &a[..n], w[2]);
        }

        if w[3] > 0.0 {
            self.noise.next(&s.noise, w[3], &mut a[..n]);
            for c in 0..n {
                x[c] += a[c];
            }
        }

        if w[4] > 0.0 {
            a = x;
            self.tone.process(&s.tone, &mut a[..n]);
            mix_into(&mut x[..n], &a[..n], w[4]);
        }

        if w[5] > 0.0 {
            self.space.process(&s.space, &x[..n], &mut a[..n]);
            let level = w[5] * s.space.amount.clamp(0.0, 1.0);
            for c in 0..n {
                x[c] += level * a[c];
            }
        }

        let mix = s.mix.clamp(0.0, 1.0);
        for c in 0..n {
            let y = if mix >= 1.0 { x[c] } else { dry[c] + mix * (x[c] - dry[c]) };
            output[c] = y * s.output;
        }
    }

    fn clear(&mut self, module: Module) {
        match module {
            Module::Wobble => {}
            Module::Saturate => self.saturate.reset(),
            Module::Degrade => self.degrade.reset(),
            Module::Noise => {}
            Module::Tone => self.tone.reset(),
            Module::Space => self.space.reset(),
        }
    }
}

/// Crossfades `x` towards `wet` by `w`, leaving it exactly `wet` at 1.
#[inline]
fn mix_into(x: &mut [f32], wet: &[f32], w: f32) {
    for (x, &y) in x.iter_mut().zip(wet) {
        *x = if w >= 1.0 { y } else { *x + w * (y - *x) };
    }
}
