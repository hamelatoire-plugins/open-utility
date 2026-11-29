---
status: accepted (built)
---

# The output meter runs on the audio thread, only while the window is open

The peaks of the output's left and right are measured on the audio thread by `PeakMeter`, as the other plugins measure, after every stage including the mute. They reach the editor through atomics at the end of each `process` call, kept as the highest since the editor last took them, so a short peak between two frames is never missed. The editor lets them fall at 24 dB per second and keeps the highest level so far under each bar.

Measuring only matters while someone can see it, so it only happens while the window is open. The processing itself always runs.

The whole chain is real-time safe: nothing is allocated after `activate`, and nice-plug's `assert_process_allocs` fails debug builds that allocate during `process`.

## Consequences

- Nothing added to the per-sample path may allocate, lock or block. Test with a debug build after touching `process` or `utility.rs`.
- There's no input meter: a utility's input is the track's own level, which the host already shows.
