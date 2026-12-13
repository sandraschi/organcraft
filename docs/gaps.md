# Gaps

What OrganCraft does not do yet, or does only in part, and which tier of the PRD
(`mcp-central-docs/projects/organcraft/PRD.md`, section 9) takes it on. Source of truth for the
status of each feature: [FEATURES.md](FEATURES.md). Updated 2026-12-13.

## Tier 3 - beta readiness (open items)

| Gap | Note |
|---|---|
| macOS release not yet produced | CI job and release workflow exist since 2026-12-13; the first tagged release will be the first macOS build users get. |
| Light-mode screenshots | All README screenshots are in the dark Baroque skin. |
| craft-libs and craft-i18n | Own settings, keymap and strings today; the largest open Tier 3 item. |
| Release 0.4.0 | After the items above. |

## Tier 4 - the plug-in

| Gap | Note |
|---|---|
| Loading a big set from a project blocks the host | Done 2026-12-13: decoded on the plug-in's own thread; offline renders wait for it; one decode across a host's second activate. |
| Allocation on the audio thread for Program Change and registrations | Done 2026-12-13: nothing allocates there (counting-allocator test). |
| Editor reads the console under the notes' lock | Short, but a published snapshot would remove it. |
| Tutti headroom | Pitea, every stop and coupler, 936 voices: 5 s rendered in 3.9 s on one core. |
| No switch panel in the editor | Switch-wired stops draw with their knob switch; other switches keep the set's defaults. |
| Editor on macOS and Linux; Bitwig | Windows only so far; tested in REAPER and SoundCraft, each with a suite and an end-to-end run (BWV 565 on Pitea, played live and bounced). |
| A live session is silent while a project's set decodes | About 30 s for Pitea. A progress note in the editor exists ("Loading ..."); the host shows nothing. |
| One REAPER check out of limit | Settled 2026-12-13: the rotary cabinet's angle; the check compares the mono sum now (0.11 dB apart). |

## Command line and MCP (audit 2026-12-13)

Every one of the bus commands (104 at the audit, 111 after the fixes) is a CLI command (`organcraft-mcp run`, `commands`), an MCP
tool and a live-control command, because all three list the bus catalog. The audit looked for
what the window can do that the catalog cannot, and for wrong MCP annotations.

| Gap | Note |
|---|---|
| Installed organs could not be listed | Fixed 2026-12-13: `organs.installed` (the Library page's scan, moved into `organcraft-core`). Before, an assistant saw only the starter organs. |
| MCP annotations | Fixed 2026-12-13: `openWorldHint` and `destructiveHint` come from the catalog (`CommandSpec::open_world`, `destructive`), also in `commands --json`. Before, `llm.models`, `llm.test`, `speech.say` and `voice.start` (text to a cloud model or voice) were not marked open-world, and only `midi.delete` was marked destructive; now also `sampleset.remove`, `midi.map_clear`, `combo.store`, `capture.build_odf`, `capture.package`. |
| Window navigation and a screenshot of the live window | Fixed 2026-12-13: `ui.state`, `ui.page`, `ui.screenshot` (egui photographs its own next frame; an existing file is never overwritten). They need the open window (`organcraft --control PORT`); a headless session says so. `scripts/screenshots.py` uses them for the README screenshots. The DAW tests still photograph the plug-in's editor inside the host with PrintWindow: that window belongs to the host. |
| All couplers off, all tremulants off | Fixed 2026-12-13: `coupler.set_all`, `tremulant.set_all` (with undo, like `stop.set_all`). |
| Skin and zoom | Fixed 2026-12-13: `ui.skin`, `ui.zoom`. |
| The CLAP plug-in's control port | Open. 14 commands of its own (stops, couplers, tremulants, registrations, combinations, gain); no tonewheel, tuning, storing combinations or `organs.*`. |

## Tier 5 - the Hauptwerk gap

| Gap | Status in FEATURES |
|---|---|
| Recorded wave tremulants | Planned (synthesised tremulant is Partial) |
| Combinations defined in the ODF | Planned (OrganCraft's own generals, divisionals and stepper work) |
| Photographic console from the set's images | Planned |
| One expression pedal per swell box | Planned (one pedal moves all boxes) |
| MIDI learn monitor, per-input channel mapping, hot-plugged inputs | Planned |
| Undo and Redo of stop changes | Planned (shown disabled) |
| PNG parity goldens | Planned |
| Windchest pressure model | Partial (first order) |
| An optional algorithmic room next to the church reverb and impulse responses | Idea from the closed PR #1 |

## Tier 6 - other instruments and surfaces

| Gap | Status in FEATURES |
|---|---|
| Theatre organ second touch and traps | Planned |
| Tonewheel demo programme and vibrato | Planned (the tonewheel voice itself is Implemented) |
| Orchestrion | Partial (data only) |
| Tablet/web panel | Planned |

## Recording track (needs hardware)

| Gap | Status |
|---|---|
| Plunger hat and key clicker | Designed (drawings, printed parts, firmware), not built; protocol tested in memory |
| Robot arm over MCP | Planned (returns `not_implemented`) |
| Multi-perspective microphone alignment | Planned |
| Recording a real organ | Never run on a real organ yet |
