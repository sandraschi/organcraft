# Capturing a real pipe organ

Status 2026-12-02: the key schedule, the plunger hat protocol and the keybed calibration maths
exist and are tested. Microphone recording, hat firmware and robot transport do not exist.
Nothing here has been tried on a real organ.

Only sample an instrument with the permission of whoever is responsible for it.

## What a session is

For every stop, alone: press each key, hold it long enough to find a loop in the steady tone,
release it, and keep recording until the room has gone quiet. `capture.plan` produces that
schedule. With the defaults (6 s hold, 8 s tail) one 61-key stop takes about 14 minutes per
take; a 30-stop organ is roughly seven hours of key time per take, before stop changes.

The existing tools then take over: `organcraft-ai` slices a long take at silences and estimates
each pitch; `organcraft-odf` writes loop and release markers into the WAV files.

## Three ways to press the keys

| Tier | What | Built | Not built |
|---|---|---|---|
| Human | A person follows prompts | Prompt sequence | On-screen metronome |
| Plunger hat | DIY frame on the manual, one soft plunger per key | Serial line protocol | The hat, its firmware, a serial port opener |
| Robot arm | Nori A3 or saschirob, taught a few keys | Position interpolation between taught keys | Transport to the robot's MCP server |

### Plunger hat protocol

One ASCII line per action, newline terminated. `n` counts plungers from 0 at the lowest key the
hat covers.

- `P<n>` press plunger n
- `R<n>` release plunger n
- `A` release all

A hat covering one octave is moved along the manual between passes; the plan is then run per
octave. The tips are soft so the hat cannot mark the keys.

Open design questions, not decided: solenoid or servo, per-plunger force limit, how the hat
registers against the key cheeks, whether the pedalboard gets its own frame.

## Microphones

Planned as named perspectives recorded at the same time, one WAV per perspective per pipe, so
a set can be mixed later: a close pair near the case, a pair in the nave, optionally a rear
pair. No recorder is built; channel count, sample rate and file layout are not decided.
