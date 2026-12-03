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

## After the take (partly built)

- Built: `organcraft-ai` can slice a signal at silences and estimate a pitch; `organcraft-odf`
  can write loop and release markers into a WAV.
- Not built: cutting a take into one file per pipe using the steps file, loop point search,
  release marking, and writing the `.organ` definition for the new set.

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
