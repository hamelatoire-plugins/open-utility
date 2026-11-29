---
status: accepted (built)
---

# Pan is a balance, with a selectable pan law

The pan gives one gain to each channel of the stereo signal: L's gain falls as the pan moves right, and R's as it moves left. It doesn't fold a stereo signal to mono before placing it; Mono or the channel modes do that, before the pan.

The pan law is the level of each channel at the centre, relative to a hard pan, which is 0 dB on the side panned to and silence on the other (`PanLaw::gains`):

| Law | Centre | Curve |
| --- | --- | --- |
| 0 dB (default) | 0 dB | Balance: only the far side is turned down, linearly. |
| -3 dB | -3 dB | Constant power: `cos` and `sin`, so L² + R² stays 1. |
| -4.5 dB | -4.5 dB | The geometric mean of the -3 dB and -6 dB curves. |
| -6 dB | -6 dB | Linear: L + R stays 1. |

The default is 0 dB, so dropping the plugin on a track with the pan at the centre changes nothing, which a utility must guarantee. The other laws are there to match the mixer of whichever DAW the user comes from.

## Consequences

- Changing the law with the pan at the centre changes the level (except at 0 dB). The output gains glide, so it doesn't click ([ADR 0004](0004-every-parameter-glides.md)).
- The tests check each law's level at the centre, the hard pans, constant power and constant sum, and that every law moves monotonically.
