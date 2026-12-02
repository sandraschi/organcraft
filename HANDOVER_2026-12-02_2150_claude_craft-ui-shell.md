---
created: 2026-12-02T21:50+01:00
agent: claude
status: done
tags: [organcraft, egui, craft-ui-standard, menu-bar, help-center, settings]
pinned_head: 1ed80af
pinned_dirty: true
---

# Handover 2026-12-02 21:50 (claude): window up to craft UI standards

Ask: "bring the ui up to craft standards". Standards read: `CRAFT_MENU_BAR_STANDARD.md`,
`EGUI_DESKTOP_UI_AND_PARITY.md` (guardrails, 4.1, 4.2, 4.4, 4.6), `CRAFT_FLEET_RULES.md`, PRD
section 6. Claim: `mcd/operations/session-log/craft-claim-claude-2026-12-02.md` (DevCraft claim
tool failed: its repo root points at C:\Windows\System32).

## Done

- `crates/organcraft-app` split into `main`, `actions`, `shell`, `pages`, `help`, `console`,
  `skins`, `library`, plus `build.rs` (see `docs/DEVELOPMENT.md`).
- 8-menu bar with `switch_on_hover`; 10-item Help menu minus Bundled Skills (no skills shipped).
  One action table drives menus, command palette (Ctrl+K, Ctrl+Shift+P), shortcut sheet (F1,
  Ctrl+/) and shortcut handling; 8 actions run through catalog commands.
- Pages: Console, Library (cards, search, Load), MIDI, Settings (Appearance, Audio, MIDI,
  Library folders, Agents and MCP, AI and Chat, Reset), Help Center.
- Help Center renders `HELP.md` (rewritten: 7 required sections, old content kept).
  Licenses & Notices renders `docs/THIRD_PARTY.md`, generated from `cargo metadata` by
  `scripts/notices.ps1` (`just notices`). About shows commit and build date.
- Painted sun and moon toggle, follow-system theme, hairlines, 16 px body type, zoom persisted,
  status bar bottom/top/off, tab bar hideable.
- Background organ load with progress (`load_organ_with_progress`, `Session::install_loaded`).
- Console divisions packed into rows by width; long stop names shrink to fit the knob.
- `--page NAME` start option.

## Verified

- 72 tests (`cargo test --workspace`), 19 in the app: menus, pages, Settings sections, Help
  items, shortcuts, palette, refusal without an organ, old `ui.json`, glyph guard, WCAG
  contrast for every text pair of every skin, light rails at 3:1, action/catalog parity.
- clippy `-D warnings`, fmt, `--smoke` (prints menus, action parity, help tabs).
- By eye on Goliath (DPI-aware PrintWindow, release build): Console, Library during load,
  Help, Settings in Baroque; Help, Settings, Console in Light; live MCP `--connect 14134`
  drew Bourdon 32' in the Pedale on screen.
- Found by tests or eye and fixed: Dark retired-knob label 3.31:1, light slider rails nearly
  invisible, selected tab text on gold, help text not wrapping, mixed slashes in library
  paths, Grand Orgue and Pedale hidden off to the right, "Gedacktpommer" cut by the knob rim.

## Not done (deliberate or out of time)

- LLM settings card (`EGUI 4.6`): not built. Nothing in OrganCraft uses a model; the PRD puts it
  with the chat at Tier 2. Settings > AI and Chat says this plainly.
- PNG goldens (`egui_kittest` wgpu snapshots): not added; unknown whether the Windows CI runner
  can render. Behaviour tests only.
- Undo and Redo: shown disabled with "planned".
- Close Organ: no engine unload command yet, so no menu item.
- Command palette, shortcut sheet, Licenses and About dialogs were not looked at by eye (tests
  only). Light skin Library and MIDI pages not looked at.
- Not touched: shared craft skin system (craft-biz-ui), start scripts, installer.

## Next

1. A second agent should verify this block (fleet rule: never verify your own work).
2. Installer and v0.1.0; PNG goldens if CI can render.
3. Multi-rank stops, then cutting capture takes into pipes.
