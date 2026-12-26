---
created: 2026-12-26T17:14+01:00
agent: claude (Opus 5.6, Claude Code)
status: 0.6.0 rebuilt and tested, not pushed, not published; the beta form is not sent
tags: [organcraft, beta, release, mcp, security]
pinned_head: 2a34922
pinned_dirty: false
---

# Handover: OrganCraft 0.6.0, final build (2026-12-26)

Read `HANDOVER_2026-12-26_1515_claude_beta-0-6-0.md` first; this file only says what changed since.

## Changed in 2a34922

- Agents: a file that is a hard link is refused. The samples an organ names are not checked for
  that, nor is a folder swapped between check and opening (`docs/CLI_AND_MCP.md`).
- `sound_problem` also reports a system that stops asking for sound without an error, after 5 s.
- A client over the limit of 64 connections is told "too many connections".

## Checked

- Windows: 292 passed, 2 ignored; release files rebuilt from 2a34922, checksums match. The portable
  zip was started with an empty profile: window, `play.render`, an outside file refused.
- Linux (WSL Ubuntu, 2a34922): 292 passed, 2 ignored; release build, `--smoke`, refusal without folders.
- Not run for these last changes: the independent check. The list "Not checked" of the earlier
  handover still holds.

## Open

Only Sandra: push and publish 0.6.0, "[ALPHA]" in the GitHub description, email and Submit on the
form, whether internal documents stay in the public repo.
