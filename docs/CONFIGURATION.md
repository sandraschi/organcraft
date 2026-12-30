# Configuration

OrganCraft stores user settings and data under `%LOCALAPPDATA%\organcraft\` on Windows (and the
OS user data directory on Linux/macOS) and honours a small set of environment variables.

## Files on disk

| File / folder | Purpose |
|---|---|
| `%LOCALAPPDATA%\organcraft\ui.json` | Window preferences: skin, font zoom, last organ, extra library folders, onboarding/welcome flags, audio device choice. Every field has a default so older files load cleanly. |
| `%LOCALAPPDATA%\organcraft\combinations\<organ>.json` | Saved general, divisional, and stepper combination banks per organ (including console switches). |
| `%LOCALAPPDATA%\organcraft\voicing\<organ>.json` | Saved per-stop live voicing overrides (`gain_db`, `tuning_cents`, `pan`, `brightness_db`) per organ. |
| `%LOCALAPPDATA%\organcraft\rank_load\<organ>.json` | Stops left out when this organ is loaded. |
| `%LOCALAPPDATA%\organcraft\midi_map.json` | Learned MIDI CC bindings (per swell box, reverb, stops, couplers, tremulants, General Cancel). |
| `%LOCALAPPDATA%\organcraft\midi_inputs.json` | Per-input MIDI channel routing saved by device name. |
| `%LOCALAPPDATA%\organcraft\midi\index.json` | Imported MIDI library index and licence notes. |

## Environment variables

| Variable | Default | Effect |
|---|---|---|
| `ORGANCRAFT_ORGAN` | unset | Path to a `.organ` file or `.orgue` package (`pkg.orgue::Organ.organ`) loaded automatically by the CLAP plug-in when a project has no saved organ path. |
| `ORGANCRAFT_CLAP_CONTROL` | unset | Localhost TCP port (e.g. `14135`) for the CLAP plug-in's opt-in JSON-line control port. Disabled unless set. |
| `ORGANCRAFT_VOICE_PARTS` | auto (up to 4) | Number of parallel voice-mixing parts for full tutti (`>128` voices). Set to `1` to disable worker threads and mix everything on the audio thread. |
| `ORGANCRAFT_BACH_DEPOT` | sibling `grandorgue-mcp/midi_depot` | Optional folder of additional Bach MIDI files searched by the assistant/music tools. |
| `ORGANCRAFT_LLM_DEBUG` | unset | Set to `1` to echo raw streaming LLM lines to stderr when debugging chat providers. |

## Command-line start options

- Desktop window: `organcraft [organ] [--all-stops] [--control PORT] [--page console|library|midi|settings|help] [--smoke]`
- Sandboxed MCP server: `organcraft-mcp mcp --automation-read-root <DIR> --automation-write-root <DIR> [--connect PORT]`
- CLI: `organcraft-mcp run [--connect PORT] --cmd <id>='<json>'`
