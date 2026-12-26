# OrganCraft v0.6.0

Changes since v0.5.0:

- **Welcome screen**: play at once, get an organ, or hear a piece; it also says whether sound, MIDI and organs were found. Clear its checkbox to start without it. The step-by-step setup is under `Help > Setup`.
- **Save as WAV**: every piece on the Music page can be written to a 24-bit WAV file, faster than it plays. New command: `play.render` (117 commands in total).
- **Music without a pipe organ**: pieces play on the built-in tonewheel organ, which is also about 10 dB louder.
- **Agents get folders (you must change your MCP settings)**: `organcraft-mcp mcp` starts only with `--automation-read-root DIR` and `--automation-write-root DIR` and refuses files outside them. The Claude Desktop bundle asks for the two folders. Details and limits: `docs/CLI_AND_MCP.md`.
- **Security**: a web page open on the same computer could send a command to an open control port. The port now refuses it. In 0.5.0, keep the port closed (it is closed unless you open it).
- **Sound no longer stops**: with the built-in tonewheel organ on, all sound could stop for good after a few minutes. If the sound ever fails now, the status bar and the welcome screen say so.
- A damaged `.orgue` file can no longer end the program, and notes that a music file never releases no longer hang.
- The voice panel is in English; Johann Sebastian still speaks German.
- `midi.import` reports an error when nothing was added, and `organcraft-mcp run` keeps the results of the commands before one that fails.

## Install

Download the per-user `organcraft-0.6.0-setup.exe` (no admin rights, adds a
Start Menu entry, `OrganCraft.clap`, and an uninstaller) or the plain `.exe`
files below. Linux (`tar.gz`, `AppImage`) and macOS (`tar.gz`, `.dmg`) packages
are attached by CI after the tag push. `SHA256SUMS.txt` lists the checksums.
The exes are unsigned: Windows SmartScreen may ask, choose "More info" then
"Run anyway".
