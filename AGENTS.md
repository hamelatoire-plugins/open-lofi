# Open Lo-fi

An all-in-one lo-fi effect plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui: six switchable modules (Wobble, Saturate, Degrade, Noise, Tone, Space) in a fixed chain, a Lo-fi macro that scales their amounts, dry/wet mix, output, and five factory presets. `README.md` covers the features, how to build it and the release process. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib                              # module, chain, parameter and preset tests
cargo xtask bundle lofi --release             # target/bundled/OpenLofi.vst3 and .clap
cargo run --release --bin lofi-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the processing and the parameters. Listen to changes to any module or preset on real material too (drums, keys, vocals, full mixes): the tests check transparency, bounds and stability, not how it sounds.

## Where things are

- `src/dsp/`: the processing, free of nice-plug's plugin API.
  - `engine.rs`: the chain, the module fades, the dry delay and the latency (ADR 0003).
  - `wobble.rs` (ADR 0005), `saturate.rs` (ADR 0008), `degrade.rs` (ADR 0007), `noise.rs` (ADR 0006), `tone.rs` and `space.rs` (ADR 0009): one module each.
  - `delay.rs` (Open Chorus's Hermite delay line, plus a whole-sample delay), `oversampling.rs` (Open Saturator's), `quantize.rs` (Open Bitcrusher's), `filters.rs` (state-variable cuts and the tilt).
- `src/lib.rs`: parameters, the macro scaling (ADR 0004), the latency report and what the editor reads. `src/presets.rs`: the factory presets (ADR 0010). `src/editor.rs`: the window. `src/tests.rs`: tests across the whole chain and the parameters.

## Rules the code depends on

- **Real-time safe `process`:** allocate nothing in `process` and never lock on the audio thread. `assert_process_allocs` fails debug builds that allocate in `process`, and `processing_never_allocates` makes the same check in the tests; keep it passing.
- **Off and zero are bit-transparent:** a module that's off or at zero amount is skipped, and the dry signal and Saturate's bypass are delayed by exactly the reported latency, so the chain is then a pure delay (`every_module_off_is_a_pure_delay` and the tests beside it). Don't add processing outside a module's fade.
- **The latency only changes with the oversampling:** it's the wobble's centre plus the oversampler's round trip (ADR 0003). Report any change through `set_latency_samples`.
- **No NaNs or denormals out:** non-finite input is treated as silence and filter, delay and room states are flushed (`no_nans_or_denormals_even_at_the_extremes`, `non_finite_input_is_treated_as_silence`).
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the enum variant `#[id]`s, `CLAP_ID`, `VST3_CLASS_ID`, the AU's manufacturer and subtype codes in `au/CMakeLists.txt` (ADR 0014), the installer's `AppId` (ADR 0013) and the macOS package identifiers (ADR 0015). Renaming one breaks every saved session or install, so add new ones beside the old ones. Presets refer to parameters by ID too.
- **Generic names only:** module, preset and parameter names describe the sound (Cassette, Old Radio), never a product or brand.
- **GPL-3.0-or-later:** the project's licence (ADR 0002). A new dependency needs a GPL-compatible licence.

## Pull requests

- `main` only accepts pull requests, and a ruleset requires the checks `Build windows`, `Build linux` and `Build macos-universal` by name. Renaming the build job in `.github/workflows/build.yml` means updating the ruleset. Auto-merge is on, so a pull request can be set to merge once those checks pass.
- A merged pull request publishes a release only when it has a `release:patch`, `release:minor` or `release:major` label (ADR 0012). Leave the label to the user unless they name one.
- Commit with the GitHub noreply address. The repository is public, so personal email addresses, local paths and credentials stay out of commits.
- Stage files by exact path.
- Show visible changes with screenshots in the pull request description. For changes with nothing visible, say so instead.
- After a release, `/update-website` brings `site/` up to date with it.
