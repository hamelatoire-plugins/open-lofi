//! Tape wow and flutter: each channel is read from a delay line whose delay moves around a
//! fixed centre, so the pitch bends up and down (ADR 0005).
//!
//! Wow is a slow sine, flutter a fast one, and drift a smoothed random wander that both moves
//! the delay and stretches the wow's speed. The delay never leaves
//! `CENTER_MS ± MAX_EXCURSION_MS`, so the line never runs dry and the latency the plugin
//! reports (the centre) stays honest.

use super::delay::DelayLine;
use super::quantize::Noise;
use std::f64::consts::TAU;

/// The delay the line sits at with no modulation. Part of the plugin's latency.
pub const CENTER_MS: f32 = 6.0;
/// How far each source moves the delay at full amount, either way.
pub const WOW_MS: f32 = 3.0;
pub const FLUTTER_MS: f32 = 0.2;
pub const DRIFT_MS: f32 = 1.5;
/// The most the delay can move from the centre.
pub const MAX_EXCURSION_MS: f32 = WOW_MS + FLUTTER_MS + DRIFT_MS;
/// The sines' speeds before drift.
pub const WOW_HZ: f64 = 0.55;
pub const FLUTTER_HZ: f64 = 7.3;
/// How far drift stretches the wow's speed, as a fraction.
const WOW_RATE_DRIFT: f64 = 0.4;
/// How often the drift picks a new place to wander to.
const DRIFT_HZ: f64 = 0.35;
/// How far ahead the right channel's sines run at full stereo, in cycles.
const STEREO_WOW_OFFSET: f64 = 0.25;
const STEREO_FLUTTER_OFFSET: f64 = 0.33;

pub const MAX_CHANNELS: usize = 2;

/// The centre in whole samples, so a still line is an exact delay.
pub fn center_samples(sample_rate: f32) -> usize {
    (CENTER_MS * sample_rate / 1000.0).round() as usize
}

/// The module's settings, already smoothed and scaled by the macro.
#[derive(Debug, Clone, Copy, Default)]
pub struct WobbleSettings {
    /// 0 to 1: scales every source.
    pub amount: f32,
    pub wow: f32,
    pub flutter: f32,
    pub drift: f32,
    /// 0 (both channels move together) to 1 (each its own way).
    pub stereo: f32,
}

/// A random value in -1..1 that glides from one random point to the next with a smoothstep,
/// so it has no corners.
#[derive(Debug, Clone)]
pub struct SmoothRandom {
    noise: Noise,
    from: f64,
    to: f64,
    phase: f64,
}

impl SmoothRandom {
    pub fn new(seed: u32) -> Self {
        let mut noise = Noise::new(seed);
        let to = 2.0 * noise.uniform();
        Self { noise, from: 0.0, to, phase: 0.0 }
    }

    /// Steps by `increment` of a segment and returns the value, always within -1..1.
    #[inline]
    pub fn next(&mut self, increment: f64) -> f64 {
        self.phase += increment;
        if self.phase >= 1.0 {
            self.phase -= self.phase.floor();
            self.from = self.to;
            self.to = 2.0 * self.noise.uniform();
        }
        let t = self.phase;
        let s = t * t * (3.0 - 2.0 * t);
        self.from + (self.to - self.from) * s
    }
}

#[derive(Debug, Clone)]
pub struct Wobble {
    sample_rate: f32,
    lines: [DelayLine; MAX_CHANNELS],
    center: f32,
    wow_phase: f64,
    flutter_phase: f64,
    /// The left's and the right's own wander, and the wow speed's.
    drift: [SmoothRandom; MAX_CHANNELS],
    rate_drift: SmoothRandom,
    /// The last delay of each channel, in samples, for the editor.
    last_delay: [f32; MAX_CHANNELS],
}

impl Wobble {
    pub fn new(sample_rate: f32) -> Self {
        let center = center_samples(sample_rate);
        let max = center + (MAX_EXCURSION_MS * sample_rate / 1000.0).ceil() as usize + 4;
        Self {
            sample_rate,
            lines: std::array::from_fn(|_| DelayLine::new(max)),
            center: center as f32,
            wow_phase: 0.0,
            flutter_phase: 0.0,
            drift: [SmoothRandom::new(0x1234_5678), SmoothRandom::new(0x9e37_79b9)],
            rate_drift: SmoothRandom::new(0x7f4a_7c15),
            last_delay: [center as f32; MAX_CHANNELS],
        }
    }

    /// The centre delay in samples.
    pub fn center(&self) -> usize {
        self.center as usize
    }

    pub fn reset(&mut self) {
        for line in &mut self.lines {
            line.reset();
        }
        self.wow_phase = 0.0;
        self.flutter_phase = 0.0;
        self.last_delay = [self.center; MAX_CHANNELS];
    }

    /// How far each channel's delay sits from the centre at the last sample, in ms.
    pub fn excursion_ms(&self) -> [f32; MAX_CHANNELS] {
        self.last_delay.map(|d| (d - self.center) * 1000.0 / self.sample_rate)
    }

    /// Writes one frame into the lines and reads it back: through the moving delay when
    /// `active`, at the still centre otherwise. Writes `wet` (moving) and `still` (centre).
    #[inline]
    pub fn process(&mut self, s: &WobbleSettings, active: bool, input: &[f32], wet: &mut [f32], still: &mut [f32]) {
        let channels = input.len().min(MAX_CHANNELS);
        for c in 0..channels {
            self.lines[c].push(input[c]);
            still[c] = self.lines[c].read(self.center);
        }
        if !active {
            self.last_delay = [self.center; MAX_CHANNELS];
            wet[..channels].copy_from_slice(&still[..channels]);
            return;
        }

        let sr = self.sample_rate as f64;
        let drift = s.drift.clamp(0.0, 1.0) as f64;
        let rate = WOW_HZ * (1.0 + WOW_RATE_DRIFT * drift * self.rate_drift.next(DRIFT_HZ * 0.5 / sr));
        self.wow_phase = (self.wow_phase + rate / sr).fract();
        self.flutter_phase = (self.flutter_phase + FLUTTER_HZ / sr).fract();
        let wander = [self.drift[0].next(DRIFT_HZ / sr), self.drift[1].next(DRIFT_HZ / sr)];

        let ms_to_samples = self.sample_rate / 1000.0;
        let amount = s.amount.clamp(0.0, 1.0);
        let stereo = s.stereo.clamp(0.0, 1.0) as f64;
        let (wow_phase, flutter_phase) = (self.wow_phase, self.flutter_phase);
        let excursion = |c: usize| -> f32 {
            let offset = c as f64 * stereo;
            let wow = (TAU * (wow_phase + offset * STEREO_WOW_OFFSET)).sin();
            let flutter = (TAU * (flutter_phase + offset * STEREO_FLUTTER_OFFSET)).sin();
            // The right wanders on its own as far as the stereo amount lets it.
            let wander = wander[0] + (wander[c] - wander[0]) * offset;
            let ms = s.wow.clamp(0.0, 1.0) * WOW_MS * wow as f32
                + s.flutter.clamp(0.0, 1.0) * FLUTTER_MS * flutter as f32
                + (drift * wander) as f32 * DRIFT_MS;
            amount * ms * ms_to_samples
        };
        for c in 0..channels {
            let delay = self.center + excursion(c);
            self.last_delay[c] = delay;
            wet[c] = self.lines[c].read(delay);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_delay_stays_within_its_bounds() {
        for sr in [44_100.0, 48_000.0, 96_000.0] {
            let mut w = Wobble::new(sr);
            let s = WobbleSettings { amount: 1.0, wow: 1.0, flutter: 1.0, drift: 1.0, stereo: 1.0 };
            let (mut wet, mut still) = ([0.0; 2], [0.0; 2]);
            let mut most: f32 = 0.0;
            for i in 0..(sr as usize * 20) {
                let x = (i as f32 * 0.01).sin();
                w.process(&s, true, &[x, x], &mut wet, &mut still);
                for e in w.excursion_ms() {
                    assert!(e.abs() <= MAX_EXCURSION_MS + 1e-3, "{e} ms at {sr}");
                    most = most.max(e.abs());
                }
                assert!(wet.iter().all(|v| v.is_finite()));
            }
            // The sources really do move it a good part of the way.
            assert!(most > WOW_MS, "{most}");
            assert!(MAX_EXCURSION_MS < CENTER_MS - 1.0);
        }
    }

    #[test]
    fn a_still_line_is_an_exact_delay() {
        let mut w = Wobble::new(48_000.0);
        let center = w.center();
        assert_eq!(center, 288);
        let (mut wet, mut still) = ([0.0; 2], [0.0; 2]);
        let s = WobbleSettings { amount: 0.0, wow: 1.0, flutter: 1.0, drift: 1.0, stereo: 1.0 };
        for i in 0..1000 {
            let x = i as f32 + 1.0;
            w.process(&s, true, &[x, -x], &mut wet, &mut still);
            let expected = if i >= center { (i - center) as f32 + 1.0 } else { 0.0 };
            assert_eq!(wet, [expected, -expected]);
            assert_eq!(still, wet);
        }
    }

    #[test]
    fn stereo_zero_moves_both_channels_together() {
        let mut w = Wobble::new(48_000.0);
        let s = WobbleSettings { amount: 1.0, wow: 1.0, flutter: 1.0, drift: 1.0, stereo: 0.0 };
        let (mut wet, mut still) = ([0.0; 2], [0.0; 2]);
        for i in 0..48_000 {
            let x = (i as f32 * 0.05).sin();
            w.process(&s, true, &[x, x], &mut wet, &mut still);
            assert_eq!(wet[0], wet[1]);
        }
    }

    #[test]
    fn smooth_random_stays_in_range() {
        let mut r = SmoothRandom::new(7);
        for _ in 0..100_000 {
            let v = r.next(0.001);
            assert!((-1.0..=1.0).contains(&v));
        }
    }
}
