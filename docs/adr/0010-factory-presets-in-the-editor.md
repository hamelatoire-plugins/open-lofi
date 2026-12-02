---
status: accepted (built)
---

# Factory presets are applied by the editor through the host

The editor has a preset menu with five factory presets: Cassette, Vinyl, Old Radio, Dusty Sampler and Broken Tape. A preset is a list of parameter IDs and plain values in `src/presets.rs`; any parameter it leaves out goes back to its default, so applying a preset always gives the same sound. The global controls (Lo-fi, mix, output and oversampling) are left where they are, so a preset can be auditioned at the user's level and blend.

Applying a preset sets each parameter through the host like a knob move, so it's undoable and recorded by automation. There's no preset parameter and nothing extra saved with the session: the menu shows a preset's name for as long as every parameter matches it, and "Custom" once something moves. (User presets, [ADR 0016](0016-user-presets.md), add one persisted field: the selected user preset's name.)

## Considered Options

- **A preset parameter the host can automate:** switching it would have to set every other parameter from the audio thread, which hosts don't expect, and its saved value could disagree with the knobs.
- **The host's own preset system:** it differs per format and host, and CLAP presets need a preset-discovery factory nice-plug doesn't provide.

## Consequences

- Adding a preset is a new entry in `PRESETS`. Tests check that every value names a real parameter and fits its range, and that an applied preset is recognised.
- The presets only use generic names. Don't name them after products or brands.
