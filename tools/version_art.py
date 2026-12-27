"""Renders the stand-in picture behind each Minecraft version on the Versions page.

Every scene is original: plain coloured cubes placed by the functions below. No Minecraft
textures, models or artwork are used, because Mojang's usage guidelines do not allow them here.

    python tools/version_art.py [--only 1.16,1.17] [--blender PATH] [--samples 64]

Needs Blender 4.2 or newer, and Pillow in the Python that runs it. Pictures go to
packages/oneclient_app/assets/versions/placeholders/. Your own renders go one folder up, see the
README there.
"""

import math
import os
import random
import subprocess
import sys

try:
    import bpy
except ImportError:
    bpy = None

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "packages", "oneclient_app", "assets", "versions", "placeholders")
WIDTH, HEIGHT = 900, 1200
HIGHEST_PX, LOWEST_PX = 90, 930
N = 11
MID = N // 2


def rgb(value):
    value = value.lstrip("#")
    return tuple(int(value[i : i + 2], 16) / 255 for i in (0, 2, 4))


class Scene:
    """A grid of cubes. The corner nearest the camera is (0, 0), so tall things go to the back"""

    def __init__(self, seed):
        self.cubes = {}
        self.rng = random.Random(seed)

    def put(self, x, y, z, colour, kind="matte"):
        self.cubes[(x, y, z)] = (colour, kind)

    def drop(self, x, y, z):
        self.cubes.pop((x, y, z), None)

    def box(self, a, b, colour, kind="matte"):
        for x in range(a[0], b[0] + 1):
            for y in range(a[1], b[1] + 1):
                for z in range(a[2], b[2] + 1):
                    self.put(x, y, z, self.pick(colour), kind)

    def pick(self, colour):
        return self.rng.choice(colour) if isinstance(colour, (list, tuple)) else colour

    def inside(self, x, y, reach=6.6):
        return math.hypot(x - MID, y - MID) <= reach

    def cells(self, reach=6.6):
        return [(x, y) for x in range(N) for y in range(N) if self.inside(x, y, reach)]

    def island(self, top, side, deep, reach=6.4, depth=5):
        """A round floating island whose surface is at z = 0"""
        for x, y in self.cells(reach):
            edge = 1 - math.hypot(x - MID, y - MID) / (reach + 0.6)
            down = 1 + int(edge * depth + self.rng.random() * 1.6)
            self.put(x, y, 0, self.pick(top))
            for z in range(1, down + 1):
                self.put(x, y, -z, self.pick(side if z <= 2 else deep))

    def pool(self, cells, colour, kind="water"):
        for x, y in cells:
            if (x, y, 0) in self.cubes:
                self.put(x, y, 0, colour, kind)

    def tree(self, x, y, height, trunk, leaf, spread=2, base=1):
        for z in range(base, base + height):
            self.put(x, y, z, self.pick(trunk))
        top = base + height
        for dz, reach in ((-2, spread), (-1, spread), (0, spread - 1), (1, max(spread - 1, 1))):
            for dx in range(-reach, reach + 1):
                for dy in range(-reach, reach + 1):
                    corner = abs(dx) == reach and abs(dy) == reach
                    if corner and (dz >= 0 or self.rng.random() < 0.6):
                        continue
                    if dx == 0 and dy == 0 and dz < 0:
                        continue
                    self.put(x + dx, y + dy, top + dz, self.pick(leaf))

    def pine(self, x, y, height, trunk, leaf, snow=None, base=1):
        for z in range(base, base + height):
            self.put(x, y, z, self.pick(trunk))
        reach, z = 2, base + 2
        while z <= base + height:
            for dx in range(-reach, reach + 1):
                for dy in range(-reach, reach + 1):
                    if abs(dx) + abs(dy) <= reach and (dx or dy):
                        self.put(x + dx, y + dy, z, self.pick(leaf))
            reach = 1 if reach == 2 else 2
            if z > base + height - 3:
                reach = 1
            z += 1
        self.put(x, y, base + height, self.pick(leaf))
        self.put(x, y, base + height + 1, self.pick(snow or leaf))

    def scatter(self, colours, chance, z=1, kind="matte", keep=()):
        for x, y in self.cells(5.8):
            if (x, y, z) in self.cubes or (x, y, z - 1) not in self.cubes or (x, y) in keep:
                continue
            if self.cubes[(x, y, z - 1)][1] == "water":
                continue
            if self.rng.random() < chance:
                self.put(x, y, z, self.pick(colours), kind + "-small")


GRASS = ["#7cc454", "#74bb4d", "#86cc5c"]
DIRT = ["#8d6142", "#7f5639"]
STONE = ["#8b9099", "#7d828c", "#969ba4"]
DARK = ["#4a4f5a", "#3f444e"]
WOOD = ["#7a5230", "#6d4829"]
PLANK = ["#c89a5e", "#bd8f54"]
SAND = ["#ecd9a0", "#e4cf92"]
SNOW = ["#f6fbff", "#e9f3fb"]
ICE = ["#a9dcf7", "#93cff0", "#bfe7fb"]


def bountiful(s):
    s.island(["#35b5c9", "#2fa9bd"], ["#1f7f9c", "#1a7390"], ["#175f7c"], depth=4)
    s.pool(s.cells(), "#2c9fd1")
    teal, pale = ["#5fb8a5", "#54ab99", "#6cc4b0"], ["#8fdcc9", "#a5e8d6"]
    for step, z in ((4, 1), (3, 2), (2, 3), (1, 5)):
        s.box((MID + 1 - step, MID + 1 - step, z), (MID + 1 + step, MID + 1 + step, z), teal)
    s.box((MID, MID, 4), (MID + 2, MID + 2, 4), pale)
    for x, y in ((MID - 3, MID - 3), (MID + 5, MID - 3), (MID - 3, MID + 5), (MID + 5, MID + 5)):
        s.box((x, y, 1), (x, y, 4), teal)
        s.put(x, y, 5, "#eafff4", "glow")
    s.put(MID + 1, MID + 1, 6, "#eafff4", "glow")
    s.box((MID, MID - 3, 1), (MID + 2, MID - 3, 2), "#1c4c58")


def combat(s):
    pale = ["#e8e6b0", "#dedca2", "#f0eebc"]
    s.island(pale, ["#d3d092", "#c8c585"], ["#b5b274"])
    purple, light = ["#a274b8", "#96689f", "#aa7cc0"], ["#f0e2f6"]
    s.box((6, 6, 1), (8, 8, 7), purple)
    s.box((5, 5, 8), (9, 9, 8), light)
    s.box((5, 5, 9), (9, 9, 9), purple)
    for x, y in ((5, 5), (9, 5), (5, 9), (9, 9)):
        s.put(x, y, 10, light[0])
    for z in (3, 6):
        s.put(6, 7, z, "#ffd9ff", "glow")
        s.put(7, 6, z, "#ffd9ff", "glow")
    s.box((2, 5, 1), (3, 6, 4), purple)
    s.box((1, 4, 5), (4, 7, 5), light)
    s.put(2, 5, 6, "#ffd9ff", "glow")
    for x, y, h in ((6, 1, 3), (8, 3, 4), (3, 2, 2)):
        s.box((x, y, 1), (x, y, h), ["#7d5590", "#86609a"])
        s.put(x, y, h + 1, "#e6c8f2")


def frostburn(s):
    for x, y in s.cells(6.4):
        cold = x - y + s.rng.random() * 1.6 - 0.8 < 0
        edge = 1 - math.hypot(x - MID, y - MID) / 7
        s.put(x, y, 0, s.pick(SNOW if cold else ["#4b3a3f", "#3f3136"]))
        for z in range(1, 2 + int(edge * 5 + s.rng.random())):
            s.put(x, y, -z, s.pick(ICE if cold else ["#5a3330", "#472a2a"]))
    for x, y in ((5, 1), (6, 2), (7, 2), (7, 3), (8, 4), (8, 3), (9, 5)):
        s.put(x, y, 0, "#ff8a2b", "glow")
    s.box((8, 6, 1), (9, 7, 3), ["#4b3a3f", "#3f3136"])
    s.put(8, 6, 3, "#ff9d3b", "glow")
    s.put(9, 6, 4, "#ff7a1f", "glow")
    s.put(6, 4, 1, "#4b3a3f")
    for x, y, h in ((2, 7, 6), (3, 8, 8), (1, 6, 3), (4, 9, 4), (4, 7, 3), (2, 4, 2)):
        s.box((x, y, 1), (x, y, h), ICE)
        s.put(x, y, h + 1, SNOW[0])


def exploration(s):
    s.island(["#4f8a41", "#477f3a"], DIRT, STONE)
    dark, wall = ["#4d3422", "#44301f"], ["#d9cdb6", "#cfc2a9"]
    s.box((4, 5, 1), (9, 9, 5), wall)
    for x in (4, 6, 9):
        s.box((x, 5, 1), (x, 5, 5), dark)
    for y in (5, 7, 9):
        s.box((4, y, 1), (4, y, 5), dark)
    s.box((4, 5, 3), (9, 5, 3), dark)
    s.box((4, 5, 3), (4, 9, 3), dark)
    for x, y, z in ((5, 5, 2), (7, 5, 4), (8, 5, 2), (4, 6, 4), (4, 8, 2), (4, 8, 4), (5, 5, 4)):
        s.put(x, y, z, "#ffd98a", "glow")
    s.box((7, 5, 1), (7, 5, 2), dark)
    for i in range(3):
        s.box((3 + i, 4 + i, 6 + i), (10 - i, 10 - i, 6 + i), ["#5a3a33", "#50332d"])
    s.tree(1, 3, 3, dark, ["#2f5f2f", "#376a34"], 1)
    s.tree(8, 1, 3, dark, ["#2f5f2f", "#376a34"], 1)
    s.scatter(["#e0564f", "#f2efe6"], 0.05)


def colour(s):
    s.island(["#f4f4f6", "#e9eaee"], ["#d5d7de"], ["#b9bcc8"])
    rainbow = ["#e2453c", "#f08a2c", "#f7cf3d", "#7ccb3a", "#2f9e57", "#26a7b8", "#3b7fe0",
               "#5a55d6", "#9a4fd0", "#e25fb4", "#f59bb9"]
    for i, (x, y) in enumerate((x, y) for y in range(9, 3, -2) for x in range(2, 10, 2)):
        height = 7 - (9 - y) // 2 * 2 + (i * 5) % 3
        s.box((x, y - 1, 1), (x + 1, y, height), rainbow[(i * 3) % len(rainbow)])
    for i, x in enumerate(range(3, 9)):
        s.put(x, 1 + (i % 2), 1, rainbow[(i * 2 + 1) % len(rainbow)])


def aquatic(s):
    s.island(SAND, ["#d9c383"], ["#a99665"])
    coral = {"pink": ["#ff6fae", "#f75c9f"], "gold": ["#ffd23e", "#f6c42e"],
             "red": ["#f0504a", "#e2433e"], "violet": ["#a95be0", "#9b4dd4"],
             "blue": ["#4a7bff", "#3f6df0"]}

    def branch(x, y, h, col, arms=2):
        s.box((x, y, 1), (x, y, h), coral[col])
        for _ in range(arms):
            dx, dy = s.rng.choice(((1, 0), (-1, 0), (0, 1), (0, -1)))
            z = s.rng.randint(2, max(2, h - 1))
            s.put(x + dx, y + dy, z, s.pick(coral[col]))
            s.put(x + dx, y + dy, z + 1, s.pick(coral[col]))

    branch(8, 8, 7, "pink", 5)
    branch(5, 9, 5, "gold", 4)
    branch(9, 5, 5, "violet", 4)
    branch(6, 6, 4, "red", 3)
    branch(3, 7, 4, "blue", 3)
    branch(7, 3, 3, "gold", 2)
    branch(2, 4, 2, "pink", 1)
    for x, y, h in ((4, 4, 3), (1, 6, 4), (6, 1, 3), (9, 7, 6)):
        s.box((x, y, 1), (x, y, h), ["#3f9e4d", "#49ad57"])
    s.put(4, 2, 1, "#bff6ff", "glow-small")
    s.put(3, 4, 1, "#bff6ff", "glow-small")
    for x, y, z in ((3, 3, 6), (7, 6, 9), (2, 8, 8), (9, 2, 6), (5, 5, 8)):
        s.put(x, y, z, "#d8f6ff", "water-small")


def village(s):
    s.island(GRASS, DIRT, STONE)
    path = ["#c8a968", "#bd9e5e"]
    for x, y in ((0, 5), (1, 5), (2, 5), (3, 4), (4, 4), (5, 4), (5, 3), (6, 3), (7, 3), (8, 2)):
        s.put(x, y, 0, s.pick(path))

    def house(x, y, w, d, h, roof):
        s.box((x, y, 1), (x + w, y + d, h), ["#efe3c8", "#e6d9bb"])
        for cx, cy in ((x, y), (x + w, y), (x, y + d), (x + w, y + d)):
            s.box((cx, cy, 1), (cx, cy, h), WOOD)
        for i in range((d + 3) // 2):
            s.box((x - 1, y - 1 + i, h + 1 + i), (x + w + 1, y + d + 1 - i, h + 1 + i), roof)

    house(5, 6, 4, 3, 3, ["#a8543c", "#9c4c36"])
    s.put(7, 6, 1, "#5a3a22")
    s.put(7, 6, 2, "#5a3a22")
    s.put(6, 6, 2, "#ffe39a", "glow")
    s.put(8, 6, 2, "#ffe39a", "glow")
    s.put(5, 8, 2, "#ffe39a", "glow")
    house(1, 7, 2, 2, 2, ["#5c7f9c", "#527490"])
    s.put(2, 7, 1, "#5a3a22")
    s.box((8, 0 + 1, 1), (8, 1, 1), WOOD)
    s.put(2, 2, 1, "#6d4829")
    s.put(2, 2, 2, "#ff9d3b", "glow-small")
    s.scatter(["#f7d64a", "#e9574f", "#fff6e6"], 0.08, keep=[(7, 5), (6, 5), (2, 2)])


def bees(s):
    s.island(["#8ccb55", "#96d45e"], DIRT, STONE)
    comb, honey = ["#f3b63a", "#eaa92b", "#f8c44e"], "#ffb52e"
    s.box((5, 5, 1), (9, 9, 6), comb)
    s.box((6, 6, 7), (8, 8, 7), comb)
    for z in (1, 6):
        s.box((5, 5, z), (9, 5, z), ["#d98f1f"])
        s.box((5, 5, z), (5, 9, z), ["#d98f1f"])
    for y, z in ((6, 3), (8, 4), (7, 2)):
        s.put(5, y, z, "#6b3f12")
    for x, z in ((6, 4), (8, 3), (7, 5)):
        s.put(x, 5, z, "#6b3f12")
    for x, y, z in ((6, 4, 1), (6, 4, 2), (6, 4, 3), (4, 8, 1), (4, 8, 2), (7, 4, 1), (4, 7, 1)):
        s.put(x, y, z, honey, "water")
    s.pool([(6, 3), (5, 3), (3, 7), (3, 8), (6, 2)], honey)
    for x, y, z in ((2, 4, 5), (8, 2, 6), (3, 9, 8)):
        s.put(x, y, z, "#ffd23e", "matte-small")
    s.scatter(["#ff6f91", "#ffffff", "#7a8bff", "#ffd23e", "#e9574f"], 0.24)


def nether(s):
    s.island(["#8f2b2b", "#7f2424", "#9c3131"], ["#6e2020", "#611b1b"], ["#471616"])
    s.pool([(1, 4), (2, 4), (2, 3), (3, 3), (3, 2), (4, 2), (4, 1), (5, 1), (3, 4)], "#ff7a1c", "glow")
    s.box((7, 7, 1), (9, 9, 7), ["#702121", "#641c1c"])
    s.box((6, 8, 1), (6, 9, 4), ["#702121", "#641c1c"])
    s.box((9, 6, 1), (9, 6, 5), ["#702121", "#641c1c"])
    for z in range(1, 8):
        s.put(8, 6, z, "#ff8c24", "glow")
    s.put(8, 7, 8, "#ff8c24", "glow")
    s.put(8, 5, 0, "#ff7a1c", "glow")
    s.put(8, 6, 0, "#ff7a1c", "glow")
    s.tree(3, 7, 5, ["#5c1f3a", "#6a2543"], ["#c22b2b", "#b32525", "#d43636"], 2)
    s.put(2, 6, 4, "#ffd27a", "glow")
    s.tree(7, 3, 3, ["#1f5c57", "#256a64"], ["#1fae9c", "#1a9d8d", "#27bcaa"], 1)
    s.scatter(["#c22b2b", "#1fae9c"], 0.07)


def geode(s):
    s.island(STONE, STONE, DARK, depth=6)
    violet = ["#a06be8", "#8f58dc", "#b382f2"]
    for x, y in s.cells(5.4):
        for z in range(0, 8):
            d = math.dist((x, y, z), (6, 6, 3))
            if 3.6 < d < 4.7 and x + y > 9 - z * 0.2 + 1:
                s.put(x, y, z, s.pick(["#e9e6f4", "#dcd8ec"] if d < 4.1 else DARK))
            elif d <= 3.6 and (x + y > 12 or z == 0) and d > 2.7:
                s.put(x, y, z, s.pick(violet))
    for x, y, h in ((6, 6, 4), (5, 7, 3), (7, 5, 3), (4, 6, 2), (6, 4, 2), (5, 5, 1), (7, 7, 5)):
        s.box((x, y, 1), (x, y, h), violet)
        s.put(x, y, h + 1, "#e8d2ff", "glow")
    for x, y, z in ((2, 3, 1), (3, 1, 1), (1, 5, 1)):
        s.put(x, y, z, "#d8794a")
    s.scatter(["#a06be8"], 0.08)


def cliffs(s):
    s.island(GRASS, STONE, DARK, depth=6)
    for x, y in s.cells(6.0):
        height = int(max(0, 10.5 - math.hypot(x - 7.5, y - 7.5) * 2.1 + s.rng.random() * 1.3))
        for z in range(1, height + 1):
            top = z > 6
            s.put(x, y, z, s.pick(SNOW if top or (z == height and z > 4) else STONE))
    for x, y, z in ((5, 5, 1), (5, 4, 1), (4, 5, 1), (5, 5, 2), (6, 4, 1), (6, 4, 2), (5, 4, 2)):
        s.drop(x, y, z)
    s.put(6, 5, 1, "#ffb648", "glow")
    s.put(5, 6, 2, "#7ef0c8", "glow")
    s.put(5, 6, 1, "#26303a")
    s.pine(1, 5, 4, WOOD, ["#3c7a4a", "#35703f"], SNOW)
    s.pine(5, 1, 3, WOOD, ["#3c7a4a", "#35703f"], SNOW)
    s.pool([(2, 2), (3, 2), (2, 3), (3, 3), (1, 3), (3, 1)], "#4aa8e0")


def wild(s):
    mud = ["#5c4a45", "#52423e"]
    s.island(mud, mud, ["#3d312e"])
    s.pool([c for c in s.cells() if c[0] + c[1] < 9], "#4f9a86")
    root, leaf = ["#6b3b2c", "#613426"], ["#5a9a3c", "#4f8c34", "#66a746"]

    def mangrove(x, y, h):
        for dx, dy in ((-1, -1), (1, -1), (-1, 1), (1, 1)):
            s.box((x + dx, y + dy, 1), (x + dx, y + dy, 2), root)
        s.box((x - 1, y - 1, 3), (x + 1, y + 1, 3), root)
        s.tree(x, y, h, root, leaf, 2, 4)
        for dx, dy, z in ((-2, 0, h + 1), (0, -2, h + 1), (2, -1, h)):
            s.put(x + dx, y + dy, z, "#7bbd55")

    mangrove(7, 7, 4)
    mangrove(3, 6, 2)
    s.tree(7, 2, 2, root, leaf, 1)
    s.put(3, 2, 1, "#4aa84a", "matte-small")
    s.put(1, 4, 1, "#ff9fc0", "matte-small")
    s.put(5, 3, 1, "#4aa84a", "matte-small")
    s.put(9, 5, 2, "#ffe07a", "glow-small")


def trails(s):
    s.island(["#8fca63", "#86c25a"], DIRT, STONE)
    pink = ["#f6b3cf", "#f29fc1", "#fbc6dc"]
    trunk = ["#5b3440", "#4f2c38"]
    s.box((7, 7, 1), (7, 7, 5), trunk)
    s.put(6, 7, 4, trunk[0])
    s.put(5, 7, 5, trunk[0])
    s.put(7, 6, 5, trunk[0])
    for cx, cy, cz, r in ((7, 7, 7, 2.9), (4, 7, 6, 2.1), (8, 4, 6, 2.0)):
        for x in range(-1, 12):
            for y in range(-1, 12):
                for z in range(4, 11):
                    if math.dist((x, y, z * 1.25), (cx, cy, cz * 1.25)) < r + s.rng.random() * 0.4:
                        if (x, y, z) not in s.cubes:
                            s.put(x, y, z, s.pick(pink))
    for x, y in ((1, 3), (2, 2), (3, 1), (2, 3), (3, 2), (4, 2), (1, 4)):
        s.put(x, y, 0, s.pick(SAND))
    s.put(3, 1, 1, "#c8895a")
    s.put(1, 4, 1, "#d9a066")
    s.put(1, 4, 2, "#d9a066")
    s.scatter(pink, 0.2)


def pots(s):
    s.island(["#6e7480", "#636975"], DARK, ["#31353d"])
    clay, band = ["#c0714a", "#b56842"], "#e8b48a"

    def pot(x, y, w, h):
        s.box((x, y, 1), (x + w, y + w, h), clay)
        s.box((x, y, h // 2 + 1), (x + w, y + w, h // 2 + 1), band)
        s.box((x + 1, y + 1, h + 1), (x + w - 1, y + w - 1, h + 1), ["#9c5636"])
        s.box((x, y, h + 2), (x + w, y + w, h + 2), clay)

    pot(6, 6, 3, 6)
    pot(2, 7, 2, 3)
    pot(7, 1, 2, 2)
    s.put(3, 3, 1, "#c0714a")
    s.put(3, 3, 2, "#5fae4e", "matte-small")
    s.put(5, 3, 1, "#ffcf7a", "glow-small")
    for x, y, z in ((3, 5, 8), (9, 4, 9), (5, 9, 11)):
        s.put(x, y, z, "#3a2f45")
        s.put(x - 1, y + 1, z + 1, "#4b3d58", "matte-small")
        s.put(x + 1, y - 1, z + 1, "#4b3d58", "matte-small")


def savanna(s):
    s.island(["#c9b04c", "#bfa644", "#d3bb58"], ["#c4743c", "#b86a35"], ["#93522b"])
    trunk, leaf = ["#a65a34", "#9a522f"], ["#7f9a3a", "#8aa744", "#748e33"]

    def acacia(x, y, h, reach):
        s.box((x, y, 1), (x, y, h), trunk)
        s.put(x - 1, y, h + 1, trunk[0])
        s.put(x - 1, y, h + 2, trunk[0])
        for z, r in ((h + 2, reach), (h + 3, reach - 1)):
            for dx in range(-r, r + 1):
                for dy in range(-r, r + 1):
                    if abs(dx) + abs(dy) <= r + 1:
                        s.put(x - 1 + dx, y + dy, z, s.pick(leaf))

    acacia(8, 7, 5, 3)
    acacia(3, 8, 2, 2)
    s.box((5, 3, 1), (7, 4, 1), ["#c46a3c", "#b85f34"])
    s.box((6, 3, 2), (7, 4, 2), ["#c46a3c"])
    s.put(2, 4, 1, "#8d6142")
    s.scatter(["#a8b44a", "#d8c25e"], 0.18)


def trials(s):
    tuff, copper = ["#5f665f", "#565d56", "#6a716a"], ["#d9784c", "#cc6c42", "#e28a5e"]
    s.island(tuff, tuff, DARK)
    s.box((2, 9, 1), (9, 9, 7), tuff)
    s.box((9, 2, 1), (9, 9, 7), tuff)
    for x in (3, 6):
        s.box((x, 9, 1), (x, 9, 7), copper)
    for y in (3, 6):
        s.box((9, y, 1), (9, y, 7), copper)
    s.box((2, 9, 8), (9, 9, 8), copper)
    s.box((9, 2, 8), (9, 9, 8), copper)
    s.box((5, 5, 1), (6, 6, 1), copper)
    s.box((5, 5, 2), (6, 6, 3), ["#2e4a57"])
    s.put(5, 5, 3, "#ffb03b", "glow")
    s.put(6, 5, 2, "#ffb03b", "glow")
    s.put(5, 6, 2, "#ffb03b", "glow")
    for x, y in ((2, 2), (2, 7), (7, 2)):
        s.box((x, y, 1), (x, y, 2), copper)
        s.put(x, y, 3, "#7fd8ff", "glow")
    for x, y in ((4, 9), (9, 4)):
        s.put(x, y, 5, "#ffd27a", "glow")


def bundles(s):
    s.island(GRASS, DIRT, STONE)
    hide, cord = ["#b9754a", "#ad6b42", "#c38056"], "#f0d9a8"
    for x in range(3, 11):
        for y in range(3, 11):
            for z in range(1, 8):
                bulge = 3.7 - abs(z - 3) * 0.32 - (1.5 if z >= 6 else 0)
                if math.hypot(x - 6.6, y - 6.6) < bulge:
                    s.put(x, y, z, s.pick(hide) if z != 6 else cord)
    for x in range(4, 10):
        for y in range(4, 10):
            if 1.4 < math.hypot(x - 6.6, y - 6.6) < 3.0:
                s.put(x, y, 8, s.pick(hide))
    gems = ["#4ac6e8", "#f7cf3d", "#e2453c", "#7ccb3a", "#9a4fd0"]
    for i, (x, y, z) in enumerate(((6, 6, 9), (7, 7, 10), (7, 6, 9), (6, 7, 9), (2, 3, 1), (4, 1, 1), (1, 5, 1))):
        s.put(x, y, z, gems[i % len(gems)])
    s.scatter(["#f7d64a", "#ffffff"], 0.06)


def garden(s):
    moss = ["#a9b0ac", "#9ea6a2", "#b5bcb8"]
    s.island(moss, ["#77706c", "#6b6561"], ["#57524f"])
    trunk, leaf = ["#d8d3cd", "#cbc6c0"], ["#c3c9c6", "#b4bbb8", "#d0d6d3"]
    s.tree(7, 7, 6, trunk, leaf, 3)
    s.tree(2, 7, 4, trunk, leaf, 1)
    s.tree(8, 2, 3, trunk, leaf, 1)
    for x, y, z in ((7, 6, 2), (6, 7, 4), (7, 6, 4)):
        s.put(x, y, z, "#ff8a2b", "glow-small")
    for x, y, z in ((5, 5, 5), (9, 5, 4), (5, 8, 4), (4, 7, 5)):
        s.put(x, y, z, leaf[0])
    s.put(3, 3, 1, "#ff8a2b", "glow-small")
    s.put(5, 2, 1, "#ff8a2b", "glow-small")
    s.scatter(["#e9ecea", "#8c9490"], 0.12)


def spring(s):
    s.island(["#79cf57", "#86d864", "#70c44f"], DIRT, STONE)
    s.tree(7, 8, 4, WOOD, ["#5fb84a", "#6bc455", "#55aa41"], 2)
    s.tree(3, 8, 3, ["#e8e4da", "#d6d0c2"], ["#a4d65e", "#97ca52"], 1)
    s.box((5, 4, 1), (8, 4, 1), WOOD)
    s.put(4, 4, 1, "#c89a5e")
    s.put(6, 4, 2, "#e0564f", "matte-small")
    s.pool([(1, 5), (1, 4), (2, 4), (2, 3), (2, 2), (3, 2), (3, 1), (4, 1)], "#4fb4ea")
    s.scatter(["#ff7fb0", "#ffd84a", "#ffffff", "#8e7bff", "#ff9a4a"], 0.32)


def skies(s):
    cloud = ["#ffffff", "#f3f8ff"]

    def isle(cx, cy, cz, r):
        for x in range(-2, 14):
            for y in range(-2, 14):
                d = math.hypot(x - cx, y - cy)
                if d <= r:
                    s.put(x, y, cz, s.pick(GRASS))
                    for z in range(1, 2 + int((r - d) * 1.3 + s.rng.random())):
                        s.put(x, y, cz - z, s.pick(DIRT if z < 2 else STONE))

    isle(7, 7, 4, 3.2)
    isle(2, 4, 0, 2.3)
    isle(8, 1, -2, 1.9)
    s.tree(8, 8, 3, WOOD, ["#5fb84a", "#6bc455"], 1, 5)
    s.put(2, 4, 1, "#f7d64a", "matte-small")
    for z in range(-4, 4):
        s.put(6, 4, z, "#6cc4f2", "water")
    s.put(6, 4, 4, "#6cc4f2", "water")
    s.put(6, 5, 4, "#6cc4f2", "water")
    for cx, cy, cz in ((1, 9, 5), (9, 3, 6), (3, 0, -5), (1, 1, 5)):
        s.box((cx - 1, cy, cz), (cx + 2, cy + 1, cz), cloud)
        s.box((cx, cy, cz + 1), (cx + 1, cy + 1, cz + 1), cloud)


def copper(s):
    s.island(GRASS, DIRT, STONE)
    ages = (["#e07b4c", "#d67144"], ["#c0866a", "#b57d62"], ["#6fa58a", "#669a80"], ["#4fb79a", "#48ab90"])
    s.box((1, 1, 0), (9, 9, 0), ["#8b9099", "#969ba4"])
    for i, (x, y, h) in enumerate(((8, 8, 8), (3, 8, 6), (8, 3, 4), (3, 3, 2))):
        s.box((x - 1, y - 1, 1), (x + 1, y + 1, h), ages[i])
        s.box((x, y, h + 1), (x, y, h + 1), ages[i])
        s.put(x, y, h + 2, "#ffe0a0", "glow")
        s.put(x - 1, y, h - 1, "#5b2f1c" if i < 2 else "#24584a")
        s.put(x, y - 1, h - 1, "#5b2f1c" if i < 2 else "#24584a")
    s.put(5, 5, 1, "#e07b4c", "matte-small")


def mounts(s):
    red = ["#d9763f", "#cf6c37", "#e28349"]
    s.island(["#e8a45c", "#dd9950"], red, ["#a24f2b"])
    layers = (red, ["#f0c98c"], ["#c25b34"], red, ["#f3dfb8"], ["#b9502f"], red, ["#8e3f28"])
    for x, y in s.cells(6.0):
        height = int(9.5 - math.hypot(x - 8, y - 7) * 2.4 + s.rng.random())
        for z in range(1, height + 1):
            s.put(x, y, z, s.pick(layers[(z - 1) % len(layers)]))
    for x, y, h, flag in ((3, 7, 7, "#e2453c"), (5, 3, 5, "#3b7fe0"), (2, 3, 3, "#f7cf3d")):
        s.box((x, y, 1), (x, y, h), WOOD)
        s.put(x, y, h + 1, "#dfe5ec")
        s.box((x - 1, y, h - 2), (x - 1, y, h), flag)
    s.box((8, 2, 1), (8, 2, 3), ["#4f9a3f", "#58a647"])
    s.put(7, 2, 2, "#4f9a3f")


def tiny(s):
    s.island(["#9fdc7a", "#a9e385"], ["#c79a74", "#b98d69"], ["#a5a9b8"], reach=5.2, depth=4)
    s.box((5, 6, 1), (7, 8, 2), ["#fff1d6", "#f8e8ca"])
    s.put(6, 6, 1, "#a4653c")
    s.put(5, 7, 2, "#ffe39a", "glow")
    for i in range(3):
        s.box((4 + i, 5 + i, 3 + i), (8 - i, 9 - i, 3 + i), ["#ff8f8a", "#fa837e"])
    s.box((3, 8, 1), (3, 8, 2), ["#ffffff", "#f3f1ec"])
    s.box((2, 7, 3), (4, 9, 3), ["#e95d62", "#f06a6e"])
    s.put(3, 8, 4, "#e95d62")
    s.put(2, 7, 3, "#ffffff")
    s.put(8, 4, 1, "#f6eee0")
    s.put(8, 4, 2, "#8a7bf0")
    for x, y in ((4, 3), (6, 3), (3, 5)):
        s.put(x, y, 1, s.pick(["#ffd84a", "#ff9ec4", "#ffffff"]), "matte-small")
    s.scatter(["#ffd84a", "#ff9ec4", "#ffffff"], 0.16)


def chaos(s):
    s.island(["#d9c33a", "#cdb630", "#e4d04a"], ["#a8862c", "#9a7a27"], ["#6d4a2a"])
    tones = ["#f1dc4a", "#e2453c", "#d9c33a", "#b8352f", "#fff0a0", "#8f2b2b"]
    for size, x, y, z in ((3, 7, 7, 1), (2, 2, 7, 1), (2, 7, 2, 1), (2, 6, 7, 5), (1, 4, 4, 1), (2, 9, 8, 7), (1, 3, 9, 5), (1, 9, 5, 6)):
        tone = tones[(x * 3 + y + z) % len(tones)]
        s.box((x, y, z), (x + size - 1, y + size - 1, z + size - 1), tone)
    for x, y, z in ((5, 5, 7), (3, 4, 5), (8, 4, 9), (2, 8, 8), (6, 9, 11)):
        s.put(x, y, z, s.pick(tones), "matte-small")
    s.pool([(3, 2), (4, 2), (4, 1), (3, 3)], "#ffe14a", "glow")
    s.scatter(tones[:2], 0.05)


def wilderness(s):
    s.island(["#5b9a4c", "#549146", "#64a554"], DIRT, STONE)
    pine = ["#2f6b4a", "#296142", "#377754"]
    for x, y, h in ((8, 9, 7), (4, 9, 5), (9, 5, 5), (1, 7, 4)):
        s.pine(x, y, h, WOOD, pine)
    for i in range(3):
        s.box((5 + i, 4, 1 + i), (5 + i, 6, 1 + i), ["#e8894a", "#df7f41"])
        s.box((9 - i - (i == 2), 4, 1 + i), (9 - i - (i == 2), 6, 1 + i), ["#c96c33", "#bf642d"])
    s.box((6, 6, 1), (8, 6, 1), "#8a4a24")
    s.put(3, 3, 1, "#6d4829")
    s.put(3, 3, 2, "#ff9d3b", "glow")
    for x, y in ((2, 3), (4, 3), (3, 2), (3, 4)):
        s.put(x, y, 1, "#8b9099", "matte-small")
    s.scatter(["#e8c14a", "#d95f4a"], 0.07, keep=[(3, 3)])


def freeze(s):
    s.island(SNOW, ICE, ["#6fb6df", "#5fa8d4"], depth=6)
    for x, y, h in ((8, 8, 9), (7, 8, 7), (8, 7, 6), (9, 8, 6), (8, 9, 6), (4, 8, 6), (3, 8, 4), (4, 9, 4),
                    (9, 4, 5), (9, 3, 3), (8, 4, 3), (2, 5, 2), (5, 2, 2)):
        for z in range(1, h + 1):
            s.put(x, y, z, s.pick(ICE), "ice" if z % 3 else "matte")
        s.put(x, y, h + 1, SNOW[0])
    s.pool([(2, 2), (3, 2), (2, 3), (3, 3), (4, 2), (3, 4), (4, 3)], "#7fd0f5", "ice")
    s.put(6, 5, 1, "#bff6ff", "glow")
    s.scatter(SNOW, 0.12)


def next_up(s):
    s.island(SNOW, DIRT, STONE, depth=6)
    for x, y in s.cells(6.0):
        height = int(max(0, 5.4 - math.hypot(x - 7, y - 7) * 1.4 + s.rng.random()))
        s.box((x, y, 1), (x, y, height), SNOW)
    s.pine(8, 8, 4, WOOD, ["#3c7a4a", "#35703f"], SNOW, 5)
    s.pine(2, 6, 4, WOOD, ["#3c7a4a", "#35703f"], SNOW)
    s.pine(6, 2, 3, WOOD, ["#3c7a4a", "#35703f"], SNOW)
    s.scatter(SNOW, 0.1)


# file name: (scene, sky at the top, sky at the horizon, stars)
SCENES = {
    "1.8": (bountiful, "#0d4a6b", "#3fb6cf", False),
    "1.9": (combat, "#1a1030", "#5b3f7d", True),
    "1.10": (frostburn, "#274a78", "#e39a6d", False),
    "1.11": (exploration, "#2b3f63", "#c78f7a", False),
    "1.12": (colour, "#4a7fe8", "#ffd1e6", False),
    "1.13": (aquatic, "#0a3a8c", "#2aa3e0", False),
    "1.14": (village, "#5aa7ea", "#ffe3b0", False),
    "1.15": (bees, "#f0a52b", "#ffe9a8", False),
    "1.16": (nether, "#2a0a12", "#a8321f", False),
    "1.17": (geode, "#1d1838", "#6a4aa8", False),
    "1.18": (cliffs, "#3b6fb5", "#cfe4f5", False),
    "1.19": (wild, "#17443f", "#8fc79a", False),
    "1.20": (trails, "#7fb4ea", "#ffdbe6", False),
    "1.20.3": (pots, "#1d1a2c", "#6b4a4a", False),
    "1.20.5": (savanna, "#e0823c", "#ffe1a0", False),
    "1.21": (trials, "#14222b", "#3f7480", False),
    "1.21.2": (bundles, "#5a8fd8", "#f6e3c2", False),
    "1.21.4": (garden, "#5e676b", "#c9d0cf", False),
    "1.21.5": (spring, "#5cb8f0", "#e8f8c8", False),
    "1.21.6": (skies, "#3a86e0", "#bfe6ff", False),
    "1.21.9": (copper, "#2f6a78", "#f2c09a", False),
    "1.21.11": (mounts, "#c2502f", "#ffd08a", False),
    "26.1": (tiny, "#8a9cf0", "#ffdcec", False),
    "26.2": (chaos, "#4a1a2a", "#e0a52f", False),
    "26.3": (wilderness, "#1f3352", "#f0925a", True),
    "26.4": (freeze, "#0c1c44", "#4fb9d8", True),
    "next": (next_up, "#16264a", "#8fb4e0", True),
}


# Inside Blender


def material(name, kind):
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    nodes, links = mat.node_tree.nodes, mat.node_tree.links
    shader = nodes["Principled BSDF"]
    info = nodes.new("ShaderNodeObjectInfo")
    links.new(info.outputs["Color"], shader.inputs["Base Color"])
    shader.inputs["Roughness"].default_value = 0.72
    if kind == "glow":
        links.new(info.outputs["Color"], shader.inputs["Emission Color"])
        links.remove(shader.inputs["Base Color"].links[0])
        shader.inputs["Base Color"].default_value = (0, 0, 0, 1)
        shader.inputs["Emission Strength"].default_value = 1.15
    elif kind in ("water", "ice"):
        shader.inputs["Roughness"].default_value = 0.12
        shader.inputs["Transmission Weight"].default_value = 0.35 if kind == "water" else 0.45
        shader.inputs["IOR"].default_value = 1.2
    return mat


def cube_mesh(name, size, mat):
    import bmesh

    mesh = bpy.data.meshes.new(name)
    work = bmesh.new()
    bmesh.ops.create_cube(work, size=size)
    bmesh.ops.bevel(work, geom=work.edges[:], offset=0.045 * size, segments=2, affect="EDGES")
    work.to_mesh(mesh)
    work.free()
    mesh.materials.append(mat)
    return mesh


def linear(channel):
    return channel / 12.92 if channel <= 0.04045 else ((channel + 0.055) / 1.055) ** 2.4


def render(names, folder, samples):
    from mathutils import Vector

    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    prefs = bpy.context.preferences.addons["cycles"].preferences
    for backend in ("OPTIX", "CUDA", "HIP", "ONEAPI", "METAL"):
        try:
            prefs.compute_device_type = backend
            prefs.get_devices()
            for device in prefs.devices:
                device.use = device.type == backend
            if any(device.use for device in prefs.devices):
                scene.cycles.device = "GPU"
                break
        except TypeError:
            continue
    scene.cycles.samples = samples
    scene.cycles.use_denoising = True
    scene.render.resolution_x, scene.render.resolution_y = WIDTH, HEIGHT
    scene.render.film_transparent = True
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGBA"
    scene.view_settings.view_transform = "Standard"

    camera = bpy.data.objects.new("camera", bpy.data.cameras.new("camera"))
    camera.data.type = "ORTHO"
    direction = Vector((-1, -1, 0.92)).normalized()
    facing = (-direction).to_track_quat("-Z", "Y")
    up = facing @ Vector((0, 1, 0))
    camera.rotation_euler = facing.to_euler()
    scene.collection.objects.link(camera)
    scene.camera = camera

    sun = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN"))
    sun.data.energy = 3.1
    sun.data.angle = math.radians(9)
    sun.data.color = (1.0, 0.95, 0.86)
    sun.rotation_euler = Vector((0.22, 1.0, -1.25)).to_track_quat("-Z", "Y").to_euler()
    scene.collection.objects.link(sun)
    world = bpy.data.worlds.new("world")
    scene.world = world
    world.use_nodes = True
    ambient = world.node_tree.nodes["Background"]

    kinds = ("matte", "glow", "water", "ice")
    meshes = {}
    for kind in kinds:
        mat = material(kind, kind)
        meshes[kind] = cube_mesh(kind, 1.0, mat)
        meshes[kind + "-small"] = cube_mesh(kind + "-small", 0.52, mat)

    for name in names:
        build, top, horizon, _ = SCENES[name]
        grid = Scene(name)
        build(grid)
        sky = [linear((a + 2 * b) / 3) for a, b in zip(rgb(top), rgb(horizon))]
        bright = max(sky)
        ambient.inputs["Color"].default_value = (*[0.45 + 0.55 * c / bright for c in sky], 1)
        ambient.inputs["Strength"].default_value = 0.62
        # Keeps the scene between the top margin and the words at the bottom of the card
        heights = [Vector(at).dot(up) for at in grid.cubes]
        low, high = min(heights) - 0.9, max(heights) + 0.9
        camera.data.ortho_scale = max(22.4, (high - low) * HEIGHT / (LOWEST_PX - HIGHEST_PX))
        middle = (HIGHEST_PX + LOWEST_PX) / 2 - HEIGHT / 2
        centre = Vector((MID, MID, 0))
        lift = (low + high) / 2 + middle * camera.data.ortho_scale / HEIGHT - centre.dot(up)
        camera.location = centre + up * lift + direction * 60
        solid = {at for at, (_, kind) in grid.cubes.items() if not kind.endswith("small")}
        made = []
        for (x, y, z), (colour_, kind) in grid.cubes.items():
            around = ((x + 1, y, z), (x - 1, y, z), (x, y + 1, z), (x, y - 1, z), (x, y, z + 1), (x, y, z - 1))
            if all(at in solid for at in around):
                continue
            cube = bpy.data.objects.new("cube", meshes[kind])
            shade = 0.95 + grid.rng.random() * 0.1
            cube.color = (*[min(1, linear(c) * shade) for c in rgb(colour_)], 1)
            cube.location = (x, y, z - (0.24 if kind.endswith("small") else 0))
            if kind == "water":
                cube.scale.z, cube.location.z = 0.84, z - 0.08
            scene.collection.objects.link(cube)
            made.append(cube)
        scene.render.filepath = os.path.join(folder, name + ".png")
        bpy.ops.render.render(write_still=True)
        for cube in made:
            bpy.data.objects.remove(cube)


# Outside Blender


def compose(name, folder):
    from PIL import Image, ImageChops, ImageDraw, ImageFilter

    _, top, horizon, stars = SCENES[name]
    high, low = rgb(top), rgb(horizon)
    column = Image.new("RGB", (1, HEIGHT))
    for y in range(HEIGHT):
        t = min(1, y / (HEIGHT * 0.86)) ** 1.25
        column.putpixel((0, y), tuple(round(255 * (a + (b - a) * t)) for a, b in zip(high, low)))
    sky = column.resize((WIDTH, HEIGHT))
    if stars:
        rng, draw = random.Random(name), ImageDraw.Draw(sky)
        for _ in range(46):
            x, y, size = rng.randrange(WIDTH), rng.randrange(int(HEIGHT * 0.5)), rng.choice((3, 3, 4, 6))
            tone = tuple(min(255, c + rng.randrange(60, 150)) for c in sky.getpixel((x, y)))
            draw.rectangle((x, y, x + size, y + size), fill=tone)

    halo = Image.new("L", (WIDTH, HEIGHT), 0)
    ImageDraw.Draw(halo).ellipse((90, 230, WIDTH - 90, 950), fill=105)
    halo = halo.filter(ImageFilter.GaussianBlur(130))
    glow = Image.new("RGB", (WIDTH, HEIGHT), tuple(round(255 * min(1, c * 0.6 + 0.42)) for c in low))
    sky = Image.composite(glow, sky, halo)

    art = Image.open(os.path.join(folder, name + ".png")).convert("RGBA")
    bloom = art.convert("RGB").point(lambda v: max(0, v - 215) * 6)
    sky.paste(art, (0, 0), art)
    sky = ImageChops.screen(sky, bloom.filter(ImageFilter.GaussianBlur(22)).point(lambda v: v // 3))
    os.makedirs(OUT, exist_ok=True)
    sky.save(os.path.join(OUT, name + ".jpg"), quality=86, optimize=True, progressive=False)


def option(args, flag, default):
    return args[args.index(flag) + 1] if flag in args else default


def find_blender():
    root = r"C:\Program Files\Blender Foundation"
    if os.path.isdir(root):
        for version in sorted(os.listdir(root), reverse=True):
            path = os.path.join(root, version, "blender.exe")
            if os.path.exists(path):
                return path
    return "blender"


def main():
    args = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else sys.argv[1:]
    names = [n for n in option(args, "--only", "").split(",") if n] or list(SCENES)
    if bpy:
        return render(names, option(args, "--folder", "."), int(option(args, "--samples", "64")))
    import tempfile

    with tempfile.TemporaryDirectory() as made:
        folder = option(args, "--keep", made)
        os.makedirs(folder, exist_ok=True)
        subprocess.run(
            [option(args, "--blender", find_blender()), "-b", "--factory-startup", "--python-exit-code", "1",
             "-P", os.path.abspath(__file__), "--", "--only", ",".join(names), "--folder", folder,
             "--samples", option(args, "--samples", "64")],
            check=True, stdout=subprocess.DEVNULL,
        )
        for name in names:
            compose(name, folder)


if __name__ == "__main__":
    main()
