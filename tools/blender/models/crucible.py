"""Superweapon: a missile silo sunk into a bedrock collar, with two flame trenches, split
blast doors, hold-down clamps, three hooked steadying arms and a service tower."""
import math

from kit import V, X, Y, Z
from works import anchors, foundation, lattice

ARMS = (90, 210, 330)
TRENCHES = (270, 30)
TOWER = 150
# Height of the collar, and of the missile's nozzle when it stands (`missile::PAD`).
TOP = 0.34


def radial(deg):
    a = math.radians(deg)
    return V((math.cos(a), math.sin(a), 0)), V((-math.sin(a), math.cos(a), 0))


def at(deg, r, z, side=0.0):
    d, q = radial(deg)
    return d * r + q * side + Z * z


def beacon(p, at_, r=0.035):
    """Red obstruction light on a short stalk."""
    at_ = V(at_)
    p.cyl(at_ - Z * r * 1.6, at_ - Z * r * 0.3, r * 0.6, "metal_dark", seg=8)
    p.lathe([(r, 0), (r * 0.9, r * 0.8), (r * 0.45, r * 1.3), (0, r * 1.45)], at_ - Z * r * 0.3, "beacon", seg=10)
    if p.hi:
        p.lathe([(r * 1.2, -r * 0.1), (r * 1.2, r * 0.18)], at_ - Z * r * 0.3, "metal_bare", seg=10)


def segment(p, deg, lo, hi, w0, w1, depth, mat, bevel=0.018):
    """Block of a leaning rib between (radius, height) `lo` and `hi`."""
    p.hull([at(deg, r + dr, z, s * w / 2) for (r, z), w in ((lo, w0), (hi, w1)) for dr in (0, depth)
            for s in (-1, 1)], mat, bevel)


def buttress(m, b, deg, index):
    """Three stepped armour blocks with shadow gaps, a ram behind and a lamp on the crown."""
    stations = [((0.98, 0.12), (0.86, 0.44), 0.34, 0.29), ((0.845, 0.47), (0.74, 0.73), 0.28, 0.23),
                ((0.725, 0.76), (0.6, 0.98), 0.22, 0.15)]
    for k, (lo, hi, w0, w1) in enumerate(stations):
        segment(b, deg, lo, hi, w0, w1, 0.2 - 0.025 * k, "paint_primary")
        # Spine plate on the outer face of each block.
        face = [at(deg, lo[0] + 0.2 - 0.025 * k, lo[1] + 0.03, -w0 * 0.26),
                at(deg, lo[0] + 0.2 - 0.025 * k, lo[1] + 0.03, w0 * 0.26),
                at(deg, hi[0] + 0.2 - 0.025 * k, hi[1] - 0.03, w1 * 0.26),
                at(deg, hi[0] + 0.2 - 0.025 * k, hi[1] - 0.03, -w1 * 0.26)]
        b.slab(face, 0.022, "paint_accent" if k == 1 else "paint_trim", out=radial(deg)[0] + Z * 0.4)
    for s in (-1, 1):
        if b.hi:
            b.piston(at(deg, 1.32, 0.12, s * 0.09), at(deg, 0.98, 0.56, s * 0.09), 0.026)
        else:
            b.cyl(at(deg, 1.32, 0.12, s * 0.09), at(deg, 0.98, 0.56, s * 0.09), 0.026, "metal_bare", seg=6, bevel=0)
        b.hinge(at(deg, 1.05, 0.455, s * 0.02), at(deg, 1.05, 0.455, s * 0.12), 0.016)
    b.box((0.13, 0.3, 0.09), at(deg, 1.31, 0.14), "metal_dark", 0.02, rot=("Z", deg))
    if b.hi or index % 2 == 0:
        b.lamp(at(deg, 0.69, 1.02), radial(deg)[0] + Z, 0.025, f"lamp_{index + 1}")


def arm(m, deg, index):
    """A hooked containment arm; the game tips it about its foot."""
    spine = [(0.9, 0.3), (1.07, 0.82), (1.06, 1.38), (0.88, 1.82), (0.6, 2.02), (0.36, 1.9)]
    widths = [0.26, 0.23, 0.2, 0.17, 0.14, 0.09]
    p = m.part(f"arm_{index}", at(deg, 0.9, 0.3))
    d, q = radial(deg)
    p.cyl(at(deg, 0.9, 0.3, -0.19), at(deg, 0.9, 0.3, 0.19), 0.085, "metal_dark", seg=16, bevel=0.015)
    for s in (-1, 1) if p.hi else ():
        p.cyl(at(deg, 0.9, 0.3, s * 0.19), at(deg, 0.9, 0.3, s * 0.215), 0.045, "metal_bare", seg=10)
    for k in range(len(spine) - 1):
        a, c = V((spine[k][0], 0, spine[k][1])), V((spine[k + 1][0], 0, spine[k + 1][1]))
        t = (c - a).normalized()
        # Outward normal of the curve in the arm's own plane.
        n = V((t.z, 0, -t.x))
        def world(v, side):
            return at(deg, v.x, v.z, side)
        a1, c1 = a + t * 0.012, c - t * 0.012
        p.hull([world(v + n * o, s * w / 2) for v, w in ((a1, widths[k]), (c1, widths[k + 1]))
                for o in (-0.055, 0.075 - k * 0.008) for s in (-1, 1)], "paint_primary", 0.015)
        p.cyl(world(a, -widths[k] * 0.36), world(a, widths[k] * 0.36), 0.05, "metal_dark", seg=12 if p.hi else 6, bevel=0.006 if p.hi else 0)
        for s in (-1, 1) if p.hi else ():
            p.hull([world(v - n * o, s * w * 0.36 + u) for v, w in ((a + t * 0.05, widths[k]), (c - t * 0.05, widths[k + 1]))
                    for o in (0.045, 0.085) for u in (-0.012, 0.012)], "metal_dark", 0)
        if k in (1, 2, 3):
            out = 0.075 - k * 0.008
            plate = [world(a + t * 0.09 + n * out, -widths[k] * 0.32), world(a + t * 0.09 + n * out, widths[k] * 0.32),
                     world(c - t * 0.09 + n * out, widths[k + 1] * 0.32), world(c - t * 0.09 + n * out, -widths[k + 1] * 0.32)]
            face, normal = p.slab(plate, 0.02, "paint_accent" if k != 2 else "paint_trim", out=d * n.x + Z * n.z)
            if k == 2:
                p.decal("hazard", face, normal, (0.12, 0.09), up=d * t.x + Z * t.z, under="paint_trim")
    # The pad that steadies the missile.
    p.cyl(at(deg, 0.39, 1.905), at(deg, 0.28, 1.87), 0.03, "metal_bare", seg=8)
    p.box((0.05, 0.2, 0.13), at(deg, 0.27, 1.865), "metal_dark", 0.012, rot=("Z", deg))
    p.box((0.016, 0.17, 0.11), at(deg, 0.244, 1.865), "rubber", 0.004, rot=("Z", deg))
    p.hose([at(deg, 1.0, 0.36, 0.1), at(deg, 1.24, 0.8, 0.11), at(deg, 1.22, 1.35, 0.1), at(deg, 1.0, 1.84, 0.08),
            at(deg, 0.66, 2.1, 0.05)], 0.016, count=2, gap=q * 0.035)
    beacon(p, at(deg, 0.62, 2.11), 0.04)


def collar(b):
    """Uneven bedrock slabs round the mouth, broken where the trenches leave."""
    count = 18
    for i in range(count):
        a0, a1 = i * 360 / count + 1.5, (i + 1) * 360 / count - 1.5
        if any(abs((((a0 + a1) / 2 - t + 180) % 360) - 180) < 18 for t in TRENCHES):
            continue
        top = TOP - 0.025 * ((i * 5) % 3)
        b.hull([at(a, r, z) for a in (a0, a1) for r, z in ((0.39, 0.08), (0.8, 0.08), (0.39, top), (0.66, top))],
               "stone", 0.022)
        # Iron lip, with hazard paint on every other slab.
        b.hull([at(a, r, z) for a in (a0, a1) for r, z in ((0.385, top), (0.45, top), (0.385, top + 0.012),
                                                           (0.45, top + 0.012))], "metal_dark", 0.003)
        if i % 2 == 0:
            mid = (a0 + a1) / 2
            b.decal("hazard", at(mid, 0.55, top + 0.001), Z, (0.17, 0.11), up=radial(mid)[0], under="paint_primary")
    # The shaft: black all the way down, with a scorched ring that glows after a launch.
    seg = 32 if b.hi else 16
    b.cyl((0, 0, 0.09), (0, 0, 0.112), 0.39, "rubber", seg=seg, bevel=0)
    b.lathe([(0.39, 0.0), (0.385, 0.2)], (0, 0, 0.11), "metal_dark", seg=seg, shade=0.25)
    b.lathe([(0.39, 0.0), (0.37, 0.006), (0.31, 0.006)], (0, 0, 0.112), "glass_glow", seg=seg)


def trench(b, deg):
    """A walled channel that takes the exhaust out to a deflector."""
    d, q = radial(deg)
    for s in (-1, 1):
        b.hull([at(deg, r, z, s * (0.22 + w)) for r, z in ((0.36, 0.08), (1.2, 0.08), (0.36, 0.31), (1.2, 0.19))
                for w in (0, 0.09)], "stone", 0.016)
        for r in (0.66, 0.98):
            z = 0.31 - (r - 0.36) / 0.84 * 0.12
            b.decal("hazard", at(deg, r, z + 0.001, s * 0.265), Z + radial(deg)[0] * 0.14, (0.085, 0.3),
                    up=radial(deg)[0], under="paint_primary")
    b.box((0.86, 0.42, 0.024), at(deg, 0.8, 0.105), "metal_dark", 0.004, rot=("Z", deg))
    # Scorched bricks and the heat still in the joints between them.
    for i in range(6):
        r = 0.45 + i * 0.13
        b.box((0.105, 0.38, 0.012), at(deg, r, 0.122), "rubber", 0, rot=("Z", deg))
        b.box((0.02, 0.36, 0.008), at(deg, r + 0.065, 0.122), "glass_glow", 0, rot=("Z", deg))
    b.hull([at(deg, r, z, s * 0.24) for r, z in ((1.16, 0.1), (1.46, 0.1), (1.46, 0.34), (1.4, 0.36))
            for s in (-1, 1)], "metal_dark", 0.02)
    face = [at(deg, 1.17, 0.125, -0.18), at(deg, 1.17, 0.125, 0.18), at(deg, 1.37, 0.31, 0.18),
            at(deg, 1.37, 0.31, -0.18)]
    b.slab(face, 0.014, "rubber", out=Z - d, bolts=False)
    for i in range(3):
        o = (i - 1) * 0.1
        b.tube([at(deg, 1.175, 0.14, o), at(deg, 1.36, 0.315, o)], 0.008, "glass_glow", seg=4, smooth=1)


def doors(m):
    """Two half discs that slide apart along X."""
    for name, side in (("door_l", -1), ("door_r", 1)):
        p = m.part(name, (0, 0, TOP))
        steps = 9 if p.hi else 5
        rim = [(side * 0.46 * math.sin(math.pi * i / (steps - 1)), 0.46 * math.cos(math.pi * i / (steps - 1)))
               for i in range(steps)]
        rim[0], rim[-1] = (side * 0.006, rim[0][1]), (side * 0.006, rim[-1][1])
        p.hull([(x, y, z) for x, y in rim for z in (TOP + 0.008, TOP + 0.05)], "metal_dark", 0.01)
        p.decal("hazard", (side * 0.3, 0.0, TOP + 0.051), Z, (0.3, 0.12), up=X * side, under="paint_primary")
        p.box((0.035, 0.62, 0.012), (side * 0.03, 0, TOP + 0.053), "paint_accent", 0.002)
        for y in (-0.22, 0.22):
            p.box((0.26, 0.05, 0.03), (side * 0.2, y, TOP + 0.06), "paint_primary", 0.008)
            p.piston((side * 0.34, y, TOP + 0.07), (side * 0.12, y, TOP + 0.07), 0.016)


def clamps(m, b):
    """Hold-down claws that take the skirt of the missile; the game folds them out."""
    for i, deg in enumerate((0, 90, 180, 270)):
        d, q = radial(deg)
        for s in (-1, 1):
            b.box((0.07, 0.035, 0.11), at(deg, 0.56, 0.37, s * 0.075), "metal_dark", 0.006, rot=("Z", deg))
        p = m.part(f"clamp_{i}", at(deg, 0.55, 0.42))
        p.cyl(at(deg, 0.55, 0.42, -0.07), at(deg, 0.55, 0.42, 0.07), 0.028, "metal_bare", seg=10)
        p.hull([at(deg, r, z, s * w) for r, z, w in ((0.58, 0.41, 0.05), (0.52, 0.45, 0.05), (0.34, 0.69, 0.035),
                                                     (0.3, 0.65, 0.035)) for s in (-1, 1)], "paint_primary", 0.01)
        p.box((0.055, 0.1, 0.075), at(deg, 0.295, 0.665), "metal_dark", 0.01, rot=("Z", deg))
        p.piston(at(deg, 0.6, 0.38), at(deg, 0.44, 0.55), 0.016)


def tower(m):
    """Lattice mast with the two umbilical booms that reach the missile. It is its own node,
    so that it can go up last while the silo is built."""
    b = m.part("mast")
    d, q = radial(TOWER)
    foot = at(TOWER, 1.18, 0.12)
    b.box((0.46, 0.46, 0.08), foot, "metal_dark", 0.02, rot=("Z", TOWER))
    lattice(b, foot, 0.2, 0.11, 2.86, sides=4, bays=8 if b.hi else 5, r=0.026, mat="paint_primary")
    for z in (1.0, 1.95, 2.95):
        b.box((0.3, 0.3, 0.025), at(TOWER, 1.18, z), "metal_dark", 0.006, rot=("Z", TOWER))
        b.box((0.31, 0.31, 0.03), at(TOWER, 1.18, z + 0.03), "paint_accent", 0.004, rot=("Z", TOWER))
    b.tube([at(TOWER, 1.3, 0.15, 0.1), at(TOWER, 1.27, 1.3, 0.09), at(TOWER, 1.23, 2.4, 0.07),
            at(TOWER, 1.19, 2.9, 0.05)], 0.02, "rubber", seg=6)
    b.cyl(at(TOWER, 1.18, 2.98), at(TOWER, 1.18, 3.2), 0.012, "metal_bare", seg=6)
    beacon(b, at(TOWER, 1.18, 3.24), 0.06)
    for s in (-1, 1):
        beacon(b, at(TOWER, 1.18, 2.08, s * 0.16), 0.032)
    for i, (z, skin) in enumerate(((1.45, 0.25), (2.42, 0.215))):
        p = m.part(f"boom_{i}", at(TOWER, 1.04, z), "mast")
        p.cyl(at(TOWER, 1.04, z - 0.09), at(TOWER, 1.04, z + 0.09), 0.045, "metal_dark", seg=10)
        for s in (-1, 1):
            p.tube([at(TOWER, 1.04, z + 0.05, s * 0.06), at(TOWER, skin + 0.09, z + 0.03, s * 0.04)], 0.018,
                   "paint_primary", seg=6, smooth=1)
            p.tube([at(TOWER, 1.02, z - 0.07, s * 0.05), at(TOWER, 0.62, z + 0.03, s * 0.05)], 0.011, "metal_bare",
                   seg=5, smooth=1)
        for k in range(4):
            r = 0.45 + k * 0.17
            p.box((0.02, 0.13, 0.016), at(TOWER, r, z + 0.04), "metal_dark", 0.002, rot=("Z", TOWER))
        # The coupling plate on the skin, with its hoses looping back.
        p.box((0.07, 0.14, 0.1), at(TOWER, skin + 0.055, z + 0.02), "paint_accent", 0.012, rot=("Z", TOWER))
        p.box((0.02, 0.09, 0.065), at(TOWER, skin + 0.012, z + 0.02), "metal_bare", 0.003, rot=("Z", TOWER))
        for s in (-1, 1):
            if p.hi or s > 0:
                p.hose([at(TOWER, skin + 0.09, z - 0.02, s * 0.04), at(TOWER, 0.55, z - 0.27, s * 0.07),
                        at(TOWER, 0.82, z - 0.25, s * 0.07), at(TOWER, 1.02, z - 0.05, s * 0.05)], 0.018)


def tank(b, deg):
    """Propellant bullet tank on saddles, piped into the collar."""
    d, q = radial(deg)
    mid = at(deg, 1.55, 0.27)
    seg = 18 if b.hi else 10
    r, half = 0.11, 0.17
    b.lathe([(0, -half - 0.06), (r * 0.55, -half - 0.045), (r * 0.88, -half - 0.02), (r, -half), (r, half),
             (r * 0.88, half + 0.02), (r * 0.55, half + 0.045), (0, half + 0.06)], mid, "paint_primary", axis=q,
            seg=seg, shade=0.9)
    for s in (-1, 1):
        b.box((0.19, 0.045, 0.15), mid + q * s * 0.11 - Z * 0.1, "metal_dark", 0.012, rot=("Z", deg))
        b.cyl(mid + q * (s * 0.1 - 0.012), mid + q * (s * 0.1 + 0.012), r + 0.006, "metal_bare", seg=seg)
    b.cyl(mid - q * 0.018, mid + q * 0.018, r + 0.007, "paint_accent", seg=seg)
    b.cyl(mid + Z * r, mid + Z * (r + 0.05), 0.03, "metal_bare", seg=8)
    b.hose([mid + Z * (r + 0.05), at(deg, 1.3, 0.42), at(deg, 0.95, 0.25), at(deg, 0.72, 0.33)], 0.02)


def floodlight(b, deg, r, name):
    foot = at(deg, r, 0.1)
    d, q = radial(deg)
    b.cyl(foot, foot + Z * 0.62, 0.018, "metal_dark", seg=8)
    b.box((0.09, 0.09, 0.03), foot + Z * 0.015, "metal_bare", 0.006)
    b.box((0.05, 0.22, 0.03), foot + Z * 0.63, "metal_dark", 0.006, rot=("Z", deg))
    for i, s in enumerate((-1, 1)):
        b.lamp(foot + Z * 0.67 + q * s * 0.065 - d * 0.02, -d + Z * 0.35, 0.045, name if i == 0 else None)


def build(m):
    b = m.root
    foundation(b, 1.47, 1.47, 0.1, seed=7)
    collar(b)
    for deg in TRENCHES:
        trench(b, deg)
    doors(m)
    clamps(m, b)

    for i, deg in enumerate(ARMS):
        # Cradle the arm turns in.
        for s in (-1, 1):
            b.hull([at(deg, r, z, s * 0.215 + w) for r, z in ((0.72, 0.1), (1.14, 0.1), (0.84, 0.4), (0.98, 0.4))
                    for w in (-0.035, 0.035)], "metal_dark", 0.012)
        arm(m, deg, i)
    for i, deg in enumerate((58, 122, 182, 355)):
        buttress(m, b, deg, i)
    tower(m)
    for deg in (135, 225, 315, 62):
        tank(b, deg)
    floodlight(b, 0, 1.36, "lamp_0")
    floodlight(b, 188, 1.36, "lamp_5")
    floodlight(b, 302, 1.6, "lamp_6")

    # Launch control blockhouse at the near left corner.
    c = V((-0.86, -1.08, 0))
    b.hull([c + V((x, y, z)) for x in (-0.34, 0.34) for y, z in ((-0.24, 0.1), (0.22, 0.1), (-0.2, 0.34), (0.18, 0.4))],
           "paint_primary", 0.025)
    n = V((0, -0.16, 0.99))
    b.decal("hazard", c + V((0.22, 0.0, 0.376)), n, (0.14, 0.11), up=Y)
    b.placard("emblem", c + V((-0.16, 0.0, 0.38)), n, (0.19, 0.19), "paint_accent", up=Y)
    b.louvres(c + V((0.12, -0.235, 0.2)), 0.2, 0.09, 0.025, facing=-Y, slats=4)
    b.decal("pad", c + V((-0.14, -0.233, 0.23)), V((0, -1, 0.17)), (0.28, 0.07), up=Z, under="paint_primary")
    beacon(b, c + V((0.27, 0.12, 0.44)), 0.03)

    # Markings on the deck.
    b.decal("blast", (0.66, -1.3, 0.103), Z, (0.54, 0.135), up=Y, under="paint_primary")
    b.decal("clear", (1.28, -0.5, 0.103), Z, (0.44, 0.11), up=X, under="paint_primary")
    b.placard("number", (1.0, -1.0, 0.16), (0.3, -0.4, 0.8), (0.15, 0.15), "paint_trim")
    b.toolbox((1.2, 0.55, 0.17), (0.18, 0.12, 0.11))
    anchors(b, [(sx * 1.3, sy * 0.75) for sx in (-1, 1) for sy in (-1, 1)], 0.1)
