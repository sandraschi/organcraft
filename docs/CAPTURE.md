# Capturing a real pipe organ

Status 2026-12-02: the human tier runs. `organcraft-mcp capture` records one take from an audio
input while prompting each key, and writes the timing beside it. It has been tried with a webcam
microphone and two prompted keys, never on a real organ. The plunger hat has a tested line
protocol and no hardware. The robot arm has no transport.

Only sample an instrument with the written consent of whoever is responsible for it.

## What a session is

For every stop, alone: press each key, hold it long enough to find a loop in the steady tone,
release it, and keep recording until the room has gone quiet. With the defaults (6 s hold, 8 s
after the release) one 61-key stop takes about 14 minutes per take; a 30-stop organ is roughly
seven hours of key time per take, before stop changes.

## Running the human tier

Draw one stop on the organ, then:

    organcraft-mcp run --cmd capture.inputs
    organcraft-mcp capture --out D:\takes\principal8.wav --first 36 --last 96

The terminal says how long until the first key, then prints `PRESS C2 (36)`, `RELEASE C2 (36)` and so on at the planned
times. Options: `--hold-ms`, `--tail-ms`, `--takes`, `--lead-in-ms` (quiet time recorded before
the first key, default 3000), `--device "name from capture.inputs"`.

It writes two files and never overwrites either:

- `principal8.wav`: 32-bit float, at the input's own sample rate and channel count.
- `principal8.steps.json`: the take report (length, peak, dropped samples, a warning for
  silence or clipping) and when each prompt was shown, in milliseconds from the start of the
  file. A person presses a little after the prompt, so these are search windows, not cut points.

The same recorder is in the command catalog (`capture.record_start`, `capture.record_status`,
`capture.record_stop`), so an agent or the app can run a take too.

## Keeping track: the sample set ledger

A sample set takes days or weeks and several visits to the church, and access to the organ is
the scarce resource. The ledger is one JSON file that says, block by block, what has been
recorded, what was rejected and why, and how far each block has come. A block is one rank over
a range of notes ("Principal 8', Hauptwerk, 36 to 96").

| Stage | Means |
|---|---|
| Planned | in the plan, nothing recorded |
| Recorded | at least one take nobody has rejected |
| Needs retake | every take was rejected (a car, the blower, a key off): the next visit records it again |
| Edited | trimmed, looped, release cut |
| Reviewed | listened to in context and accepted |
| In the ODF | wired into the organ definition |

Logging a take moves a block to Recorded; rejecting its last usable take moves it to Needs
retake. Only verdicts put a block into Needs retake: a block with a usable take cannot be moved
there, mark its bad takes instead. Going forward one stage at a time is the rule (only a reviewed
block goes into the ODF); going back is allowed, except back to Planned once something is
recorded. A new take after
editing sends the block back to Recorded, because the edit was made from an older take.

    organcraft-mcp run --cmd "sampleset.create={\"ledger\":\"D:\\Samples\\MyOrgan\\set.json\",\"organ\":\"St. Michael\"}"
    organcraft-mcp run --cmd "sampleset.add={\"ledger\":\"D:\\Samples\\MyOrgan\\set.json\",\"rank\":\"Principal 8'\",\"division\":\"Hauptwerk\",\"first_note\":36,\"last_note\":96}"
    organcraft-mcp capture --out D:\Samples\MyOrgan\takes\p8_a.wav --first 36 --last 96 --ledger D:\Samples\MyOrgan\set.json --block 1

With `--ledger` and `--block`, `capture` checks the block before the microphone opens (it must
exist, and `--first` and `--last` must cover its whole range) and logs the take when it is done.
If the ledger cannot be written then, the take is still reported as recorded, with the logging
error beside it; log it by hand with `sampleset.take`. Paths (ledger and take files) must be
full paths with the drive. The commands: `sampleset.create`, `sampleset.show` (with take files
missing on disk), `sampleset.add`, `sampleset.remove` (only a block with nothing recorded),
`sampleset.take`, `sampleset.judge` (ok, or retake with the reason), `sampleset.move`, and
`sampleset.todo`: the next visit's work, retakes first, each as a capture plan.

In the window, the Sample Set page (F11) shows the ledger as a board: a column per stage, a
card per block. Drag a card to move it; a move the ledger would refuse is refused on the board
with the reason. Click a card to see its takes, accept them or mark them for a retake, and log a
new take. The page also plans new blocks and lists the next visit's work. Every change goes
through the same `sampleset.*` commands.

Not built: cards made by reading the takes folder or the ODF by themselves (the ledger is kept by
these commands), and locking. One writer at a time: if the window and a `capture` in a terminal
write the ledger at the same moment, one of the two changes is lost. Several people editing one
ledger at once is not supported.

## After the take

- Built:
  - `organcraft-ai` slices a signal at silences, estimates pitch (`estimate_f0_autocorr`), detects
    release onset (`find_release_frame`), and searches for click-free sustain loops (`find_loops`).
  - `organcraft-odf` writes `smpl`/`cue ` RIFF markers (`write_sampler_meta`) and GrandOrgue
    `.organ` definitions (`write_odf_text`).
  - Command bus pipeline: `capture.analyze_pipe` (pitch, release, loops, optional WAV stamping),
    `capture.build_odf` (`.organ` generation), and `capture.package` (`.orgue` archive with
    `organindex.ini`). End-to-end tested into `load_organ` and `Sampler`.
- Not built yet: automatic multi-perspective microphone alignment (dry + wet mic mixes).

## Three ways to press the keys

| Tier | What | Built | Not built |
|---|---|---|---|
| Human | A person follows prompts on the terminal | Prompts, recording, timing file | Prompts in the app window, audible count-in |
| Plunger hat / key clicker | DIY machine on the manual that presses the keys; the design is the key clicker (below) | Serial line protocol; clicker drawings, printed parts and firmware (not built or run on hardware yet) | A serial port opener in `capture`, waiting for `ok P` before timing the hold |
| Robot arm | Nori A3 or saschirob, taught a few keys | Position interpolation between taught keys | Transport to the robot's MCP server |

`--tier plunger-hat` and `--tier robot-arm` exit with code 2 and `not_implemented`.

### Plunger hat protocol

One ASCII line per action, newline terminated. `n` counts plungers from 0 at the lowest key the
hat covers.

- `P<n>` press plunger n
- `R<n>` release plunger n
- `A` release all

### The key clicker

The design chosen for this tier is in [`hardware/clicker/`](../hardware/clicker/README.md): instead
of one plunger per key, a carriage runs along a beam that rests on the key cheeks (on felt, never
fastened to the console) and presses one key at a time with two scotch-yoke plungers, one for the
naturals and one for the sharps. Each press turns the crank just past the bottom of its stroke,
onto a stop, where the key's own spring holds it: the key stays down with the driver switched
off, so nothing hums in the recording. The
firmware answers `P<n>`, `R<n>` and `A` as above (each with an `ok` line once done), plus
commands to home it and to teach key positions. Still open: a version for the pedalboard.

## Microphones

One input device per take today, with however many channels it offers. Planned: several named
perspectives recorded at the same time (close to the case, in the nave, at the rear) so a set
can be mixed later. For that, use one multichannel interface; recording several separate
devices in sync is not planned.
