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
    tip_reserve: float = 6.0  # more spring travel, so a rig set too low still cannot force a key
    cheek_w: float = 45.0  # key cheek width (x)
    cheek_gap: float = 3.0  # from the outer key edge to the cheek
    beam_y: float = 135.0  # beam centre line, behind the sharps
    module_plate_h: float = 80.0
    plate_gap: float = 12.0  # beam front face to carriage plate back (V-wheels in between)
    carriage_w: float = 70.0
    carriage_h: float = 80.0
    over_centre_deg: float = 6.0  # the crank stops this far past bottom dead centre
    # Crank angle (clockwise from top dead centre) at which the index magnet faces the Hall
    # switch. Before the top, so homing from key-up turns the plunger up-and-back, never onto
    # the key (1.6 mm of drop against a 6 mm rest gap). 300 microsteps of 3200.
    index_deg: float = -33.75
    clearance: float = 0.25
    # Module stack-up, in module coordinates (z = 0 at the bottom of the module plate).
    yoke_slot_from_bottom: float = 70.0
    yoke_pin_z: float = 10.0  # M2 retaining pin through the yoke, from its bottom
    yoke_bore: float = 40.0
    tip_foot: float = 6.0
    tip_stem: float = 26.0
    pin_d: float = 4.0  # shoulder of the M3 shoulder screw used as crank pin
    disc_r: float = 16.0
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

    @property
    def tip_travel(self) -> float:
        return self.tip_preload + self.tip_reserve

    @property
    def tip_slot(self) -> tuple[float, float]:
        """Slot in the tip stem (tip coordinates, z = 0 at the foot's face) for the M2 pin.
        Extended, the slot's top end rests on the pin; pushed in, the foot meets the yoke."""
        pin_r = 1.1
        e_ext = -self.tip_foot - self.tip_travel
        top = self.yoke_pin_z + pin_r - e_ext
        bottom = self.yoke_pin_z - pin_r + self.tip_foot - 3.0
        return bottom, top

    @property
    def frame_half_w(self) -> float:
        """Half width of the yoke's window frame: the pin's sideways travel plus a 4 mm wall."""
        return self.crank_r + self.pin_d / 2 + 0.5 + 4.0

    @property
    def frame_half_h(self) -> float:
        return (self.pin_d + 0.2) / 2 + 4.0

    @property
    def yoke_len(self) -> float:
        return self.yoke_slot_from_bottom + self.frame_half_h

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
        """Beam centre: the arm lies on top of the carriage plate."""
        return self.arm_underside_z - (self.carriage_h / 2 - 8)

    @property
    def plate_front_y(self) -> float:
        """World y of the carriage plate's front face (towards the player)."""
        return self.beam_y - 10 - self.plate_gap - 6

    @property
    def belt_y(self) -> float:
        return self.plate_front_y - 6.75

    @property
    def beam_start(self) -> float:
        """x of the left beam end: over the centre of the left cheek."""
        return -self.nat_pitch / 2 - self.cheek_gap - self.cheek_w / 2

    @property
    def beam_len(self) -> float:
        """From cheek centre to cheek centre."""
        return self.span + 2 * self.cheek_gap + self.cheek_w

    @property
    def carriage_reach(self) -> tuple[float, float]:
        """Lowest and highest carriage centre on the beam."""
        return self.beam_start + self.carriage_w / 2, self.beam_start + self.beam_len - self.carriage_w / 2

    @property
    def travel(self) -> float:
        """Carriage travel: lowest to highest key centre."""
        return self.keys_list[-1]["x"] - self.keys_list[0]["x"]

    def check(self) -> list[str]:
        """Things that do not fit, in words."""
        out = []
        lo, hi = self.carriage_reach
        if lo > self.keys_list[0]["x"] or hi < self.keys_list[-1]["x"]:
            out.append(f"the carriage cannot reach the outer keys (reach {lo:.1f} to {hi:.1f}, keys "
                       f"{self.keys_list[0]['x']:.1f} to {self.keys_list[-1]['x']:.1f}): cheeks too narrow "
                       "for a carriage this wide")
        module_back = self.sharp_press_y + 21
        if module_back > self.belt_y - 4:
            out.append(f"the sharp module (back edge {module_back:.0f}) is too close to the belt ({self.belt_y:.0f})")
        if self.natural_press_y - 21 < -10:
            out.append("the natural module overhangs the front of the keys by more than 10 mm")
        # Over-centre stop: the boss must meet the lug's side face, not miss it or hit the disc.
        stop_r = self.disc_r + 3.5
        reach = stop_r * math.cos(math.asin((LUG_W / 2 + STOP_D / 2) / stop_r))
        if not self.disc_r <= reach <= self.disc_r + 4.5:
            out.append(f"the stop boss meets the lug at radius {reach:.1f}, off the lug ({self.disc_r:g} to {self.disc_r + 4.5:g})")
        if not 2.0 <= self.over_centre_deg <= 15.0:
            out.append(f"over_centre_deg {self.over_centre_deg:g} is outside 2 to 15: the hold is too weak or the release too slow")
        # Homing turns the crank back to the index: the tip must stay off the key.
        drop = self.crank_r * (1 - math.cos(math.radians(self.index_deg)))
        if drop >= self.rest_gap - 1.0:
            out.append(f"homing lowers the tip {drop:.1f} mm, too close to the {self.rest_gap:g} mm rest gap")
        if not -55.0 <= self.index_deg <= -10.0:
            out.append(f"index_deg {self.index_deg:g} is outside -55 to -10 (the Hall block stops the lug near -59)")
        return out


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


def clean_for_export(m, grid=1e-4):
    """Snap vertices to a 0.1 micron grid, weld them and drop degenerate faces.

    Booleans can leave seam vertices that differ only by float noise and sliver
    triangles. trimesh welds those when it checks `is_watertight`, but the STL
    keeps them, so a strict reader (MakerCraft's project-inspect, some slicers)
    sees open or non-manifold edges. Cleaning here makes the file match the check.
    """
    m = m.copy()
    m.vertices = np.round(np.asarray(m.vertices) / grid) * grid
    m.merge_vertices()
    m.update_faces(m.nondegenerate_faces())
    m.update_faces(m.unique_faces())
    m.remove_unreferenced_vertices()
    return m


def strict_stl_problems(path) -> dict:
    """Re-read an STL exactly as written (float32, no welding) and count bad edges."""
    raw = trimesh.load(path, process=False)
    tri = np.asarray(raw.triangles, dtype=np.float32)
    degenerate = int(sum(1 for a, b, c in tri if (a == b).all() or (b == c).all() or (a == c).all()))
    edges = {}
    for t in tri:
        pts = [tuple(v) for v in t]
        for i in range(3):
            e = tuple(sorted((pts[i], pts[(i + 1) % 3])))
            edges[e] = edges.get(e, 0) + 1
    open_edges = sum(1 for c in edges.values() if c == 1)
    non_manifold = sum(1 for c in edges.values() if c > 2)
    bad = {k: v for k, v in (("degenerate", degenerate), ("open_edges", open_edges),
                             ("non_manifold_edges", non_manifold)) if v}
    return bad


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


SCREW_OUT = 8.0  # the M8 height screw sits this far outside the beam end (clear of the wheels)


def foot(p: P):
    """A loose pad the height screw stands in: felt underneath, a felt-lined lip down the outside
    of the cheek so the rig cannot drift sideways. The screw socket is blind, so the screw can
    never be turned through onto the console. Print one as is and one mirrored.
    Coordinates: x = 0 at the screw, the cheek centre is SCREW_OUT inwards (negative x)."""
    t = 8.0
    cheek_in = -SCREW_OUT - p.cheek_w / 2
    cheek_out = -SCREW_OUT + p.cheek_w / 2
    x0, x1 = cheek_in + 3.0, cheek_out + 6.0
    d = 60.0
    base = box(x1 - x0, d, t, (x0, -d / 2, 0))
    lip = box(6.0, d, 22.0, (cheek_out, -d / 2, -22.0 + 0.01))
    boss = cyl(20, 16, (0, 0, t - 0.01))
    part = union(base, lip, boss)
    felt = box(x1 - x0 - 6 - 2, d - 4, 1.6, (x0 + 1, -d / 2 + 2, -0.01))
    lip_felt = box(1.6, d - 4, 20, (cheek_out - 0.01, -d / 2 + 2, -21.0))
    socket = cyl(8.6, 30, (0, 0, 4.0))  # blind: 4 mm of plastic stays under the screw tip
    return diff(part, felt, lip_felt, socket)


def beam_end(p: P, motor: bool):
    """One part per beam end, bolted with M5 into the profile's tapped centre bore. It carries
    the M8 height screw over the key cheek, and outboard the X motor (left) or the idler (right),
    with the belt in line with the carriage's clamps. Local: x = 0 at the beam end, x < 0
    outboard, y = 0 on the beam centre line (y < 0 towards the player), z = 0 on the beam axis."""
    plate = box(8, 20, 20, (-8, -10, -10))
    web = box(8, 20, 30, (-8, -10, -40))
    shelf = box(26, 20, 8, (-SCREW_OUT - 13, -10, -40))
    belt_dy = p.belt_y - p.beam_y  # about -35
    mz = 27.0  # pulley axis above the beam axis: the top belt run meets the clamps
    mx = -8 - 2 - 21  # motor or idler centre, outboard
    face_y = belt_dy + 12  # motor face behind the belt line
    side = box(56, 6, 62, (mx - 25, face_y, -10))
    link = box(8, -belt_dy - 10 + 12, 20, (-8, face_y, -10))
    part = union(plate, web, shelf, side, link)
    cuts = [cyl(5.4, 10, (-9, 0, 0), axis="x"), cyl(9.5, 6, (-14, 0, 0), axis="x")]
    cuts += [cyl(8.6, 12, (-SCREW_OUT, 0, -42)), hexagon(13.4, 6.8, (-SCREW_OUT, 0, -32 - 6.8 + 0.01))]
    if motor:
        cuts.append(cyl(22.4, 10, (mx, face_y - 1, mz), axis="y"))
        for dx in (-15.5, 15.5):
            for dz in (-15.5, 15.5):
                cuts.append(cyl(3.4, 10, (mx + dx, face_y - 1, mz + dz), axis="y"))
        cuts += [cyl(2.2, 10, (sx, face_y - 1, -4), axis="y") for sx in (-2, -2 - 9.5)]  # end-stop switch
    else:
        cuts.append(union(cyl(5.4, 10, (mx - 5, face_y - 1, mz), axis="y"), cyl(5.4, 10, (mx + 5, face_y - 1, mz), axis="y"),
                          box(10, 10, 5.4, (mx - 5, face_y - 1, mz - 2.7))))
    return diff(part, *cuts)


def carriage(p: P):
    """Plate in front of the beam on four V-wheels (M5 upper holes, 7.2 mm lower holes for the
    eccentric spacers), two belt clamps on its front face, and an arm on top that reaches forward
    over both press positions. Local: plate y 0 (front) to 6 (back, towards the beam), z = 0 on
    the beam axis, x = 0 at the plunger axis."""
    w, h, t = p.carriage_w, p.carriage_h, 6.0
    plate = box(w, t, h, (-w / 2, 0, -h / 2))
    rows = 39.0  # wheel centre distance for mini V-wheels on 2020; the eccentric spacers take up slack
    cuts = []
    for sx in (-25, 25):
        cuts.append(cyl(5.3, t + 2, (sx, -1, rows / 2), axis="y"))
        cuts.append(cyl(7.2, t + 2, (sx, -1, -rows / 2), axis="y"))
    clamps = []
    belt_z = 34.0
    for sx in (-28, 28):
        clamps.append(box(14, 14, 12, (sx - 7, -14 + 0.01, belt_z - 6)))
        cuts.append(box(16, 7.0, 1.8, (sx - 8, -10.5, belt_z - 0.9)))  # belt slot, teeth down
        cuts.append(cyl(3.2, 14, (sx, -7, belt_z - 7)))  # M3 clamping screw, vertical
    to_local = lambda y: y - p.plate_front_y  # noqa: E731
    front = to_local(p.natural_press_y - 21 - 4)
    arm = box(40, t - front, 8, (-20, front, h / 2 - 8))
    for y in (p.natural_press_y, p.sharp_press_y):
        ya = to_local(y)
        for dy in (-12, 12):
            cuts.append(cyl(3.4, 12, (0, ya + dy - 6, h / 2 - 10)))
            cuts.append(cyl(3.4, 12, (0, ya + dy + 6, h / 2 - 10)))
            cuts.append(box(3.4, 12, 12, (-1.7, ya + dy - 6, h / 2 - 10)))
    return diff(union(plate, *clamps, arm), *cuts)


LUG_W = 6.0  # crank lug width
STOP_D = 6.0  # stop boss diameter


def stop_boss_deg(p: P) -> float:
    """Angle of the stop boss centre (clockwise from the top) at which the lug's side face touches
    the boss exactly when the pin is over_centre_deg past bottom dead centre."""
    stop_r = p.disc_r + 3.5
    return p.over_centre_deg + math.degrees(math.asin((LUG_W / 2 + STOP_D / 2) / stop_r))


def magnet_offset_deg(p: P) -> float:
    """Where the magnet sits on the disc, clockwise from the pin: the Hall switch is at 90 deg."""
    return 90.0 - p.index_deg


def module_plate(p: P):
    """Plunger module body. The motor bolts to the back (+y) of the plate; in front of it come the
    hub and crank disc (y -1 to -15) and then the yoke (y -16 to -26) in one tall guide at the
    bottom. A boss on the plate stops the crank's lug just past bottom dead centre. The index Hall
    switch sits at the side of the disc. A flange on top, with M3 nut traps, hangs the module
    from the arm (turned 90 degrees, so the motor points sideways)."""
    t = 5.0
    H = p.module_plate_h
    cz = H / 2
    plate = box(42, t, H, (-21, 0, 0))
    guide = box(24, 30 + 0.01, 20, (-12, -30, 0))
    flange = box(42, 30, 5, (-21, -25 + 0.01, H - 0.01))
    hall = box(3.5, 17, 14, (p.disc_r + 1.5, -16.5, cz - 7))
    stop_r = p.disc_r + 3.5  # boss edge 0.5 mm outside the rim; the lug (to r + 4) still lands on it
    ang = math.radians(stop_boss_deg(p))
    stop = cyl(STOP_D, 15.0 + 0.01, (stop_r * math.sin(ang), 0.01, cz + stop_r * math.cos(ang)), axis="y")
    stop.apply_translation((0, -15.0, 0))
    part = union(plate, guide, flange, hall, stop)
    cuts = [box(10.6, 10.6, 22, (-5.3, -26.3, -1))]
    cuts += nema17_face(0, cz, 0, t)
    cuts += [cyl(3.4, 12, (dx, -21, H - 3)) for dx in (-12, 12)]
    cuts += [hexagon(6.0, 2.6, (dx, -21, H - 0.01)) for dx in (-12, 12)]
    cuts.append(box(1.8, 4.6, 5.4, (p.disc_r + 1.49, -14.3, cz - 2.7)))  # TO-92, face towards the rim
    cuts.append(box(1.6, 4.6, 8, (p.disc_r + 1.49, -14.3, cz + 2.6)))  # legs up
    return diff(part, *cuts)


def module_spacer(p: P):
    """Hangs the natural module lower than the sharp one by the sharp height."""
    return diff(box(42, 30, p.sharp_h, (-21, -25, 0)), *[cyl(3.4, p.sharp_h + 2, (dx, -21, -1)) for dx in (-12, 12)])


def crank_disc(p: P):
    """Crank on the motor shaft (5 mm D-shaft, M3 grub screw in the hub). The pin is an M3
    shoulder screw with a 4 mm shoulder at crank_r; the index magnet (4 x 2 mm) sits in the rim,
    placed so that it faces the Hall switch when the pin is at index_deg; the lug opposite the pin lands on the plate's stop boss just past bottom dead
    centre. Printed face down; mounted hub towards the motor."""
    d, t = 2 * p.disc_r, 6.0
    disc = cyl(d, t, (0, 0, 0))
    hub = cyl(12, 8, (0, 0, t - 0.01))
    lug = box(LUG_W, 4.5, t, (-LUG_W / 2, -p.disc_r - 4.0, 0))
    part = union(disc, hub, lug)
    shaft = diff(cyl(5.2, 30, (0, 0, -1)), box(10, 10, 30, (-5, 2.0, -1)))
    grub = cyl(2.8, 10, (0, 0, t + 4), axis="y")
    pin = cyl(2.6, 20, (0, p.crank_r, -1))
    magnet = cyl(4.3, 3.0, (0, p.disc_r - 2.6, t / 2), axis="y")
    # Seen from the disc side (hub towards the motor), clockwise on the module is anticlockwise
    # about the disc's own +z, so a positive rotation puts the magnet clockwise from the pin.
    magnet.apply_transform(trimesh.transformations.rotation_matrix(math.radians(magnet_offset_deg(p)), (0, 0, 1)))
    return diff(part, shaft, grub, pin, magnet)


def yoke(p: P):
    """Scotch yoke: a 10 mm square bar sliding in the guide, ending in a window frame whose slot
    takes the crank pin's 4 mm shoulder; a bore at the bottom for the sprung tip."""
    zs = p.yoke_slot_from_bottom
    fw, fh = p.frame_half_w, p.frame_half_h
    bar = box(10, 10, zs - fh + 0.01, (-5, -5, 0))
    frame = box(2 * fw, 10, 2 * fh, (-fw, -5, zs - fh))
    slot = box(2 * (p.crank_r + p.pin_d / 2 + 0.5), 12, p.pin_d + 0.2, (-(p.crank_r + p.pin_d / 2 + 0.5), -6, zs - (p.pin_d + 0.2) / 2))
    bore = cyl(6.3, p.yoke_bore + 1, (0, 0, -1))
    cross = cyl(2.2, 12, (0, -6, p.yoke_pin_z), axis="y")
    return diff(union(bar, frame), slot, bore, cross)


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
    bx0, bx1 = p.beam_start, p.beam_start + p.beam_len
    for side, bend in ((-1, bx0), (1, bx1)):
        cx = bend - p.cheek_w / 2  # cheek left edge; the beam end is over the cheek centre
        ax.add_patch(plt.Rectangle((cx, -60), p.cheek_w, 75, fc=WOOD, ec=INK, lw=0.6))
        sx = bend - side * SCREW_OUT  # screw, outboard of the beam end
        lip_x = cx - 6 if side < 0 else cx + p.cheek_w
        ax.add_patch(plt.Rectangle((cx + 3 if side < 0 else cx - 3, 15), p.cheek_w, 8, fc=PRINT, ec=INK, lw=0.5))
        ax.add_patch(plt.Rectangle((lip_x, -7), 6, 22, fc=PRINT, ec=INK, lw=0.5))
        ax.add_patch(plt.Rectangle((sx - 10, 23), 20, 16, fc=PRINT, ec=INK, lw=0.5))
        ax.plot([sx, sx], [28, p.beam_z - 32], color=STEEL, lw=2.5)
        ax.add_patch(plt.Rectangle((sx - 13, p.beam_z - 40), 26, 8, fc=PRINT, ec=INK, lw=0.5))
        mx = bend - side * 31
        ax.add_patch(plt.Rectangle((mx - 21, p.beam_z + 6), 42, 42, fc="#555555" if side < 0 else "none", ec=INK, lw=0.5))
        ax.text(mx, p.beam_z + 52, "X motor + end-stop" if side < 0 else "belt idler", ha="center", fontsize=6)
    ax.add_patch(plt.Rectangle((bx0, p.beam_z - 10), p.beam_len, 20, fc=ALU, ec=INK, lw=0.7))
    ax.text(bx0 + 150, p.beam_z - 3, f"2020 beam, {p.beam_len:.0f} long, cheek centre to cheek centre", ha="center", fontsize=7)
    # carriage over a key (middle C region)
    kc = p.keys_list[min(24, p.keys - 1)]
    cx = kc["x"]
    ax.add_patch(plt.Rectangle((cx - p.carriage_w / 2, p.beam_z - p.carriage_h / 2), p.carriage_w, p.carriage_h, fc=PRINT, ec=INK, lw=0.6, alpha=0.8))
    pb = p.plate_bottom_z(0)
    ax.add_patch(plt.Rectangle((cx - 21, pb), 42, p.module_plate_h, fc=PRINT, ec=INK, lw=0.5, alpha=0.6))
    ax.add_patch(plt.Circle((cx, pb + p.module_plate_h / 2), 16, fc="none", ec=INK, lw=0.6))
    ax.add_patch(plt.Rectangle((cx - 5, p.rest_gap + p.tip_foot + p.tip_travel), 10, pb - p.rest_gap - p.tip_foot - p.tip_travel, fc=PRINT, ec=INK, lw=0.6))
    ax.add_patch(plt.Rectangle((cx - 7, p.rest_gap), 14, p.tip_foot, fc=STEEL, ec=INK, lw=0.5))
    ax.text(cx, p.beam_z + p.carriage_h / 2 + 4, f"carriage over {kc['name']}", fontsize=7, ha="center")
    ax.annotate("", (p.keys_list[0]["x"], p.beam_z + 62), (p.keys_list[-1]["x"], p.beam_z + 62),
                arrowprops=dict(arrowstyle="<->", color=INK, lw=0.6))
    ax.text(bx0 + p.beam_len / 2, p.beam_z + 66, f"carriage travel {p.travel:.0f} (lowest to highest key centre)",
            ha="center", fontsize=7)
    dim_h(ax, x0, x0 + p.span, -40, f"manual {p.span:.0f} ({p.naturals} naturals x {p.nat_pitch:.2f})")
    dim_h(ax, bx0, bx0 + p.beam_len, p.beam_z + 80, f"beam {p.beam_len:.0f}")
    dim_v(ax, bx0 + p.beam_len + 40, 0, p.beam_z, f"beam centre {p.beam_z:g} above the naturals")
    ax.text(x0 + p.span / 2, -80, "Nothing is screwed, glued or taped to the console: the rig rests on felt, "
            "and a felt-lined lip outside each cheek keeps it from drifting.", ha="center", fontsize=8)
    for k in p.keys_list[::12]:
        ax.text(k["x"], -28, f"{k['name']} ({k['midi']})", ha="center", fontsize=6)
    ax.set_xlim(bx0 - 100, bx0 + p.beam_len + 200)
    ax.set_ylim(-100, p.beam_z + 110)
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
    ax.add_patch(plt.Rectangle((p.natural_press_y - 25, p.arm_underside_z), p.plate_front_y + 6 - p.natural_press_y + 25, 8, fc=PRINT, ec=INK, lw=0.5))
    ax.text(p.natural_press_y - 20, p.arm_underside_z + 12, "carriage arm (slotted: +-6 mm in y); modules turned 90 degrees, motors sideways", fontsize=6.5)
    # carriage plate in front of the beam (V-wheels between), belt clamps on its front face
    ax.add_patch(plt.Rectangle((p.plate_front_y, p.beam_z - p.carriage_h / 2), 6, p.carriage_h, fc=PRINT, ec=INK, lw=0.5))
    ax.add_patch(plt.Rectangle((p.plate_front_y - 14, p.beam_z + 28), 14, 12, fc=PRINT, ec=INK, lw=0.5))
    ax.plot([p.belt_y], [p.beam_z + 34], marker="s", color="#333333", ms=3)
    ax.text(p.belt_y - 2, p.beam_z + 30, "belt", fontsize=6, ha="left")
    for y, ztop, label, spacer in ((p.natural_press_y, 0.0, "natural module", True), (p.sharp_press_y, p.sharp_h, "sharp module", False)):
        pb = p.plate_bottom_z(ztop)
        ax.add_patch(plt.Rectangle((y - 21, pb), 42, p.module_plate_h, fc=PRINT, ec=INK, lw=0.5, alpha=0.6))
        ax.add_patch(plt.Rectangle((y - 21, pb + p.module_plate_h), 42, 5, fc=PRINT, ec=INK, lw=0.5))
        if spacer:
            ax.add_patch(plt.Rectangle((y - 21, pb + p.module_plate_h + 5), 42, p.sharp_h, fc="#cfe3f1", ec=INK, lw=0.5))
        ax.add_patch(plt.Circle((y, pb + p.module_plate_h / 2), p.disc_r, fc="none", ec=INK, lw=0.5))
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
    dim_h(ax, 0, p.belt_y, -86, f"belt {p.belt_y:.0f}")
    dim_v(ax, -15, 0, p.beam_z, f"{p.beam_z:g}", side="left")
    ax.text(0, -100, f"Stroke {p.stroke:g} = rest gap {p.rest_gap:g} + key dip {p.key_dip:g} + tip spring preload "
            f"{p.tip_preload:g}; crank radius {p.crank_r:g}. The sharp module hangs {p.sharp_h:g} higher than the natural one.\n"
            "Needs about 150 mm of free height above the keys, back to the beam (y about 150): fine on a top manual "
            "or a single manual; under an overhanging upper manual use a coupler or the robot arm.", fontsize=7.5, va="top")
    ax.set_xlim(-60, 230)
    ax.set_ylim(-130, p.arm_underside_z + 40)
    ax.set_aspect("equal")
    ax.axis("off")
    fig.subplots_adjust(left=0.02, right=0.98, top=0.92, bottom=0.03)
    return fig


def sheet_module(p: P):
    fig, ax = plt.subplots(figsize=(16.54, 11.69))
    title_block(fig, "plunger module (scotch yoke, over-centre hold)", p, "3 of 3: module")
    H = p.module_plate_h
    cz = H / 2
    fw, fh = p.frame_half_w, p.frame_half_h
    oc = p.over_centre_deg
    # Three states: key up (pin at top), key down (pin just past the bottom, lug on the stop),
    # and the index position (pin at the side, magnet passing the Hall switch).
    states = ((90.0, "key up: top dead centre"), (-90.0 - oc, f"key down: {oc:g} deg past bottom,\nlug resting on the stop"),
              (90.0 - p.index_deg, f"index: magnet at the Hall switch,\npin {-p.index_deg:g} deg before top dead centre"))
    for i, (ang, name) in enumerate(states):
        ox = i * 150
        ax.add_patch(plt.Rectangle((ox - 21, 0), 42, H, fc=PRINT, ec=INK, lw=0.7, alpha=0.4))
        ax.add_patch(plt.Rectangle((ox - 12, 0), 24, 20, fc=PRINT, ec=INK, lw=0.6))
        ax.add_patch(plt.Rectangle((ox - 21, H), 42, 5, fc=PRINT, ec=INK, lw=0.6))
        ax.add_patch(plt.Circle((ox, cz), p.disc_r, fc="#e0e0e0", ec=INK, lw=0.6))
        a = math.radians(ang)
        px, pz = ox + p.crank_r * math.cos(a), cz + p.crank_r * math.sin(a)
        ax.add_patch(plt.Circle((px, pz), p.pin_d / 2, fc=STEEL, ec=INK, lw=0.4))
        # magnet on the rim (clockwise from the pin by the index offset), lug opposite the pin
        ma = a - math.radians(magnet_offset_deg(p))
        ax.add_patch(plt.Circle((ox + (p.disc_r - 1.5) * math.cos(ma), cz + (p.disc_r - 1.5) * math.sin(ma)), 1.6, fc="#c62828", ec="none"))
        la = a + math.pi
        ax.add_patch(plt.Circle((ox + (p.disc_r + 2) * math.cos(la), cz + (p.disc_r + 2) * math.sin(la)), 2.5, fc="#555555", ec=INK, lw=0.4))
        # stop boss, clockwise from the top
        sa = math.radians(90 - stop_boss_deg(p))
        ax.add_patch(plt.Circle((ox + (p.disc_r + 3.5) * math.cos(sa), cz + (p.disc_r + 3.5) * math.sin(sa)), 3, fc="#7a7a7a", ec=INK, lw=0.4))
        # Hall switch at the side (3 o'clock)
        ax.add_patch(plt.Rectangle((ox + p.disc_r + 1.5, cz - 2.7), 1.6, 5.4, fc="black"))
        # yoke with its window frame
        ybot = pz - p.yoke_slot_from_bottom
        ax.add_patch(plt.Rectangle((ox - 5, ybot), 10, p.yoke_slot_from_bottom - fh, fc="none", ec=INK, lw=0.8))
        ax.add_patch(plt.Rectangle((ox - fw, pz - fh), 2 * fw, 2 * fh, fc="none", ec=INK, lw=0.8))
        sl = p.crank_r + p.pin_d / 2 + 0.5
        ax.add_patch(plt.Rectangle((ox - sl, pz - (p.pin_d + 0.2) / 2), 2 * sl, p.pin_d + 0.2, fc="white", ec=INK, lw=0.4))
        pressed = i == 1
        tip_e = -p.tip_foot - (p.tip_reserve if pressed else p.tip_travel)
        ax.add_patch(plt.Rectangle((ox - 7, ybot + tip_e), 14, p.tip_foot, fc=STEEL, ec=INK, lw=0.4))
        ax.add_patch(plt.Rectangle((ox - 3, ybot + tip_e + p.tip_foot), 6, p.tip_stem, fc="none", ec=STEEL, lw=0.6, ls="--"))
        ax.text(ox, -85, name, ha="center", va="top", fontsize=7)
    dim_v(ax, -32, cz - p.crank_r, cz + p.crank_r, f"stroke {p.stroke:g}", side="left")
    ax.text(-40, H + 22,
            "Key up: the pin is straight above the shaft and nothing pushes on it. Key down: the motor turns half a turn and "
            f"{oc:g} degrees more, until the lug opposite the pin\n"
            "rests on the stop boss. Just past the bottom, the key's spring pushes the crank further round, against the stop: "
            "the hold is mechanical and needs no current,\n"
            "so the driver is switched off and the module is silent. Each press ends on the stop, so missed steps cannot add up. "
            "Release turns back the same way it came.\n"
            f"Tip: {p.tip_foot:g} mm felt foot on a {p.tip_stem:g} mm stem, slides {p.tip_travel:g} mm against a 5 x 25 mm spring "
            f"in the yoke's {p.yoke_bore:g} mm bore ({p.tip_preload:g} mm preload with the key down, {p.tip_reserve:g} mm reserve); "
            f"M2 pin {p.yoke_pin_z:g} mm up the yoke.", fontsize=7.5)
    ax.text(420, cz, "Printed: module_plate, crank_disc, yoke, tip;\nmodule_spacer under the natural module only.\n"
            "Bought: pancake NEMA 17 (about 20 mm long,\n20 mm shaft), M3 shoulder screw with a 4 mm\nshoulder as crank pin, "
            "M2 x 12 retaining pin,\n5 x 25 mm compression spring, DRV5023AJ\nindex switch, 4 x 2 mm magnet.", fontsize=8, va="center")
    ax.set_xlim(-60, 560)
    ax.set_ylim(-110, H + 60)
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
        ("printed", "end_motor.stl", 1, "", "left beam end: height screw, X motor, end-stop"),
        ("printed", "end_idler.stl", 1, "", "right beam end: height screw, belt idler"),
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
        ("buy", "M8 screw 80 mm + lock nut", 2, "", "height adjustment; the tip stands in the foot's blind socket"),
        ("buy", "microswitch with lever", 1, "", "X end-stop"),
        ("buy", "DRV5023AJ Hall switch + 4 x 2 mm magnet", 2, "", "crank index"),
        ("buy", "M3 shoulder screw, 4 mm shoulder x 16", 2, "", "crank pins"),
        ("buy", "M2 x 12 pin or screw", 2, "", "tip retainers"),
        ("buy", "compression spring 5 mm OD x 25 mm", 2, "", "tip springs: choose by key weight"),
        ("buy", "Raspberry Pi Pico", 1, "", ""),
        ("buy", "TMC2209 driver board (step/dir)", 3, "", "StealthChop, quiet"),
        ("buy", "12 V 2 A power supply, 5.5/2.1 jack", 1, "", "also powers the Pico through a 5 V regulator"),
        ("buy", "5 V buck regulator + Schottky diode", 1, "", "12 V to the Pico's VSYS"),
        ("buy", "10 k resistor", 3, "", "EN pull-ups: drivers stay off while the Pico boots"),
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
        "end_motor": beam_end(p, True),
        "end_idler": beam_end(p, False),
        "carriage": carriage(p),
        "module_plate": module_plate(p),
        "module_spacer": module_spacer(p),
        "crank_disc": crank_disc(p),
        "yoke": yoke(p),
        "tip": tip(p),
        "case_base": base,
        "case_lid": lid,
    }
    problems = p.check()
    for msg in problems:
        print(f"WARNING: {msg}")
    for name in list(parts):
        mesh = parts[name]
        assert mesh.is_watertight, f"{name} is not watertight"
        assert mesh.body_count == 1, f"{name} falls apart into {mesh.body_count} pieces"
        mesh = clean_for_export(mesh)
        parts[name] = mesh
        path = out / "stl" / f"{name}.stl"
        mesh.export(path)
        bad = strict_stl_problems(path)
        assert not bad, f"{name}.stl fails the exact closed-solid check: {bad}"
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
