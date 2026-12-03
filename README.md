# Open Lo-fi

An all-in-one lo-fi effect in VST3 and CLAP formats (plus Audio Unit on macOS), written in Rust
with [nice-plug](https://codeberg.org/RustAudio/nice-plug) and egui: tape wobble, vinyl crackle
and hiss, a cheap sampler's grit, tape saturation, a narrow radio band and a small dark room,
each with its own switch and amount, and one Lo-fi knob that turns them all up together.

<img src="docs/screenshots/plugin.png" alt="Open Lo-fi: six module panels (Wobble, Saturate, Degrade, Noise, Tone and Space), each with an on/off light, an amount knob, its own knobs and a small display, and a Global column with the Lo-fi macro, mix, output and input and output meters" width="760">

- **Wobble**: tape **wow** (a slow pitch sway), **flutter** (a fast warble) and **drift** (a
  random wander that also makes the wow unsteady), with a **stereo** knob that lets the left
  and right channels wobble differently.
- **Noise**: vinyl **crackle and pops** (density and level), tape **hiss** and mains **hum**
  at 50 or 60 Hz. **Follow** makes the noise rise and fall with the input and stop in the
  gaps; off, it plays all the time.
- **Degrade**: a lower **sample rate** (1 to 48 kHz, aliasing on purpose) and **bit depth**
  (2 to 16 bits).
- **Saturate**: soft tape saturation with **drive** up to 24 dB, level-compensated, and
  oversampled 2x or 4x (or not at all) so it doesn't alias.
- **Tone**: steep 24 dB/octave **low cut** and **high cut**, from full range down to a
  telephone or AM-radio band, plus a **tilt** of up to ±6 dB.
- **Space**: a short, dark room with **decay** and **tone**, added on top.
- **Lo-fi** macro: scales every module's amount, from clean at 0% to the modules' settings at
  100%. Each amount slides from clean towards its module's knobs, so the macro is a smooth
  "more worn" control.
- **Mix** with the dry signal (delayed to match, so nothing combs) and **Output** gain.
- **Factory presets**: Cassette, Vinyl, Old Radio, Dusty Sampler and Broken Tape. They set the
  modules and leave the Lo-fi, mix, output and oversampling where they are. The menu shows a
  preset's name until a knob moves.
- **User presets**: **Save** the current settings under a name, pick them from the same menu
  under the factory presets, and **Delete** them. Each is a JSON file you can back up or
  share, in `Documents\Hamelatoire\Open Lo-fi\Presets` on Windows,
  `~/Documents/Hamelatoire/Open Lo-fi/Presets` on Linux and
  `~/Library/Audio/Presets/Hamelatoire/Open Lo-fi/Presets` on macOS; **Folder** opens it. The
  menu remembers the preset with the project. See
  [ADR 0016](docs/adr/0016-user-presets.md).
- Small displays for where the wobble has each channel's pitch, the saturation curve, the
  degraded waveform, the tone band and the room's decay, and **input and output meters**.
- Mono or stereo. Drag the corner to resize the window. Drag a knob up or down to turn it,
  hold Shift for fine steps, and double-click to reset it.

## How it works

The signal goes through the modules in a fixed order: Wobble, Saturate, Degrade, Noise, Tone,
Space. Wobble writes each channel into a delay line and reads it back at a delay that sways
around 6 ms; Saturate runs Open Saturator's tape curve inside Open Saturator's half-band
oversampler; Degrade is a sample and hold with Open Bitcrusher's quantizer; Noise adds
synthesised crackle, pops, hiss and hum; Tone is a pair of Butterworth cuts and a tilt; Space
is a four-line feedback delay network with damping. Switching a module fades it over 10 ms, and
a module that's off or at zero amount is skipped, so with everything off the output is the
input, delayed by the plugin's latency, bit for bit.

The latency is the wobble's 6 ms centre plus the oversampler's round trip (about 6.8 ms at
48 kHz with 2x). It's reported to the host, which makes up for it.
[`src/dsp/`](src/dsp) holds the processing, free of any plugin API, each module with its own
tests; [`src/dsp/engine.rs`](src/dsp/engine.rs) wires them together. Nothing is allocated on
the audio thread.

Decisions behind the design, and the alternatives that were turned down, are recorded in
[`docs/adr/`](docs/adr). Check there before changing how something works. An ADR marked
`proposed` isn't built on `main` yet.

## Building

```sh
cargo xtask bundle lofi --release
```

This writes `target/bundled/OpenLofi.vst3` and `OpenLofi.clap`. On Windows, copy them to
`C:\Program Files\Common Files\VST3` and `C:\Program Files\Common Files\CLAP`, or use the
installer below.

Every push to `main` and every pull request is built for Windows, Linux and macOS (universal:
Apple Silicon and Intel) by `.github/workflows/build.yml`. The bundles are attached to each run
as artifacts. A pull request that only changes the website or documentation (`site/`, `docs/`,
`.claude/`, `.github/workflows/pages.yml` or any `.md` file) skips the build steps, so its
required checks pass at once.

The macOS build also has `OpenLofi.component`, an Audio Unit for Logic, GarageBand and other
hosts that only load Audio Units. It's the CLAP wrapped with
[clap-wrapper](https://github.com/free-audio/clap-wrapper), with the CLAP inside it, so it works
on its own. To build it on a Mac, run `./au/build.sh` after
`cargo xtask bundle-universal lofi --release`. CI checks it with Apple's `auval`.

The macOS builds aren't signed, so macOS blocks them at first. After copying them to
`~/Library/Audio/Plug-Ins/VST3`, `~/Library/Audio/Plug-Ins/CLAP` and
`~/Library/Audio/Plug-Ins/Components`, clear the quarantine flag with
`xattr -dr com.apple.quarantine` on each bundle.

There's also a standalone app:

```sh
cargo run --release --bin lofi-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to process it. If
WASAPI complains about the buffer size, pass `--sample-rate` and `--period-size` to match the
interface, such as `--sample-rate 44100 --period-size 1024`.

### Installing on Windows with the wizard

Download `open-lofi-<version>-windows-setup.exe` from the
[latest release](https://github.com/hamelatoire-plugins/open-lofi/releases/latest) and run
it. It asks for administrator rights, then has a checkbox for each format: VST3 goes to
`C:\Program Files\Common Files\VST3` and CLAP to `C:\Program Files\Common Files\CLAP`. Run it
again to update. The installer isn't signed, so SmartScreen may warn about it. Choose
"More info", then "Run anyway".

To build the installer yourself, install [Inno Setup](https://jrsoftware.org/isinfo.php) 6,
bundle the plugin, then run `installer/windows/build.ps1`:

```powershell
cargo xtask bundle lofi --release
./installer/windows/build.ps1
```

It writes the installer to `target/installer/`.

### Installing on macOS with the installer

Download `open-lofi-<version>-macos.pkg` from the
[latest release](https://github.com/hamelatoire-plugins/open-lofi/releases/latest) and open it.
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
pkgutil --pkgs | grep com.hamelatoire.open-lofi
sudo pkgutil --forget com.hamelatoire.open-lofi.vst3   # and .clap, .au
```

To build the package yourself on a Mac, bundle the plugin and the Audio Unit as above, then run
`./installer/macos/build.sh`. It writes the package to `target/installer/`. See
[ADR 0015](docs/adr/0015-macos-installer-with-pkgbuild.md).

### Installing on Linux with a package

Each release has a package for each distribution family, from the
[latest release](https://github.com/hamelatoire-plugins/open-lofi/releases/latest):

- Debian and Ubuntu: `open-lofi-<version>-linux-amd64.deb`, with `sudo apt install ./<file>`
- Fedora: `open-lofi-<version>-linux-x86_64.rpm`, with `sudo dnf install ./<file>`
- Arch: `open-lofi-<version>-linux-x86_64.pkg.tar.zst`, with `sudo pacman -U ./<file>`

The plugins go to `/usr/lib/vst3/OpenLofi.vst3` and `/usr/lib/clap/OpenLofi.clap`, where hosts
look by default. Installing needs root. Remove the plugin with the same package manager:
`sudo apt remove open-lofi`, `sudo dnf remove open-lofi` or `sudo pacman -R open-lofi`.

Without root, copy the bundles into `~/.vst3` and `~/.clap` from the zip instead. Then your host
may list the plugin twice if the package is installed too.

To build the packages yourself, bundle the plugin, then run `./installer/linux/build.sh`. It
builds whichever of `dpkg-deb`, `rpmbuild` and `makepkg` is installed, and writes to
`target/installer/`. Run `makepkg` as a normal user. See
[ADR 0017](docs/adr/0017-linux-packages.md).

## Tests

```sh
cargo test --lib
```

The tests check that every module switched off, every module at zero amount and the Lo-fi
macro at zero each leave the input delayed by the latency bit for bit, and so does a mix of 0;
that the wobble's delay never leaves its bounds at any sample rate and a still line is an exact
delay; that the noise is exactly silent when off, at zero amount, or following a silent input;
that Degrade at full amount quantizes to exactly the knob's bit depth and holds samples at the
rate; the Butterworth cuts' slopes, the telephone band and the tilt; that the room's tail
decays; that nothing produces NaNs or denormals at extreme settings, from NaN and infinite
input, or through any preset; that the parameters' state round-trips; that every preset names
real parameters in range and is recognised once applied; that user presets round-trip through
their files, survive unknown and missing parameters, skip bad files and get safe file names;
and that processing never allocates.

## Releases

To publish a [release](https://github.com/hamelatoire-plugins/open-lofi/releases), add a
label to the pull request before merging it:

| Label           | Example         |
| --------------- | --------------- |
| `release:patch` | 0.1.4 → 0.1.5   |
| `release:minor` | 0.1.4 → 0.2.0   |
| `release:major` | 0.1.4 → 1.0.0   |

A merge without one of these labels publishes nothing. The release has the VST3 and CLAP
bundles for Windows, Linux and macOS attached, the Audio Unit in the macOS zip, the Windows and macOS
installers, and the Linux packages (.deb, .rpm and Arch). To publish a specific version, push a tag such as `v0.2.0`. See
[ADR 0012](docs/adr/0012-release-label-on-the-pull-request.md).

After a release, run `/update-website` in Claude Code. The skill in
`.claude/skills/update-website/` compares the site in `site/` with what the release contains,
then opens a pull request for whatever is out of date.

## Licence

GPL-3.0-or-later; see `COPYING`.
