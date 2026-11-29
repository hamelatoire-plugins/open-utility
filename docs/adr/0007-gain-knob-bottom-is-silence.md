---
status: accepted (built)
---

# The gain knob ends in -inf below -36 dB

The gain goes from -36 dB to +36 dB in 0.1 dB steps, and like a stock utility's gain it also reaches silence. The parameter's range is -37 dB to +36 dB, and anything below -36 dB is silence and reads `-inf dB` (`db_to_gain`, `gain_to_string`). Typing `-inf` sets it there.

## Considered Options

- **A gain parameter in linear gain, from 0 to +36 dB:** reaches silence naturally, but the knob spends most of its travel near the top and a long stretch on levels no one uses.
- **Only the mute:** there is one, but automating a fade to silence needs the gain itself to get there.

## Consequences

- The bottom 1.4% of the knob's travel is silence, and the host shows values in that stretch as `-inf dB`.
- The output gains glide, so a fade to `-inf` is smooth ([ADR 0004](0004-every-parameter-glides.md)).
