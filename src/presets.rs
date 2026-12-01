//! The factory presets (ADR 0010).
//!
//! A preset is a list of parameter values by ID, in plain units (switches 0 or 1, choices by
//! their index). Any parameter a preset leaves out goes back to its default, so applying a
//! preset always lands on the same sound. The editor applies them through the host like any
//! other knob move, so they're undoable and automatable, and it shows a preset's name for as
//! long as every parameter still matches it.

use nice_plug::context::gui::GuiContext;
use nice_plug::prelude::*;

pub struct Preset {
    pub name: &'static str,
    pub description: &'static str,
    pub values: &'static [(&'static str, f32)],
}

pub const PRESETS: [Preset; 5] = [
    Preset {
        name: "Cassette",
        description: "A worn tape deck: gentle wow, hiss, soft saturation and a rolled-off top",
        values: &[
            ("wob_on", 1.0), ("wob_amt", 0.6), ("wow", 0.5), ("flutter", 0.4), ("drift", 0.3), ("wob_stereo", 0.25),
            ("noise_on", 1.0), ("noise_amt", 0.5), ("density", 0.05), ("crackle", 0.1), ("hiss", 0.55), ("hum", 0.0),
            ("deg_on", 0.0),
            ("sat_on", 1.0), ("sat_amt", 0.6), ("drive", 8.0),
            ("tone_on", 1.0), ("tone_amt", 0.75), ("low_cut", 45.0), ("high_cut", 9_000.0), ("tilt", -1.0),
            ("space_on", 0.0),
        ],
    },
    Preset {
        name: "Vinyl",
        description: "An old record: crackle and pops, a touch of rumble and hum, slow warp",
        values: &[
            ("wob_on", 1.0), ("wob_amt", 0.3), ("wow", 0.4), ("flutter", 0.05), ("drift", 0.2), ("wob_stereo", 0.0),
            ("noise_on", 1.0), ("noise_amt", 0.7), ("density", 0.45), ("crackle", 0.6), ("hiss", 0.15), ("hum", 0.15), ("mains", 1.0),
            ("deg_on", 0.0),
            ("sat_on", 1.0), ("sat_amt", 0.3), ("drive", 4.0),
            ("tone_on", 1.0), ("tone_amt", 0.6), ("low_cut", 40.0), ("high_cut", 12_000.0), ("tilt", -1.5),
            ("space_on", 0.0),
        ],
    },
    Preset {
        name: "Old Radio",
        description: "A narrow AM band with hiss, mains hum and a crunchy, driven speaker",
        values: &[
            ("wob_on", 1.0), ("wob_amt", 0.2), ("wow", 0.1), ("flutter", 0.3), ("drift", 0.5), ("wob_stereo", 0.0),
            ("noise_on", 1.0), ("noise_amt", 0.5), ("density", 0.15), ("crackle", 0.3), ("hiss", 0.6), ("hum", 0.3),
            ("deg_on", 1.0), ("deg_amt", 0.5), ("bits", 10.0), ("rate", 16_000.0),
            ("sat_on", 1.0), ("sat_amt", 0.8), ("drive", 12.0),
            ("tone_on", 1.0), ("tone_amt", 1.0), ("low_cut", 400.0), ("high_cut", 3_200.0), ("tilt", 2.0),
            ("space_on", 1.0), ("space_amt", 0.15), ("decay", 0.4), ("space_tone", 2_500.0),
        ],
    },
    Preset {
        name: "Dusty Sampler",
        description: "A crunchy 12-bit sampler at a low rate, with dust that rides the beat",
        values: &[
            ("wob_on", 0.0),
            ("noise_on", 1.0), ("noise_amt", 0.4), ("density", 0.3), ("crackle", 0.35), ("hiss", 0.2), ("hum", 0.0), ("follow", 1.0),
            ("deg_on", 1.0), ("deg_amt", 1.0), ("bits", 12.0), ("rate", 24_000.0),
            ("sat_on", 1.0), ("sat_amt", 0.4), ("drive", 6.0),
            ("tone_on", 1.0), ("tone_amt", 0.6), ("low_cut", 60.0), ("high_cut", 11_000.0), ("tilt", -1.0),
            ("space_on", 1.0), ("space_amt", 0.2), ("decay", 0.6), ("space_tone", 3_000.0),
        ],
    },
    Preset {
        name: "Broken Tape",
        description: "A chewed-up tape: seasick wow and drift, heavy saturation, hiss and grit",
        values: &[
            ("wob_on", 1.0), ("wob_amt", 1.0), ("wow", 1.0), ("flutter", 0.8), ("drift", 1.0), ("wob_stereo", 0.7),
            ("noise_on", 1.0), ("noise_amt", 0.7), ("density", 0.2), ("crackle", 0.5), ("hiss", 0.7), ("hum", 0.15),
            ("deg_on", 1.0), ("deg_amt", 0.3), ("bits", 8.0), ("rate", 12_000.0),
            ("sat_on", 1.0), ("sat_amt", 0.9), ("drive", 18.0),
            ("tone_on", 1.0), ("tone_amt", 0.8), ("low_cut", 120.0), ("high_cut", 5_000.0), ("tilt", -2.0),
            ("space_on", 1.0), ("space_amt", 0.25), ("decay", 1.2), ("space_tone", 2_000.0),
        ],
    },
];

/// The parameters a preset doesn't set itself: the global ones, which stay where the user
/// put them.
pub const KEPT: [&str; 3] = ["mix", "output", "oversampling"];

impl Preset {
    /// The normalized value this preset gives the parameter, or `None` for one it keeps.
    ///
    /// # Safety
    ///
    /// `param` must point into parameters that are still alive.
    pub unsafe fn target(&self, id: &str, param: ParamPtr) -> Option<f32> {
        if KEPT.contains(&id) {
            return None;
        }
        unsafe {
            Some(match self.values.iter().find(|(i, _)| *i == id) {
                Some(&(_, plain)) => param.preview_normalized(plain),
                None => param.default_normalized_value(),
            })
        }
    }

    /// Whether every parameter matches this preset.
    pub fn matches(&self, params: &dyn Params) -> bool {
        params.param_map().into_iter().all(|(id, ptr, _)| unsafe {
            self.target(&id, ptr).is_none_or(|t| (ptr.unmodulated_normalized_value() - t).abs() < 1e-4)
        })
    }

    /// Sets every parameter through the host, as one gesture per parameter.
    pub fn apply(&self, params: &dyn Params, gui: &GuiContext) {
        for (id, ptr, _) in params.param_map() {
            unsafe {
                if let Some(t) = self.target(&id, ptr) {
                    gui.raw_begin_set_parameter(ptr);
                    gui.raw_set_parameter_normalized(ptr, t);
                    gui.raw_end_set_parameter(ptr);
                }
            }
        }
    }
}

/// The preset the parameters match, if any.
pub fn current(params: &dyn Params) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.matches(params))
}
