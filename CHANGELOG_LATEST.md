# OrganCraft v0.5.0

Changes since v0.4.0 (2026-12-25):

- **Combinations from the organ definition (ODF)**: An organ without a saved bank gets the definition's generals and divisionals; an existing bank file is never touched by loading. Recalling a definition combination sets only what it lists; placeholders that turn nothing on take no piston. `Registration > Restore the Organ's Own Combinations` asks, backs up the file, and replaces generals and divisionals. Stored registrations now include console switches (older bank files leave switches alone), and moving a switch no longer allocates memory on the audio thread. New commands: `combo.odf_list`, `combo.load_odf` (116 commands total).
- **Multi-core voice mixing for full tutti**: Large registrations (>128 sounding voices) mix across up to four `Sampler` parts on worker threads, lock-free and zero-allocation, with deterministic addition order and faster inner loops for held open-swell pipes. `ORGANCRAFT_VOICE_PARTS=1` disables the worker pool.
- **MIDI monitor, per-input channel routing, and hot-plug**: The MIDI page adds a live monitor (last 32 messages with decoded actions, Pause/Clear) and per-input channel routing saved by input name in `midi_inputs.json`. Connected MIDI inputs are polled every 2 s, shown in the status bar, and all keys release when an input disconnects. New commands: `midi.monitor`, `midi.inputs`, `midi.route`.

## Install

Download the per-user `organcraft-0.5.0-setup.exe` (no admin rights, adds a
Start Menu entry, `OrganCraft.clap`, and an uninstaller) or the plain `.exe`
files below. Linux (`tar.gz`, `AppImage`) and macOS (`tar.gz`, `.dmg`) packages
are attached by CI after the tag push. `SHA256SUMS.txt` lists the checksums.
The exes are unsigned: Windows SmartScreen may ask, choose "More info" then
"Run anyway".
