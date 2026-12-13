# Parity with the target apps

OrganCraft reads the sample sets GrandOrgue plays, so GrandOrgue is the parity target for what a
set can contain; the long-term aim is to reach what the leading commercial organ software offers
an organist. Each row says what OrganCraft does today, measured, not claimed. Status words as in
[FEATURES.md](FEATURES.md); open work in [gaps.md](gaps.md). Clean room: compared by behaviour
and documentation, no code read. Updated 2026-12-13.

## Sample sets (the GrandOrgue organ definition format)

| Area | OrganCraft |
|---|---|
| `.organ` definitions, old style and rank based | Implemented |
| `.orgue` packages, WAV and WavPack samples | Implemented |
| Multi-rank stops, divided stops, borrowed ranks | Implemented |
| Loops, multiple releases by key hold time, multi-loop sustain | Implemented |
| Alternative attacks (round robin) | Implemented |
| Couplers, including unison off and key shift | Implemented |
| Switches and their logic functions | Implemented; a stop wired through switches draws with its knob switch |
| Enclosures (swell boxes) | Implemented; one pedal for all boxes, or one pedal per box learned on the MIDI page |
| Tremulants | Partial: synthesised from period and depth; recorded wave tremulants Planned |
| Windchest wind model | Partial (first order) |
| Combinations stored in the definition | Planned (OrganCraft's own generals, divisionals, stepper work) |
| Panels and the set's own console images | Planned (a photographic console) |

## Playing

| Area | OrganCraft |
|---|---|
| MIDI keyboards and pedal, zero-config channel plan | Implemented |
| MIDI learn | Implemented (learn monitor and per-input channel mapping Planned) |
| Temperaments, concert pitch, transpose | Implemented |
| Combination system with undo | Implemented |
| MIDI file playback onto the manuals, with registration | Implemented |
| Score with a following cursor | Implemented (read from MIDI) |
| Reverb: algorithmic and impulse responses | Implemented |
| Audio device and buffer choice | Implemented (ASIO Planned) |
| Recording what is played | Implemented |
| Runs inside a DAW | Implemented: CLAP instrument with editor on Windows |
| macOS and Linux | Builds and tests in CI; macOS binaries from the release workflow; little real use yet |

## Beyond the targets

Things neither target does, which OrganCraft has: a built-in tonewheel organ voice that needs no
samples, one-click free starter organs, an assistant that knows registration and repertoire
(local or cloud model, asks before it changes anything), the same commands over a CLI and an MCP
server, and tools for recording a real organ pipe by pipe into a new sample set.
