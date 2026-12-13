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
| Loading a big set from a project blocks the host | Decoded on `activate` on the host's main thread (Pitea about 30 s). The editor's Open organ already decodes off the lock. |
| Allocation on the audio thread for Program Change and registrations | Key presses allocate nothing since 2026-12-13. |
| Editor reads the console under the notes' lock | Short, but a published snapshot would remove it. |
| Tutti headroom | Pitea, every stop and coupler, 936 voices: 5 s rendered in 3.9 s on one core. |
| No switch panel in the editor | Switch-wired stops draw with their knob switch; other switches keep the set's defaults. |
| Editor on macOS and Linux; Bitwig | Windows only so far; tested in REAPER and SoundCraft. |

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
