//! The Saturate module: Open Saturator's tape curve, run oversampled so the harmonics it adds
//! above the host's Nyquist frequency don't fold back down (ADR 0008).
//!
//! The drive pushes the signal into `x / √(1 + x²)`, and the output is scaled by the geometric
//! mean of the curve's small-signal and full-scale gains, so turning the drive up thickens the
//! sound without making it much louder or quieter. The amount blends the shaped signal in
//! against the clean one, inside the oversampler, so the two stay in phase.

use super::oversampling::{Factor, Oversampler};

pub const MAX_CHANNELS: usize = 2;
pub const MAX_DRIVE_DB: f32 = 24.0;

/// The tape curve: the gentlest knee, which starts compressing early and never quite
/// flattens. Unity slope at 0.
#[inline]
pub fn tape(x: f32) -> f32 {
    x / (1.0 + x * x).sqrt()
}

/// The module's settings, already smoothed and scaled by the macro.
#[derive(Debug, Clone, Copy, Default)]
pub struct SaturateSettings {
    /// 0 to 1: how much of the shaped signal.
    pub amount: f32,
    pub drive_db: f32,
}

/// The shaped sample at `drive` (a gain), level-compensated.
#[inline]
pub fn shape(x: f32, drive: f32) -> f32 {
    // Small signals come out `drive / norm` louder, full scale `tape(drive) / norm`: the
    // norm sits between them.
    let norm = (drive * tape(drive)).sqrt();
    tape(drive * x) / norm
}

#[derive(Debug, Clone)]
pub struct Saturate {
    oversamplers: [Oversampler; MAX_CHANNELS],
}

impl Saturate {
    pub fn new(factor: Factor) -> Self {
        Self { oversamplers: std::array::from_fn(|_| Oversampler::new(factor)) }
    }

    pub fn latency(&self) -> usize {
        self.oversamplers[0].latency()
    }

    pub fn factor(&self) -> Factor {
        self.oversamplers[0].factor()
    }

    pub fn set_factor(&mut self, factor: Factor) {
        for o in &mut self.oversamplers {
            o.set_factor(factor);
        }
    }

    pub fn reset(&mut self) {
        for o in &mut self.oversamplers {
            o.reset();
        }
    }

    /// Saturates one frame in place.
    #[inline]
    pub fn process(&mut self, s: &SaturateSettings, frame: &mut [f32]) {
        let drive = 10f32.powf(s.drive_db.clamp(0.0, MAX_DRIVE_DB) / 20.0);
        let amount = s.amount.clamp(0.0, 1.0);
        for (x, o) in frame.iter_mut().zip(&mut self.oversamplers) {
            *x = o.process(*x, |v| v + amount * (shape(v, drive) - v));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_has_unity_slope_and_stays_bounded() {
        assert_eq!(tape(0.0), 0.0);
        assert!((tape(1e-4) - 1e-4).abs() < 1e-10);
        for x in [-100.0, -1.0, 1.0, 100.0] {
            assert!(tape(x).abs() < 1.0);
        }
    }

    #[test]
    fn compensation_sits_between_the_quiet_and_loud_gains() {
        for db in [0.0f32, 6.0, 12.0, 24.0] {
            let drive = 10f32.powf(db / 20.0);
            let quiet = shape(1e-4, drive) / 1e-4;
            let loud = shape(1.0, drive);
            assert!(quiet >= 1.0 - 1e-3 && loud <= 1.0 + 1e-3, "{db}: {quiet} {loud}");
            assert!((quiet * loud - 1.0).abs() < 1e-3, "{db}: {quiet} {loud}");
        }
    }

    #[test]
    fn zero_amount_is_the_oversampler_round_trip() {
        let mut sat = Saturate::new(Factor::X1);
        let s = SaturateSettings { amount: 0.0, drive_db: 24.0 };
        for i in 0..100 {
            let x = (i as f32 * 0.1).sin();
            let mut f = [x, -x];
            sat.process(&s, &mut f);
            assert_eq!(f, [x, -x]);
        }
    }
}
