//! The Tone module: a band-limiting low and high cut, from full range down to a telephone or
//! AM-radio band, and a tilt (ADR 0009).
//!
//! The amount slides the cutoffs from the edges of hearing (20 Hz and 20 kHz) to the knobs'
//! on a log scale, and the tilt from flat to the knob's.

use super::filters::{Pass, Svf, SvfCoefficients, Tilt, BUTTERWORTH_4_K};

pub const MAX_CHANNELS: usize = 2;
pub const OPEN_LOW_HZ: f32 = 20.0;
pub const OPEN_HIGH_HZ: f32 = 20_000.0;
pub const MAX_LOW_CUT_HZ: f32 = 1_000.0;
pub const MIN_HIGH_CUT_HZ: f32 = 1_000.0;
pub const MAX_TILT_DB: f32 = 6.0;
pub const TILT_PIVOT_HZ: f32 = 1_000.0;

/// The module's settings, already smoothed and scaled by the macro.
#[derive(Debug, Clone, Copy, Default)]
pub struct ToneSettings {
    /// 0 to 1.
    pub amount: f32,
    pub low_cut_hz: f32,
    pub high_cut_hz: f32,
    pub tilt_db: f32,
}

impl ToneSettings {
    /// The cutoffs and tilt at this amount.
    pub fn effective(&self) -> (f32, f32, f32) {
        let a = self.amount.clamp(0.0, 1.0);
        let low = OPEN_LOW_HZ * (self.low_cut_hz.clamp(OPEN_LOW_HZ, MAX_LOW_CUT_HZ) / OPEN_LOW_HZ).powf(a);
        let high = OPEN_HIGH_HZ * (self.high_cut_hz.clamp(MIN_HIGH_CUT_HZ, OPEN_HIGH_HZ) / OPEN_HIGH_HZ).powf(a);
        (low, high, a * self.tilt_db.clamp(-MAX_TILT_DB, MAX_TILT_DB))
    }
}

#[derive(Debug, Clone)]
pub struct Tone {
    sample_rate: f32,
    low_cut: [[Svf; 2]; MAX_CHANNELS],
    high_cut: [[Svf; 2]; MAX_CHANNELS],
    tilt: [Tilt; MAX_CHANNELS],
}

impl Tone {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            low_cut: [[Svf::default(); 2]; MAX_CHANNELS],
            high_cut: [[Svf::default(); 2]; MAX_CHANNELS],
            tilt: [Tilt::new(); MAX_CHANNELS],
        }
    }

    pub fn reset(&mut self) {
        for c in 0..MAX_CHANNELS {
            for s in 0..2 {
                self.low_cut[c][s].reset();
                self.high_cut[c][s].reset();
            }
            self.tilt[c].reset();
        }
    }

    /// Filters one frame in place.
    #[inline]
    pub fn process(&mut self, s: &ToneSettings, frame: &mut [f32]) {
        let (low, high, tilt) = s.effective();
        let sr = self.sample_rate;
        let lows = BUTTERWORTH_4_K.map(|k| SvfCoefficients::new(low, k, sr));
        let highs = BUTTERWORTH_4_K.map(|k| SvfCoefficients::new(high, k, sr));
        for (c, x) in frame.iter_mut().enumerate().take(MAX_CHANNELS) {
            let mut y = *x;
            for i in 0..2 {
                y = self.low_cut[c][i].process(y, &lows[i], Pass::High);
                y = self.high_cut[c][i].process(y, &highs[i], Pass::Low);
            }
            self.tilt[c].set(tilt, TILT_PIVOT_HZ, sr);
            *x = self.tilt[c].process(y);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_amount_slides_from_open() {
        let s = ToneSettings { amount: 0.0, low_cut_hz: 400.0, high_cut_hz: 3_000.0, tilt_db: 6.0 };
        let (low, high, tilt) = s.effective();
        assert_eq!((low, high, tilt), (OPEN_LOW_HZ, OPEN_HIGH_HZ, 0.0));
        let (low, high, tilt) = ToneSettings { amount: 1.0, ..s }.effective();
        assert!((low - 400.0).abs() < 0.01 && (high - 3_000.0).abs() < 0.5 && tilt == 6.0);
    }

    #[test]
    fn a_telephone_band_removes_lows_and_highs() {
        let sr = 48_000.0;
        let s = ToneSettings { amount: 1.0, low_cut_hz: 400.0, high_cut_hz: 3_000.0, tilt_db: 0.0 };
        let peak = |hz: f32| {
            let mut t = Tone::new(sr);
            let mut p: f32 = 0.0;
            for i in 0..48_000 {
                let mut f = [(i as f32 * std::f32::consts::TAU * hz / sr).sin()];
                t.process(&s, &mut f);
                if i > 24_000 {
                    p = p.max(f[0].abs());
                }
            }
            p
        };
        assert!(peak(1_100.0) > 0.9);
        assert!(peak(60.0) < 0.001);
        assert!(peak(12_000.0) < 0.01);
    }
}
