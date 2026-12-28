# CLI and MCP

Everything OrganCraft can do is a **command** in one catalog (`organcraft-core/src/bus.rs`): 127
dotted names on 2026-12-26 (`organcraft-mcp commands` lists them) such as `organ.load`,
`stop.set`, `midi.play`, `sheet.export`, `organ.info`, each with JSON parameters and three flags:
read-only, open-world (reaches beyond this computer) and destructive (can delete or overwrite). The window, the CLI, the MCP server and the chat
assistant all run the same commands, so anything you can click, an agent can do too, and the
other way round.

`organcraft-mcp.exe` is both the command-line tool and the MCP server.

## Two planes

- **Headless.** `organcraft-mcp run ...` and `organcraft-mcp mcp` own a private session with
  their own audio engine. Good for scripts, tests and agents that play without a window.
- **Live.** Start the window with a control port, `organcraft --control 14134` (or Settings >
  Agents and MCP > open the port). Then `organcraft-mcp mcp --connect 14134` and
  `organcraft-mcp run --connect 14134 ...` run commands in that window: stops move on screen,
  keys light up. The port listens on 127.0.0.1 only and is off unless you ask for it.

A few commands need the window and answer so in a headless session: the `ui.*` commands below.

The control wire format is one JSON line per request,
`{"command": "stop.set", "params": {"index": 0, "on": true}}`, and one per reply,
`{"ok": true, "result": ...}` or `{"ok": false, "error": "..."}`.

## Try it

```
cargo run -p organcraft-mcp -- odf "C:\path\to\organ.organ"
cargo run -p organcraft-mcp -- inspect "C:\path\to\pipe.wav"
cargo run -p organcraft-mcp -- temperament werckmeister --a4 415
cargo run -p organcraft-mcp -- play "C:\path\to\organ.organ"
cargo run -p organcraft-mcp -- commands
cargo run -p organcraft-mcp -- describe key.play
cargo run -p organcraft-mcp -- mcp --automation-read-root "C:\organs" --automation-write-root "C:\music"
cargo run -p organcraft-app -- --control 14134
cargo run -p organcraft-mcp -- mcp --automation-read-root "C:\organs" --automation-write-root "C:\music" --connect 14134
cargo run -p organcraft-app -- "C:\path\to\organ.organ" --all-stops
cargo run -p organcraft-app -- --page library
cargo run -p organcraft-app -- --page demo
cargo run -p organcraft-mcp -- run --cmd "organ.load={\"path\":\"C:\\path\\Set.orgue::Organ.organ\"}" --cmd "demo.play={\"id\":\"bach-toccata-565\"}" --hold-seconds 600
cargo run -p organcraft-mcp -- ask "Which Bach is in my library?" --persona bach
cargo run -p organcraft-mcp -- skills list
```

With the release binaries, replace `cargo run -p organcraft-mcp --` with `organcraft-mcp` and
`cargo run -p organcraft-app --` with `organcraft`.

Plug in a MIDI keyboard sending on channel 1 and play. No configuration, no virtual MIDI ports.

## Commands worth knowing

- **Organs:** `organs.installed` lists the organs on this computer (the Library page's list, with
  the path `organ.load` takes); `organs.starters` and `organs.install_starter` fetch one of two
  free starter organs by Lars Palo from his server; `package.organs` lists the organs inside a
  `.orgue`.
- **The window** (live plane only): `ui.state` (page, skin, zoom), `ui.page`, `ui.skin`,
  `ui.zoom`, and `ui.screenshot {"path": "x.png"}`, which photographs the window as drawn and
  never overwrites a file. `scripts/screenshots.py` makes the README screenshots with them.
- **Whole divisions at once:** `stop.set_all`, `coupler.set_all`, `tremulant.set_all` (all with
  undo, `combo.undo` / `combo.redo`).
- **The set's own combinations:** `combo.odf_list` lists the generals and divisionals of the
  organ definition (`"empty": true` for a piston that turns nothing on); `combo.load_odf`
  replaces the saved generals and divisionals with them, after a backup
  (`<bank>.json.bak-<seconds since 1970>`). The stepper stays.
- **MIDI inputs and output:** `midi.monitor {"since": n}` returns what the inputs sent after seq n (poll with
  the last `last_seq`), `midi.inputs` the channel routes, `midi.route {"port": "...",
  "channel": "1", "to": "Swell"}` sets one (`to`: `plan`, `ignore` or a manual name), and
  `midi.outputs` / `midi.output_set {"port": "...", "channel": 1}` drives a hardware MIDI
  output port for illuminated stop lights and console feedback.
- **Into a file:** `play.render {"melody": "air_bwv1068", "out": "C:\\music\\air.wav"}` writes a
  24-bit WAV instead of playing. Give `id` (library), `path` (MIDI file) or `melody`, and `organ`
  to use another organ than the loaded one. It works without a sound card.
- **Without an organ:** `tonewheel.mode`, `tonewheel.key`, `tonewheel.vibrato`, `tonewheel.demo` and the other `tonewheel.*` commands
  play the built-in tonewheel organ.

## CLI verbs

| Verb | What |
|---|---|
| `inspect <wav>` | Chunks, loops and cue points of a sample |
| `odf <organ>` | Summary of an organ definition |
| `load <organ>` | Load report: stops, pipes, memory, problems |
| `temperament <name> [--a4 Hz]` | Frequencies of a temperament |
| `presets` | Bundled organ presets |
| `play <organ>` | Play from MIDI with all stops drawn (`--test-note`, `--seconds`) |
| `commands [--json]`, `describe <id>` | The catalog and one command's parameters |
| `run --cmd id={json} ...` | Run commands in order in one session (`--connect PORT`, `--hold-seconds`) |
| `capture --out take.wav --first 36 --last 96` | Record a real organ key by key (human tier) |
| `ask "..." [--persona bach]` | Ask the assistant; changing tools ask first (`--yes` to allow) |
| `skills list\|show\|export` | The bundled skills |
| `mcp --automation-read-root DIR --automation-write-root DIR [--connect PORT]` | MCP stdio server, held to those folders |

## MCP

One MCP tool per command, named like the command with `_` for `.` (`organ.load` becomes
`organ_load`), with `readOnlyHint`, `destructiveHint` and `openWorldHint` set from the catalog.
Open-world: `music.refresh`, `music.download`, `demo.play`, `organs.install_starter` (downloads)
and `llm.models`, `llm.test`, `speech.say`, `voice.start` (text to a model or voice that may be in
the cloud). Destructive: `combo.load_odf`, `midi.delete`, `sampleset.remove`, `midi.map_clear`, `midi.route`, `combo.store`,
`capture.build_odf`, `capture.package`, `capture.analyze_pipe`, `capture.slice_take`, `sheet.export`.
The ten bundled skills are MCP resources (`skill://organcraft-registration/SKILL.md` and so
on); `organcraft_skill_read` returns one for clients without resource support.

Claude Desktop: install the `.mcpb` bundle from the latest release, or add the server by hand:

```json
{
  "mcpServers": {
    "organcraft": {
      "command": "C:\\path\\to\\organcraft-mcp.exe",
      "args": ["mcp", "--automation-read-root", "C:\\organs", "--automation-write-root", "C:\\music"]
    }
  }
}
```

For the live window add `"--connect", "14134"` to the arguments and start the window with
`--control 14134`. Settings > Agents and MCP in the window copies these lines for you.

### The folders an agent may use

`organcraft-mcp mcp` does not start without `--automation-read-root DIR` and
`--automation-write-root DIR`. Both may be repeated, and every folder must exist.

- Files are read only inside a read or a write folder, and written only inside a write folder.
  `..` and links are resolved first, and `capture.slice_take` does not write through a link. Network paths, device names and hidden streams are refused.
- A relative path is resolved in the first write folder.
- An organ definition that names samples outside its own folder, directly or through a link, is
  refused. So is a sample-set ledger with takes outside the folders (`sampleset.show`).
- `capture.analyze_pipe` with `write_markers` changes the WAV file, so it needs a write folder.
- `organs.install_starter` needs `GrandOrgue\packages` in your user folder to be inside a write
  folder. `llm.select` refuses `base_url`, because your API key would go to that address.
- With `--connect`, the server sends the folders to the window, and the window refuses files
  outside them on that connection. A window that does not confirm the folders (an older
  OrganCraft, or the DAW plug-in) is refused.

Limits: a list of organs (`organs.installed` with a `folder`) follows links. Commands that download
(see Open-world above), record from an audio input or start a voice conversation are not limited by
the folders. A file with a second name elsewhere (a hard link) is refused, but the samples an organ
names are not checked for that. Drive letters that stand for a network share are not detected, and neither
is a folder that is swapped between the check and the opening of a file. OrganCraft's own data (music library, combinations, MIDI map,
settings) and `organs.installed`'s list of organs stay reachable through their commands. The
folders hold back MCP agents only: `run`, the other command-line verbs and other programs that
connect to the control port are not limited.

## The DAW plug-in's control port

`OrganCraft.clap` has a control port of its own (`ORGANCRAFT_CLAP_CONTROL=PORT` before the
host starts) with a smaller set of 21 commands: `craft.health`, `organ.console`, `organs.installed`,
`stop.set`, `stop.set_all`, `coupler.set`, `coupler.set_all`, `enclosure.set`, `tremulant.set`,
`tremulant.set_all`, `switch.set`, `registration.set`, `tonewheel.drawbar`, `tonewheel.rotary`, `tonewheel.vibrato`,
`engine.gain`, `engine.panic`, `combo.general_cancel`, `combo.recall`, `combo.store`,
`combo.stepper_next`, `combo.stepper_prev`. Not there: tuning, temperaments, recording, playing
files and loading another organ (the project and the editor own that). See
[CLAP and VST3](CLAP_AND_VST3.md).

## The assistant uses the same tools

The chat sidebar (Ctrl+J) and `ask` hand the catalog to the model as tools. Read-only commands
run at once; anything that changes the organ, plays or writes files asks you first (Allow once).
See [Features: assistant](FEATURES.md#7-assistant-chat-voices-skills).

## Live voice conversation

Four commands drive a spoken conversation with Johann Sebastian through SpeechCraft's live
sessions (OrganCraft never holds a Google key; SpeechCraft does):

- `voice.status` (read-only): `available` (SpeechCraft answers within 2 s and supports live
  sessions), `active`, `mode`, `audio`, `session_id`.
- `voice.start`: `mode` is `gespraech` (default: he looks things up and explains, plays nothing)
  or `am_spieltisch` (he may play and change the console after a clear yes); `audio` is
  `speaker` (default, the microphone is gated while sound plays) or `headphones`; `tool_port`
  is required in the headless plane (the port of the automation server his tool calls come
  back to; the window fills it in itself); `state` optionally replaces the short state text in
  his prompt (default: the loaded organ and the player).
- `voice.stop`: ends the conversation and releases microphone and speakers.
- `voice.mode`: `mode` and/or `audio`, switched while the conversation runs.

While a conversation runs, `speech.say` returns an error, so two voices never talk at once.
`voice.start`, `voice.stop` and `voice.mode` are not offered to the chat assistant and not over
voice (they open the microphone and set where SpeechCraft sends tool calls); they stay in the
catalog for the CLI and MCP. `voice.status` is read-only and the chat assistant may use it. Every
call to SpeechCraft gives up after 2 s ("SpeechCraft does not answer").
A `voice.start` from a separate CLI or MCP process (not through the window) ends after about
15 s unless something polls SpeechCraft's `/api/v1/live/events`.
