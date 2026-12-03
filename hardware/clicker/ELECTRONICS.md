# Key clicker electronics and firmware

A Raspberry Pi Pico, three TMC2209 stepper drivers in step/dir mode, three steppers (the carriage
and two crank plungers), an end-stop switch and two Hall switches that find each crank's top dead
centre. The Pico appears as a USB serial port; commands are ASCII lines.

Status: designed; the firmware compiles for the RP2040 and passes clippy, and its logic library
(parser, key map, motion ramp) passes its unit tests on a PC. **Not run on hardware yet.**

## Contents

1. [Parts](#1-parts)
2. [Wiring](#2-wiring)
3. [Driver settings](#3-driver-settings)
4. [Commands](#4-commands)
5. [Calibration](#5-calibration)
6. [Bench test, one module first](#6-bench-test-one-module-first)
7. [Building the firmware](#7-building-the-firmware)

## 1. Parts

| Qty | Part | Notes |
|---|---|---|
| 1 | Raspberry Pi Pico (RP2040) | |
| 3 | TMC2209 driver board (StepStick format) | quiet StealthChop is the default in step/dir mode |
| 1 | NEMA 17 stepper, about 40 mm | carriage |
| 2 | NEMA 17 pancake stepper, about 20 mm, 5 mm D-shaft | plungers |
| 1 | microswitch with lever, normally open | carriage end-stop |
| 2 | DRV5023AJ Hall switch (TO-92) + 4 x 2 mm magnet | crank index |
| 3 | 100 µF electrolytic capacitor, 25 V or more | one across each driver's motor supply |
| 1 | 12 V 2 A power supply with a 5.5/2.1 mm jack | motor power |
| 1 | perfboard about 70 x 50 mm, pin headers for the driver boards | |

## 2. Wiring

| Signal | Pico pin | Goes to |
|---|---|---|
| X STEP / DIR / EN | GP2 / GP3 / GP4 (pins 4, 5, 6) | carriage driver |
| Natural crank STEP / DIR / EN | GP5 / GP6 / GP7 (pins 7, 9, 10) | natural plunger driver |
| Sharp crank STEP / DIR / EN | GP8 / GP9 / GP10 (pins 11, 12, 14) | sharp plunger driver |
| X end-stop | GP11 (pin 15) | microswitch to GND (internal pull-up) |
| Natural index | GP12 (pin 16) | DRV5023 OUT (open drain, internal pull-up) |
| Sharp index | GP13 (pin 17) | DRV5023 OUT |
| 3.3 V | 3V3 OUT (pin 36) | driver VIO, Hall switch VCC |
| GND | any GND | everything, including the 12 V supply's minus |

- **Drivers**: VM to +12 V with a 100 µF capacitor right at the board, GND to the supply minus and
  to the Pico's GND, VIO to 3.3 V, motor coils to A1/A2 and B1/B2. MS1 and MS2 set the microsteps;
  the firmware assumes **16 microsteps**. On the TMC2209 that is MS1 and MS2 both high, but boards
  label these pins differently: check your board's table before you power it.
- **Hall switches**: DRV5023 TO-92, branded face towards the crank rim, legs: 1 VCC (3.3 V), 2 GND,
  3 OUT. The south pole of the magnet faces the sensor at top dead centre.
- **Never plug or unplug a motor while the 12 V supply is on**: it destroys stepper drivers.

## 3. Driver settings

- **Current**: set each driver's current with its potentiometer, measuring the reference voltage
  as the board's documentation says. Start low: pancake motors need little, and less current is
  less heat and less noise. Raise it only if the carriage loses steps or a key does not go down.
- **Quiet**: StealthChop is the TMC2209 default in step/dir mode. Between moves the firmware
  switches every driver off (EN high), so nothing hums while a pipe is being recorded. An
  unpowered carriage motor settles to the nearest full step, at most half a full step away: 0.1 mm.

## 4. Commands

One line each, answered with one line that starts with `ok` or `err`. Positions are in hundredths
of a millimetre from the end-stop.

| Command | Does |
|---|---|
| `H` | home: both cranks to top dead centre, then the carriage to the end-stop |
| `O <x0> <octave> [pc]` | key layout: key 0 at `x0`, octave width (for example `16400` = 164 mm), pitch class of key 0 (0 = C, default) |
| `X<n> <x>` | set key n's position after checking it by eye |
| `G <x>` | move the carriage to `x` without pressing (for teaching) |
| `P<n>` | move to key n and press it (releases any other key first) |
| `R<n>` | release key n |
| `A` | release whatever is down |
| `?` | position, whether homed, which key is held |

`P`, `R` and `A` are exactly what OrganCraft's `PlungerHat` actuator sends, with key numbers
counted from the first note of the capture plan. The machine refuses to press before `H` has
succeeded, and lets go of a key when the USB connection drops.

Timing: `P<n>` answers when the key is down, which includes the carriage travel (about 0.3 s to
the neighbouring key, a few seconds across the whole manual). A host that times the hold from the
moment it sends `P` holds the key that much shorter. OrganCraft will wait for the `ok` once its
capture session speaks to the clicker; a script should do the same.

## 5. Calibration

1. Power up, open the serial port (any terminal; the baud rate does not matter for USB serial),
   send `H`. Expect `ok H`.
2. With `G`, move the carriage until the natural plunger's tip is centred over the lowest key
   (for example `G 3000`, then `G 3050` ...). Note that position.
3. Do the same over the C an octave or more higher. The difference divided by the number of
   octaves is the octave width.
4. Send `O <x0> <octave> 0` (or the pitch class of the lowest key if it is not a C).
5. Press a few keys across the manual with `P<n>` / `R<n>`, sharps included. Sharps on real
   manuals are grouped slightly, not exactly half way between naturals: teach any that miss with
   `X<n> <x>`.
6. Save the commands that worked in a text file and send them at the start of every session.

## 6. Bench test, one module first

Before building the carriage, build one plunger module and test it on a single key (a spare
keyboard key, or a key strip on a hinge):

1. In `src/main.rs`, set `CARRIAGE_FITTED` and `SHARP_FITTED` to `false`, flash, and wire the
   natural crank driver and its Hall switch only.
2. Send `H`: the natural crank finds its index and answers `ok H`. Check that the pin then sits
   straight above the shaft; if not, set `CRANK_INDEX_OFFSET` (microsteps, 3200 per turn) and
   flash again.
3. Hold the module over the key so that the tip rests 6 mm above it, send `P0` and `R0`. The key
   goes down and comes up; nothing moves sideways because there is no carriage.
4. Listen while the key is held: you should hear nothing. Measure the press time with a phone's
   slow-motion camera if you want numbers.
5. Check the tip compresses its spring a little at the bottom (the key must reach its bed).
6. Set both switches back to `true` before building the full machine.

## 7. Building the firmware

```powershell
rustup target add thumbv6m-none-eabi
cargo install elf2uf2-rs
cd hardware\clicker\firmware
cargo build --release
# Hold BOOTSEL on the Pico while plugging it in, then:
cargo run --release
```

The logic library also builds and tests on a PC: `cargo test --lib --target x86_64-pc-windows-msvc`
(or your machine's target triple).
