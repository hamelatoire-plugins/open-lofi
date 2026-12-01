use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

pub mod dsp;
mod editor;
pub mod presets;
pub mod user_presets;

use dsp::degrade::{DegradeSettings, MAX_BITS, MAX_RATE_HZ, MIN_BITS, MIN_RATE_HZ};
use dsp::engine::{Engine, Settings, MAX_CHANNELS};
use dsp::noise::{Mains, NoiseSettings};
use dsp::oversampling::Factor;
use dsp::saturate::{SaturateSettings, MAX_DRIVE_DB};
use dsp::space::{SpaceSettings, MAX_DECAY_S, MAX_TONE_HZ, MIN_DECAY_S, MIN_TONE_HZ};
use dsp::tone::{ToneSettings, MAX_LOW_CUT_HZ, MAX_TILT_DB, MIN_HIGH_CUT_HZ, OPEN_HIGH_HZ, OPEN_LOW_HZ};
use dsp::wobble::WobbleSettings;

/// The meters' floor, in dB.
pub const FLOOR_DB: f32 = -120.0;

pub fn gain_to_db(gain: f32) -> f32 {
    if gain > 0.0 {
        (20.0 * gain.log10()).max(FLOOR_DB)
    } else {
        FLOOR_DB
    }
}

/// What the audio thread hands to the editor.
pub struct Shared {
    /// The peak of each input and output channel since the editor last read it, in dB. The
    /// editor swaps them back to the floor, so peaks between frames aren't lost.
    pub input_peak: [AtomicF32; MAX_CHANNELS],
    pub output_peak: [AtomicF32; MAX_CHANNELS],
    /// Each module's fade at the end of the last block, 0 (off) to 1 (on).
    pub module_fade: [AtomicF32; 6],
    /// How far the wobble had each channel's delay from its centre, in ms.
    pub wobble_ms: [AtomicF32; MAX_CHANNELS],
    /// The gain the noise follower gave the noise.
    pub noise_follow: AtomicF32,
    pub latency: AtomicUsize,
    pub sample_rate: AtomicF32,
    pub channels: AtomicUsize,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            input_peak: std::array::from_fn(|_| AtomicF32::new(FLOOR_DB)),
            output_peak: std::array::from_fn(|_| AtomicF32::new(FLOOR_DB)),
            module_fade: std::array::from_fn(|_| AtomicF32::new(0.0)),
            wobble_ms: std::array::from_fn(|_| AtomicF32::new(0.0)),
            noise_follow: AtomicF32::new(1.0),
            latency: AtomicUsize::new(0),
            sample_rate: AtomicF32::new(48_000.0),
            channels: AtomicUsize::new(2),
        }
    }
}

fn store_max(atomic: &AtomicF32, value: f32) {
    if value > atomic.load(Ordering::Relaxed) {
        atomic.store(value, Ordering::Relaxed);
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainsParam {
    #[id = "50"]
    #[name = "50 Hz"]
    Hz50,
    #[id = "60"]
    #[name = "60 Hz"]
    Hz60,
}

impl MainsParam {
    pub fn mains(self) -> Mains {
        match self {
            Self::Hz50 => Mains::Hz50,
            Self::Hz60 => Mains::Hz60,
        }
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum OversamplingParam {
    #[id = "1x"]
    #[name = "Off"]
    X1,
    #[id = "2x"]
    #[name = "2x"]
    X2,
    #[id = "4x"]
    #[name = "4x"]
    X4,
}

impl OversamplingParam {
    pub fn factor(self) -> Factor {
        match self {
            Self::X1 => Factor::X1,
            Self::X2 => Factor::X2,
            Self::X4 => Factor::X4,
        }
    }
}

#[derive(Params)]
pub struct LofiParams {
    // Wobble
    #[id = "wob_on"]
    pub wobble_on: BoolParam,
    #[id = "wob_amt"]
    pub wobble_amount: FloatParam,
    #[id = "wow"]
    pub wow: FloatParam,
    #[id = "flutter"]
    pub flutter: FloatParam,
    #[id = "drift"]
    pub drift: FloatParam,
    #[id = "wob_stereo"]
    pub wobble_stereo: FloatParam,

    // Noise
    #[id = "noise_on"]
    pub noise_on: BoolParam,
    #[id = "noise_amt"]
    pub noise_amount: FloatParam,
    #[id = "density"]
    pub density: FloatParam,
    #[id = "crackle"]
    pub crackle: FloatParam,
    #[id = "hiss"]
    pub hiss: FloatParam,
    #[id = "hum"]
    pub hum: FloatParam,
    #[id = "mains"]
    pub mains: EnumParam<MainsParam>,
    /// The noise follows the input's level instead of playing all the time.
    #[id = "follow"]
    pub follow: BoolParam,

    // Degrade
    #[id = "deg_on"]
    pub degrade_on: BoolParam,
    #[id = "deg_amt"]
    pub degrade_amount: FloatParam,
    #[id = "bits"]
    pub bits: FloatParam,
    #[id = "rate"]
    pub rate: FloatParam,

    // Saturate
    #[id = "sat_on"]
    pub saturate_on: BoolParam,
    #[id = "sat_amt"]
    pub saturate_amount: FloatParam,
    #[id = "drive"]
    pub drive: FloatParam,

    // Tone
    #[id = "tone_on"]
    pub tone_on: BoolParam,
    #[id = "tone_amt"]
    pub tone_amount: FloatParam,
    #[id = "low_cut"]
    pub low_cut: FloatParam,
    #[id = "high_cut"]
    pub high_cut: FloatParam,
    #[id = "tilt"]
    pub tilt: FloatParam,

    // Space
    #[id = "space_on"]
    pub space_on: BoolParam,
    #[id = "space_amt"]
    pub space_amount: FloatParam,
    #[id = "decay"]
    pub decay: FloatParam,
    #[id = "space_tone"]
    pub space_tone: FloatParam,

    // Global
    /// Scales every module's amount at once.
    #[id = "lofi"]
    pub lofi: FloatParam,
    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "output"]
    pub output: FloatParam,
    #[id = "oversampling"]
    pub oversampling: EnumParam<OversamplingParam>,

    /// The user preset last loaded or saved, so the menu still shows it after the editor or
    /// the project is reopened (ADR 0016).
    #[persist = "user-preset"]
    pub user_preset: Arc<RwLock<String>>,
}

pub fn hz_to_string(v: f32) -> String {
    if v >= 1000.0 {
        format!("{:.2} kHz", v / 1000.0)
    } else if v >= 100.0 {
        format!("{v:.0} Hz")
    } else {
        format!("{v:.1} Hz")
    }
}

pub fn string_to_hz(text: &str) -> Option<f32> {
    let t = text.trim().to_lowercase();
    if let Some(k) = t.strip_suffix("khz").or_else(|| t.strip_suffix('k')) {
        return k.trim().parse::<f32>().ok().map(|v| v * 1000.0);
    }
    t.trim_end_matches("hz").trim().parse().ok()
}

fn percent(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_smoother(SmoothingStyle::Linear(30.0))
        .with_unit("%")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

fn hz(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Skewed { min, max, factor: FloatRange::skew_factor(-2.0) })
        .with_smoother(SmoothingStyle::Logarithmic(30.0))
        .with_value_to_string(Arc::new(hz_to_string))
        .with_string_to_value(Arc::new(string_to_hz))
}

fn db(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min, max })
        .with_smoother(SmoothingStyle::Linear(30.0))
        .with_step_size(0.1)
        .with_unit(" dB")
}

impl Default for LofiParams {
    fn default() -> Self {
        Self {
            wobble_on: BoolParam::new("Wobble", true),
            wobble_amount: percent("Wobble amount", 0.5),
            wow: percent("Wow", 0.5),
            flutter: percent("Flutter", 0.3),
            drift: percent("Drift", 0.3),
            wobble_stereo: percent("Wobble stereo", 0.2),

            noise_on: BoolParam::new("Noise", true),
            noise_amount: percent("Noise amount", 0.5),
            density: percent("Crackle density", 0.3),
            crackle: percent("Crackle level", 0.3),
            hiss: percent("Hiss", 0.3),
            hum: percent("Hum", 0.0),
            mains: EnumParam::new("Hum frequency", MainsParam::Hz50),
            follow: BoolParam::new("Noise follows input", false),

            degrade_on: BoolParam::new("Degrade", false),
            degrade_amount: percent("Degrade amount", 0.5),
            bits: FloatParam::new("Bits", 12.0, FloatRange::Linear { min: MIN_BITS, max: MAX_BITS })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_step_size(0.1)
                .with_value_to_string(Arc::new(|v| format!("{v:.1} bit")))
                .with_string_to_value(Arc::new(|t| t.trim().trim_end_matches("bits").trim_end_matches("bit").trim().parse().ok())),
            rate: hz("Sample rate", 22_050.0, MIN_RATE_HZ, MAX_RATE_HZ),

            saturate_on: BoolParam::new("Saturate", true),
            saturate_amount: percent("Saturate amount", 0.5),
            drive: db("Drive", 6.0, 0.0, MAX_DRIVE_DB),

            tone_on: BoolParam::new("Tone", true),
            tone_amount: percent("Tone amount", 0.5),
            low_cut: hz("Low cut", 80.0, OPEN_LOW_HZ, MAX_LOW_CUT_HZ),
            high_cut: hz("High cut", 8_000.0, MIN_HIGH_CUT_HZ, OPEN_HIGH_HZ),
            tilt: db("Tilt", 0.0, -MAX_TILT_DB, MAX_TILT_DB),

            space_on: BoolParam::new("Space", false),
            space_amount: percent("Space amount", 0.3),
            decay: FloatParam::new("Decay", 0.8, FloatRange::Skewed { min: MIN_DECAY_S, max: MAX_DECAY_S, factor: FloatRange::skew_factor(-1.0) })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_unit(" s")
                .with_value_to_string(formatters::v2s_f32_rounded(2)),
            space_tone: hz("Space tone", 3_000.0, MIN_TONE_HZ, MAX_TONE_HZ),

            lofi: percent("Lo-fi", 1.0),
            mix: percent("Mix", 1.0),
            output: db("Output", 0.0, -24.0, 12.0),
            oversampling: EnumParam::new("Oversampling", OversamplingParam::X2),
            user_preset: Arc::new(RwLock::new(String::new())),
        }
    }
}

impl LofiParams {
    /// Each module's switch, in `Module::ALL` order.
    pub fn enabled(&self) -> [bool; 6] {
        [
            self.wobble_on.value(),
            self.saturate_on.value(),
            self.degrade_on.value(),
            self.noise_on.value(),
            self.tone_on.value(),
            self.space_on.value(),
        ]
    }

    /// The settings at the parameters' current values, without smoothing.
    pub fn settings(&self) -> Settings {
        self.build(|p| p.value())
    }

    /// The smoothed settings for the next sample, advancing every smoother by one.
    fn next_settings(&self) -> Settings {
        self.build(|p| p.smoothed.next())
    }

    fn build(&self, mut get: impl FnMut(&FloatParam) -> f32) -> Settings {
        let lofi = get(&self.lofi);
        let scale = |v: f32| (v * lofi).clamp(0.0, 1.0);
        let wobble_amount = scale(get(&self.wobble_amount));
        let noise_amount = scale(get(&self.noise_amount));
        let degrade_amount = scale(get(&self.degrade_amount));
        let saturate_amount = scale(get(&self.saturate_amount));
        let tone_amount = scale(get(&self.tone_amount));
        let space_amount = scale(get(&self.space_amount));
        Settings {
            enabled: self.enabled(),
            wobble: WobbleSettings {
                amount: wobble_amount,
                wow: get(&self.wow),
                flutter: get(&self.flutter),
                drift: get(&self.drift),
                stereo: get(&self.wobble_stereo),
            },
            saturate: SaturateSettings { amount: saturate_amount, drive_db: get(&self.drive) },
            degrade: DegradeSettings { amount: degrade_amount, bits: get(&self.bits), rate_hz: get(&self.rate) },
            noise: NoiseSettings {
                amount: noise_amount,
                density: get(&self.density),
                crackle: get(&self.crackle),
                hiss: get(&self.hiss),
                hum: get(&self.hum),
                mains: self.mains.value().mains(),
                follow: self.follow.value(),
            },
            tone: ToneSettings {
                amount: tone_amount,
                low_cut_hz: get(&self.low_cut),
                high_cut_hz: get(&self.high_cut),
                tilt_db: get(&self.tilt),
            },
            space: SpaceSettings { amount: space_amount, decay_s: get(&self.decay), tone_hz: get(&self.space_tone) },
            mix: get(&self.mix),
            output: util::db_to_gain(get(&self.output)),
        }
    }
}

pub struct OpenLofi {
    params: Arc<LofiParams>,
    editor_state: Arc<EguiEditorState>,
    shared: Arc<Shared>,
    /// Created in `activate()`, once the sample rate is known.
    engine: Option<Engine>,
}

impl Default for OpenLofi {
    fn default() -> Self {
        Self {
            params: Arc::new(LofiParams::default()),
            editor_state: editor::default_state(),
            shared: Arc::new(Shared::default()),
            engine: None,
        }
    }
}

const fn layout(channels: u32) -> AudioIOLayout {
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(channels),
        main_output_channels: NonZeroU32::new(channels),
        names: PortNames { layout: None, main_input: Some("Input"), main_output: Some("Output"), aux_inputs: &[], aux_outputs: &[] },
        ..AudioIOLayout::const_default()
    }
}

impl Plugin for OpenLofi {
    const NAME: &'static str = "Open Lo-fi";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[layout(2), layout(1)];

    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type Editor = editor::Editor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(self.editor_state.clone(), self.params.clone(), self.shared.clone())
    }

    fn activate(
        &mut self,
        audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        // Every buffer is allocated here, never in `process`.
        let mut engine = Engine::new(buffer_config.sample_rate, self.params.oversampling.value().factor());
        engine.reset(&self.params.settings());
        context.set_latency_samples(engine.latency() as u32);
        self.shared.latency.store(engine.latency(), Ordering::Relaxed);
        self.engine = Some(engine);
        self.shared.sample_rate.store(buffer_config.sample_rate, Ordering::Relaxed);
        let channels = audio_io_layout.main_output_channels.map_or(2, |c| c.get() as usize);
        self.shared.channels.store(channels.min(MAX_CHANNELS), Ordering::Relaxed);
        true
    }

    fn reset(&mut self) {
        if let Some(engine) = self.engine.as_mut() {
            engine.reset(&self.params.settings());
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let Some(engine) = self.engine.as_mut() else {
            return ProcessStatus::Normal;
        };
        let params = &*self.params;
        let shared = &*self.shared;

        let factor = params.oversampling.value().factor();
        if factor != engine.oversampling() {
            engine.set_oversampling(factor);
            context.set_latency_samples(engine.latency() as u32);
            shared.latency.store(engine.latency(), Ordering::Relaxed);
        }

        let mut input = [0.0; MAX_CHANNELS];
        let mut output = [0.0; MAX_CHANNELS];
        let mut in_peak = [0.0f32; MAX_CHANNELS];
        let mut out_peak = [0.0f32; MAX_CHANNELS];
        for mut samples in buffer.iter_samples() {
            let settings = params.next_settings();
            let channels = samples.len().min(MAX_CHANNELS);
            for c in 0..channels {
                input[c] = samples.get_mut(c).copied().unwrap_or(0.0);
                in_peak[c] = in_peak[c].max(input[c].abs());
            }
            engine.process(&settings, &input[..channels], &mut output[..channels]);
            for c in 0..channels {
                if let Some(sample) = samples.get_mut(c) {
                    *sample = output[c];
                }
                out_peak[c] = out_peak[c].max(output[c].abs());
            }
        }

        for c in 0..MAX_CHANNELS {
            store_max(&shared.input_peak[c], gain_to_db(in_peak[c]));
            store_max(&shared.output_peak[c], gain_to_db(out_peak[c]));
        }
        for (atomic, fade) in shared.module_fade.iter().zip(engine.fades()) {
            atomic.store(fade, Ordering::Relaxed);
        }
        for (atomic, ms) in shared.wobble_ms.iter().zip(engine.wobble_ms()) {
            atomic.store(ms, Ordering::Relaxed);
        }
        shared.noise_follow.store(engine.noise_follow_gain(), Ordering::Relaxed);
        ProcessStatus::Normal
    }
}

impl ClapPlugin for OpenLofi {
    const CLAP_ID: &'static str = "com.hamelatoire.lofi";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("An all-in-one lo-fi effect: tape wobble, vinyl noise, bit and rate reduction, tape saturation, band-limiting and a small dark room");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Distortion,
        ClapFeature::Mono,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for OpenLofi {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireLofi_";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Distortion];
}

nice_export_clap!(OpenLofi);
nice_export_vst3!(OpenLofi);

#[cfg(test)]
mod tests;
