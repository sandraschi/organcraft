---
created: 2026-12-03T00:25+01:00
agent: claude (Opus 5.5, Claude Code session 018dTunmqR6Bwdcf6BfsPP8i)
status: done, CI pending on the last push
tags: [organcraft, speech, speechcraft, gemini-tts, personas, voices]
pinned_head: a128c0a
pinned_dirty: false
---

# Handover: persona voices through SpeechCraft (2026-12-03, 00:00 to 00:25)

Sandra asked: "put in the speak endpoint(s). the voice of johann sebastian has to be male and
deep".

## What changed

- `speech.rs`: SpeechCraft first (`POST 127.0.0.1:14132/api/v1/speak`, `{text, voice, style}`),
  speech-mcp fallback (`/api/v1/tts`, voice only, the reply says the style was dropped). If
  SpeechCraft is up but fails (key, quota), the error is shown, no silent fallback.
- `voice_for(persona)` returns `PersonaVoice {voice, style}`. Bach: Algenib, deep bass style.
  The old Bach voice Gacrux is female per Google's list; that was the bug.
- Measured median pitch of one sentence: Gacrux 158 Hz, Orus 157, Orus deep 116, Charon deep 113,
  Alnilam deep 125, Algenib deep 96. Script: `d:\dev\repos\temp\op_f0.py`.
- `speech.say` takes `persona`; `speech.stop` posts to both; `speech.status` reports both.
- New setting `speechcraft_server` (empty = default).
- Docs: DEVELOPMENT, README feature table, HELP, CHANGELOG.

## Verified

- `organcraft-mcp run --cmd speech.say={...,"persona":"bach"}`: service speechcraft, voice
  Algenib, 19.9 s played to the end, call returned after it (26 s incl. synthesis).
- fmt, clippy -D warnings, workspace tests green.

## Open

- Sandra's user-level GEMINI_API_KEY is rejected by Google (API_KEY_INVALID). The test server
  ran with speech-mcp's .env key in its process environment only. She should store a key with
  `speechcraft-mcp --set-gemini-key`; no agent stores it.
- `speech.status` includes speech-mcp's full health JSON; verbose, could be trimmed.
- No second-agent verification of this block yet.
- Queued: sheet music widget with cursor (task 14), organ page (task 15).
