# OrganCraft Help

OrganCraft plays pipe organs that were recorded pipe by pipe (sample sets), and helps you record
new ones. This file is also the Help Center inside the app (Help menu, or Shift+F1): each `##`
section below is one tab there.

## Get Started

1. Start `organcraft`. It reopens the organ you used last. The first time, the Console is empty
   and the Library lists the organs it found.
2. Pick an organ in the Library (F3) and press Load. A progress bar shows while the samples are
   read; a large organ takes a few seconds and several GB of memory.
3. Draw stops on the Console (F2): click a drawknob to pull it out (lit) or push it in.
   Registration > Draw All Stops (Ctrl+Shift+A) is the quick way to hear everything.
4. Play: a MIDI keyboard on channel 1 plays the first manual, channel 2 the second, channel 3 the
   third, channel 4 the pedal. With no keyboard, click and hold the keys on screen, or press
   Ctrl+T for a test note.
5. Shape it: couplers and tremulants are under the stops, the swell pedal is the Swell slider
   (or MIDI controller 11 or 7). Press Escape at any time to release every key.

Where organs come from: put a folder set (a `.organ` file next to its sample folders) under
`GrandOrgue\organs` in your user folder, or a package (`.orgue`) under `GrandOrgue\packages`.
A package can hold several organs; each is listed separately. More folders can be added in
Settings > Library.

## Functions

- **Sample sets.** A sample set is a recording of every pipe of a real organ, plus a definition
  file (`.organ`) that says which recording belongs to which stop and key. OrganCraft reads
  GrandOrgue-format sets: old-style and rank-based definitions, folder sets and `.orgue`
  packages, plain WAV and WavPack-compressed samples.
- **Console.** Stops grouped by division as the definition lists them, couplers, tremulants,
  swell enclosures, one keyboard per manual plus the pedalboard. Keys light up when they sound,
  whether played by MIDI, by mouse, through a coupler or by an agent.
- **Voices.** Each pipe plays its recorded attack, loops its steady tone while the key is held
  and plays its recorded release when the key comes up.
- **Library.** Every organ found in the organ folders, with its stop count, a search box and a
  Load button.
- **MIDI.** Every MIDI input is opened at start. The MIDI page shows each port, whether it
  opened, and a light that flashes on every message.
- **Recording (capture).** `organcraft-mcp capture` records an audio input while telling you
  which key to press and when, and writes the timing next to the recording. This is the first
  step of making a new sample set.
- **Agents.** Every action is also a command for scripts and AI agents, over a command line
  and the MCP protocol (see Usage).
- **Temperaments.** `organcraft-mcp temperament werckmeister` prints a temperament derived from
  its definition (equal, pythagorean, meantone, werckmeister, vallotti, just).

## Usage (GUI, CLI & MCP)

### In the window

- Menus: File, Edit, View, Registration, Play, Capture, Window, Help. Every menu item is also in
  the Command Palette (Ctrl+K): type a few letters, press Enter.
- Pages: Console (F2), Library (F3), MIDI (F4), Settings (Ctrl+,), Help Center (Shift+F1).
  The tab bar on the left can be hidden with Ctrl+B; the Window menu still reaches every page.
- Zoom: Ctrl + mouse wheel, Ctrl + plus, Ctrl + minus, Ctrl+0 for 100%.

### On the command line

All output is JSON. Errors go to stderr with exit code 1 (2 for something not built yet).

- `organcraft-mcp commands` lists every command; `organcraft-mcp describe key.play` shows one.
- `organcraft-mcp play C:\organs\burea\burea_gravkapell.organ --seconds 30` loads an organ, draws
  all stops and plays it from every MIDI input.
- `organcraft-mcp run --cmd 'organ.load={"path":"C:\\organs\\x.organ"}' --cmd 'stop.set_all={"on":true}' --cmd 'key.play={"manual":0,"note":60}'`
  runs commands in order in one session and stops at the first failure.
- An organ inside a package is written `C:\...\Set.orgue::Organ.organ`;
  `run --cmd 'package.organs={"path":"C:\\...\\Set.orgue"}'` lists them.
- `organcraft-mcp odf <file.organ>`, `inspect <file.wav>`, `temperament <name>`, `presets` print
  what is inside a definition, a sample, a temperament, the built-in instrument presets.

### For AI agents (MCP)

- Add `organcraft-mcp.exe` with the argument `mcp` to your MCP client. Each command is a tool,
  with the dot written as an underscore (`stop.set` is `stop_set`). The server plays through the
  default audio device itself; the window does not need to be open.
- To watch it happen, start the window with `organcraft --control 14134` (or Settings > Agents
  and MCP > Open control port) and give the client the arguments `mcp --connect 14134` instead.
  Stops move and keys light up on the console as the agent plays. The port listens on this
  computer only, and only when you ask for it. If the window is not open, the server exits with
  a message saying so.

### Recording a real organ

Draw one stop on the organ, then run
`organcraft-mcp capture --out D:\takes\principal8.wav --first 36 --last 96` and press and
release each key when the terminal says so. You get the recording and a timing file beside it.
`run --cmd capture.inputs` lists the microphones and interfaces. Cutting a recording into single
pipes is not built yet. Details: `docs/CAPTURE.md`.

## Tips & Tricks

- Ctrl+K finds anything: type "draw", "panic", "library" or part of an organ's name.
- Escape releases every key. Use it whenever a note hangs.
- A big organ sounds best with the volume low and the room loud: start the master volume near a
  quarter and raise it.
- Compare stops by drawing one at a time (Registration > Retire All Stops, then one knob) and
  holding the same chord.
- The library search matches organ names; press Load on the result.
- The status bar can move to the top or be hidden (View menu, or Settings > Appearance).
- To script a registration, record it as a list of `stop.set` commands and replay it with
  `organcraft-mcp run`.

## Pitfalls & Safety

- **No sound?** Check, in order: is an organ loaded (title on the Console)? Is at least one stop
  drawn? Is the master volume up? Does the status bar show your audio device? Does the MIDI page
  show your keyboard as open, and does its light flash when you play? Is the keyboard sending
  on channel 1 to 4?
- **Memory.** Samples are held in memory as 32-bit audio, several times their size on disk. The
  61-stop Piteå Extended needs about 5 GB. Loading a set larger than free memory will fail or
  make the computer swap.
- **Only sets you may use.** Use sample sets whose licence allows it. Many fine sets are free
  (see Planned Extensions for where). Sets that are encrypted for another program do not work
  here, and OrganCraft will never try to decrypt them.
- **Recording real organs** needs the written consent of whoever is responsible for the
  instrument. Never leave a robot or plunger frame on a keyboard unattended.
- **Control port.** An open control port lets any program on this computer play and change
  the console. It is closed unless you open it.
- **Ears.** Organs have huge dynamics and deep bass. Start quietly, especially on headphones.

## Planned Extensions

OrganCraft is an early alpha. Built and working is listed under Functions. Not built yet:

- Organ definitions: stops with several ranks (mixtures) only sound their first rank; switches,
  combination pistons, release choice by how long a key was held, alternative attacks.
- Recorded tremulants (the tremulant is synthesised today).
- Choosing the audio output device and buffer size; MIDI learn, MIDI hot-plug, stops by MIDI.
- Photographic consoles from a set's own images.
- Modelled instruments: tonewheel organ with rotary speaker, theatre organ, orchestrion.
- Capture: cutting a take into pipes, loop and release marking, several microphones at once,
  the plunger hat and robot arm (Nori A3, saschirob) as key pressers, writing a new `.organ`.
- Chat with a local or cloud language model (registration assistant).
- Installer and a first release.

Free sample sets to try, from their makers' own pages: Lars Palo (familjenpalo.se/vpo),
Piotr Grabowski (piotrgrabowski.pl, the sets offered in GrandOrgue format), and the list on the
GrandOrgue project wiki (github.com/GrandOrgue/grandorgue/wiki/Sample-Sets). Read each licence.

## Other Crafts

| Craft | How it relates to OrganCraft |
|---|---|
| grandorgue-mcp | The predecessor: an MCP bridge that drives the GrandOrgue program. OrganCraft replaces it with its own engine. |
| DevCraft | Fleet workbench for craft repos (claims, status, releases). No OrganCraft-specific link. |
| DemoCraft | Demo bench for craft apps; an OrganCraft demo is not written yet. |
| SynthCraft, DJCraft | Sibling audio crafts. No exchange with OrganCraft yet. |
| norirobotics-mcp, saschirob | Robot arms planned as key pressers for recording. Not connected yet. |

OrganCraft never changes the Storytold craft apps it learns from; it only follows their
conventions (command bus, CLI, MCP, menu bar).
