---
created: 2026-12-04T01:27+01:00
agent: claude (Opus 5.5, Claude Code session 018dTunn4NCKD5kkkGZQWhn9), controller of a subagent-driven run
status: built and reviewed, manual listening test pending (needs Sandra)
tags: [organcraft, speechcraft, voice, gemini-live, bach, talk-to-bach]
pinned_head: 082a96d
pinned_dirty: true (not ours: another agent's work in progress)
---

# Handover: talk to Johann Sebastian (2026-12-03 23:22 to 2026-12-04 01:27)

Design: docs/superpowers/specs/2026-12-03-talk-to-bach-design.md. Plan:
docs/superpowers/plans/2026-12-03-talk-to-bach.md (amendments at the end of both).

## What is built

- SpeechCraft (repo speechcraft, 0457614..d67461b): generic Gemini Live voice sessions
  (`live` module), `/api/v1/live/{start,stop,update,talk,gate,events,status}` on the serve
  port 14132, `speechcraft-mcp live-try [--seconds N] [--headphones] [--mic NAME] [--no-audio]`,
  `--live-mic NAME` serve flag, env `SPEECHCRAFT_LIVE_MIC`. Model gemini-4-live, voice Algenib,
  v1beta endpoint. Start is asynchronous (202, then a `session started` event). A session
  started over HTTP ends by itself 15 s after the last poll (OrganCraft quit or crashed).
- OrganCraft (06f8d78..082a96d, our commits only): `voice` module (tool lists, Bach voice prompt,
  SpeechCraft client), commands `voice.status`, `voice.start`, `voice.stop`, `voice.mode`
  (hidden from the chat assistant), chat read-aloud and `speech.say` silenced during a voice
  conversation, mic gate while the organ sounds, and the voice panel at the top of the chat dock:
  "Mit Johann Sebastian sprechen", switches Gespr\u00e4ch / Am Spieltisch and
  Lautsprecher / Kopfh\u00f6rer, hold-to-talk F12 (F9 was taken by the Score page), elapsed time,
  "Mikrofon: <name>", transcript written to the chat transcript folder as provider "voice".
- Both modes may stop playback (player.stop, engine.panic); only Am Spieltisch may play,
  pull stops or apply registrations, after a spoken yes.

Every task had its own review and a whole-branch review with one fix wave; the scoped
re-review says ready for the manual test. Verified against the real API: setup completes over
wss with `live-try --no-audio`. Not yet heard by a person.

## Before the first test (Sandra)

1. Gemini key for SpeechCraft. The running `speechcraft-mcp --serve` (pid 50196, debug build
   from 2026-12-03 00:18) is the OLD binary and has a working key only in its own process
   environment. The user-level GEMINI_API_KEY is the one Google rejected on 2026-12-03, and
   Credential Manager holds none. Store a working key once:
   `speechcraft-mcp --set-gemini-key` (reads it from stdin), then restart the serve process from
   a fresh build (`cargo build -p speechcraft-mcp`, then `speechcraft-mcp --serve`). No agent
   stores keys.
2. Microphone. The Windows default input "Microphone (C922 Pro Stream Webcam)" hangs when opened
   because NVIDIA Broadcast holds it. Either set "Microphone (NVIDIA Broadcast)" as the Windows
   Default Device (Sound settings, Recording; cpal uses Default Device, not Default
   Communications Device), or start serve with `--live-mic "NVIDIA Broadcast"`. Without either,
   SpeechCraft now tries the default for 4 s, then falls back to the Broadcast mic by itself.
3. Release builds of both apps; open OrganCraft with an organ loaded (Pite\u00e5 Extended).

## Manual checks (record results here or in the next handover)

a. Gespr\u00e4ch, Lautsprecher: ask what is loaded; he answers in period German within about a
   second; nothing changes on the console.
b. Am Spieltisch: "Spielen Sie mir die Toccata vor"; he asks, you say "Ja", the demo plays;
   the mic stays closed while the organ sounds; hold F12 to interrupt him.
c. Kopfh\u00f6rer: talk over the music; he answers.
d. Back to Gespr\u00e4ch mid-piece and say "Stopp": he stops it (changed from the original plan,
   stopping is allowed in both modes).
e. A conversation longer than 12 minutes continues after the automatic reconnect.
f. Quit OrganCraft mid-conversation: SpeechCraft ends the session within about 15 s
   (mic released).

## Open, not blocking

- organcraft `just ci` fmt-check fails on another agent's files from 6065d84 (Track C), not ours.
- Headless `voice.start` from a separate CLI or MCP process (not through the window's control
  port) ends after 15 s because nothing polls it; fine for smoke tests.
- If the OrganCraft window thread hangs, the panel's own polling thread keeps the lease alive.
- Some commit trailers name Claude Sonnet 5.5 or Haiku 5.5: those subagents wrote the code.
