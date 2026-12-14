# OrganCraft v0.4.0

Changes since v0.3.0:

- hardware(pedalboard): build manifest in six assemblies for MakerCraft
- ´╗┐docs: HELP and CHANGELOG for Edit menu Undo/Redo
- app: Edit menu Undo/Redo of stop changes; specs for delegated gaps
- clap: control port grows from 14 to 21 commands
- feat(core,clap): switch panel in the plug-in editor, saved with the project
- perf(core,clap): the plug-in editor rereads the console only on change
- feat(app): a Learn button per swell box; screenshots skip the Welcome
- docs: beta checklist state, new packages in README and Getting started, drafts
- build(release): Linux tar.gz and AppImage, macOS tar.gz and dmg, one SHA256SUMS, flat zip
- docs,fix(app): PRIVACY.md, non-affiliation line, gaps against GrandOrgue and Hauptwerk
- docs: bring the user and developer docs up to date
- feat(core,app): ui.* window commands, coupler/tremulant set_all, screenshot script
- feat(core,mcp): organs.installed; MCP hints from the catalog; CLI/MCP gap audit
- build: cargo xtask ci green, and in GitHub CI
- build: cargo xtask alias, so a fresh clone can run the quality gate
- feat(app),docs: numeric entry for the level sliders; NOTICE clean room; beta checklist
- test(daw),fix(clap): SoundCraft end to end; editor says Loading while silent; ra7 on the mono sum
- test(daw),fix(clap): REAPER end-to-end test; one decode across a rate change
- test(daw): REAPER driver clicks Still Evaluating on the evaluation reminder
- fix(clap,core): no allocation drawing registrations; loader review fixes
- docs: plug-in loader in CHANGELOG, FEATURES and DAW_TESTS
- feat(clap,core): decode sample sets on a loader thread
- docs: light-skin screenshots, gap map, target-app parity
- feat(app,core): play the tonewheel voice from the empty Console
- docs: kanban vendored, beta checklist and notices
- build: vendor the kanban board, drop the craft-biz git dependency
- chore: names users see, unsafe exception, AGENTS.md, current feature docs
- feat(core,app): first start makes sound; one-click starter organs
- fix(clap,core): review findings: no lost host events, one decode, no allocation per key
- test(daw): Registration, Program Change and editor checks in REAPER; docs
- fix(clap): editor fonts, fit to the host frame, accessible sliders; engine tests
- fix(core): draw switch-wired stops with their own switch

## Install

Download the per-user `organcraft-0.4.0-setup.exe` (no admin rights, adds a
Start Menu entry and an uninstaller) or the plain `.exe` files below.
`SHA256SUMS.txt` lists the checksums. The owner's manual is attached as PDF
(print, A5) and EPUB (phone, tablet, e-reader). The exes are unsigned:
Windows SmartScreen may ask, choose "More info" then "Run anyway".

---

_Previous release notes, kept for reference (full history in CHANGELOG.md):_

## OrganCraft 0.3.0 (2026-12-07)

Partitioned FFT IR convolution reverb, progressive Crescendo pedal, ODF `[SwitchNNN]` + round-robin
attacks, `OrganCraft.clap` native egui editor window + NSIS bundling, expanded *Gespraech mit Bach*
with biography skill and 10 playable Brandenburg/Bach melodies, and DesignCraft Owner's Manual
booklet. 100 commands, 0 clippy warnings, `stdout-pure` MCP stdio.

**Highlights**

- **Gespraech mit Bach (Biography & Live Melodies)**: Bundled `organcraft-bach-life-and-works`
  skill (Eisenach through Leipzig, family, Silbermann/Trost organ tests, Potsdam 1747, Brandenburg
  Concertos 1-6) and offline Format 1 SMF melody synthesizer (`melody.list`, `melody.play`) with 10
  curated themes (`brandenburg_2`..`5`, `air_bwv1068`, `jesu_joy`, `wachet_auf`, `wtc_c_major`,
  `bach_motif`, `toccata_565`) wired into `TALK_TOOLS` / `PLAY_EXTRA_TOOLS`. Plus SpeechCraft
  heartbeat, keyboard focus, screen-reader live regions, and lost-context notice.
- **CLAP 1.2.2 Native Editor & NSIS Bundling**: Windows `egui-baseview` CLAP GUI editor window for
  `OrganCraft.clap` with lock-free `rtrb` UI-to-audio messaging, plus automatic installation of
  `OrganCraft.clap` into `%LOCALAPPDATA%\Programs\Common\CLAP\` via the Windows NSIS installer.
- **Acoustic Realism & ODF Completeness**: Partitioned FFT stereo Impulse Response convolution
  reverb (`organ.ir_load`, `organ.ir_clear`), progressive Crescendo pedal (`combo.crescendo` +
  Console slider), ODF `[SwitchNNN]` logic (`switch.set`), and round-robin alternative pipe attacks
  (`PipeNNNAttackCount`).
- **Owner's Manual & Platform Hygiene**: DesignCraft A5 PDF + EPUB 3 Owner's Manual, UTF-8 BOM
  tolerance on `organcraft-mcp` stdio (fixes PowerShell 5.1 probe), `xtask` workspace lints, and
  portable `ORGANCRAFT_BACH_DEPOT` lookup.
