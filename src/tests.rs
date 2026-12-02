//! Tests across the whole chain and the plugin's parameters.

use super::*;
use crate::dsp::engine::Module;
use crate::dsp::quantize::{quantize, QuantizeMode};
use crate::dsp::wobble::MAX_EXCURSION_MS;
use crate::presets::{current, PRESETS};
use std::collections::BTreeMap;

const SR: f32 = 48_000.0;

/// Sets a parameter the way a host does.
fn set_plain<P: Param>(param: &P, value: P::Plain) {
    // SAFETY: the parameter outlives the call, and nothing else reads it meanwhile.
    unsafe { param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value)) };
}

/// A test signal: two sines and a little noise-like wobble, different on each side.
fn signal(i: usize) -> [f32; 2] {
    let t = i as f32 / SR;
    let l = 0.5 * (t * 220.0 * std::f32::consts::TAU).sin() + 0.2 * (t * 3_300.0 * std::f32::consts::TAU).sin();
    let r = 0.4 * (t * 330.0 * std::f32::consts::TAU).sin() - 0.25 * (t * 5_100.0 * std::f32::consts::TAU).cos();
    [l, r]
}

/// Runs `samples` frames of `signal` through an engine with fixed settings.
fn run(settings: &Settings, factor: Factor, samples: usize) -> (Engine, Vec<[f32; 2]>) {
    let mut engine = Engine::new(SR, factor);
    engine.reset(settings);
    let mut out = Vec::with_capacity(samples);
    for i in 0..samples {
        let mut y = [0.0; 2];
        engine.process(settings, &signal(i), &mut y);
        out.push(y);
    }
    (engine, out)
}

/// Asserts `out` is `signal` delayed by `latency` samples, bit for bit.
fn assert_delayed(out: &[[f32; 2]], latency: usize, what: &str) {
    for (i, y) in out.iter().enumerate() {
        let expected = if i >= latency { signal(i - latency) } else { [0.0; 2] };
        assert_eq!(*y, expected, "{what}: sample {i}");
    }
}

/// Settings with every module switched on at full amount.
fn everything_on() -> Settings {
    let params = LofiParams::default();
    let mut s = params.settings();
    s.enabled = [true; 6];
    s.wobble.amount = 1.0;
    s.saturate.amount = 1.0;
    s.degrade.amount = 1.0;
    s.noise.amount = 1.0;
    s.tone.amount = 1.0;
    s.space.amount = 1.0;
    s
}

#[test]
fn every_module_off_is_a_pure_delay() {
    for factor in [Factor::X1, Factor::X2, Factor::X4] {
        let mut s = everything_on();
        s.enabled = [false; 6];
        let (engine, out) = run(&s, factor, 4_000);
        assert_delayed(&out, engine.latency(), &format!("{factor:?}"));
    }
}

#[test]
fn every_module_at_zero_amount_is_a_pure_delay() {
    let mut s = everything_on();
    s.wobble.amount = 0.0;
    s.saturate.amount = 0.0;
    s.degrade.amount = 0.0;
    s.noise.amount = 0.0;
    s.tone.amount = 0.0;
    s.space.amount = 0.0;
    let (engine, out) = run(&s, Factor::X2, 4_000);
    assert_delayed(&out, engine.latency(), "zero amounts");
}

#[test]
fn the_lofi_macro_at_zero_is_a_pure_delay() {
    let params = LofiParams::default();
    for p in [&params.wobble_on, &params.noise_on, &params.degrade_on, &params.saturate_on, &params.tone_on, &params.space_on] {
        set_plain(p, true);
    }
    set_plain(&params.lofi, 0.0);
    let (engine, out) = run(&params.settings(), Factor::X2, 4_000);
    assert_delayed(&out, engine.latency(), "macro at zero");
}

#[test]
fn each_module_alone_at_zero_amount_is_a_pure_delay() {
    for (i, module) in Module::ALL.iter().enumerate() {
        let mut s = everything_on();
        s.enabled = [false; 6];
        s.enabled[i] = true;
        match module {
            Module::Wobble => s.wobble.amount = 0.0,
            Module::Saturate => s.saturate.amount = 0.0,
            Module::Degrade => s.degrade.amount = 0.0,
            Module::Noise => s.noise.amount = 0.0,
            Module::Tone => s.tone.amount = 0.0,
            Module::Space => s.space.amount = 0.0,
        }
        let (engine, out) = run(&s, Factor::X2, 2_000);
        assert_delayed(&out, engine.latency(), &format!("{module:?} at zero"));
    }
}

#[test]
fn the_dry_mix_is_exact() {
    let mut s = everything_on();
    s.mix = 0.0;
    let (engine, out) = run(&s, Factor::X2, 4_000);
    assert_delayed(&out, engine.latency(), "mix 0");
}

#[test]
fn the_wobble_depth_is_bounded() {
    let mut s = everything_on();
    s.enabled = [true, false, false, false, false, false];
    s.wobble.wow = 1.0;
    s.wobble.flutter = 1.0;
    s.wobble.drift = 1.0;
    s.wobble.stereo = 1.0;
    let mut engine = Engine::new(SR, Factor::X1);
    engine.reset(&s);
    let mut most: f32 = 0.0;
    for i in 0..(SR as usize * 30) {
        engine.process(&s, &signal(i), &mut [0.0; 2]);
        for ms in engine.wobble_ms() {
            assert!(ms.abs() <= MAX_EXCURSION_MS + 1e-3, "{ms}");
            most = most.max(ms.abs());
        }
    }
    assert!(most > 1.0, "{most}");
}

#[test]
fn noise_is_silent_when_off() {
    let mut s = everything_on();
    s.enabled = [false; 6];
    s.enabled[3] = false;
    let mut engine = Engine::new(SR, Factor::X2);
    engine.reset(&s);
    for _ in 0..48_000 {
        let mut y = [1.0; 2];
        engine.process(&s, &[0.0, 0.0], &mut y);
        assert_eq!(y, [0.0, 0.0]);
    }
    // Switched on, the same silence turns into noise.
    s.enabled[3] = true;
    let mut energy = 0.0;
    for _ in 0..48_000 {
        let mut y = [0.0; 2];
        engine.process(&s, &[0.0, 0.0], &mut y);
        energy += y[0] * y[0] + y[1] * y[1];
    }
    assert!(energy > 1e-3, "{energy}");
}

#[test]
fn following_noise_is_silent_on_a_silent_input() {
    let mut s = everything_on();
    s.enabled = [false, false, false, true, false, false];
    s.noise.follow = true;
    let mut engine = Engine::new(SR, Factor::X2);
    engine.reset(&s);
    for i in 0..48_000 {
        let mut y = [0.0; 2];
        engine.process(&s, &[0.0, 0.0], &mut y);
        // Allow the follow switch's 50 ms fade.
        if i > 4_000 {
            assert_eq!(y, [0.0, 0.0], "{i}");
        }
    }
}

#[test]
fn degrade_quantizes_to_the_bit_depth() {
    let mut s = everything_on();
    s.enabled = [false, false, true, false, false, false];
    s.degrade.bits = 4.0;
    s.degrade.rate_hz = 48_000.0;
    let (engine, out) = run(&s, Factor::X1, 4_000);
    let latency = engine.latency();
    let mut levels = std::collections::BTreeSet::new();
    for (i, y) in out.iter().enumerate().skip(latency) {
        let x = signal(i - latency);
        for c in 0..2 {
            assert_eq!(y[c], quantize(x[c] as f64, 4.0, QuantizeMode::MidTread) as f32, "{i}");
            levels.insert(y[c].to_bits());
        }
    }
    assert!(levels.len() <= 16);
}

/// Neither NaN nor infinite nor subnormal.
fn healthy(v: f32) -> bool {
    v.is_finite() && (v == 0.0 || v.abs() >= f32::MIN_POSITIVE)
}

#[test]
fn no_nans_or_denormals_even_at_the_extremes() {
    let mut s = everything_on();
    s.saturate.drive_db = MAX_DRIVE_DB;
    s.degrade.bits = MIN_BITS;
    s.degrade.rate_hz = MIN_RATE_HZ;
    s.tone.low_cut_hz = MAX_LOW_CUT_HZ;
    s.tone.high_cut_hz = MIN_HIGH_CUT_HZ;
    s.tone.tilt_db = MAX_TILT_DB;
    s.space.decay_s = MAX_DECAY_S;
    s.wobble.wow = 1.0;
    s.wobble.drift = 1.0;
    let mut engine = Engine::new(SR, Factor::X4);
    engine.reset(&s);
    for i in 0..(SR as usize * 2) {
        // Loud, then very quiet, then silent: the tails must decay to zero, not to denormals.
        let x = match i {
            0..=24_000 => signal(i).map(|v| v * 8.0),
            24_001..=48_000 => signal(i).map(|v| v * 1e-30),
            _ => [0.0; 2],
        };
        let mut y = [0.0; 2];
        engine.process(&s, &x, &mut y);
        assert!(y.iter().all(|&v| healthy(v)), "{i}: {y:?}");
    }
    // The tails of everything but the noise, with the noise off.
    s.enabled[3] = false;
    for i in 0..(SR as usize * 30) {
        let mut y = [0.0; 2];
        engine.process(&s, &[0.0, 0.0], &mut y);
        assert!(y.iter().all(|&v| healthy(v)), "{i}: {y:?}");
    }
}

#[test]
fn non_finite_input_is_treated_as_silence() {
    let s = everything_on();
    let mut engine = Engine::new(SR, Factor::X2);
    engine.reset(&s);
    for i in 0..48_000 {
        let x = if i % 100 == 0 { [f32::NAN, f32::INFINITY] } else { signal(i) };
        let mut y = [0.0; 2];
        engine.process(&s, &x, &mut y);
        assert!(y.iter().all(|&v| healthy(v)), "{i}: {y:?}");
    }
}

#[test]
fn nan_free_through_every_preset() {
    for preset in &PRESETS {
        let params = LofiParams::default();
        for (id, ptr, _) in params.param_map() {
            unsafe {
                if let Some(t) = preset.target(&id, ptr) {
                    ptr._internal_set_normalized_value(t);
                }
            }
        }
        let (_, out) = run(&params.settings(), Factor::X2, 48_000);
        assert!(out.iter().flatten().all(|&v| healthy(v)), "{}", preset.name);
        assert!(out.iter().flatten().any(|&v| v != 0.0));
    }
}

#[test]
fn processing_never_allocates() {
    let s = everything_on();
    let mut engine = Engine::new(96_000.0, Factor::X4);
    engine.reset(&s);
    nice_assert_no_alloc::assert_no_alloc(|| {
        for i in 0..20_000 {
            if i == 10_000 {
                engine.set_oversampling(Factor::X2);
            }
            engine.process(&s, &signal(i), &mut [0.0; 2]);
        }
    });
}

/// The state a host saves: every parameter's normalized value by ID, plus persisted fields.
fn save(params: &LofiParams) -> (BTreeMap<String, f32>, BTreeMap<String, String>) {
    let values = params
        .param_map()
        .into_iter()
        .map(|(id, ptr, _)| (id, unsafe { ptr.unmodulated_normalized_value() }))
        .collect();
    (values, params.serialize_fields())
}

fn load(params: &LofiParams, state: &(BTreeMap<String, f32>, BTreeMap<String, String>)) {
    for (id, ptr, _) in params.param_map() {
        if let Some(&v) = state.0.get(&id) {
            unsafe { ptr._internal_set_normalized_value(v) };
        }
    }
    params.deserialize_fields(&state.1);
}

#[test]
fn state_round_trips() {
    let params = LofiParams::default();
    set_plain(&params.wow, 0.9);
    set_plain(&params.drift, 0.15);
    set_plain(&params.bits, 6.5);
    set_plain(&params.rate, 11_025.0);
    set_plain(&params.mains, MainsParam::Hz60);
    set_plain(&params.follow, true);
    set_plain(&params.degrade_on, true);
    set_plain(&params.space_on, true);
    set_plain(&params.tilt, -3.5);
    set_plain(&params.oversampling, OversamplingParam::X4);
    set_plain(&params.lofi, 0.7);
    *params.user_preset.write().unwrap() = "My Tape".to_owned();
    let saved = save(&params);

    let loaded = LofiParams::default();
    assert_ne!(save(&loaded), saved);
    load(&loaded, &saved);
    assert_eq!(save(&loaded), saved);
    assert_eq!(loaded.mains.value(), MainsParam::Hz60);
    assert_eq!(loaded.oversampling.value(), OversamplingParam::X4);
    assert!((loaded.rate.value() - 11_025.0).abs() < 0.5);
    assert!((loaded.bits.value() - 6.5).abs() < 1e-4);
    assert!(loaded.follow.value() && loaded.degrade_on.value());
    assert_eq!(*loaded.user_preset.read().unwrap(), "My Tape");
}

#[test]
fn parameter_ids_are_unique() {
    let params = LofiParams::default();
    let ids: Vec<String> = params.param_map().into_iter().map(|(id, _, _)| id).collect();
    let unique: std::collections::BTreeSet<_> = ids.iter().collect();
    assert_eq!(ids.len(), unique.len());
}

#[test]
fn presets_name_real_parameters_in_range() {
    let params = LofiParams::default();
    let map = params.param_map();
    let names: Vec<_> = PRESETS.iter().map(|p| p.name).collect();
    assert_eq!(names, ["Cassette", "Vinyl", "Old Radio", "Dusty Sampler", "Broken Tape"]);
    for preset in &PRESETS {
        for &(id, plain) in preset.values {
            let (_, ptr, _) = map.iter().find(|(i, _, _)| i == id).unwrap_or_else(|| panic!("{}: no parameter {id}", preset.name));
            let back = unsafe { ptr.preview_plain(ptr.preview_normalized(plain)) };
            assert!((back - plain).abs() <= plain.abs() * 1e-3 + 1e-3, "{}: {id} = {plain} comes back as {back}", preset.name);
        }
    }
}

#[test]
fn an_applied_preset_is_recognised_until_a_knob_moves() {
    let params = LofiParams::default();
    assert!(current(&params).is_none());
    for preset in &PRESETS {
        for (id, ptr, _) in params.param_map() {
            unsafe {
                if let Some(t) = preset.target(&id, ptr) {
                    ptr._internal_set_normalized_value(t);
                }
            }
        }
        assert_eq!(current(&params).map(|p| p.name), Some(preset.name));
        // The global controls don't count.
        set_plain(&params.mix, 0.3);
        assert_eq!(current(&params).map(|p| p.name), Some(preset.name));
    }
    set_plain(&params.hiss, 0.99);
    assert!(current(&params).is_none());
}

#[test]
fn defaults() {
    let params = LofiParams::default();
    assert_eq!(params.lofi.value(), 1.0);
    assert_eq!(params.mix.value(), 1.0);
    assert_eq!(params.oversampling.value(), OversamplingParam::X2);
    assert_eq!(util::db_to_gain(0.0), 1.0);
    assert_eq!(string_to_hz("2k"), Some(2000.0));
    assert_eq!(hz_to_string(800.0), "800 Hz");
}

