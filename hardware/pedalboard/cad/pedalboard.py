#!/usr/bin/env python3
"""OrganCraft DIY MIDI pedalboard: construction drawings, STLs and DXFs from one set of numbers.

Run:  python pedalboard.py [--notes 30|32] [--out DIR]
Needs: trimesh, manifold3d, matplotlib, ezdxf  (pip install trimesh manifold3d matplotlib ezdxf)

Coordinates (millimetres): x across the board from the lowest key, y along a key from the pivot
end (under the bench) to the far end (under the manuals), z up from the top of the base board.
The keys pivot on a steel rod at the bench end; the far end moves down when a key is played.
These are design values for a buildable, comfortable board, not a copy of any organ builder's
standard. Measure the organ you practise on and change the numbers below to match it.
"""

from __future__ import annotations

import argparse
import csv
import math
from dataclasses import dataclass, field
from pathlib import Path

import ezdxf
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
    """Every dimension in one place. Change these, run again."""

    notes: int = 30  # 30 (C to f') or 32 (C to g')
    low_midi: int = 36  # MIDI note of the lowest key
    nat_pitch: float = 60.0  # centre to centre of neighbouring naturals
    nat_w: float = 24.0  # natural key width
    sharp_w: float = 22.0  # sharp key width
    key_h: float = 40.0  # key strip height (thickness)
    key_l: float = 640.0  # key strip length
    pivot_y: float = 25.0  # rod centre from the bench end of a key
    rod_d: float = 8.0  # steel rod
    rest_h: float = 45.0  # key underside above the base at rest
    travel: float = 15.0  # how far the far tip goes down
    sharp_block_l: float = 140.0  # raised sharp block length
    sharp_block_h: float = 50.0  # how far the sharp block stands above the key top
    sharp_block_end: float = 40.0  # block to far tip: the stop rail covers the last 30, plus 10 clearance
    sensor_from_tip: float = 55.0  # sensor and magnet position, from the far tip
    spring_from_tip: float = 100.0  # return spring position, from the far tip
    guide_from_tip: float = 12.0  # guide pin position, from the far tip
    pressed_gap: float = 3.5  # magnet to sensor when the key is fully down
    felt: float = 3.0  # felt on the down-stop (top of the guide block)
    spring_od: float = 12.0  # compression spring outer diameter
    spring_wire: float = 1.2
    magnet_d: float = 4.0  # neodymium disc magnet
    magnet_t: float = 2.0
    guide_pin_d: float = 6.0  # steel or beech dowel
    base_t: float = 18.0  # base board (plywood)
    margin_x: float = 45.0  # base board beyond the outer keys
    margin_y_bench: float = 60.0
    margin_y_far: float = 80.0
    cheek_t: float = 25.0  # side cheeks that carry the rod ends
    play: float = 0.6  # total axial play per gap on the rod
    clearance: float = 0.25  # 3D-print fit clearance per side

    keys: list = field(default_factory=list)

    def __post_init__(self) -> None:
        self.layout()

    def layout(self) -> None:
        """x centre of every key: naturals on a fixed pitch, sharps half way between."""
        self.keys = []
        nat = 0
        for i in range(self.notes):
            pc = i % 12
            octave = i // 12
            if pc in SHARP:
                x = (nat - 0.5) * self.nat_pitch
            else:
                x = nat * self.nat_pitch
                nat += 1
            # Helmholtz names as organists use them: C (MIDI 36), c (48), c' (60).
            name = NAMES[pc] if octave == 0 else NAMES[pc].lower() + "'" * (octave - 1)
            self.keys.append(
                {"i": i, "midi": self.low_midi + i, "name": name, "sharp": pc in SHARP, "x": x}
            )
        self.naturals = nat

    # Derived numbers
    @property
    def width(self) -> float:
        return (self.naturals - 1) * self.nat_pitch + self.nat_w + 2 * self.margin_x

    @property
    def depth(self) -> float:
        return self.key_l + self.margin_y_bench + self.margin_y_far

    @property
    def x0(self) -> float:
        """Base-board x of the lowest key centre."""
        return self.margin_x + self.nat_w / 2

    @property
    def rod_z(self) -> float:
        return self.rest_h + self.key_h / 2

    def drop_at(self, y_from_tip: float) -> float:
        """How far the key underside goes down at a point, when the tip goes down `travel`."""
        arm = self.key_l - self.pivot_y
        return self.travel * (arm - y_from_tip) / arm

    def gaps(self) -> list[float]:
        """Clear gap between each pair of neighbouring keys, in order along the rod."""
        out = []
        for a, b in zip(self.keys, self.keys[1:]):
            wa = self.sharp_w if a["sharp"] else self.nat_w
            wb = self.sharp_w if b["sharp"] else self.nat_w
            out.append(b["x"] - a["x"] - wa / 2 - wb / 2)
        return out


# ---------------------------------------------------------------------------------------------
# Magnet and sensor: field on the axis of a disc magnet, to place the sensor.
# ---------------------------------------------------------------------------------------------

BR = 1.3  # tesla, N42 grade


def disc_field_mt(z: float, d: float, t: float) -> float:
    """Axial flux density (mT) at distance z (mm) from the face of a disc magnet."""
    r = d / 2
    return 1000 * BR / 2 * ((z + t) / math.hypot(r, z + t) - z / math.hypot(r, z))


def sensor_geometry(p: P) -> dict:
    """Where the sensor sits, the gaps at rest and pressed, and the fields there."""
    floor = 0.6  # plastic under the magnet in its carrier
    carrier_t = p.magnet_t + floor
    drop = p.drop_at(p.sensor_from_tip)
    magnet_face_rest = p.rest_h - p.magnet_t  # magnet bottom face; the carrier floor is below it
    # The gap is measured face to face: magnet face, carrier floor, air, sensor face.
    sensor_top = magnet_face_rest - drop - p.pressed_gap
    rest_gap = magnet_face_rest - sensor_top
    return {
        "carrier_t": carrier_t,
        "drop": drop,
        "sensor_top_z": sensor_top,
        "rest_gap": rest_gap,
        "pressed_gap": rest_gap - drop,
        "field_rest_mt": disc_field_mt(rest_gap, p.magnet_d, p.magnet_t),
        "field_pressed_mt": disc_field_mt(rest_gap - drop, p.magnet_d, p.magnet_t),
        "trigger_gap_typ": solve_gap(6.9, p),
        "trigger_gap_worst": solve_gap(12.0, p),
        "release_gap_typ": solve_gap(3.2, p),
    }


def solve_gap(mt: float, p: P) -> float:
    lo, hi = 0.1, 200.0
    for _ in range(80):
        mid = (lo + hi) / 2
        if disc_field_mt(mid, p.magnet_d, p.magnet_t) > mt:
            lo = mid
        else:
            hi = mid
    return (lo + hi) / 2


# ---------------------------------------------------------------------------------------------
# Printed parts
# ---------------------------------------------------------------------------------------------


def box(x, y, z, at=(0, 0, 0)):
    m = trimesh.creation.box(extents=(x, y, z))
    m.apply_translation((at[0] + x / 2, at[1] + y / 2, at[2] + z / 2))
    return m


def cyl(d, h, at=(0, 0, 0), sections=64):
    m = trimesh.creation.cylinder(radius=d / 2, height=h, sections=sections)
    m.apply_translation((at[0], at[1], at[2] + h / 2))
    return m


def union(*ms):
    return trimesh.boolean.union(list(ms), engine="manifold")


def diff(a, *bs):
    return trimesh.boolean.difference([a, *bs], engine="manifold")


def screw_hole(x, y, z0, h, d=4.2, head_d=8.5, head_h=3.0):
    """Through hole with a counterbore at the top, for a 4 mm wood screw."""
    return union(cyl(d, h + 2, (x, y, z0 - 1)), cyl(head_d, head_h + 1, (x, y, z0 + h - head_h)))


def spacer(length, p: P):
    od = 16.0
    return diff(cyl(od, length), cyl(p.rod_d + 2 * p.clearance + 0.2, length + 2, (0, 0, -1)))


def rod_support(p: P):
    """Upright that holds the rod at rod_z, screwed to the base; fills a long (E-F, B-C) gap."""
    w = max(p.gaps()) - p.play
    foot = box(w, 60, 6, (-w / 2, -30, 0))
    post = box(w, 22, p.rod_z + 12, (-w / 2, -11, 0))
    body = union(foot, post)
    hole = trimesh.creation.cylinder(radius=p.rod_d / 2 + p.clearance, height=w + 2, sections=64)
    hole.apply_transform(trimesh.transformations.rotation_matrix(math.pi / 2, (0, 1, 0)))
    hole.apply_translation((0, 0, p.rod_z))
    return diff(body, hole, screw_hole(0, -22, 0, 6), screw_hole(0, 22, 0, 6))


def magnet_carrier(p: P):
    """Screwed under a key; the magnet sits in a pocket that opens towards the key."""
    g = sensor_geometry(p)
    s = 20.0
    plate = box(s, 34, g["carrier_t"], (-s / 2, -17, 0))
    pocket = cyl(p.magnet_d + 2 * p.clearance, p.magnet_t + 1, (0, 0, g["carrier_t"] - p.magnet_t))
    holes = [cyl(3.2, 10, (0, sy, -1)) for sy in (-12, 12)]
    return diff(plate, pocket, *holes)


def sensor_mount(p: P):
    """Holds a TO-92 Hall switch lying flat, branded face up, under the magnet. Narrow (14 mm)
    so that the mounts of a natural and its neighbouring sharp, 30 mm apart, do not touch."""
    g = sensor_geometry(p)
    top = g["sensor_top_z"]
    body_t = 1.6  # TO-92 body lying flat: 1.52 mm nominal
    proud = 0.5  # the sensor face stands this much above the post
    post_h = top - proud
    part = union(box(14, 40, 5, (-7, -20, 0)), box(14, 16, post_h, (-7, -8, 0)))
    pocket = box(4.6, 5.4, body_t + 1, (-2.3, -2.7, top - body_t))
    legs = box(4.6, 7.0, body_t + 1, (-2.3, -8.5, top - body_t))  # legs run to the edge, then bend down
    channel = box(4.6, 2.2, post_h + 1, (-2.3, -9.0, -0.5))
    return diff(part, pocket, legs, channel, screw_hole(0, -15, 0, 5), screw_hole(0, 15, 0, 5))


def spring_seat(p: P):
    boss = p.spring_od - 2 * p.spring_wire - 0.6
    return diff(union(cyl(p.spring_od + 6, 3), cyl(boss, 8)), cyl(3.4, 20, (0, 0, -1)), cyl(7, 3, (0, 0, 8 - 2.9)))


def guide_block(p: P):
    """Down-stop and guide in one: the key tip lands on the felted top, and the guide pin under
    the key runs in the slot so the tip cannot wander sideways. 20 mm wide to clear neighbours."""
    h = p.rest_h - p.travel - p.felt
    body = box(20, 36, h, (-10, -18, 0))
    slot = box(p.guide_pin_d + 0.8, p.guide_pin_d + 4.0, h + 2, (-(p.guide_pin_d + 0.8) / 2, -(p.guide_pin_d + 4.0) / 2, 5))
    # Screws go in from the top, through the full height, under the felt.
    return diff(body, slot, screw_hole(0, -13, 0, h, head_h=4.0), screw_hole(0, 13, 0, h, head_h=4.0))


def controller_case():
    """Box for a Raspberry Pi Pico and a 70 x 50 mm perfboard with the shift registers."""
    ix, iy, iz, w = 110.0, 75.0, 32.0, 2.4
    outer = box(ix + 2 * w, iy + 2 * w, iz + w, (-w, -w, -w))
    inner = box(ix, iy, iz + 1, (0, 0, 0))
    usb = box(w + 2, 14, 9, (-w - 1, 12, 3))  # Pico USB at the left wall
    ribbon = box(64, w + 2, 9, (ix / 2 - 32, iy - 0.5, iz - 12))  # 40-way ribbon out the back
    jacks = [cyl(7.2, w + 2, (0, 0, 0)) for _ in range(2)]
    jack_holes = []
    for k, jx in enumerate((ix - 45, ix - 20)):
        j = jacks[k]
        j.apply_transform(trimesh.transformations.rotation_matrix(math.pi / 2, (1, 0, 0)))
        j.apply_translation((jx, 1.2, iz - 14))
        jack_holes.append(j)
    standoffs = [diff(cyl(6, 5, (sx, sy, 0)), cyl(2.5, 6, (sx, sy, 0))) for sx, sy in ((8, 8), (8, 67), (102, 8), (102, 67))]
    base = diff(outer, inner, usb, ribbon, *jack_holes)
    base = union(base, *standoffs)
    lid = diff(
        union(box(ix + 2 * w, iy + 2 * w, w, (-w, -w, 0)), diff(box(ix - 0.6, iy - 0.6, 3, (0.3, 0.3, -3)), box(ix - 4.6, iy - 4.6, 4, (2.3, 2.3, -3.5)))),
        *[cyl(3.4, 10, (sx, sy, -5)) for sx, sy in ((8, 8), (8, 67), (102, 8), (102, 67))],
    )
    return base, lid


def pot_bracket():
    """L bracket for a 24 mm potentiometer with a 7 mm bushing, for a swell shoe."""
    a = box(40, 40, 4, (-20, 0, 0))
    b = box(40, 4, 40, (-20, 0, 0))
    hole = cyl(7.4, 10, (0, -3, 0))
    hole.apply_transform(trimesh.transformations.rotation_matrix(-math.pi / 2, (1, 0, 0)))
    hole.apply_translation((0, -6, 24))
    anti = box(3.4, 6, 3, (9, -1, 24 + 6))
    return diff(union(a, b), hole, anti, cyl(4.2, 10, (-12, 25, -1)), cyl(4.2, 10, (12, 25, -1)))


# ---------------------------------------------------------------------------------------------
# Drawings
# ---------------------------------------------------------------------------------------------

INK = "#111111"
WOOD = "#e8d4b0"
SHARPWOOD = "#3a2a1a"
PRINT = "#7fb3d5"
STEEL = "#9aa0a6"
DIM = "#b03a2e"


def dim_h(ax, x1, x2, y, text, off=0, size=7):
    ax.annotate("", (x1, y), (x2, y), arrowprops=dict(arrowstyle="<->", color=DIM, lw=0.6))
    ax.text((x1 + x2) / 2, y + off, text, ha="center", va="bottom", color=DIM, fontsize=size)


def dim_v(ax, x, y1, y2, text, size=7, side="right"):
    ax.annotate("", (x, y1), (x, y2), arrowprops=dict(arrowstyle="<->", color=DIM, lw=0.6))
    ax.text(x + (3 if side == "right" else -3), (y1 + y2) / 2, text, ha="left" if side == "right" else "right",
            va="center", color=DIM, fontsize=size, rotation=0)


def title_block(fig, title, p: P, sheet):
    fig.text(0.01, 0.985, f"OrganCraft DIY MIDI pedalboard: {title}", fontsize=12, weight="bold", va="top")
    fig.text(0.01, 0.955, f"{p.notes} notes, MIDI {p.low_midi} to {p.low_midi + p.notes - 1}, natural pitch "
             f"{p.nat_pitch:g} mm. All dimensions in mm. Design values, not an organ-builder norm: "
             f"check against the organ you practise on.", fontsize=7.5, va="top")
    fig.text(0.99, 0.01, f"Sheet {sheet}  |  generated by hardware/pedalboard/cad/pedalboard.py  |  "
             f"MIT OR Apache-2.0", fontsize=6.5, ha="right", color="#555555")


def sheet_plan(p: P):
    fig, ax = plt.subplots(figsize=(16.54, 11.69))  # A3 landscape
    title_block(fig, "plan view", p, "1 of 3: plan")
    W, D = p.width, p.depth
    ax.add_patch(plt.Rectangle((0, 0), W, D, fc="#f6f1e7", ec=INK, lw=1.0))
    yb = p.margin_y_bench  # bench-end of the keys on the base
    # Cheeks, rails
    ax.add_patch(plt.Rectangle((0, yb - 20), p.cheek_t, 90, fc=WOOD, ec=INK, lw=0.6))
    ax.add_patch(plt.Rectangle((W - p.cheek_t, yb - 20), p.cheek_t, 90, fc=WOOD, ec=INK, lw=0.6))
    stop_y = yb + p.key_l - 30
    ax.add_patch(plt.Rectangle((0, stop_y), W, 45, fc="none", ec=INK, lw=0.6, ls="--"))
    ax.text(W / 2, stop_y + 47, "stop rail above the key tips (felted underside), screwed to two end posts",
            ha="center", fontsize=6.5)
    # Rod
    ax.plot([0, W], [yb + p.pivot_y] * 2, color=STEEL, lw=2.2)
    ax.text(W + 5, yb + p.pivot_y, f"rod d{p.rod_d:g}", va="center", fontsize=7)
    for k in p.keys:
        w = p.sharp_w if k["sharp"] else p.nat_w
        x = p.x0 + k["x"] - w / 2
        ax.add_patch(plt.Rectangle((x, yb), w, p.key_l, fc=SHARPWOOD if k["sharp"] else WOOD, ec=INK, lw=0.5,
                                   alpha=0.55 if k["sharp"] else 1.0))
        if k["sharp"]:
            y0 = yb + p.key_l - p.sharp_block_end - p.sharp_block_l
            ax.add_patch(plt.Rectangle((x, y0), w, p.sharp_block_l, fc=SHARPWOOD, ec=INK, lw=0.6))
        ax.text(p.x0 + k["x"], yb - 12, k["name"], ha="center", fontsize=6.5)
        ax.text(p.x0 + k["x"], yb - 24, str(k["midi"]), ha="center", fontsize=5.5, color="#555555")
        # sensor, spring, guide positions
        for d, c, mk in ((p.sensor_from_tip, PRINT, "s"), (p.spring_from_tip, "#2e7d32", "o"), (p.guide_from_tip, "#6a1b9a", "^")):
            ax.plot(p.x0 + k["x"], yb + p.key_l - d, marker=mk, ms=3, color=c)
    # Legend
    lx = W + 20
    for j, (c, mk, t) in enumerate(((PRINT, "s", f"Hall switch + magnet, {p.sensor_from_tip:g} from tip"),
                                    ("#2e7d32", "o", f"return spring, {p.spring_from_tip:g} from tip"),
                                    ("#6a1b9a", "^", f"guide pin d{p.guide_pin_d:g}, {p.guide_from_tip:g} from tip"))):
        ax.plot(lx, D - 40 - j * 22, marker=mk, color=c, ms=5)
        ax.text(lx + 10, D - 40 - j * 22, t, va="center", fontsize=7)
    # Dimensions
    dim_h(ax, 0, W, -60, f"base {W:.0f}")
    dim_v(ax, W + 140, 0, D, f"base {D:.0f}")
    k0, k1 = p.keys[0], p.keys[2]
    dim_h(ax, p.x0 + k0["x"], p.x0 + k1["x"], yb + p.key_l + 52, f"pitch {p.nat_pitch:g}")
    dim_h(ax, p.x0 + k0["x"] - p.nat_w / 2, p.x0 + k0["x"] + p.nat_w / 2, yb + p.key_l / 2, f"{p.nat_w:g}", size=6)
    dim_v(ax, -30, yb, yb + p.key_l, f"key {p.key_l:g}", side="left")
    dim_v(ax, W + 60, yb, yb + p.pivot_y, f"{p.pivot_y:g}")
    ax.text(W / 2, -110, "BENCH SIDE (player sits here, pivot rod)", ha="center", fontsize=9, weight="bold")
    ax.text(W / 2, D + 15, "FAR SIDE (under the manuals, the key tips move)", ha="center", fontsize=9, weight="bold")
    ax.set_xlim(-120, W + 360)
    ax.set_ylim(-140, D + 60)
    ax.set_aspect("equal")
    ax.axis("off")
    fig.subplots_adjust(left=0.01, right=0.99, top=0.93, bottom=0.03)
    return fig


def sheet_section(p: P):
    g = sensor_geometry(p)
    fig, axes = plt.subplots(2, 1, figsize=(16.54, 11.69))
    title_block(fig, "side sections", p, "2 of 3: sections")
    for ax, sharp in zip(axes, (False, True)):
        L = p.key_l
        yb = p.margin_y_bench
        ax.add_patch(plt.Rectangle((0, -p.base_t), p.depth, p.base_t, fc="#d9c7a3", ec=INK, lw=0.7))
        ax.text(p.depth / 2, -p.base_t / 2, f"base board, plywood {p.base_t:g}", ha="center", va="center", fontsize=7)
        # key at rest
        ax.add_patch(plt.Rectangle((yb, p.rest_h), L, p.key_h, fc=SHARPWOOD if sharp else WOOD, ec=INK, lw=0.8,
                                   alpha=0.6 if sharp else 1.0))
        # pressed outline
        ang = math.atan2(p.travel, L - p.pivot_y)
        px, pz = yb + p.pivot_y, p.rod_z
        corners = [(yb, p.rest_h), (yb + L, p.rest_h), (yb + L, p.rest_h + p.key_h), (yb, p.rest_h + p.key_h)]
        rot = [(px + (cx - px) * math.cos(-ang) - (cz - pz) * math.sin(-ang),
                pz + (cx - px) * math.sin(-ang) + (cz - pz) * math.cos(-ang)) for cx, cz in corners]
        ax.add_patch(plt.Polygon(rot, fill=False, ec="#888888", ls=":", lw=0.8))
        ax.text(yb + L - 200, p.rest_h - 0.45 * p.travel - 14, "dotted: key pressed", fontsize=6, color="#666666")
        if sharp:
            y0 = yb + L - p.sharp_block_end - p.sharp_block_l
            top = p.rest_h + p.key_h
            prof = [(y0, top), (y0 + p.sharp_block_l, top), (y0 + p.sharp_block_l, top + p.sharp_block_h),
                    (y0 + 30, top + p.sharp_block_h), (y0, top + p.sharp_block_h - 20)]
            ax.add_patch(plt.Polygon(prof, fc=SHARPWOOD, ec=INK, lw=0.8))
            dim_h(ax, y0, y0 + p.sharp_block_l, top + p.sharp_block_h + 8, f"sharp block {p.sharp_block_l:g}")
            dim_v(ax, y0 - 12, top, top + p.sharp_block_h, f"{p.sharp_block_h:g}", side="left")
            ax.text(y0 + 10, top + p.sharp_block_h - 6, "front 30 x 20 chamfer", fontsize=6, color="white")
            dim_h(ax, y0 + p.sharp_block_l, yb + L, top + 8, f"{p.sharp_block_end:g}", size=6)
        # rod + support
        ax.add_patch(plt.Circle((px, pz), p.rod_d / 2, fc=STEEL, ec=INK, lw=0.6, zorder=5))
        ax.add_patch(plt.Rectangle((px - 11, 0), 22, p.rod_z + 12, fc=PRINT, ec=INK, lw=0.5, alpha=0.5))
        ax.text(px, p.rod_z + 22, "rod support (printed) in E-F and B-C gaps", ha="center", fontsize=6)
        # stop rail
        ax.add_patch(plt.Rectangle((yb + L - 30, p.rest_h + p.key_h + p.felt), 45, 30, fc=WOOD, ec=INK, lw=0.6))
        ax.add_patch(plt.Rectangle((yb + L - 30, p.rest_h + p.key_h), 45, p.felt, fc="#4a4a4a", ec="none"))
        ax.text(yb + L - 7, p.rest_h + p.key_h + 16, "stop rail", ha="center", fontsize=6)
        # guide block = down-stop, felt on top
        gy0 = yb + L - p.guide_from_tip
        ax.add_patch(plt.Rectangle((gy0 - 18, 0), 36, p.rest_h - p.travel - p.felt, fc=PRINT, ec=INK, lw=0.5, alpha=0.6))
        ax.add_patch(plt.Rectangle((gy0 - 18, p.rest_h - p.travel - p.felt), 36, p.felt, fc="#4a4a4a", ec="none"))
        ax.text(yb + L + 22, (p.rest_h - p.travel) / 2, "guide block = down-stop,\nfelt on top", fontsize=6)
        # spring
        sy = yb + L - p.spring_from_tip
        ax.add_patch(plt.Rectangle((sy - 9, 0), 18, 3, fc=PRINT, ec=INK, lw=0.4))
        ax.add_patch(plt.Rectangle((sy - 9, p.rest_h - 3), 18, 3, fc=PRINT, ec=INK, lw=0.4))
        zz = np.linspace(3, p.rest_h - 3, 80)
        ax.plot(sy + (p.spring_od / 2) * np.sin(zz / 2.2), zz, color="#2e7d32", lw=0.7)
        # guide
        gy = yb + L - p.guide_from_tip
        ax.add_patch(plt.Rectangle((gy - 0.5 * p.guide_pin_d, p.rest_h - 22), p.guide_pin_d, 22, fc=STEEL, ec=INK, lw=0.4, zorder=4))
        # magnet + sensor
        my = yb + L - p.sensor_from_tip
        ax.add_patch(plt.Rectangle((my - 10, p.rest_h - g["carrier_t"]), 20, g["carrier_t"], fc=PRINT, ec=INK, lw=0.4))
        ax.add_patch(plt.Rectangle((my - p.magnet_d / 2, p.rest_h - p.magnet_t), p.magnet_d, p.magnet_t, fc="#c62828", ec="none"))
        ax.add_patch(plt.Rectangle((my - 8, 0), 16, g["sensor_top_z"], fc=PRINT, ec=INK, lw=0.4))
        ax.add_patch(plt.Rectangle((my - 2, g["sensor_top_z"] - 1.6), 4, 1.6, fc="#000000"))
        ax.text(my - 2, -p.base_t - 8, "Hall switch, TO-92 lying flat, face up", fontsize=6, ha="center")
        ax.annotate(f"magnet {p.magnet_d:g} x {p.magnet_t:g} in printed carrier", (my, p.rest_h - 1),
                    (my - 260, p.rest_h + p.key_h + 30), fontsize=6, arrowprops=dict(arrowstyle="-", lw=0.4, color="#555"))
        dim_v(ax, my - 30, g["sensor_top_z"], p.rest_h - p.magnet_t, f"rest gap {g['rest_gap']:.1f}", side="left")
        # dims
        dim_v(ax, yb - 15, 0, p.rest_h, f"{p.rest_h:g}", side="left")
        dim_v(ax, yb - 15, p.rest_h, p.rest_h + p.key_h, f"{p.key_h:g}", side="left")
        dim_v(ax, yb + L + 45, p.rest_h - p.travel, p.rest_h, f"travel {p.travel:g} at tip")
        dim_h(ax, yb, px, p.rod_z + 40, f"{p.pivot_y:g}", size=6)
        dim_h(ax, my, yb + L, -p.base_t - 22, f"{p.sensor_from_tip:g}", size=6)
        dim_h(ax, sy, yb + L, -p.base_t - 40, f"{p.spring_from_tip:g}", size=6)
        dim_h(ax, gy, yb + L, -p.base_t - 58, f"{p.guide_from_tip:g}", size=6)
        dim_v(ax, px - 25, 0, p.rod_z, f"rod {p.rod_z:g}", side="left")
        ax.set_title("SHARP key (section through a sharp)" if sharp else "NATURAL key (section through a natural)",
                     fontsize=9, loc="left")
        ax.set_xlim(-30, p.depth + 120)
        ax.set_ylim(-p.base_t - 75, p.rest_h + p.key_h + p.sharp_block_h + 40)
        ax.set_aspect("equal")
        ax.axis("off")
    fig.text(0.01, 0.04,
             f"Sensor: rest gap {g['rest_gap']:.1f} mm ({g['field_rest_mt']:.1f} mT), pressed gap {g['pressed_gap']:.1f} mm "
             f"({g['field_pressed_mt']:.0f} mT) with a {p.magnet_d:g} x {p.magnet_t:g} mm N42 disc. Worst-case release point is 1.0 mT, so the rest field must stay below it. DRV5023AJ switches on "
             f"at 6.9 mT typical (gap {g['trigger_gap_typ']:.1f} mm), 12 mT worst case (gap {g['trigger_gap_worst']:.1f} mm), "
             f"releases at 3.2 mT typical (gap {g['release_gap_typ']:.1f} mm).",
             fontsize=7.5)
    fig.subplots_adjust(left=0.02, right=0.98, top=0.92, bottom=0.07, hspace=0.25)
    return fig


def sheet_parts(p: P):
    g = sensor_geometry(p)
    fig, ax = plt.subplots(figsize=(16.54, 11.69))
    title_block(fig, "wooden parts and drilling", p, "3 of 3: parts")
    L = p.key_l

    def key_strip(y, w, label, sharp):
        ax.add_patch(plt.Rectangle((0, y), L, w, fc=SHARPWOOD if sharp else WOOD, ec=INK, lw=0.8, alpha=0.6 if sharp else 1.0))
        ax.text(-10, y + w / 2, label, ha="right", va="center", fontsize=8, weight="bold")
        # rod hole (through, horizontal across the key: shown as a circle on the side view below)
        ax.plot([p.pivot_y], [y + w / 2], marker="x", color=DIM, ms=6)
        for d, t in ((p.sensor_from_tip, "carrier 2x d2.5 pilot"), (p.spring_from_tip, "spring seat d2.5 pilot"),
                     (p.guide_from_tip, f"guide pin d{p.guide_pin_d:g}x13 deep")):
            ax.plot([L - d], [y + w / 2], marker="o", mfc="none", color=DIM, ms=5)
        dim_h(ax, 0, L, y + w + 4, f"{L:g}", size=6)

    key_strip(300, p.nat_w, f"natural x{sum(1 for k in p.keys if not k['sharp'])}", False)
    key_strip(220, p.sharp_w, f"sharp x{sum(1 for k in p.keys if k['sharp'])}", True)
    ax.text(0, 200, f"Underside view. x = rod hole d{p.rod_d + 0.3:g} across the key, centre {p.pivot_y:g} from the bench end, "
            f"{p.key_h / 2:g} from the underside. Circles from the far tip: magnet carrier {p.sensor_from_tip:g}, "
            f"spring seat {p.spring_from_tip:g}, guide pin {p.guide_from_tip:g}.", fontsize=7)
    # Side view of a key
    ax.add_patch(plt.Rectangle((0, 100), L, p.key_h, fc=WOOD, ec=INK, lw=0.8))
    ax.add_patch(plt.Circle((p.pivot_y, 100 + p.key_h / 2), (p.rod_d + 0.3) / 2, fc="white", ec=DIM, lw=0.8))
    ax.add_patch(plt.Rectangle((L - p.guide_from_tip - p.guide_pin_d / 2, 100 - 22), p.guide_pin_d, 22, fc=STEEL, ec=INK, lw=0.4))
    dim_v(ax, -12, 100, 100 + p.key_h, f"{p.key_h:g}", side="left")
    ax.text(L / 2, 85, "side view (natural); guide pin glued in, 22 mm proud", ha="center", fontsize=7)
    # Sharp block
    bx, by = 0, -60
    prof = [(bx, by), (bx + p.sharp_block_l, by), (bx + p.sharp_block_l, by + p.sharp_block_h), (bx + 30, by + p.sharp_block_h),
            (bx, by + p.sharp_block_h - 20)]
    ax.add_patch(plt.Polygon(prof, fc=SHARPWOOD, ec=INK, lw=0.8))
    dim_h(ax, bx, bx + p.sharp_block_l, by - 14, f"{p.sharp_block_l:g}")
    dim_v(ax, bx + p.sharp_block_l + 8, by, by + p.sharp_block_h, f"{p.sharp_block_h:g}")
    ax.text(bx + p.sharp_block_l + 40, by + p.sharp_block_h / 2,
            f"sharp block x{sum(1 for k in p.keys if k['sharp'])}, {p.sharp_w:g} wide, dark hardwood or stained beech;\n"
            f"glued and dowelled on the sharp key, ending {p.sharp_block_end:g} before the tip; chamfer faces the player.\n"
            "DXF profile: sharp_block.dxf", fontsize=7, va="center")
    # Rails
    W = p.width
    rails = [
        ("cheek (side) x2", p.cheek_t, 90, p.rod_z + 30, f"rod hole d{p.rod_d + 0.3:g} at height {p.rod_z:g}"),
        ("stop rail x1", W, 45, 30, f"felt underside; on two end posts {p.rest_h + p.key_h + p.felt:.0f} high, so the felt sits on the key tops at rest"),
    ]
    ry = -150
    for name, lx, ly, h, note in rails:
        ax.text(0, ry, f"{name}: {lx:.0f} x {ly:.0f} x {h:.0f}  ({note})", fontsize=7.5)
        ry -= 18
    ax.set_xlim(-140, L + 380)
    ax.set_ylim(ry - 20, 360)
    ax.set_aspect("equal")
    ax.axis("off")
    fig.subplots_adjust(left=0.02, right=0.98, top=0.92, bottom=0.03)
    return fig


def cut_list(p: P):
    nat = sum(1 for k in p.keys if not k["sharp"])
    sh = p.notes - nat
    gaps = p.gaps()
    short = [g for g in gaps if g < 20]
    long_ = [g for g in gaps if g >= 20]
    supports = min(3, len(long_))  # the rod is also held by both cheeks
    g = sensor_geometry(p)
    rows = [
        ("wood", "base board", 1, f"{p.width:.0f} x {p.depth:.0f} x {p.base_t:g}", "birch plywood"),
        ("wood", "natural key", nat, f"{p.key_l:g} x {p.nat_w:g} x {p.key_h:g}", "beech or maple, straight grain"),
        ("wood", "sharp key", sh, f"{p.key_l:g} x {p.sharp_w:g} x {p.key_h:g}", "beech or maple"),
        ("wood", "sharp block", sh, f"{p.sharp_block_l:g} x {p.sharp_w:g} x {p.sharp_block_h:g}", "dark hardwood (walnut, oak stained)"),
        ("wood", "cheek", 2, f"{p.cheek_t:g} x 90 x {p.rod_z + 30:.0f}", "hardwood"),
        ("wood", "stop rail", 1, f"{p.width:.0f} x 45 x 30", "hardwood, felt underside"),
        ("wood", "stop rail post", 2, f"45 x 45 x {p.rest_h + p.key_h + p.felt:.0f}", "hardwood; with the felt, the rail holds the tips exactly at rest height"),
        ("steel", "rod", 1, f"d{p.rod_d:g} x {p.width:.0f}", "silver steel or bright mild steel"),
        ("steel", "guide pin", p.notes, f"d{p.guide_pin_d:g} x 35", "steel dowel pin or beech dowel, 13 in the key, 22 proud"),
        ("printed", "spacer_short.stl", len(short), f"{(short[0] if short else 0) - p.play:.1f} long", "between a natural and a sharp"),
        ("printed", "spacer_long.stl", len(long_) - supports, f"{(long_[0] if long_ else 0) - p.play:.1f} long", "the E-F and B-C gaps without a rod support"),
        ("printed", "spacer_end.stl", 2, f"{p.margin_x - p.cheek_t - p.play:.1f} long", "between each cheek and the outer key"),
        ("printed", "rod_support.stl", supports, "", "screwed to the base; fills a long gap"),
        ("printed", "magnet_carrier.stl", p.notes, "", "under each key"),
        ("printed", "sensor_mount.stl", p.notes, f"sensor top at {g['sensor_top_z']:.1f}", "on the base under each magnet"),
        ("printed", "spring_seat.stl", 2 * p.notes, "", "one on the base, one under the key"),
        ("printed", "guide_block.stl", p.notes, "", "on the base under each tip; felt on top makes it the down-stop"),
        ("printed", "controller_case_base.stl / _lid.stl", 1, "", "electronics box"),
        ("printed", "pot_bracket.stl", 1, "", "optional, swell shoe"),
        ("buy", "compression spring", p.notes, f"OD {p.spring_od:g}, wire {p.spring_wire:g}, free length about {p.rest_h + 10:.0f}", "try 3 strengths, pick by feel"),
        ("buy", "neodymium disc magnet", p.notes, f"{p.magnet_d:g} x {p.magnet_t:g} N42", "all the same pole facing down"),
        ("buy", "felt", 1, f"{p.felt:g} mm, about 0.1 m2", "stop rail underside, guide block tops"),
        ("buy", "wood screws", 1, "4 x 20, about 200", "base parts (sensor mounts, guide blocks, rod supports)"),
        ("buy", "brass or stainless A2 screws", 1, "3 x 12, about 150", "magnet carriers and spring seats under the keys: non-magnetic, so they do not bend the field"),
    ]
    return rows


def write_dxf(p: P, out: Path):
    doc = ezdxf.new("R2010")
    doc.units = ezdxf.units.MM
    msp = doc.modelspace()
    prof = [(0, 0), (p.sharp_block_l, 0), (p.sharp_block_l, p.sharp_block_h), (30, p.sharp_block_h), (0, p.sharp_block_h - 20), (0, 0)]
    msp.add_lwpolyline(prof)
    doc.saveas(out / "sharp_block.dxf")

    doc = ezdxf.new("R2010")
    doc.units = ezdxf.units.MM
    msp = doc.modelspace()
    msp.add_lwpolyline([(0, 0), (p.width, 0), (p.width, p.depth), (0, p.depth), (0, 0)], dxfattribs={"layer": "BASE"})
    yb = p.margin_y_bench
    for k in p.keys:
        x = p.x0 + k["x"]
        for d, r, layer in ((p.sensor_from_tip, 2.0, "SENSOR"), (p.spring_from_tip, 2.0, "SPRING"), (p.guide_from_tip, 2.0, "GUIDE")):
            msp.add_circle((x, yb + p.key_l - d), r, dxfattribs={"layer": layer})
        msp.add_text(k["name"], dxfattribs={"layer": "TEXT", "height": 6}).set_placement((x - 4, yb - 14))
    doc.saveas(out / f"base_layout_{p.notes}.dxf")


def render_parts(parts: dict, path: Path) -> None:
    """One picture of every printed part, shaded, for the README."""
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
        colours = np.c_[0.45 * shade, 0.65 * shade, 0.85 * shade]
        ax.add_collection3d(Poly3DCollection(m.vertices[m.faces], facecolors=colours, edgecolor="none"))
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


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--notes", type=int, default=30, choices=(30, 32))
    ap.add_argument("--out", type=Path, default=Path(__file__).resolve().parent.parent)
    a = ap.parse_args()
    p = P(notes=a.notes)
    out = a.out
    (out / "stl").mkdir(parents=True, exist_ok=True)
    (out / "drawings").mkdir(parents=True, exist_ok=True)

    gaps = p.gaps()
    short = min(gaps)
    long_ = max(gaps)
    parts = {
        "spacer_short": spacer(short - p.play, p),
        "spacer_long": spacer(long_ - p.play, p),
        "spacer_end": spacer(p.margin_x - p.cheek_t - p.play, p),
        "rod_support": rod_support(p),
        "magnet_carrier": magnet_carrier(p),
        "sensor_mount": sensor_mount(p),
        "spring_seat": spring_seat(p),
        "guide_block": guide_block(p),
        "pot_bracket": pot_bracket(),
    }
    base, lid = controller_case()
    parts["controller_case_base"] = base
    parts["controller_case_lid"] = lid
    for name, mesh in parts.items():
        assert mesh.is_watertight, f"{name} is not watertight"
        mesh.export(out / "stl" / f"{name}.stl")

    render_parts(parts, out / "drawings" / "printed_parts.png")

    pdf_path = out / "drawings" / f"pedalboard_{p.notes}.pdf"
    with PdfPages(pdf_path) as pdf:
        for i, fig in enumerate((sheet_plan(p), sheet_section(p), sheet_parts(p)), 1):
            fig.savefig(out / "drawings" / f"sheet{i}_{p.notes}.svg")
            fig.savefig(out / "drawings" / f"sheet{i}_{p.notes}.png", dpi=110)
            pdf.savefig(fig)
            plt.close(fig)
    write_dxf(p, out / "drawings")
    with open(out / "drawings" / f"cut_list_{p.notes}.csv", "w", newline="", encoding="utf-8") as f:
        w = csv.writer(f, lineterminator="\n")
        w.writerow(["kind", "part", "qty", "size (mm)", "notes"])
        w.writerows(cut_list(p))
    g = sensor_geometry(p)
    print(f"{p.notes} notes: base {p.width:.0f} x {p.depth:.0f} mm; gaps {short:.1f} / {long_:.1f} mm")
    print("sensor: " + ", ".join(f"{k} {v:.2f}" for k, v in g.items()))
    for name, mesh in parts.items():
        e = mesh.extents
        print(f"  {name}: {e[0]:.1f} x {e[1]:.1f} x {e[2]:.1f} mm, volume {mesh.volume / 1000:.1f} cm3")


if __name__ == "__main__":
    main()
