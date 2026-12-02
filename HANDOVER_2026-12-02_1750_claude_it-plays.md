---
created: 2026-12-02 17:50
agent: claude
status: open
tags: [organcraft, engine, midi, tier0]
pinned_head: see git log (commit "Engine: ...")
pinned_dirty: false
---
# It plays

Sandra said "proceed" at 17:34. OrganCraft now loads Burea Gravkapell and plays it itself:
no GrandOrgue, no loopMIDI needed.

## Done (measured on Goliath)

- `organcraft-odf`: pipes inside stops, divided stops (`FirstAccessiblePipeLogicalKeyNumber`),
  `REF:manual:stop:pipe` borrowing with gains multiplied along the chain, per-pipe gain,
  stop pitch correction.
- `organcraft-dsp::sampler`: voice pool (512), attack and loop while held, 30 ms crossfade into
  the release recorded after the cue marker, 150 ms fade for pipes without one, voice stealing.
- `organcraft-core::engine`: loads all pipes into RAM (295 pipes, 283 files, 160 MB, about 3.5 s
  in a debug build), default audio output via cpal, every MIDI input opened via midir and
  counted, zero-config channel plan (1 to 3 keyboards, 4 pedal), soft clipping, master gain 0.25.
- CLI `load` (report) and `play` (`--test-note`, `--seconds`). App: stops, on-screen keys,
  meters, MIDI list, `--all-stops`.
- `cargo test --workspace`: 35 passing (was 25).
- End to end: a note sent to the system port "loopMIDI Port" on channel 1 sounded 5 voices,
  on channel 4 the pedal; engine peak 0.137 and the Windows per-process meter 0.137 agree;
  voices return to 0 after release. All five MIDI inputs opened, including "Impact GX61".

## Not verified

- The GX61 itself (needs a person pressing a key). The port opens; no message was seen from it.
- Sound quality by ear: loop smoothness, release crossfade, levels against GrandOrgue.
- Assumption to check in an A/B: stop `AmplitudeLevel` and `PipeNNNAmplitudeLevel` are
  percentages that multiply, also along `REF` chains.

## Next

1. Enclosure (MIDI CC), synthesised tremulant, the Man/Ped coupler; windchest routing decides
   which pipes they act on.
2. Stops by MIDI, MIDI learn, hot-plug; audio device and buffer choice with measured latency.
3. MCP stdio server over the engine (a session, not the stateless bus).
4. App onto the shared craft shell (`craft-biz`, `craft-biz-ui`); organ library instead of a
   path field.
5. Release build timing; a second, larger organ; a new-style ODF with `Rank` sections.
6. Sampler frees a voice's sample reference on the audio thread; when an organ is replaced
   while notes sound, the last reference could be dropped there. Hand old organs to a
   collector thread instead.
