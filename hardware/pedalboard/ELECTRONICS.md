# Pedalboard electronics: Hall switches, shift registers, a Pico, USB MIDI

One Hall-effect switch per key, five 74HC165 shift registers, a Raspberry Pi Pico running the
firmware in `firmware/`, and a USB cable to the computer. The board appears as a class-compliant
USB MIDI device ("OrganCraft Pedalboard"): no driver on Windows, macOS or Linux. Keys play on MIDI
channel 4, the pedal channel of OrganCraft; a swell shoe sends controller 11 on the same channel.

Status: designed, the firmware compiles for the RP2040 and passes clippy. **Nobody has built it
yet.** Build one key and the controller first (step 1 of the build order below) before ordering
32 of everything.

## Contents

1. [Why Hall switches](#1-why-hall-switches)
2. [Parts](#2-parts)
3. [Circuit](#3-circuit)
4. [Wiring along the board](#4-wiring-along-the-board)
5. [Magnets: polarity and distance](#5-magnets-polarity-and-distance)
6. [Firmware](#6-firmware)
7. [Build order and tests](#7-build-order-and-tests)
8. [Changing the design](#8-changing-the-design)

## 1. Why Hall switches

| Switch | For | Against |
|---|---|---|
| Microswitch | cheap, no electronics per key | clicks, wears, needs exact adjustment of the actuator |
| Reed switch and magnet | quiet, cheap | glass breaks, contacts bounce, switching point drifts between reeds |
| **Hall switch and magnet** | silent, no contact to wear, no bounce, switching point set by the magnet distance | needs 3 wires and about 3 mA per key |
| Infrared reflective sensor | silent | sensitive to dust and ambient light, analog, needs calibration |

The part is the **TI DRV5023AJ in TO-92 (DRV5023AJLPG)**: a unipolar digital Hall switch with
an open-drain output, 2.5 to 38 V supply, about 2.7 mA, and a response time of about 13 µs. Its
typical operate point is 6.9 mT (3 to 12 mT over tolerance and temperature), its release point
3.2 mT typical (down to 1.0 mT).

Do **not** use the DRV5032 for this: it is a low-power part that samples the field only 20 times
a second (80 at best), which adds up to 50 ms of delay to every note.

## 2. Parts

For a 30-note board with a swell shoe and eight toe studs. Order spares of the small parts.

| Qty | Part | Notes |
|---|---|---|
| 1 | Raspberry Pi Pico (RP2040) | any RP2040 board with USB works if you change the pin numbers |
| 30 (+4) | DRV5023AJLPG Hall switch, TO-92 | the AJ version; FA is too sensitive for this geometry |
| 30 (+4) | NdFeB disc magnet 4 x 2 mm, N42 | not bigger: see section 5 |
| 5 | 74HC165 (DIP-16) | 8 inputs each: 4 for 30 or 32 keys, 1 for the toe studs |
| 5 | 10 k resistor network, 9-pin SIP (8 resistors, common pin) | pull-ups for the inputs |
| 5 | 100 nF ceramic capacitor | one at each 74HC165 |
| 30 | 100 nF ceramic capacitor | one across VCC and GND at each sensor |
| 1 | 47 µF electrolytic capacitor | on the 5 V bus at the controller |
| 1 | 10 k linear potentiometer, 24 mm, 7 mm bushing | swell shoe (optional) |
| 8 | momentary push buttons, normally open | toe studs (optional) |
| 2 | 20-way ribbon cable, about 70 cm each | sensor bus, one per half of the board |
| 1 | perfboard about 70 x 50 mm, IC sockets, pin headers | the controller board |
| 1 | USB cable | data cable, not charge-only |

The printed parts (sensor mounts, magnet carriers, controller case) are in `stl/`.

## 3. Circuit

```
                    Pico                                  74HC165 chain
               +-------------+         +---------+    +---------+         +---------+
   USB ========| USB         |   GP2 --| CP   (2)|----| CP   (2)|-- ... --| CP   (2)|
               |             |   GP3 --| PL   (1)|----| PL   (1)|-- ... --| PL   (1)|
               |             |   GP4 --| QH   (9)|  +-| QH   (9)|       +-| QH   (9)|
               |  VBUS (40) -+-- 5 V   | DS  (10)|--+ | DS  (10)|--...--+ | DS  (10)|-- GND
               |  3V3  (36) -+-- 3.3 V | CE  (15)|-GND| CE  (15)|-GND     | CE  (15)|-GND
               |  GND   (38) |         | D0..D7  |    | D0..D7  |         | D0..D7  |
               |  GP26  (31) |-- swell  +---------+    +---------+         +---------+
               |  AGND  (33) |          chip 1           chip 2              chip 5
               |  GP25 (LED) |          keys 0-7         keys 8-15           toe studs
               +-------------+
```

- **74HC165**: VCC (16) to 3.3 V, GND (8) to GND, 100 nF from pin 16 to pin 8 on every chip. All
  CP pins together to GP2, all PL pins together to GP3, all CE pins to GND. Chip 1's QH goes to
  GP4; chip 1's DS takes chip 2's QH, chip 2's DS takes chip 3's QH, and so on; the last chip's DS
  goes to GND.
- **Inputs**: every D input has a 10 k pull-up to **3.3 V** (the common pin of each resistor
  network goes to 3.3 V). A sensor or a stud pulls its input to GND when active. Unused inputs
  simply stay high.
- **Input order** (as the firmware reads them): chip 1 D7 is key 0 (the lowest C), D6 key 1,
  down to D0 key 7; chip 2 D7 is key 8, and so on. Keys 30 and 31 (chip 4 D1, D0) are the top
  f#' and g' of a 32-note board. Chip 5 D7 to D0 are toe studs 1 to 8.
- **Sensors**: DRV5023 TO-92 pins, looking at the branded (flat) face, legs down: 1 VCC, 2 GND,
  3 OUT. VCC from the Pico's VBUS (5 V), GND, OUT to the key's input. The output is open drain, so
  the pull-up to 3.3 V keeps the input safe for the Pico even though the sensor runs on 5 V. A
  100 nF capacitor right across VCC and GND at each sensor keeps the long bus quiet.
- **Power**: 30 sensors draw about 80 mA from VBUS; with the Pico, under 150 mA. The firmware asks
  the computer for 250 mA. Put the 47 µF capacitor across the 5 V bus where it leaves the
  controller.
- **Swell shoe**: potentiometer ends to 3V3 (36) and AGND (33), wiper to GP26 (31), mounted with
  `stl/pot_bracket.stl`. A shoe turns the pot through only part of its track (often 60 to 90 of
  its 270 degrees), so the firmware maps a calibrated stretch onto 0 to 127: set `SWELL_CLOSED`
  and `SWELL_OPEN` in `src/main.rs` to the raw readings (0 to 4095) at the two ends of the shoe's
  travel. To find them, flash with the defaults, move the shoe to each end and watch the value
  OrganCraft's swell slider reaches; multiply by 32 for a first estimate.
- **Toe studs**: each button from a chip 5 input to GND.

## 4. Wiring along the board

The sensors sit in one line across the board, 55 mm from the key tips, so the wiring is two
ribbon cables running left and right from the controller case in the middle of the far rail.

| Ribbon wire | Left ribbon (keys 0 to 14) | Right ribbon (keys 15 to 29, or 31) |
|---|---|---|
| 1 | 5 V | 5 V |
| 2 | GND | GND |
| 3 to 17 | OUT of keys 0 to 14 | OUT of keys 15 to 29 |
| 18, 19 | GND, 5 V (second pair for the far end) | OUT of keys 30, 31 on a 32-note board, or GND, 5 V |
| 20 | spare | spare |

At each sensor, split the ribbon apart for a few centimetres, take 5 V, GND and that key's wire,
and solder them to the sensor's legs with the 100 nF capacitor. Heat-shrink each leg. Fix the
ribbon to the base with cable clips every 15 cm so no key can catch it.

## 5. Magnets: polarity and distance

**Polarity.** The DRV5023 responds to a **south** pole facing its branded face. Before gluing
anything, put one sensor on the breadboard with an LED (sensor OUT to the LED's cathode, LED
anode through 1 k to 3.3 V): the LED lights when the right face of the magnet comes close. Mark
that face on every magnet with a felt pen, then press the magnets into the carriers all the same
way round, marked face down.

**Distance.** The numbers below come from the formula for the field on the axis of a disc magnet
and the DRV5023AJ data sheet. `cad/pedalboard.py` prints them for the current dimensions.

| | Gap magnet to sensor | Field (4 x 2 mm N42) |
|---|---|---|
| Key at rest | 17.2 mm | 0.9 mT (worst-case release point 1.0 mT: every sensor releases) |
| Key fully down | 3.5 mm | 47 mT (worst-case operate point 12 mT: every sensor operates) |
| Switches on, typical | 8.0 mm | 6.9 mT: about 67 % of the way down |
| Switches on, worst case | 6.4 mm | 12 mT: about 79 % of the way down |
| Switches off again, typical | 10.6 mm | 3.2 mT |

A bigger magnet (6 x 3 mm) looks safer but is not: at rest it still gives about 2.6 mT, more than
the worst-case release point, so a key with an unlucky sensor would never switch off. If you
change the key travel or the sensor position, run the script and check that the rest field stays
under 1.0 mT and the pressed field over 12 mT.

## 6. Firmware

`firmware/` is a small Rust program for the RP2040 using the Embassy framework (embassy-rp,
embassy-usb with its USB MIDI class). Every millisecond it reads all 40 inputs through the shift
registers, accepts a change after two identical reads, and sends:

| Input | MIDI |
|---|---|
| key n pressed / released | note on / off, channel 4, note 36 + n, velocity 100 / 0 |
| swell pot moved | controller 11, channel 4, 0 to 127 between the calibrated ends, sent whenever that value changes (a small filter ignores ADC jitter) |
| toe stud n pressed / released | note on / off, channel 16, note 36 + n (for MIDI learn) |

The constants at the top of `src/main.rs` set the number of keys (30 or 32), the lowest note,
the channels and the swell dead band. The USB IDs are the pid.codes test pair (1209:0001), which
is fine for a board you build for yourself, not for selling.

Build and flash:

```powershell
rustup target add thumbv6m-none-eabi
cargo install elf2uf2-rs
cd hardware\pedalboard\firmware
cargo build --release
# Hold BOOTSEL on the Pico while plugging it in; it appears as a drive called RPI-RP2. Then:
cargo run --release
```

`cargo run` converts the program to UF2 and copies it onto the Pico. Without `elf2uf2-rs`,
`elf2uf2-rs target\thumbv6m-none-eabi\release\organcraft-pedalboard pedalboard.uf2` makes a file
you can drag onto the RPI-RP2 drive yourself.

## 7. Build order and tests

1. **One key on the bench.** A Pico, one 74HC165 on a breadboard, one sensor, one magnet, one
   printed sensor mount and magnet carrier on a scrap of wood with one key strip on a hinge.
   Flash the firmware with `KEYS = 1`. In OrganCraft, open the MIDI page (F4): the input blinks;
   on the Console, the lowest pedal key lights. Note at which depth the key plays and releases.
   Try two or three springs here and choose by feel.
2. **The controller board.** All five chips, the resistor networks, the capacitors, the swell
   connector, in the printed case.
3. **The pedalboard without electronics.** Keys, rod, spacers, rod supports, springs, guide
   blocks, stop rail. Every key must return by itself and must not rub its neighbour.
4. **Sensors one octave at a time.** Mount, solder, and test each octave on the Console before the
   next: a key that never lights has a wiring fault or a reversed magnet; a key that stays lit has
   its magnet too close at rest.
5. **The swell shoe and studs** last.

## 8. Changing the design

Everything mechanical comes from the numbers at the top of `cad/pedalboard.py`. Change them and
run it again: the drawings, the cut list, the DXF files and the STLs follow, and the script prints
the sensor gaps and fields so you can check section 5 still holds. The script is a starting point
and a set of drawings to build from, not a finished product: please report what you had to change.
