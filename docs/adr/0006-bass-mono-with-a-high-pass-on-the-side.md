---
status: accepted (built)
---

# Bass Mono is a Linkwitz-Riley high pass on the side

Bass Mono makes everything below its frequency (20 to 500 Hz, 120 Hz by default) mono. It runs the side through two second-order Butterworth high passes in a row, a 24 dB/octave Linkwitz-Riley high pass, and uses that as the side. The mid isn't filtered at all, so the mono sum and the low end's level are untouched; only the stereo content of the lows goes.

## Considered Options

- **A full crossover, splitting the signal into lows and highs and summing the lows to mono:** the same result for the side, but it filters the mid too, so the phase of the whole low end moves.
- **Subtracting a low pass from the side:** `side - LP(side)` only falls at 6 dB/octave below the cutoff for a second-order low pass, so too much low side stays.

## Consequences

- The side above the crossover goes through the high pass's phase shift. Only the side is affected, never the mono sum.
- At the crossover the side is 6 dB down, as with any Linkwitz-Riley filter. `bass_mono_removes_the_side_below_the_crossover_only` checks 30 Hz, the crossover and 3 kHz, and `bass_mono_leaves_the_mid_alone` checks the mid.
- Switching Bass Mono on or off crossfades between the filtered and the plain side ([ADR 0004](0004-every-parameter-glides.md)). The filters always run, so switching on never starts them cold.
