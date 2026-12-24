# Architecture

OrganCraft is a Cargo workspace of nine crates plus `xtask`, all Rust, no C or C++ of its own.
Every crate forbids `unsafe` except `organcraft-clap`, whose C ABI layer needs it (its editor,
engine and parameter modules forbid it too); the window's top bar says "Safe Rust (0 unsafe)". It follows the Storytold craft-app
pattern: domain crates without devices at the bottom, one core with a command catalog in the
middle, and thin front ends (window, CLI, MCP) on top that all speak the same commands.

For the working rules (gates, how to add a command or an action, test conventions) see
[DEVELOPMENT.md](DEVELOPMENT.md).

## Layers

```
  organcraft-app (egui window)   organcraft-mcp (CLI + MCP stdio)   organcraft-clap (DAW plug-in)
                         \                      /
                          \   control port     /
                           \  127.0.0.1 JSON  /
                            organcraft-core
         engine | bus (catalog, Session) | arrange, player, midilib, catalogue
         sheet | organ_info | llm, chat, speech | skills | source, recorder, control
              /             |               \                \
   organcraft-odf    organcraft-dsp    organcraft-capture    organcraft-ai
   (formats)         (voices, DSP)     (recording plans)     (analysis)
```

| Crate | What lives there |
|---|---|
| `organcraft-odf` | GrandOrgue organ definition (ODF) reader, INI parser, WAV chunk walker, `smpl`/`cue ` reader and writer, temperaments. Pure functions, no devices. |
| `organcraft-dsp` | Pipe voices (attack, loop, release crossfade), voice stealing, windchest pressure model, tonewheel generator and rotary cabinet (horn and drum with Doppler delay lines and level modulation). |
| `organcraft-capture` | Recording a real organ: capture plans, keybed calibration, actuators (human prompts, plunger hat protocol, robot arm placeholder). |
| `organcraft-ai` | Analysis of recordings: RMS slicing into notes, pitch by autocorrelation. |
| `organcraft-core` | Everything with state: the audio and MIDI engine (its `Renderer` mixes pipe voices in up to four `Sampler` parts on worker threads above 128 voices, `voicepool.rs`), organ sources (folders and `.orgue` packages, WavPack), the command catalog and `Session`, the control channel, the recorder, music (MIDI files, arranger, player, library, Mutopia catalogue), sheet music, organ info, the LLM and chat layer, speech, skills, the organ library scan and the starter-organ downloads. No egui, no clap. |
| `organcraft-mcp` | `organcraft-mcp.exe`: CLI verbs (clap) and the MCP stdio server; one MCP tool per catalog command, skills as resources. |
| `organcraft-clap` | `OrganCraft.clap`, the CLAP 1.2.2 instrument: the core's `Console` and `Renderer` behind CLAP parameters, state and Program Change, a loader thread that decodes sets off the host's threads, an egui editor on Windows, an opt-in control port. |
| `craft-kanban` | The kanban board of the Sample Set page, vendored from the craft suite's `craft-biz-ui` (same author, MIT OR Apache-2.0). |
| `organcraft-app` | `organcraft.exe`: the egui window (console, pages, chat dock, score, organ page, help center). |
| `xtask` | Repository gates vendored from the craft template (asset attribution, layers, deny, icon packing). |

## One catalog, every front end

`bus::catalog()` lists every command with its parameters, a label and a read-only flag.
`Session::execute(id, params)` runs it. The window's menus and buttons, the CLI's `run`, the MCP
tools, the control port and the chat assistant's tools are all generated from the catalog or go
through `execute`, so a feature added there appears everywhere at once. Tests fail if a catalog
entry has no handler or an app action names a command that does not exist.

Read-only commands run without asking in the chat; the rest ask the user first.

## Threads

- **Audio.** `cpal` drives the output callback. The engine sends it messages (key down, key up,
  stop changes, swell, tremulant) through a lock-free `rtrb` ring buffer, so the audio thread
  never waits on a lock. Levels and voice counts come back through atomics.
- **MIDI.** `midir` opens every input; its callbacks turn notes on channels 1 to 3 into
  keyboards and channel 4 into the pedal, and count messages for the activity lights.
- **Loading.** Samples are read file by file and decoded on all cores; the window loads on a
  worker thread and shows progress.
- **Player.** A MIDI file plays on its own thread through a `KeySink` that presses and releases
  keys like a person would, counting shared keys.
- **Window workers.** Downloads, model lists, chat requests, engraving and picture decoding run
  on short-lived workers (`tasks::Task`) that the page polls every frame.

## Data on disk

| Where | What |
|---|---|
| `%LOCALAPPDATA%\organcraft\ui.json` | Window settings (skin, zoom, folders, last organ) |
| `%LOCALAPPDATA%\organcraft\llm.json` | Assistant settings (provider, model, persona, speech) |
| `%LOCALAPPDATA%\organcraft\midi\` | MIDI library and its `index.json` |
| `%LOCALAPPDATA%\organcraft\chat\` | Chat transcripts, one JSONL file per day |
| Windows Credential Manager | Cloud LLM keys (never in a file) |
| Sample-set folders | Read only; OrganCraft never writes into a sample set |

## Outside services (all optional, all asked for)

- Mutopia Project downloads (HTTPS) when you add a free score.
- The LLM provider you choose; Ollama and LM Studio run on your own computer.
- SpeechCraft (127.0.0.1:14132) or speech-mcp (127.0.0.1:10909) for reading replies aloud.

## Front-end details

- Sheet music: the core tidies the MIDI notes onto organ staves and lets the `acorde` crate
  engrave them to SVG; the app rasterises one line at a time with `resvg` and maps playing time
  to a cursor position. Details in [DEVELOPMENT.md](DEVELOPMENT.md#music-assistant-and-speech-organcraft-core).
- The console draws drawknobs, keyboards and a radiating pedalboard by hand with the egui
  painter; every hand-drawn control reports an accessible name.
