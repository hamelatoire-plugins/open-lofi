---
status: accepted (built)
---

# Degrade reuses Open Bitcrusher's quantizer

Degrade holds samples at a lower rate and rounds them to fewer bits. The quantizer is Open Bitcrusher's `quantize.rs`, copied as is: mid-tread, so silence stays silent, computed in f64 so 24 bits stays exact, with fractional bit depths falling between the whole ones. That lets the amount glide the depth from 24 bits down to the knob's without steps ([ADR 0004](0004-amounts-and-the-lofi-macro.md)).

The rate is a sample and hold driven by a phase accumulator, so any rate from 1 kHz to the host's works, not only whole divisions. There is no anti-alias filter on purpose: the folded-back highs are the sound of a cheap sampler. The Tone module after it can soften them.

## Considered Options

- **All of Open Bitcrusher's options (dither, jitter, filters, mid-rise):** they're there for anyone who wants that control. Here one bit-depth and one rate knob keep the module simple.

## Consequences

- A test checks that at full amount the output is exactly `quantize(input, bits)`, with no more than `2^bits` levels.
