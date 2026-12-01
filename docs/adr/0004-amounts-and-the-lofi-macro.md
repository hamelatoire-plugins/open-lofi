---
status: accepted (built)
---

# Each module's amount slides from clean to its settings, and one macro scales them all

Every module has an amount from 0 to 100%. At 0 the module is clean; at 100% it does exactly what its other knobs say. In between it slides: the wobble's depth, the noise's level, the saturation's blend and the room's level scale linearly; Degrade slides its bit depth from 24 bits to the knob's and its rate from the host's to the knob's on a log scale; Tone slides its cuts from 20 Hz and 20 kHz to the knobs' on a log scale and its tilt from flat.

The Lo-fi macro multiplies every amount, so one knob takes the whole sound from clean to the full setting while each module's own settings decide the character. It's an ordinary automatable parameter.

## Considered Options

- **A macro that goes past 100%:** the amounts are capped at the module's settings, so there's nothing past full to go to. Turning a module's own knobs further is the way to push it.
- **Amounts as plain dry/wet blends for every module:** simple, but blending a band-limited signal with a full-range one doesn't sound like a narrower band, and a blended bitcrusher keeps all its clean top end.

## Consequences

- At a macro of 0 every module counts as off and the output is the delayed input.
- Presets set the amounts but leave the macro, the mix, the output and the oversampling where the user put them ([ADR 0010](0010-factory-presets-in-the-editor.md)).
