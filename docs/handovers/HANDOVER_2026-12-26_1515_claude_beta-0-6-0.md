---
created: 2026-12-26T15:15+01:00
agent: claude (Opus 5.6, Claude Code)
status: 0.6.0 built and tested, not pushed, not published; the beta form is not sent
tags: [organcraft, beta, release, sound, mcp, security]
pinned_head: 724750a
pinned_dirty: false
---

# Handover: OrganCraft 0.6.0 for the Storytold beta (2026-12-26)

Asked by Sandra: "make organcraft ready for beta submission."

## State

18 commits on `main` after `6363f3e` (origin/main), all local. Release files for 0.6.0 come from
`powershell -File scripts/release.ps1` and are in `dist/`. Nothing is on GitHub yet.

Done: welcome screen, Save as WAV and `play.render`, folders for agents, louder tonewheel voice,
English voice panel, new pictures, beta form text (`docs/STORYTOLD_BETA_TODO.md`).

An independent agent then checked the built files three times. Its first check found that all sound
could stop for good after a few minutes with the tonewheel voice on (the rotor read one place past
its buffer). 0.5.0 very likely has this fault too. It also found ways out of an agent's folders. The
fixes are in 6e87f26, c6e1e37, cb991d0, 843c016 and 724750a.

## Checked

- Windows: `just ci`, 289 tests passed, 2 ignored. Linux (WSL Ubuntu, d19cd75): the same numbers,
  release build and `--smoke`.
- By the independent agent on the built files: window open for 11 minutes and later 9 minutes with
  no sound fault; 60 of 60 generated pieces rendered; both Burea organs and all four in the Pitea
  package load through the folder limits.

## Not checked

Sound by ear, a real MIDI keyboard, the installer, a Linux desktop window, macOS, the plug-in in a
host since these changes, a real failure of the sound device.

## Open

- **Sandra:** push and publish 0.6.0; take "[ALPHA]" out of the GitHub description; email and
  Submit on the form; decide whether handovers, assess reports and the beta to-do list stay in the
  public repo.
- Hard links are not detected, although the Storytold rule asks for it. Documented in
  `docs/CLI_AND_MCP.md`.
- `organcraft-mcp mcp --connect` on a port with 64 connections reports a lost connection instead of
  "too many connections".
- If the system stops asking for sound without reporting an error, `sound_problem` stays empty. A
  check of the time since the last buffer would catch it.
- Commit 0db0087 has 11 files, one more than the rule allows.
- The root `HANDOVER.md` is from 2026-12-13. This file is newer.

## Next step

After Sandra's go: push `main`, wait for CI on all three systems, then publish 0.6.0, then the form.
