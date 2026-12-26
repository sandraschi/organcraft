# Getting started

## 1. Install

Windows x64, from [Releases](https://github.com/sandraschi/organcraft/releases/latest):

- `organcraft-<version>-setup.exe`: per-user installer, no admin rights, Start menu entry. The
  easiest choice.
- `organcraft.exe` (the window) and `organcraft-mcp.exe` (CLI and MCP server): plain programs,
  run them from any folder.
- `organcraft-v<version>.mcpb`: the MCP server as a bundle for Claude Desktop.
- `organcraft-<version>-windows-x64-portable.zip`: the two programs and the README, for the
  craft launcher; the plain exes above are the same programs.
- `SHA256SUMS.txt`: checksums of all of them.
- From 0.4.0 on, also Linux x64 (`organcraft-<version>-linux-x64.tar.gz` with `bin/` and
  `share/`, and `organcraft-<version>-linux-x86_64.AppImage`) and macOS Apple silicon
  (`organcraft-<version>-macos-arm64.tar.gz` and `.dmg` with OrganCraft.app, unsigned: right-click
  > Open the first time). Built by the release workflow; only the Linux command-line program has
  been tried (Ubuntu 22.04 container).

The programs are not code-signed yet, so Windows SmartScreen may warn the first time: choose
"More info", then "Run anyway".

From source (Rust stable): `.\start.ps1` starts the window; `cargo xtask ci` runs the quality
gate (the same one GitHub CI runs); `just ci` adds the app's smoke test and an MCP probe;
`just release-dry` builds the release files into `dist\`.

## 2. Get an organ

OrganCraft starts with a welcome screen: play at once, get an organ, or hear a piece. Its checkbox
switches it off; Help > Welcome Screen brings it back. **Help > Setup** takes you through this page
in the app: your organs, a sound check, the assistant and a tour.

Before any organ is installed, OrganCraft plays its built-in tonewheel organ: the Console shows
its drawbars and a keyboard you can click, and a MIDI keyboard plays it too.

OrganCraft plays sample sets in the GrandOrgue format (`.organ` files, or `.orgue` packages).
None is included, but Setup and the empty Library offer two free starter organs by Lars
Palo (CC BY-SA 2.5), each installed with one click: one `.orgue` download from his server
(600 MB to 1 GB) with progress and Cancel, then loaded. For more, open **Find Organs (F7)**: free
sets come first. Lars Palo's Piteå School of
Music and Bureå sets are free (CC BY-SA), small enough to try and well made. Download a set from
its maker's page and unpack it, or keep the `.orgue` file, where GrandOrgue keeps its organs
(`%USERPROFILE%\GrandOrgue\organs` and `packages`) or in a folder of your own, which you add in
**Settings > Library folders**.

## 3. Play

1. **Library (F3)**: pick the organ, **Load**. A big set takes a few seconds; the bar shows
   progress.
2. **Console (F2)**: pull a few stops, click the keys or play a MIDI keyboard. No set-up:
   channel 1 plays the first manual, 2 and 3 the others, channel 4 the pedal.
3. **Demo (F6)**: press Play on Bach's Toccata and Fugue in D minor. The registration is set for
   you and the piece downloads from the Mutopia Project the first time.
4. **Score (F9)** shows the piece as sheet music with a cursor that follows the playing.
5. **Organ (F10)** shows the organ's photographs, stop list and history.
6. **Ctrl+J** opens the assistant. With Ollama on your computer it works offline; cloud models
   need a key in **LLM & AI (F8)**.

## 4. Find your way

- **F1** shows every keyboard shortcut; **Ctrl+K** finds any command by name.
- **Shift+F1** opens the Help Center (the same text as [HELP.md](../HELP.md)).
- **Ctrl+wheel** zooms the whole window.
- **Escape** stops playback and releases every key.

## 5. When something goes wrong

| What | Try |
|---|---|
| No sound | Check the output device under Settings > Audio and the Volume slider. If the sound has stopped, the status bar says why. |
| A MIDI keyboard does nothing | Is it listed on the MIDI page with a blinking light? It must send on channel 1 to 4. |
| An organ will not load | The status line names the file that failed. Encrypted Hauptwerk sets cannot be loaded, by design. |
| The assistant says it cannot connect | Start Ollama, or choose a provider and key in LLM & AI (F8). |

Report bugs on GitHub with the version, the set's name and the steps (see
[CONTRIBUTING.md](../CONTRIBUTING.md)).
