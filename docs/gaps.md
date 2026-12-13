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
| Editor on macOS and Linux; Bitwig | Windows only so far; tested in REAPER (suite and an end-to-end run with BWV 565) and SoundCraft. |
| A live session is silent while a project's set decodes | About 30 s for Pitea. A progress note in the editor exists ("Loading ..."); the host shows nothing. |
| One REAPER check out of limit | ra7 (reopened tonewheel project as loud as the original): -1.31 and -1.35 dB against 1.0 dB in the last two runs. Likely the rotary cabinet's angle; not proven (see DAW_TESTS.md). |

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
