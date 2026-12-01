---
status: accepted (built)
---

# Tone and Space are kept simple

**Tone** is a 24 dB/octave Butterworth low cut (20 Hz to 1 kHz) and high cut (1 to 20 kHz), each two TPT state-variable sections, followed by a first-order tilt of up to ±6 dB around 1 kHz (Open Saturator's tilt filter). Steep cuts are what make a telephone (about 300 Hz to 3.4 kHz) or AM radio band sound narrow; a gentle slope just sounds dull. The coefficients are recomputed every sample, so the cutoffs can be swept and automated smoothly.

**Space** is a small, dark room: a high-pass at 180 Hz, two short allpass diffusers per channel, then four delay lines of 21 to 47 ms mixed through a Householder matrix, each feeding back through a one-pole low-pass, so the tail darkens as it decays. Decay (0.2 to 3 s to -60 dB) and tone are the only controls. It's added on top of the signal by the amount, and states are flushed so its tail never decays into denormals.

## Considered Options

- **A spring reverb model (dispersive allpass chains):** more character, but much more work to tune, and Open Reverb covers bigger spaces. A short dark room covers the "lo-fi room" use.
- **Resonant cuts for the radio band:** a peak at the edges sounds more like a speaker, but makes the cuts easy to push into ringing. Left out for now.

## Consequences

- Space has no pre-delay, size or width knobs. Use a dedicated reverb after the plugin for more.
