"""Main tank: four separate track pods on stub sponsons, low split-wedge hull, one slab-sleeved cannon."""
import math

from kit import V, X, Y, Z

PITCH = 0.06  # tread link spacing; view code scrolls each run modulo this
HALF, R, ZC, WIDTH = 0.15, 0.1, 0.11, 0.17


def link(part, x, y, z, angle=0.0):
    """One track link; `angle` turns it around the axle (0 on top of the run)."""
    a = math.radians(angle)
    n = V((-math.sin(a), 0, math.cos(a)))
    at = V((x, y, z))
    part.box((PITCH * 0.84, WIDTH, 0.018), at, "rubber", bevel=0.004, rot=("Y", -angle))
    if part.hi:
        part.box((PITCH * 0.3, WIDTH * 0.92, 0.014), at + n * 0.012, "metal_dark", bevel=0, rot=("Y", -angle))
        for s in (-1, 1):
            part.box((PITCH * 0.6, 0.02, 0.012), at + n * 0.011 + Y * s * WIDTH * 0.49, "metal_bare", bevel=0,
                     rot=("Y", -angle))
        part.box((PITCH * 0.36, 0.018, 0.022), at - n * 0.016, "metal_dark", bevel=0, rot=("Y", -angle))


def wheel(w, cx, cy):
    w.cyl((cx, cy - 0.06, ZC), (cx, cy + 0.06, ZC), R - 0.028, "metal_dark", seg=20 if w.hi else 14)
    teeth = 10 if w.hi else 6
    for i in range(teeth):
        a = math.tau * i / teeth
        w.box((0.026, 0.1, 0.022), (cx + math.cos(a) * (R - 0.024), cy, ZC + math.sin(a) * (R - 0.024)),
              "metal_bare", bevel=0, rot=("Y", 90 - math.degrees(a)))
    for side in (-1, 1):
        face = cy + side * 0.06
        w.lathe([(0.064, 0), (0.058, 0.014), (0.046, 0.004), (0.026, 0.012), (0.024, 0.03), (0, 0.032)],
                (cx, face, ZC), "paint_trim", axis=Y * side, seg=16)
        w.cyl((cx, face + side * 0.028, ZC), (cx, face + side * 0.042, ZC), 0.012, "metal_bare", seg=8)
        for i in range(6 if w.hi else 3):
            a = math.tau * i / (6 if w.hi else 3)
            # Lightening holes and hub bolts make the spin readable.
            at = V((cx + math.cos(a) * 0.04, face + side * 0.006, ZC + math.sin(a) * 0.04))
            w.cyl(at, at + Y * side * 0.012, 0.01, "rubber" if i % 2 else "metal_bare", seg=8, bevel=0)


def pod(m, name, cx, cy, s):
    """Static parts of one track unit: bogie, suspension, fixed end links, layered armour."""
    b = m.root
    for dx in (-0.052, 0.052):
        b.cyl((cx + dx, cy - 0.062, 0.07), (cx + dx, cy + 0.062, 0.07), 0.04, "metal_dark", seg=16)
        b.cyl((cx + dx, cy + s * 0.062, 0.07), (cx + dx, cy + s * 0.082, 0.07), 0.017, "metal_bare", seg=8)
        b.box((0.024, 0.02, 0.085), (cx + dx * 0.7, cy + s * 0.07, 0.108), "metal_dark", 0.005,
              rot=("Y", 22 if dx > 0 else -22))
        b.spring((cx + dx * 1.05, cy - s * 0.048, 0.085), (cx + dx * 0.4, cy - s * 0.048, 0.2), 0.022, 5, 0.005)
    b.box((0.2, 0.035, 0.035), (cx, cy, 0.145), "metal_dark", 0.008)
    arc = 5 if b.hi else 3
    for dx, start in ((HALF, -90), (-HALF, 90)):
        for i in range(arc):
            a = math.radians(start + 180 / arc * (i + 0.5))
            link(b, cx + dx + math.cos(a) * R, cy, ZC + math.sin(a) * R, math.degrees(a) - 90)

    # Armour cap: a shell, then a separate lifted plate with a shadow gap under it.
    b.hull([(cx + x, cy + y, z) for y in (-0.095, 0.095)
            for x, z in ((-0.25, 0.19), (-0.17, 0.246), (0.17, 0.246), (0.25, 0.19), (-0.17, 0.228), (0.17, 0.228))],
           "paint_primary", 0.01)
    for x in (-0.13, 0.13):
        b.box((0.03, 0.14, 0.016), (cx + x, cy, 0.252), "metal_dark", 0)
    b.plate((0.33, 0.165), (cx, cy, 0.267), "paint_primary", thick=0.016)
    b.plate((0.17, 0.11), (cx - 0.015, cy, 0.281), "paint_accent", thick=0.012)
    # Warning stripes across the leading slope, a lifting mark on the trailing one.
    slope = math.atan2(0.056, 0.08)
    front = (math.sin(slope), 0, math.cos(slope))
    b.decal("stripes", (cx + 0.208, cy, 0.2195), front, (0.15, 0.045), up=Y)
    b.decal("arrow", (cx - 0.208, cy - 0.04, 0.2195), (-front[0], 0, front[2]), (0.045, 0.045), up=X)
    b.decal("tow", (cx - 0.208, cy + 0.04, 0.2195), (-front[0], 0, front[2]), (0.04, 0.04))

    # Outer skirt: two hinged doors with the running gear showing between them.
    for x0, x1 in ((-0.165, -0.012), (0.012, 0.165)):
        quad = [(cx + x0 + (0.035 if x0 < -0.1 else 0), cy + s * 0.1, 0.095),
                (cx + x1 - (0.035 if x1 > 0.1 else 0), cy + s * 0.1, 0.095),
                (cx + x1, cy + s * 0.1, 0.212), (cx + x0, cy + s * 0.1, 0.212)]
        b.slab(quad, 0.014, "paint_primary", out=(0, s, 0))
        b.hinge((cx + x0 + 0.025, cy + s * 0.112, 0.214), (cx + x1 - 0.025, cy + s * 0.112, 0.214), 0.01)
    # Sponson to the hull with its inner machinery.
    b.box((0.12, 0.1, 0.08), (cx, cy - s * 0.125, 0.17), "metal_dark", 0.015)
    for dx in (-0.045, 0.0, 0.045):
        b.cyl((cx + dx, cy - s * 0.1, 0.17), (cx + dx + 0.012, cy - s * 0.1, 0.17), 0.052, "metal_bare", seg=12, bevel=0)
    b.piston((cx - 0.11, cy - s * 0.12, 0.25), (cx + 0.02, cy - s * 0.09, 0.14), 0.015)
    b.hose([(cx + 0.04, cy - s * 0.17, 0.25), (cx + 0.085, cy - s * 0.125, 0.24), (cx + 0.1, cy - s * 0.085, 0.185),
            (cx + 0.07, cy - s * 0.07, 0.14)], 0.007, count=2, gap=(0.022, 0, 0))


def build(m):
    b = m.root
    pods = {}
    for name, x, y in (("fl", 0.31, 0.32), ("fr", 0.31, -0.32), ("bl", -0.31, 0.32), ("br", -0.31, -0.32)):
        node = pods[name] = m.part(f"pod_{name}", (x, y, ZC))
        for k, dx in enumerate((-HALF, HALF)):
            wheel(m.part(f"wheel_{name}{k}", (x + dx, y, ZC), node), x + dx, y)
        pod(m, name, x, y, 1 if y > 0 else -1)
    # Each side's runs scroll together, so the front node carries both pods' links.
    for side, y in (("l", 0.32), ("r", -0.32)):
        for run, z, flip in (("top", ZC + R, 0), ("bot", ZC - R, 180)):
            tread = m.part(f"tread_{run}_f{side}", (0.31, y, z), pods[f"f{side}"])
            m.part(f"tread_{run}_b{side}", (-0.31, y, z), pods[f"b{side}"])
            for cx in (0.31, -0.31):
                for i in range(int(2 * HALF / PITCH + 0.5)):
                    link(tread, cx - HALF + PITCH * (i + 0.5), y, z, flip)

    hull(m, b)
    turret(m, b)


def hull(m, b):
    # Low wedge with a notched prow.
    b.hull([(x, s * y, z) for s in (-1, 1) for x, y, z in (
        (-0.52, 0.19, 0.2), (-0.52, 0.2, 0.34), (0.3, 0.21, 0.14), (0.3, 0.22, 0.35), (-0.42, 0.2, 0.14))],
        "paint_primary", 0.022)
    for s in (-1, 1):
        b.hull([(x, s * y, z) for x, y, z in (
            (0.28, 0.05, 0.16), (0.28, 0.22, 0.16), (0.28, 0.05, 0.355), (0.28, 0.22, 0.355),
            (0.58, 0.07, 0.17), (0.54, 0.17, 0.17), (0.58, 0.07, 0.215), (0.54, 0.17, 0.215))], "paint_primary", 0.015)
        # Applique glacis plate on each prong, lifted off the hull.
        face, n = b.slab([(0.33, s * 0.07, 0.339), (0.33, s * 0.2, 0.339), (0.52, s * 0.165, 0.245),
                          (0.52, s * 0.08, 0.245)], 0.02, "paint_trim", out=(0.45, 0, 1))
        b.decal("chevrons", face - V((0.02, 0, -0.01)), n, (0.07, 0.07), up=X, under="paint_trim")
        b.lamp((0.548, s * 0.14, 0.195), X, 0.022, f"lamp_{0 if s < 0 else 1}")
        if b.hi:
            b.tube([(0.55, s * 0.105, 0.19), (0.595, s * 0.11, 0.2), (0.595, s * 0.17, 0.2), (0.55, s * 0.175, 0.19)],
                   0.006, "metal_bare", seg=5, smooth=1)
        b.towhook((0.575, s * 0.08, 0.17), X, 0.02)
        b.towhook((-0.53, s * 0.17, 0.215), -X, 0.02)
        # Deck edge: raised side coaming, handrail, pipes and cables along the flank.
        b.slab([(-0.5, s * 0.15, 0.342), (0.27, s * 0.16, 0.351), (0.27, s * 0.215, 0.351), (-0.5, s * 0.2, 0.342)],
               0.012, "paint_primary", out=(0, 0, 1), bolts=False)
        b.rivets((-0.47, s * 0.188, 0.356), (0.24, s * 0.205, 0.364), 11)
        b.rail([(-0.12, s * 0.228, 0.29), (0.02, s * 0.232, 0.292), (0.16, s * 0.235, 0.294)], 0.052, 0.006)
        b.hose([(-0.46, s * 0.205, 0.22), (-0.2, s * 0.222, 0.235), (0.02, s * 0.228, 0.2), (0.25, s * 0.224, 0.24),
                (0.31, s * 0.19, 0.29)], 0.008, count=3)
        b.louvres((-0.06, s * 0.21, 0.255), 0.13, 0.06, 0.022, facing=Y * s, slats=4)
    # Prow crotch: final drive cover and spare links.
    b.box((0.2, 0.06, 0.08), (0.34, 0, 0.21), "metal_dark")
    b.cyl((0.4, -0.075, 0.2), (0.4, 0.075, 0.2), 0.026, "metal_bare", seg=12)
    for x in (0.335, 0.385):
        link(b, x, 0.0, 0.262)
    b.towhook((0.445, 0, 0.215), X, 0.018)

    # Engine deck: access hatches, twin louvres, grab handles.
    for s in (-1, 1):
        b.plate((0.17, 0.13), (-0.39, s * 0.08, 0.356), "paint_primary", thick=0.014)
        if b.hi:
            for i in range(5):
                b.box((0.018, 0.1, 0.006), (-0.445 + 0.028 * i, s * 0.08, 0.365), "rubber", 0)
        b.hinge((-0.47, s * 0.04, 0.362), (-0.47, s * 0.12, 0.362), 0.008)
        b.handle((-0.31, s * 0.05, 0.362), (-0.31, s * 0.12, 0.362))
    b.decal("no_step", (-0.262, 0.15, 0.3545), Z, (0.13, 0.033), up=X)
    b.decal("karst", (-0.262, -0.15, 0.3545), Z, (0.13, 0.033), up=X)
    # Stern: transom plate, ladder, mufflers with heat shields.
    b.box((0.04, 0.16, 0.1), (-0.54, 0, 0.265), "metal_dark")
    b.louvres((-0.562, 0, 0.268), 0.12, 0.065, 0.022, facing=-X, slats=4)
    b.ladder((-0.52, 0.185, 0.2), (-0.52, 0.185, 0.35), 0.05, (-0.035, 0, 0))
    b.decal("hot", (-0.523, -0.125, 0.232), (-1, 0, 0), (0.1, 0.026))
    for i, s in enumerate((-1, 1)):
        b.cyl((-0.51, s * 0.13, 0.28), (-0.58, s * 0.13, 0.31), 0.044, "metal_dark", seg=16)
        b.cyl((-0.575, s * 0.13, 0.308), (-0.6, s * 0.13, 0.319), 0.052, "metal_bare", seg=16)
        b.cyl((-0.596, s * 0.13, 0.317), (-0.603, s * 0.13, 0.32), 0.034, "rubber", seg=12, bevel=0)
        for k in range(3 if b.hi else 0):
            x = -0.525 - 0.016 * k
            b.cyl((x, s * 0.13, 0.286 + 0.0069 * k), (x - 0.006, s * 0.13, 0.2885 + 0.0069 * k), 0.051, "metal_bare",
                  seg=16, bevel=0)
        m.empty(f"exhaust_{i}", (-0.61, s * 0.13, 0.323))
    # Stowage along the rear flanks.
    b.toolbox((-0.3, 0.232, 0.3), (0.17, 0.066, 0.07))
    b.roll((-0.4, -0.232, 0.3), (-0.19, -0.232, 0.3), 0.038)
    b.toolbox((-0.1, -0.205, 0.372), (0.1, 0.04, 0.035), "paint_accent")

    # Driver's hatch with periscopes, and a fuel cap.
    b.hatch((0.2, -0.11, 0.352), 0.05, "paint_accent")
    b.hinge((0.14, -0.14, 0.368), (0.14, -0.08, 0.368), 0.009)
    for y in (-0.145, -0.11, -0.075):
        b.box((0.022, 0.024, 0.022), (0.265, y, 0.362), "metal_dark", 0.003)
        b.box((0.004, 0.018, 0.012), (0.277, y, 0.364), "glass_glow", 0)
    b.cyl((0.19, 0.13, 0.35), (0.19, 0.13, 0.37), 0.028, "metal_bare", seg=12)
    b.cyl((0.19, 0.13, 0.368), (0.19, 0.13, 0.378), 0.012, "metal_dark", seg=8)
    b.decal("service", (0.13, 0.13, 0.3535), Z, (0.075, 0.019), up=X)

    # Turret ring with its drive teeth.
    b.cyl((-0.03, 0, 0.34), (-0.03, 0, 0.385), 0.21, "metal_dark", seg=28, bevel=0.01)
    for i in range(36 if b.hi else 0):
        a = math.tau * i / 36
        b.box((0.02, 0.016, 0.018), (-0.03 + math.cos(a) * 0.215, math.sin(a) * 0.215, 0.366), "metal_bare", 0,
              rot=("Z", math.degrees(a)))


def turret(m, b):
    t = m.part("turret", (-0.03, 0, 0.385))
    # Faceted casemate.
    t.hull([(x, y, z) for x, y, z in (
        (-0.27, -0.19, 0.39), (-0.27, 0.19, 0.39), (0.04, -0.23, 0.39), (0.04, 0.23, 0.39),
        (0.21, -0.1, 0.39), (0.21, 0.1, 0.39), (-0.25, -0.15, 0.53), (-0.25, 0.15, 0.53),
        (0.0, -0.17, 0.53), (0.0, 0.17, 0.53), (0.13, -0.08, 0.5), (0.13, 0.08, 0.5))], "paint_primary", 0.018)

    def on_side(s, x, z):
        """Point on the turret's flank at height z."""
        f = (z - 0.39) / 0.14
        return V((x, s * (0.19 + (x + 0.27) * 0.129 - f * (0.04 + (x + 0.27) * 0.0)), z))

    for s in (-1, 1):
        face, n = t.slab([on_side(s, -0.245, 0.405), on_side(s, -0.03, 0.405), on_side(s, -0.045, 0.515),
                          on_side(s, -0.235, 0.515)], 0.022, "paint_primary", out=(0, s, 0))
        up = Z - n * Z.dot(n)
        right = up.cross(n).normalized()
        if s > 0:
            t.decal("emblem", face, n, (0.092, 0.092), up=up)
        else:
            t.number(face, n, 0.085, up=up)
        # Front cheek, a second layer of armour.
        t.slab([(0.035, s * 0.222, 0.4), (0.19, s * 0.108, 0.4), (0.125, s * 0.092, 0.49), (0.01, s * 0.172, 0.515)],
               0.024, "paint_trim", out=(1, s, 0.5))
        t.handle((-0.21, s * 0.163, 0.535), (-0.08, s * 0.176, 0.535), (0, s * 0.022, 0.012))
        t.rivets((-0.23, s * 0.135, 0.533), (-0.01, s * 0.15, 0.533), 6)
        # Grenade cups on a bracket.
        t.box((0.14, 0.015, 0.02), (0.02, s * 0.215, 0.43), "metal_dark", 0.004, rot=("Z", -s * 22))
        for i in range(3):
            a = V((-0.03 + 0.045 * i, s * (0.235 - 0.018 * i), 0.428))
            d = V((0.45, s * 0.75, 0.6)).normalized()
            t.cyl(a, a + d * 0.075, 0.018, "metal_dark", seg=10)
            t.cyl(a + d * 0.07, a + d * 0.08, 0.021, "metal_bare", seg=10)
            t.cyl(a + d * 0.079, a + d * 0.081, 0.012, "rubber", seg=8, bevel=0)

    # Roof: accent plate, cupola with vision blocks, loader hatch, sensors, vents.
    t.plate((0.16, 0.135), (-0.015, -0.072, 0.54), "paint_accent", thick=0.014)
    t.decal("emblem", (-0.015, -0.072, 0.548), Z, (0.11, 0.11), up=X, under="paint_accent")
    t.cyl((-0.15, 0.08, 0.53), (-0.15, 0.08, 0.565), 0.067, "metal_dark", seg=20)
    for i in range(6):
        a = math.tau * i / 6
        at = V((-0.15 + math.cos(a) * 0.066, 0.08 + math.sin(a) * 0.066, 0.55))
        t.box((0.012, 0.03, 0.018), at, "glass_glow", 0, rot=("Z", math.degrees(a)))
    t.hatch((-0.15, 0.08, 0.565), 0.05)
    t.hinge((-0.21, 0.055, 0.577), (-0.21, 0.105, 0.577), 0.008)
    t.hatch((-0.14, -0.08, 0.532), 0.05)
    t.hinge((-0.2, -0.105, 0.545), (-0.2, -0.055, 0.545), 0.008)
    t.sensors((0.03, 0.105, 0.567), X)
    t.box((0.05, 0.05, 0.02), (0.03, 0.105, 0.537), "metal_dark", 0.004)
    t.hose([(0.0, 0.11, 0.55), (-0.05, 0.14, 0.545), (-0.09, 0.145, 0.54), (-0.1, 0.12, 0.535)], 0.006, count=2)
    t.cyl((0.07, -0.05, 0.515), (0.07, -0.05, 0.535), 0.028, "metal_dark", seg=12)
    t.cyl((0.07, -0.05, 0.532), (0.07, -0.05, 0.542), 0.034, "paint_primary", seg=12)
    # Rear bustle: ribbed box in a tubular rack, with a rolled tarpaulin and aerials.
    t.box((0.08, 0.28, 0.085), (-0.305, 0, 0.45), "paint_primary", 0.016)
    for y in (-0.095, 0, 0.095):
        t.box((0.092, 0.016, 0.095), (-0.305, y, 0.45), "metal_dark", 0.005)
    t.rail([(-0.29, -0.165, 0.44), (-0.37, -0.15, 0.44), (-0.37, 0.15, 0.44), (-0.29, 0.165, 0.44)], 0.058, 0.007)
    t.roll((-0.335, -0.12, 0.515), (-0.335, 0.12, 0.515), 0.031)
    t.number((-0.348, -0.048, 0.45), (-1, 0, 0), 0.06)
    t.antenna((-0.22, -0.11, 0.53), 0.34)
    t.antenna((-0.22, 0.14, 0.53), 0.2)

    gun = m.part("barrel", (0.12, 0, 0.45), t)
    gun.hull([(x, s * y, 0.45 + z) for s in (-1, 1) for x, y, z in (
        (0.14, 0.085, -0.055), (0.14, 0.085, 0.055), (0.25, 0.06, -0.042), (0.25, 0.06, 0.042))], "paint_accent", 0.012)
    for y in (-0.055, 0.055):
        for z in (0.42, 0.48):
            gun.bolt((0.232, y * 1.18, z), Y * (1 if y > 0 else -1), 0.009)
    gun.cyl((0.22, 0, 0.45), (0.78, 0, 0.45), 0.029, "metal_dark", seg=18)
    # Recoil cylinders under the mantlet.
    for y in (-0.038, 0.038):
        gun.piston((0.22, y, 0.405), (0.39, y, 0.415), 0.012)
    # Flat cooling slabs above and below the tube, tied by collars, with slots showing the tube.
    for z, s in ((0.49, 1), (0.41, -1)):
        for x in (0.365, 0.49):
            gun.box((0.085, 0.056, 0.016), (x, 0, z), "paint_primary", 0.005)
        for y in (-0.022, 0.022):
            gun.box((0.27, 0.01, 0.01), (0.43, y, z - s * 0.01), "metal_dark", 0)
    for x in (0.33, 0.53):
        gun.cyl((x - 0.004, 0, 0.45), (x + 0.036, 0, 0.45), 0.047, "metal_bare", seg=16)
    gun.hose([(0.24, 0.06, 0.47), (0.33, 0.052, 0.47), (0.5, 0.05, 0.465), (0.56, 0.032, 0.452)], 0.006, count=1)
    for x in (0.6, 0.63, 0.66):
        gun.cyl((x, 0, 0.45), (x + 0.012, 0, 0.45), 0.035, "metal_bare", seg=16, bevel=0)
    # Muzzle brake: two cheeks between end rings, open between.
    for s in (-1, 1):
        gun.box((0.1, 0.018, 0.065), (0.75, s * 0.04, 0.45), "metal_dark", 0.006)
        for x in (0.73, 0.765):
            gun.box((0.012, 0.022, 0.04), (x, s * 0.04, 0.45), "rubber", 0)
    for x in (0.705, 0.795):
        gun.cyl((x - 0.008, 0, 0.45), (x + 0.008, 0, 0.45), 0.042, "metal_bare", seg=16)
    gun.cyl((0.801, 0, 0.45), (0.806, 0, 0.45), 0.022, "rubber", seg=12, bevel=0)
    m.empty("muzzle_0", (0.81, 0, 0.45), gun)
