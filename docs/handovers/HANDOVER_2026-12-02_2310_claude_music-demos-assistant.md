---
created: 2026-12-02T23:10+01:00
agent: claude (Opus 5.5, Claude Code session 018dTunmqR6Bwdcf6BfsPP8i)
status: done, CI pending on the last push
tags: [organcraft, midi, arranger, player, mutopia, demo, chat, llm, streaming, personas, speech, skills, ui]
pinned_head: 1f8a8af06c45c96341b910de3d29f1b761ffb156
pinned_dirty: false
---

# Handover: music, demos, assistant (2026-12-02, 19:30 to 23:10)

Sandra asked for: a chat sidebar, an organ skill set, LLM settings, organ download catalogues
(free and paid), a MIDI collection with CRUD and a player, the grandorgue-mcp Bach collection,
a demo workspace ("make the user astounded"); then streaming, prepared prompts, personalities
(Johann Sebastian in Baroque German), a DIY builder skill, and voice output (Gemini via
speech-mcp).

## What exists now (all committed on main, pushed)

- core: `midifile`, `arrange` (6 presets), `player`, `midilib`, `catalogue` (185 Mutopia pieces,
  29 sample-set entries, 14 demos), `net`, `skills` (9), `llm` (7 providers, tools and
  streaming per family), `chat` (tools, consent, personas, prompts, transcripts), `speech`.
- catalog: 54 commands, each with `read_only`; MCP annotations; MCP `resources/*` for skills.
- CLI: `ask` (streams, `--persona`, `--yes`), `skills list|show|export`.
- app: pages Music F5, Demo F6, Find Organs F7, LLM & AI F8; chat sidebar Ctrl+J; player bar;
  Help > Bundled Skills; Ctrl+P, Ctrl+. ; Escape stops the player too.
- 100 tests, `just ci` green locally, probe floor 54.

## Verified on Goliath (by run, by eye or by ear meter)

- demo.play bach-toccata-565: downloaded from Mutopia, arranged (pedal voice to Pedale), played
  on Piteå Extended, 12 voices, peak 0.72 at gain 0.3; also from the window via the control port.
- Bach depot import: 207 files, 1 resource fork skipped. Library at
  `%LOCALAPPDATA%\organcraft\midi` now holds 208 entries.
- Ollama gemma4:12b: llm.test, ask with a real tool call (demo_list), streaming, Bach voice in
  Baroque German. `llm.json` was set to ollama / gemma4:12b by me during the test; Sandra can
  change it on the LLM & AI page.
- speech.say through speech-mcp: gemini-3.8-flash-tts, voice Gacrux, played on the speakers.
- Screenshots of Demo (playing), Music, Find Organs, LLM & AI: layout faults found and fixed
  (cards now use egui::Sides; sidebar rows wrap). Scratch PNGs deleted.

## Not verified / known limits

- Cloud providers (OpenAI, DeepSeek, OpenRouter, Anthropic, Gemini chat) only against recorded
  JSON; no live call. LM Studio not tried.
- The chat sidebar's confirm card and streaming bubble were not clicked through by eye in the
  window (the same logic ran through the CLI).
- gemma4:12b sometimes misses items in long tool results and once returned an empty reply; the
  error now says to resend or use a larger model.
- Sound judged by meters and Sandra's speakers, not by me.
- Presets read stop names; on organs with unusual names they can draw too little.

## Next (asked for, not started)

1. Sheet music view with moving cursor, start/stop/pause/tempo: own `egui_staff` crate
   (task 14). Nothing on crates.io draws notation in egui (verovio = C++/LGPL, acorde young).
2. Organ page: ODF metadata, stop table with families, history, photo from the package or the
   user (task 15).
3. Hammond tonewheel voice (organcraft-dsp has a tonewheel generator seed).
4. A second agent should verify this block (fleet rule).

Sandra noted SpeechCraft (repo exists, port 14132) as a gap in the Storytold craft apps.
