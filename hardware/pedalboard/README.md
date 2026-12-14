# DIY MIDI pedalboard for OrganCraft

A 30-note (or 32-note) organ pedalboard you can build in a maker space: hardwood keys on a steel
pivot rod, one silent Hall switch per key, a Raspberry Pi Pico that appears as a USB MIDI device,
and an optional swell shoe and toe studs. It plays OrganCraft's pedal on MIDI channel 4 with no
setup.

![Plan view](drawings/sheet1_30.png)

**Status: a design, not yet a built and tested instrument.** The drawings, the 3D-printable parts
and the firmware are generated and checked by software (every STL is a closed solid, the screw
holes and openings are verified, the firmware compiles for the RP2040 and passes clippy). No key
has been pressed yet. Build one key first, as `ELECTRONICS.md` section 7 describes, and please
report what you change.

## What is here

| Path | What |
|---|---|
| `drawings/pedalboard_30.pdf` | three A3 sheets: plan, side sections of a natural and a sharp, wooden parts and drilling |
| `drawings/sheet1_30.png` ... `sheet3_30.png` | the same sheets as pictures |
| `drawings/cut_list_30.csv` | every wooden, steel, printed and bought part with sizes and quantities |
| `drawings/base_layout_30.dxf` | the base board with every sensor, spring and guide position, for a CNC or a paper template |
| `drawings/sharp_block.dxf` | the profile of a sharp block, for a CNC router or a band saw template |
| `drawings/printed_parts.png` | pictures of the printed parts |
| `stl/` | 11 printed parts (below) |
| `cad/pedalboard.py` | the generator: every dimension is a number at the top; change one and run it again |
| `ELECTRONICS.md` | Hall switches, shift registers, wiring, magnets, firmware, build order |
| `firmware/` | Rust (Embassy) USB MIDI firmware for the Pico |
| `pack.toml`, `build.toml`, `assemblies/` | the build manifest: the parts of the cut list and of `ELECTRONICS.md` grouped into six assemblies (frame, keys, pivot, sensing, controller, firmware), each part with quantity, process and source file. [MakerCraft](https://github.com/sandraschi/makercraft) reads it: `makercraft-mcp build show --dir hardware`. It adds the grouping and moves no file; the cut list stays the reference for sizes. |

## The design in short

- **Keys**: 640 mm hardwood strips, 24 mm (naturals) and 22 mm (sharps) wide, 40 mm high, on a
  60 mm natural pitch. Sharps carry a 140 x 50 mm raised block near the far end. The base is
  1134 x 780 mm for 30 notes, 1194 x 780 mm for 32.
- **Pivot**: an 8 mm steel rod through all keys at the bench end, held by the two side cheeks and
  three printed supports, with printed spacer tubes between the keys.
- **Return and stops**: a compression spring under each key 100 mm from the tip; the tip comes up
  against a felted stop rail and goes down 15 mm onto the felted top of a printed guide block,
  in whose slot a 6 mm guide pin keeps the key from wandering sideways.
- **Sensing**: a 4 x 2 mm magnet under each key, 55 mm from the tip, over a DRV5023AJ Hall switch.
  The key plays about two thirds of the way down, silently, with nothing to wear out.

These are sensible design values, not an organ builder's norm (the German, British and American
pedalboard standards differ from each other). If you practise on a particular organ, measure its
pedalboard and change the numbers in `cad/pedalboard.py`.

## Printed parts

| STL | Qty (30 notes) | What |
|---|---|---|
| `sensor_mount` | 30 | holds the Hall switch lying flat under the magnet |
| `magnet_carrier` | 30 | screwed under each key, magnet in a pocket |
| `spring_seat` | 60 | one on the base, one under the key, for each spring |
| `guide_block` | 30 | down-stop (felt on top) and guide slot under each key tip |
| `spacer_short` | 24 | on the rod between a natural and a sharp |
| `spacer_long` | 2 | on the rod in an E-F or B-C gap |
| `spacer_end` | 2 | on the rod between a cheek and the outer key |
| `rod_support` | 3 | holds the rod in the middle; fills an E-F or B-C gap |
| `controller_case_base`, `controller_case_lid` | 1 each | box for the Pico and the shift-register board |
| `pot_bracket` | 1 | optional, holds the swell potentiometer |

PETG is the better material (springs and screws load these parts for years); PLA works for a
first try. 0.2 mm layers, 3 walls, 30 % infill. The spacers want an 8 mm rod to slide, so check
one on your rod before printing 28.

## Regenerating

```powershell
uv run --with trimesh --with manifold3d --with matplotlib --with ezdxf python hardware\pedalboard\cad\pedalboard.py
uv run --with trimesh --with manifold3d --with matplotlib --with ezdxf python hardware\pedalboard\cad\pedalboard.py --notes 32
```

The first writes the 30-note set over the files here; `--notes 32` writes `pedalboard_32.pdf`,
`sheetN_32.*` and `cut_list_32.csv` beside them (the STLs are the same for both).

## Where to build it in Vienna

Checked on 3 December 2026 from each place's own pages or recent press. Opening hours, prices and
access rules change: ask before you go.

| Place | Address | Useful for this build | Access |
|---|---|---|---|
| **Happylab Wien** | Schönngasse 15-17, 1020 | everything in one place: panel saw (2600 mm cut length), mitre saw, band saw, jointer and thicknesser, a 1300 x 2500 mm CNC portal mill with tool changer, laser cutters up to 1600 x 1000 mm, Prusa printers (XL and MK3S) | membership with machine time paid in coins; the wood workshop needs the safety briefing "ASU Holz" first |
| **WERKSALON Co-Making Space** | Stadlauer Straße 41A, 1220 | supervised open carpentry workshop, from planer to circular saw; furniture-making courses | open workshop hours; a press report gave 14 EUR per hour for a bench, check the current price |
| **DO SOMETHING GREAT Society** | Kalvarienberggasse 12, 1170 | woodworking workshop with carpentry courses (taster evenings, a five-week basics course) | courses; whether members can use the machines on their own was not confirmed, ask |
| **WUK, Werkstatt für Holz und Design** | Währinger Straße 59, 1090 | wood and design workshop in the WUK culture centre | conditions not checked, ask the workshop |
| **Metalab** | Rathausstraße 6, 1010 | hackerspace: electronics benches, a PCB etching set-up, a room for heavier machines; good company for the controller board | membership (listed at 35 EUR a month in 2025); open evenings for visitors |

A sensible split: cut and plane the key strips and the base at Happylab or the Werksalon (straight
hardwood strips are the one thing that needs a good saw and a thicknesser), print the parts on any
printer, and do the electronics at home or at Metalab.

## Licence

The drawings, the STLs, the generator and the firmware are part of OrganCraft: MIT OR Apache-2.0.
