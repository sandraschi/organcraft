---
created: 2026-12-30T06:12+01:00
agent: claude (Opus 5.6, Claude Code)
status: 0.8.0 built and tested, not pushed, not tagged, not published
tags: [organcraft, release, windows, midi, audio]
pinned_head: dcc1520
pinned_dirty: false
---

# Handover: OrganCraft 0.8.0 is ready, Sandra decides about publishing

## State

- `main` is local and ahead of GitHub. The packages were built from `dcc1520`; the tag `v0.8.0` belongs
  on that commit. They are in `D:\Dev\_relbuild\src\organcraft\dist`. Checks: `BUILD_LOG.md`.
- What is new: `CHANGELOG_LATEST.md`.

## Next step, only after Sandra's go

1. Push `main`, tag `v0.8.0`, create a hidden draft with the files from `dist`.
2. The release workflow adds the Linux and macOS packages. Download and compare all files, then make it public.

## Limits

- Polyphony, wind, loudspeaker routing and MIDI output are not kept after closing.
- The plug-in does not use the voicing. `[PanelNNN]` entries of newer organs are not read.

## Not checked

Nothing was heard by ear. No MIDI console with lamps, no device with more than two channels, no MIDI
service that starts late, no window on Linux or macOS, no clicks on the photo console in the finished window.
