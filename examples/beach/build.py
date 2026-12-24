"""Builds the beach platformer set through the `ochre` CLI.

    python examples/beach/build.py [object ...]

Writes `<object>.ochre` beside this file and `out/beach/<object>/` with the FBX and its textures.
"""

import json
import math
import os
import random
import shutil
import struct
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
OCHRE = ROOT / "target" / "release" / "ochre.exe"
OUT = ROOT / "out" / "beach"

WHITE = [0.96, 0.95, 0.93]
PINK = [0.95, 0.55, 0.52]
CORAL = [0.93, 0.38, 0.3]
RED = [0.8, 0.16, 0.17]
NAVY = [0.11, 0.17, 0.38]
INK = [0.07, 0.07, 0.11]
SAND = [0.85, 0.62, 0.33]
WET = [0.66, 0.44, 0.22]
DRY = [0.93, 0.74, 0.45]
SEA = [0.05, 0.47, 0.55]
FOAM = [0.75, 0.93, 0.92]
WOOD = [0.6, 0.39, 0.2]
WOOD_DARK = [0.34, 0.2, 0.1]
TIN = [0.33, 0.66, 0.7]
RUST = [0.62, 0.3, 0.16]
YELLOW = [0.98, 0.79, 0.12]
CORN = [0.99, 0.82, 0.22]
LEAF = [0.35, 0.55, 0.19]
CRAB = [0.86, 0.26, 0.12]
STAR = [0.95, 0.46, 0.16]


class Model:
    """The commands of one object; every name starts with the object's."""

    def __init__(self, name):
        self.name = name
        self.commands = []
        self.materials = {}

    def material(self, key, color, roughness=0.8):
        name = f"{self.name}_{key}"
        if name not in self.materials:
            self.materials[name] = {"type": "add_material", "name": name, "color": color, "roughness": roughness}
        return name

    def add(self, shape, part, color, rotation=None, smooth=False, roughness=0.8, **fields):
        name = f"{self.name}_{part}"
        key = "_".join(str(round(c * 100)) for c in color)
        material = self.material(key, color, roughness)
        self.commands.append({"type": f"add_{shape}", "name": name, "material": material, **fields})
        if rotation:
            self.commands.append({"type": "set_part_transform", "name": name, "rotation": rotation})
        if smooth:
            self.commands.append({"type": "set_part_smooth", "name": name, "smooth": True})
        return name

    def fill(self, part, color, faces=None):
        command = {"type": "paint_fill", "name": part, "color": color}
        if faces is not None:
            command["faces"] = faces
        self.commands.append(command)

    def brush(self, part, color, points, radius, softness=0.0):
        self.commands.append(
            {"type": "paint_brush", "name": part, "color": color, "points": points, "radius": radius, "softness": softness}
        )

    def mirror(self, part, new_part):
        self.commands.append({"type": "mirror_part", "name": part, "new_name": new_part})

    def bind(self, part, bone):
        self.commands.append({"type": "set_part_bone", "name": part, "bone": bone})


def at(position):
    return {"position": position, "rotation": [0, 0, 0], "scale": [1, 1, 1]}


def revolve_point(profile, y, degrees, lift=1.0):
    """The point on a turned surface at height `y`, `degrees` from +Z toward +X."""
    for (r0, y0), (r1, y1) in zip(profile, profile[1:]):
        if y0 <= y <= y1:
            r = (r0 + (r1 - r0) * (y - y0) / ((y1 - y0) or 1)) * lift
            a = math.radians(degrees)
            return [round(r * math.sin(a), 4), y, round(r * math.cos(a), 4)]
    raise ValueError(y)


def band(index, segments, columns=None):
    return [index * segments + j for j in (range(segments) if columns is None else columns)]


def monster(m):
    seg = 16
    body_profile = [
        [0, 0.15], [0.2, 0.18], [0.27, 0.25], [0.3, 0.32], [0.315, 0.39], [0.31, 0.52],
        [0.29, 0.66], [0.25, 0.78], [0.18, 0.88], [0.09, 0.945], [0, 0.96],
    ]
    body = m.add("revolved", "body", WHITE, profile=body_profile, segments=seg, smooth=True)
    m.fill(body, WHITE)
    for index, color in enumerate([RED, RED, NAVY, RED]):
        m.fill(body, color, band(index, seg))
    for side in (-1, 1):
        cheek = revolve_point(body_profile, 0.56, 31 * side)
        m.brush(body, PINK, [cheek], 0.055, 0.6)
        brow = [revolve_point(body_profile, y, a * side) for y, a in ((0.79, 12), (0.81, 21), (0.79, 30))]
        m.brush(body, NAVY, brow, 0.01)
    mouth = [revolve_point(body_profile, y, a) for y, a in ((0.555, -13), (0.52, -6), (0.51, 0), (0.52, 6), (0.555, 13))]
    m.brush(body, INK, mouth, 0.013)
    m.brush(body, CORAL, [revolve_point(body_profile, 0.595, 0)], 0.028, 0.3)

    eye = m.add("sphere", "eye_l", INK, radius=0.063, segments=12, rings=8, position=[0.112, 0.675, 0.255],
                smooth=True, roughness=0.35)
    m.fill(eye, INK)
    m.brush(eye, WHITE, [[0.022, 0.026, 0.054]], 0.022)
    m.brush(eye, WHITE, [[-0.022, -0.02, 0.055]], 0.009)
    m.mirror(eye, "monster_eye_r")

    horn = m.add("cone", "horn_l", CORAL, radius=0.058, height=0.17, segments=10, position=[0.13, 0.95, 0],
                 rotation=[0, 0, -24])
    m.fill(horn, CORAL)
    m.brush(horn, YELLOW, [[0, 0.085, 0]], 0.05, 0.5)
    m.mirror(horn, "monster_horn_r")

    arm = m.add("capsule", "arm_l", WHITE, radius=0.066, height=0.3, segments=10, rings=3,
                position=[0.345, 0.45, 0], rotation=[0, 0, 28], smooth=True)
    m.fill(arm, WHITE)
    m.brush(arm, PINK, [[0, -0.15, 0]], 0.085, 0.4)
    m.mirror(arm, "monster_arm_r")

    foot = m.add("capsule", "foot_l", WHITE, radius=0.088, height=0.27, segments=10, rings=3,
                 position=[0.145, 0.088, 0.045], rotation=[90, 0, 0], smooth=True)
    m.fill(foot, WHITE)
    for x in (-0.035, 0.035):
        m.brush(foot, PINK, [[x, 0.125, -0.02]], 0.028, 0.2)
    m.mirror(foot, "monster_foot_r")


BONES = [
    ("Hips", None, [0, 0.24, 0]),
    ("Body", "Hips", [0, 0.34, 0]),
    ("Arm_L", "Body", [0.285, 0.565, 0]),
    ("Arm_R", "Body", [-0.285, 0.565, 0]),
    ("Foot_L", "Hips", [0.145, 0.15, 0]),
    ("Foot_R", "Hips", [-0.145, 0.15, 0]),
]


def pose(hips=0.0, body=0.0, lean=0.0, roll=0.0, arm=(0, 0), arm_r=None, foot_l=(0, 0, 0), foot_r=(0, 0, 0)):
    """`arm` is (forward swing, raise) in degrees; a foot is (lift, step forward, toes down)."""
    right = arm if arm_r is None else arm_r
    return {
        "Hips": {"translation": [0, hips, 0]},
        "Body": {"translation": [0, body, 0], "rotation": [lean, 0, roll]},
        "Arm_L": {"rotation": [-arm[0], 0, arm[1]]},
        "Arm_R": {"rotation": [-right[0], 0, -right[1]]},
        "Foot_L": {"translation": [0, foot_l[0], foot_l[1]], "rotation": [foot_l[2], 0, 0]},
        "Foot_R": {"translation": [0, foot_r[0], foot_r[1]], "rotation": [foot_r[2], 0, 0]},
    }


CLIPS = {
    "idle": (2.0, True, [
        (0.0, pose()),
        (1.0, pose(body=-0.022, lean=3, arm=(0, 10))),
    ]),
    "walk": (0.8, True, [
        (0.0, pose(lean=7, arm=(-35, 4), arm_r=(35, 4), foot_l=(0, 0.12, -10), foot_r=(0.01, -0.1, 18))),
        (0.2, pose(hips=0.035, lean=7, roll=-7, arm=(0, 8), foot_l=(0, 0.0, 0), foot_r=(0.09, 0.01, 8))),
        (0.4, pose(lean=7, arm=(35, 4), arm_r=(-35, 4), foot_l=(0.01, -0.1, 18), foot_r=(0, 0.12, -10))),
        (0.6, pose(hips=0.035, lean=7, roll=7, arm=(0, 8), foot_l=(0.09, 0.01, 8), foot_r=(0, 0.0, 0))),
    ]),
    "jump": (0.9, False, [
        (0.0, pose()),
        (0.15, pose(body=-0.08, lean=14, arm=(-40, 15))),
        (0.3, pose(body=0.05, lean=-6, arm=(20, 115), foot_l=(-0.02, 0, 35), foot_r=(-0.02, 0, 35))),
        (0.52, pose(body=0.01, lean=4, arm=(10, 85), foot_l=(0.11, 0.05, -20), foot_r=(0.07, -0.03, 25))),
        (0.72, pose(body=-0.095, lean=12, arm=(15, 35))),
        (0.9, pose()),
    ]),
}


def rig(m):
    for name, parent, head in BONES:
        bone = {"type": "add_bone", "name": name, "head": head}
        if parent:
            bone["parent"] = parent
        m.commands.append(bone)
    for part, bone in [("body", "Body"), ("eye_l", "Body"), ("eye_r", "Body"), ("horn_l", "Body"), ("horn_r", "Body"),
                       ("arm_l", "Arm_L"), ("arm_r", "Arm_R"), ("foot_l", "Foot_L"), ("foot_r", "Foot_R")]:
        m.bind(f"monster_{part}", bone)
    for clip, (length, loop, keys) in CLIPS.items():
        m.commands.append({"type": "add_clip", "name": clip, "length": length, "loop": loop})
        for time, keyed in keys:
            m.commands.append({"type": "set_keyframe", "clip": clip, "time": time, "easing": "ease_in_out", "pose": keyed})


def sand_block(m):
    """2 x 1 x 2 m; tiles along X and Z, stand on its top at 1 m."""
    block = m.add("box", "block", SAND, size=[2, 1, 2], position=[0, 0.5, 0])
    m.fill(block, SAND)
    m.fill(block, DRY, "+y")
    rand = random.Random(3)
    for _ in range(70):
        point = [round(rand.uniform(-0.95, 0.95), 3), 0.5, round(rand.uniform(-0.95, 0.95), 3)]
        m.brush(block, rand.choice([SAND, SAND, WET, WHITE]), [point], round(rand.uniform(0.012, 0.035), 3))
    wave = [round(-1 + i * 0.25, 2) for i in range(9)]
    for sign in (-1, 1):
        for points in ([[x, 0.33 + 0.05 * (i % 2), sign] for i, x in enumerate(wave)],
                       [[sign, 0.33 + 0.05 * (i % 2), x] for i, x in enumerate(wave)]):
            m.brush(block, DRY, points, 0.2)
        for points in ([[x, -0.2 - 0.06 * (i % 2), sign] for i, x in enumerate(wave)],
                       [[sign, -0.2 - 0.06 * (i % 2), x] for i, x in enumerate(wave)]):
            m.brush(block, WET, points, 0.13)
    for _ in range(40):
        side, across, up = rand.choice([-1, 1]), round(rand.uniform(-0.9, 0.9), 3), round(rand.uniform(-0.45, 0.15), 3)
        point = [across, up, side] if rand.random() < 0.5 else [side, up, across]
        m.brush(block, rand.choice([DRY, WOOD]), [point], round(rand.uniform(0.02, 0.045), 3))


def pier(m):
    """A floating platform, 2 x 0.25 x 1 m; its top is at 0.25 m."""
    deck = m.add("box", "deck", WOOD, size=[2, 0.25, 1], position=[0, 0.125, 0])
    m.fill(deck, WOOD)
    for i, x in enumerate((-0.8, -0.4, 0, 0.4, 0.8)):
        if i % 2:
            light = [0.68, 0.46, 0.25]
            m.brush(deck, light, [[x, 0.125, -0.5], [x, 0.125, 0.5]], 0.17)
            for z in (-0.5, 0.5):
                m.brush(deck, light, [[x, 0.125, z], [x, -0.125, z]], 0.17)
    for x in (-0.6, -0.2, 0.2, 0.6):
        m.brush(deck, WOOD_DARK, [[x, 0.125, -0.5], [x, 0.125, 0.5]], 0.018)
        for z in (-0.5, 0.5):
            m.brush(deck, WOOD_DARK, [[x, 0.125, z], [x, -0.125, z]], 0.018)
    for x in (-0.9, -0.7, -0.5, -0.3, -0.1, 0.1, 0.3, 0.5, 0.7, 0.9):
        for z in (-0.38, 0.38):
            m.brush(deck, INK, [[x, 0.125, z]], 0.018)
    for x in (-0.82, 0.82):
        rope = m.add("cylinder", f"rope_{'l' if x > 0 else 'r'}", [0.86, 0.78, 0.55], radius=0.035, height=1.04,
                     segments=8, position=[x, 0.02, 0], rotation=[90, 0, 0])
        m.fill(rope, [0.86, 0.78, 0.55])


def water(m):
    """2 x 0.2 x 2 m of sea; tiles along X and Z."""
    tile = m.add("box", "tile", SEA, size=[2, 0.2, 2], position=[0, 0.1, 0], roughness=0.25)
    m.fill(tile, SEA)
    for x, z, length in [(-0.65, -0.6, 0.35), (0.35, -0.3, 0.45), (-0.2, 0.25, 0.3), (0.55, 0.65, 0.3), (-0.6, 0.7, 0.2)]:
        points = [[x - length / 2, 0.1, z], [x - length / 6, 0.1, z - 0.06], [x + length / 6, 0.1, z - 0.06],
                  [x + length / 2, 0.1, z]]
        m.brush(tile, FOAM, [[round(v, 3) for v in p] for p in points], 0.022, 0.2)


def umbrella(m):
    """The mushroom-shaped beach umbrella."""
    seg = 12
    pole = m.add("cylinder", "pole", TIN, radius=0.05, height=1.75, segments=10, position=[0, 0.875, 0])
    m.fill(pole, TIN)
    cap = m.add("revolved", "cap", WHITE, profile=[[1.0, 1.62], [0.78, 1.86], [0.42, 2.02], [0, 2.09]], segments=seg)
    m.fill(cap, WHITE)
    for index in range(3):
        m.fill(cap, RED, band(index, seg, range(0, seg, 2)))
    m.fill(cap, [0.72, 0.7, 0.66], [3 * seg])
    knob = m.add("sphere", "knob", YELLOW, radius=0.07, segments=8, rings=6, position=[0, 2.12, 0])
    m.fill(knob, YELLOW)


def cabin(m):
    """The level's goal: a tin changing cabin with a flag."""
    walls = [("back", [1.1, 1.45, 0.06], [0, 1.1, -0.5]), ("left", [0.06, 1.45, 1.0], [0.55, 1.1, 0]),
             ("right", [0.06, 1.45, 1.0], [-0.55, 1.1, 0]), ("front", [0.72, 1.45, 0.06], [-0.19, 1.1, 0.5])]
    for part, size, position in walls:
        wall = m.add("box", part, TIN, size=size, position=position, roughness=0.55)
        m.fill(wall, TIN)
        wide = 0 if size[0] > size[2] else 2
        face = 2 - wide
        for side in (-1, 1):
            for height, color, radius in ((0.55, WHITE, 0.09), (-0.68, RUST, 0.07)):
                points = []
                for end in (-1, 1):
                    point = [0.0, height, 0.0]
                    point[wide] = round(end * size[wide] / 2, 3)
                    point[face] = side * size[face] / 2
                    points.append(point)
                m.brush(wall, color, points, radius, 0.15)
    for i, (x, z) in enumerate([(-0.52, -0.47), (0.52, -0.47), (-0.52, 0.47), (0.52, 0.47)]):
        leg = m.add("cylinder", f"leg_{i + 1}", RUST, radius=0.04, height=0.4, segments=8, position=[x, 0.2, z])
        m.fill(leg, RUST)
    pole = m.add("cylinder", "pole", WHITE, radius=0.03, height=1.0, segments=8, position=[0.52, 2.3, -0.47])
    m.fill(pole, WHITE)
    # A thin solid rather than a plane, which Unity would cull from behind.
    flag = m.add(
        "part", "flag", YELLOW,
        vertices=[[0, 0, 0.015], [0.55, -0.17, 0.015], [0, -0.34, 0.015],
                  [0, 0, -0.015], [0.55, -0.17, -0.015], [0, -0.34, -0.015]],
        faces=[[0, 2, 1], [3, 4, 5], [0, 1, 4, 3], [1, 2, 5, 4], [2, 0, 3, 5]],
        transform=at([0.55, 2.77, -0.47]),
    )
    m.fill(flag, YELLOW)
    for z in (0.015, -0.015):
        m.brush(flag, CORAL, [[0.17, -0.17, z]], 0.07)


def crab(m):
    """The hazard."""
    seg = 12
    shell_profile = [[0, 0.09], [0.19, 0.12], [0.24, 0.19], [0.17, 0.27], [0, 0.31]]
    shell = m.add("revolved", "shell", CRAB, profile=shell_profile, segments=seg, smooth=True)
    m.fill(shell, CRAB)
    m.fill(shell, [0.97, 0.72, 0.5], band(0, seg))
    for angle, y in [(150, 0.25), (185, 0.27), (215, 0.23), (120, 0.21), (240, 0.2)]:
        m.brush(shell, [0.62, 0.12, 0.08], [revolve_point(shell_profile, y, angle)], 0.035, 0.3)
    mouth = [revolve_point(shell_profile, y, a) for y, a in ((0.175, -18), (0.158, 0), (0.175, 18))]
    m.brush(shell, INK, mouth, 0.012)

    stalk = m.add("cylinder", "stalk_l", CRAB, radius=0.022, height=0.13, segments=8, position=[0.07, 0.34, 0.11])
    m.fill(stalk, CRAB)
    m.mirror(stalk, "crab_stalk_r")
    eye = m.add("sphere", "eye_l", WHITE, radius=0.047, segments=10, rings=7, position=[0.07, 0.42, 0.11], smooth=True)
    m.fill(eye, WHITE)
    m.brush(eye, INK, [[-0.006, 0, 0.047]], 0.026)
    m.mirror(eye, "crab_eye_r")
    brow = m.add("box", "brow_l", INK, size=[0.1, 0.022, 0.03], position=[0.07, 0.475, 0.13], rotation=[0, 0, 22])
    m.fill(brow, INK)
    m.mirror(brow, "crab_brow_r")

    arm = m.add("capsule", "arm_l", CRAB, radius=0.035, height=0.22, segments=8, rings=2,
                position=[0.25, 0.2, 0.09], rotation=[0, -22, -76])
    m.fill(arm, CRAB)
    m.mirror(arm, "crab_arm_r")
    claw = m.add("sphere", "claw_l", CRAB, radius=0.095, segments=10, rings=7, position=[0.34, 0.22, 0.13], smooth=True)
    m.fill(claw, CRAB)
    m.brush(claw, [0.97, 0.72, 0.5], [[0, 0.02, 0.095]], 0.06, 0.4)
    m.mirror(claw, "crab_claw_r")
    tip = m.add("cone", "tip_l", [0.97, 0.72, 0.5], radius=0.045, height=0.13, segments=8,
                position=[0.3, 0.34, 0.14], rotation=[0, 0, 20])
    m.fill(tip, [0.97, 0.72, 0.5])
    m.mirror(tip, "crab_tip_r")
    for i, z in enumerate((-0.11, 0.0)):
        leg = m.add("capsule", f"leg_{i + 1}l", CRAB, radius=0.028, height=0.22, segments=8, rings=2,
                    position=[0.26, 0.085, z], rotation=[0, 0, 52])
        m.fill(leg, [0.7, 0.18, 0.09])
        m.mirror(leg, f"crab_leg_{i + 1}r")


def corn(m):
    """The pickup: a boiled corn cob, as sold on the beach."""
    seg = 12
    profile = [[0, 0.04], [0.085, 0.07], [0.11, 0.14], [0.11, 0.3], [0.09, 0.42], [0.05, 0.5], [0, 0.53]]
    cob = m.add("revolved", "cob", CORN, profile=profile, segments=seg, roughness=0.5)
    m.fill(cob, CORN)
    for row, y in enumerate((0.13, 0.2, 0.27, 0.34, 0.41)):
        for column in range(seg):
            angle = column * 360 / seg + (row % 2) * 180 / seg
            m.brush(cob, [1.0, 0.93, 0.55], [revolve_point(profile, y, angle, 0.985)], 0.022)
    for i, angle in enumerate((60, 180, 300)):
        a = math.radians(angle)
        leaf = m.add("cone", f"husk_{i + 1}", LEAF, radius=0.065, height=0.3, segments=6,
                     position=[round(0.12 * math.sin(a), 3), 0.16, round(0.12 * math.cos(a), 3)],
                     rotation=[round(24 * math.cos(a), 1), 0, round(-24 * math.sin(a), 1)])
        m.fill(leaf, LEAF)
        m.brush(leaf, [0.55, 0.72, 0.28], [[0, -0.1, 0], [0, 0.15, 0]], 0.02, 0.3)


def deckchair(m):
    """A slatted wooden beach bed."""
    def plank(part, size, position, rotation=None):
        name = m.add("box", part, WOOD, size=size, position=position, rotation=rotation)
        m.fill(name, WOOD)
        return name

    seat = plank("seat", [0.7, 0.07, 1.15], [0, 0.3, 0.2])
    back = plank("back", [0.7, 0.07, 0.65], [0, 0.49, -0.62], [42, 0, 0])
    for name, length in ((seat, 1.15), (back, 0.65)):
        for x in (-0.21, -0.07, 0.07, 0.21):
            m.brush(name, WOOD_DARK, [[x, 0.035, -length / 2], [x, 0.035, length / 2]], 0.014)
    for i, (x, z) in enumerate([(-0.29, -0.3), (0.29, -0.3), (-0.29, 0.68), (0.29, 0.68)]):
        plank(f"leg_{i + 1}", [0.07, 0.28, 0.07], [x, 0.14, z])
    towel = m.add("box", "towel", NAVY, size=[0.6, 0.025, 0.55], position=[0, 0.348, 0.3])
    m.fill(towel, NAVY)
    for z in (-0.16, 0.0, 0.16):
        m.brush(towel, WHITE, [[-0.3, 0.0125, z], [0.3, 0.0125, z]], 0.035)


def beach_ball(m):
    seg = 12
    radius = 0.25
    profile = [[round(radius * math.sin(math.pi * i / 8), 4), round(radius * (1 - math.cos(math.pi * i / 8)), 4)]
               for i in range(9)]
    profile[-1][0] = 0
    ball = m.add("revolved", "ball", WHITE, profile=profile, segments=seg, smooth=True, roughness=0.35)
    m.fill(ball, WHITE)
    for column, color in zip(range(0, seg, 2), [RED, YELLOW, SEA, RED, YELLOW, SEA]):
        m.fill(ball, color, [index * seg + column for index in range(8)])


def starfish(m):
    ring = []
    for i in range(10):
        a = math.radians(i * 36)
        r = 0.22 if i % 2 == 0 else 0.09
        ring.append([round(r * math.sin(a), 4), round(r * math.cos(a), 4)])
    vertices = [[x, 0.0, z] for x, z in ring] + [[x * 0.8, 0.035, z * 0.8] for x, z in ring] + [[0, 0.085, 0]]
    faces = [[i, (i + 1) % 10, 10 + (i + 1) % 10, 10 + i] for i in range(10)]
    faces += [[10 + i, 10 + (i + 1) % 10, 20] for i in range(10)]
    faces.append(list(range(9, -1, -1)))
    body = m.add("part", "body", STAR, vertices=vertices, faces=faces)
    m.fill(body, STAR)
    for i in range(0, 10, 2):
        x, z = ring[i]
        for t, y in ((0.3, 0.07), (0.55, 0.05)):
            m.brush(body, [0.99, 0.78, 0.45], [[round(x * t, 3), y, round(z * t, 3)]], 0.016)


OBJECTS = {f.__name__: f for f in
           (monster, sand_block, pier, water, umbrella, cabin, crab, corn, deckchair, beach_ball, starfish)}

# object, position, turn about Y
SCENE = [
    ("sand_block", (-4, 0, 0), 0), ("sand_block", (-2, 0, 0), 0), ("sand_block", (0, 0, 0), 0),
    ("sand_block", (4, 0, 0), 0),
    ("water", (2, 0, 0), 0), ("water", (2, 0, 2), 0), ("water", (-4, 0, 2), 0), ("water", (-2, 0, 2), 0),
    ("water", (0, 0, 2), 0), ("water", (4, 0, 2), 0),
    ("pier", (2, 1.15, 0), 0), ("pier", (-1, 2.35, 0), 0),
    ("umbrella", (-4.1, 1, -0.3), 0), ("deckchair", (-3.2, 1, -0.3), -15),
    ("monster", (-1.7, 1, 0.3), 25), ("crab", (0.45, 1, 0.3), -20), ("corn", (2, 1.6, 0), 0),
    ("corn", (-1.35, 2.75, 0), 0), ("corn", (-0.65, 2.75, 0), 0),
    ("cabin", (4.2, 1, -0.2), -15), ("beach_ball", (0.6, 1, -0.6), 0), ("starfish", (-0.6, 1.001, 0.7), 15),
]


def build(name):
    model = Model(name)
    OBJECTS[name](model)
    if name == "monster":
        rig(model)
    return model


def placed(command, offset, turn, suffix):
    """A command of an object, moved into the scene."""
    command = json.loads(json.dumps(command))
    for key in ("name", "new_name"):
        if key in command and command["type"] != "add_material":
            command[key] += suffix
    a = math.radians(turn)

    def move(position):
        x, y, z = position
        return [round(x * math.cos(a) + z * math.sin(a) + offset[0], 4), round(y + offset[1], 4),
                round(-x * math.sin(a) + z * math.cos(a) + offset[2], 4)]

    if command["type"].startswith("add_") and command["type"] != "add_material":
        if command["type"] == "add_part":
            command["transform"] = at(move(command.get("transform", at([0, 0, 0]))["position"]))
        else:
            command["position"] = move(command.get("position", [0, 0, 0]))
    return command


def facing(commands, turn):
    """Adds the scene's turn to every part, which needs the parts to exist first."""
    rotations, names = {}, []
    for c in commands:
        if c["type"].startswith("add_") and c["type"] != "add_material":
            names.append(c["name"])
        elif c["type"] == "mirror_part":
            names.append(c["new_name"])
            x, y, z = rotations.get(c["name"], [0, 0, 0])
            rotations[c["new_name"]] = [x, -y, -z]
        elif c["type"] == "set_part_transform":
            rotations[c["name"]] = c["rotation"]
    return [{"type": "set_part_transform", "name": n, "rotation": turned(rotations.get(n, [0, 0, 0]), turn)}
            for n in names] if turn else []


def turned(rotation, turn):
    """A part's rotation, about X then Y then Z, followed by a turn about the scene's Y."""
    x, y, z = map(math.radians, rotation)
    cx, sx, cy, sy, cz, sz = math.cos(x), math.sin(x), math.cos(y), math.sin(y), math.cos(z), math.sin(z)
    # The left column and the bottom row of Rz * Ry * Rx, which give the angles back.
    matrix = [[cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
              [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
              [-sy, cy * sx, cy * cx]]
    c, s = math.cos(math.radians(turn)), math.sin(math.radians(turn))
    top, middle, bottom = matrix
    top, bottom = ([c * a + s * b for a, b in zip(top, bottom)], [c * b - s * a for a, b in zip(top, bottom)])
    angles = (math.atan2(bottom[1], bottom[2]), math.asin(max(-1.0, min(1.0, -bottom[0]))),
              math.atan2(middle[0], top[0]))
    return [round(math.degrees(angle), 3) for angle in angles]


def scene():
    materials, commands = {}, []
    for index, (name, offset, turn) in enumerate(SCENE):
        model = build_static(name)
        materials.update(model.materials)
        suffix = f"_{index}"
        moved = [placed(c, offset, turn, suffix) for c in model.commands]
        # A mirror is taken across the model's middle, so mirrored parts are made as copies.
        commands += unmirrored(moved, offset, turn) + facing(unmirrored(moved, offset, turn), turn)
    return list(materials.values()) + commands


def build_static(name):
    model = Model(name)
    OBJECTS[name](model)
    return model


def unmirrored(commands, offset, turn):
    """Replaces each mirror by the source's commands, reflected about the object's middle."""
    a = math.radians(turn)

    def reflect(position):
        x, y, z = (position[0] - offset[0], position[1] - offset[1], position[2] - offset[2])
        lx, lz = x * math.cos(a) - z * math.sin(a), x * math.sin(a) + z * math.cos(a)
        lx = -lx
        return [round(lx * math.cos(a) + lz * math.sin(a) + offset[0], 4), round(y + offset[1], 4),
                round(-lx * math.sin(a) + lz * math.cos(a) + offset[2], 4)]

    result = []
    for command in commands:
        if command["type"] != "mirror_part":
            result.append(command)
            continue
        for source in [c for c in result if c.get("name") == command["name"]]:
            copy = json.loads(json.dumps(source))
            copy["name"] = command["new_name"]
            if "position" in copy and copy["type"].startswith("add_"):
                copy["position"] = reflect(copy["position"])
            if copy["type"] == "set_part_transform":
                x, y, z = copy["rotation"]
                copy["rotation"] = [x, -y, -z]
            if copy["type"] == "paint_brush":
                copy["points"] = [[-p[0], p[1], p[2]] for p in copy["points"]]
            result.append(copy)
    return result


def ochre(*args, stdin=None):
    env = {**os.environ, "LOCALAPPDATA": str(OUT / ".no-window"), "XDG_DATA_HOME": str(OUT / ".no-window")}
    done = subprocess.run([OCHRE, *args], input=stdin, capture_output=True, text=True, encoding="utf-8", env=env)
    if done.returncode:
        sys.exit(f"ochre {' '.join(map(str, args))}\n{done.stderr[-2000:]}")


def write(name, commands):
    path = HERE / f"{name}.ochre"
    path.unlink(missing_ok=True)
    ochre("new", path)
    ochre("apply", path, "-", stdin=json.dumps(commands))
    return path


def fbx_textures(path):
    """The PNG files packed into a binary FBX, by the file name it refers to them by."""
    data = path.read_bytes()
    wide = struct.unpack_from("<I", data, 23)[0] >= 7500
    head = 25 if wide else 13
    found = {}

    def walk(at, limit, video):
        while at + head <= limit:
            end, count, length = struct.unpack_from("<QQQ" if wide else "<III", data, at)
            if not end:
                return
            name_length = data[at + head - 1]
            name = data[at + head:at + head + name_length]
            cursor = at + head + name_length
            values, p = [], cursor
            for _ in range(count):
                kind = chr(data[p])
                p += 1
                if kind in "SR":
                    size = struct.unpack_from("<I", data, p)[0]
                    values.append(data[p + 4:p + 4 + size])
                    p += 4 + size
                elif kind in "YCIFDL":
                    size = {"Y": 2, "C": 1, "I": 4, "F": 4, "D": 8, "L": 8}[kind]
                    p += size
                else:
                    p += 12 + struct.unpack_from("<III", data, p)[2]
            if name == b"RelativeFilename" and video is not None:
                video["file"] = values[0].decode()
            if name == b"Content" and video is not None:
                video["png"] = values[0]
            inner = {} if name == b"Video" else video
            walk(cursor + length, end, inner)
            if name == b"Video" and inner.get("png"):
                found[inner["file"]] = inner["png"]
            at = end

    walk(27, len(data), None)
    return found


def export(name, path):
    folder = OUT / name
    shutil.rmtree(folder, ignore_errors=True)
    (folder / "Textures").mkdir(parents=True, exist_ok=True)
    ochre("export", path, folder / f"{name}.fbx")
    textures = fbx_textures(folder / f"{name}.fbx")
    for file, png in textures.items():
        (folder / "Textures" / file).write_bytes(png)
    return len(textures)


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    wanted = sys.argv[1:] or [*OBJECTS, "scene"]
    for name in wanted:
        if name == "scene":
            path = write("scene", scene())
            ochre("render", path, OUT / "scene.png", "--views", "front", "--size", "1600")
            ochre("render", path, OUT / "scene-angle.png", "--views", "three-quarter", "--size", "1600")
            print("scene")
            continue
        model = build(name)
        path = write(name, [*model.materials.values(), *model.commands])
        count = export(name, path)
        ochre("render", path, OUT / f"{name}.png", "--views", "front,three-quarter,back", "--size", "512")
        if name == "monster":
            for clip in CLIPS:
                for view in ("three-quarter", "left"):
                    ochre("sheet", path, clip, OUT / f"monster-{clip}-{view}.png", "--view", view, "--size", "320")
        print(f"{name}: {count} textures")


if __name__ == "__main__":
    main()
