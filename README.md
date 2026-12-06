# Open Utility

A utility plugin, in VST3 and CLAP formats (plus Audio Unit on macOS), written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug) and egui. It's the small box that goes on
every track: gain, pan, width, phase, mono and channel tools, with every control gliding so
nothing clicks.

<img src="docs/screenshots/plugin.png" alt="The utility's gain, pan, width and bass mono knobs, its switches, and the output meter" width="720">

- **Gain** from -36 dB to +36 dB in 0.1 dB steps, and `-inf` at the bottom of the knob.
- **Pan** with a choice of **pan law**: the level at the centre is 0 dB (a balance, the
  default), -3 dB (constant power), -4.5 dB or -6 dB (linear).
- **Width** of the side from 0% (mono) to 200%.
- **Mono**, and **Bass Mono**, which makes only the lows mono below a frequency from 20 to
  500 Hz.
- **Invert the phase** of the left or the right channel, and **swap L/R**.
- **Channel mode:** stereo, the left or the right channel alone, the mid or the side, on both
  outputs.
- **DC filter** (a 5 Hz high pass) and **mute**.
- **Factory presets**: Init, Mono Check, Mid Only, Side Only, Left Only, Right Only, Swap L/R,
  Polarity Flip, Bass Mono 120 Hz, Headroom -6 dB, Wide 150% and Narrow 50%. They leave the
  gain, pan and mute where they are unless they set them (Init resets everything to unity). The
  menu shows a preset's name until a knob moves.
- **User presets**: save the current settings under a name, load them from the same menu and
  delete them. Each is a JSON file in `Documents\Hamelatoire\Open Utility\Presets` (on macOS,
  `~/Library/Audio/Presets/Hamelatoire/Open Utility/Presets`), and the menu's Folder button opens
  it (ADR 0015).
- A peak meter for the output, with the highest level so far.
- Every knob and switch glides over a few milliseconds, so automating any of them doesn't click.
- Takes a stereo or a mono input, with a stereo output. At its defaults it passes the signal
  through bit for bit.
- Drag the corner to resize the window. Drag a knob up or down to turn it, hold Shift for fine
  steps, and double-click to reset it.

## How it works

`src/utility.rs` runs on the audio thread. `Utility` runs four stages in a fixed order: the DC
filter, a 2×2 channel matrix that holds the phase, swap and channel mode, the width stage on mid
and side with the bass mono high pass, and the output gains for gain, pan and mute (ADR 0003).
Each stage is a set of coefficients that glide to their targets (ADR 0004), so switches crossfade
instead of jumping. `PeakMeter` keeps the output's peaks. `src/lib.rs` holds the parameters and
hands them to the utility every 16 samples. `src/presets.rs` holds the factory presets (ADR 0013),
and `src/user_presets.rs` saves, loads and deletes the user presets as JSON files (ADR 0015).
`src/editor.rs` draws the knobs, the switches and the
meter. Measuring only happens while the plugin window is open, and nothing is allocated on the
audio thread.

Decisions behind the design, and the alternatives that were turned down, are recorded in
[`docs/adr/`](docs/adr). Check there before changing how something works. An ADR marked
`proposed` isn't built on `main` yet.

## Building

```sh
cargo xtask bundle open_utility --release
```

This writes `target/bundled/OpenUtility.vst3` and `OpenUtility.clap`. On Windows, copy them to
`C:\Program Files\Common Files\VST3` and `C:\Program Files\Common Files\CLAP`, or use the
installer below.

Every push to `main` and every pull request is built for Windows, Linux and macOS (universal:
Apple Silicon and Intel) by `.github/workflows/build.yml`. The bundles are attached to each run
as artifacts. A pull request that only changes the website or documentation (`site/`, `docs/`,
`.claude/`, `.github/workflows/pages.yml` or any `.md` file) skips the build steps, so its
required checks pass at once.

The macOS build also has `OpenUtility.component`, an Audio Unit for Logic, GarageBand and other
hosts that only load Audio Units. It's the CLAP wrapped with
[clap-wrapper](https://github.com/free-audio/clap-wrapper), with the CLAP inside it, so it works
on its own. To build it on a Mac, run `./au/build.sh` after
`cargo xtask bundle-universal open_utility --release`. CI checks it with Apple's `auval`.

The macOS builds aren't signed, so macOS blocks them at first. After copying them to
`~/Library/Audio/Plug-Ins/VST3`, `~/Library/Audio/Plug-Ins/CLAP` and
`~/Library/Audio/Plug-Ins/Components`, clear the quarantine flag with
`xattr -dr com.apple.quarantine` on each bundle.

There's also a standalone app:

```sh
cargo run --release --bin utility-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to process it. If
WASAPI complains about the buffer size, pass `--sample-rate` and `--period-size` to match the
interface, such as `--sample-rate 44100 --period-size 1024`.

### Installing on Windows with the wizard

Download `open-utility-<version>-windows-setup.exe` from the
[latest release](https://github.com/hamelatoire-plugins/open-utility/releases/latest) and run it.
It asks for administrator rights, then has a checkbox for each format: VST3 goes to
`C:\Program Files\Common Files\VST3` and CLAP to `C:\Program Files\Common Files\CLAP`. Run it
again to update. The installer isn't signed, so SmartScreen may warn about it. Choose
"More info", then "Run anyway".

To build the installer yourself, install [Inno Setup](https://jrsoftware.org/isinfo.php) 6,
bundle the plugin, then run `installer/windows/build.ps1`:

```powershell
cargo xtask bundle open_utility --release
./installer/windows/build.ps1
```

It writes the installer to `target/installer/`.

### Installing on macOS with the installer

Download `open-utility-<version>-macos.pkg` from the
[latest release](https://github.com/hamelatoire-plugins/open-utility/releases/latest) and open it.
Choose **Customize** to untick formats. The plugin (universal: Apple Silicon and Intel) goes to
`/Library/Audio/Plug-Ins/VST3`, `.../CLAP` and `.../Components` (the Audio Unit),
so the installer asks for an administrator password. Open a newer one to update.

The package isn't signed or notarized yet, so macOS refuses to open it at first:

- **macOS 15 Sequoia and later:** click **Done**, open **System Settings → Privacy & Security**,
  scroll down to the message about the package and click **Open Anyway**, then confirm with your
  password.
- **macOS 14 and earlier:** Control-click (or right-click) the package in Finder, choose
  **Open**, then **Open** again in the dialog.

Plugins installed by the package aren't quarantined, so they load without the `xattr` step the
zip needs. If you copied the plugin to `~/Library/Audio/Plug-Ins` before, delete that copy so
your host doesn't list it twice. macOS has no uninstaller for packages: to remove the plugin,
delete its bundles from the folders above, then forget its receipts:

```sh
pkgutil --pkgs | grep com.hamelatoire.open-utility
sudo pkgutil --forget com.hamelatoire.open-utility.vst3   # and .clap, .au
```

To build the package yourself on a Mac, bundle the plugin and the Audio Unit as above, then run
`./installer/macos/build.sh`. It writes the package to `target/installer/`. See
[ADR 0014](docs/adr/0014-macos-installer-with-pkgbuild.md).

### Installing on Linux with a package

Each release has a package for each distribution family, from the
[latest release](https://github.com/hamelatoire-plugins/open-utility/releases/latest):

- Debian and Ubuntu: `open-utility-<version>-linux-amd64.deb`, with `sudo apt install ./<file>`
- Fedora: `open-utility-<version>-linux-x86_64.rpm`, with `sudo dnf install ./<file>`
- Arch: `open-utility-<version>-linux-x86_64.pkg.tar.zst`, with `sudo pacman -U ./<file>`

The plugins go to `/usr/lib/vst3/OpenUtility.vst3` and `/usr/lib/clap/OpenUtility.clap`, where
hosts look by default. Installing needs root. Remove the plugin with the same package manager:
`sudo apt remove open-utility`, `sudo dnf remove open-utility` or `sudo pacman -R open-utility`.

Without root, copy the bundles into `~/.vst3` and `~/.clap` from the zip instead. Then your host
may list the plugin twice if the package is installed too.

To build the packages yourself, bundle the plugin, then run `./installer/linux/build.sh`. It
builds whichever of `dpkg-deb`, `rpmbuild` and `makepkg` is installed, and writes to
`target/installer/`. Run `makepkg` as a normal user. See
[ADR 0016](docs/adr/0016-linux-packages.md).


## Tests

```sh
cargo test --lib
```

The tests feed synthetic signals to the utility and check the gain in dB and its `-inf` bottom,
every pan law's level at the centre and at the hard pans (with constant power and constant sum),
phase inversion per channel, the swap carrying each channel's polarity, mono and every channel
mode, the width keeping the mid, bass mono removing only the low side, the DC filter and the
mute. They also check that the defaults pass the signal through unchanged, that no setting makes
the output jump from one sample to the next, and that every glide lands exactly on its target.
The presets are checked to name real parameters in range, to be recognised once applied while
keeping the gain and pan they don't set, and to pass a signal through cleanly. The user preset
files are tested for round trips, for skipping bad or foreign files, and for safe file names.

## Releases

To publish a [release](https://github.com/hamelatoire-plugins/open-utility/releases), add a label
to the pull request before merging it:

| Label           | Example         |
| --------------- | --------------- |
| `release:patch` | 0.1.4 → 0.1.5   |
| `release:minor` | 0.1.4 → 0.2.0   |
| `release:major` | 0.1.4 → 1.0.0   |

A merge without one of these labels publishes nothing. The release has the VST3 and CLAP
bundles for Windows, Linux and macOS attached, the Audio Unit in the macOS zip, and the Windows and macOS
installers, and the Linux packages (.deb, .rpm and Arch). To publish a specific version, push a
tag such as `v0.2.0`. See
[ADR 0010](docs/adr/0010-release-label-on-the-pull-request.md).

After a release, run `/update-website` in Claude Code. The skill in
`.claude/skills/update-website/` compares the site in `site/` with what the release contains,
then opens a pull request for whatever is out of date.

## Licence

GPL-3.0-or-later; see `COPYING`.
