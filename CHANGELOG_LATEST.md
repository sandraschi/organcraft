# OrganCraft v0.7.0

Changes since v0.6.0 (2026-12-28):

- **Recorded (wave) tremulants**: The ODF reader parses `TremulantType=Wave` vs `Synth` and `IsTremulant` (`-1`/`0`/`1`) on pipes, alternative attacks, and releases. The engine splits mixed pipes into untremmed and tremmed variants (and supports dedicated tremulant ranks), skips the synthesised LFO for `Wave` tremulants, and crossfades held notes allocation-free when toggled.
- **Tonewheel scanner vibrato/chorus and demo programme**: Added `Vibrato` (`Off`, `V1`-`V3`, `C1`-`C3`) to the built-in tonewheel organ (6.875 Hz scanner LFO, fixed 512-sample zero-alloc fractional delay line, +/-12/20/28 cents, 50/50 chorus mix, ~10 ms click-free switch ramp, exact bypass when Off). New commands `tonewheel.vibrato` and `tonewheel.demo` (`ballad`, `full`, `jazz`, `gospel`; 119 commands total), Console `Vibrato` combo box, Demo page `Tonewheel` section, and stepped CLAP parameter `PARAM_VIBRATO` (`0x2008`, 17 parameters total) with editor tablets and backward-compatible project state.
- **ODF combinations polish**: General Cancel now clears free console switches; `OrganCraft.clap` seeds its combination bank directly from the ODF when no saved bank exists yet; the Console piston rail shows populated generals above 10 (`G11*`..`G64*`) and per-manual divisional pistons (`<Manual> D1*`..).
- **PNG parity goldens & documentation stack**: Added 8 `egui_kittest` (`wgpu`) PNG regression goldens for Console, empty Console, MIDI routing/bindings (dark + light), and CLAP editor, plus full Craft App README Stack Standard documentation (`docs/PRD.md`, `docs/TIERED_PLAN.md`, `docs/TOOLS.md`, `INSTALL.md`, `docs/CONFIGURATION.md`, `docs/TROUBLESHOOTING.md`, `llms.txt`).

## Install

Download the per-user `organcraft-0.7.0-setup.exe` (no admin rights, adds a
Start Menu entry, `OrganCraft.clap`, and an uninstaller) or the plain `.exe`
files below. Linux (`tar.gz`, `AppImage`) and macOS (`tar.gz`, `.dmg`) packages
are attached by CI after the tag push. `SHA256SUMS.txt` lists the checksums.
The exes are unsigned: Windows SmartScreen may ask, choose "More info" then
"Run anyway".
