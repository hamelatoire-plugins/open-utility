use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::atomic::Ordering;
use std::sync::{Arc, RwLock};

mod editor;
pub mod presets;
pub mod user_presets;
pub mod utility;

use utility::{
    ChannelMode, PanLaw, PeakMeter, Settings, Utility, BASS_MONO_MAX_HZ, BASS_MONO_MIN_HZ,
    GAIN_KNOB_BOTTOM_DB, GAIN_MAX_DB, GAIN_MIN_DB,
};

/// How many samples the settings stay the same before the utility reads the parameters again.
/// The utility glides between them, so this only sets how finely automation is followed.
const UPDATE_SAMPLES: u32 = 16;

/// What the audio thread hands to the editor.
pub struct Shared {
    /// The highest absolute sample of the output's L and R since the editor last took them.
    pub peaks: [AtomicF32; 2],
}

pub struct UtilityPlugin {
    params: Arc<UtilityParams>,
    editor_state: Arc<EguiEditorState>,
    shared: Arc<Shared>,
    /// Created in `activate()`, once the sample rate is known.
    utility: Option<Utility>,
    meter: PeakMeter,
    /// A mono input is played on both sides.
    mono_input: bool,
    countdown: u32,
}

#[derive(Params)]
pub struct UtilityParams {
    /// In dB. Below -36 dB it's silence (-inf).
    #[id = "gain"]
    pub gain: FloatParam,
    /// From -1 (left) to 1 (right).
    #[id = "pan"]
    pub pan: FloatParam,
    #[id = "pan-law"]
    pub pan_law: EnumParam<PanLaw>,
    /// From 0 (mono) to 2 (200%).
    #[id = "width"]
    pub width: FloatParam,
    #[id = "invert-left"]
    pub invert_left: BoolParam,
    #[id = "invert-right"]
    pub invert_right: BoolParam,
    #[id = "mono"]
    pub mono: BoolParam,
    #[id = "bass-mono"]
    pub bass_mono: BoolParam,
    #[id = "bass-mono-freq"]
    pub bass_mono_freq: FloatParam,
    #[id = "swap"]
    pub swap: BoolParam,
    #[id = "channel-mode"]
    pub channel_mode: EnumParam<ChannelMode>,
    #[id = "dc-filter"]
    pub dc_filter: BoolParam,
    #[id = "mute"]
    pub mute: BoolParam,
    /// The user preset last loaded or saved, so the menu still shows it after the editor or
    /// the project is reopened (ADR 0016).
    #[persist = "user-preset"]
    pub user_preset: Arc<RwLock<String>>,
}

fn gain_to_string(db: f32) -> String {
    if db < GAIN_MIN_DB {
        "-inf dB".to_owned()
    } else if db.abs() < 0.05 {
        "0.0 dB".to_owned()
    } else {
        format!("{db:+.1} dB")
    }
}

fn string_to_gain(text: &str) -> Option<f32> {
    let text = text.trim().trim_end_matches("dB").trim();
    if text.eq_ignore_ascii_case("-inf") || text.eq_ignore_ascii_case("inf") {
        return Some(GAIN_KNOB_BOTTOM_DB);
    }
    text.parse::<f32>().ok().map(|db| db.clamp(GAIN_KNOB_BOTTOM_DB, GAIN_MAX_DB))
}

pub fn pan_to_string(pan: f32) -> String {
    let percent = (pan * 100.0).round();
    if percent == 0.0 {
        "C".to_owned()
    } else if percent < 0.0 {
        format!("{:.0}L", -percent)
    } else {
        format!("{percent:.0}R")
    }
}

fn string_to_pan(text: &str) -> Option<f32> {
    let text = text.trim().to_ascii_uppercase();
    if text == "C" || text == "0" {
        return Some(0.0);
    }
    let (number, sign) = if let Some(n) = text.strip_suffix('L') {
        (n, -1.0)
    } else if let Some(n) = text.strip_suffix('R') {
        (n, 1.0)
    } else {
        (text.as_str(), 1.0)
    };
    number.trim().parse::<f32>().ok().map(|p| (sign * p / 100.0).clamp(-1.0, 1.0))
}

impl Default for UtilityParams {
    fn default() -> Self {
        Self {
            gain: FloatParam::new(
                "Gain",
                0.0,
                FloatRange::Linear { min: GAIN_KNOB_BOTTOM_DB, max: GAIN_MAX_DB },
            )
            .with_step_size(0.1)
            .with_value_to_string(Arc::new(gain_to_string))
            .with_string_to_value(Arc::new(string_to_gain)),
            pan: FloatParam::new("Pan", 0.0, FloatRange::Linear { min: -1.0, max: 1.0 })
                .with_step_size(0.01)
                .with_value_to_string(Arc::new(pan_to_string))
                .with_string_to_value(Arc::new(string_to_pan)),
            pan_law: EnumParam::new("Pan Law", PanLaw::Balance),
            width: FloatParam::new("Width", 1.0, FloatRange::Linear { min: 0.0, max: 2.0 })
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            invert_left: BoolParam::new("Invert Left", false),
            invert_right: BoolParam::new("Invert Right", false),
            mono: BoolParam::new("Mono", false),
            bass_mono: BoolParam::new("Bass Mono", false),
            bass_mono_freq: FloatParam::new(
                "Bass Mono Frequency",
                120.0,
                FloatRange::Skewed {
                    min: BASS_MONO_MIN_HZ,
                    max: BASS_MONO_MAX_HZ,
                    factor: FloatRange::skew_factor(-1.0),
                },
            )
            .with_smoother(SmoothingStyle::Logarithmic(30.0))
            .with_value_to_string(formatters::v2s_f32_hz_then_khz(0))
            .with_string_to_value(formatters::s2v_f32_hz_then_khz()),
            swap: BoolParam::new("Swap L/R", false),
            channel_mode: EnumParam::new("Channel Mode", ChannelMode::Stereo),
            dc_filter: BoolParam::new("DC Filter", false),
            mute: BoolParam::new("Mute", false),
            user_preset: Arc::new(RwLock::new(String::new())),
        }
    }
}

impl UtilityParams {
    /// The parameters as the utility takes them, with the bass mono frequency given separately
    /// since it's smoothed sample by sample.
    fn settings(&self, bass_mono_hz: f32) -> Settings {
        Settings {
            gain_db: self.gain.value(),
            pan: self.pan.value(),
            pan_law: self.pan_law.value(),
            width: self.width.value(),
            invert_left: self.invert_left.value(),
            invert_right: self.invert_right.value(),
            mono: self.mono.value(),
            bass_mono: self.bass_mono.value(),
            bass_mono_hz,
            swap: self.swap.value(),
            mode: self.channel_mode.value(),
            dc_filter: self.dc_filter.value(),
            mute: self.mute.value(),
        }
    }
}

impl Default for UtilityPlugin {
    fn default() -> Self {
        Self {
            params: Arc::new(UtilityParams::default()),
            editor_state: editor::default_state(),
            shared: Arc::new(Shared { peaks: Default::default() }),
            utility: None,
            meter: PeakMeter::default(),
            mono_input: false,
            countdown: 0,
        }
    }
}

impl Plugin for UtilityPlugin {
    const NAME: &'static str = "Open Utility";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // Stereo, or a mono track turned stereo.
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
    ];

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
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        let settings = self.params.settings(self.params.bass_mono_freq.value());
        self.utility = Some(Utility::new(buffer_config.sample_rate, &settings));
        self.mono_input = audio_io_layout.main_input_channels.map(NonZeroU32::get) == Some(1);
        self.countdown = 0;
        true
    }

    fn reset(&mut self) {
        if let Some(utility) = self.utility.as_mut() {
            let settings = self.params.settings(self.params.bass_mono_freq.value());
            utility.set(&settings);
            utility.reset();
        }
        self.meter.take_peaks();
        self.countdown = 0;
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let Some(utility) = self.utility.as_mut() else {
            return ProcessStatus::Normal;
        };
        let measure = self.editor_state.is_open();
        let params = &*self.params;

        for mut samples in buffer.iter_samples() {
            let bass_mono_hz = params.bass_mono_freq.smoothed.next();
            if self.countdown == 0 {
                utility.set(&params.settings(bass_mono_hz));
                self.countdown = UPDATE_SAMPLES;
            }
            self.countdown -= 1;

            let Some(l) = samples.get_mut(0).copied() else {
                continue;
            };
            let r = if self.mono_input { l } else { samples.get_mut(1).copied().unwrap_or(l) };
            let (out_l, out_r) = utility.process(l, r);
            if measure {
                self.meter.push(out_l, out_r);
            }
            for (channel, out) in [(0, out_l), (1, out_r)] {
                if let Some(sample) = samples.get_mut(channel) {
                    *sample = out;
                }
            }
        }

        if measure {
            // Raise each shared peak, so the editor never misses one between frames.
            for (shared, peak) in self.shared.peaks.iter().zip(self.meter.take_peaks()) {
                if peak > shared.load(Ordering::Relaxed) {
                    shared.store(peak, Ordering::Relaxed);
                }
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for UtilityPlugin {
    const CLAP_ID: &'static str = "com.hamelatoire.utility";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Gain, pan, width, phase, mono and channel tools for a track");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Mono,
        ClapFeature::Utility,
    ];
}

impl Vst3Plugin for UtilityPlugin {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireUtily";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Tools];
}

nice_export_clap!(UtilityPlugin);
nice_export_vst3!(UtilityPlugin);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::{current, Preset, PRESETS};

    #[test]
    fn gain_text_round_trips() {
        assert_eq!(gain_to_string(0.0), "0.0 dB");
        assert_eq!(gain_to_string(6.0), "+6.0 dB");
        assert_eq!(gain_to_string(-36.0), "-36.0 dB");
        assert_eq!(gain_to_string(GAIN_KNOB_BOTTOM_DB), "-inf dB");
        assert_eq!(string_to_gain("-inf"), Some(GAIN_KNOB_BOTTOM_DB));
        assert_eq!(string_to_gain("+6 dB"), Some(6.0));
        assert_eq!(string_to_gain("99"), Some(GAIN_MAX_DB));
    }

    #[test]
    fn pan_text_round_trips() {
        assert_eq!(pan_to_string(0.0), "C");
        assert_eq!(pan_to_string(-0.5), "50L");
        assert_eq!(pan_to_string(1.0), "100R");
        assert_eq!(string_to_pan("C"), Some(0.0));
        assert_eq!(string_to_pan("50L"), Some(-0.5));
        assert_eq!(string_to_pan("25 r"), Some(0.25));
    }

    /// Sets a parameter the way a host does.
    fn set_plain<P: Param>(param: &P, value: P::Plain) {
        // SAFETY: the parameter outlives the call, and nothing else reads it meanwhile.
        unsafe { param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value)) };
    }

    fn load(params: &UtilityParams, preset: &Preset) {
        for (id, ptr, _) in params.param_map() {
            unsafe {
                if let Some(t) = preset.target(&id, ptr) {
                    ptr._internal_set_normalized_value(t);
                }
            }
        }
    }

    #[test]
    fn presets_name_real_parameters_in_range() {
        let params = UtilityParams::default();
        let map = params.param_map();
        let names: Vec<_> = PRESETS.iter().map(|p| p.name).collect();
        assert_eq!(
            names,
            [
                "Init", "Mono Check", "Mid Only", "Side Only", "Left Only", "Right Only", "Swap L/R",
                "Polarity Flip", "Bass Mono 120 Hz", "Headroom -6 dB", "Wide 150%", "Narrow 50%",
            ]
        );
        for preset in &PRESETS {
            for &(id, plain) in preset.values {
                let (_, ptr, _) = map
                    .iter()
                    .find(|(i, _, _)| i == id)
                    .unwrap_or_else(|| panic!("{}: no parameter {id}", preset.name));
                let back = unsafe { ptr.preview_plain(ptr.preview_normalized(plain)) };
                assert!(
                    (back - plain).abs() <= plain.abs() * 1e-3 + 1e-3,
                    "{}: {id} = {plain} comes back as {back}",
                    preset.name
                );
            }
        }
    }

    #[test]
    fn an_applied_preset_is_recognised_until_a_knob_moves() {
        let params = UtilityParams::default();
        // The defaults are Init.
        assert_eq!(current(&params).map(|p| p.name), Some("Init"));
        for preset in &PRESETS {
            load(&params, preset);
            assert_eq!(current(&params).map(|p| p.name), Some(preset.name));
        }
        // A preset that doesn't name the kept controls leaves them where they are.
        load(&params, &PRESETS[0]);
        set_plain(&params.gain, -3.0);
        set_plain(&params.pan, 0.5);
        load(&params, &PRESETS[1]);
        assert_eq!(params.gain.value(), -3.0);
        assert_eq!(params.pan.value(), 0.5);
        assert_eq!(current(&params).map(|p| p.name), Some("Mono Check"));
        set_plain(&params.width, 0.7);
        assert!(current(&params).is_none());
    }

    #[test]
    fn every_preset_processes_cleanly() {
        for preset in &PRESETS {
            let params = UtilityParams::default();
            load(&params, preset);
            let settings = params.settings(params.bass_mono_freq.value());
            let mut utility = Utility::new(48_000.0, &settings);
            let mut loud = false;
            for i in 0..48_000 {
                let t = i as f32 / 48_000.0;
                let l = (t * 220.0 * std::f32::consts::TAU).sin() * 0.5;
                let r = (t * 330.0 * std::f32::consts::TAU).sin() * 0.5;
                let (out_l, out_r) = utility.process(l, r);
                assert!(out_l.is_finite() && out_r.is_finite(), "{}", preset.name);
                loud |= out_l.abs() > 0.1 || out_r.abs() > 0.1;
            }
            assert!(loud, "{} is silent", preset.name);
        }
    }
}
