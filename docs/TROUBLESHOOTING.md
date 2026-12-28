# Troubleshooting

Common issues, causes, and fixes. For safety notes (ears, memory, cloud models, control port),
see `HELP.md` (Common Pitfalls & Safety).

| Symptom | Likely cause | Fix |
|---|---|---|
| No sound on first launch | System audio device muted, unavailable, or wrong output chosen | Check **Settings > Audio**, confirm no `sound_problem` banner in the status bar, and click a key on the tonewheel keyboard. |
| Audio crackles on full tutti | High voice count (`>128` voices) under heavy CPU load or tiny buffer | Increase buffer size in **Settings > Audio**, draw fewer stops, or test `ORGANCRAFT_VOICE_PARTS=1` to rule out worker-thread contention. |
| MIDI keyboard plays wrong manual or nothing | Keyboard sends on an unexpected MIDI channel or was plugged in late | Open **MIDI (F5)**, watch the live MIDI monitor to see incoming port and channel, and add a per-input channel route (default plan: ch 1-3 manuals, ch 4 pedal). |
| Big sample set fails to load or freezes the PC | Samples are decoded to 16-bit stereo in RAM (e.g. Piteå Extended uses ~3.8 GB) | Close memory-heavy programs or load a smaller organ (such as Bureå Funeral Chapel). |
| `organcraft-mcp mcp` exits immediately with an error | Missing mandatory folder sandboxing flags (added in 0.6.0) | Pass both `--automation-read-root <DIR>` and `--automation-write-root <DIR>` in your MCP client config. |
| MCP tool refuses a file path inside an allowed folder | File is a symlink, junction, or hard link pointing outside the allowed root | Use a regular file located inside the configured read/write root. |
| DAW does not see `OrganCraft.clap` | Plug-in DLL not in the CLAP search folder | Re-run `organcraft-<version>-setup.exe` or copy `OrganCraft.clap` into `%LOCALAPPDATA%\Programs\Common\CLAP\` and rescan plug-ins in your DAW. |
| CLAP plug-in is silent for ~30 s after opening a project | Large sample set is decoding on the background loader thread | Wait for the editor's "Loading..." banner to finish; offline renders automatically wait for loading to complete. |
| Windows SmartScreen warns on `.exe` | Release binaries are currently unsigned | Click **More info** -> **Run anyway**, and verify the SHA-256 hash against `SHA256SUMS.txt`. |
