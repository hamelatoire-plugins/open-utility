---
status: accepted (built)
---

# The stages run in a fixed order

`Utility::process` in `src/utility.rs` runs four stages, always in this order:

1. **DC filter:** a one-pole high pass at 5 Hz on each channel.
2. **Channel matrix:** polarity (Ø L, Ø R), then the L/R swap, then the channel mode (stereo, left, right, mid or side on both outputs). These are all linear, so `channel_matrix` folds them into one 2×2 matrix.
3. **Width:** the signal is split into mid and side, and the side is scaled by the width, or removed by Mono. With Bass Mono, the side's lows are removed below the crossover ([ADR 0006](0006-bass-mono-with-a-high-pass-on-the-side.md)).
4. **Output gains:** gain, pan with its law ([ADR 0005](0005-pan-is-a-balance-with-a-selectable-law.md)), and mute, as one gain per channel.

The order is the one a user expects reading the panel from top to bottom, and each choice follows from what the stage is for: the DC offset goes before anything mixes the channels, so it never moves into the side; the inversion belongs to the input channel, so it travels with it when L and R are swapped; the width works on what the channel mode picked, so Left, Mid or Side give mono and the width then has nothing to do; and the pan comes last so it moves the finished image.

## Considered Options

- **A user-chosen order:** flexible, but it puts a routing problem in front of a tool meant to be quick, and the other orders rarely give what anyone wants.
- **Pan before width:** the width would then spread a panned signal back across the field.

## Consequences

- The tests check each stage at its place in the chain (`swap_exchanges_the_channels_with_their_polarity`, `channel_modes_pick_their_part`, `width_scales_the_side_and_keeps_the_mid`). Changing the order changes how saved sessions sound, so treat it like a saved identity.
