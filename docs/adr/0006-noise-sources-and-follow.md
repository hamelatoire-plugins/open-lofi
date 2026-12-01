---
status: accepted (built)
---

# Crackle, hiss and hum are synthesised, and can follow the input

The Noise module adds four sources, all made on the fly from a deterministic random generator, so there are no samples to ship:

- **Crackle:** random clicks, from 2 to 300 a second as the density goes up, each a burst of noise that dies in a fraction of a millisecond, mostly tiny with the odd large one.
- **Pops:** one for every 25 clicks or so, louder, longer and low-passed, so they thump.
- **Hiss:** white noise, softened above 9 kHz.
- **Hum:** the mains frequency, 50 or 60 Hz, with its second and third harmonics for the buzz, the same on both channels.

Crackle, pops and hiss are independent on each channel. The amount scales them all.

With **Follow** on, the noise is scaled by an envelope of the input (5 ms attack, 250 ms release, full level at -12 dBFS), so it plays with the music and stops in the gaps. Off, it plays all the time, as a real noisy medium does. The switch fades over 50 ms.

## Consequences

- The noise is added, so it's there even when the input is silent unless Follow is on. Tests check that it's exactly silent when the module is off or its amount is zero, and when it follows a silent input.
- The noise goes through the Tone module after it, so a narrow band narrows the noise too.
