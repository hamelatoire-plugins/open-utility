---
status: accepted (built)
---

# Factory presets are applied by the editor through the host

The editor has a preset menu with twelve factory presets for the jobs a utility is reached for: Init, Mono Check, Mid Only, Side Only, Left Only, Right Only, Swap L/R, Polarity Flip, Bass Mono 120 Hz, Headroom -6 dB, Wide 150% and Narrow 50%. A preset is a list of parameter IDs and plain values in `src/presets.rs`; any parameter it leaves out goes back to its default, so applying a preset always lands on the same settings.

The exception is the track's own level and position: gain, pan, pan law and mute. A preset leaves them where they are unless it names them, so checking a mix in mono or soloing the side doesn't undo the trim and pan the track already had. Init and Headroom -6 dB name the gain, and Init names all four, so Init is a full reset to unity.

Applying a preset sets each parameter through the host like a knob move, so it's undoable and recorded by automation, and it glides like any other change (ADR 0004). The only thing saved with the session for presets is the name of the selected user preset (ADR 0015), not a factory preset: the menu shows a factory preset's name for as long as every parameter matches it, and "Custom" once something moves. At the defaults the menu shows Init.

## Considered Options

- **A preset parameter the host can automate:** switching it would have to set every other parameter from the audio thread, which hosts don't expect, and its saved value could disagree with the knobs.
- **The host's own preset system:** it differs per format and host, and CLAP presets need a preset-discovery factory nice-plug doesn't provide.
- **Never touching gain, pan and mute:** then there could be no headroom trim preset, and Init wouldn't get back to unity.

## Consequences

- Adding a preset is a new entry in `PRESETS`. Tests check that every value names a real parameter and fits its range, that an applied preset is recognised and keeps the gain and pan it doesn't name, and that every preset passes a signal through without NaNs or silence.
- The presets only use generic names. Don't name them after products or brands.
