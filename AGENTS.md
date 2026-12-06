# Open Utility

A utility plugin (gain, pan with a pan law, width, phase, mono and bass mono, swap, channel modes, DC filter, mute) in VST3 and CLAP, plus an Audio Unit on macOS, in Rust, built with nice-plug and egui. `README.md` covers the features, how to build it and the release process. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib                              # gain, pan law, phase, swap, mono, width, filters, glides
cargo xtask bundle open_utility --release     # target/bundled/OpenUtility.vst3 and .clap
cargo run --release --bin utility-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the processing and the meter.

## Rules the code depends on

- **Nothing clicks:** every stage is coefficients that glide to their targets (ADR 0004), switches included. A new parameter goes through a `Glide` in `Utility`, never straight into the audio. `every_switch_glides_instead_of_jumping` checks it; add new settings to it.
- **The defaults are transparent:** with every parameter at its default the output equals the input (`defaults_pass_the_signal_through_unchanged`), which is why the pan law defaults to 0 dB (ADR 0005).
- **The stage order is fixed:** DC filter, channel matrix, width, output gains (ADR 0003). Changing it changes how saved sessions sound.
- **Real-time safe `process`:** the chain and the meter run on the audio thread (ADR 0008). Nothing allocates after `activate`, and nothing locks. `assert_process_allocs` fails debug builds that allocate in `process`, so test with a debug build after touching that path.
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the `PanLaw` and `ChannelMode` variant `#[id]`s, `CLAP_ID`, `VST3_CLASS_ID`, the AU's manufacturer and subtype codes in `au/CMakeLists.txt` (ADR 0012), the installer's `AppId` (ADR 0011), the macOS package identifiers (ADR 0014) and the Linux package names (ADR 0016). Renaming one breaks every saved session or install, so add new ones beside the old ones. The gain parameter's range, -37 to +36 dB with `-inf` below -36 (ADR 0007), is saved too.
- **User presets are files:** each one is `<name>.json` in the per-user Documents folder, read and written on the GUI thread only (ADR 0015). `src/user_presets.rs` is copied unchanged from open-lofi (its ADR 0016), so fix it there and copy it here. Its `plugin` field is the CLAP ID, so renaming `CLAP_ID` or `Plugin::NAME` orphans or moves every user preset. The `user-preset` persisted field is saved in sessions the same way.
- **GPL-3.0-or-later:** the project's licence (ADR 0002). A new dependency needs a GPL-compatible licence.

## Pull requests

- `main` only accepts pull requests, and a ruleset requires the checks `Build windows`, `Build linux` and `Build macos-universal` by name. Renaming the build job in `.github/workflows/build.yml` means updating the ruleset.
- A merged pull request publishes a release only when it has a `release:patch`, `release:minor` or `release:major` label (ADR 0010). Leave the label to the user unless they name one.
- Commit with the GitHub noreply address. The repository is public, so personal email addresses, local paths and credentials stay out of commits.
- Stage files by exact path.
- Show visible changes with screenshots in the pull request description. For changes with nothing visible, say so instead.
- After a release, `/update-website` brings `site/` up to date with it.
