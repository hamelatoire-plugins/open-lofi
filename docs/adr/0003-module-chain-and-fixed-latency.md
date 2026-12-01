---
status: accepted (built)
---

# One fixed chain of switchable modules, with a fixed latency

Open Lo-fi runs six modules in a fixed order: Wobble, Saturate, Degrade, Noise, Tone, Space. Each has its own on/off switch and amount. The order follows the way a signal used to get worn: the tape (wobble and saturation) colours the sound first, a cheap converter (degrade) comes next, then the noise of the medium joins in, so the Tone module band-limits the noise along with the music, the way a radio or telephone does. The room comes last, so it reverberates everything before it.

The chain's latency is the wobble's still centre delay (6 ms, rounded to whole samples) plus the saturation oversampler's round trip. It doesn't change when a module is switched, only when the oversampling does. The dry signal is delayed by the same amount, and so is Saturate's bypass, so the dry/wet mix never combs and switching a module never jumps in time.

Switching fades a module in or out over 10 ms. A module that's off, or whose amount is zero, is skipped entirely, so the chain with every module off, or with the Lo-fi macro at zero, is the input delayed by the latency, bit for bit. Tests check this for each module and for the whole chain.

## Considered Options

- **A reorderable chain:** more flexible, but more UI, and most orders sound worse. A fixed order keeps the plugin a one-knob tool.
- **Latency that follows the switches:** reporting no wobble delay while Wobble is off saves 6 ms, but hosts handle a changing latency badly and every switch would click.

## Consequences

- The plugin always reports some latency (about 6.8 ms at 48 kHz with 2x oversampling). Hosts compensate for it.
- Turning a module back on clears its state first, so a room or filter doesn't come back with a stale tail.
