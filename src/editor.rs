use crate::presets::{current, KEPT, PRESETS};
use crate::user_presets::{Factory, PresetMenu};
use crate::utility::{ChannelMode, PanLaw};
use crate::{Shared, UtilityParams, UtilityPlugin};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState,
    EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::f32::consts::PI;
use std::sync::atomic::Ordering;
use std::sync::Arc;

const BACKGROUND: Color32 = Color32::from_rgb(18, 22, 28);
const PANEL: Color32 = Color32::from_rgb(27, 34, 43);
const GRAPH: Color32 = Color32::from_rgb(13, 17, 23);
const GRID: Color32 = Color32::from_rgb(44, 53, 66);
const LABEL: Color32 = Color32::from_rgb(130, 142, 158);
const TEXT: Color32 = Color32::from_gray(220);
const ACCENT: Color32 = Color32::from_rgb(72, 176, 235);
const CLIP: Color32 = Color32::from_rgb(255, 90, 80);
const METER: Color32 = Color32::from_rgb(90, 200, 120);
const WARN: Color32 = Color32::from_rgb(255, 196, 70);

/// How fast the level meter falls, in dB per second.
const METER_FALL_DB: f32 = 24.0;
/// The bottom of the level meter.
const METER_FLOOR_DB: f32 = -60.0;
const METER_WIDTH: f32 = 110.0;

/// What the display remembers between frames.
struct State {
    /// Out L and Out R in dB, falling at `METER_FALL_DB`.
    meters_db: [f32; 2],
    max_db: [f32; 2],
}

impl Default for State {
    fn default() -> Self {
        Self { meters_db: [METER_FLOOR_DB; 2], max_db: [f32::NEG_INFINITY; 2] }
    }
}

impl State {
    fn update(&mut self, shared: &Shared, dt: f32) {
        for (i, peak) in shared.peaks.iter().enumerate() {
            let gain = peak.swap(0.0, Ordering::Relaxed);
            let db = util::gain_to_db(gain).max(METER_FLOOR_DB);
            self.meters_db[i] = db.max(self.meters_db[i] - METER_FALL_DB * dt);
            if gain > 0.0 {
                self.max_db[i] = self.max_db[i].max(util::gain_to_db(gain));
            }
        }
    }
}

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(720.0, 400.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(680.0, 380.0);

pub type Editor = EguiEditor<UtilityEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(
    editor_state: Arc<EguiEditorState>,
    params: Arc<UtilityParams>,
    shared: Arc<Shared>,
) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new()
            .with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        UtilityEditor {
            presets: PresetMenu::new(
                UtilityPlugin::NAME,
                UtilityPlugin::CLAP_ID,
                &KEPT,
                params.user_preset.clone(),
            ),
            params,
            shared,
            gui: None,
            state: State::default(),
        },
    )
}

pub struct UtilityEditor {
    params: Arc<UtilityParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    state: State,
    presets: PresetMenu,
}

impl NiceEguiApp for UtilityEditor {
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
        let (params, shared, state, presets) =
            (&*self.params, &*self.shared, &mut self.state, &mut self.presets);

        ui.ctx().request_repaint();
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        state.update(shared, dt);

        ResizableWindow::new("resize")
            .min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height))
            .show(ui, |ui| {
                egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                    top_bar(ui, gui, setter, params, presets);
                    ui.add_space(8.0);

                    let full = ui.available_rect_before_wrap();
                    ui.allocate_rect(full, Sense::hover());
                    let meter_rect = Rect::from_min_max(
                        Pos2::new(full.right() - METER_WIDTH, full.top()),
                        full.max,
                    );
                    let controls = Rect::from_min_max(
                        full.min,
                        Pos2::new(meter_rect.left() - 10.0, full.bottom()),
                    );
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(controls));
                    controls_panel(&mut child, setter, params);
                    meter(ui, meter_rect, state);
                });
            });
    }
}

fn set<P: Param>(setter: &ParamSetter, param: &P, value: P::Plain) {
    setter.begin_set_parameter(param);
    setter.set_parameter(param, value);
    setter.end_set_parameter(param);
}

fn top_bar(
    ui: &mut egui::Ui,
    gui: &GuiContext,
    setter: &ParamSetter,
    params: &UtilityParams,
    presets: &mut PresetMenu,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("OPEN UTILITY").size(17.0).strong().color(Color32::from_gray(225)));
        ui.add_space(20.0);
        ui.label(RichText::new("PRESET").color(LABEL));
        let factory: Vec<Factory> =
            PRESETS.iter().map(|p| Factory { name: p.name, description: p.description }).collect();
        let selected = current(params).and_then(|c| PRESETS.iter().position(|p| p.name == c.name));
        if let Some(preset) = presets.ui(ui, params, gui, &factory, selected).and_then(|i| PRESETS.get(i)) {
            preset.apply(params, gui);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            toggle(ui, setter, &params.mute, "Mute", "Silences the output", CLIP);
        });
    });
}

/// A switch drawn as a selectable label, lit in `color` while on.
fn toggle(
    ui: &mut egui::Ui,
    setter: &ParamSetter,
    param: &BoolParam,
    text: &str,
    hover: &str,
    color: Color32,
) {
    let on = param.value();
    let label = if on { RichText::new(text).color(color).strong() } else { RichText::new(text) };
    if ui.selectable_label(on, label).on_hover_text(hover).clicked() {
        set(setter, param, !on);
    }
}

/// A row of choices for an enum parameter.
fn choices<E: Enum + PartialEq + Copy + 'static>(
    ui: &mut egui::Ui,
    setter: &ParamSetter,
    param: &EnumParam<E>,
    options: &[(E, &str)],
) {
    let current = param.value();
    for &(option, hover) in options {
        let name = E::variants()[option.to_index()];
        if ui.selectable_label(current == option, name).on_hover_text(hover).clicked() {
            set(setter, param, option);
        }
    }
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.label(RichText::new(title).size(12.0).color(LABEL));
}

fn controls_panel(ui: &mut egui::Ui, setter: &ParamSetter, params: &UtilityParams) {
    let rect = ui.max_rect();
    ui.painter().rect_filled(rect, 6.0, PANEL);

    // The four knobs across the top.
    let knob_row = Rect::from_min_size(rect.min + Vec2::new(0.0, 8.0), Vec2::new(rect.width(), 52.0));
    let cell = knob_row.width() / 4.0;
    let bass_active = params.bass_mono.value();
    // Each knob's arc lights from its neutral value: 0 dB, centre, 100% and the bottom.
    let knobs: [(&FloatParam, &str, f32, bool); 4] = [
        (&params.gain, "GAIN", 0.0, true),
        (&params.pan, "PAN", 0.0, true),
        (&params.width, "WIDTH", 1.0, !params.mono.value()),
        (&params.bass_mono_freq, "BASS MONO", crate::utility::BASS_MONO_MIN_HZ, bass_active),
    ];
    for (i, (param, label, neutral, active)) in knobs.into_iter().enumerate() {
        let area = Rect::from_min_size(
            Pos2::new(knob_row.left() + cell * i as f32 + 10.0, knob_row.top()),
            Vec2::new(cell - 14.0, 48.0),
        );
        knob(ui, setter, param, label, area, neutral, active);
    }

    let below = Rect::from_min_max(
        Pos2::new(rect.left() + 14.0, knob_row.bottom() + 16.0),
        Pos2::new(rect.right() - 14.0, rect.bottom() - 10.0),
    );
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(below));
    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);

    section(&mut ui, "PAN LAW (level at the centre)");
    ui.horizontal(|ui| {
        choices(
            ui,
            setter,
            &params.pan_law,
            &[
                (PanLaw::Balance, "Balance: the centre is untouched, panning turns the other side down"),
                (PanLaw::ConstantPower, "Constant power: the loudness stays the same across the field"),
                (PanLaw::Compromise, "Halfway between constant power and linear"),
                (PanLaw::Linear, "Linear: L + R stays the same"),
            ],
        );
    });
    ui.add_space(6.0);

    section(&mut ui, "CHANNELS");
    ui.horizontal(|ui| {
        choices(
            ui,
            setter,
            &params.channel_mode,
            &[
                (ChannelMode::Stereo, "Both channels as they are"),
                (ChannelMode::Left, "The left channel on both sides"),
                (ChannelMode::Right, "The right channel on both sides"),
                (ChannelMode::Mid, "The mid, (L + R) / 2, on both sides"),
                (ChannelMode::Side, "The side, (L - R) / 2, on both sides"),
            ],
        );
    });
    ui.add_space(6.0);

    section(&mut ui, "PHASE AND ROUTING");
    ui.horizontal(|ui| {
        toggle(ui, setter, &params.invert_left, "Ø L", "Inverts the left channel's polarity", WARN);
        toggle(ui, setter, &params.invert_right, "Ø R", "Inverts the right channel's polarity", WARN);
        toggle(ui, setter, &params.swap, "Swap L/R", "Exchanges the left and right channels", WARN);
        toggle(ui, setter, &params.dc_filter, "DC Filter", "Removes a DC offset (5 Hz high pass)", ACCENT);
    });
    ui.add_space(6.0);

    section(&mut ui, "MONO");
    ui.horizontal(|ui| {
        toggle(ui, setter, &params.mono, "Mono", "Sums the output to mono", WARN);
        toggle(
            ui,
            setter,
            &params.bass_mono,
            "Bass Mono",
            "Makes everything below the Bass Mono frequency mono",
            ACCENT,
        );
    });
}

/// A knob with its name and value beside it. Drag up and down to turn it (hold Shift for fine
/// steps), double-click to reset it.
fn knob(
    ui: &mut egui::Ui,
    setter: &ParamSetter,
    param: &FloatParam,
    label: &str,
    area: Rect,
    neutral: f32,
    active: bool,
) {
    let knob_rect = Rect::from_min_size(area.min, Vec2::splat(area.height()));
    let id = ui.scope_id().with(label);
    let response = ui.interact(knob_rect, id, Sense::click_and_drag());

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
    let center = knob_rect.center();
    let radius = knob_rect.width() / 2.0 - 3.0;
    let (start, sweep) = (0.75 * PI, 1.5 * PI);
    let arc = |from: f32, to: f32| -> Vec<Pos2> {
        (0..=32)
            .map(|i| {
                let a = start + sweep * (from + (to - from) * i as f32 / 32.0);
                center + Vec2::angled(a) * radius
            })
            .collect()
    };
    let value = param.unmodulated_normalized_value();
    let origin = param.preview_normalized(neutral);
    let color = if active { ACCENT } else { ACCENT.gamma_multiply(0.35) };
    painter.add(Shape::line(arc(0.0, 1.0), Stroke::new(4.0_f32, GRID)));
    painter.add(Shape::line(arc(origin.min(value), origin.max(value)), Stroke::new(4.0_f32, color)));
    let hovered = response.hovered() || response.dragged();
    painter.circle_filled(center, radius - 6.0, Color32::from_gray(if hovered { 70 } else { 55 }));
    let angle = start + sweep * value;
    painter.line_segment(
        [center + Vec2::angled(angle) * (radius - 16.0), center + Vec2::angled(angle) * (radius - 7.0)],
        Stroke::new(3.0_f32, Color32::WHITE),
    );

    let text_x = knob_rect.right() + 8.0;
    painter.text(
        Pos2::new(text_x, area.center().y - 2.0),
        Align2::LEFT_BOTTOM,
        label,
        FontId::proportional(13.0),
        if active { Color32::from_gray(225) } else { LABEL },
    );
    painter.text(
        Pos2::new(text_x, area.center().y + 2.0),
        Align2::LEFT_TOP,
        param.to_string(),
        FontId::proportional(13.0),
        LABEL,
    );
}

/// The output's peak meter for L and R, with the highest level so far below each bar.
fn meter(ui: &mut egui::Ui, rect: Rect, state: &mut State) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, PANEL);
    let inner = rect.shrink(10.0);
    painter.text(
        Pos2::new(inner.center().x, inner.top()),
        Align2::CENTER_TOP,
        "Output",
        FontId::proportional(14.0),
        TEXT,
    );
    let top = inner.top() + 40.0;
    let bottom = inner.bottom() - 28.0;
    let y_for = |db: f32| top + (db / METER_FLOOR_DB).clamp(0.0, 1.0) * (bottom - top);

    let scale_x = inner.left() + 22.0;
    for db in (0..=60).step_by(12) {
        let text = if db == 0 { "0".to_owned() } else { format!("-{db}") };
        painter.text(
            Pos2::new(scale_x, y_for(-(db as f32))),
            Align2::RIGHT_CENTER,
            text,
            FontId::proportional(11.0),
            LABEL,
        );
    }

    let gap = 6.0;
    let bar_width = ((inner.right() - scale_x - 6.0) - gap) / 2.0;
    let mut x = scale_x + 6.0;
    for side in 0..2 {
        let bar = Rect::from_min_max(Pos2::new(x, top), Pos2::new(x + bar_width, bottom));
        painter.text(
            Pos2::new(bar.center().x, top - 4.0),
            Align2::CENTER_BOTTOM,
            ["L", "R"][side],
            FontId::proportional(12.0),
            LABEL,
        );
        painter.rect_filled(bar, 2.0, GRAPH);
        let db = state.meters_db[side];
        let color = if db > -0.1 { CLIP } else { METER };
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(bar.left(), y_for(db)), bar.max),
            2.0,
            color.gamma_multiply(0.9),
        );

        let max = state.max_db[side];
        if max.is_finite() {
            let y = y_for(max.min(0.0));
            painter.line_segment(
                [Pos2::new(bar.left(), y), Pos2::new(bar.right(), y)],
                Stroke::new(1.5_f32, if max > -0.1 { CLIP } else { TEXT }),
            );
        }
        let max_rect = Rect::from_center_size(
            Pos2::new(bar.center().x, inner.bottom() - 8.0),
            Vec2::new(bar_width + gap, 18.0),
        );
        let response = ui.interact(max_rect, ui.scope_id().with(("max", side)), Sense::click());
        painter.text(
            max_rect.center(),
            Align2::CENTER_CENTER,
            if max.is_finite() { format!("{max:.1}") } else { "-inf".to_owned() },
            FontId::monospace(11.0),
            if max > -0.1 { CLIP } else { TEXT },
        );
        if response.on_hover_text("Highest level so far. Click to reset.").clicked() {
            state.max_db[side] = f32::NEG_INFINITY;
        }
        x += bar_width + gap;
    }
}
