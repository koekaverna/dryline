"""Harvester: low six-wheeled hauler, offset cab, ribbed glass trough, toothed lifting comb."""
import math

from gear import wheel
from kit import V, X, Y, Z


def build(m):
    b = m.root
    for side, s in (("l", 1), ("r", -1)):
        b.prism([(-0.62, 0.17), (0.5, 0.17), (0.56, 0.23), (0.56, 0.3), (-0.62, 0.3)], s * 0.19, s * 0.25, "metal_dark")
        for i, x in enumerate((-0.43, -0.03, 0.37)):
            w = m.part(f"wheel_{side}{i}", (x, s * 0.4, 0.17))
            wheel(w, (x, s * 0.4, 0.17), 0.17, 0.15)
            b.cyl((x, s * 0.2, 0.17), (x, s * 0.36, 0.17), 0.035, "metal_dark")
            b.piston((x - 0.1, s * 0.27, 0.31), (x, s * 0.31, 0.19), 0.018)
        # Fender shelves over each wheel, stepped so the six read from above.
        for x in (-0.43, -0.03, 0.37):
            b.hull([(x - 0.18, s * 0.31, 0.36), (x + 0.18, s * 0.31, 0.36), (x - 0.11, s * 0.31, 0.4),
                    (x + 0.11, s * 0.31, 0.4), (x - 0.18, s * 0.47, 0.36), (x + 0.18, s * 0.47, 0.36),
                    (x - 0.11, s * 0.47, 0.39), (x + 0.11, s * 0.47, 0.39)], "paint_primary", 0.012)
            b.plate((0.14, 0.09), (x, s * 0.39, 0.4), "paint_accent", thick=0.012)

    b.box((1.08, 0.38, 0.14), (-0.06, 0, 0.27), "metal_dark", 0.03)
    b.hull([(-0.66, -0.3, 0.33), (-0.66, 0.3, 0.33), (0.52, -0.3, 0.33), (0.52, 0.3, 0.33),
            (-0.64, -0.29, 0.39), (-0.64, 0.29, 0.39), (0.5, -0.29, 0.39), (0.5, 0.29, 0.39)], "paint_primary")

    # Cab, front left only: the right side carries the lift duct.
    b.hull([(0.14, 0.03, 0.39), (0.14, 0.31, 0.39), (0.52, 0.03, 0.39), (0.52, 0.31, 0.39),
            (0.16, 0.05, 0.66), (0.16, 0.29, 0.66), (0.36, 0.05, 0.66), (0.36, 0.29, 0.66)], "paint_primary", 0.025)
    b.hull([(0.515, 0.055, 0.46), (0.515, 0.285, 0.46), (0.385, 0.065, 0.625), (0.385, 0.275, 0.625),
            (0.49, 0.055, 0.46), (0.49, 0.285, 0.46), (0.36, 0.065, 0.625), (0.36, 0.275, 0.625)], "metal_dark", 0.006)
    b.cyl((0.45, 0.17, 0.46), (0.385, 0.17, 0.645), 0.008, "paint_primary", seg=6)
    b.hull([(0.2, 0.305, 0.49), (0.45, 0.305, 0.49), (0.34, 0.3, 0.61), (0.2, 0.3, 0.61),
            (0.2, 0.33, 0.49), (0.45, 0.33, 0.49), (0.34, 0.31, 0.61), (0.2, 0.31, 0.61)], "metal_dark", 0.005)
    b.plate((0.18, 0.2), (0.26, 0.17, 0.668), "paint_accent")
    b.antenna((0.18, 0.27, 0.67), 0.36)
    for y in (0.08, 0.26):
        b.lamp((0.38, y, 0.66), X, 0.022, f"lamp_{0 if y < 0.2 else 1}")

    # Lift duct: armoured chute from the comb up into the trough.
    b.prism([(0.6, 0.27), (0.66, 0.35), (0.16, 0.58), (0.0, 0.58), (0.0, 0.48), (0.14, 0.48)], -0.27, -0.03,
            "paint_primary", 0.02)
    for t in (0.2, 0.45, 0.7):
        x, z = 0.66 - 0.5 * t, 0.35 + 0.23 * t
        b.box((0.045, 0.27, 0.035), (x, -0.15, z), "metal_dark", rot=("Y", 25))
    b.piston((0.5, -0.29, 0.34), (0.22, -0.29, 0.5))

    # Trough: flared walls with ribs, open top.
    x0, x1 = -0.66, 0.06
    for s in (-1, 1):
        b.hull([(x0 + 0.04, s * 0.2, 0.39), (x1, s * 0.2, 0.39), (x0 - 0.02, s * 0.36, 0.63), (x1 + 0.04, s * 0.36, 0.63),
                (x0 + 0.04, s * 0.24, 0.39), (x1, s * 0.24, 0.39), (x0 - 0.02, s * 0.4, 0.63), (x1 + 0.04, s * 0.4, 0.63)],
               "paint_primary", 0.012)
        for x in (-0.54, -0.3, -0.06):
            b.hull([(x, s * 0.23, 0.39), (x + 0.05, s * 0.23, 0.39), (x, s * 0.405, 0.63), (x + 0.05, s * 0.405, 0.63),
                    (x, s * 0.26, 0.39), (x + 0.05, s * 0.26, 0.39), (x, s * 0.43, 0.63), (x + 0.05, s * 0.43, 0.63)],
                   "paint_accent", 0.008)
        b.tube([(x0 - 0.02, s * 0.385, 0.645), (x1 + 0.04, s * 0.385, 0.645)], 0.022, "metal_dark", seg=8, smooth=1)
    for x, lean in ((x0, -0.02), (x1, 0.04)):
        b.hull([(x + d, s * w, z) for d, z, w in ((0, 0.39, 0.22), (lean, 0.63, 0.38)) for s in (-1, 1)]
               + [(x + d + 0.04, s * w, z) for d, z, w in ((0, 0.39, 0.22), (lean, 0.63, 0.38)) for s in (-1, 1)],
               "paint_primary", 0.012)
        b.tube([(x + lean + 0.02, -0.385, 0.645), (x + lean + 0.02, 0.385, 0.645)], 0.022, "metal_dark", seg=8, smooth=1)
    b.box((0.66, 0.42, 0.02), (-0.3, 0, 0.4), "metal_dark")

    cargo = m.part("cargo", (-0.3, 0, 0.41))
    cargo.box((0.6, 0.44, 0.03), (-0.3, 0, 0.42), "rubber", 0)
    cargo.chunks((-0.3, 0, 0.45), (0.25, 0.17), 46, 0.065)
    for seed, (x, y) in enumerate(((-0.46, -0.11), (-0.4, 0.12), (-0.24, -0.02), (-0.14, 0.13), (-0.13, -0.14))):
        cargo.shards((x, y, 0.49), (0.04, 0.04), 2, 0.09, seed=seed + 9)

    # Power pack and stacks, rear.
    for i, s in enumerate((-1, 1)):
        base = V((-0.72, s * 0.2, 0.33))
        b.cyl(base, base + Z * 0.33, 0.045, "metal_dark", seg=12)
        b.cyl(base + Z * 0.3, base + Z * 0.43, 0.035, "metal_bare", seg=12)
        for h in (0.1, 0.16, 0.22):
            b.cyl(base + Z * h, base + Z * (h + 0.025), 0.058, "metal_bare", seg=12)
        m.empty(f"exhaust_{i}", base + Z * 0.45)
    b.box((0.1, 0.3, 0.2), (-0.71, 0, 0.3), "paint_primary", 0.025)
    b.vent((0.16, 0.24), (-0.765, 0, 0.3), rot=("Y", -90))
    for s in (-1, 1):
        b.lamp((-0.67, s * 0.3, 0.36), -X, 0.018)
        b.tube([(-0.68, s * 0.12, 0.38), (-0.6, s * 0.25, 0.47), (-0.45, s * 0.24, 0.4)], 0.014, "rubber")
        b.cyl((-0.3, s * 0.27, 0.27), (0.14, s * 0.27, 0.27), 0.055, "metal_bare", seg=14, bevel=0.015)
        for x in (-0.22, 0.06):
            b.cyl((x - 0.015, s * 0.27, 0.27), (x + 0.015, s * 0.27, 0.27), 0.061, "metal_dark", seg=14)
    b.rail([(-0.02, -0.29, 0.39), (0.12, -0.29, 0.39)])
    for y in (-0.3, 0.3):
        b.rivets((-0.6, y, 0.392), (-0.45, y, 0.392), 3)
    b.stripes((0.522, -0.01, 0.34), 5, (0, 0.06, 0), (0.014, 0.028, 0.07), rot=("X", 35))
    b.handle((0.2, 0.31, 0.43), (0.42, 0.31, 0.43), (0, 0.03, 0))
    b.hatch((0.1, -0.14, 0.58), 0.05)
    for s in (-1, 1):
        b.tube([(0.14, s * 0.05, 0.42), (0.08, s * 0.1, 0.46), (0.07, s * 0.2, 0.5)], 0.012, "rubber")

    # Comb: fixed yoke, moving tine bar.
    for s in (-1, 1):
        b.prism([(0.45, 0.24), (0.72, 0.19), (0.74, 0.25), (0.47, 0.35)], s * 0.32, s * 0.37, "paint_accent", 0.012)
        b.piston((0.45, s * 0.3, 0.39), (0.66, s * 0.345, 0.25), 0.02)
    comb = m.part("comb", (0.71, 0, 0.21))
    comb.cyl((0.71, -0.46, 0.21), (0.71, 0.46, 0.21), 0.038, "metal_dark", seg=12)
    comb.prism([(0.67, 0.23), (0.73, 0.26), (0.79, 0.21), (0.73, 0.19)], -0.45, 0.45, "paint_accent", 0.012)
    for i in range(11):
        y = -0.42 + 0.084 * i
        comb.tube([(0.75, y, 0.215), (0.83, y, 0.15), (0.87, y, 0.065), (0.93, y, 0.045)], 0.016, "metal_bare",
                  seg=5, smooth=3)
        comb.cyl((0.71, y - 0.018, 0.21), (0.71, y + 0.018, 0.21), 0.05, "metal_bare", seg=8)
    for s in (-1, 1):
        comb.hull([(x, s * y, z) for y in (0.45, 0.49)
                   for x, z in ((0.66, 0.16), (0.66, 0.27), (0.76, 0.27), (0.9, 0.06), (0.8, 0.05))], "paint_primary", 0.01)
    detail(m, b)


def detail(m, b):
    """Service fittings: cab glazing and guards, hydraulics, stowage and markings."""
    for s in (-1, 1):
        # Deck coaming with rivets, hydraulic mains along the chassis, ladders to the deck.
        b.rivets((-0.58, s * 0.286, 0.394), (0.1, s * 0.286, 0.394), 12)
        b.hose([(-0.55, s * 0.262, 0.3), (-0.3, s * 0.262, 0.325), (0.0, s * 0.265, 0.31), (0.3, s * 0.262, 0.325),
                (0.46, s * 0.27, 0.34)], 0.009, count=3)
        b.towhook((-0.68, s * 0.22, 0.24), -X, 0.022)
        b.lamp((-0.665, s * 0.25, 0.3), -X, 0.014)
        b.hinge((-0.62, s * 0.392, 0.655), (-0.34, s * 0.392, 0.655), 0.01)
        b.hinge((-0.26, s * 0.392, 0.655), (0.02, s * 0.392, 0.655), 0.01)
        for x in (-0.43, -0.03, 0.37):
            b.spring((x + 0.1, s * 0.28, 0.31), (x + 0.02, s * 0.31, 0.2), 0.024, 5, 0.005)
            b.decal("stripes", (x, s * 0.4715, 0.3645), (0, s, 0.15), (0.16, 0.012))
    b.ladder((0.3, 0.315, 0.2), (0.3, 0.315, 0.46), 0.06, (0, 0.045, 0))
    b.toolbox((-0.6, 0.0, 0.5), (0.07, 0.2, 0.07))
    # Cab: door seam, roof rail, window guard, wiper, horn.
    b.rail([(0.16, 0.05, 0.66), (0.16, 0.29, 0.66), (0.35, 0.29, 0.66)], 0.05, 0.006)
    for y in (0.1, 0.24):
        b.tube([(0.52, y, 0.47), (0.4, y, 0.62)], 0.006, "metal_bare", seg=5, smooth=1)
    for z, x in ((0.5, 0.505), (0.58, 0.44)):
        b.tube([(x, 0.06, z), (x, 0.28, z)], 0.006, "metal_bare", seg=5, smooth=1)
    b.sensors((0.3, 0.08, 0.71), X)
    b.roll((0.14, 0.02, 0.44), (0.14, -0.02, 0.44), 0.04)
    b.hose([(0.16, 0.0, 0.52), (0.1, -0.02, 0.6), (-0.02, -0.05, 0.62), (-0.04, -0.1, 0.56)], 0.01, count=2,
           gap=(0, 0.024, 0))
    # Lift duct: inspection hatches and labels.
    slope = math.atan2(0.23, 0.5)
    up = (math.sin(slope), 0, math.cos(slope))
    b.decal("glass", (0.43, -0.15, 0.462), up, (0.2, 0.05), up=(-0.9, 0, 0.42))
    b.decal("stripes", (0.601, -0.15, 0.381), up, (0.2, 0.05), up=(-0.9, 0, 0.42))
    # Markings: emblem and number on the trough walls, labels on the chassis.
    for s in (-1, 1):
        n = V((0, s * 0.83, -0.556))
        tilt = V((0, s * 0.556, 0.83))
        for cell, x in (("emblem" if s > 0 else "number", -0.42), ("number" if s > 0 else "emblem", -0.18)):
            size = (0.13, 0.13) if cell == "emblem" else (0.11, 0.11)
            b.placard(cell, V((x, s * 0.318, 0.51)) + n * 0.045, n, size, up=tilt, bolts=False)
        b.decal("karst", (-0.3, s * 0.3015, 0.36), (0, s, 0), (0.22, 0.042))
        b.decal("lift", (0.3, s * 0.2515, 0.265), (0, s, 0), (0.17, 0.04), under="metal_dark")
    b.placard("number", (-0.776, 0, 0.43), -X, (0.075, 0.075))
    comb = m.get("comb")
    for s in (-1, 1):
        comb.decal("stripes", (0.74, s * 0.4915, 0.18), (0, s, 0), (0.12, 0.05), under="paint_primary")
        comb.hose([(0.68, s * 0.455, 0.27), (0.74, s * 0.46, 0.3), (0.8, s * 0.455, 0.2)], 0.008, clamps=False)
    cargo = m.get("cargo")
    for seed, (x, y) in enumerate(((-0.5, 0.06), (-0.33, -0.13), (-0.27, 0.1), (-0.08, -0.02), (-0.42, -0.02))):
        cargo.shards((x, y, 0.47), (0.05, 0.05), 2, 0.13, seed=seed + 31)
