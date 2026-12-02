# Agent rules for OrganCraft

Fleet rules apply first: `mcp-central-docs/standards/CRAFT_FLEET_RULES.md`. Spec:
`mcp-central-docs/projects/organcraft/PRD.md`.

## Repo rules

1. LF line endings only. Single trunk (`main`), no agent branches left behind. Max 10 files per commit.
2. No em dash character anywhere.
3. Honesty: a path that is not built returns `not_implemented`; the README feature matrix is
   updated in the same commit as the code. Report test counts as measured.
4. Read the newest `HANDOVER_*.md` before starting; write a new one when you stop.
5. The release number is owned by `[workspace.package] version` in the root `Cargo.toml` and
   nowhere else. Gates: `just ci`. See `docs/DEVELOPMENT.md`.
6. Every user-visible action is a command in `organcraft-core/src/bus.rs`. The app, the CLI and
   the MCP server call `Session::execute`. Known exceptions: the app's volume slider sets the
   master gain on the engine directly (`engine.gain` needs a loaded organ), and the app loads
   organs on a worker thread with `load_organ_with_progress` and `Session::install_loaded`
   (same end state as `organ.load`, but the window keeps drawing).
7. Window actions live in one table, `crates/organcraft-app/src/actions.rs`; menus, palette and
   shortcuts are generated from it. Help text lives only in `HELP.md`. No symbol glyphs in
   source or help (tested): draw icons with the painter.
8. Handovers carry frontmatter (created, agent, status, tags, pinned_head, pinned_dirty) per
   `mcp-central-docs/standards/HANDOVER_STANDARD.md`.

## Domain rules (from the planning doc)

1. Real-time audio code in `organcraft-dsp` must not allocate on the heap, take a lock or make a
   system call inside any `process_*` function. Cross-thread messages use a lock-free ring buffer.
2. Every public struct, trait and function in the crates is documented.
3. WAV writing keeps chunks word-aligned and the RIFF size correct. Chunks are found by walking
   the chunk list, never by searching for magic bytes.
4. No ML framework dependencies (PyTorch, ONNX and the like). Analysis in `organcraft-ai` is
   deterministic signal processing despite the crate name.
5. No GrandOrgue source code is copied or ported (GPL). Format behaviour is derived from real
   sample sets and the published ODF description, with our own tests.
6. Temperament numbers are derived in code from definitions, not typed in as tables.
7. Instrument names stay generic (no brand names): PipeChurch, TheatreOrgan, ParlorReed,
   TonewheelConsole, Orchestrion.
