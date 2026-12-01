//! The Degrade module: sample-rate reduction by sample and hold, then bit-depth reduction,
//! with the quantizer taken from Open Bitcrusher (ADR 0007).
//!
//! The amount slides both from clean towards the knobs: the bit depth from 24 bits down to
//! the knob's (fractional bits in between, so the slide is smooth), and the held rate from the
//! host's down to the knob's on a log scale.

use super::quantize::{quantize, QuantizeMode};

pub const MAX_CHANNELS: usize = 2;
/// The bit depth a zero amount starts from.
pub const CLEAN_BITS: f32 = 24.0;
pub const MIN_BITS: f32 = 2.0;
pub const MAX_BITS: f32 = 16.0;
pub const MIN_RATE_HZ: f32 = 1_000.0;
pub const MAX_RATE_HZ: f32 = 48_000.0;

/// The module's settings, already smoothed and scaled by the macro.
#[derive(Debug, Clone, Copy, Default)]
pub struct DegradeSettings {
    /// 0 to 1.
    pub amount: f32,
    pub bits: f32,
    pub rate_hz: f32,
}

impl DegradeSettings {
    /// The bit depth the quantizer uses at this amount.
    pub fn effective_bits(&self) -> f32 {
        let amount = self.amount.clamp(0.0, 1.0);
        CLEAN_BITS - amount * (CLEAN_BITS - self.bits.clamp(MIN_BITS, MAX_BITS))
    }

    /// The held rate as a fraction of the host's, at most 1.
    pub fn effective_ratio(&self, sample_rate: f32) -> f64 {
        let ratio = (self.rate_hz.max(MIN_RATE_HZ) / sample_rate).min(1.0) as f64;
        ratio.powf(self.amount.clamp(0.0, 1.0) as f64)
    }
}

#[derive(Debug, Clone)]
pub struct Degrade {
    sample_rate: f32,
    held: [f32; MAX_CHANNELS],
    /// How far through the current hold, in held samples. A new sample is taken whenever it
    /// passes 1.
    phase: f64,
}

impl Degrade {
    pub fn new(sample_rate: f32) -> Self {
        Self { sample_rate, held: [0.0; MAX_CHANNELS], phase: 1.0 }
    }

    pub fn reset(&mut self) {
        self.held = [0.0; MAX_CHANNELS];
        self.phase = 1.0;
    }

    /// Degrades one frame in place.
    #[inline]
    pub fn process(&mut self, s: &DegradeSettings, frame: &mut [f32]) {
        let channels = frame.len().min(MAX_CHANNELS);
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            let bits = s.effective_bits() as f64;
            for c in 0..channels {
                self.held[c] = quantize(frame[c] as f64, bits, QuantizeMode::MidTread) as f32;
            }
        }
        self.phase = (self.phase + s.effective_ratio(self.sample_rate)).min(2.0);
        frame[..channels].copy_from_slice(&self.held[..channels]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_amount_quantizes_to_the_knobs_bits() {
        let s = DegradeSettings { amount: 1.0, bits: 4.0, rate_hz: MAX_RATE_HZ };
        let mut d = Degrade::new(48_000.0);
        let mut levels = std::collections::BTreeSet::new();
        for i in 0..10_000 {
            let x = (i as f32 * 0.0123).sin() * 0.99;
            let mut frame = [x, -x];
            d.process(&s, &mut frame);
            assert_eq!(frame[0], quantize(x as f64, 4.0, QuantizeMode::MidTread) as f32);
            assert_eq!(frame[1], quantize(-x as f64, 4.0, QuantizeMode::MidTread) as f32);
            levels.insert(frame[0].to_bits());
        }
        assert_eq!(levels.len(), 16);
    }

    #[test]
    fn the_rate_holds_samples() {
        // A quarter of 48 kHz: each sample is held for four.
        let s = DegradeSettings { amount: 1.0, bits: MAX_BITS, rate_hz: 12_000.0 };
        let mut d = Degrade::new(48_000.0);
        let out: Vec<f32> = (0..16)
            .map(|i| {
                let mut f = [i as f32 / 100.0];
                d.process(&s, &mut f);
                f[0]
            })
            .collect();
        for block in out.chunks(4) {
            assert!(block.iter().all(|&v| v == block[0]), "{out:?}");
        }
        assert_ne!(out[0], out[4]);
    }

    #[test]
    fn the_amount_slides_from_clean() {
        let s = DegradeSettings { amount: 0.0, bits: 4.0, rate_hz: 2_000.0 };
        assert_eq!(s.effective_bits(), CLEAN_BITS);
        assert_eq!(s.effective_ratio(48_000.0), 1.0);
        let half = DegradeSettings { amount: 0.5, ..s };
        assert_eq!(half.effective_bits(), 14.0);
        assert!((half.effective_ratio(48_000.0) - (2.0f64 / 48.0).sqrt()).abs() < 1e-6);
    }
}
