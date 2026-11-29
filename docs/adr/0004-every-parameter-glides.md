---
status: accepted (built)
---

# Every parameter, switches included, glides instead of jumping

A utility sits on every kind of track and gets automated a lot, so no change may click: not a gain move, not a pan law change, not the phase, swap, mono or mute switches. Every stage is written as coefficients (the four of the channel matrix, the side's scale, the bass mono and DC filter mixes, and the two output gains), and each coefficient glides to its new value with a one-pole of 8 ms (`SMOOTHING_MS`). The plugin reads the parameters every 16 samples (`UPDATE_SAMPLES`) and hands them to `Utility::set`, which only moves the targets.

So inverting a channel ramps it through silence in a few milliseconds, swapping L and R crossfades them, and a mute fades out. Only the bass mono frequency also uses nice-plug's smoother, because it changes filter coefficients rather than a gain.

`Glide` keeps its distance to the target apart from the target. A plain `value += (target - value) * k` stalls in `f32` once a step is smaller than the value's rounding, a few hundred-thousandths away from the target; keeping the distance separate lets it shrink to zero, so a glide settles exactly (a mute is bit-silent and 0 dB is bit-transparent).

## Considered Options

- **nice-plug's per-parameter smoothers only:** they smooth floats, but a switch or an enum (pan law, channel mode, swap) would still jump.
- **A crossfade between the old and the new settings' outputs:** correct for anything, but it runs the chain twice during every change, for nothing a coefficient glide can't do.

## Consequences

- `every_switch_glides_instead_of_jumping` changes each setting on a full-scale input and fails if any output sample jumps; `a_glide_reaches_its_target` checks that the glide lands exactly. New parameters must go through a `Glide` too.
- A change takes about 40 ms to settle completely, which also limits how fast automation can chop the signal. That's the point.
