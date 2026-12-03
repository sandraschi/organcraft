# Getting started

## 1. Install

Windows x64, from [Releases](https://github.com/sandraschi/organcraft/releases/latest):

- `organcraft-0.1.0-setup.exe`: per-user installer, no admin rights, Start menu entry. The
  easiest choice.
- `organcraft.exe` (the window) and `organcraft-mcp.exe` (CLI and MCP server): plain programs,
  run them from any folder.
- `organcraft-v0.1.0.mcpb`: the MCP server as a bundle for Claude Desktop.
- `organcraft-0.1.0-windows-x64-portable.zip`: the two programs and the README, for the craft
  launcher; the plain exes above are the same programs.
- `SHA256SUMS.txt`: checksums of all of them.

The programs are not code-signed yet, so Windows SmartScreen may warn the first time: choose
"More info", then "Run anyway".

From source (Rust stable): `.\start.ps1` starts the window; `just ci` runs all checks;
`just release-dry` builds the release files into `dist\`.

## 2. Get an organ

The first time OrganCraft starts, a short welcome takes you through this page in the app:
your organs, a sound check, the assistant and a tour. Skip leaves it; Help > Welcome and Setup
brings it back.

OrganCraft plays sample sets in the GrandOrgue format (`.organ` files, or `.orgue` packages).
None is included. Open **Find Organs (F7)**: free sets come first. Lars Palo's Piteå School of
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
| No sound | Check the Windows default output device and the Volume slider; OrganCraft uses the default device. |
| A MIDI keyboard does nothing | Is it listed on the MIDI page with a blinking light? It must send on channel 1 to 4. |
| An organ will not load | The status line names the file that failed. Encrypted Hauptwerk sets cannot be loaded, by design. |
| A set sounds thin | Multi-rank stops play only their first rank so far (see [Features](FEATURES.md#1-sample-sets-and-organ-definitions)). |
| The assistant says it cannot connect | Start Ollama, or choose a provider and key in LLM & AI (F8). |

Report bugs on GitHub with the version, the set's name and the steps (see
[CONTRIBUTING.md](../CONTRIBUTING.md)).
