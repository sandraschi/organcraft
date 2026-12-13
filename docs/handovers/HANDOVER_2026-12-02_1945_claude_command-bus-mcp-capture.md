# Handover 2026-12-02 19:45 (claude): command bus, MCP server, capture tiers

## Done

- `organcraft-core/src/bus.rs`: command catalog (21 dotted ids, JSON params, JSON Schema per
  command) and `Session::execute`. Per `mcp-central-docs/standards/rust-artcraft/CRAFT_COMMAND_BUS.md`.
  Parameters are validated before anything changes. Only `organ.load` starts the engine.
- `organcraft-mcp`: `commands [--json]`, `describe <id>`, `run --cmd id={json} [--hold-seconds N]`,
  `mcp` (stdio, one tool per command, dot becomes underscore). Old verbs (`inspect`, `odf`,
  `temperament`, `presets`, `load`, `play`) unchanged.
- `organcraft-capture`: `ActuatorTier`, `RobotProfile` (NoriA3, Saschirob), `PlungerHat<W: Write>`
  with the line protocol, `CapturePlan` (steps, total, run against any actuator).
- App icon, rustfmt and clippy clean (`-D warnings`), `Cargo.lock` committed.

## Verified

- `cargo test --workspace`: 45 pass. `cargo clippy --workspace --all-targets --all-features -- -D warnings`: clean.
- `mcp-central-docs/scripts/Test-RustMcpStdio.ps1 -ProbeTool craft_health -MinTools 21`: PASS, stdout pure.
- Real stdio run on Goliath against Burea Gravkapell: `organ_load` (295 pipes, 11 stops),
  `key_play` with no stops reports silent, after `stop_set_all` reports 1 voice and peak 0.028,
  `stop_set` index 99 returns isError with a clear message.

## Not verified, not built

- `run --cmd` was run from cmd.exe with `craft.health` and `capture.plan` (exit 0) and an unknown
  id (exit 1), but not with engine commands. Quoting JSON for `--cmd` in PowerShell 5.1 is awkward.
- Live plane: app `--control PORT` and `mcp --connect PORT`. No control port registered in
  `operations/WEBAPP_PORTS.md` yet (next free after 14133).
- The egui app still calls the engine directly, not through the bus.
- Microphone recording, plunger hat firmware and hardware, serial port opener, robot transport.
- Skills and chat standard, menu bar standard, start and release scripts.
- The MCP server is not yet in any client config.

## Next

1. Live plane, so an agent's actions show in the open console window.
2. App buttons through `Session::execute` (1:1 with the catalog).
3. Recorder (cpal input) so `capture.plan` becomes a runnable session with the human tier.
