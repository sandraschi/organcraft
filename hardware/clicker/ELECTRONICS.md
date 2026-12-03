# Key clicker electronics and firmware

A Raspberry Pi Pico, three TMC2209 stepper drivers in step/dir mode, three steppers (the carriage
and two crank plungers), an end-stop switch and two Hall switches that index the cranks. The Pico
appears as a USB serial port; commands are ASCII lines.

Status: designed; the firmware compiles for the RP2040 and passes clippy, and its logic library
(parser with range checks, key map, motion ramp) passes its unit tests on a PC. **Not run on
hardware yet.**

## Contents

1. [Parts](#1-parts)
2. [Wiring](#2-wiring)
3. [Power](#3-power)
4. [Driver settings](#4-driver-settings)
5. [Commands](#5-commands)
6. [Calibration](#6-calibration)
7. [Bench test, one module first](#7-bench-test-one-module-first)
8. [Building the firmware](#8-building-the-firmware)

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
| 3 | 10 k resistor | EN pull-ups to 3.3 V |
| 1 | 5 V buck regulator module (12 V in) + 1N5819 Schottky diode | powers the Pico from the 12 V supply |
| 1 | 12 V 2 A power supply with a 5.5/2.1 mm jack | motors and Pico |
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
| VSYS (pin 39) | | 5 V buck output through the Schottky diode (band towards VSYS) |
| 3.3 V | 3V3 OUT (pin 36) | driver VIO, Hall switch VCC, the three EN pull-ups |
| GND | any GND | everything, including the 12 V supply's minus |

- **Drivers**: VM to +12 V with a 100 µF capacitor right at the board, GND to the supply minus and
  to the Pico's GND, VIO to 3.3 V, motor coils to A1/A2 and B1/B2. MS1 and MS2 set the microsteps;
  the firmware assumes **16 microsteps**. On the TMC2209 that is MS1 and MS2 both high, but boards
  label these pins differently: check your board's table before you power it.
- **EN pull-ups**: a 10 k resistor from each EN pin to 3.3 V keeps every driver off while the Pico
  boots or is being flashed, so no motor twitches.
- **Hall switches**: DRV5023 TO-92, branded face towards the crank rim, in the block at the side
  of the disc (3 o'clock seen from the front); the magnet passes it when the pin is about 34
  degrees before the top. Legs: 1 VCC (3.3 V), 2 GND, 3 OUT. The south pole of the
  magnet faces the sensor.
- **Never plug or unplug a motor while the 12 V supply is on**: it destroys stepper drivers.

## 3. Power

The Pico runs from the 12 V supply, not from USB: a 5 V buck module feeds VSYS through a Schottky
diode. The Pico has its own diode from VBUS to VSYS, so USB and the buck can both be connected;
whichever is higher powers the board, and neither feeds back into the other. This keeps the Pico
awake when the USB cable is pulled, so it can let go of a held key (see section 5).

If the 12 V supply fails, everything stops. A key that was down **stays down**, held by the crank
resting on its stop. Turn the disc back by hand, or restore power and send `H`.

## 4. Driver settings

- **Current**: set each driver's current with its potentiometer, measuring the reference voltage
  as the board's documentation says. Start low: pancake motors need little, and less current is
  less heat and less noise. Raise it only if the carriage loses steps or a key does not go down.
- **Quiet**: StealthChop is the TMC2209 default in step/dir mode. Between moves the firmware
  switches every driver off (EN high), so nothing hums while a pipe is being recorded. A held key
  is held by the crank lug on its stop, with no current. An unpowered carriage motor settles to
  the nearest full step, at most half a full step away: 0.1 mm.
- **Direction**: "forward" means clockwise seen from the disc side for the cranks, away from the
  end-stop for the carriage. If a motor turns the wrong way, set `CRANK_INVERT` or `X_INVERT` in
  `src/main.rs` and flash again.

## 5. Commands

One line each, answered with one line that starts with `ok` or `err`. Positions are in hundredths
of a millimetre from the end-stop, from 0 to 100000 (1000 mm).

| Command | Does |
|---|---|
| `H` | home: release any key, both cranks to the top (index found with the Hall switch, searching backwards so no plunger goes down), then the carriage to the end-stop |
| `O <x0> <octave> [pc]` | key layout: key 0 at `x0`, octave width (for example `16400` = 164 mm, at most `30000`), pitch class of key 0 (0 = C, default) |
| `X<n> <x>` | set key n's position after checking it by eye |
| `G <x>` | move the carriage to `x` without pressing (for teaching) |
| `P<n>` | move to key n and press it (releases any other key first) |
| `R<n>` | release key n |
| `A` | release whatever is down |
| `?` | position, whether homed, which key is held |

`P`, `R` and `A` are exactly what OrganCraft's `PlungerHat` actuator sends, with key numbers
counted from the first note of the capture plan. Key numbers run from 0 to 63.

Refusals: `G` and `P` answer `err ... not-homed (send H)` until `H` has succeeded. `H` answers
`err H` with the reason (`natural-index-not-found`, `sharp-index-not-found`,
`endstop-not-found`); if a crank could not be homed, the carriage is **not moved**, so a plunger
that may still be down is never dragged across the keys. `P` on a sharp answers
`sharp-module-not-fitted` when the firmware is built for one module, and
`position-out-of-range` when the layout puts the key outside 0 to 1000 mm.

When the USB connection ends (cable pulled, host reset), the firmware releases the held key. This
is written, not yet tested on hardware.

Timing: `P<n>` answers when the key is down, which includes the carriage travel (about 0.3 s to
the neighbouring key, a few seconds across the whole manual). A host that times the hold from the
moment it sends `P` holds the key that much shorter. OrganCraft will wait for the `ok` once its
capture session speaks to the clicker; a script should do the same.

## 6. Calibration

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

## 7. Bench test, one module first

Before building the carriage, build one plunger module and test it on a single key (a spare
keyboard key, or a key strip on a hinge):

1. In `src/main.rs`, set `CARRIAGE_FITTED` and `SHARP_FITTED` to `false`, flash, and wire the
   natural crank driver and its Hall switch only.
2. Send `H`: the natural crank finds its index and answers `ok H`. Check that the pin then sits
   straight above the shaft. If not, adjust `CRANK_INDEX_TO_TDC` (microsteps forward from the
   index to the top, 3200 per turn, nominally 300 minus half the switch's zone) and flash again.
   The plunger must not touch the key during `H`.
3. Hold the module over the key so that the tip rests 6 mm above it, send `P0` and `R0`. The key
   goes down and comes up; nothing moves sideways because there is no carriage.
4. With the key down, check that the lug rests on the stop boss and that the crank does not creep
   back: push the key up by hand, it must not lift. Listen: you should hear nothing.
5. Check the tip compresses its spring a little at the bottom (the key must reach its bed). If the
   key is heavy and the crank stalls before the stop, raise the current a little or fit a softer
   tip spring.
6. Pull the USB cable while a key is down: the key should come up (section 5).
7. Set both switches back to `true` before building the full machine.

## 8. Building the firmware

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
