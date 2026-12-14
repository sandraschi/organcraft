# Specs for delegated work

Each file here is a complete brief for one gap from [gaps.md](../gaps.md), written so an agent
without the history of this repository can do it. Read this page first, then your spec, then
`AGENTS.md`.

| Spec | Gap | Owner |
|---|---|---|
| [S1 MIDI monitor, per-input routing, hot-plug](S1_MIDI_INPUTS.md) | MIDI learn monitor, per-input channel mapping, hot-plugged inputs | delegated |
| [S2 Combinations from the ODF](S2_ODF_COMBINATIONS.md) | Combinations defined in the ODF | delegated |
| [S3 Tonewheel vibrato and demo](S3_TONEWHEEL_VIBRATO.md) | Tonewheel demo programme and vibrato | delegated |
| [S4 PNG goldens](S4_PNG_GOLDENS.md) | PNG parity goldens | delegated |
| (none) | Tutti headroom (render speed), console panels from the set's images | kept by the lead agent |

## Rules for every spec

1. **Where you work.** The repository is `D:\Dev\repos\organcraft` on the Windows machine
   Goliath. Use the winops PowerShell tool for commands and the fileops tool (`write_file`,
   `edit_file`) for files. The PowerShell tool refuses commands that contain the words `grep`
   or `chmod`; use `Select-String`, and write scripts that need those words with fileops.
   Use full paths (relative paths resolve to `C:\Windows\System32` in .NET calls).
2. **Text.** LF line endings only. Never the em dash character, anywhere (code, comments,
   docs): use a hyphen or rewrite the sentence. UTF-8 without BOM.
3. **Do not commit, do not push, do not branch.** Leave your changes in the working tree. The
   lead agent reviews the diff and commits it naming you as the author agent. One trunk only.
4. **Gate.** `cargo xtask ci` must report `all 7 steps passed` before you report done. It runs
   fmt, clippy with `-D warnings`, all tests, assets, layers, wasm and deny. It takes about
   3 minutes; run it with `Start-Process` and output redirected to a file under
   `D:\Dev\repos\temp\`, then read the file, because the tool times out after 300 s.
5. **No false green.** A test must exercise the real code path (the engine, the parser, the
   window), never a copy or a mock of it. If you could not verify something (no MIDI device,
   no GPU, an untested platform), say so in your report and in `gaps.md`. Do not mark a gap
   Done that is partly done: write what is done and what is not.
6. **Do not remove existing behaviour or text** unless your spec says to. Existing tests stay.
7. **No windows, no sound** without the lead agent's say-so. Unit and `egui_kittest` tests are
   fine; starting `organcraft.exe` or a DAW is not.
8. **Layers.** `crates/organcraft-core`, `-odf` and `-dsp` must not use egui, eframe, winit,
   egui_kittest or rfd (`cargo xtask ci` checks this). The audio thread (`Renderer`, the
   sampler, `TonewheelEngine::render*`, the CLAP `process`) must not allocate or lock.
9. **Docs you update with every feature:** the row in `docs/gaps.md`, `docs/FEATURES.md`,
   `HELP.md` where the user meets the feature, `CHANGELOG.md` (a dated entry at the top of
   Unreleased, in the style of the existing ones), and `docs/CLI_AND_MCP.md` plus the command
   count in `README.md` when you add catalog commands. New catalog commands go in
   `crates/organcraft-core/src/bus.rs` (`CommandSpec`, with `READ_ONLY`, `open_world()` or
   `destructive()` set correctly); `Session::execute` handles them.
10. **Report.** End with: files changed, tests added (names), the `cargo xtask ci` summary line,
    what you could not verify, and anything in the spec you think is wrong.
