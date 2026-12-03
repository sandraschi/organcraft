#!/usr/bin/env python3
"""OrganCraft key clicker: a carriage that presses organ keys one at a time for sampling.

Run:  python clicker.py [--keys 56] [--out DIR]
Needs: trimesh, manifold3d, matplotlib, ezdxf  (pip install trimesh manifold3d matplotlib ezdxf)

A 2020 aluminium beam rests on felt-padded feet on the two key cheeks of a manual. A carriage
runs along it on V-wheels, pulled by a GT2 belt. It carries two plunger modules: one over the
front of the naturals, one further back over the sharps. Each plunger is a scotch yoke driven by
a pancake stepper: at the top and bottom dead centres the key's force runs through the motor
axis, so the driver can switch off and the key stays down (or up) in silence.

Coordinates (mm): x along the manual from the centre of its lowest key, y from the front edge of
the naturals towards the back, z up from the top of a natural key at rest. Design values: measure
the manual you sample and change the numbers at the top.
"""

from __future__ import annotations

import argparse
import csv
import math
from dataclasses import dataclass, field
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
import numpy as np  # noqa: E402
import trimesh  # noqa: E402
from matplotlib.backends.backend_pdf import PdfPages  # noqa: E402

NAMES = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"]
SHARP = {1, 3, 6, 8, 10}


@dataclass
class P:
    keys: int = 56  # C to g''' is 56; 54 (C to f''') and 61 are common too
    low_midi: int = 36
    octave_w: float = 164.0  # width of one octave of naturals (7 keys); measure yours
    key_dip: float = 10.0  # how far a key goes down
    sharp_h: float = 12.0  # sharp top above natural top
    sharp_front_y: float = 48.0  # where the sharps start, from the front edge of the naturals
    natural_press_y: float = 18.0  # where the natural plunger presses
    sharp_press_y: float = 70.0  # where the sharp plunger presses
    rest_gap: float = 6.0  # plunger tip above the key at rest
    tip_preload: float = 3.0  # tip spring compression with the key fully down
    cheek_w: float = 45.0  # key cheek width (x)
    cheek_gap: float = 3.0  # from the outer key edge to the cheek
    beam_y: float = 125.0  # beam centre line, behind the sharps
    module_plate_h: float = 80.0
    pin_clear: float = 2.0
    clearance: float = 0.25
    keys_list: list = field(default_factory=list)

    def __post_init__(self) -> None:
        self.keys_list = []
        nat = 0
        for i in range(self.keys):
            pc = i % 12
            octave = i // 12
            if pc in SHARP:
                x = (nat - 0.5) * self.nat_pitch
            else:
                x = nat * self.nat_pitch
                nat += 1
            name = NAMES[pc] if octave == 0 else NAMES[pc].lower() + "'" * (octave - 1)
            self.keys_list.append({"i": i, "midi": self.low_midi + i, "name": name, "sharp": pc in SHARP, "x": x})
        self.naturals = nat

    @property
    def nat_pitch(self) -> float:
        return self.octave_w / 7

    @property
    def span(self) -> float:
        """Outer edge to outer edge of the naturals."""
        return self.naturals * self.nat_pitch

    @property
    def stroke(self) -> float:
        """Plunger stroke: from rest gap above the key to key bottom plus spring preload."""
        return self.rest_gap + self.key_dip + self.tip_preload

    @property
    def crank_r(self) -> float:
        return self.stroke / 2

    # Module stack-up, all in module coordinates (z = 0 at the bottom of the module plate).
    yoke_len: float = 100.0
    yoke_slot_from_bottom: float = 70.0
    yoke_pin_z: float = 10.0  # M2 retaining pin through the yoke, from its bottom
    yoke_bore: float = 30.0
    tip_foot: float = 6.0
    tip_stem: float = 18.0

    @property
    def tip_travel(self) -> float:
        """How far the tip can slide into the yoke: the preload plus 1.5 mm in reserve."""
        return self.tip_preload + 1.5

    @property
    def tip_slot(self) -> tuple[float, float]:
        """Slot in the tip stem (tip coordinates, z = 0 at the foot's face) for the M2 pin.
        Extended, the slot's top end rests on the pin; pushed in, the foot meets the yoke."""
        pin_r = 1.1
        e_ext = -self.tip_foot - self.tip_travel  # tip origin below the yoke bottom, extended
        top = self.yoke_pin_z + pin_r - e_ext
        bottom = self.yoke_pin_z - pin_r + self.tip_foot - 3.0
        return bottom, top

    @property
    def tip_below_plate_tdc(self) -> float:
        """Extended tip face below the module plate's bottom, crank at top dead centre."""
        yoke_bottom = self.module_plate_h / 2 + self.crank_r - self.yoke_slot_from_bottom
        return -(yoke_bottom - self.tip_foot - self.tip_travel)

    def plate_bottom_z(self, key_top: float) -> float:
        return key_top + self.rest_gap + self.tip_below_plate_tdc

    @property
    def arm_underside_z(self) -> float:
        """The sharp module hangs directly from the arm; the natural one on a spacer."""
        return self.plate_bottom_z(self.sharp_h) + self.module_plate_h + 5.0

    @property
    def beam_z(self) -> float:
        """Beam centre: the arm sits on top of the carriage plate (27 mm above the beam centre)."""
        return self.arm_underside_z - 27.0

    @property
    def beam_len(self) -> float:
        """Beam reaches over both cheeks with 20 mm to spare at each end."""
        return self.span + 2 * (self.cheek_gap + self.cheek_w) + 40

    @property
    def travel(self) -> float:
        """Carriage travel: lowest to highest key centre."""
        return self.keys_list[-1]["x"] - self.keys_list[0]["x"]


# ---------------------------------------------------------------------------------------------
# Mesh helpers
# ---------------------------------------------------------------------------------------------


def box(x, y, z, at=(0, 0, 0)):
    m = trimesh.creation.box(extents=(x, y, z))
    m.apply_translation((at[0] + x / 2, at[1] + y / 2, at[2] + z / 2))
    return m


def cyl(d, h, at=(0, 0, 0), axis="z", sections=64):
    m = trimesh.creation.cylinder(radius=d / 2, height=h, sections=sections)
    m.apply_translation((0, 0, h / 2))
    if axis == "x":
        m.apply_transform(trimesh.transformations.rotation_matrix(math.pi / 2, (0, 1, 0)))
    elif axis == "y":
        m.apply_transform(trimesh.transformations.rotation_matrix(-math.pi / 2, (1, 0, 0)))
    m.apply_translation(at)
    return m


def hexagon(af, h, at=(0, 0, 0), axis="z"):
    """Hexagonal prism (nut trap) with `af` across flats."""
    m = trimesh.creation.cylinder(radius=af / math.sqrt(3), height=h, sections=6)
    m.apply_translation((0, 0, h / 2))
    if axis == "y":
        m.apply_transform(trimesh.transformations.rotation_matrix(-math.pi / 2, (1, 0, 0)))
    m.apply_translation(at)
    return m


def union(*ms):
    return trimesh.boolean.union(list(ms), engine="manifold")


def diff(a, *bs):
    return trimesh.boolean.difference([a, *bs], engine="manifold")


def nema17_face(cx, cz, y0, t, centre_d=22.4):
    """Holes for a NEMA 17 face (31 mm square, M3) in a plate lying in the x-z plane."""
    holes = [cyl(centre_d, t + 2, (cx, y0 - 1, cz), axis="y")]
    for dx in (-15.5, 15.5):
        for dz in (-15.5, 15.5):
            holes.append(cyl(3.4, t + 2, (cx + dx, y0 - 1, cz + dz), axis="y"))
    return holes


# ---------------------------------------------------------------------------------------------
# Printed parts
# ---------------------------------------------------------------------------------------------


def foot(p: P):
    """Rests on a key cheek. Felt underneath, a felt-lined lip down the outside of the cheek keeps
    the rig from drifting sideways. An M8 screw from the beam bracket sets the height. Print one
    as is and one mirrored."""
    w, d, t = 44.0, 70.0, 8.0
    base = box(w, d, t, (-w / 2, -d / 2, 0))
    lip = box(6.0, d, 22.0, (w / 2 - 6.0, -d / 2, -22.0 + 0.01))  # outer side, x > 0
    boss = cyl(20, 14, (0, 0, t - 0.01))
    part = union(base, lip, boss)
    felt = box(w - 8, d - 4, 1.6, (-w / 2 + 1, -d / 2 + 2, -0.01))
    lip_felt = box(1.6, d - 4, 20, (w / 2 - 6.0 - 1.59, -d / 2 + 2, -21.0))
    screw = cyl(8.4, 40, (0, 0, -5))
    nut = hexagon(13.4, 6.8, (0, 0, t + 14 - 6.8 + 0.01))
    return diff(part, felt, lip_felt, screw, nut)


def beam_end(p: P):
    """Bolted to a beam end (M5 into the tapped centre bore of the 2020 profile); a shelf with a
    captive M8 nut carries the height-adjusting screw down to the foot."""
    plate = box(8, 40, 40, (-8, -20, -20))
    shelf = box(30, 40, 10, (-30, -20, -20 - 10 + 0.01))
    part = union(plate, shelf, box(8, 6, 30, (-30, -20, -20)), box(8, 6, 30, (-30, 14, -20)))
    m5 = cyl(5.4, 10, (-9, 0, 0), axis="x")
    m5_head = cyl(9.5, 5, (-14, 0, 0), axis="x")
    m8 = cyl(8.6, 14, (-18, 0, -32))
    nut = hexagon(13.4, 6.8, (-18, 0, -30 - 0.01))
    return diff(part, m5, m5_head, m8, nut)


def motor_mount(p: P):
    """NEMA 17 at the left end of the beam, belt pulley in line with the carriage belt clamp.
    Fixed with two M5 screws and T-nuts in the beam's front slot. Holds the X end-stop switch."""
    t = 6.0
    plate = box(50, t, 60, (-25, 0, -10))
    tab = box(50, 26, t, (-25, -26 + 0.01, -10))  # lies on top of the beam
    part = union(plate, tab)
    holes = nema17_face(0, 21, 0, t)
    slots = [cyl(5.4, 10, (sx, -13, -12), axis="z") for sx in (-15, 15)]
    switch = [cyl(2.2, 10, (sx, -22, -12), axis="z") for sx in (-4.75 + 20, 4.75 + 20)]  # 9.5 mm microswitch holes
    return diff(part, *holes, *slots, *switch)


def idler_mount(p: P):
    """Right end of the beam: an M5 bolt through a GT2 idler (20T, 5 mm bore), slot for tension."""
    t = 6.0
    plate = box(40, t, 50, (-20, 0, -10))
    tab = box(40, 26, t, (-20, -26 + 0.01, -10))
    part = union(plate, tab)
    slot = union(cyl(5.4, t + 2, (-6, -1, 21), axis="y"), cyl(5.4, t + 2, (6, -1, 21), axis="y"), box(12, t + 2, 5.4, (-6, -1, 18.3)))
    holes = [cyl(5.4, 10, (sx, -13, -12), axis="z") for sx in (-12, 12)]
    return diff(part, slot, *holes)


def carriage(p: P):
    """Vertical plate on the beam's front face with four V-wheels (M5 upper holes, 7.2 mm lower
    holes for eccentric spacers), two belt clamps, and an arm that carries both plunger modules."""
    w, h, t = 90.0, 70.0, 6.0
    plate = box(w, t, h, (-w / 2, 0, -h / 2))
    rows = 39.0  # wheel centre distance for mini V-wheels on 2020; eccentric spacers take up slack
    holes = []
    for sx in (-30, 30):
        holes.append(cyl(5.3, t + 2, (sx, -1, rows / 2), axis="y"))
        holes.append(cyl(7.2, t + 2, (sx, -1, -rows / 2), axis="y"))
    # Belt clamps: two blocks with a 6.5 mm belt slot, closed by an M3 screw.
    clamps = []
    cuts = []
    for sx in (-38, 38):
        clamps.append(box(14, 14, 12, (sx - 7, t - 0.01, 24)))
        cuts.append(box(14 + 2, 2.0, 6.5, (sx - 8, t + 5, 26.5)))
        cuts.append(cyl(3.2, 20, (sx, t - 1, 30), axis="y"))
    # Arm: from the top of the plate forward (towards -y) over both plunger positions.
    arm_len = p.beam_y - p.natural_press_y + 30
    arm = box(40, arm_len, 8, (-20, t - arm_len, h / 2 - 8))
    arm_holes = []
    for y in (p.natural_press_y, p.sharp_press_y):
        ya = y - p.beam_y + t  # nominal, in carriage coordinates; the slots give +-8 mm
        for dx in (-12, 12):
            arm_holes.append(cyl(3.4, 12, (dx, ya - 8, h / 2 - 10)))
            arm_holes.append(cyl(3.4, 12, (dx, ya + 8, h / 2 - 10)))
            arm_holes.append(box(3.4, 16, 12, (dx - 1.7, ya - 8, h / 2 - 10)))
    part = union(plate, *clamps, arm)
    return diff(part, *holes, *cuts, *arm_holes)


def module_plate(p: P):
    """Plunger module body: the stepper face, two guides for the yoke, a pocket for the index
    Hall switch above the crank, and a top flange with two M3 holes that hangs from the arm."""
    t = 5.0
    H = p.module_plate_h
    plate = box(42, t, H, (-21, 0, 0))
    motor_cz = H / 2
    guides = []
    cuts = []
    for gz in (0.0, H - 12):
        guides.append(box(24, 20, 12, (-12, -20 + 0.01, gz)))
        cuts.append(box(10.6, 10.6, 14, (-5.3, -16.3, gz - 1)))
    flange = box(42, 30, 5, (-21, -25 + 0.01, H - 0.01))
    # Index switch block above the crank rim: TO-92 lying flat, branded face down, 1.5 mm air gap
    # to the rim, where the magnet passes at top dead centre. Legs leave through a channel.
    rim = 16.0
    hall = box(14, 10.02, 6, (-7, -10, motor_cz + rim + 1.5))
    part = union(plate, *guides, flange, hall)
    cuts += nema17_face(0, motor_cz, 0, t)
    cuts += [cyl(3.4, 10, (dx, -12, H - 2)) for dx in (-12, 12)]
    cuts.append(box(4.6, 5.0, 1.8, (-2.3, -6.5, motor_cz + rim + 1.5 - 0.01)))
    cuts.append(box(4.6, 1.6, 8, (-2.3, -6.5, motor_cz + rim + 1.5)))
    return diff(part, *cuts)


def module_spacer(p: P):
    """Hangs the natural module lower than the sharp one by the sharp height."""
    return diff(box(42, 30, p.sharp_h, (-21, -25, 0)), *[cyl(3.4, p.sharp_h + 2, (dx, -12, -1)) for dx in (-12, 12)])


def crank_disc(p: P):
    """Crank on the motor shaft (5 mm D-shaft, M3 grub screw), M3 crank pin at crank_r, a 4 x 2 mm
    index magnet in the rim above the pin (top dead centre)."""
    d, t = 32.0, 6.0
    disc = cyl(d, t, (0, 0, 0))
    hub = cyl(12, 8, (0, 0, t - 0.01))
    part = union(disc, hub)
    shaft = diff(cyl(5.2, 30, (0, 0, -1)), box(10, 10, 30, (-5, 2.0, -1)))
    grub = cyl(2.8, 10, (0, 0, t + 4), axis="y")
    pin = cyl(2.8, 20, (0, p.crank_r, -1))  # tapped M3 by the screw itself
    magnet = cyl(4.3, 3.0, (0, d / 2 - 2.6, t / 2), axis="y")
    return diff(part, shaft, grub, pin, magnet)


def yoke(p: P):
    """Scotch yoke: a 10 mm square bar sliding in the guides, a horizontal slot for the crank pin,
    and a bore at the bottom for the spring-loaded felt tip."""
    L = p.yoke_len
    bar = box(10, 10, L, (-5, -5, 0))
    slot_w = 3.4 + p.pin_clear
    slot = box(2 * p.crank_r + 6, 12, slot_w, (-(p.crank_r + 3), -6, p.yoke_slot_from_bottom - slot_w / 2))
    bore = cyl(6.3, p.yoke_bore + 1, (0, 0, -1))
    cross = cyl(2.2, 12, (0, -6, p.yoke_pin_z), axis="y")
    return diff(bar, slot, bore, cross)


def tip(p: P):
    """Felt-faced foot on a 6 mm stem with a slot for the M2 retaining pin; a 5 mm compression
    spring sits in the yoke bore above the stem."""
    foot_ = cyl(14, p.tip_foot, (0, 0, 0))
    stem = cyl(5.9, p.tip_stem, (0, 0, p.tip_foot - 0.01))
    part = union(foot_, stem)
    lo, hi = p.tip_slot
    slot = box(2.6, 8, hi - lo, (-1.3, -4, lo))
    felt = cyl(12, 1.6, (0, 0, -0.01))
    return diff(part, slot, felt)


def electronics_case():
    """Box for a Pico, three TMC2209 driver boards on a 70 x 50 mm perfboard, a DC jack and the
    cable glands for three motors, the end-stop and two index switches."""
    ix, iy, iz, w = 120.0, 80.0, 38.0, 2.4
    outer = box(ix + 2 * w, iy + 2 * w, iz + w, (-w, -w, -w))
    inner = box(ix, iy, iz + 1, (0, 0, 0))
    usb = box(w + 2, 14, 9, (-w - 1, 14, 4))
    dc = cyl(8.2, w + 2, (ix - 1, 60, 16), axis="x")
    glands = [cyl(12.6, w + 2, (gx, iy - 1, 20), axis="y") for gx in (25, 50, 75, 100)]
    vents = [box(3, w + 2, 20, (vx, -w - 1, 10)) for vx in range(30, 110, 8)]
    stand = [diff(cyl(6, 5, (sx, sy, 0)), cyl(2.5, 6, (sx, sy, 0))) for sx, sy in ((8, 8), (8, 72), (112, 8), (112, 72))]
    base = union(diff(outer, inner, usb, dc, *glands, *vents), *stand)
    lid = diff(
        union(box(ix + 2 * w, iy + 2 * w, w, (-w, -w, 0)), diff(box(ix - 0.6, iy - 0.6, 3, (0.3, 0.3, -3)), box(ix - 4.6, iy - 4.6, 4, (2.3, 2.3, -3.5)))),
        *[cyl(3.4, 10, (sx, sy, -5)) for sx, sy in ((8, 8), (8, 72), (112, 8), (112, 72))],
    )
    return base, lid


# ---------------------------------------------------------------------------------------------
# Drawings
# ---------------------------------------------------------------------------------------------

INK, WOOD, IVORY, EBONY = "#111111", "#d9c7a3", "#f3ead8", "#2b2118"
ALU, PRINT, DIM, STEEL = "#b0b7bf", "#7fb3d5", "#b03a2e", "#9aa0a6"


def dim_h(ax, x1, x2, y, text, size=7):
    ax.annotate("", (x1, y), (x2, y), arrowprops=dict(arrowstyle="<->", color=DIM, lw=0.6))
    ax.text((x1 + x2) / 2, y + 2, text, ha="center", va="bottom", color=DIM, fontsize=size)


def dim_v(ax, x, y1, y2, text, size=7, side="right"):
    ax.annotate("", (x, y1), (x, y2), arrowprops=dict(arrowstyle="<->", color=DIM, lw=0.6))
    ax.text(x + (3 if side == "right" else -3), (y1 + y2) / 2, text, ha="left" if side == "right" else "right",
            va="center", color=DIM, fontsize=size)


def title_block(fig, title, p: P, sheet):
    fig.text(0.01, 0.985, f"OrganCraft key clicker: {title}", fontsize=12, weight="bold", va="top")
    fig.text(0.01, 0.955, f"{p.keys} keys from MIDI {p.low_midi}, octave {p.octave_w:g} mm, key dip {p.key_dip:g} mm, "
             f"plunger stroke {p.stroke:g} mm. All dimensions in mm. Design values: measure the manual you sample.",
             fontsize=7.5, va="top")
    fig.text(0.99, 0.01, f"Sheet {sheet}  |  generated by hardware/clicker/cad/clicker.py  |  MIT OR Apache-2.0",
             fontsize=6.5, ha="right", color="#555555")


def sheet_front(p: P):
    fig, ax = plt.subplots(figsize=(16.54, 11.69))
    title_block(fig, "front view over a manual", p, "1 of 3: front")
    x0 = -p.nat_pitch / 2  # left edge of the lowest natural
    # keys (front view: naturals as a strip, sharps above)
    for k in p.keys_list:
        if k["sharp"]:
            ax.add_patch(plt.Rectangle((k["x"] - 5.5, 0), 11, p.sharp_h, fc=EBONY, ec=INK, lw=0.3))
        else:
            ax.add_patch(plt.Rectangle((k["x"] - p.nat_pitch / 2, -18), p.nat_pitch, 18, fc=IVORY, ec=INK, lw=0.3))
    for side in (-1, 1):
        cx = (x0 - p.cheek_gap - p.cheek_w) if side < 0 else (x0 + p.span + p.cheek_gap)
        ax.add_patch(plt.Rectangle((cx, -60), p.cheek_w, 75, fc=WOOD, ec=INK, lw=0.6))
        # foot on the cheek, lip outside
        fx = cx + p.cheek_w / 2
        lip_x = cx - 6 if side < 0 else cx + p.cheek_w
        ax.add_patch(plt.Rectangle((fx - 22, 15), 44, 8, fc=PRINT, ec=INK, lw=0.5))
        ax.add_patch(plt.Rectangle((lip_x, -7), 6, 22, fc=PRINT, ec=INK, lw=0.5))
        ax.add_patch(plt.Rectangle((fx - 10, 23), 20, 14, fc=PRINT, ec=INK, lw=0.5))
        ax.plot([fx, fx], [37, p.beam_z - 25], color=STEEL, lw=2.5)
        ax.add_patch(plt.Rectangle((fx - 15, p.beam_z - 30), 30, 10, fc=PRINT, ec=INK, lw=0.5))
    bx0 = x0 + p.span / 2 - p.beam_len / 2
    ax.add_patch(plt.Rectangle((bx0, p.beam_z - 10), p.beam_len, 20, fc=ALU, ec=INK, lw=0.7))
    ax.text(bx0 + 150, p.beam_z - 3, f"2020 beam, {p.beam_len:.0f} long", ha="center", fontsize=7)
    # motor and idler
    ax.add_patch(plt.Rectangle((bx0 - 42, p.beam_z - 21), 42, 42, fc="#555555", ec=INK, lw=0.5))
    ax.text(bx0 - 21, p.beam_z + 25, "X motor\n+ end-stop", ha="center", fontsize=6)
    ax.add_patch(plt.Circle((bx0 + p.beam_len + 10, p.beam_z), 7, fc=STEEL, ec=INK, lw=0.5))
    ax.text(bx0 + p.beam_len + 10, p.beam_z + 12, "idler", ha="center", fontsize=6)
    # carriage over a key (middle C region)
    kc = p.keys_list[min(24, p.keys - 1)]
    cx = kc["x"]
    ax.add_patch(plt.Rectangle((cx - 45, p.beam_z - 35), 90, 70, fc=PRINT, ec=INK, lw=0.6, alpha=0.8))
    pb = p.plate_bottom_z(0)
    ax.add_patch(plt.Rectangle((cx - 21, pb), 42, p.module_plate_h, fc=PRINT, ec=INK, lw=0.5, alpha=0.6))
    ax.add_patch(plt.Circle((cx, pb + p.module_plate_h / 2), 16, fc="none", ec=INK, lw=0.6))
    ax.add_patch(plt.Rectangle((cx - 5, p.rest_gap + p.tip_foot + p.tip_travel), 10, pb - p.rest_gap - p.tip_foot - p.tip_travel, fc=PRINT, ec=INK, lw=0.6))
    ax.add_patch(plt.Rectangle((cx - 7, p.rest_gap), 14, p.tip_foot, fc=STEEL, ec=INK, lw=0.5))
    ax.text(cx, p.beam_z + 38, f"carriage over {kc['name']}", fontsize=7, ha="center")
    ax.annotate("", (bx0 + 60, p.beam_z + 55), (bx0 + p.beam_len - 60, p.beam_z + 55),
                arrowprops=dict(arrowstyle="<->", color=INK, lw=0.6))
    ax.text(bx0 + p.beam_len / 2, p.beam_z + 59, f"carriage travel {p.travel:.0f} (lowest to highest key centre)",
            ha="center", fontsize=7)
    dim_h(ax, x0, x0 + p.span, -40, f"manual {p.span:.0f} ({p.naturals} naturals x {p.nat_pitch:.2f})")
    dim_h(ax, bx0, bx0 + p.beam_len, p.beam_z + 70, f"beam {p.beam_len:.0f}")
    dim_v(ax, bx0 + p.beam_len + 40, 0, p.beam_z, f"beam centre {p.beam_z:g} above the naturals")
    ax.text(x0 + p.span / 2, -80, "Nothing is screwed, glued or taped to the console: the rig rests on felt, "
            "and a felt-lined lip outside each cheek keeps it from drifting.", ha="center", fontsize=8)
    for k in p.keys_list[::12]:
        ax.text(k["x"], -28, f"{k['name']} ({k['midi']})", ha="center", fontsize=6)
    ax.set_xlim(bx0 - 80, bx0 + p.beam_len + 160)
    ax.set_ylim(-100, p.beam_z + 100)
    ax.set_aspect("equal")
    ax.axis("off")
    fig.subplots_adjust(left=0.01, right=0.99, top=0.92, bottom=0.04)
    return fig


def sheet_side(p: P):
    fig, ax = plt.subplots(figsize=(16.54, 11.69))
    title_block(fig, "side view: where the plungers press", p, "2 of 3: side")
    # natural key (profile) and sharp
    ax.add_patch(plt.Rectangle((0, -18), 160, 18, fc=IVORY, ec=INK, lw=0.7))
    ax.add_patch(plt.Rectangle((p.sharp_front_y, 0), 160 - p.sharp_front_y, p.sharp_h, fc=EBONY, ec=INK, lw=0.7))
    ax.text(5, -10, "natural", fontsize=7)
    ax.text(p.sharp_front_y + 60, 4, "sharp", fontsize=7, color="white")
    # fallboard / upper manual overhang hint
    ax.add_patch(plt.Rectangle((150, 0), 40, 60, fc=WOOD, ec=INK, lw=0.5, alpha=0.6))
    ax.text(170, 64, "fallboard", ha="center", fontsize=6)
    # beam
    ax.add_patch(plt.Rectangle((p.beam_y - 10, p.beam_z - 10), 20, 20, fc=ALU, ec=INK, lw=0.7))
    ax.text(p.beam_y + 14, p.beam_z, "beam", fontsize=7, va="center")
    # carriage arm
    ax.add_patch(plt.Rectangle((p.natural_press_y - 25, p.arm_underside_z), p.beam_y - p.natural_press_y + 15, 8, fc=PRINT, ec=INK, lw=0.5))
    ax.text(p.natural_press_y + 40, p.arm_underside_z + 12, "carriage arm (slotted: +-8 mm in y)", fontsize=6.5)
    # carriage plate on the beam's front face, arm on top of it
    ax.add_patch(plt.Rectangle((p.beam_y - 10 - 16, p.beam_z - 35), 6, 70, fc=PRINT, ec=INK, lw=0.5))
    for y, ztop, label, spacer in ((p.natural_press_y, 0.0, "natural module", True), (p.sharp_press_y, p.sharp_h, "sharp module", False)):
        pb = p.plate_bottom_z(ztop)
        ax.add_patch(plt.Rectangle((y - 19, pb), 30, p.module_plate_h, fc=PRINT, ec=INK, lw=0.5, alpha=0.6))
        ax.add_patch(plt.Rectangle((y - 19, pb + p.module_plate_h), 30, 5, fc=PRINT, ec=INK, lw=0.5))
        if spacer:
            ax.add_patch(plt.Rectangle((y - 19, pb + p.module_plate_h + 5), 30, p.sharp_h, fc="#cfe3f1", ec=INK, lw=0.5))
        ax.add_patch(plt.Circle((y + 3, pb + p.module_plate_h / 2), 16, fc="none", ec=INK, lw=0.5))
        yb = ztop + p.rest_gap + p.tip_foot + p.tip_travel
        ax.add_patch(plt.Rectangle((y - 5, yb), 10, pb + 12 - yb, fc="#5d8fb8", ec=INK, lw=0.6))
        ax.add_patch(plt.Rectangle((y - 7, ztop + p.rest_gap), 14, p.tip_foot, fc=STEEL, ec=INK, lw=0.4))
        ax.plot([y - 9, y + 9], [ztop - p.key_dip] * 2, color=DIM, lw=0.8, ls=":")
        ax.text(y - 4, pb + p.module_plate_h / 2 + 22, label, fontsize=6.5, ha="center")
        dim_v(ax, y + 14, ztop, ztop + p.rest_gap, f"{p.rest_gap:g}", size=6)
    dim_h(ax, 0, p.natural_press_y, -30, f"{p.natural_press_y:g}")
    dim_h(ax, 0, p.sharp_press_y, -44, f"{p.sharp_press_y:g}")
    dim_h(ax, 0, p.sharp_front_y, -58, f"sharps start {p.sharp_front_y:g}")
    dim_h(ax, 0, p.beam_y, -72, f"beam {p.beam_y:g}")
    dim_v(ax, -15, 0, p.beam_z, f"{p.beam_z:g}", side="left")
    ax.text(0, -100, f"Stroke {p.stroke:g} = rest gap {p.rest_gap:g} + key dip {p.key_dip:g} + tip spring preload "
            f"{p.tip_preload:g}; crank radius {p.crank_r:g}. The sharp module hangs {p.sharp_h:g} higher than the natural one.\n"
            "Needs about 150 mm of free height above the keys: fine on a top manual or a single manual; under an "
            "overhanging upper manual use a coupler or the robot arm.", fontsize=7.5, va="top")
    ax.set_xlim(-60, 220)
    ax.set_ylim(-130, p.arm_underside_z + 40)
    ax.set_aspect("equal")
    ax.axis("off")
    fig.subplots_adjust(left=0.02, right=0.98, top=0.92, bottom=0.03)
    return fig


def sheet_module(p: P):
    fig, ax = plt.subplots(figsize=(16.54, 11.69))
    title_block(fig, "plunger module (scotch yoke)", p, "3 of 3: module")
    H = p.module_plate_h
    cz = H / 2
    # front view of the module
    ax.add_patch(plt.Rectangle((-21, 0), 42, H, fc=PRINT, ec=INK, lw=0.7, alpha=0.5))
    for gz in (0, H - 12):
        ax.add_patch(plt.Rectangle((-12, gz), 24, 12, fc=PRINT, ec=INK, lw=0.6))
    for i, (ang, name) in enumerate(((90, "top dead centre: key up"), (-90, "bottom dead centre: key down"))):
        ox = i * 140
        if i:
            ax.add_patch(plt.Rectangle((ox - 21, 0), 42, H, fc=PRINT, ec=INK, lw=0.7, alpha=0.5))
            for gz in (0, H - 12):
                ax.add_patch(plt.Rectangle((ox - 12, gz), 24, 12, fc=PRINT, ec=INK, lw=0.6))
        ax.add_patch(plt.Circle((ox, cz), 16, fc="#e0e0e0", ec=INK, lw=0.6))
        px, pz = ox + p.crank_r * math.cos(math.radians(ang)), cz + p.crank_r * math.sin(math.radians(ang))
        ax.add_patch(plt.Circle((px, pz), 1.7, fc=STEEL, ec=INK, lw=0.4))
        # yoke: slot centre at the pin height
        ybot = pz - p.yoke_slot_from_bottom
        ax.add_patch(plt.Rectangle((ox - 5, ybot), 10, p.yoke_len, fc="none", ec=INK, lw=0.8))
        ax.add_patch(plt.Rectangle((ox - p.crank_r - 3, pz - 2.7), 2 * p.crank_r + 6, 5.4, fc="white", ec=INK, lw=0.5))
        tip_e = -p.tip_foot - (p.tip_travel if i == 0 else p.tip_travel - p.tip_preload)
        ax.add_patch(plt.Rectangle((ox - 7, ybot + tip_e), 14, p.tip_foot, fc=STEEL, ec=INK, lw=0.4))
        ax.add_patch(plt.Rectangle((ox - 3, ybot + tip_e + p.tip_foot), 6, p.tip_stem, fc="none", ec=STEEL, lw=0.6, ls="--"))
        ax.add_patch(plt.Rectangle((ox - 2, cz + 16.5), 4, 1.6, fc="black"))
        ax.text(ox, -75, name, ha="center", fontsize=7)
    dim_v(ax, 30, cz - p.crank_r, cz + p.crank_r, f"stroke {p.stroke:g}")
    ax.text(-21, H + 30, "Left: the pin is straight above the shaft, the key is up. Right: straight below, the key is down. "
            "In both, the force of the key\npasses through the motor shaft, so the motor needs no current to hold: "
            "the driver is switched off and the module is silent.\n"
            f"Tip: {p.tip_foot:g} mm felt foot on a {p.tip_stem:g} mm stem, slides {p.tip_travel:g} mm against a 5 mm spring in the "
            f"yoke's {p.yoke_bore:g} mm bore; M2 pin {p.yoke_pin_z:g} mm up the yoke runs in the stem slot "
            f"{p.tip_slot[0]:.1f} to {p.tip_slot[1]:.1f} mm.", fontsize=8)
    ax.text(200, cz, "Parts: module_plate, crank_disc, yoke, tip (STL);\nmodule_spacer under the natural module only.\nBought: pancake NEMA 17 (about 20 mm long),\n"
            "M3 x 12 crank pin with a 3 mm sleeve,\nM2 retaining pin, 5 mm compression spring,\n"
            "DRV5023AJ index switch, 4 x 2 mm magnet.", fontsize=8, va="center")
    ax.set_xlim(-60, 360)
    ax.set_ylim(-90, H + 60)
    ax.set_aspect("equal")
    ax.axis("off")
    fig.subplots_adjust(left=0.02, right=0.98, top=0.92, bottom=0.03)
    return fig


def render_parts(parts: dict, path: Path) -> None:
    from mpl_toolkits.mplot3d.art3d import Poly3DCollection

    names = sorted(parts)
    cols = 4
    rows = math.ceil(len(names) / cols)
    fig = plt.figure(figsize=(16, 3.2 * rows))
    light = np.array([0.4, -0.5, 0.77])
    for i, name in enumerate(names):
        m = parts[name]
        ax = fig.add_subplot(rows, cols, i + 1, projection="3d")
        shade = 0.35 + 0.65 * np.clip(m.face_normals @ light, 0, 1)
        ax.add_collection3d(Poly3DCollection(m.vertices[m.faces], facecolors=np.c_[0.45 * shade, 0.65 * shade, 0.85 * shade], edgecolor="none"))
        lo, hi = m.bounds
        c, r = (lo + hi) / 2, (hi - lo).max() / 2
        ax.set_xlim(c[0] - r, c[0] + r)
        ax.set_ylim(c[1] - r, c[1] + r)
        ax.set_zlim(c[2] - r, c[2] + r)
        ax.view_init(28, -55)
        ax.set_axis_off()
        e = m.extents
        ax.set_title(f"{name}\n{e[0]:.0f} x {e[1]:.0f} x {e[2]:.0f} mm", fontsize=8)
    fig.tight_layout()
    fig.savefig(path, dpi=90)
    plt.close(fig)


def bom(p: P):
    return [
        ("printed", "foot.stl", 2, "print one mirrored", "felt under it and inside the lip"),
        ("printed", "beam_end.stl", 2, "", "M5 into the beam's centre bore"),
        ("printed", "motor_mount.stl", 1, "", "X motor and end-stop, left end"),
        ("printed", "idler_mount.stl", 1, "", "right end"),
        ("printed", "carriage.stl", 1, "", "PETG"),
        ("printed", "module_plate.stl", 2, "", "natural and sharp module"),
        ("printed", "module_spacer.stl", 1, "", "between the arm and the natural module"),
        ("printed", "crank_disc.stl", 2, "", ""),
        ("printed", "yoke.stl", 2, "", "PETG, sand the faces smooth"),
        ("printed", "tip.stl", 2, "", "felt on the foot"),
        ("printed", "case_base.stl / case_lid.stl", 1, "", "electronics"),
        ("buy", "2020 V-slot aluminium profile", 1, f"{p.beam_len:.0f} mm", "ends tapped M5 (most shops do it)"),
        ("buy", "mini V-wheel kit with 2 eccentric spacers", 4, "", "for 2020 profile"),
        ("buy", "NEMA 17 stepper, 40 mm", 1, "", "X axis"),
        ("buy", "NEMA 17 pancake stepper, about 20 mm", 2, "5 mm D-shaft", "plungers"),
        ("buy", "GT2 pulley 20T 5 mm bore + GT2 idler 20T", 1, "", ""),
        ("buy", "GT2 belt 6 mm", 1, f"{2 * p.beam_len + 200:.0f} mm", ""),
        ("buy", "M8 threaded rod or screws", 2, "80 mm, with 2 nuts each", "height adjustment"),
        ("buy", "microswitch with lever", 1, "", "X end-stop"),
        ("buy", "DRV5023AJ Hall switch + 4 x 2 mm magnet", 2, "", "crank index"),
        ("buy", "M3 x 12 screw + 3 mm brass sleeve", 2, "", "crank pins"),
        ("buy", "compression spring 5 mm OD, about 15 mm", 2, "", "tip springs: choose by key weight"),
        ("buy", "Raspberry Pi Pico", 1, "", ""),
        ("buy", "TMC2209 driver board (step/dir)", 3, "", "StealthChop, quiet"),
        ("buy", "12 V 2 A power supply, 5.5/2.1 jack", 1, "", ""),
        ("buy", "felt 2 mm, self-adhesive", 1, "", "feet, lips, tips"),
        ("buy", "M5 T-nuts and screws, M3 and M5 screws", 1, "", "assorted"),
    ]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--keys", type=int, default=56)
    ap.add_argument("--octave", type=float, default=164.0)
    ap.add_argument("--out", type=Path, default=Path(__file__).resolve().parent.parent)
    a = ap.parse_args()
    p = P(keys=a.keys, octave_w=a.octave)
    out = a.out
    (out / "stl").mkdir(parents=True, exist_ok=True)
    (out / "drawings").mkdir(parents=True, exist_ok=True)
    base, lid = electronics_case()
    parts = {
        "foot": foot(p),
        "beam_end": beam_end(p),
        "motor_mount": motor_mount(p),
        "idler_mount": idler_mount(p),
        "carriage": carriage(p),
        "module_plate": module_plate(p),
        "module_spacer": module_spacer(p),
        "crank_disc": crank_disc(p),
        "yoke": yoke(p),
        "tip": tip(p),
        "case_base": base,
        "case_lid": lid,
    }
    for name, mesh in parts.items():
        assert mesh.is_watertight, f"{name} is not watertight"
        mesh.export(out / "stl" / f"{name}.stl")
    render_parts(parts, out / "drawings" / "printed_parts.png")
    with PdfPages(out / "drawings" / f"clicker_{p.keys}.pdf") as pdf:
        for i, fig in enumerate((sheet_front(p), sheet_side(p), sheet_module(p)), 1):
            fig.savefig(out / "drawings" / f"sheet{i}_{p.keys}.png", dpi=110)
            pdf.savefig(fig)
            plt.close(fig)
    with open(out / "drawings" / "bom.csv", "w", newline="", encoding="utf-8") as f:
        w = csv.writer(f, lineterminator="\n")
        w.writerow(["kind", "part", "qty", "size", "notes"])
        w.writerows(bom(p))
    with open(out / "drawings" / f"key_positions_{p.keys}.csv", "w", newline="", encoding="utf-8") as f:
        w = csv.writer(f, lineterminator="\n")
        w.writerow(["index", "midi", "name", "sharp", "x_mm"])
        for k in p.keys_list:
            w.writerow([k["i"], k["midi"], k["name"], int(k["sharp"]), f"{k['x']:.2f}"])
    print(f"{p.keys} keys: manual {p.span:.0f} mm, beam {p.beam_len:.0f} mm, travel {p.travel:.0f} mm, "
          f"stroke {p.stroke:g} mm, crank radius {p.crank_r:g} mm")
    for name, mesh in parts.items():
        e = mesh.extents
        print(f"  {name}: {e[0]:.1f} x {e[1]:.1f} x {e[2]:.1f} mm, volume {mesh.volume / 1000:.1f} cm3")


if __name__ == "__main__":
    main()
