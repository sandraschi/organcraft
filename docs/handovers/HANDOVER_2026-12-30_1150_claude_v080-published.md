---
created: 2026-12-30T11:50+01:00
agent: claude (Opus 5.6, Claude Code)
status: 0.8.0 is published; the beta form is not sent
tags: [organcraft, release]
pinned_head: f2b58e9
pinned_dirty: false
---

# Handover: OrganCraft 0.8.0 is published

- **Release:** https://github.com/sandraschi/organcraft/releases/tag/v0.8.0, tag on `dcc1520`, after Sandra's go in chat.
- Replaces the "Next step" of `HANDOVER_2026-12-30_0612_claude_v080-ready.md`; its limits still hold.

## State

- Windows files built from `dcc1520`; Linux and macOS files from `f2b58e9` (only documents differ), workflow run 52724928064.
- All ten files were compared with the tested ones by checksum. Tested: Windows incl. a clean sandbox; Linux on
  Ubuntu 24.04 (command line, agent server, a rendered piece, AppImage start check, window opens). macOS: only file
  type and version; GitHub's Mac passed the tests.
- The tag's own `release.yml` run (52733874801) was cancelled on purpose: it would have replaced the tested files.

## For the next release

A tag push makes the release public before anyone can check the files (`draft: false`). Used here instead: start
`release.yml` by hand on `main`, test, fill a draft, publish it, cancel the run of the tag.

## Next step

Sandra: email and Submit; the text is in `docs/STORYTOLD_BETA_TODO.md`.
