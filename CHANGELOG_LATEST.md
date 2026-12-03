## OrganCraft 0.1.0 (2026-12-03)

First release: a pure-Rust pipe organ for Windows that plays GrandOrgue sample sets, with sheet
music, a MIDI library, a demo programme and an organ assistant. Alpha.

**Downloads**

- `organcraft-0.1.0-setup.exe`: per-user installer (no admin rights), Start menu entry.
- `organcraft.exe`: the window, runs as it is.
- `organcraft-mcp.exe`: CLI and MCP server (stdio), 55 tools, 9 skills as resources.
- `organcraft-v0.1.0.mcpb`: the MCP server as a Claude Desktop bundle.
- `organcraft-0.1.0-windows-x64-portable.zip`: the two exes and the README for the craft
  launcher; an extra, the plain exes above are the same programs.
- `SHA256SUMS.txt`: checksums.

No sample set is included. Find Organs (F7) lists 29 sets, free ones first (Lars Palo's Piteå and
Burea sets are CC BY-SA).

**What it does**

- Plays GrandOrgue sets: old and rank-based ODF, `.orgue` packages, WavPack, couplers, swell,
  tremulant; all MIDI inputs with a zero-config channel plan. Largest tried: Piteå Extended,
  61 stops, 3254 pipes, 4.9 GB.
- Console with drawknobs, keyboards and a real pedalboard; three skins, Ctrl+wheel zoom.
- Music: MIDI library with import, edit, delete; 185 free Mutopia organ pieces; arranger puts the
  voices on manuals and pedal with six registration presets; player with pause and live tempo.
- Score (F9): the piece as sheet music with a cursor that follows the playing.
- Demo programme of 14 famous pieces.
- Chat sidebar with tools, six voices (Johann Sebastian speaks Baroque German) and read aloud
  through SpeechCraft or speech-mcp. Ollama, LM Studio and five cloud providers.
- MCP and CLI over the same 55 commands; live control of the open window.

**Known limits**

- Windows only. Sheet music is read from MIDI, so it is a reading of a performance.
- Cloud LLM providers tested against recorded replies only. Capture (recording a real organ) is
  untried on a real organ. Some ODF features (multi-rank stops, switches, combinations) are
  missing. The binaries are not code-signed, so Windows SmartScreen may warn.
