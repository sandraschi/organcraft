# Build Log - OrganCraft

## 2026-12-30 - v0.8.0 (Windows x64, built locally, not published)

- **Commit**: `dcc1520`, built in a clean clone with `scripts/release.ps1 -SkipGates` after the full gate (`xtask ci`, 7 of 7 steps, 320 passed, 0 failed, 2 ignored).
- **Audit**: phase 1 of `TAURI_PRODUCTION_PITFALLS.md` is about a web view with a separate backend and ports, which this app does not have. The installer is per user.
- **Smoke tests**: checksums match; no `vcruntime140` or `msvcp140` in the programs and the plug-in; window, `--smoke`, a piece rendered on a real organ; the agent server refuses to start without its two folders and answers `initialize` with them; clap-validator 34 passed, 0 failed, 10 skipped.
- **Clean PC**: Windows Sandbox without the Visual C++ runtime. Setup, start from the start menu, command line and uninstalling work, no console window appears. The published 0.7.0 does not start there.
- **Ubuntu 24.04 (WSL)**: 320 passed, 0 failed; the release build works. The Linux and macOS packages are made by the release workflow after a tag.
- **Artifacts** (`dist/`): `organcraft.exe` (29.1 MB), `organcraft-mcp.exe` (9.8 MB), `OrganCraft.clap` (8.1 MB), `organcraft-0.8.0-setup.exe` (13.1 MB), `organcraft-0.8.0-windows-x64-portable.zip` (16.0 MB), `organcraft-v0.8.0.mcpb` (3.9 MB), `SHA256SUMS.txt`
- **Issues / Regressions**:
  - A first build from `e1afec3` was thrown away: in the sandbox no window appeared, because the MIDI service of Windows did not answer and the app waited for it without end. Fixed in `dcc1520`.
  - 0.7.0 needed the Visual C++ runtime (BUG-141). Fixed with a static runtime.
  - Using the sound device from the command line could crash: cpal keeps one device list for the whole program, and it died with the first thread that used it. Fixed with a thread that stays (`engine::sound_host`).
