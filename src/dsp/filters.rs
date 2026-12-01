//! The Tone module's filters: 24 dB/octave Butterworth low and high cuts built from two
//! state-variable sections each, and a first-order tilt (ADR 0009).

use super::delay::flush;
use std::f32::consts::PI;

/// The two sections' damping (1/Q) that make a 4th-order Butterworth: Q = 0.5412 and 1.3066.
pub const BUTTERWORTH_4_K: [f32; 2] = [1.0 / 0.541_196_1, 1.0 / 1.306_563];

/// What a state-variable section passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    Low,
    High,
}

/// The coefficients of a TPT state-variable filter (Zavalishin's topology-preserving
/// transform), computed once per sample and shared by every channel.
#[derive(Debug, Clone, Copy)]
pub struct SvfCoefficients {
    k: f32,
    a1: f32,
    a2: f32,
    a3: f32,
}

impl SvfCoefficients {
    pub fn new(cutoff_hz: f32, k: f32, sample_rate: f32) -> Self {
        let cutoff = cutoff_hz.clamp(5.0, sample_rate * 0.45);
        let g = (PI * cutoff / sample_rate).tan();
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        Self { k, a1, a2, a3 }
    }
}

/// One 12 dB/octave section's state.
#[derive(Debug, Clone, Copy, Default)]
pub struct Svf {
    ic1: f32,
    ic2: f32,
}

impl Svf {
    #[inline]
    pub fn process(&mut self, x: f32, c: &SvfCoefficients, pass: Pass) -> f32 {
        let v3 = x - self.ic2;
        let v1 = c.a1 * self.ic1 + c.a2 * v3;
        let v2 = self.ic2 + c.a2 * self.ic1 + c.a3 * v3;
        self.ic1 = flush(2.0 * v1 - self.ic1);
        self.ic2 = flush(2.0 * v2 - self.ic2);
        match pass {
            Pass::Low => v2,
            Pass::High => x - c.k * v1 - v2,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// A first-order tilt: `tilt_db / 2` below the pivot, `+tilt_db / 2` above it, unity at the
/// pivot. The analog prototype `(√G·s + 1) / (s + √G)` is bilinear-transformed with the pivot
/// prewarped. Taken from Open Saturator.
#[derive(Debug, Clone, Copy, Default)]
pub struct Tilt {
    b0: f32,
    b1: f32,
    a1: f32,
    x1: f32,
    y1: f32,
}

impl Tilt {
    pub fn new() -> Self {
        Self { b0: 1.0, ..Self::default() }
    }

    /// Points the filter at a new tilt without clearing its state.
    pub fn set(&mut self, tilt_db: f32, pivot_hz: f32, sample_rate: f32) {
        let root_g = 10f32.powf(tilt_db / 40.0);
        let k = 1.0 / (PI * (pivot_hz / sample_rate).min(0.49)).tan();
        let norm = 1.0 / (k + root_g);
        self.b0 = (root_g * k + 1.0) * norm;
        self.b1 = (1.0 - root_g * k) * norm;
        self.a1 = (root_g - k) * norm;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = flush(self.b0 * x + self.b1 * self.x1 - self.a1 * self.y1);
        self.x1 = x;
        self.y1 = y;
        y
    }

    pub fn reset(&mut self) {
        self.x1 = 0.0;
        self.y1 = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The steady-state peak of a sine at `hz` through a 4th-order section pair.
    fn gain(hz: f32, cutoff: f32, pass: Pass) -> f32 {
        let sr = 48_000.0;
        let coefs = BUTTERWORTH_4_K.map(|k| SvfCoefficients::new(cutoff, k, sr));
        let mut f = [Svf::default(); 2];
        let mut peak: f32 = 0.0;
        for i in 0..96_000 {
            let mut x = (i as f32 * 2.0 * PI * hz / sr).sin();
            for (s, c) in f.iter_mut().zip(&coefs) {
                x = s.process(x, c, pass);
            }
            if i > 48_000 {
                peak = peak.max(x.abs());
            }
        }
        peak
    }

    #[test]
    fn butterworth_is_3_db_down_at_the_cutoff_and_24_db_an_octave() {
        let db = |g: f32| 20.0 * g.log10();
        assert!((db(gain(1_000.0, 1_000.0, Pass::Low)) + 3.01).abs() < 0.2);
        assert!((db(gain(1_000.0, 1_000.0, Pass::High)) + 3.01).abs() < 0.2);
        assert!(db(gain(4_000.0, 1_000.0, Pass::Low)) < -45.0);
        assert!(db(gain(250.0, 1_000.0, Pass::High)) < -45.0);
        assert!(db(gain(100.0, 1_000.0, Pass::Low)).abs() < 0.05);
    }

    #[test]
    fn tilt_is_unity_at_the_pivot() {
        let sr = 48_000.0;
        let mut t = Tilt::new();
        t.set(6.0, 1_000.0, sr);
        let mut peak: f32 = 0.0;
        for i in 0..48_000 {
            let y = t.process((i as f32 * 2.0 * PI * 1_000.0 / sr).sin());
            if i > 24_000 {
                peak = peak.max(y.abs());
            }
        }
        assert!((peak - 1.0).abs() < 0.01, "{peak}");
    }
}
