# Other organ apps

OrganCraft stands on a long tradition of virtual organs. Here are the programs most organists
meet, what each is good at, and where OrganCraft differs. Facts were checked on 2026-12-03;
versions move, so follow the links before you buy anything.

## Sample-based church organs

### Hauptwerk

The heavyweight. Hauptwerk plays organs sampled pipe by pipe in their own acoustics, through
MIDI, and is sold by Milan Digital Audio, which bought it in 2008 from its original author,
Martin Dyde, who first released it in 2002. Version 9 came out in November 2024. It runs on
Windows and macOS and drives very large audio set-ups (hundreds of output channels). The finest
commercial sample sets (Sonus Paradisi, Milan Digital Audio's own, Inspired Acoustics and many
more) are made for it, many of them encrypted.

- Good at: the biggest and best commercial sets, mature audio routing, a large community.
- Costs: the program and most sets are paid; sets are licensed per machine.
- OrganCraft: does not decrypt or convert Hauptwerk sets, and never will. It plays the
  GrandOrgue format and aims to make new sets of its own.

### GrandOrgue

The free reference, and the format OrganCraft reads. GrandOrgue began in 2006 as MyOrgan, a free
program compatible with Hauptwerk version 1 sets, and is now developed on GitHub under the
GPL-2.0-or-later licence by a small team that includes the sample-set maker Lars Palo. It is
written in C++ with wxWidgets and runs on Windows, macOS and Linux; release 3.17.3 came out in
August 2026. Hundreds of sets exist for it, many free.

- Good at: free, cross-platform, actively developed, a deep feature set (combinations, switches,
  setters, recording).
- OrganCraft: reads the same ODF and `.orgue` packages but uses none of GrandOrgue's code (its
  licence is GPL; OrganCraft is MIT OR Apache-2.0). OrganCraft adds the assistant, agents over
  MCP, the music library and sheet music; GrandOrgue is ahead on the organ format itself.

### Synchron Organ Player (Vienna Symphonic Library)

A newer commercial player from Vienna, built for VSL's own sampled organs, running standalone
or as a plug-in in a DAW, with microtuning added in early 2026. Aimed more at producers and
composers than at organists with a console at home.

## Modelled organs

### Organteq (Modartt)

From the makers of Pianoteq: no samples at all, but a physical model of flue and reed pipes, the
air in them, the case and the room, computed while you play. Organteq 2 (2023) costs 269 euros,
runs on Windows, macOS and Linux, and has a trial version. Because the sound is computed,
repeated notes vary slightly, as on a real organ, and every pipe can be revoiced. It can be
remote-controlled through a JSON-RPC interface.

- Good at: tiny download (tens of megabytes), live variation, deep voicing.
- OrganCraft: plays recordings of real instruments instead; its own DSP crate holds the first
  steps of a modelled windchest and a tonewheel organ.

### Aeolus

A synthesised (not sampled) pipe organ by Fons Adriaensen, free and open source, born on Linux
and loved there for years; a plug-in version for other systems has been made by Arthur Benilov.
Hundreds of voicing controls per stop let you shape your own instrument.

## Console software and hobbyist organs

### jOrgan

A free, Java-based virtual organ console that runs on Windows, Linux and macOS, even on a
Raspberry Pi. It is a toolkit for building your own instrument (console, combinations, sound
from SoundFonts or other engines) rather than a finished organ, and has a loyal following among
people who convert old consoles.

### eplayOrgan

A free "translating" virtual organ by David Back that plays and converts organ MIDI files for
many instruments: church, theatre and band organs. Handy for its large archives of organ MIDI
files.

## Theatre organs

### Miditzer

Jim Henry's free Windows program that recreates Wurlitzer theatre organs (the Style 216 above
all), with a console drawn on screen and sounds from a SoundFont. It has been around since the
early 2000s and silent-film accompanists have played shows on it. For high-end theatre organs
many players move on to Hauptwerk with commercial sets (Paramount Organ Works and others).

- OrganCraft: theatre organs are planned as first-class instruments (second touch, traps,
  tremulants that throb, the unit-orchestra layout), and the theatre organist persona and skill
  already exist.

## Hammond and tonewheel organs

### setBfree

A free DSP tonewheel organ with a Leslie speaker simulation, for Linux, macOS and Windows,
standalone or as an LV2 plug-in. It grew out of Fredrik Kilander's Beatrix emulator. Many
commercial Hammond clones exist as plug-ins too (Native Instruments' Vintage Organs, GSi VB3 and
others).

- OrganCraft: a tonewheel generator with drawbars and a rotary cabinet exist in part in its DSP
  crate; a full Hammond voice is planned.

## In one table

| Program | Sound | Price | Systems | Code |
|---|---|---|---|---|
| Hauptwerk | samples | paid | Windows, macOS | closed |
| GrandOrgue | samples | free | Windows, macOS, Linux | GPL-2.0-or-later |
| Synchron Organ Player | samples | paid | Windows, macOS | closed |
| Organteq | physical model | paid (trial) | Windows, macOS, Linux | closed |
| Aeolus | synthesis | free | Linux (plug-in port elsewhere) | open |
| jOrgan | console toolkit | free | Windows, macOS, Linux | open |
| eplayOrgan | samples (SoundFont) | free | Windows, macOS, Linux | free |
| Miditzer | SoundFont | free | Windows | free |
| setBfree | tonewheel DSP | free | Linux, macOS, Windows | GPL |
| **OrganCraft** | samples (GrandOrgue format), built-in tonewheel voice; also a CLAP plug-in | free | Windows (tested), macOS and Linux (built in CI) | MIT OR Apache-2.0 |

## Sources

- [Hauptwerk on Wikipedia](https://en.wikipedia.org/wiki/Hauptwerk) and [Hauptwerk 9 announcement](https://hauptwerk.com/?p=442139)
- [GrandOrgue on Wikipedia](https://en.wikipedia.org/wiki/GrandOrgue) and [GrandOrgue releases](https://github.com/GrandOrgue/grandorgue/releases)
- [Synchron Organ Player version history](https://www.vsl.co.at/manuals/changelog/synchron-organ-player)
- [Modartt Organteq](https://www.modartt.com/organteq), [Sound On Sound: Organteq 2](https://www.soundonsound.com/news/modartt-release-organteq-2), [KVR forum: Organteq 2](https://www.kvraudio.com/forum/viewtopic.php?p=8753411)
- [Aeolus manual page](https://manpages.ubuntu.com/manpages/noble/man1/aeolus.1.html), [bonedo: Arthur Benilov Aeolus](https://www.bonedo.de/artikel/arthur-benilov-aeolus-test)
- [jOrgan on Wikipedia](https://www.wikipedia.com/wiki/JOrgan), [jOrgan on SourceForge](https://sourceforge.net/p/jorgan/code)
- [eplayOrgan](https://midimusic.github.io/tech/eplayOrgan.html)
- [Miditzer and silent film](https://silentfilmmusic.com/theatre-organ-silent-film-nyc-3/)
- [setBfree](https://github.com/giuliomoro/setBfree) and [setBfree README](https://sources.debian.org/src/setbfree/0.8.11-1/README.md/)
