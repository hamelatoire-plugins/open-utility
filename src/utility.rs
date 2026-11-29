//! The utility's processing, apart from the plugin wrapper so the tests can drive it directly.
//!
//! The signal goes through these stages, in this order:
//!
//! 1. the DC filter (a one-pole high pass at `DC_CUTOFF_HZ`),
//! 2. the channel matrix: phase inversion, L/R swap and the channel mode,
//! 3. the width stage: mid/side, the side scaled by the width (or removed by mono), and with bass
//!    mono, the side's lows removed below the crossover,
//! 4. the output gains: gain, pan with its law, and mute.
//!
//! Every switch and knob reaches the audio as a coefficient that glides to its new value over
//! `SMOOTHING_MS` (ADR 0004), so nothing clicks, including the switches.

use nice_plug::prelude::Enum;
use std::f32::consts::{FRAC_PI_4, PI, SQRT_2};

/// The gain knob's range, in dB. Below `GAIN_MIN_DB` the knob reads -inf and the gain is 0.
pub const GAIN_MIN_DB: f32 = -36.0;
pub const GAIN_MAX_DB: f32 = 36.0;
/// The knob's bottom: the last stretch below `GAIN_MIN_DB` is silence.
pub const GAIN_KNOB_BOTTOM_DB: f32 = -37.0;
/// The DC filter's cutoff, in hertz.
pub const DC_CUTOFF_HZ: f32 = 5.0;
/// How long the coefficients take to reach about 63% of a change, in milliseconds.
pub const SMOOTHING_MS: f32 = 8.0;
/// The bass mono crossover's range, in hertz.
pub const BASS_MONO_MIN_HZ: f32 = 20.0;
pub const BASS_MONO_MAX_HZ: f32 = 500.0;

/// A gain knob's dB value as a gain: 0 below `GAIN_MIN_DB`.
pub fn db_to_gain(db: f32) -> f32 {
    if db < GAIN_MIN_DB {
        0.0
    } else {
        10f32.powf(db / 20.0)
    }
}

/// How a pan position sets the levels of L and R. The name is the level at the centre, relative
/// to a hard pan.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanLaw {
    /// Balance: the centre is untouched, and panning only turns the other side down.
    #[id = "0db"]
    #[name = "0 dB"]
    Balance,
    /// Constant power: L² + R² stays the same.
    #[id = "-3db"]
    #[name = "-3 dB"]
    ConstantPower,
    /// Halfway between constant power and linear.
    #[id = "-4.5db"]
    #[name = "-4.5 dB"]
    Compromise,
    /// Linear: L + R stays the same.
    #[id = "-6db"]
    #[name = "-6 dB"]
    Linear,
}

impl PanLaw {
    /// The gains of L and R for a pan from -1 (left) to 1 (right).
    pub fn gains(self, pan: f32) -> (f32, f32) {
        let pan = pan.clamp(-1.0, 1.0);
        let linear = ((1.0 - pan) / 2.0, (1.0 + pan) / 2.0);
        let angle = (pan + 1.0) * FRAC_PI_4;
        let power = (angle.cos(), angle.sin());
        match self {
            PanLaw::Balance => ((1.0 - pan).min(1.0), (1.0 + pan).min(1.0)),
            PanLaw::ConstantPower => power,
            PanLaw::Compromise => ((power.0 * linear.0).sqrt(), (power.1 * linear.1).sqrt()),
            PanLaw::Linear => linear,
        }
    }
}

/// Which part of the input goes on to the width stage.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelMode {
    #[id = "stereo"]
    #[name = "Stereo"]
    Stereo,
    /// The left channel on both sides.
    #[id = "left"]
    #[name = "Left"]
    Left,
    #[id = "right"]
    #[name = "Right"]
    Right,
    /// The mid, (L + R) / 2, on both sides.
    #[id = "mid"]
    #[name = "Mid"]
    Mid,
    /// The side, (L - R) / 2, on both sides.
    #[id = "side"]
    #[name = "Side"]
    Side,
}

/// What the plugin's parameters ask for, as plain values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub gain_db: f32,
    /// From -1 (left) to 1 (right).
    pub pan: f32,
    pub pan_law: PanLaw,
    /// From 0 (mono) through 1 (unchanged) to 2.
    pub width: f32,
    pub invert_left: bool,
    pub invert_right: bool,
    pub mono: bool,
    pub bass_mono: bool,
    pub bass_mono_hz: f32,
    pub swap: bool,
    pub mode: ChannelMode,
    pub dc_filter: bool,
    pub mute: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            gain_db: 0.0,
            pan: 0.0,
            pan_law: PanLaw::Balance,
            width: 1.0,
            invert_left: false,
            invert_right: false,
            mono: false,
            bass_mono: false,
            bass_mono_hz: 120.0,
            swap: false,
            mode: ChannelMode::Stereo,
            dc_filter: false,
            mute: false,
        }
    }
}

/// A 2×2 matrix applied to (L, R): `[[ll, lr], [rl, rr]]`, so `out_l = ll * l + lr * r`.
type Matrix = [[f32; 2]; 2];

/// The channel stage's matrix: polarity first, then the swap, then the channel mode.
pub fn channel_matrix(s: &Settings) -> Matrix {
    let pol_l = if s.invert_left { -1.0 } else { 1.0 };
    let pol_r = if s.invert_right { -1.0 } else { 1.0 };
    // After the swap, the left output takes the (inverted) right input and vice versa.
    let (a, b): ([f32; 2], [f32; 2]) = if s.swap {
        ([0.0, pol_r], [pol_l, 0.0])
    } else {
        ([pol_l, 0.0], [0.0, pol_r])
    };
    let row = |left: f32, right: f32| [left * a[0] + right * b[0], left * a[1] + right * b[1]];
    let both = |r: [f32; 2]| [r, r];
    match s.mode {
        ChannelMode::Stereo => [a, b],
        ChannelMode::Left => both(a),
        ChannelMode::Right => both(b),
        ChannelMode::Mid => both(row(0.5, 0.5)),
        ChannelMode::Side => both(row(0.5, -0.5)),
    }
}

/// The width stage's scale for the side: 0 for mono.
pub fn side_scale(s: &Settings) -> f32 {
    if s.mono {
        0.0
    } else {
        s.width.clamp(0.0, 2.0)
    }
}

/// The gains of L and R at the output: gain, pan and mute.
pub fn output_gains(s: &Settings) -> (f32, f32) {
    if s.mute {
        return (0.0, 0.0);
    }
    let gain = db_to_gain(s.gain_db);
    let (l, r) = s.pan_law.gains(s.pan);
    (gain * l, gain * r)
}

/// A one-pole glide towards a target.
///
/// It keeps the distance to the target apart from the target, so the distance keeps shrinking
/// instead of stalling once a step is smaller than the value's rounding.
#[derive(Debug, Clone, Copy)]
struct Glide {
    target: f32,
    offset: f32,
}

impl Glide {
    fn new(value: f32) -> Self {
        Self { target: value, offset: 0.0 }
    }

    fn set(&mut self, target: f32) {
        self.offset += self.target - target;
        self.target = target;
    }

    fn next(&mut self, keep: f32) -> f32 {
        self.offset *= keep;
        // Land exactly, so the result settles to the bit (a mute is silent, 0 dB exact).
        if self.offset.abs() < 1e-9 {
            self.offset = 0.0;
        }
        self.target + self.offset
    }

    fn jump(&mut self) {
        self.offset = 0.0;
    }
}

/// A second-order Butterworth high pass, as a transposed direct form II biquad.
#[derive(Debug, Clone, Copy, Default)]
pub struct HighPass {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl HighPass {
    pub fn set(&mut self, sample_rate: f32, cutoff: f32) {
        let w = 2.0 * PI * (cutoff / sample_rate).min(0.49);
        let (sin, cos) = w.sin_cos();
        let alpha = sin / SQRT_2; // Q = 1/√2
        let a0 = 1.0 + alpha;
        self.b0 = (1.0 + cos) / 2.0 / a0;
        self.b1 = -(1.0 + cos) / a0;
        self.b2 = self.b0;
        self.a1 = -2.0 * cos / a0;
        self.a2 = (1.0 - alpha) / a0;
    }

    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    pub fn tick(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

/// The whole chain for one stereo pair.
pub struct Utility {
    sample_rate: f32,
    keep: f32,
    /// The DC filter's pole, and its previous input and output per channel.
    dc_pole: f32,
    dc_state: [(f32, f32); 2],
    dc_mix: Glide,
    matrix: [[Glide; 2]; 2],
    side: Glide,
    bass_mono: Glide,
    /// Two Butterworth high passes in a row: a 24 dB/octave Linkwitz-Riley high pass on the side.
    bass_filters: [HighPass; 2],
    bass_hz: f32,
    gains: [Glide; 2],
}

impl Utility {
    pub fn new(sample_rate: f32, settings: &Settings) -> Self {
        let mut utility = Self {
            sample_rate,
            keep: (-1000.0 / (SMOOTHING_MS * sample_rate)).exp(),
            dc_pole: (-2.0 * PI * DC_CUTOFF_HZ / sample_rate).exp(),
            dc_state: [(0.0, 0.0); 2],
            dc_mix: Glide::new(0.0),
            matrix: [[Glide::new(0.0); 2]; 2],
            side: Glide::new(1.0),
            bass_mono: Glide::new(0.0),
            bass_filters: [HighPass::default(); 2],
            bass_hz: 0.0,
            gains: [Glide::new(1.0); 2],
        };
        utility.set(settings);
        utility.settle();
        utility
    }

    /// Takes new settings. The audio glides to them over the next few milliseconds.
    pub fn set(&mut self, s: &Settings) {
        self.dc_mix.set(if s.dc_filter { 1.0 } else { 0.0 });
        let matrix = channel_matrix(s);
        for (row, targets) in self.matrix.iter_mut().zip(matrix) {
            for (glide, target) in row.iter_mut().zip(targets) {
                glide.set(target);
            }
        }
        self.side.set(side_scale(s));
        self.bass_mono.set(if s.bass_mono { 1.0 } else { 0.0 });
        let hz = s.bass_mono_hz.clamp(BASS_MONO_MIN_HZ, BASS_MONO_MAX_HZ);
        if hz != self.bass_hz {
            self.bass_hz = hz;
            for filter in &mut self.bass_filters {
                filter.set(self.sample_rate, hz);
            }
        }
        let (l, r) = output_gains(s);
        self.gains[0].set(l);
        self.gains[1].set(r);
    }

    /// Jumps every coefficient to its target, for a fresh start.
    pub fn settle(&mut self) {
        self.dc_mix.jump();
        self.matrix.iter_mut().flatten().for_each(Glide::jump);
        self.side.jump();
        self.bass_mono.jump();
        self.gains.iter_mut().for_each(Glide::jump);
    }

    /// Clears the filters' memory.
    pub fn reset(&mut self) {
        self.dc_state = [(0.0, 0.0); 2];
        self.bass_filters.iter_mut().for_each(HighPass::reset);
        self.settle();
    }

    pub fn process(&mut self, left: f32, right: f32) -> (f32, f32) {
        let keep = self.keep;

        // 1. DC filter. It always runs, so switching it on doesn't start from a cold state.
        let dc_mix = self.dc_mix.next(keep);
        let mut input = [left, right];
        for (x, (x1, y1)) in input.iter_mut().zip(self.dc_state.iter_mut()) {
            let y = *x - *x1 + self.dc_pole * *y1;
            *x1 = *x;
            *y1 = y;
            *x += (y - *x) * dc_mix;
        }

        // 2. Polarity, swap and channel mode.
        let mut next = |row: usize| {
            let [a, b] = &mut self.matrix[row];
            a.next(keep) * input[0] + b.next(keep) * input[1]
        };
        let (l, r) = (next(0), next(1));

        // 3. Width, mono and bass mono, on the side.
        let mid = (l + r) / 2.0;
        let side = (l - r) / 2.0;
        let lows_cut = self.bass_filters[0].tick(side);
        let highs = self.bass_filters[1].tick(lows_cut);
        let bass_mono = self.bass_mono.next(keep);
        let side = (side + (highs - side) * bass_mono) * self.side.next(keep);
        let (l, r) = (mid + side, mid - side);

        // 4. Gain, pan and mute.
        (l * self.gains[0].next(keep), r * self.gains[1].next(keep))
    }
}

/// The output's peak per channel, for the editor's meter.
#[derive(Debug, Default)]
pub struct PeakMeter {
    peaks: [f32; 2],
}

impl PeakMeter {
    pub fn push(&mut self, left: f32, right: f32) {
        self.peaks[0] = self.peaks[0].max(left.abs());
        self.peaks[1] = self.peaks[1].max(right.abs());
    }

    /// The peaks of L and R since the last call, as gains, and starts over.
    pub fn take_peaks(&mut self) -> [f32; 2] {
        std::mem::take(&mut self.peaks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    fn close(a: f32, b: f32, tolerance: f32) -> bool {
        (a - b).abs() <= tolerance
    }

    fn db(gain: f32) -> f32 {
        20.0 * gain.log10()
    }

    /// A utility already settled on `settings`, with its filters warmed on silence.
    fn settled(settings: Settings) -> Utility {
        Utility::new(RATE, &settings)
    }

    fn run(u: &mut Utility, l: f32, r: f32) -> (f32, f32) {
        u.process(l, r)
    }

    /// Panics unless `got` is within a rounding error of `want`.
    fn assert_pair(got: (f32, f32), want: (f32, f32)) {
        assert!(close(got.0, want.0, 1e-6) && close(got.1, want.1, 1e-6), "{got:?} != {want:?}");
    }

    #[test]
    fn gain_follows_decibels() {
        assert!(close(db_to_gain(0.0), 1.0, 1e-6));
        assert!(close(db_to_gain(6.0), 1.995, 1e-3));
        assert!(close(db_to_gain(-6.0), 0.501, 1e-3));
        assert!(close(db(db_to_gain(36.0)), 36.0, 1e-3));
        assert!(close(db(db_to_gain(-36.0)), -36.0, 1e-3));
        assert_eq!(db_to_gain(-36.5), 0.0);
        assert_eq!(db_to_gain(GAIN_KNOB_BOTTOM_DB), 0.0);
    }

    #[test]
    fn gain_scales_both_channels() {
        let mut u = settled(Settings { gain_db: 12.0, ..Default::default() });
        let (l, r) = run(&mut u, 0.1, -0.05);
        let g = db_to_gain(12.0);
        assert!(close(l, 0.1 * g, 1e-6) && close(r, -0.05 * g, 1e-6));
    }

    #[test]
    fn defaults_pass_the_signal_through_unchanged() {
        let mut u = settled(Settings::default());
        for i in 0..1000 {
            let l = (i as f32 * 0.01).sin();
            let r = (i as f32 * 0.023).cos() * 0.5;
            let (ol, or) = run(&mut u, l, r);
            assert!(close(ol, l, 1e-6) && close(or, r, 1e-6), "sample {i}");
        }
    }

    #[test]
    fn every_pan_law_has_its_level_at_the_centre() {
        for (law, centre_db) in [
            (PanLaw::Balance, 0.0),
            (PanLaw::ConstantPower, -3.01),
            (PanLaw::Compromise, -4.51),
            (PanLaw::Linear, -6.02),
        ] {
            let (l, r) = law.gains(0.0);
            assert!(close(l, r, 1e-6), "{law:?} isn't symmetric");
            assert!(close(db(l), centre_db, 0.01), "{law:?}: {} dB", db(l));
        }
    }

    #[test]
    fn every_pan_law_is_full_on_one_side_and_silent_on_the_other_when_hard_panned() {
        for law in [PanLaw::Balance, PanLaw::ConstantPower, PanLaw::Compromise, PanLaw::Linear] {
            let (l, r) = law.gains(-1.0);
            assert!(close(l, 1.0, 1e-6) && close(r, 0.0, 1e-6), "{law:?} hard left: {l} {r}");
            let (l, r) = law.gains(1.0);
            assert!(close(l, 0.0, 1e-6) && close(r, 1.0, 1e-6), "{law:?} hard right: {l} {r}");
        }
    }

    #[test]
    fn constant_power_keeps_the_power_and_linear_keeps_the_sum() {
        for i in 0..=20 {
            let pan = i as f32 / 10.0 - 1.0;
            let (l, r) = PanLaw::ConstantPower.gains(pan);
            assert!(close(l * l + r * r, 1.0, 1e-5));
            let (l, r) = PanLaw::Linear.gains(pan);
            assert!(close(l + r, 1.0, 1e-6));
            let (l, r) = PanLaw::Balance.gains(pan);
            assert!(l.max(r) == 1.0);
        }
    }

    #[test]
    fn panning_moves_the_signal_monotonically() {
        for law in [PanLaw::Balance, PanLaw::ConstantPower, PanLaw::Compromise, PanLaw::Linear] {
            let mut last = law.gains(-1.0);
            for i in 1..=20 {
                let now = law.gains(i as f32 / 10.0 - 1.0);
                assert!(now.0 <= last.0 + 1e-6 && now.1 >= last.1 - 1e-6, "{law:?}");
                last = now;
            }
        }
    }

    #[test]
    fn phase_invert_flips_only_its_channel() {
        let mut u = settled(Settings { invert_left: true, ..Default::default() });
        assert_pair(run(&mut u, 0.3, 0.2), (-0.3, 0.2));
        let mut u = settled(Settings { invert_right: true, ..Default::default() });
        assert_pair(run(&mut u, 0.3, 0.2), (0.3, -0.2));
        let mut u = settled(Settings { invert_left: true, invert_right: true, ..Default::default() });
        assert_pair(run(&mut u, 0.3, 0.2), (-0.3, -0.2));
    }

    #[test]
    fn swap_exchanges_the_channels_with_their_polarity() {
        let mut u = settled(Settings { swap: true, ..Default::default() });
        assert_pair(run(&mut u, 0.3, 0.2), (0.2, 0.3));
        // The inversion belongs to the input channel, so it travels with it.
        let mut u = settled(Settings { swap: true, invert_left: true, ..Default::default() });
        assert_pair(run(&mut u, 0.3, 0.2), (0.2, -0.3));
    }

    #[test]
    fn mono_plays_the_mid_on_both_sides() {
        let mut u = settled(Settings { mono: true, width: 1.7, ..Default::default() });
        let (l, r) = run(&mut u, 0.4, -0.2);
        assert!(close(l, 0.1, 1e-6) && close(r, 0.1, 1e-6), "{l} {r}");
    }

    #[test]
    fn channel_modes_pick_their_part() {
        let cases = [
            (ChannelMode::Stereo, (0.4, -0.2)),
            (ChannelMode::Left, (0.4, 0.4)),
            (ChannelMode::Right, (-0.2, -0.2)),
            (ChannelMode::Mid, (0.1, 0.1)),
            (ChannelMode::Side, (0.3, 0.3)),
        ];
        for (mode, (el, er)) in cases {
            let mut u = settled(Settings { mode, ..Default::default() });
            let (l, r) = run(&mut u, 0.4, -0.2);
            assert!(close(l, el, 1e-6) && close(r, er, 1e-6), "{mode:?}: {l} {r}");
        }
    }

    #[test]
    fn width_scales_the_side_and_keeps_the_mid() {
        for width in [0.0, 0.5, 1.0, 1.5, 2.0] {
            let mut u = settled(Settings { width, ..Default::default() });
            let (l, r) = run(&mut u, 0.4, -0.2);
            assert!(close((l + r) / 2.0, 0.1, 1e-6));
            assert!(close((l - r) / 2.0, 0.3 * width, 1e-6), "width {width}");
        }
    }

    /// The RMS of a sine at `hz` on the side, after the utility settles on it.
    fn side_rms(settings: Settings, hz: f32) -> f32 {
        let mut u = settled(settings);
        let mut sum = 0.0;
        let n = RATE as usize;
        for i in 0..2 * n {
            let x = (2.0 * PI * hz * i as f32 / RATE).sin();
            let (l, r) = u.process(x, -x);
            if i >= n {
                sum += ((l - r) / 2.0).powi(2);
            }
        }
        (sum / n as f32).sqrt()
    }

    #[test]
    fn bass_mono_removes_the_side_below_the_crossover_only() {
        let s = Settings { bass_mono: true, bass_mono_hz: 150.0, ..Default::default() };
        let full = 1.0 / SQRT_2;
        assert!(side_rms(s, 30.0) < full * 0.05, "lows kept: {}", side_rms(s, 30.0));
        assert!(close(side_rms(s, 3000.0), full, full * 0.01), "highs lost: {}", side_rms(s, 3000.0));
        // At the crossover, a Linkwitz-Riley high pass is 6 dB down.
        assert!(close(db(side_rms(s, 150.0) / full), -6.0, 0.3));
        // Off, the lows stay.
        let off = Settings { bass_mono_hz: 150.0, ..Default::default() };
        assert!(close(side_rms(off, 30.0), full, full * 0.01));
    }

    #[test]
    fn bass_mono_leaves_the_mid_alone() {
        let mut u = settled(Settings { bass_mono: true, bass_mono_hz: 200.0, ..Default::default() });
        for i in 0..2000 {
            let x = (2.0 * PI * 50.0 * i as f32 / RATE).sin();
            let (l, r) = u.process(x, x);
            assert!(close(l, x, 1e-5) && close(r, x, 1e-5));
        }
    }

    #[test]
    fn the_dc_filter_removes_an_offset() {
        let mut u = settled(Settings { dc_filter: true, ..Default::default() });
        let mut last = (1.0, 1.0);
        for _ in 0..RATE as usize {
            last = u.process(0.5, -0.25);
        }
        assert!(last.0.abs() < 1e-3 && last.1.abs() < 1e-3, "{last:?}");
        // Off, the offset stays.
        let mut u = settled(Settings::default());
        assert_eq!(u.process(0.5, -0.25), (0.5, -0.25));
    }

    #[test]
    fn mute_silences_the_output() {
        let mut u = settled(Settings { mute: true, gain_db: 20.0, ..Default::default() });
        assert_eq!(run(&mut u, 0.9, -0.9), (0.0, 0.0));
        let mut u = settled(Settings { gain_db: -40.0, ..Default::default() });
        assert_eq!(run(&mut u, 0.9, -0.9), (0.0, 0.0));
    }

    /// Changes `from` to `to` mid-stream on a full-scale DC input and returns the largest jump
    /// from one output sample to the next, and the output once it settles.
    fn largest_step(from: Settings, to: Settings) -> (f32, (f32, f32)) {
        let mut u = settled(from);
        let (mut last, _) = u.process(1.0, 0.5);
        u.set(&to);
        let mut largest: f32 = 0.0;
        let mut out = (0.0, 0.0);
        for _ in 0..(RATE * 0.2) as usize {
            out = u.process(1.0, 0.5);
            largest = largest.max((out.0 - last).abs());
            last = out.0;
        }
        (largest, out)
    }

    #[test]
    fn every_switch_glides_instead_of_jumping() {
        let base = Settings::default();
        let changes = [
            Settings { mute: true, ..base },
            Settings { invert_left: true, ..base },
            Settings { swap: true, ..base },
            Settings { mono: true, ..base },
            Settings { mode: ChannelMode::Side, ..base },
            Settings { mode: ChannelMode::Right, ..base },
            Settings { pan_law: PanLaw::Linear, pan: 0.0, ..base },
            Settings { pan: 1.0, ..base },
            Settings { gain_db: -40.0, ..base },
            Settings { gain_db: 36.0, ..base },
            Settings { width: 0.0, ..base },
            Settings { dc_filter: true, ..base },
        ];
        for to in changes {
            let (step, _) = largest_step(base, to);
            // A jump would be up to 1.5 or more in one sample. A glide over 8 ms moves at most
            // a few hundredths, even for +36 dB (a 63× change).
            let limit = if to.gain_db > 0.0 { 0.5 } else { 0.01 };
            assert!(step < limit, "{to:?}: step {step}");
        }
    }

    #[test]
    fn a_glide_reaches_its_target() {
        let (_, out) = largest_step(Settings::default(), Settings { swap: true, ..Default::default() });
        assert_pair(out, (0.5, 1.0));
        let (_, out) = largest_step(Settings::default(), Settings { mute: true, ..Default::default() });
        assert_eq!(out, (0.0, 0.0));
    }

    #[test]
    fn the_peak_meter_keeps_the_highest_magnitude_until_taken() {
        let mut meter = PeakMeter::default();
        meter.push(0.2, -0.7);
        meter.push(-0.5, 0.1);
        assert_eq!(meter.take_peaks(), [0.5, 0.7]);
        assert_eq!(meter.take_peaks(), [0.0, 0.0]);
    }
}
