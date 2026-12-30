# OrganCraft - CLI and MCP Tools Reference

OrganCraft exposes one shared catalog of **130 dotted commands** (`crates/organcraft-core/src/bus.rs`)
across three surfaces:

- **CLI**: `organcraft-mcp run --cmd <id>='<json>'` (or `organcraft-mcp commands --json` to dump
  every command's exact schema, parameters, and safety flags)
- **MCP stdio server**: `organcraft-mcp mcp --automation-read-root <DIR> --automation-write-root <DIR>`
  (dotted command IDs map to underscore tool names, e.g. `stop.set` -> `stop_set`)
- **Live window / CLAP control port**: add `--connect <PORT>` when driving an open window
  (`organcraft --control 14134`) or a live CLAP plug-in (`ORGANCRAFT_CLAP_CONTROL=14135`).

For full details on the two planes, Claude Desktop `.mcpb` setup, and agent folder sandboxing,
see [CLI_AND_MCP.md](CLI_AND_MCP.md).

## Command families

| Family | Key commands | Purpose |
|---|---|---|
| `craft.*` | `craft.health`, `craft.status` | Version, audio/MIDI health (`sound_problem`), loaded organ, active voices |
| `organ.*` / `organs.*` | `organ.load`, `organ.console`, `organ.tuning`, `organ.ir_load`, `organ.ir_clear`, `organs.installed`, `organs.starter_install` | Load `.organ`/`.orgue` sets, inspect console, set temperament/A4, load IR reverb, list/install organs |
| `stop.*`, `coupler.*`, `tremulant.*`, `switch.*`, `enclosure.*` | `stop.set`, `stop.set_all`, `coupler.set`, `coupler.set_all`, `tremulant.set`, `tremulant.set_all`, `switch.set`, `enclosure.set` | Draw or push stops, couplers, tremulants (recorded wave or synth), console switches, and swell boxes |
| `combo.*` | `combo.store`, `combo.recall`, `combo.general_cancel`, `combo.stepper_next`, `combo.stepper_prev`, `combo.crescendo`, `combo.undo`, `combo.redo`, `combo.odf_list`, `combo.load_odf` | Generals, divisionals, stepper, crescendo, undo/redo, and ODF combinations |
| `tonewheel.*` | `tonewheel.state`, `tonewheel.mode`, `tonewheel.key`, `tonewheel.drawbar`, `tonewheel.rotary`, `tonewheel.percussion`, `tonewheel.drive`, `tonewheel.vibrato`, `tonewheel.demo` | Built-in 9-drawbar tonewheel organ, scanner vibrato/chorus (`V1`-`V3`, `C1`-`C3`), rotary speaker, and 4 built-in demos |
| `key.*`, `engine.*`, `audio.*`, `voicing.*`, `ranks.*` | `key.press`, `key.release`, `key.play`, `engine.panic`, `engine.gain`, `engine.polyphony`, `engine.wind`, `audio.devices`, `audio.configure`, `audio.routing`, `audio.route_set`, `voicing.list`, `voicing.set`, `voicing.reset`, `ranks.list`, `ranks.set` | Play notes directly, panic, master gain, polyphony cap (16-2048), 2nd-order windchest bellows model, multi-output stereo pair routing (up to 8 ch), live per-stop voicing (dB, cents, pan, brightness EQ), selective rank loading (RAM) |
| `midi.*` | `midi.list`, `midi.import`, `midi.play`, `midi.monitor`, `midi.inputs`, `midi.route`, `midi.outputs`, `midi.output_set`, `midi.learn`, `midi.map_clear`, `midi.rescan` | MIDI library, live monitor, per-input channel routing, MIDI output feedback, MIDI CC learn |
| `play.*`, `demo.*`, `melody.*`, `sheet.*` | `play.stop`, `play.status`, `play.render`, `demo.list`, `demo.play`, `melody.list`, `melody.play`, `sheet.export` | Playback, 24-bit offline WAV render, Mutopia demos, Bach themes, SVG sheet export |
| `ui.*` | `ui.state`, `ui.page`, `ui.skin`, `ui.zoom`, `ui.screenshot` | Navigate and photograph a live window over `--control` |
| `capture.*`, `sampleset.*` | `capture.tiers`, `capture.plan`, `capture.inputs`, `capture.record_start`, `capture.record_stop`, `capture.slice_take`, `capture.analyze_pipe`, `capture.build_odf`, `capture.package`, `sampleset.*` | Real-organ sampling workflow, take slicing, pipe analysis, `.orgue` packaging |
| `llm.*`, `speech.*`, `voice.*` | `llm.models`, `llm.test`, `speech.say`, `voice.start`, `voice.stop` | Assistant provider checks, TTS, and *Gespraech mit Bach* voice sessions |

## Examples

```powershell
# Inspect all 130 commands with JSON parameter schemas
organcraft-mcp commands --json

# Play the Ballad tonewheel demo (888000000, Chorus C3, slow rotary) on a live window
organcraft-mcp run --connect 14134 --cmd tonewheel.demo='{"preset":"ballad"}'

# Render a built-in Bach melody to a 24-bit WAV file headlessly (no sound card needed)
organcraft-mcp run --cmd tonewheel.mode='{"on":true}' --cmd play.render='{"melody":"toccata_565","path":"toccata.wav"}'
```
