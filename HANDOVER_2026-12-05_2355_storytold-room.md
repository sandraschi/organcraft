---
created: 2026-12-05T23:55+01:00
agent: cursor
status: done
tags: [organcraft, dsp, reverb, storytold]
pinned_head: branch cursor/craft-audio-dsp-e1bf
pinned_dirty: false
---

# Handover: Storytold room on the rank sum (2026-12-05)

## What landed

`organcraft-dsp` depends on storytold `craft-audio-dsp` at git rev
`d3eec80ea2925008f6ac10e5cd5f6206f7c96c00`. `StorytoldRoom` builds the algorithmic
`reverb` (mix 18, decay 1.8 s, size 62, damping 55) when the audio stream starts.
`process_interleaved` deinterleaves 128-frame chunks on the stack and does not allocate.

The engine runs that room on the rank sum after the sampler and the tonewheel cabinet,
and before `ChurchReverb` or `StereoConvolver`. The church path still owns the space.
Convolution reverb from the crate is not on the callback.

## Not in this change

No console slider and no bus command for the room mix. `docs/FEATURES.md` marks the row Partial.

## Checks

On this machine, Rust 1.97.1:

- `cargo test -p organcraft-dsp --lib`: 22 passed.
- `cargo test -p organcraft-core --lib`: 87 passed.
- `cargo clippy -p organcraft-dsp --all-targets -- -D warnings` is clean.
- `cargo clippy -p organcraft-core` reports an existing `manual_range_contains` in `arrange.rs`, untouched here.

`just ci` was not run.
