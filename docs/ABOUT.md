# About OrganCraft

OrganCraft is a pipe organ for your computer, written in Rust: it plays recorded organs
(GrandOrgue-format sample sets), shows what you play on a real-looking console and as sheet
music, finds and arranges free organ music for you, explains organs through an assistant, and,
in time, will record real organs and build new sample sets from them.

It is beta software by one hobbyist, Sandra Schipal in Vienna, made with AI coding assistants.
It is free and open source (MIT OR Apache-2.0).

> **Not for piracy.** OrganCraft plays and produces sample sets the user has the right to use. No
> decrypting or converting of protected commercial sets, no downloads from unauthorised sources.
> Recording a real organ happens only with the written consent of its owner.

## Why another organ program

The virtual pipe organ world already has fine programs (see [Other organ apps](OTHER_ORGAN_APPS.md)).
OrganCraft adds things none of them puts together:

- **Free, native and small.** One Rust executable, no runtime to install, starts in a blink,
  loads a 61-stop organ (3.8 GB in memory) in about half a minute on a fast PC.
- **Agents welcome.** Every action is a command an AI agent can call over MCP or the CLI, in a
  headless session or in the open window. The built-in assistant uses the same commands and asks
  before it changes anything.
- **Music included.** 185 free organ scores from the Mutopia Project, a demo programme of famous
  pieces with registrations, an arranger that puts any MIDI file on the manuals and pedal, and
  sheet music with a cursor that follows the playing.
- **The organ itself.** An Organ page with the set's photographs, history and stop list; skills
  on registration, repertoire, organ building, theatre and tonewheel organs; personas, from a
  Baroque-German Johann Sebastian to a 1920s theatre organist.
- **Beyond church organs.** A tonewheel organ with drawbars and a rotary speaker is built in.
  Theatre organs load like any other set; second touch and traps are planned.
- **Making sample sets.** A recording workflow (microphones, a person or a robot pressing keys,
  analysis) is under way, so an organ that has never been sampled can be.

## Where it comes from

OrganCraft grew out of `grandorgue-mcp`, a Python MCP bridge to GrandOrgue, and replaces it.
Sandra's planning document of 2026-12-02 seeded the crates and their first tests; the product
spec lives in `mcp-central-docs/projects/organcraft/PRD.md`. It is one of the Storytold craft
apps (see storytold/artcraft): native Rust programs with the same shell, CLI and MCP surface.

## Status

Beta, version 0.6.0 (2026-12-26). It plays real sets well on Windows; parts of the GrandOrgue
format and of the recording side are not done, and nobody has recorded a real organ with it yet. The [feature list](FEATURES.md) says exactly what works, in part or not yet.

## The documentation

| Page | For |
|---|---|
| [Getting started](GETTING_STARTED.md) | Install, first organ, first notes |
| [Features](FEATURES.md) | Everything, by area, with its status |
| [Screenshots](SCREENSHOTS.md) | What it looks like |
| [CLI and MCP](CLI_AND_MCP.md) | Commands, agents, Claude Desktop |
| [Architecture](ARCHITECTURE.md) | Crates, threads, data |
| [Development](DEVELOPMENT.md) | Gates and how to add things |
| [Other organ apps](OTHER_ORGAN_APPS.md) | Hauptwerk, GrandOrgue, Organteq and friends |
| [So you want to be an organist](SO_YOU_WANT_TO_BE_AN_ORGANIST.md) | The joys and the frustrations |
| [Glossary](GLOSSARY.md) | Stops, ranks, couplers and other organ words |
| [Help](../HELP.md) | The in-app Help Center, as a file |
