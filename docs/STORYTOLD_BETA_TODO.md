# Storytold Beta Request - OrganCraft

**Target:** https://getartcraft.com/beta (four fields: app name, email, repo, description; contact `hello@storyteller.ai`)
**Audited:** 2026-12-03 against `mcp-central-docs/integrations/storytold-artcraft/README.md` and `BETA_CANDIDATES.md` (filter of 2026-11-21), with celcraft's and giscraft's checklists as the pattern.
**Limit of this audit:** the Storytold standards themselves (`craft-contrib/standards/*.md`) are not vendored in this fleet. Items marked "not checked against the source text" were judged from the fleet's summary of them.

**Status 2026-12-30:** 0.8.0 is published with Windows, Linux and macOS packages. It starts on a clean Windows without the Visual C++ runtime, and its window opens on Ubuntu 24.04. Still open: email and Submit (Sandra), craft-libs, craft-i18n and `craft-common-actions`, the window on macOS.

**Status 2026-12-26** (version 0.6.0, committed locally, not pushed and not released):
- **Closed:**
  - agent folders (rule 18 of `AGENTS.md`), with a startup test modelled on RFC-0090;
  - the control port refuses commands sent by a web page;
  - welcome screen on the 3-3-1 pattern, and Save as WAV;
  - pieces play without an installed organ; the voice panel is in English;
  - the portable zip was started with an empty profile on the development PC, and the tests ran on Ubuntu (WSL).
- **Still open:**
  - push, release 0.6.0 and the GitHub description, which still starts with "[ALPHA]" (Sandra);
  - email and Submit (Sandra);
  - craft-libs, craft-i18n and `craft-common-actions` callers;
  - the window on Linux and macOS, a PC without the development tools, and an unsigned `.dmg`.

**Status 2026-12-13, evening** (Tier 3 and the start of Tier 4 of the PRD):
- **Closed today:**
  - macOS in CI (green);
  - a release workflow for macOS and Linux;
  - `packaging/env.sh`;
  - light-skin screenshots;
  - `docs/gaps.md` and `docs/target-app-parity.md`;
  - the clean-room and non-affiliation statement in `NOTICE`;
  - numeric entry for the volume, swell, reverb, crescendo and drive sliders;
  - DAW end-to-end runs in REAPER and SoundCraft (BWV 565 on Pitea, played live and bounced; see `docs/DAW_TESTS.md`).
- **Still open:**
  - the release workflow has not run on a tag yet;
  - craft-libs and craft-i18n;
  - `craft-common-actions` callers;
  - the App ID;
  - a fresh-clone and clean-machine check;
  - the decisions marked "Sandra" below.

---

## The request (ready to paste once the P0 items are closed)

**App name:** OrganCraft

**Email:** (Sandra fills this in)

**Repo:** https://github.com/sandraschi/organcraft (public since 2026-12-07)

**Description:**

> OrganCraft is a virtual pipe organ in pure Rust. It loads recorded organs in the open GrandOrgue file format (`.organ`, `.orgue`) and plays them from a MIDI keyboard, the mouse or a music file, with release tails, tremulants, swell boxes and couplers. Without a recorded organ, a built-in tonewheel organ plays at once; the welcome screen leads to two free organs that install with one click. The console shows drawknobs, manuals and pedalboard, a Score page follows the music on organ staves, and any piece can be saved as a 24-bit WAV file. 185 free organ scores can be downloaded from the Mutopia Project. It also runs as a CLAP instrument in a DAW, with its own editor (tested in REAPER and SoundCraft). Every function is a command: the window, the command line and the MCP server share them, and an agent only gets the folders you name. In the window, the assistant asks before it changes the organ. Clean room: no GrandOrgue code, and protected commercial sample sets are never decrypted. MIT OR Apache-2.0, no unsafe code outside the plug-in's C interface, more than 280 automated tests. Beta: used and tested on Windows; Linux and macOS packages are built, but their windows have not been tried on a real desktop yet.

**Category pitch (for the Discord or a reviewer, not the form):** the desktop instrument for organists. Nothing in the 18 first-party apps or the community apps in the launcher (SolidCraft, MailCraft, NoteCraft) plays an instrument; SoundCraft is a DAW. A search of `storytold` repos, `craft-launcher` issues and `craft-contrib` issues for "organ" on 2026-12-03 found nothing.

## Already in place (2026-12-03)

- [x] `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE` (non-affiliation), `ATTRIBUTION.md` with one row per asset file, enforced by `cargo xtask assets`.
- [x] `license = "MIT OR Apache-2.0"` in the workspace; `deny.toml` licence allowlist.
- [x] `#![forbid(unsafe_code)]` and the unwrap/expect/panic denies on all seven crate roots, plus `unwrap_used`, `expect_used`, `panic` = deny in `[workspace.lints]`.
- [x] Vendored `xtask` (`ci`, `assets`, `layers`, `wasm`, `deny`, `version`, `ico`); `rust-toolchain.toml`.
- [x] Zero sibling path dependencies: every `path =` dependency points inside the workspace.
- [x] Crate layering: odf, dsp, capture and ai have no UI dependencies; only `organcraft-app` uses egui.
- [x] One command bus (64 commands on 2026-12-03, 111 on 2026-12-13) behind GUI, CLI, live control port and MCP.
- [x] Release v0.1.0: `organcraft.exe`, `organcraft-mcp.exe`, the setup exe, the mcpb bundle, a portable zip as an extra, and `SHA256SUMS.txt`.
- [x] Screenshots in the README (console, score, organ, music, demo).
- [x] First-run welcome, Help Center from `HELP.md`, keyboard shortcut sheet (F1), command palette (Ctrl+K), Ctrl+wheel zoom.
- [x] Clean room: `AGENTS.md` rule 23 forbids reading GPL, LGPL or AGPL source; OrganCraft reads GrandOrgue's file format, not its code. `docs/THIRD_PARTY.md` lists every crate licence (the two with a GPL option, `r-efi` and `self_cell`, are used under MIT or Apache).
- [x] Say the clean-room point about GrandOrgue in so many words: `NOTICE` has it since 2026-12-13, with a non-affiliation sentence (before, `NOTICE` had neither, although this list said so).

## P0 - Hard submission blockers

- [x] **The repo is private.** Made public on 2026-12-07. Reviewers cannot open the Repo field. Making it public is Sandra's decision (it cannot be undone in practice once cloned). Before that, check the handover files and `reports/` for anything she would not publish.
- [x] **CI on three platforms.** Done 2026-12-13: `test-macos` job, green on `4e10c85` and later. `.github/workflows/ci.yml` runs on windows-latest and ubuntu-latest only. Add macos-latest. The last three runs were cancelled by newer pushes (concurrency), so a green run on the current commit still has to be confirmed. `cpal` and `midir` build on macOS, but nobody has tried.
- [x] **Release artifacts for macOS and Linux.** v0.5.0 on GitHub has them (checked 2026-12-26). Before that: `.github/workflows/release.yml` builds `organcraft` and `organcraft-mcp` for macOS arm64 and Linux x64 on a tag and adds `SHA256SUMS-macos-linux.txt`; it has not run yet (first run with v0.4.0). `scripts/release.ps1` builds Windows only. giscraft's `release.yml` publishes all three and is the model.
- [x] **`packaging/env.sh`.** Added 2026-12-13.
- [x] **Light-mode screenshots.** `docs/screenshots/console-light.png` and `first-start-light.png` (2026-12-13), in the README. Whether the standard needs `docs/images/` is still unchecked. All five are in the Baroque (dark) skin. Add at least console and score in Light. The standard wants them under `docs/images/`; this repo uses `docs/screenshots/`. Not checked against the source text whether the path matters.
- [x] **`AGENTS.md` against RFC-0072 (`standards/app-agents.md`).** The duplicate `## This repository` heading was removed on 2026-12-13; rule 9 names `organcraft-clap` as the unsafe exception. Not checked against the source text.

## P1 - Naming and documentation (RFC-0029)

- [x] **`docs/feature-names.md`.** Written 2026-12-13; the tonewheel and rotary names in the UI renamed. Record each third-party name and why it is allowed or removed.
  - "GrandOrgue" (23 uses in code): the file format OrganCraft reads (`.organ`, `.orgue`). Interoperability, expected to be allowed. Keep it to format statements in the UI ("GrandOrgue sample sets"), never as a feature name.
  - "Hauptwerk" in code (6 uses): the German name of the Great division, a stop-list word, not the product. Allowed; note it.
  - "Hauptwerk" the product (7 mentions in `docs/OTHER_ORGAN_APPS.md`), plus the other products on that page: the standard bars third-party product names in READMEs and help. Either move the comparison off the repo (wiki or Sandra's site) or reduce it to a factual "reads the same files as" note. Not checked against the source text.
  - `docs/HARDWARE.md` names keyboard and pedalboard products as examples of MIDI hardware, with prices. Hardware that sends MIDI is an interoperability statement, but a reviewer may want the names out of the repo. Not checked against the source text.
- [x] **`docs/target-app-parity.md` and `docs/gaps.md`.** Written 2026-12-13. `FEATURES.md` already marks Implemented, Partial and Planned; derive both from it.
- [ ] **Recording a real organ.** The welcome text and description say "first tools". The capture session has never run on a real organ. The key clicker (`hardware/clicker/`) now has drawings, printed parts and RP2040 firmware, but it has not been built or tested. Keep the wording that modest until it has.
- [ ] **DIY pedalboard, built with MakerCraft in a makerspace.** Sandra wants the beta request to show the DIY side: the pedalboard in `hardware/pedalboard/` built in a Vienna makerspace (Happylab for wood and printing, Metalab for electronics) with [MakerCraft](https://github.com/sandraschi/makercraft) as the bench; see makercraft `docs/ORGANCRAFT.md`.
  - [x] Design: drawings, cut list, DXF, 11 STLs, Pico firmware. `makercraft-mcp project-inspect hardware\pedalboard` on 2026-12-03: all 11 STLs watertight and fit an Ender-3 class bed, 184 printed parts, about 789 g PETG.
  - [ ] Build and play one key first (`ELECTRONICS.md` section 7), then the whole board; photograph it for the README.
  - [ ] Once it plays, add one sentence to the description ("an open DIY MIDI pedalboard design to build in a makerspace") and a photo to the screenshots. Until then, leave it out of the description.
  - [x] Clicker STLs: `crank_disc.stl` (4 degenerate triangles, 4 non-manifold edges) and `module_plate.stl` (unwelded seam) failed MakerCraft's watertight check. Fixed 2026-12-03: `clicker.py` now welds on a 0.1 micron grid, drops degenerate faces and re-reads every written STL with an exact edge check; `project-inspect hardware\clicker` reports all 11 parts watertight.

## P2 - Shared crates and accessibility

- [ ] **craft-libs and craft-i18n (RFC-0040, RFC-0074).** OrganCraft uses its own settings, keymap and strings. Adopt `craft-settings`, `craft-keymap`, `craft-atomic` where they fit, and move UI strings to a `craft-i18n` catalog. This is the largest item (estimate 2 to 3 days).
- [ ] **`craft-common-actions` CI callers**, gated by `if: github.repository_owner == 'storytold'`.
- [~] **Accessibility (RFC-0014).** Every command is reachable from the palette and the menu bar. Numeric entry done 2026-12-13: volume, swell, reverb, crescendo and drive show their value in per cent and take a typed one. Missing: a kittest keyboard-path check. Not checked against the source text.
- [ ] **App ID** `ai.storyteller.organcraft`, or a community ID pending the catalog decision.

## P3 - Final checks before pressing Submit

- [ ] Fresh clone on a machine without the fleet: `cargo xtask ci` passes; the app starts with no organ installed and the welcome leads to Find Organs.
- [ ] Clean-machine install of the setup exe.
- [ ] Re-read the description against the README on the day; update the test count (202 passing on 2026-12-13, 292 on Windows and Linux on 2026-12-26, workspace).
- [ ] Submit the four-field form.

## Decisions only Sandra can make (2026-12-13)

- **Release v0.4.0.** It publishes a GitHub release: the tag starts `release.yml` (first run for macOS and Linux) and `scripts/release.ps1` builds the Windows assets. Tell me to go ahead.
- **Product names in `docs/OTHER_ORGAN_APPS.md` and `docs/HARDWARE.md`.** Keep them (factual comparison, MIDI hardware examples), reduce them to "reads the same files as", or move them off the repo.
- **App ID.** `ai.storyteller.organcraft` or a community ID.
- **Email** in the form.
- **Submit** the four-field form at https://getartcraft.com/beta.

## Sandra's checklist from the 2026-12-13 review (state on 2026-12-14)

1. **Windows package.** Done: the launcher zip has `organcraft.exe` at the top level, with no
   root folder (checked in a dry run of `scripts/release.ps1`). The per-user setup stays as an
   extra. No MSI: the WiX toolset is not installed on Goliath.
2. **Linux and macOS packages.** Built by `release.yml` in a workflow_dispatch run on 2026-12-14
   (artifacts only):
   - `organcraft-0.3.0-linux-x64.tar.gz` (bin/ and share/ with desktop file, metainfo and icon)
     and `organcraft-0.3.0-linux-x86_64.AppImage`;
   - `organcraft-0.3.0-macos-arm64.tar.gz` and `.dmg` (OrganCraft.app, unsigned).

   In an Ubuntu 22.04 container the CLI runs (`--version`, `commands`, `run --cmd
   craft.health`), the window binary has no missing library, and the AppImage unpacks with
   AppRun, desktop file and icon. Not tried: the Linux window on a desktop, and anything on a Mac.
3. **One SHA256SUMS.txt.** `checksums.yml` writes one over every release asset and deletes
   `SHA256SUMS-macos-linux.txt`. `release.yml` calls it after publishing; `release.ps1` dispatches
   it after the Windows uploads. It has not run on a real release yet.
4. **Bundle id and publisher.** Done: `dev.sandraschi.organcraft` (the CLAP id) and Sandra
   Schipal, in `packaging/` (desktop file, metainfo, Info.plist).
   - Website (GitHub Pages): not set up. Turning Pages on publishes a site, so that is
     Sandra's call.
5. **Non-affiliation line under the title.** Done, in the Storytold style.
6. **PRIVACY.md and gaps against GrandOrgue and Hauptwerk.** Done. PRIVACY.md is checked against
   the code; it found the assistant's state text sending an organ's full path, which now sends
   the file name only.
7. **Root tidy.** Done: the 17 dated handovers are in `docs/handovers/`; the current
   `HANDOVER.md` stays at the root, as the fleet handover standard and `AGENTS.md` expect.
8. **Video, screenshots, testers wanted.**
   - Light and dark screenshots are in the README.
   - Video: not made.
   - "Testers wanted" issue: drafted below, not opened (opening it publishes).
9. **craft.ing, then Storytold on Discord.** Texts drafted below; submitting is Sandra's.

### Draft: "Testers wanted" issue

> **Testers wanted: OrganCraft, a pipe organ in pure Rust (beta)**
>
> OrganCraft plays GrandOrgue-format pipe organ sample sets from a MIDI keyboard, the mouse or
> a MIDI file, and runs as a CLAP instrument in DAWs. Before any organ is installed it plays a
> built-in tonewheel organ, and the Welcome installs a free organ by Lars Palo with one click.
>
> What would help most:
> - Windows: does the first start make sound, and does the starter organ install and play?
> - Linux and macOS (new packages from 0.4.0): does the window start, does MIDI work?
> - DAW users: OrganCraft.clap in your host (REAPER, Bitwig, others), with a big set.
>
> Please report with the OrganCraft version, your OS, the sample set and what you did. Privacy:
> see PRIVACY.md; nothing is sent anywhere unless you use the downloads or the assistant.

### Draft: craft.ing listing

> **OrganCraft**: a virtual pipe organ in pure Rust. Plays GrandOrgue-format sample sets with a
> drawknob console, a following score and 185 free organ scores; a built-in tonewheel organ and
> one-click free starter organs; a CLAP plug-in for DAWs; every function as a CLI command and
> MCP tool. MIT OR Apache-2.0. https://github.com/sandraschi/organcraft

### Draft: question to Storytold on Discord

> Hi, I'm Sandra (sandraschi). I've built OrganCraft, a virtual pipe organ on the craft-app
> pattern: pure Rust, egui, one command bus behind the window, a CLI and an MCP server, MIT OR
> Apache-2.0, and a CLAP instrument. It is listed on craft.ing. Would a community catalog entry
> for an instrument app be welcome? Repo: https://github.com/sandraschi/organcraft

