---
created: 2026-12-07T01:14+01:00
agent: claude (Opus 5.5, Claude Code session 018dTunn4NCKD5kkkGZQWhn9), bug-fix subagent
status: done, manual listening test still pending (needs Sandra)
tags: [organcraft, speechcraft, voice, gemini-live, bach, talk-to-bach, bugfix]
pinned_head: c42e093
pinned_dirty: true (not ours: another agent's uncommitted CLAP/engine work in the main checkout)
---

# Handover: talk to Johann Sebastian, second bug-fix round (2026-12-07)

Follows HANDOVER_2026-12-04_0127_claude_talk-to-bach.md. Fixed the defects the reviews had
parked. Done in temporary git worktrees, so the other agents' uncommitted work in both main
checkouts stayed as it was.

## SpeechCraft (speechcraft d67461b..84731a4)

- A reconnect resets the barge-in and the turn in progress (his next answer is no longer silent).
- More than 5 reconnects within 120 s end the session (reason `connection_lost`, error event).
- Relay: a non-UTF-8 reply or a write timeout is a failed tool call, not "app gone".
- VoiceMeeter and VB-Audio inputs count as loopback and are never picked by themselves.
- A microphone or speaker lost mid-session ends it (reason `mic` / `speaker`, error event
  "Mikrofon getrennt (...)" / "Lautsprecher getrennt"); `AudioIo::failed`.
- A tool answer that outlives its connection is not sent on the new one (the resumed session
  never issued that call) and logs an error event naming the tool.

## OrganCraft (this commit and the two before it)

- `voice.status` answers from the window's availability check while it is under 10 s old
  (`Session::set_voice_available`); the window now checks every 5 s whether or not the chat
  dock is open, and every successful poll renews it. Headless, it still asks SpeechCraft.
- Heartbeat: `eframe::App::logic` stamps it (also while minimized); the poll thread skips
  polling once it is older than 10 s, so a hung window lets SpeechCraft's 15 s lease end the
  conversation.
- Accessibility: notices, errors, end messages and "Mikrofon: ..." are live regions; focus
  goes to Beenden when a conversation starts (one id while connecting and running) and back
  to "Mit Johann Sebastian sprechen" when it ends, unless she has put focus elsewhere; Space
  or Enter held on the focused hold button works like F12.
- A reconnect without a resumption handle shows "Verbindung erneuert, das bisherige
  Gespräch ist ihm nicht mehr bekannt."
- Docs: HELP.md and docs/CLI_AND_MCP.md say a CLI/MCP `voice.start` ends after about 15 s
  unless something polls; plan Task 12 Step 2 (d) and (f) corrected.

## Open

- Sandra's running `speechcraft-mcp --serve` (pid 50196) is still the old binary; rebuild and
  restart it (with her Gemini key) before the listening test (plan Task 12).
- Not exercised with real devices: unplugging a mic or speaker mid-session (only an injected
  failure is tested), keyboard focus and screen reader output in the real window.
