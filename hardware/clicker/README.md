# Key clicker: presses organ keys for sampling

A carriage that travels along a manual and presses one key at a time, so that a real organ can be
recorded pipe by pipe without someone at the console for hours. It speaks the plunger protocol of
OrganCraft's capture session (`P<n>`, `R<n>`, `A`) over USB serial.

![Front view](drawings/sheet1_56.png)

**Status: a design, not yet a built machine.** The drawings and the 3D-printable parts are
generated and checked by software (every STL is a closed solid; holes, pockets and the tip's
travel are verified), the firmware compiles for the RP2040, passes clippy, and its command parser,
key map and motion ramp pass their tests on a PC. Nothing has moved yet. Build one plunger module
first and check it on the bench (see `ELECTRONICS.md`, section 6).

## How it works

Organ keys are on or off: a pipe sounds the same however the key goes down. So the machine only
has to press a key, hold it for a set time, and let go. Sampling plays one pipe at a time, so one
moving carriage replaces a plunger per key; moving to the next key happens during the silence that
the room's echo needs anyway.

- **The beam**: a 2020 aluminium profile, 909 mm for a 56-key manual, standing on two feet.
- **The feet**: rest on the key cheeks (the wooden blocks at each end of the manual) on felt, with a
  felt-lined lip down the outside of each cheek so the rig cannot drift sideways. M8 screws set the
  height. Nothing is screwed, glued, clamped or taped to the console. Pressing a key pushes the rig
  up by a few newtons, far less than its own weight, so it stays put.
- **The carriage**: runs on four V-wheels along the beam, pulled by a GT2 belt and a stepper. It
  carries two plunger modules side by side in depth: one over the front of the naturals, one 52 mm
  further back over the sharps (the sharps of an organ manual start a few centimetres behind the
  front edge, out of reach of a single plunger).
- **The plungers**: each is a scotch yoke. A pin on a crank disc runs in a horizontal slot of a
  sliding yoke; half a turn of a flat stepper moves the yoke 19 mm, from 6 mm above the key to the
  bottom of the key's travel plus 3 mm of spring in the felt tip. At the top and the bottom of the
  turn (the dead centres) the key's force runs straight through the motor shaft, so the motor
  needs no current to hold the key: the driver is switched off and the key stays down **in
  silence**. A hobby servo would hum through every sustained note; a solenoid would clack on
  every attack.
- **Calibration**: home the machine, jog the carriage over the lowest and the highest key, send
  the octave width, and fix any key that is off with one command. The capture session already
  interpolates key positions the same way for a robot arm.

## Limits

- It needs about 150 mm of free height above the keys: fine on the top manual of an organ or on a
  single-manual instrument. Under an overhanging upper manual it does not fit. There, use a coupler
  (with II/I drawn, keys pressed on manual I also sound manual II's pipes, at the price of more key
  weight and some coupler noise), or the robot arm route.
- The pedal needs a stronger version of the same idea on a floor beam. Not drawn yet.
- Key positions live in the Pico's memory until it loses power; send the layout again at the start
  of a session (a short script, or later OrganCraft itself).
- The capture session in OrganCraft does not open serial ports yet: today you drive the clicker
  from a serial terminal or a script. Connecting it (and waiting for each `ok P` before timing the
  hold, so that travel time does not shorten the held note) is the next step on the OrganCraft side.

## What is here

| Path | What |
|---|---|
| `drawings/clicker_56.pdf` | three A3 sheets: front view over a manual, side view of where each plunger presses, the plunger module |
| `drawings/sheet1_56.png` ... `sheet3_56.png` | the same as pictures |
| `drawings/printed_parts.png` | the printed parts |
| `drawings/bom.csv` | everything to print and to buy |
| `drawings/key_positions_56.csv` | the default key positions (x of every key centre from the lowest key) |
| `stl/` | 12 printed parts |
| `cad/clicker.py` | the generator: every dimension is a number at the top |
| `ELECTRONICS.md` | drivers, wiring, power, firmware, commands, calibration, bench test |
| `firmware/` | Rust (Embassy) firmware for the Pico |

## Regenerating

```powershell
uv run --with trimesh --with manifold3d --with matplotlib --with ezdxf python hardware\clicker\cad\clicker.py
uv run --with trimesh --with manifold3d --with matplotlib --with ezdxf python hardware\clicker\cad\clicker.py --keys 61 --octave 165.5
```

Measure the octave width of the manual you sample (from the left edge of one C to the left edge
of the next) and its key dip; both change the drawings, the beam length and the plunger stroke.

## Printed parts

| STL | Qty | What |
|---|---|---|
| `foot` | 2 | rests on a key cheek; print one mirrored |
| `beam_end` | 2 | on each beam end, carries the height screw |
| `motor_mount` | 1 | X motor and end-stop switch |
| `idler_mount` | 1 | belt idler, slotted for tension |
| `carriage` | 1 | wheels, belt clamps and the arm for the modules |
| `module_plate` | 2 | plunger module body |
| `module_spacer` | 1 | hangs the natural module 12 mm lower than the sharp one |
| `crank_disc` | 2 | crank with pin and index magnet |
| `yoke` | 2 | the sliding bar |
| `tip` | 2 | felt foot on a sprung stem |
| `case_base`, `case_lid` | 1 each | electronics |

PETG for the carriage, yokes and crank discs; PLA is fine for the rest. Sand the yoke faces and
the guide channels smooth; a drop of dry PTFE lubricant helps.

## Licence

The drawings, the STLs, the generator and the firmware are part of OrganCraft: MIT OR Apache-2.0.
