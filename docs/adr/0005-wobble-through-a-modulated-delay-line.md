---
status: accepted (built)
---

# Wow and flutter move a delay line around a fixed centre

Tape wobble is a pitch change, and a delay whose length moves is a pitch change: the signal is written to a delay line and read back at a delay that sways around a 6 ms centre, with Open Chorus's 4-point Hermite interpolation for the fractional part. Three sources move it, at full amount:

- **Wow:** a 0.55 Hz sine, ±3 ms (about ±18 cents).
- **Flutter:** a 7.3 Hz sine, ±0.2 ms (about ±16 cents, fast).
- **Drift:** a smoothed random wander, ±1.5 ms, that also stretches the wow's speed by up to ±40%, so the sway never repeats exactly.

The **stereo** knob runs the right channel's sines ahead of the left's (a quarter cycle of wow and a third of flutter at 100%) and lets it wander on its own. At 0 both channels move together.

The delay can't leave the centre by more than the sum of the three depths, 4.7 ms, so it never reaches the newest sample. A test runs every source at full for 30 s at 44.1, 48 and 96 kHz and checks the bound.

## Considered Options

- **Resampling with a varying rate:** the same result with more machinery.
- **A delay that only grows from zero:** no latency, but a delay that starts at zero can only lengthen, so the pitch could only bend in one direction on average.

## Consequences

- The centre is part of the plugin's latency ([ADR 0003](0003-module-chain-and-fixed-latency.md)).
- At a whole-sample delay Hermite is exact, so with wobble at zero the line is a pure delay.
