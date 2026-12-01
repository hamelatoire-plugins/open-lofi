//! The Space module: a small, dark room (ADR 0009).
//!
//! Two short allpasses smear the input, then four delay lines of 21 to 47 ms feed back into
//! each other through a Householder matrix, each through a low-pass, so the tail darkens as it
//! decays. A high-pass on the way in keeps the room out of the low end. The left feeds two
//! lines and the right the other two, and the outputs are taken crosswise, so the room is wide
//! but a mono input still gives a centred room. It's added on top of the signal.

use super::delay::{flush, HighPass, OnePoleLowPass};

pub const MAX_CHANNELS: usize = 2;
pub const MIN_DECAY_S: f32 = 0.2;
pub const MAX_DECAY_S: f32 = 3.0;
pub const MIN_TONE_HZ: f32 = 800.0;
pub const MAX_TONE_HZ: f32 = 10_000.0;
/// The room's delay lines, in ms. Mutually prime-ish so the echoes don't line up.
const LINE_MS: [f32; 4] = [21.3, 27.9, 36.7, 46.9];
const DIFFUSER_MS: [f32; 2] = [4.7, 1.9];
const DIFFUSION: f32 = 0.6;
const INPUT_HIGH_PASS_HZ: f32 = 180.0;
/// Brings the room's level near the input's.
const OUTPUT_GAIN: f32 = 0.6;

/// The module's settings, already smoothed and scaled by the macro.
#[derive(Debug, Clone, Copy, Default)]
pub struct SpaceSettings {
    /// 0 to 1: the room's level against the signal.
    pub amount: f32,
    pub decay_s: f32,
    pub tone_hz: f32,
}

/// A plain circular buffer read at a whole delay.
#[derive(Debug, Clone)]
struct Line {
    buffer: Vec<f32>,
    pos: usize,
}

impl Line {
    fn new(len: usize) -> Self {
        Self { buffer: vec![0.0; len.max(1)], pos: 0 }
    }

    /// The sample written `len` samples ago.
    #[inline]
    fn front(&self) -> f32 {
        self.buffer[self.pos]
    }

    #[inline]
    fn push(&mut self, x: f32) {
        self.buffer[self.pos] = x;
        self.pos = (self.pos + 1) % self.buffer.len();
    }

    fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.pos = 0;
    }
}

#[derive(Debug, Clone)]
struct Allpass {
    line: Line,
}

impl Allpass {
    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let delayed = self.line.front();
        let v = x + DIFFUSION * delayed;
        self.line.push(flush(v));
        delayed - DIFFUSION * v
    }
}

#[derive(Debug, Clone)]
pub struct Space {
    sample_rate: f32,
    input_hp: [HighPass; MAX_CHANNELS],
    diffusers: [[Allpass; 2]; MAX_CHANNELS],
    lines: [Line; 4],
    damping: [OnePoleLowPass; 4],
    line_seconds: [f32; 4],
    /// The settings the gains and filters were last set for.
    last: (f32, f32),
    gains: [f32; 4],
}

impl Space {
    pub fn new(sample_rate: f32) -> Self {
        let samples = |ms: f32| (ms * sample_rate / 1000.0).round() as usize;
        let mut hp = HighPass::default();
        hp.set(INPUT_HIGH_PASS_HZ, sample_rate);
        Self {
            sample_rate,
            input_hp: [hp; MAX_CHANNELS],
            diffusers: std::array::from_fn(|c| {
                // The right's diffusers are a little longer, to decorrelate the sides.
                let stretch = 1.0 + 0.13 * c as f32;
                std::array::from_fn(|i| Allpass { line: Line::new(samples(DIFFUSER_MS[i] * stretch)) })
            }),
            lines: std::array::from_fn(|i| Line::new(samples(LINE_MS[i]))),
            damping: [OnePoleLowPass::new(MAX_TONE_HZ, sample_rate); 4],
            line_seconds: std::array::from_fn(|i| samples(LINE_MS[i]) as f32 / sample_rate),
            last: (f32::NAN, f32::NAN),
            gains: [0.0; 4],
        }
    }

    pub fn reset(&mut self) {
        for c in 0..MAX_CHANNELS {
            self.input_hp[c].reset();
            for d in &mut self.diffusers[c] {
                d.line.reset();
            }
        }
        for l in &mut self.lines {
            l.reset();
        }
        for d in &mut self.damping {
            d.reset();
        }
    }

    fn update(&mut self, decay_s: f32, tone_hz: f32) {
        if self.last == (decay_s, tone_hz) {
            return;
        }
        self.last = (decay_s, tone_hz);
        let decay = decay_s.clamp(MIN_DECAY_S, MAX_DECAY_S);
        for i in 0..4 {
            // -60 dB after `decay` seconds.
            self.gains[i] = 10f32.powf(-3.0 * self.line_seconds[i] / decay);
            self.damping[i].set(tone_hz.clamp(MIN_TONE_HZ, MAX_TONE_HZ), self.sample_rate);
        }
    }

    /// The room's output for one frame of input: the caller adds it, scaled by the amount.
    #[inline]
    pub fn process(&mut self, s: &SpaceSettings, input: &[f32], out: &mut [f32]) {
        self.update(s.decay_s, s.tone_hz);
        let channels = input.len().min(MAX_CHANNELS);
        let mut fed = [0.0f32; MAX_CHANNELS];
        for c in 0..channels {
            let mut x = self.input_hp[c].process(input[c]);
            for d in &mut self.diffusers[c] {
                x = d.process(x);
            }
            fed[c] = x;
        }
        if channels == 1 {
            fed[1] = fed[0];
        }
        let taps: [f32; 4] = std::array::from_fn(|i| self.lines[i].front());
        // Householder: each line gets the others minus itself, scaled so it's lossless.
        let half_sum = 0.5 * taps.iter().sum::<f32>();
        for i in 0..4 {
            let mixed = taps[i] - half_sum;
            let damped = self.damping[i].process(mixed * self.gains[i]);
            self.lines[i].push(flush(damped + fed[i / 2]));
        }
        let left = (taps[0] + taps[2]) * OUTPUT_GAIN;
        let right = (taps[1] + taps[3]) * OUTPUT_GAIN;
        if channels == 1 {
            out[0] = 0.5 * (left + right);
        } else {
            out[0] = left;
            out[1] = right;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tail_decays_and_stays_finite() {
        let sr = 48_000.0;
        let mut room = Space::new(sr);
        let s = SpaceSettings { amount: 1.0, decay_s: MAX_DECAY_S, tone_hz: MAX_TONE_HZ };
        let mut out = [0.0; 2];
        let mut early: f32 = 0.0;
        room.process(&s, &[1.0, 1.0], &mut out);
        for _ in 0..(sr as usize / 2) {
            room.process(&s, &[0.0, 0.0], &mut out);
            early = early.max(out[0].abs());
        }
        assert!(early > 0.01);
        for _ in 0..(sr as usize * 20) {
            room.process(&s, &[0.0, 0.0], &mut out);
            assert!(out.iter().all(|v| v.is_finite()));
        }
        assert!(out[0].abs() < 1e-6 && out[1].abs() < 1e-6, "{out:?}");
    }
}
