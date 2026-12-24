# Hardware: keyboards, pedalboards and the console you build around OrganCraft

OrganCraft plays with the mouse, but an organ is played with two hands on two keyboards and two
feet on a pedalboard. This page is about getting there, from the cheapest route (two old synths
on a stand) to a ready-made console and a pedalboard you build yourself.

Prices are what the shops listed in December 2026 and will move. Product names are given as
factual examples of hardware that sends MIDI; OrganCraft has no connection with any maker.

## Contents

1. [What OrganCraft needs from hardware](#1-what-organcraft-needs-from-hardware)
2. [Keyboards (manuals)](#2-keyboards-manuals)
3. [Pedalboards](#3-pedalboards)
4. [Building a pedalboard yourself](#4-building-a-pedalboard-yourself)
5. [Swell pedals, pistons and the rest of the console](#5-swell-pedals-pistons-and-the-rest-of-the-console)
6. [The bench, the room and the sound](#6-the-bench-the-room-and-the-sound)
7. [What OrganCraft does with MIDI today, and what is planned](#7-what-organcraft-does-with-midi-today-and-what-is-planned)

## 1. What OrganCraft needs from hardware

MIDI note on and note off, by channel, and optionally an expression pedal:

| MIDI channel | Plays |
|---|---|
| 1 | the first manual (usually the Great) |
| 2 | the second manual |
| 3 | the third manual |
| 4 | the pedal |
| any | controller 11 or 7 from an expression pedal: the swell |

Any keyboard or pedalboard that sends notes over USB MIDI, or over a 5-pin DIN cable into a USB
MIDI interface, works. Velocity is ignored, as on a real pipe organ: a pipe speaks the same however
hard the key goes down. Every MIDI input the computer sees is opened at once, so two or three USB
keyboards and a pedalboard can all be plugged in together. The MIDI page (F4) shows each input
with a light that blinks when it sends.

The one thing to set on each device is its **transmit channel**. Most synths and controllers can
change it in a menu or with a key combination; the manual says how. A keyboard that can only send
on channel 1 can still be the second manual: route its channel 1 on the MIDI page.

## 2. Keyboards (manuals)

### The cheap route: any old couple of synths

Two MIDI keyboards on a two-tier stand make a two-manual organ. Old home keyboards, workstation
synths and plain USB controllers all do. Set the lower one to channel 1 and the upper to channel 2.
Things to know:

- **Range.** Baroque organ music sits in C to c''' (49 notes), so a 49-key keyboard plays most of
  Bach. Romantic and modern music wants 56 to 61 notes (C to g''' or c''''). A 61-key keyboard
  covers everything.
- **Action.** Weighted piano actions are tiring for organ playing and slow on fast passages. A
  light synth action or a semi-weighted one is closer to a good tracker organ.
- **Spacing.** A stand puts the keyboards far apart. On an organ the upper manual sits just above
  and behind the lower one, close enough to play the two with one hand, or to "thumb down" one
  note onto the lower manual. Mount the keyboards as close as their cases allow.
- **Velocity.** Ignored, so velocity curves and dead velocity sensors do not matter.

### Waterfall keys

Piano and most synth keys have a lip at the front that overhangs the key below. Organ keys are
traditionally **waterfall** keys: the front of the key is a flat, square face with no overhang.
The hand can slide off one key onto the next, glissandi and substitutions are easier, and the
manuals can be stacked close together without the lip of the upper keyboard getting in the way of
the lower one. A waterfall keyboard feels like an organ from the first note.

### Specialised organ keyboards

Hammond-style stage organs come with waterfall keys and MIDI out, and many of them are dual-manual
instruments. You pay for a drawbar sound engine OrganCraft will not use, but you get a
playing surface built for organists. Before buying, check in the manual that each manual can
transmit on its own MIDI channel and that there is a pedalboard input.

| Example | What it is | Price seen (Dec 2026) |
|---|---|---|
| Crumar DK61 | Single 61-key waterfall controller, USB MIDI, nine drawbars | about EUR 570 |
| Crumar Mojo 61 with the Mojo Lower Manual MKII | Two 61-key waterfall manuals; the lower one sits under the upper and connects by MIDI | lower manual sold separately |
| Viscount Legend Soul 261 | Two 61-key waterfall manuals, MIDI in and out, a MIDI pedalboard input | about GBP 3,000 |
| Nord Organ 3 | Two 61-key waterfall manuals, MIDI in and out | not checked |
| Hammond XK-7D | Two 73-key waterfall manuals, two MIDI inputs and a MIDI output | about USD 7,300 |

At the other end are MIDI organ consoles sold for home practice with sample-set software: two or
three manuals, a full pedalboard, a bench and drawstop or tab controls in one piece of furniture.
They are the closest thing to a church console at home and cost accordingly.

A used electronic home organ with MIDI out is often the best value of all: manuals, a pedalboard
and a bench for the price of a sofa, and often free to anyone who will carry it away. Check that
it sends MIDI from all its keyboards before you carry it.

## 3. Pedalboards

The pedalboard is where off-the-shelf MIDI gear falls short. Most MIDI bass pedals have 13 to 25
notes, enough for pop bass lines but not for organ music, which needs 30 or 32.

| Kind | Compass | Shape | Where |
|---|---|---|---|
| 13 to 25 note bass pedals | one to two octaves | flat, short keys | stage keyboard players; too small for organ music |
| 30 note | C to f' | flat or concave, often parallel | common on European organs |
| 32 note "AGO" | C to g' | concave and radiating (keys fan out towards the player) | the American Guild of Organists standard; also common in Britain |

Parallel or radiating, flat or concave: players argue about it for life. A concave radiating board
follows the arc of the legs, a flat parallel one is what many older European organs have. If you
practise for a particular church, match its pedalboard.

Ready-made options:

- **New 32-note MIDI pedalboards.** Viscount's MIDI Bass Pedal 32 Concave lists at about
  USD 2,190 (programmable MIDI channel). Small workshops sell concave oak pedalboards in the same
  range.
- **Smaller pedalboards.** 24 and 25 note MIDI pedalboards from small makers cost much less, and
  are a reasonable start for chorale preludes and easy pieces.
- **A used pedalboard with a MIDI retrofit.** Organ builders and church clearances sell old
  pedalboards. A MIDI encoder kit (one switch per key into a scanning board with USB MIDI) turns
  one into a MIDI pedalboard; the next section is the same job done from scratch.

Set the pedalboard to transmit on **channel 4**. OrganCraft draws it as a pedalboard under the
manuals, and the keys light as you play, which is a good way to see that the wiring is right.

## 4. Building a pedalboard yourself

A pedalboard is wood, springs, one switch per key and a small microcontroller. It is a classic
maker project and the cheapest way to a full 30 or 32 note board.

**Our design is in [`hardware/pedalboard/`](../hardware/pedalboard/README.md):** construction
drawings (A3 PDF, PNG, SVG, DXF), a cut list, eleven 3D-printable parts as STL, the electronics
write-up (Hall switches, shift registers, a Raspberry Pi Pico as USB MIDI device), the firmware,
and a list of Vienna workshops with the machines for it. Everything comes from one parametric
script, so a 32-note or differently sized board is a matter of changing numbers. It is a design
that has not been built yet; the text below explains the choices in general terms.

### The mechanical part

- **Keys.** Hardwood (oak, beech, maple) for the naturals, a darker wood or a cap for the sharps.
  The keys pivot at the end under the bench and are held up by springs; the far end, under
  the manuals, is the part that moves.
- **Frame.** Two rails and a front board; the keys sit in guide slots so they cannot twist.
- **Templates.** Draw the key outlines once (straight or radiating), then cut them repeatedly. A
  CNC router cuts identical keys and the guide slots in an afternoon; a laser cutter makes the
  drilling templates. A maker space or a woodworking club usually has both, and people who have
  built one before.
- **MakerCraft.** Our maker bench, MakerCraft, checks G-code against the machine's envelope, depth
  and feed limits before it runs on a CNC or a 3D printer, which is what you want before cutting
  32 keys from good oak. A pedalboard project there (key outlines for both layouts, the frame,
  printable switch and magnet mounts) is planned and not done yet.

### The electrical part

- **One switch per key.** Reed switches with a small magnet on the key are quiet and do not wear;
  Hall-effect sensors do the same job with no moving contact at all; microswitches are cheapest
  but click.
- **Scanning.** 32 keys need 32 inputs. Shift registers (74HC165 or CD4021) read them all over
  three wires, so any small board will do.
- **USB MIDI.** A board that appears as a USB MIDI device needs no driver: an Arduino Leonardo or
  Micro, a Teensy, or an RP2040 board. The sketch reads the switches, debounces them and sends
  note on and note off on channel 4, lowest key = MIDI note 36.
- **Extras on the same board.** A potentiometer on a swell shoe and a few toe studs fit on the same
  microcontroller. Send the swell as controller 11 and OrganCraft follows it today; toe studs wait
  for MIDI learn (section 5).

Open designs to learn from: Arduino pedalboard sketches for 30 and 32 keys with reed switches,
Hall sensors or infrared sensors are published on GitHub, Hackaday and Arduino Project Hub. Check
each one's licence before copying code into your own build.

## 5. Swell pedals, pistons and the rest of the console

| Console part | What it does on an organ | In OrganCraft today |
|---|---|---|
| Swell (expression) pedal | opens and closes the shutters of a swell box | works: an expression pedal sending controller 11 (expression) or 7 (volume), on any channel, moves the swell. Every swell box of the organ moves together; one pedal per box is planned. The Swell slider on the Console does the same with the mouse |
| Crescendo pedal | draws stops progressively | planned |
| Toe studs and thumb pistons | recall combinations of stops | presets on the Registration menu and the command bus; MIDI pistons planned |
| Drawstops or stop tabs | draw and retire stops | the drawknobs on screen; MIDI stop control planned |

Until those land, a second screen (or a touch screen) beside the music desk with the Console page
on it is the practical way to draw stops while you play. An assistant can also draw stops for you
when you ask it, and anything that changes the organ asks first.

## 6. The bench, the room and the sound

- **Bench height** so that your feet rest on the pedals without pressing them, and your thighs are
  roughly level. The bench centre lines up with middle D of the pedalboard.
- **Headphones** for practice, open-backed if you can: a recorded organ carries its church's
  reverberation, and closed headphones make it feel small.
- **Speakers** for the full effect: a subwoofer is what makes the 16-foot pedal stops felt rather
  than just heard.
- **Connections.** Wired USB is reliable. Bluetooth MIDI adds delay you will feel in fast passages.
  Unpowered USB hubs can drop a keyboard when a second one is plugged in; use a powered hub.

## 7. What OrganCraft does with MIDI today, and what is planned

Today (implemented):

- Every MIDI input opens at start; the MIDI page shows them with activity lights and the channel
  plan.
- Channels 1 to 3 play the manuals in the organ's order, channel 4 the pedal; a note for which
  the organ has no pipe stays silent. Couplers act on MIDI notes as on mouse clicks.
- Velocity is ignored.
- Controller 11 (expression) or 7 (volume), on any channel, moves every swell box at once.
- Inputs are opened when OrganCraft starts. A keyboard plugged in or out later is picked up
  within a few seconds while the window is open (not yet tried with real hardware).
- Each input can have its own channel routes (MIDI page), so a keyboard that only sends on
  channel 1 can still be the second manual. A monitor shows what every message does.

Planned:

- MIDI learn for any control: point at a drawknob or a swell, move a pedal or press a stud.
- One expression pedal per swell box, a crescendo pedal, program change and pistons to presets.

If your hardware does something OrganCraft does not understand, open an issue with the device name
and what the MIDI page shows when you play it.

---

Sources for the prices and examples above: Thomann and Sweetwater product pages, Kraft Music,
Scan, the Modartt and Contrebombarde forums, Hackaday and Arduino Project Hub (all December 2026).
