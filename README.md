# OrganCraft

A pure-Rust virtual pipe organ workbench: host GrandOrgue-format sample sets (`.organ`, `.orgue`),
play from any MIDI keyboard with zero setup, run as a CLAP 1.2.2 DAW plug-in, render to 24-bit WAV,
and drive the whole console from a CLI or MCP server on one shared command bus.

<sub>OrganCraft is an independent, open-source project and is not affiliated with, sponsored by or endorsed by the GrandOrgue project, Milan Digital Audio (Hauptwerk), Storyteller or any sample-set producer; their names are used only to say which files OrganCraft reads and for comparison.</sub>

> **Owner's Manual (Read on iPhone / Tablet / Desktop)**: Download the [**EPUB 3 e-book**](https://github.com/sandraschi/organcraft/releases/download/v0.4.0/organcraft-manual-v0.4.0.epub) (Apple Books, Kindle, Kobo, Calibre) or the [**Print-Ready A5 PDF**](https://github.com/sandraschi/organcraft/releases/download/v0.4.0/organcraft-manual-v0.4.0.pdf) ([source files](docs/booklet/)).

> **Not for piracy.** OrganCraft plays and produces sample sets the user has the right to use. No
> decrypting or converting of protected commercial sets, no downloads from unauthorised sources.
> Recording a real organ happens only with the written consent of its owner.

## Status

**Beta (`v0.6.0` released; `0.6.0+` on `main`, 2026-12-28).** Tested on Windows (desktop window,
CLI, MCP server, and CLAP plug-in in REAPER 7.86 and SoundCraft 0.21). Linux x64 and macOS
Apple-silicon packages are built by CI; the Linux CLI was checked in Ubuntu 22.04, while the Linux
window and macOS remain untested on hardware. Photographic ODF panels, theatre organ traps/second
touch, and real-organ capture hardware are still planned. See [CHANGELOG.md](CHANGELOG.md) and
[docs/gaps.md](docs/gaps.md).

## Screenshots

![Console with keyboard and pedalboard](docs/screenshots/console.png)

Light skin, and the first start with no organ installed: the built-in tonewheel organ plays at once while you pick a starter organ.

![Welcome screen in the light skin](docs/screenshots/welcome-light.png)

![Console in the light skin](docs/screenshots/console-light.png)

![First start: tonewheel organ and clickable keyboard](docs/screenshots/first-start-light.png)

![Score page with the cursor in BWV 565](docs/screenshots/score.png)

## What it does

- **Plays at once**: before any organ is installed, the built-in 9-drawbar tonewheel organ
  (percussion, scanner vibrato/chorus `V1`-`V3` and `C1`-`C3`, tube drive, dual-rotor speaker,
  and four built-in Tonewheel demos) plays from a MIDI keyboard, the mouse or a music file, and
  Setup installs one of two free starter organs by Lars Palo with one click.
- **Plays real organs**: GrandOrgue sample sets and `.orgue` packages, recorded wave tremulants
  and synthesised tremulants, ODF combinations, multi-core tutti mixing, all MIDI keyboards with
  no set-up, live MIDI monitor and per-input routing, and a console with drawknobs, keyboards and
  a radiating pedalboard. Organs load in the background with a progress bar (Piteå Extended, 61
  stops, 3.8 GB in memory: 27 s on 2026-12-13).
- **Writes sound files**: Save as WAV (`play.render`) turns a piece into a 24-bit WAV, faster
  than it plays.
- **Brings the music**: 185 free Mutopia organ scores, a demo programme of famous pieces with
  registrations, and an arranger that puts any MIDI file on manuals and pedal.
- **Shows the score**: sheet music on three staves with a cursor that follows the playing.
- **Knows the organ**: the set's photographs, stop list and history; ten skills on registration,
  repertoire, building and theatre organs; an assistant with personas, Johann Sebastian in
  Baroque German among them, that can also read its answers aloud.
- **Works with agents**: 119 commands for the CLI, MCP clients and the assistant, in a headless
  session or in the open window, which agents can also navigate and photograph (`ui.*`). An MCP
  agent opens files only in the folders you name ([limits](docs/CLI_AND_MCP.md#the-folders-an-agent-may-use)).
- **Runs in a DAW (CLAP 1.2.2)**: `organcraft-clap` builds `organcraft_clap.dll`; copied into a
  CLAP folder as `OrganCraft.clap` (`dev.sandraschi.organcraft`) it is a stereo instrument
  running the app's own organ engine: couplers, switches and tremulants of the set, stop changes
  that reach held keys, 17 automatable parameters (Registration and Vibrato among them), Program
  Change for generals, and its settings saved with the project. On Windows it has an editor: stop
  jambs with drawknobs, couplers, registrations, swell, or the drawbars and vibrato of the
  built-in tonewheel voice when no set is loaded (Ctrl + mouse wheel zooms). A big set loads in
  the background; the host stays responsive, and an offline render waits for the set. Tested in
  REAPER 7.86 and SoundCraft 0.21 (suites, and end to end: Bach's Toccata on Piteå played live
  and rendered) and with clap-validator ([DAW_TESTS](docs/DAW_TESTS.md)); macOS and Linux hosts
  are untested and get no editor yet.
- **Will record organs**: a capture workflow for making new sample sets is under way.

## Download and install

From [Releases](https://github.com/sandraschi/organcraft/releases/latest) (`v0.6.0`):

- **Windows x64 (tested)**: `organcraft-0.6.0-setup.exe` (per-user installer, no admin rights,
  includes `OrganCraft.clap`), or the plain `organcraft.exe` (window), `organcraft-mcp.exe` (CLI
  and MCP server) and `OrganCraft.clap`, or `organcraft-v0.6.0.mcpb` for Claude Desktop.
  `organcraft-0.6.0-windows-x64-portable.zip` is provided as an extra.
- **Linux x64**: `organcraft-0.6.0-linux-x64.tar.gz` (`bin/` and `share/`) and
  `organcraft-0.6.0-linux-x86_64.AppImage`.
- **macOS Apple Silicon**: `organcraft-0.6.0-macos-arm64.tar.gz` and unsigned
  `organcraft-0.6.0-macos-arm64.dmg` (open with right-click > Open on first launch).
- **Checksums**: one `SHA256SUMS.txt` covers every release asset.

Sample sets are not included: install a free starter organ from Setup or the Library, or find
others in Find Organs (F7). Step-by-step instructions and verification: [INSTALL.md](INSTALL.md).

## Quick start

1. Install and launch **OrganCraft** (Windows SmartScreen: **More info** -> **Run anyway**).
2. Click keys on the on-screen tonewheel keyboard (or play any connected MIDI keyboard) to verify
   sound immediately.
3. On the Welcome screen (or **Help > Setup**), click a free starter organ to download and load
   it in the background.
4. Pull drawknobs on the **Console (F2)**, or open **Demo (F6)** to hear famous pipe-organ and
   tonewheel pieces with preset registrations.
5. Open **Score (F9)** to follow the piece on three staves, or click **Save as WAV** on the
   **Music** page to render a 24-bit WAV file.

For longer walkthroughs, see [docs/GETTING_STARTED.md](docs/GETTING_STARTED.md) and
[HELP.md](HELP.md).

## For agents (MCP)

`organcraft-mcp mcp` exposes all 119 commands over stdio and requires explicit read/write folders:

```json
{
  "mcpServers": {
    "organcraft": {
      "command": "organcraft-mcp",
      "args": [
        "mcp",
        "--automation-read-root", "/path/to/organs-and-midi",
        "--automation-write-root", "/path/to/renders-and-exports"
      ]
    }
  }
}
```

Add `--connect 14134` to drive an already-open window started with `organcraft --control 14134`.
See [docs/TOOLS.md](docs/TOOLS.md) and [docs/CLI_AND_MCP.md](docs/CLI_AND_MCP.md).

## Documentation

| Page | What |
|---|---|
| [About](docs/ABOUT.md) | What OrganCraft is, why it exists, where it comes from |
| [PRD](docs/PRD.md) | Product requirements, disclaimer, crate spec and quality gates |
| [Tiered Plan](docs/TIERED_PLAN.md) | Roadmap by tier with dated ticks and open items |
| [Install](INSTALL.md) | Step-by-step platform installs, `.mcpb`, CLAP, and checksum verification |
| [Owner's Manual (EPUB 3 + A5 PDF)](docs/booklet/) | [EPUB 3](docs/booklet/organcraft-manual-v0.4.0.epub) · [A5 PDF](docs/booklet/organcraft-manual-v0.4.0.pdf) · [`.designcraft`](docs/booklet/organcraft-manual-v0.4.0.designcraft) |
| [Getting started](docs/GETTING_STARTED.md) | Install, first organ, first notes, troubleshooting |
| [Features](docs/FEATURES.md) | Everything by area, with its status, and the measurements |
| [Tools](docs/TOOLS.md) | Summary and examples for all 119 CLI and MCP commands |
| [CLI and MCP](docs/CLI_AND_MCP.md) | Commands, the two planes, Claude Desktop, agent folder limits |
| [CLAP and VST3](docs/CLAP_AND_VST3.md) | DAW plug-in setup (REAPER, SoundCraft), 17 parameters, external control |
| [Configuration](docs/CONFIGURATION.md) | Settings files on disk, environment variables, start flags |
| [Troubleshooting](docs/TROUBLESHOOTING.md) | Common symptoms, causes, and fixes |
| [Architecture](docs/ARCHITECTURE.md) | Crates, threads, data on disk |
| [Development](docs/DEVELOPMENT.md) | Gates, PNG goldens, adding commands and actions, module notes |
| [DAW tests](docs/DAW_TESTS.md) | REAPER and SoundCraft: suites, end-to-end runs, what they found |
| [Gaps](docs/gaps.md) | What is missing, tier by tier, against GrandOrgue and Hauptwerk |
| [Hardware](docs/HARDWARE.md) | Keyboards, pedalboards (ready-made or DIY), swell pedals |
| [Screenshots](docs/SCREENSHOTS.md) | Console (dark and light), first start, score, organ page, music, demo |
| [Privacy](PRIVACY.md) | What OrganCraft sends, to whom: downloads, the assistant, the voices |
| [Other organ apps](docs/OTHER_ORGAN_APPS.md) | Hauptwerk, GrandOrgue, Organteq, Miditzer, setBfree and more |
| [So you want to be an organist](docs/SO_YOU_WANT_TO_BE_AN_ORGANIST.md) | The pleasures and frustrations of the instrument |
| [Glossary](docs/GLOSSARY.md) | Stops, ranks, couplers and other organ words |
| [Help](HELP.md) | The in-app Help Center as a file |
| [Changelog](CHANGELOG.md) | Full version history ([latest release notes](CHANGELOG_LATEST.md)) |
| [llms.txt](llms.txt) | Compact index for LLM agents |

## Part of the Craft family

OrganCraft is built on the pure-Rust Storytold craft-app harness alongside sibling crafts:

- **SoundCraft**: hosts `OrganCraft.clap` (tested end-to-end with Piteå Extended).
- **SpeechCraft**: optional local/realtime voice companion for *Gespraech mit Bach*.
- **MakerCraft**: tracks the DIY 30-note pedalboard and 56-key clicker build manifests (`hardware/`).
- **DesignCraft**: builds the print-ready A5 PDF and EPUB 3 Owner's Manual (`docs/booklet/`).
- **grandorgue-mcp**: predecessor MCP bridge that OrganCraft subsumes with its own native engine.

See `HELP.md` (Other Crafts) for details.

## Build from source

```powershell
.\start.ps1          # build and launch the desktop window
cargo xtask ci       # quality gate (fmt, clippy -D warnings, test, assets, layers, wasm, deny)
just ci              # gate + app smoke test + MCP stdio probe
just release-dry     # build and stage release artifacts in dist/
```

See [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) for toolchain details and PNG golden updates.

## License

Sample sets are not part of OrganCraft and keep their own licences. The Burea and Piteå sets
are by Lars Palo and collaborators, under Creative Commons Attribution-ShareAlike 2.5.

Licensed under either of the Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE)) or
the MIT licence ([LICENSE-MIT](LICENSE-MIT)), at your option. Unless you explicitly state
otherwise, any contribution intentionally submitted for inclusion in OrganCraft, as defined in the
Apache-2.0 licence, is dual licensed as above, without any additional terms or conditions.
See [CONTRIBUTING.md](CONTRIBUTING.md), [CONTRIBUTORS.md](CONTRIBUTORS.md),
[SECURITY.md](SECURITY.md), [NOTICE](NOTICE), [ATTRIBUTION.md](ATTRIBUTION.md) (assets) and
[docs/THIRD_PARTY.md](docs/THIRD_PARTY.md) (all crates and their licences).

WavPack decoding uses the `wavicle` crate (MPL-2.0). No GrandOrgue code is used (GrandOrgue is
GPL-2.0-or-later); the ODF reader is written against real sample sets and the published format
description.

*The organ photograph in the [Organ page screenshot](docs/SCREENSHOTS.md) is from the Piteå
School of Music sample set by Lars Palo, Graham Goode and Panos Ghekas, CC BY-SA 2.5 Sweden.*
