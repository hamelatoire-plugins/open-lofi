use crate::dsp::wobble::MAX_EXCURSION_MS;
use crate::presets::{current, KEPT, PRESETS};
use crate::user_presets::{Factory, PresetMenu};
use crate::{LofiParams, MainsParam, OpenLofi, OversamplingParam, Shared, FLOOR_DB};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape as Path, Stroke, Vec2};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState,
    EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::f32::consts::PI;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;

const BACKGROUND: Color32 = Color32::from_rgb(24, 21, 19);
const PANEL: Color32 = Color32::from_rgb(38, 33, 29);
const PANEL_OFF: Color32 = Color32::from_rgb(30, 27, 24);
const GRAPH: Color32 = Color32::from_rgb(17, 15, 13);
const GRID: Color32 = Color32::from_rgb(62, 55, 48);
const LABEL: Color32 = Color32::from_rgb(160, 146, 128);
const TEXT: Color32 = Color32::from_gray(225);
const ACCENT: Color32 = Color32::from_rgb(232, 168, 92);
const NEGATIVE: Color32 = Color32::from_rgb(120, 180, 200);
const LEVEL: Color32 = Color32::from_rgb(150, 200, 110);
const HOT: Color32 = Color32::from_rgb(235, 80, 70);
const DIM: Color32 = Color32::from_gray(85);

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1040.0, 600.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(1000.0, 580.0);

const METER_MIN: f32 = -60.0;
const METER_MAX: f32 = 6.0;
const FALL_DB_PER_SECOND: f32 = 30.0;

pub type Editor = EguiEditor<LofiEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<LofiParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        LofiEditor {
            presets: PresetMenu::new(OpenLofi::NAME, OpenLofi::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
            meters: Meters::default(),
        },
    )
}

/// The meters as drawn: they jump up to a new peak and fall back slowly.
struct Meters {
    input: [f32; 2],
    output: [f32; 2],
    last: Option<Instant>,
}

impl Default for Meters {
    fn default() -> Self {
        Self { input: [FLOOR_DB; 2], output: [FLOOR_DB; 2], last: None }
    }
}

impl Meters {
    fn update(&mut self, shared: &Shared) {
        let now = Instant::now();
        let fall = self.last.map_or(0.0, |t| (now - t).as_secs_f32()) * FALL_DB_PER_SECOND;
        self.last = Some(now);
        for c in 0..2 {
            self.input[c] = (self.input[c] - fall).max(shared.input_peak[c].swap(FLOOR_DB, Ordering::Relaxed));
            self.output[c] = (self.output[c] - fall).max(shared.output_peak[c].swap(FLOOR_DB, Ordering::Relaxed));
        }
    }
}

pub struct LofiEditor {
    params: Arc<LofiParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    meters: Meters,
    /// The preset menu, with the user presets (ADR 0016).
    presets: PresetMenu,
}

impl NiceEguiApp for LofiEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        let mut style = (*ctx.global_style()).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.panel_fill = BACKGROUND;
        style.visuals.selection.bg_fill = ACCENT.gamma_multiply(0.6);
        ctx.set_global_style(style);
        self.gui = Some(gui);
        self.presets.refresh();
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut nice_plug_egui::Frame) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let (params, shared) = (&*self.params, &*self.shared);
        self.meters.update(shared);
        let meters = &self.meters;
        ui.ctx().request_repaint();

        ResizableWindow::new("resize")
            .min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height))
            .show(ui, |ui| {
                egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                    top_bar(ui, gui, params, shared, &mut self.presets);
                    ui.add_space(6.0);

                    let full = ui.available_rect_before_wrap();
                    ui.allocate_rect(full, Sense::hover());
                    let gap = 10.0;
                    let side = Rect::from_min_max(Pos2::new(full.right() - 180.0, full.top()), full.max);
                    let grid = Rect::from_min_max(full.min, Pos2::new(side.left() - gap, full.bottom()));
                    let w = (grid.width() - 2.0 * gap) / 3.0;
                    let h = (grid.height() - gap) / 2.0;
                    let cell = |col: usize, row: usize| {
                        Rect::from_min_size(
                            Pos2::new(grid.left() + col as f32 * (w + gap), grid.top() + row as f32 * (h + gap)),
                            Vec2::new(w, h),
                        )
                    };
                    wobble_panel(ui, setter, cell(0, 0), params, shared);
                    saturate_panel(ui, setter, cell(1, 0), params, shared);
                    degrade_panel(ui, setter, cell(2, 0), params, shared);
                    noise_panel(ui, setter, cell(0, 1), params, shared);
                    tone_panel(ui, setter, cell(1, 1), params, shared);
                    space_panel(ui, setter, cell(2, 1), params, shared);
                    global_panel(ui, setter, side, params, shared, meters);
                });
            });
    }
}

fn set<P: Param>(setter: &ParamSetter, param: &P, value: P::Plain) {
    setter.begin_set_parameter(param);
    setter.set_parameter(param, value);
    setter.end_set_parameter(param);
}

fn top_bar(ui: &mut egui::Ui, gui: &GuiContext, params: &LofiParams, shared: &Shared, presets: &mut PresetMenu) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("OPEN LO-FI").size(17.0).strong().color(TEXT));
        ui.add_space(20.0);
        ui.label(RichText::new("PRESET").color(LABEL));
        let factory: Vec<Factory> = PRESETS.iter().map(|p| Factory { name: p.name, description: p.description }).collect();
        let selected = current(params).and_then(|c| PRESETS.iter().position(|p| p.name == c.name));
        if let Some(preset) = presets.ui(ui, params, gui, &factory, selected).and_then(|i| PRESETS.get(i)) {
            preset.apply(params, gui);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let latency = shared.latency.load(Ordering::Relaxed);
            let sr = shared.sample_rate.load(Ordering::Relaxed).max(1.0);
            ui.label(
                RichText::new(format!("latency {:.1} ms", latency as f32 * 1000.0 / sr)).color(DIM),
            )
            .on_hover_text("The wobble's still delay plus the oversampling. The host makes up for it, and the dry signal is delayed to match");
        });
    });
}

/// A module's panel: its background, its switch and name in the header, and the knob cells.
/// Returns whether the module is on.
fn panel(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, title: &str, hover: &str, on: &BoolParam, fade: f32) -> bool {
    let enabled = on.value();
    ui.painter().rect_filled(rect, 6.0, if enabled { PANEL } else { PANEL_OFF });
    let switch = Rect::from_min_size(rect.left_top() + Vec2::new(10.0, 8.0), Vec2::new(140.0, 20.0));
    let id = ui.scope_id().with(title);
    let response = ui.interact(switch, id, Sense::click()).on_hover_text(hover);
    if response.clicked() {
        set(setter, on, !enabled);
    }
    let led = switch.left_center() + Vec2::new(7.0, 0.0);
    ui.painter().circle_filled(led, 6.0, GRAPH);
    ui.painter().circle_filled(led, 4.5, DIM.lerp_to_gamma(ACCENT, fade));
    ui.painter().text(
        led + Vec2::new(14.0, 0.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(13.0),
        if enabled { TEXT } else { LABEL },
    );
    enabled
}

/// The rect of knob `i` of `n` across a panel.
fn knob_area(rect: Rect, i: usize, n: usize, row: usize) -> Rect {
    let w = (rect.width() - 12.0) / n as f32;
    Rect::from_min_size(Pos2::new(rect.left() + 6.0 + w * i as f32, rect.top() + 40.0 + row as f32 * 96.0), Vec2::new(w, 84.0))
}

fn fade(shared: &Shared, module: usize) -> f32 {
    shared.module_fade[module].load(Ordering::Relaxed)
}

fn wobble_panel(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &LofiParams, shared: &Shared) {
    let on = panel(ui, setter, rect, "WOBBLE", "Tape wow and flutter: the pitch drifts and warbles", &params.wobble_on, fade(shared, 0));
    knob(ui, setter, &params.wobble_amount, "AMOUNT", "How far the wobble moves the pitch. Scaled by the Lo-fi macro", on, 0.0, knob_area(rect, 0, 3, 0));
    knob(ui, setter, &params.wow, "WOW", "A slow, wide pitch sway, like an off-centre reel", on, 0.0, knob_area(rect, 1, 3, 0));
    knob(ui, setter, &params.flutter, "FLUTTER", "A fast, fine warble, like a worn capstan", on, 0.0, knob_area(rect, 2, 3, 0));
    knob(ui, setter, &params.drift, "DRIFT", "A random wander on top, which also makes the wow's speed unsteady", on, 0.0, knob_area(rect, 0, 3, 1));
    let stereo = shared.channels.load(Ordering::Relaxed) > 1;
    knob(ui, setter, &params.wobble_stereo, "STEREO", "How differently the left and right channels wobble. 0% moves them together", on && stereo, 0.0, knob_area(rect, 1, 3, 1));

    // Where each channel's pitch sits in the wobble's range.
    let area = knob_area(rect, 2, 3, 1).shrink2(Vec2::new(10.0, 6.0));
    let painter = ui.painter();
    painter.rect_filled(area, 4.0, GRAPH);
    painter.line_segment([area.center_top(), area.center_bottom()], Stroke::new(1.0, GRID));
    let ms = shared.wobble_ms.each_ref().map(|a| a.load(Ordering::Relaxed));
    for (c, ms) in ms.iter().enumerate().take(if stereo { 2 } else { 1 }) {
        let x = area.center().x + (ms / MAX_EXCURSION_MS).clamp(-1.0, 1.0) * area.width() * 0.5;
        let y = area.top() + area.height() * (0.35 + 0.3 * c as f32);
        painter.circle_filled(Pos2::new(x, y), 4.0, if on { ACCENT.gamma_multiply(1.0 - 0.4 * c as f32) } else { DIM });
    }
    painter.text(area.center_bottom() + Vec2::new(0.0, -2.0), Align2::CENTER_BOTTOM, "delay", FontId::proportional(10.0), DIM);
}

fn saturate_panel(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &LofiParams, shared: &Shared) {
    let on = panel(ui, setter, rect, "SATURATE", "Soft tape saturation, oversampled to keep it clean of aliasing", &params.saturate_on, fade(shared, 1));
    knob(ui, setter, &params.saturate_amount, "AMOUNT", "How much of the saturated sound. Scaled by the Lo-fi macro", on, 0.0, knob_area(rect, 0, 3, 0));
    knob(ui, setter, &params.drive, "DRIVE", "How hard the signal hits the tape. The level is kept about the same", on, 0.0, knob_area(rect, 1, 3, 0));

    // The curve at the current drive.
    let area = knob_area(rect, 2, 3, 0).shrink2(Vec2::new(8.0, 4.0));
    let painter = ui.painter();
    painter.rect_filled(area, 4.0, GRAPH);
    let drive = 10f32.powf(params.drive.value() / 20.0);
    let amount = (params.saturate_amount.value() * params.lofi.value()).clamp(0.0, 1.0);
    let points: Vec<Pos2> = (0..=60)
        .map(|i| {
            let x = -1.0 + 2.0 * i as f32 / 60.0;
            let y = x + amount * (crate::dsp::saturate::shape(x, drive) - x);
            Pos2::new(area.center().x + x * area.width() * 0.45, area.center().y - y.clamp(-1.0, 1.0) * area.height() * 0.45)
        })
        .collect();
    painter.line_segment([area.left_bottom(), area.right_top()], Stroke::new(1.0, GRID));
    painter.add(Path::line(points, Stroke::new(2.0, if on { ACCENT } else { DIM })));

    let row = knob_area(rect, 0, 1, 1);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(row.min + Vec2::new(10.0, 10.0), Vec2::new(row.width() - 20.0, 60.0))));
    child.label(RichText::new("OVERSAMPLING").size(11.0).color(LABEL));
    child.horizontal(|ui| {
        let current = params.oversampling.value();
        for (value, text) in [(OversamplingParam::X1, "OFF"), (OversamplingParam::X2, "2x"), (OversamplingParam::X4, "4x")] {
            if ui
                .add_sized([54.0, 22.0], egui::Button::selectable(current == value, text))
                .on_hover_text("Runs the saturation at a higher rate so its harmonics don't fold back. Higher is cleaner but adds latency and CPU")
                .clicked()
                && current != value
            {
                set(setter, &params.oversampling, value);
            }
        }
    });
}

fn degrade_panel(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &LofiParams, shared: &Shared) {
    let on = panel(ui, setter, rect, "DEGRADE", "Lower sample rate and bit depth, like an early digital sampler", &params.degrade_on, fade(shared, 2));
    knob(ui, setter, &params.degrade_amount, "AMOUNT", "Slides from clean (24 bits at the host's rate) to the knobs' settings. Scaled by the Lo-fi macro", on, 0.0, knob_area(rect, 0, 3, 0));
    knob(ui, setter, &params.bits, "BITS", "The bit depth at full amount. Fewer bits, more grit", on, 0.0, knob_area(rect, 1, 3, 0));
    knob(ui, setter, &params.rate, "RATE", "The sample rate at full amount. Lower rates alias, folding highs back down", on, 0.0, knob_area(rect, 2, 3, 0));

    // A staircase of the effective bits and rate.
    let area = knob_area(rect, 0, 1, 1).shrink2(Vec2::new(10.0, 8.0));
    let painter = ui.painter();
    painter.rect_filled(area, 4.0, GRAPH);
    let s = params.settings().degrade;
    let sr = shared.sample_rate.load(Ordering::Relaxed).max(1.0);
    let ratio = s.effective_ratio(sr) as f32;
    let bits = s.effective_bits();
    let steps = 2f32.powf(bits.min(8.0) - 1.0);
    let hold = (1.0 / ratio).max(1.0);
    let n = 200;
    let mut points = Vec::with_capacity(2 * n);
    for i in 0..n {
        let t = (i as f32 / hold).floor() * hold / n as f32;
        let v = (t * 2.0 * PI).sin();
        let q = (v * steps).round() / steps;
        points.push(Pos2::new(area.left() + area.width() * i as f32 / n as f32, area.center().y - q * area.height() * 0.4));
    }
    painter.add(Path::line(points, Stroke::new(1.5, if on { ACCENT } else { DIM })));
    painter.text(
        area.right_top() + Vec2::new(-6.0, 4.0),
        Align2::RIGHT_TOP,
        format!("{bits:.1} bit  {}", crate::hz_to_string(sr * ratio)),
        FontId::proportional(10.0),
        LABEL,
    );
}

fn noise_panel(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &LofiParams, shared: &Shared) {
    let on = panel(ui, setter, rect, "NOISE", "Vinyl crackle and pops, tape hiss and mains hum", &params.noise_on, fade(shared, 3));
    knob(ui, setter, &params.noise_amount, "AMOUNT", "The level of all the noise. Scaled by the Lo-fi macro", on, 0.0, knob_area(rect, 0, 3, 0));
    knob(ui, setter, &params.density, "DENSITY", "How many crackles and pops", on, 0.0, knob_area(rect, 1, 3, 0));
    knob(ui, setter, &params.crackle, "CRACKLE", "How loud the crackles and pops are", on, 0.0, knob_area(rect, 2, 3, 0));
    knob(ui, setter, &params.hiss, "HISS", "Tape hiss", on, 0.0, knob_area(rect, 0, 3, 1));
    knob(ui, setter, &params.hum, "HUM", "Mains hum, with its buzzing harmonics", on, 0.0, knob_area(rect, 1, 3, 1));

    let area = knob_area(rect, 2, 3, 1).shrink2(Vec2::new(4.0, 0.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
    child.spacing_mut().item_spacing = Vec2::new(4.0, 6.0);
    let w = area.width();
    child.horizontal(|ui| {
        let mains = params.mains.value();
        for (value, text) in [(MainsParam::Hz50, "50"), (MainsParam::Hz60, "60")] {
            if ui
                .add_sized([(w - 4.0) / 2.0, 22.0], egui::Button::selectable(mains == value, text))
                .on_hover_text("The hum's frequency: 50 Hz mains (Europe, most of the world) or 60 Hz (the Americas)")
                .clicked()
                && mains != value
            {
                set(setter, &params.mains, value);
            }
        }
    });
    let follow = params.follow.value();
    if child
        .add_sized([w, 22.0], egui::Button::selectable(follow, "FOLLOW"))
        .on_hover_text("On: the noise rises and falls with the input's level, and stops in the gaps. Off: it plays all the time")
        .clicked()
    {
        set(setter, &params.follow, !follow);
    }
    if follow {
        let gain = shared.noise_follow.load(Ordering::Relaxed);
        let bar = child.allocate_space(Vec2::new(w, 6.0)).1;
        child.painter().rect_filled(bar, 2.0, GRAPH);
        child.painter().rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * gain, bar.height())), 2.0, ACCENT);
    }
}

fn tone_panel(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &LofiParams, shared: &Shared) {
    let on = panel(ui, setter, rect, "TONE", "Narrows the bandwidth, from full range down to a telephone or radio band, and tilts it", &params.tone_on, fade(shared, 4));
    knob(ui, setter, &params.tone_amount, "AMOUNT", "Slides the cuts from full range to the knobs, and the tilt from flat. Scaled by the Lo-fi macro", on, 0.0, knob_area(rect, 0, 4, 0));
    knob(ui, setter, &params.low_cut, "LOW CUT", "Takes out the lows below this, at 24 dB per octave", on, 0.0, knob_area(rect, 1, 4, 0));
    knob(ui, setter, &params.high_cut, "HIGH CUT", "Takes out the highs above this, at 24 dB per octave", on, 0.0, knob_area(rect, 2, 4, 0));
    let zero = params.tilt.preview_normalized(0.0);
    knob(ui, setter, &params.tilt, "TILT", "Darker (negative) or brighter (positive), pivoting at 1 kHz", on, zero, knob_area(rect, 3, 4, 0));

    // The band on a log axis from 20 Hz to 20 kHz.
    let area = knob_area(rect, 0, 1, 1).shrink2(Vec2::new(10.0, 8.0));
    let painter = ui.painter();
    painter.rect_filled(area, 4.0, GRAPH);
    let x_of = |hz: f32| area.left() + (hz / 20.0).log10() / 3.0 * area.width();
    for hz in [100.0, 1_000.0, 10_000.0] {
        painter.line_segment([Pos2::new(x_of(hz), area.top()), Pos2::new(x_of(hz), area.bottom())], Stroke::new(1.0, GRID));
    }
    let (low, high, tilt) = params.settings().tone.effective();
    let points: Vec<Pos2> = (0..=120)
        .map(|i| {
            let hz = 20.0 * 1000f32.powf(i as f32 / 120.0);
            let hp = 1.0 / (1.0 + (low / hz).powi(8)).sqrt();
            let lp = 1.0 / (1.0 + (hz / high).powi(8)).sqrt();
            let db = 20.0 * (hp * lp).max(1e-4).log10() + tilt * 0.5 * (hz / 1000.0).log10().clamp(-1.0, 1.0);
            Pos2::new(x_of(hz), area.top() + 6.0 + (-db / 30.0).clamp(0.0, 1.0) * (area.height() - 12.0))
        })
        .collect();
    painter.add(Path::line(points, Stroke::new(2.0, if on { ACCENT } else { DIM })));
}

fn space_panel(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &LofiParams, shared: &Shared) {
    let on = panel(ui, setter, rect, "SPACE", "A small, dark room added on top", &params.space_on, fade(shared, 5));
    knob(ui, setter, &params.space_amount, "AMOUNT", "The room's level. Scaled by the Lo-fi macro", on, 0.0, knob_area(rect, 0, 3, 0));
    knob(ui, setter, &params.decay, "DECAY", "How long the room rings, to 60 dB down", on, 0.0, knob_area(rect, 1, 3, 0));
    knob(ui, setter, &params.space_tone, "TONE", "How bright the room is. Its tail darkens as it dies away", on, 0.0, knob_area(rect, 2, 3, 0));

    let area = knob_area(rect, 0, 1, 1).shrink2(Vec2::new(10.0, 8.0));
    let painter = ui.painter();
    painter.rect_filled(area, 4.0, GRAPH);
    let decay = params.decay.value();
    let level = (params.space_amount.value() * params.lofi.value()).clamp(0.0, 1.0);
    let points: Vec<Pos2> = (0..=100)
        .map(|i| {
            let t = i as f32 / 100.0 * 3.0;
            let env = 10f32.powf(-3.0 * t / decay) * level;
            Pos2::new(area.left() + area.width() * i as f32 / 100.0, area.bottom() - 4.0 - env * (area.height() - 8.0))
        })
        .collect();
    painter.add(Path::line(points, Stroke::new(2.0, if on { ACCENT } else { DIM })));
    painter.text(area.right_bottom() + Vec2::new(-6.0, -4.0), Align2::RIGHT_BOTTOM, "3 s", FontId::proportional(10.0), DIM);
}

fn global_panel(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &LofiParams, shared: &Shared, meters: &Meters) {
    ui.painter().rect_filled(rect, 6.0, PANEL);
    ui.painter().text(rect.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, "GLOBAL", FontId::proportional(13.0), TEXT);
    let big = Rect::from_min_size(Pos2::new(rect.left(), rect.top() + 34.0), Vec2::new(rect.width(), 84.0));
    knob(ui, setter, &params.lofi, "LO-FI", "Scales every module's amount at once. 0% is clean", true, 0.0, big);
    let half = |i: usize| Rect::from_min_size(Pos2::new(rect.left() + i as f32 * rect.width() / 2.0, big.bottom() + 8.0), Vec2::new(rect.width() / 2.0, 84.0));
    knob(ui, setter, &params.mix, "MIX", "The processed sound against the dry one. 0% is the dry signal, delayed to match", true, 0.0, half(0));
    let zero = params.output.preview_normalized(0.0);
    knob(ui, setter, &params.output, "OUTPUT", "The level after the mix", true, zero, half(1));

    let bars = Rect::from_min_max(Pos2::new(rect.left() + 10.0, half(0).bottom() + 24.0), Pos2::new(rect.right() - 10.0, rect.bottom() - 24.0));
    level_meters(ui, bars, meters, shared);
}

fn level_meters(ui: &mut egui::Ui, bars: Rect, meters: &Meters, shared: &Shared) {
    let painter = ui.painter();
    let channels = shared.channels.load(Ordering::Relaxed).clamp(1, 2);
    let column = bars.width() / 2.0;
    let y_of = |db: f32| bars.bottom() - ((db - METER_MIN) / (METER_MAX - METER_MIN)).clamp(0.0, 1.0) * bars.height();
    for (index, (title, values)) in [("IN", &meters.input), ("OUT", &meters.output)].into_iter().enumerate() {
        let area = Rect::from_min_size(Pos2::new(bars.left() + column * index as f32, bars.top()), Vec2::new(column, bars.height()));
        let width = (column - 14.0) / channels as f32;
        for (c, &db) in values[..channels].iter().enumerate() {
            let left = area.left() + 5.0 + c as f32 * (width + 3.0);
            let bar = Rect::from_min_max(Pos2::new(left, area.top()), Pos2::new(left + width, area.bottom()));
            painter.rect_filled(bar, 2.0, GRAPH);
            let color = if db > 0.0 { HOT } else if db > -6.0 { Color32::from_rgb(230, 200, 80) } else { LEVEL };
            painter.rect_filled(Rect::from_min_max(Pos2::new(bar.left(), y_of(db)), bar.max), 2.0, color);
        }
        let y0 = y_of(0.0);
        painter.line_segment([Pos2::new(area.left() + 3.0, y0), Pos2::new(area.right() - 3.0, y0)], Stroke::new(1.0, LABEL));
        painter.text(Pos2::new(area.center().x, bars.top() - 4.0), Align2::CENTER_BOTTOM, title, FontId::proportional(11.0), LABEL);
        let peak = values[..channels].iter().copied().fold(FLOOR_DB, f32::max);
        let text = if peak <= METER_MIN { "-∞".to_owned() } else { format!("{peak:.1}") };
        painter.text(Pos2::new(area.center().x, bars.bottom() + 4.0), Align2::CENTER_TOP, text, FontId::proportional(11.0), TEXT);
    }
}

/// A knob with its name and value under it. Drag up and down to turn it (hold Shift for fine
/// steps), double-click to reset it. The arc fills from `origin`, a normalized value.
#[allow(clippy::too_many_arguments)]
fn knob<P: Param>(ui: &mut egui::Ui, setter: &ParamSetter, param: &P, label: &str, hover: &str, enabled: bool, origin: f32, area: Rect) {
    let size = 44.0;
    let knob_rect = Rect::from_center_size(Pos2::new(area.center().x, area.top() + size / 2.0), Vec2::splat(size));
    let id = ui.scope_id().with(param.name());
    let response = ui.interact(knob_rect, id, Sense::click_and_drag()).on_hover_text(hover);

    if response.double_clicked() {
        set(setter, param, param.default_plain_value());
    } else if response.drag_started() {
        setter.begin_set_parameter(param);
        let start = param.unmodulated_normalized_value();
        ui.data_mut(|d| d.insert_temp(id, start));
    } else if response.dragged() {
        // Accumulate the drag separately, since the parameter rounds to its step size.
        let fine = ui.input(|i| i.modifiers.shift);
        let delta = -response.drag_delta().y / if fine { 1000.0 } else { 200.0 };
        let normalized = ui.data_mut(|d| {
            let value = d.get_temp_mut_or(id, param.unmodulated_normalized_value());
            *value = (*value + delta).clamp(0.0, 1.0);
            *value
        });
        setter.set_parameter_normalized(param, normalized);
    }
    if response.drag_stopped() {
        setter.end_set_parameter(param);
    }

    let painter = ui.painter();
    let centre = knob_rect.center();
    let radius = size / 2.0 - 3.0;
    let (start, sweep) = (0.75 * PI, 1.5 * PI);
    let arc = |from: f32, to: f32| -> Vec<Pos2> {
        (0..=32)
            .map(|i| centre + Vec2::angled(start + sweep * (from + (to - from) * i as f32 / 32.0)) * radius)
            .collect()
    };
    let value = param.unmodulated_normalized_value();
    let accent = if !enabled {
        DIM
    } else if value < origin {
        NEGATIVE
    } else {
        ACCENT
    };
    painter.add(Path::line(arc(0.0, 1.0), Stroke::new(4.0, GRID)));
    painter.add(Path::line(arc(origin.min(value), origin.max(value)), Stroke::new(4.0, accent)));
    let hovered = response.hovered() || response.dragged();
    painter.circle_filled(centre, radius - 6.0, Color32::from_gray(if hovered { 75 } else { 58 }));
    let angle = start + sweep * value;
    painter.line_segment(
        [centre + Vec2::angled(angle) * (radius - 14.0), centre + Vec2::angled(angle) * (radius - 7.0)],
        Stroke::new(3.0, if enabled { Color32::WHITE } else { DIM }),
    );
    painter.text(
        Pos2::new(area.center().x, knob_rect.bottom() + 5.0),
        Align2::CENTER_TOP,
        label,
        FontId::proportional(12.0),
        if enabled { TEXT } else { DIM },
    );
    painter.text(
        Pos2::new(area.center().x, knob_rect.bottom() + 21.0),
        Align2::CENTER_TOP,
        param.to_string(),
        FontId::proportional(12.0),
        if enabled { LABEL } else { DIM },
    );
}
