---
created: 2026-12-03T01:25+01:00
agent: claude (Opus 5.5, Claude Code session 018dTunmqR6Bwdcf6BfsPP8i)
status: released v0.1.0; CI for the last push pending at writing
tags: [organcraft, release, nsis, mcpb, review-fixes]
pinned_head: release notes commit after 53edd40
pinned_dirty: false
---

# Handover: first release 0.1.0 (2026-12-03, 01:10 to 01:25)

Sandra: "make a release, with all release assets".

## Review fixes first (second agent, read-only)

The verifier confirmed three bugs, all fixed in 7c4128c:
- score.rs follow_player replaced a score opened by hand while something played: now only a new
  player start (`seen_plays`) switches the page.
- score.rs want_engraving retried a failed engraving every frame when an older one existed: the
  failed (width, size, source) is remembered.
- sheet.rs counted bar start as an onset whenever any tie end was in the bar: columns made only
  of tie ends are now left out of matching. BWV 565 97/143 bars matched, trio3a 84/161.
Unconfirmed doubts it raised (not changed): no triplet grid (gig1 10/97), legato fill also fills
real rests after notes held a third of the gap, acorde staff/bar order assumed, small cursor
step back after resume.

## Release

- `sync-craft-scaffold.ps1 -Repo organcraft` vendored start.ps1/.bat, scripts (craft-common,
  craft-floor, install-craft, release), installer/craft-installer.nsi, xtask, deny.toml,
  rust-toolchain.toml, NOTICE, ATTRIBUTION.md, CLAUDE.md (@AGENTS.md); additions only (AGENTS.md
  +66 lines, justfile + release recipes, workspace + xtask). craft.config.psd1: Mcpb on.
- mcpb/manifest.json generated from tools/list (55 tools, args `mcp`).
- Version 0.0.1 to 0.1.0; CHANGELOG [0.1.0]; CHANGELOG_LATEST.md; README Install section.
- `scripts\release.ps1 -Publish`: gates, release build, smoke (app, cli, MCP initialize), assets:
  organcraft.exe 22.8 MB, organcraft-mcp.exe 6.4 MB, organcraft-0.1.0-setup.exe 8.4 MB,
  organcraft-v0.1.0.mcpb 2.6 MB, organcraft-0.1.0-windows-x64-portable.zip (launcher extra),
  SHA256SUMS.txt. https://github.com/sandraschi/organcraft/releases/tag/v0.1.0

## Open

- Installer not test-installed by hand; binaries unsigned (SmartScreen will warn).
- xtask/Cargo.toml lacks `[lints] workspace = true` (cargo warning, vendored file).
- Queued: organ page (task 15).
