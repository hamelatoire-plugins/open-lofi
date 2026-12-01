//! The Noise module: vinyl crackle and pops, hiss and mains hum, added to the signal
//! (ADR 0006).
//!
//! Crackle is a random train of tiny clicks, each a burst of noise that dies in a fraction of
//! a millisecond. Pops are rarer, louder and duller. Their rate follows the density knob and
//! their size its own level knob. Hiss is softened white noise. Hum is the mains frequency
//! with the buzz of its second and third harmonics, the same on both channels.
//!
//! With "follow" on, everything scales with an envelope of the input, so the noise rises with
//! the music and sinks away in the gaps, the way a noisy channel only shows while it plays.

use super::delay::{flush, OnePoleLowPass};
use super::quantize::Noise;
use std::f64::consts::TAU;

pub const MAX_CHANNELS: usize = 2;

/// Clicks per second at the density's bottom and top (squared in between).
pub const MIN_CRACKLE_RATE: f32 = 2.0;
pub const MAX_CRACKLE_RATE: f32 = 300.0;
/// One pop for this many clicks.
const POPS_PER_CLICK: f32 = 1.0 / 25.0;
/// The tallest click and pop at full level.
pub const CRACKLE_PEAK: f32 = 0.35;
pub const POP_PEAK: f32 = 0.6;
/// The hiss's and the hum's level at full, as a gain (about -24 and -30 dBFS RMS).
pub const HISS_GAIN: f32 = 0.11;
pub const HUM_GAIN: f32 = 0.045;
/// How fast clicks and pops die away.
const CLICK_TAU_S: f32 = 0.000_15;
const POP_TAU_S: f32 = 0.002;
const POP_TONE_HZ: f32 = 900.0;
const HISS_TONE_HZ: f32 = 9_000.0;
/// The follower's times, and the envelope level at which the noise is at full level (-12 dBFS).
const FOLLOW_ATTACK_S: f32 = 0.005;
const FOLLOW_RELEASE_S: f32 = 0.25;
const FOLLOW_FULL: f32 = 0.25;
/// How long the follow switch takes to fade.
const FOLLOW_FADE_S: f32 = 0.05;

/// The mains frequency.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mains {
    #[default]
    Hz50,
    Hz60,
}

impl Mains {
    pub fn hz(self) -> f64 {
        match self {
            Mains::Hz50 => 50.0,
            Mains::Hz60 => 60.0,
        }
    }
}

/// The module's settings, already smoothed and scaled by the macro.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoiseSettings {
    /// 0 to 1: scales every source.
    pub amount: f32,
    /// 0 to 1: how many clicks and pops.
    pub density: f32,
    /// 0 to 1: how loud they are.
    pub crackle: f32,
    pub hiss: f32,
    pub hum: f32,
    pub mains: Mains,
    pub follow: bool,
}

/// One channel's crackle: clicks and pops.
#[derive(Debug, Clone)]
struct Crackle {
    noise: Noise,
    click: f32,
    pop: f32,
    pop_tone: OnePoleLowPass,
}

impl Crackle {
    fn new(seed: u32, sample_rate: f32) -> Self {
        Self { noise: Noise::new(seed), click: 0.0, pop: 0.0, pop_tone: OnePoleLowPass::new(POP_TONE_HZ, sample_rate) }
    }

    #[inline]
    fn next(&mut self, probability: f32, level: f32, click_decay: f32, pop_decay: f32) -> f32 {
        let roll = self.noise.uniform() as f32 + 0.5;
        if roll < probability {
            // Mostly small clicks, now and then a big one; either polarity.
            let size = (self.noise.uniform() as f32 + 0.5).powi(3);
            self.click = level * CRACKLE_PEAK * size.max(0.05);
        } else if roll > 1.0 - probability * POPS_PER_CLICK {
            let size = self.noise.uniform() as f32 + 0.5;
            self.pop = level * POP_PEAK * (0.3 + 0.7 * size);
        }
        let click = self.click * 2.0 * self.noise.uniform() as f32;
        let pop = self.pop_tone.process(self.pop * if self.noise.uniform() > 0.0 { 1.0 } else { -1.0 });
        self.click = flush(self.click * click_decay);
        self.pop = flush(self.pop * pop_decay);
        click + pop
    }

    fn reset(&mut self) {
        self.click = 0.0;
        self.pop = 0.0;
        self.pop_tone.reset();
    }
}

#[derive(Debug, Clone)]
pub struct NoiseSource {
    sample_rate: f32,
    crackle: [Crackle; MAX_CHANNELS],
    hiss_noise: [Noise; MAX_CHANNELS],
    hiss_tone: [OnePoleLowPass; MAX_CHANNELS],
    hum_phase: f64,
    envelope: f32,
    follow: f32,
    click_decay: f32,
    pop_decay: f32,
    attack: f32,
    release: f32,
    follow_step: f32,
}

impl NoiseSource {
    pub fn new(sample_rate: f32) -> Self {
        let decay = |tau: f32| (-1.0 / (tau * sample_rate)).exp();
        Self {
            sample_rate,
            crackle: [Crackle::new(0x2545_f491, sample_rate), Crackle::new(0x6c07_8965, sample_rate)],
            hiss_noise: [Noise::new(0x0bad_5eed), Noise::new(0x5eed_0bad)],
            hiss_tone: [OnePoleLowPass::new(HISS_TONE_HZ, sample_rate); MAX_CHANNELS],
            hum_phase: 0.0,
            envelope: 0.0,
            follow: 0.0,
            click_decay: decay(CLICK_TAU_S),
            pop_decay: decay(POP_TAU_S),
            attack: 1.0 - decay(FOLLOW_ATTACK_S),
            release: 1.0 - decay(FOLLOW_RELEASE_S),
            follow_step: 1.0 / (FOLLOW_FADE_S * sample_rate),
        }
    }

    pub fn reset(&mut self) {
        for c in &mut self.crackle {
            c.reset();
        }
        for t in &mut self.hiss_tone {
            t.reset();
        }
        self.hum_phase = 0.0;
        self.envelope = 0.0;
    }

    /// The gain the follower currently gives the noise, 1 when follow is off.
    pub fn follow_gain(&self) -> f32 {
        let tracked = (self.envelope / FOLLOW_FULL).min(1.0);
        1.0 + (tracked - 1.0) * self.follow
    }

    /// Tracks the input's level. Runs every sample, even while the module is off, so the
    /// follower is ready when it comes on.
    #[inline]
    pub fn track(&mut self, input: &[f32], follow: bool) {
        let level = input.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        let coef = if level > self.envelope { self.attack } else { self.release };
        self.envelope = flush(self.envelope + coef * (level - self.envelope));
        let target = if follow { 1.0 } else { 0.0 };
        self.follow = if self.follow < target {
            (self.follow + self.follow_step).min(target)
        } else {
            (self.follow - self.follow_step).max(target)
        };
    }

    /// The next frame of noise, scaled by `gain` (the module's fade).
    #[inline]
    pub fn next(&mut self, s: &NoiseSettings, gain: f32, out: &mut [f32]) {
        let channels = out.len().min(MAX_CHANNELS);
        let level = s.amount.clamp(0.0, 1.0) * gain * self.follow_gain();
        let density = s.density.clamp(0.0, 1.0);
        let rate = MIN_CRACKLE_RATE + (MAX_CRACKLE_RATE - MIN_CRACKLE_RATE) * density * density;
        let probability = if density > 0.0 && s.crackle > 0.0 { rate / self.sample_rate } else { 0.0 };
        let crackle = s.crackle.clamp(0.0, 1.0);

        self.hum_phase = (self.hum_phase + s.mains.hz() / self.sample_rate as f64).fract();
        let p = TAU * self.hum_phase;
        let hum = (p.sin() + 0.3 * (2.0 * p).sin() + 0.45 * (3.0 * p).sin()) as f32 / 1.4;
        let hum = hum * s.hum.clamp(0.0, 1.0).powi(2) * HUM_GAIN;
        let hiss = s.hiss.clamp(0.0, 1.0).powi(2) * HISS_GAIN;

        for c in 0..channels {
            let clicks = self.crackle[c].next(probability, crackle, self.click_decay, self.pop_decay);
            // Uniform noise has 1/√12 of its peak as RMS: bring it back to the knob's level.
            let white = self.hiss_noise[c].uniform() as f32 * 3.46;
            let hissing = self.hiss_tone[c].process(white) * hiss;
            out[c] = level * (clicks + hissing + hum);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> NoiseSettings {
        NoiseSettings { amount: 1.0, density: 0.5, crackle: 1.0, hiss: 1.0, hum: 1.0, mains: Mains::Hz50, follow: false }
    }

    #[test]
    fn zero_gain_or_amount_is_silent() {
        let mut n = NoiseSource::new(48_000.0);
        let mut out = [1.0; 2];
        for _ in 0..48_000 {
            n.next(&settings(), 0.0, &mut out);
            assert_eq!(out, [0.0, 0.0]);
            n.next(&NoiseSettings { amount: 0.0, ..settings() }, 1.0, &mut out);
            assert_eq!(out, [0.0, 0.0]);
        }
    }

    #[test]
    fn every_source_makes_noise_and_stays_bounded() {
        let sr = 48_000.0;
        let only = |f: fn(&mut NoiseSettings)| {
            let mut s = NoiseSettings { density: 0.0, crackle: 0.0, hiss: 0.0, hum: 0.0, ..settings() };
            f(&mut s);
            s
        };
        for s in [
            only(|s| {
                s.density = 0.5;
                s.crackle = 1.0
            }),
            only(|s| s.hiss = 1.0),
            only(|s| s.hum = 1.0),
            settings(),
        ] {
            let mut n = NoiseSource::new(sr);
            let mut out = [0.0; 2];
            let (mut peak, mut energy) = (0.0f32, 0.0f64);
            for _ in 0..(sr as usize * 2) {
                n.next(&s, 1.0, &mut out);
                for v in out {
                    assert!(v.is_finite());
                    peak = peak.max(v.abs());
                    energy += (v * v) as f64;
                }
            }
            assert!(energy > 1e-3, "{s:?}");
            assert!(peak < 1.0, "{peak} {s:?}");
        }
    }

    #[test]
    fn following_a_silent_input_fades_the_noise_out() {
        let mut n = NoiseSource::new(48_000.0);
        let mut out = [0.0; 2];
        for _ in 0..48_000 {
            n.track(&[0.0, 0.0], true);
        }
        assert_eq!(n.follow_gain(), 0.0);
        n.next(&settings(), 1.0, &mut out);
        assert_eq!(out, [0.0, 0.0]);
        for _ in 0..48_000 {
            n.track(&[0.5, 0.5], true);
        }
        assert!((n.follow_gain() - 1.0).abs() < 1e-3);
    }
}
