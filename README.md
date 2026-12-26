# OrganCraft

<sub>OrganCraft is an independent, open-source project and is not affiliated with, sponsored by or endorsed by the GrandOrgue project, Milan Digital Audio (Hauptwerk), Storyteller or any sample-set producer; their names are used only to say which files OrganCraft reads and for comparison.</sub>

**Status: beta**, tested on Windows. A pure-Rust pipe organ workbench on the Storytold craft-app harness
(see storytold/artcraft): host GrandOrgue-format sample sets, make new sample sets from recordings
of real organs, and model instruments that were never sampled. It subsumes `grandorgue-mcp`.

> **Owner's Manual (Read on iPhone / Tablet / Desktop)**: Download the [**EPUB 3 e-book**](https://github.com/sandraschi/organcraft/releases/download/v0.4.0/organcraft-manual-v0.4.0.epub) (Apple Books, Kindle, Kobo, Calibre) or the [**Print-Ready A5 PDF**](https://github.com/sandraschi/organcraft/releases/download/v0.4.0/organcraft-manual-v0.4.0.pdf) ([source files](docs/booklet/)).

> **Not for piracy.** OrganCraft plays and produces sample sets the user has the right to use. No
> decrypting or converting of protected commercial sets, no downloads from unauthorised sources.
> Recording a real organ happens only with the written consent of its owner.

![Console with keyboard and pedalboard](docs/screenshots/console.png)

Light skin, and the first start with no organ installed: the built-in tonewheel organ plays at once while you pick a starter organ.

![Welcome screen in the light skin](docs/screenshots/welcome-light.png)

![Console in the light skin](docs/screenshots/console-light.png)

![First start: tonewheel organ and clickable keyboard](docs/screenshots/first-start-light.png)

## What it does

- **Plays at once**: before any organ is installed, the built-in tonewheel organ plays from a
  MIDI keyboard, the mouse or a music file, and Setup installs one of two free starter organs by
  Lars Palo with one click.
- **Plays real organs**: GrandOrgue sample sets and `.orgue` packages, all MIDI keyboards with no
  set-up, a console with drawknobs, keyboards and a radiating pedalboard. Organs load in the
  background with a progress bar (Piteå Extended, 61 stops, 3.8 GB in memory: 27 s on 2026-12-13).
- **Writes sound files**: Save as WAV turns a piece into a 24-bit WAV, faster than it plays.
- **Brings the music**: 185 free Mutopia organ scores, a demo programme of famous pieces with
  registrations, an arranger that puts any MIDI file on manuals and pedal.
- **Shows the score**: sheet music on three staves with a cursor that follows the playing.
- **Knows the organ**: the set's photographs, stop list and history; ten skills on
  registration, repertoire, building and theatre organs; an assistant with personas, Johann
  Sebastian in Baroque German among them, that can also read its answers aloud.
- **Works with agents**: 119 commands for the CLI, MCP clients and the assistant, in a headless
  session or in the open window, which agents can also navigate and photograph (`ui.*`). An MCP
  agent opens files only in the folders you name ([limits](docs/CLI_AND_MCP.md#the-folders-an-agent-may-use)).
- **Runs in a DAW (CLAP 1.2.2)**: `organcraft-clap` builds `organcraft_clap.dll`; copied into a CLAP folder as `OrganCraft.clap` (`dev.sandraschi.organcraft`) it is a stereo instrument running the app's own organ engine: couplers, switches and tremulants of the set, stop changes that reach held keys, 17 automatable parameters (Registration and Vibrato among them), Program Change for generals, and its settings saved with the project. On Windows it has an editor: stop jambs with drawknobs, couplers, registrations, swell, or the drawbars of the built-in tonewheel voice when no set is loaded (Ctrl + mouse wheel zooms). A big set loads in the background; the host stays responsive, and an offline render waits for the set. Tested in REAPER 7.86 and SoundCraft 0.21 (suites, and end to end: Bach's Toccata on Piteå played live and rendered) and with clap-validator ([DAW_TESTS](docs/DAW_TESTS.md)); macOS and Linux hosts are untested and get no editor yet.
- **Will record organs**: a capture workflow for making new sample sets is under way.

## Install

Windows x64, from [Releases](https://github.com/sandraschi/organcraft/releases/latest): the
`setup.exe` (per-user installer, no admin rights), or the plain `organcraft.exe` (window) and
`organcraft-mcp.exe` (CLI and MCP server), or the `.mcpb` bundle for Claude Desktop.
`SHA256SUMS.txt` lists the checksums. Windows is the tested platform. There
are also Linux x64 packages (a tar.gz with `bin/` and `share/`, and an AppImage) and macOS
Apple-silicon packages (a tar.gz and an unsigned `.dmg`: open the app with right-click > Open the
first time), and one `SHA256SUMS.txt` covers every file. The Linux command-line program was
checked in an Ubuntu 22.04 container; the Linux window and everything on macOS are untested. Sample sets are not included: install a free starter organ from
Setup or the Library, or find others in Find Organs (F7).

From source: `.\start.ps1` (window), `cargo xtask ci` (the quality gate, also run by GitHub CI),
`just ci` (the gate plus the app's smoke test and an MCP probe), `just release-dry`.

Next steps: [Getting started](docs/GETTING_STARTED.md).

![Score page with the cursor in BWV 565](docs/screenshots/score.png)

## Documentation

| Page | What |
|---|---|
| [About](docs/ABOUT.md) | What OrganCraft is, why it exists, where it comes from |
| [Owner's Manual (EPUB 3 + A5 PDF)](docs/booklet/) | [EPUB 3](docs/booklet/organcraft-manual-v0.4.0.epub) · [A5 PDF](docs/booklet/organcraft-manual-v0.4.0.pdf) · [`.designcraft`](docs/booklet/organcraft-manual-v0.4.0.designcraft) |
| [Getting started](docs/GETTING_STARTED.md) | Install, first organ, first notes, troubleshooting |
| [Features](docs/FEATURES.md) | Everything by area, with its status, and the measurements |
| [Hardware](docs/HARDWARE.md) | Keyboards (from two old synths to waterfall dual manuals), pedalboards (ready-made or DIY), swell pedals |
| [Screenshots](docs/SCREENSHOTS.md) | Console (dark and light), first start, score, organ page, music, demo |
| [CLI and MCP](docs/CLI_AND_MCP.md) | Commands, the two planes, Claude Desktop, examples |
| [CLAP and VST3](docs/CLAP_AND_VST3.md) | DAW plug-in setup (REAPER, SoundCraft), parameters, external control, CLAP vs VST3 |
| [Architecture](docs/ARCHITECTURE.md) | Crates, threads, data on disk |
| [Development](docs/DEVELOPMENT.md) | Gates, adding commands and actions, module notes |
| [DAW tests](docs/DAW_TESTS.md) | REAPER and SoundCraft: suites, end-to-end runs, what they found |
| [Gaps](docs/gaps.md) | What is missing, tier by tier, against GrandOrgue and Hauptwerk, and the CLI/MCP audit |
| [Privacy](PRIVACY.md) | What OrganCraft sends, to whom: downloads, the assistant, the voices |
| [Other organ apps](docs/OTHER_ORGAN_APPS.md) | Hauptwerk, GrandOrgue, Organteq, Miditzer, setBfree and more |
| [So you want to be an organist](docs/SO_YOU_WANT_TO_BE_AN_ORGANIST.md) | The pleasures and frustrations of the instrument |
| [Glossary](docs/GLOSSARY.md) | Stops, ranks, couplers and other organ words |
| [Help](HELP.md) | The in-app Help Center as a file |
| [Changelog](CHANGELOG.md) | What changed when |

Spec: `mcp-central-docs/projects/organcraft/PRD.md`. Origin: Sandra's planning doc of 2026-12-02;
the crates and their first types and tests are seeded from it.

## Licence

Sample sets are not part of OrganCraft and keep their own licences. The Burea and Piteå sets
are by Lars Palo and collaborators, under Creative Commons Attribution-ShareAlike 2.5.

Licensed under either of the Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE)) or
the MIT licence ([LICENSE-MIT](LICENSE-MIT)), at your option. Unless you explicitly state
otherwise, any contribution intentionally submitted for inclusion in OrganCraft, as defined in the
Apache-2.0 licence, is dual licensed as above, without any additional terms or conditions.
See [CONTRIBUTING.md](CONTRIBUTING.md), [CONTRIBUTORS.md](CONTRIBUTORS.md),
[SECURITY.md](SECURITY.md), [NOTICE](NOTICE), [ATTRIBUTION.md](ATTRIBUTION.md) (assets) and
[docs/THIRD_PARTY.md](docs/THIRD_PARTY.md) (all crates and their licences).

WavPack decoding uses the `wavicle` crate (MPL-2.0). No GrandOrgue code is used (GrandOrgue is GPL-2.0-or-later); the ODF reader
is written against real sample sets and the published format description.

*The organ photograph in the [Organ page screenshot](docs/SCREENSHOTS.md) is from the Piteå
School of Music sample set by Lars Palo, Graham Goode and Panos Ghekas, CC BY-SA 2.5 Sweden.*
