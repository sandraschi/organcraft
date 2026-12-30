# OrganCraft Help

OrganCraft plays pipe organs that were recorded pipe by pipe (sample sets), and helps you record
new ones. This file is also the Help Center inside the app (Help menu, or Shift+F1): each `##`
section below is one tab there.

## Get Started

1. Start `organcraft`. It reopens the organ you used last. The welcome screen offers three ways
   to begin and says whether sound, MIDI and organs were found; clear its checkbox to start
   without it, and bring it back with Help > Welcome Screen. Help > Setup goes through your
   organs, a sound check, the assistant and the pages step by step. With no organ installed
   yet, the built-in tonewheel organ plays at once (the Console shows its drawbars and a
   keyboard to click), and Setup and the empty Library offer two free starter organs, each
   installed with one click.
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
  swell enclosures, one keyboard per manual and below them a real pedalboard: a radiating board
  seen from the bench, long wooden naturals and short raised sharps at the far end, centred
  under the manuals. Keys light up when they sound, whether played by MIDI, by mouse, through a
  coupler or by an agent.
- **Photo console.** When the sample set brings pictures of its console, the Console page has a
  Photo console button: click the drawknobs in the picture, drag the swell pedal up or down.
  Drawn console goes back. It reads the older kind of picture entry; sets with the newer
  `[PanelNNN]` entries (Pitea, for example) show the drawn console only.
- **Voices.** Each pipe plays its recorded attack, loops its steady tone while the key is held
  and plays its recorded release when the key comes up.
- **Library.** Every organ found in the organ folders, with its stop count, a search box and a
  Load button.
- **MIDI.** Every MIDI input is opened at start, and a device plugged in or out is noticed within
  a few seconds (the status bar names it). The MIDI page shows each port, whether it
  opened, and a light that flashes on every message.
- **MIDI monitor.** At the bottom of the MIDI page: the last 32 messages, newest first, with the
  input, channel, data and what each one does right now (which manual a note plays, what a
  controller moves). Pause holds the list; Clear empties the list on screen only.
- **Routing per input.** Under "Channel routing per input", Add channel route sends one channel
  of one input to a manual of your choice, or ignores it. Inputs without routes follow the
  channel plan. Routes are saved by input name, so two identical devices share them. A manual
  that the loaded organ does not have falls back to the plan. Changing a route releases all keys.
- **Recording (capture).** `organcraft-mcp capture` records an audio input while telling you
  which key to press and when, and writes the timing next to the recording. This is the first
  step of making a new sample set.
- **Agents.** Every action is also a command for scripts and AI agents, over a command line
  and the MCP protocol (see Usage).
- **Temperaments.** `organcraft-mcp temperament werckmeister` prints a temperament derived from
  its definition (equal, pythagorean, meantone, werckmeister, vallotti, just).
- **Music (F5).** Your MIDI collection: search, play, edit title or licence, delete. Without a
  pipe organ, pieces play on the built-in tonewheel organ. Save as WAV writes a piece as a sound
  file into `Music\OrganCraft`, played by the organ as it is set, with the registration and tempo
  chosen at the top of the page; it is ready faster than the piece takes to play. Free
  scores (Mutopia) lists the 185 organ pieces of the Mutopia Project (all Public Domain or
  Creative Commons) to download, or download and play. Import adds files or whole folders.
- **Playing MIDI on the organ.** OrganCraft finds the pedal line, puts the other voices on the
  manuals, folds notes into each manual's range and, if you like, sets a registration first:
  plenum, grand choeur, festive, foundations, soft, or chorale with solo reed. The player bar
  at the bottom has pause, stop, position and a live tempo slider.
- **Demo (F6).** Famous organ music with a registration chosen for each piece: Bach's Toccata
  in D minor, Passacaglia, the G minor Fantasia, Wachet auf, Buxtehude, Grigny, Gigout's
  Toccata, Widor, Franck, Mendelssohn, Handel, Bruckner.
- **Find Organs (F7).** Where to get sample sets: free ones, demo versions and paid sets with
  free GrandOrgue definitions, each with the maker's page. Nothing is downloaded for you.
- **Assistant (Ctrl+J).** A chat on the right that knows organs and operates OrganCraft.
  Replies stream in as they are written. It looks things up on its own; anything that changes
  the organ waits for your Allow once. Voices: plain organ assistant, Johann Sebastian (Baroque
  German), a Saint-Sulpice maître, a strict teacher, an organ builder, a 1920s theatre organist.
  The Prompts menu has ready questions. Read aloud speaks replies with Google's Gemini voices,
  each persona in its own voice and manner: Johann Sebastian deep, slow and dignified. Start
  SpeechCraft (`speechcraft-mcp --serve`) for the full voice; speech-mcp works too, without the
  manner.
- **Talking with Johann Sebastian.** At the top of the Assistant, Talk with Johann Sebastian
  starts a spoken conversation through SpeechCraft (start it with `speechcraft-mcp --serve`;
  the button stays greyed out until it answers). He speaks German. Talk only lets him look things
  up and stop the organ; At the console also lets him play and change the registration, after he
  has asked and you said yes. Loudspeaker closes the microphone while he speaks and while the
  organ sounds: hold F12 (or the Hold to talk button) to talk over him. With Headphones the microphone stays
  open. The panel shows what you both said, what he is doing and how long you have talked
  (Google bills about $0.023 per minute to the key SpeechCraft uses); End conversation ends it. The
  conversation is saved with the chat transcripts. Read aloud is off while you talk.
  The panel shows which microphone SpeechCraft uses; to pick another, set
  `SPEECHCRAFT_LIVE_MIC` to part of its name before starting SpeechCraft. If a start fails
  while a conversation of OrganCraft may still be running, End the running conversation ends it.
  A `voice.start` from a separate CLI or MCP process (not through the window) ends after about
  15 s unless something polls SpeechCraft's `/api/v1/live/events`.
- **Score (F9).** The piece as sheet music: right hand, left hand and pedal staves, a cursor
  that follows the player and lights the notes sounding, and the page scrolls along (Follow
  the music). Open a piece with Score on its card in Music, or just play one: the piece playing
  shows here. Play, Pause, Stop and Speed are on the page; Size sets the staff size. The score
  is read from the MIDI file, so it is the engraver's reading of a performance, not the
  composer's manuscript: ornaments come out as fast notes and some bars are spelled oddly.
- **Organ (F10).** The loaded organ as its sample set describes it: photographs (click a
  thumbnail), builder, year, place, recording and licence, the stop list by division with pitch
  and family (drawn stops in gold), and the history from the set's own info page.
- **Voicing.** On the Organ page every stop has its own loudness, tuning, position between left
  and right, and brightness. They act at once, also in Save as WAV, and are saved per organ. The
  CLAP plug-in does not use them yet.
- **Selective rank loading.** On the Organ page, leave out stops you do not need and press Reload
  organ now: they use no memory. The other stops and your combinations stay as they are. The
  CLAP plug-in leaves the same stops out.
- **Wind and voices.** Settings > Audio: Wind supply lets the wind sag and swing when many pipes
  speak (Steady is off); Polyphony cap limits how many pipes sound at once. Both, and the
  routing below, last until you close OrganCraft.
- **Several loudspeakers.** With a sound device that has more than two channels, Settings > Audio
  sends each windchest to its own pair (up to four pairs). With two channels all of them play
  together. Not yet tried on such a device.
- **Lamps on a MIDI console.** MIDI page, MIDI output: OrganCraft reports every stop, coupler,
  tremulant, switch and swell box to the output you choose, whatever moved it: a click, a
  piston, General Cancel, a MIDI controller or another organ. Choose it again after a restart.
- **Sample Set (F11).** For making your own sample set: the ledger as a board, a column per
  stage (Planned, Recorded, Needs retake, Edited, Reviewed, In the ODF) and a card per block (a
  rank over a range of notes). Drag a card to move it; a move that skips a stage is refused and
  says why. Click a card to accept or reject its takes and log a new one. The Needs retake column
  and the Next visit list are what the next session at the organ has to record.
- **LLM & AI (F8).** Choose the model: Ollama or LM Studio on this computer, or OpenAI,
  DeepSeek, OpenRouter, Anthropic, Gemini. Keys go to Windows Credential Manager.
- **Skills.** Ten bundled know-how files (workflow, registration, repertoire, MIDI, sample sets,
  organ building, building it yourself, recording, theatre and tonewheel organs, Bach) feed the
  assistant and any MCP client. Help Center > Bundled Skills shows them.

## Usage (GUI, CLI & MCP)

### In the window

- Menus: File, Edit, View, Registration, Play, Capture, Window, Help. Every menu item is also in
  the Command Palette (Ctrl+K): type a few letters, press Enter.
- Pages: Console (F2), Library (F3), MIDI (F4), Music (F5), Demo (F6), Find Organs (F7),
  LLM & AI (F8), Score (F9), Organ (F10), Sample Set (F11), Settings (Ctrl+,), Help Center (Shift+F1). Ctrl+J shows or hides
  the chat.
- Playback: Ctrl+P pauses or resumes, Ctrl+. stops, Escape stops and releases every key.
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
- `run --cmd 'demo.play={"id":"bach-toccata-565"}' --hold-seconds 600` after an `organ.load`
  plays a demo; `music.catalogue`, `music.download`, `midi.import`, `midi.play` work the same.
- `organcraft-mcp ask "Plan a short recital" [--persona bach] [--yes]` asks the assistant;
  the reply streams to the terminal and every changing tool asks first unless `--yes`.
- `organcraft-mcp skills list`, `skills show organcraft-registration`, `skills export <dir>`.

### For AI agents (MCP)

- Add `organcraft-mcp.exe` to your MCP client with the arguments
  `mcp --automation-read-root C:\organs --automation-write-root C:\Users\you\Music`. The agent
  may read files in both folders and write only in the second; everything else is refused. The
  server does not start without them. Repeat an argument to give more folders. Each command is a tool,
  with the dot written as an underscore (`stop.set` is `stop_set`). The server plays through the
  default audio device itself; the window does not need to be open.
- To watch it happen, start the window with `organcraft --control 14134` (or Settings > Agents
  and MCP > Open control port) and add `--connect 14134` to those arguments.
  Stops move and keys light up on the console as the agent plays. The port listens on this
  computer only, and only when you ask for it. If the window is not open, the server exits with
  a message saying so.
- `organs.installed` lists the organs on this computer; in the window plane, `ui.page`,
  `ui.skin`, `ui.zoom` and `ui.screenshot` show a page and photograph the window.
- Every tool says whether it only reads (`readOnlyHint`), reaches beyond this computer
  (`openWorldHint`) or can delete or overwrite (`destructiveHint`). The skills are MCP resources
  (`skill://organcraft-registration/SKILL.md`) and the `organcraft_skill_read` tool.

### Recording a real organ

Draw one stop on the organ, then run
`organcraft-mcp capture --out D:\takes\principal8.wav --first 36 --last 96` and press and
release each key when the terminal says so. You get the recording and a timing file beside it.
`run --cmd capture.inputs` lists the microphones and interfaces. After slicing, run
`capture.analyze_pipe` (pitch correction, release cue, click-free sustain loops, optional
`smpl`/`cue ` stamping), `capture.build_odf` (writes a GrandOrgue `.organ` definition), and
`capture.package` (packs the organ folder into a `.orgue` archive). Details: `docs/CAPTURE.md`.

### Live Tuning & Combinations

- `organ.tuning` switches live temperament (`equal`, `pythagorean`, `meantone`, `werckmeister`,
  `vallotti`, `just`), concert pitch (`a4_hz`, 350 to 520), and semitone transposition (-12 to 12).
- `combo.list`, `combo.store`, `combo.recall`, `combo.stepper_next`, `combo.stepper_prev`,
  `combo.general_cancel`, `combo.undo`, and `combo.redo` manage per-organ generals, divisionals,
  stepper cues, and 64-step registration undo/redo (persisted under `%LOCALAPPDATA%\organcraft\combinations\`).
- Many sample sets ship their own generals and divisionals. The first time such an organ loads
  (no saved combinations yet) they are put on the pistons; hover over a General to see its name.
  They set only the stops, couplers, tremulants and switches the set's maker listed and leave
  everything else as it is. Pistons that turn nothing on stay empty, and your own saved
  combinations are never overwritten by loading an organ. Registration > Restore the Organ's Own
  Combinations (or `combo.load_odf`) puts the set's back, replacing all saved generals and
  divisionals of that organ after making a backup copy of the file. `combo.odf_list` lists them.
  The window has buttons for generals 1 to 10 only; divisionals are reached with `combo.recall`.

### Keyboards, pedalboards and swell pedals

- Any MIDI keyboards work: two old synths on a stand make a two-manual organ. Set each one's
  transmit channel: 1 for the first manual, 2 for the second, 3 for a third, 4 for the pedalboard.
- Velocity is ignored, as on a pipe organ. A 49-key keyboard covers most Baroque music; 61 keys
  cover everything.
- Organ-style keyboards have waterfall keys (a square front with no overhanging lip), so the hand
  slides from key to key and the manuals can sit close together. Dual-manual stage organs with
  waterfall keys and MIDI out make a good two-manual console.
- Organ music needs a 30 or 32 note pedalboard; 13 to 25 note bass pedals are too short for most
  of it. Ready-made 32-note MIDI pedalboards cost around two thousand euros; a DIY one (wooden
  keys, a reed switch or Hall sensor per key, a USB MIDI microcontroller) is a classic maker-space
  project.
- An expression pedal sending controller 11 or 7 moves the swell (every swell box together).
- A keyboard that can only send on channel 1 can still be the second manual: route its channel 1
  on the MIDI page (or `midi.route`).
- A keyboard or pedalboard plugged in or out is picked up within a few seconds in the window;
  in a session without a window, run `midi.rescan`. When a device goes, all keys are released
  (stops stay drawn).
- Console thumb pistons sit between the stops and the manuals: latch `Set` and click `G1..G10` to
  store a general combination (saved per organ), `GC` for General Cancel, `Prev` / `Next` / `+Cue`
  for the stepper, and `Undo` / `Redo` for registration history. The same history is in the
  Edit menu: Undo Stop Change (Ctrl+Z) and Redo Stop Change (Ctrl+Y or Ctrl+Shift+Z). In a text
  field, such as the chat, these keys edit the text.
- The whole story, with examples and prices: `docs/HARDWARE.md`.

### DAW Plug-in (CLAP vs VST3)

OrganCraft builds as a native **CLAP 1.2.2** instrument plug-in (`OrganCraft.clap`), tested in
REAPER, SoundCraft, and `clap-validator`.

- **Install (Windows):** copy `organcraft_clap.dll` to `%LOCALAPPDATA%\Programs\Common\CLAP\OrganCraft.clap`.
- **Sample set:** set `ORGANCRAFT_ORGAN` to a `.organ` file or `set.orgue::Organ.organ` before
  starting your DAW, or load a project with saved plug-in state. Without a set, it plays the
  built-in 9-drawbar tonewheel organ immediately (with percussion, scanner vibrato/chorus `V1`-`V3` and `C1`-`C3`, tube drive, rotary speaker, and four built-in Tonewheel demos on the Demo page).
- **Loading:** a set decodes in the background (Piteå about 30 s). The host stays responsive;
  the plug-in is silent until the set is ready (the editor says so), and an offline render waits
  for it.
- **Parameters:** 16 automatable CLAP parameters (Master Volume, Swell Expression, Tremulant,
  Rate, Depth, Rotary Fast, Registration, Drawbars 16' to 1'). REAPER draws sliders and automation envelopes
  automatically; SoundCraft sets them through saved JSON state.
- **MIDI control:** channels 1-3 = manuals, channel 4 = pedal, CC 11/7 = swell, CC 1 = rotary,
  Program Change 0 = General Cancel, 1-64 = saved Generals (1-6 fall back to built-in presets),
  126/127 = Stepper Prev/Next.
- **External control port:** set `ORGANCRAFT_CLAP_CONTROL=14135` before launching your DAW to
  expose a localhost-only JSON control port (`organcraft-mcp run --connect 14135 --cmd ...`).
- **Why CLAP instead of VST3?** CLAP (2022, MIT licence, plain C ABI) has first-class MIDI,
  cleaner threading, and zero proprietary SDK or GPLv3 restrictions, matching OrganCraft's
  MIT/Apache-2.0 licence. VST3 (2008, Steinberg) still reaches Cubase and Ableton Live; if needed
  later, `clap-wrapper` can wrap `OrganCraft.clap` as VST3/AU. Full comparison: `docs/CLAP_AND_VST3.md`.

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
- Before playing an unfamiliar organ, `registration.preview` (or ask the assistant) shows which
  stops a preset would draw: presets read stop names, and odd names can fool them.
- Imported files keep names like `fugue3`; give them real titles with Edit on the Music page.
- Choose the Johann Sebastian voice and switch on Read aloud for a Thomaskantor who speaks.
- To talk with him, SpeechCraft must be running. With Talk only he explains and looks things up
  and plays nothing; with At the console he may play and change the console, but only after you say
  a clear yes, and "Stopp" always stops at once. With speakers the microphone is muted while
  he or the organ sounds, so wait for the end of a phrase; headphones allow interrupting.
  While you talk, the plain Read aloud button is off.
- Small local models (8 to 12 billion parameters) answer fast but sometimes miss items in a
  long tool result; a larger model is more thorough.

## Pitfalls & Safety

- **No sound?** Check, in order: is an organ loaded (title on the Console)? Is at least one stop
  drawn? Is the master volume up? Does the status bar show your audio device? Does the MIDI page
  show your keyboard as open, and does its light flash when you play? Does the monitor on that
  page show your notes, and on which manual? Is the keyboard sending on channel 1 to 4, or has
  it a route of its own?
- **Crackles with a full organ?** A tutti of a large set sounds close to a thousand pipes at
  once. OrganCraft mixes them on up to four cores when more than 128 sound. If it still crackles,
  raise the audio buffer size (Settings > Audio), close heavy programs, or draw fewer stops. To
  rule the worker threads out, start OrganCraft (or your DAW) with `ORGANCRAFT_VOICE_PARTS=1`:
  everything is then mixed on the audio thread alone, as before 0.5.
- **Memory.** Samples are held in memory as 16-bit stereo, several times their size on disk. The
  61-stop Piteå Extended needs about 3.8 GB. Loading a set larger than free memory will fail or
  make the computer swap.
- **Only sets you may use.** Use sample sets whose licence allows it. Many fine sets are free
  (see Planned Extensions for where). Sets that are encrypted for another program do not work
  here, and OrganCraft will never try to decrypt them.
- **Recording real organs** needs the written consent of whoever is responsible for the
  instrument. Never leave a robot or plunger frame on a keyboard unattended.
- **Control port.** An open control port lets any program on this computer play and change
  the console. It is closed unless you open it.
- **Ears.** Organs have huge dynamics and deep bass. Start quietly, especially on headphones.
- **Cloud models** receive your messages, tool results and the organ's state. The chat refuses
  to send to a cloud provider until you allow it once in LLM & AI.
- **MIDI licences.** Mutopia files carry their licence. Files from elsewhere are recorded as
  "unknown (personal use only)": many MIDI sequences are copyrighted even when the composer
  died centuries ago.
- **Personas are role-play.** Johann Sebastian and the others are voices; the facts and tool
  results under them are the same as the plain assistant's.

## Planned Extensions

OrganCraft is in beta. Built and working is listed under Functions; every feature with its
status is in docs/FEATURES.md. Not built yet:

- Per-element `StoreInGeneral`/`StoreInDivisional` ODF flags (ODF combinations, divisional
  pistons, generals above 10 and recorded wave tremulants are implemented).
- Photo console for sets with `[PanelNNN]` entries.
- Keeping polyphony, wind, loudspeaker routing and the MIDI output after a restart.
- Theatre organ extras (second touch, traps), the
  orchestrion.
- Capture: several microphones aligned at once, the plunger hat on a serial port, a robot arm
  as key presser.
- A tablet or web panel.
- macOS and Linux: the release workflow builds them from 0.4.0 on, untested so far; the
  plug-in's editor is Windows only.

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
| MakerCraft | Fabrication bench (CNC, 3D printer, Bus Pirate) for building pedalboards, swell shoes and the plunger hat; see the organcraft-diy-building skill. |
| SpeechCraft, speech-mcp | The fleet voice layer (Gemini 3.8 Flash TTS). Read aloud uses SpeechCraft for voice and delivery style, speech-mcp as fallback. |

OrganCraft never changes the Storytold craft apps it learns from; it only follows their
conventions (command bus, CLI, MCP, menu bar).
