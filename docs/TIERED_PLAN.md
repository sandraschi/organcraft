# OrganCraft - Tiered Plan

Tracks OrganCraft's roadmap by tier. Ticked items are dated with what landed; open items agree
with `HELP.md` (Planned Extensions) and [gaps.md](gaps.md). Updated 2026-12-28.

## Tier 0 - It plays

- [x] 2026-12-02 Pure-Rust workspace scaffold (`odf`, `dsp`, `capture`, `ai`, `core`, `mcp`, `app`), ODF parser, polyphonic sampler, zero-config MIDI, egui console, CLI/MCP command bus.

## Tier 1 - A usable instrument

- [x] 2026-12-03 `.orgue` package support (zip + WavPack via `wavicle`), combination pistons (generals, stepper, undo/redo), temperaments (Equal, Werckmeister III, Vallotti, Meantone), church reverb, release v0.1.0.

## Tier 2 - Parity and beyond

- [x] 2026-12-04 Partitioned FFT IR convolution reverb, progressive Crescendo pedal, ODF `[SwitchNNN]` logic, round-robin alternative pipe attacks, Mutopia 185-piece catalog, live 3-stave Score page, Organ info page, assistant personas + *Gespraech mit Bach* with biography skill and 10 playable melodies, DesignCraft Owner's Manual (PDF + EPUB), releases v0.2.0 and v0.3.0.

## Tier 3 - Beta readiness

- [x] 2026-12-13 First start makes sound (built-in tonewheel voice + one-click starter organs), macOS/Linux CI and release workflow, light-mode screenshots, `NOTICE` clean-room statement, numeric entry on sliders, `cargo xtask ci` gate.
- [x] 2026-12-14 Release v0.4.0 with Windows, Linux, and macOS packages and unified `SHA256SUMS.txt`.
- [x] 2026-12-26 Welcome screen (3-3-1 pattern), Save as WAV (`play.render`), pieces play on tonewheel without an organ, agent folder sandboxing (`--automation-read-root` / `--automation-write-root`), control-port hardening, release v0.6.0.
- [ ] Adopt shared `craft-libs` (`craft-settings`, `craft-keymap`, `craft-atomic`) and `craft-i18n`.
- [ ] Verify desktop window on real Linux and macOS machines (currently tested on Windows; Linux CLI verified in WSL/container).
- [ ] Add `craft-common-actions` CI callers and a `kittest` keyboard-navigation accessibility check.

## Tier 4 - CLAP plug-in maturity

- [x] 2026-12-13 Background sample-set loader thread (no host freeze; offline renders wait), zero-allocation Program Change and Registration automation (counting-allocator test), REAPER 7.86 and SoundCraft 0.21 end-to-end suites.
- [x] 2026-12-14 Lock-free console change counter in editor, switch panel in editor saved with project, 21-command CLAP control port.
- [x] 2026-12-24 Multi-core tutti voice pool (`voicepool.rs`, up to 4 `Sampler` parts, zero-alloc, lock-free) and fast open-swell inner loop.
- [x] 2026-12-26 Stepped `Vibrato` parameter (`0x2008`, 17 parameters total) and editor tablets, `clap-validator` clean (0 failed).
- [ ] Host CLAP thread-pool integration and worker thread priority for tutti headroom.
- [ ] CLAP editor on macOS and Linux; Bitwig testing.
- [ ] Expand CLAP control port (tuning/temperaments, recording, file playback, organ loading).

## Tier 5 - The Hauptwerk / GrandOrgue gap

- [x] 2026-12-14 One expression pedal per swell box (MIDI Learn per enclosure); Edit > Undo/Redo stop changes (`Ctrl+Z` / `Ctrl+Y`).
- [x] 2026-12-24 MIDI monitor, per-input channel routing (`midi_inputs.json`), hot-plug polling (S1).
- [x] 2026-12-24 Combinations from the organ definition (`combo.odf_list`, `combo.load_odf`, console switches in banks, allocation-free switch moves) (S2).
- [x] 2026-12-28 PNG parity goldens for Console, empty Console, MIDI bindings, and CLAP editor + WCAG AA contrast check across skins (S4).
- [x] 2026-12-28 Recorded (wave) tremulants (`TremulantType=Wave`, `IsTremulant` on pipes/attacks/releases, live zero-alloc crossfade under held keys).
- [x] 2026-12-28 Completed ODF combinations: UI piston buttons for divisionals and generals > 10, CLAP plug-in seeding ODF combinations directly, General Cancel clearing console switches (remaining minor flag: per-element `StoreInGeneral`/`StoreInDivisional`).
- [x] 2026-12-28 Photographic console rendered from the sample set's own ODF panel bitmaps (`[ImageNNN]`, `ImageOn`/`ImageOff`, enclosure `BitmapNNN`, optional `"Photo console"` view next to Drawn console).
- [x] 2026-12-28 Live per-stop voicing (`voicing.list`, `voicing.set`, `voicing.reset`, Organ page Voicing UI, saved per organ in `voicing/<organ>.json`: gain, tuning, pan, and high-shelf brightness EQ) and configurable polyphony cap (`engine.polyphony` + Settings > Audio, 16..=2048 voices, zero-alloc).
- [x] 2026-12-28 Selective rank / stop loading (`ranks.list`, `ranks.set`, Organ page Selective rank loading UI, persisted in `rank_load/<organ>.json`) to skip WAV decoding of excluded stops and save RAM.
- [x] 2026-12-28 MIDI output console feedback (`midi.outputs`, `midi.output_set`, MIDI page Output picker, stop/coupler/tremulant/switch/enclosure/GC feedback).
- [x] 2026-12-30 Multi-output audio routing (`audio.routing`, `audio.route_set`, Settings > Audio per-windchest stereo pair routing up to 8 channels / 4 pairs, clean folddown on stereo devices).
- [x] 2026-12-30 Detailed 2nd-order windchest bellows + regulator pressure model per windchest group (`engine.wind`, Settings > Audio Steady / Classic / Baroque presets, zero-alloc, bit-identical bypass at 0%).

## Tier 6 - Other instruments and surfaces

- [x] 2026-12-26 Tonewheel scanner vibrato/chorus (`V1`-`V3`, `C1`-`C3`) and 4-preset Tonewheel demo programme (`tonewheel.vibrato`, `tonewheel.demo`) (S3).
- [ ] Theatre organ second touch, traps, and tuned percussions.
- [ ] Orchestrion playback (beyond data structures).
- [ ] Tablet / web control panel.

## Recording track (needs physical hardware)

- [x] 2026-12-03 DIY 30-note pedalboard and 56-key clicker CAD, watertight STLs, cut lists, RP2040 firmware, MakerCraft build manifest (`hardware/`).
- [ ] Build and test DIY pedalboard and key clicker hardware.
- [ ] Robot arm actuator over MCP; multi-perspective microphone alignment; real-organ sampling campaign.
