---
status: accepted (built)
---

# User presets are JSON files in a per-user folder, handled by a module every plugin copies

Users can save the current settings as a preset of their own, load it later from the same menu as the factory presets ([ADR 0013](0013-factory-presets.md)), and delete it. All of it is in `src/user_presets.rs`, which has nothing specific to Open Utility: the plugin passes in its name, its CLAP ID, the parameters a preset leaves alone (`presets::KEPT`) and its factory presets. Every Hamelatoire plugin copies that file unchanged, since the plugins share no crate. The design is the one open-lofi ADR 0016 (`docs/adr/0016-user-presets.md` in that repository) records; this ADR says what it means here.

## Where the files go

One file per preset, `<name>.json`, in:

| System  | Folder                                                    |
| ------- | --------------------------------------------------------- |
| Windows | `Documents\Hamelatoire\Open Utility\Presets`              |
| Linux   | `~/Documents/Hamelatoire/Open Utility/Presets` (the XDG documents folder, else `~/.local/share`) |
| macOS   | `~/Library/Audio/Presets/Hamelatoire/Open Utility/Presets` |

The folder is named after `Plugin::NAME`. The editor's Folder button opens it in the file manager.

## The file

```json
{
  "format": 1,
  "plugin": "com.hamelatoire.utility",
  "name": "My Mono Check",
  "values": { "gain": 0.0, "pan": 0.0, "pan-law": 0.0, "mono": 1.0, "width": 1.0 }
}
```

- `values` has every parameter, by its `#[id]`, as a **plain** value: the units the knob shows, switches as 0 or 1, choices by their index. This matches the factory presets in `src/presets.rs`.
- The file name is the preset's name in the menu. Characters a file name can't hold are replaced, and reserved Windows names are prefixed.
- `plugin` is the CLAP ID, so a file dropped in another plugin's folder is skipped.

## Compatibility

- Unknown parameter IDs are ignored; missing ones go back to their default, so loading a preset always gives the same sound.
- A file that isn't valid JSON, has the wrong types, has a newer `format` or another plugin's ID is skipped, and the menu counts the skipped files. Nothing panics on a bad file.

## Behaviour

- Loading goes through the host (`GuiContext`), one gesture per parameter, like a factory preset. The `KEPT` parameters (gain, pan, pan law and mute) are saved in the file but left where they are on loading, the same rule as the factory presets.
- The menu shows the selected user preset's name while every parameter matches it, then the factory preset that matches, then "Custom".
- The selected user preset's name is a `#[persist]` field (`user-preset`), so it survives closing the editor and reloading the project. It's written only from the GUI thread and by the host's state loading, and never read by `process`.
- Save asks for a name and asks before replacing a file. The file is written to a temporary file and renamed, so a failed write never leaves half a preset. Delete asks first.
- All file access happens on the GUI thread. The audio thread never touches it.

## Considered Options

- **The host's own preset system:** it differs per host and format, and CLAP needs a preset-discovery factory nice-plug doesn't provide (ADR 0013).
- **Normalized values:** a range change would silently turn every saved preset into a different sound.
- **One file with every preset:** harder to share one preset, and one bad write loses them all.

## Consequences

- A fix to `src/user_presets.rs` has to be copied to every plugin.
- Changing `Plugin::NAME` or `CLAP_ID` moves the presets folder or orphans the files; don't, or move the files.
- The `user-preset` field is a saved identity like the parameter IDs: renaming it loses the remembered selection.
