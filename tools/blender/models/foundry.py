"""Vehicle factory: deep assembly bay under two sliding roof shutters, gantry inside, ramp out the front."""
from kit import V, X, Y, Z
from works import block, crate, deck, flood, foundation, hazard, ladder, pipe, tank, window
from works import cabinet, door, roof_unit


def build(m):
    b = m.root
    foundation(b, 1.47, 1.47, 0.07, seed=4)
    deck(b, -1.34, 1.34, -1.1, 1.34, 0.07)

    # Bay walls: sides and back.
    for s in (-1, 1):
        x0, x1 = sorted((s * 0.72, s * 0.94))
        block(b, x0, x1, -0.86, 0.86, 0.13, 0.82)
        b.box((0.06, 1.74, 0.055), (s * 0.74, 0, 0.84), "metal_bare", 0.012)
        for y in (-0.6, -0.1, 0.4):
            window(b, (s * 0.956, y, 0.52), X * s, 0.2)
        b.prism([(s * 0.96, 0.13), (s * 1.06, 0.13), (s * 0.96, 0.5)], -0.4, -0.3, "paint_accent", 0.01)
        b.prism([(s * 0.96, 0.13), (s * 1.06, 0.13), (s * 0.96, 0.5)], 0.14, 0.24, "paint_accent", 0.01)
    block(b, -0.94, 0.94, 0.84, 1.06, 0.13, 0.94)
    # Door frame and lintel with hazard bars.
    for s in (-1, 1):
        b.box((0.18, 0.18, 0.86), (s * 0.82, -0.92, 0.56), "paint_accent", 0.035)
        b.box((0.24, 0.24, 0.1), (s * 0.82, -0.92, 0.18), "metal_dark", 0.02)
        b.piston((s * 0.82, -1.03, 0.25), (s * 0.82, -1.03, 0.75), 0.025)
        b.lamp((s * 0.82, -1.015, 0.9), -Y, 0.035, f"lamp_{0 if s < 0 else 1}")
    b.box((1.82, 0.13, 0.12), (0, -0.92, 0.93), "paint_primary", 0.025)
    for i in range(11):
        b.box((0.06, 0.01, 0.085), (-0.6 + i * 0.12, -0.99, 0.93), "metal_dark" if i % 2 else "paint_accent",
              0, rot=("Y", 30))

    # Floor, turntable and ramp.
    b.box((1.42, 1.7, 0.02), (0, 0, 0.14), "rubber", 0)
    b.lathe([(0.56, 0), (0.56, 0.025), (0.5, 0.035), (0, 0.035)], (0, -0.05, 0.14), "metal_dark", seg=32)
    b.lathe([(0.44, 0), (0.42, 0.008), (0.4, 0)], (0, -0.05, 0.175), "paint_accent", seg=32)
    b.hull([(x, y, z) for x in (-0.66, 0.66) for y, z in ((-1.46, 0.01), (-1.46, 0.035), (-0.84, 0.165), (-0.84, 0.01))],
           "metal_dark", 0.01)
    for i in range(5):
        y = -1.38 + i * 0.12
        b.box((1.2, 0.025, 0.02), (0, y, 0.035 + (y + 1.46) * 0.21), "metal_bare", 0, rot=("X", 12))
    hazard(b, (-0.66, -1.12), (-0.66, -1.42), 0.09, 5)
    hazard(b, (0.66, -1.12), (0.66, -1.42), 0.09, 5)

    # Gantry crane and two welding arms.
    for s in (-1, 1):
        b.box((0.07, 1.66, 0.06), (s * 0.68, 0, 0.64), "metal_dark", 0.012)
    b.box((1.36, 0.1, 0.09), (0, 0.28, 0.69), "paint_accent", 0.018)
    b.box((0.18, 0.18, 0.11), (0.16, 0.28, 0.66), "metal_dark", 0.025)
    b.cyl((0.16, 0.28, 0.62), (0.16, 0.28, 0.46), 0.008, "metal_bare", seg=6)
    b.box((0.12, 0.05, 0.05), (0.16, 0.28, 0.45), "metal_bare", 0.012)
    for s in (-1, 1):
        base = V((s * 0.62, 0.55, 0.14))
        elbow = base + V((-s * 0.06, -0.1, 0.34))
        tip = V((s * 0.3, 0.2, 0.3))
        b.cyl(base, base + Z * 0.1, 0.085, "metal_dark", seg=12, bevel=0.015)
        b.cyl(base + Z * 0.08, elbow, 0.038, "paint_primary", seg=10)
        b.cyl(elbow, tip, 0.028, "paint_primary", seg=10)
        b.cyl(elbow - X * 0.05, elbow + X * 0.05, 0.048, "metal_dark", seg=12)
        b.cyl(tip, tip + V((-s * 0.06, -0.05, -0.08)), 0.016, "metal_bare", r2=0.004, seg=8)
        b.lamp(tip + Z * 0.035, V((-s, 0, -0.4)), 0.015)
    for y in (0.83,):
        for x in (-0.45, 0.45):
            window(b, (x, y, 0.55), -Y, 0.24, 0.05, "glass_glow")
    b.vent((0.4, 0.3), (0, 0.832, 0.36), rot=("X", 90), slats=6)

    # Two roof shutters on rails; view code slides them apart along the sides.
    for name, s in (("roof_l", -1), ("roof_r", 1)):
        roof = m.part(name, (s * 0.42, 0, 0.9))
        roof.hull([(s * x, y, z) for x, z in ((0.01, 0.88), (0.86, 0.88), (0.01, 1.05), (0.3, 1.03), (0.86, 0.94))
                   for y in (-0.82, 0.8)], "paint_primary", 0.02)
        for y in (-0.62, -0.2, 0.22, 0.64):
            roof.hull([(s * x, y + dy, z) for x, z in ((0.04, 1.03), (0.04, 1.075), (0.3, 1.055), (0.3, 1.02),
                       (0.82, 0.97), (0.82, 0.93)) for dy in (-0.035, 0.035)], "metal_dark", 0.01)
        roof.plate((0.34, 0.3), (s * 0.55, -0.41, 0.995), "paint_accent", rot=("Y", s * 9.5))
        roof.vent((0.26, 0.28), (s * 0.55, 0.43, 0.995), rot=("Y", s * 9.5))
        roof.box((0.04, 1.6, 0.045), (s * 0.02, -0.01, 1.055), "metal_bare", 0.01)
        for y in (-0.7, 0.68):
            roof.cyl((s * 0.74, y - 0.05, 0.89), (s * 0.74, y + 0.05, 0.89), 0.035, "metal_dark", seg=10)

    # West yard: compressors and power feed. East yard: parts store and control booth.
    for y in (0.5, 0.82):
        tank(b, (-1.17, y, 0.13), 0.13, 0.52)
    pipe(b, [(-1.17, 0.5, 0.66), (-1.17, 0.5, 0.74), (-0.9, 0.5, 0.74)], 0.035)
    block(b, -1.33, -1.02, -0.35, 0.2, 0.13, 0.42, "paint_accent", 0.05)
    b.vent((0.22, 0.3), (-1.175, -0.075, 0.425))
    block(b, 1.02, 1.32, 0.3, 0.92, 0.13, 0.66)
    window(b, (1.336, 0.61, 0.5), X, 0.4, 0.08)
    window(b, (1.17, 0.285, 0.5), -Y, 0.18, 0.08)
    b.antenna((1.24, 0.82, 0.66), 0.45)
    b.hatch((1.14, 0.55, 0.665), 0.07)
    for x, y, sz, a in ((1.16, -0.35, 0.19, 6), (1.2, -0.12, 0.15, -12), (1.14, -0.62, 0.15, 22), (1.2, -0.34, 0.12, -5)):
        crate(b, (x, y, 0.13 if sz > 0.13 else 0.285), sz, "paint_accent" if a > 0 else "paint_primary", a)
    for i, x in enumerate((-0.6, 0.6)):
        b.cyl((x, 1.16, 0.13), (x, 1.16, 1.25), 0.075, "metal_dark", seg=14)
        for z in (0.5, 0.85, 1.2):
            b.cyl((x, 1.16, z), (x, 1.16, z + 0.05), 0.095, "metal_bare", seg=14)
        m.empty(f"exhaust_{i}", (x, 1.16, 1.3))
    pipe(b, [(-0.52, 1.18, 0.3), (0.52, 1.18, 0.3)], 0.05)
    ladder(b, (0.3, 1.075, 0.13), (0.3, 1.075, 0.94), X)
    for i, s in enumerate((-1, 1)):
        flood(b, (s * 1.28, -1.04, 0.13), V((-s, -0.3, -0.5)), f"lamp_{i + 2}")
    b.rail([(-1.32, -0.45, 0.13), (-1.32, -1.08, 0.13), (-1.0, -1.08, 0.13)], 0.11)
    b.rail([(-1.32, 0.98, 0.13), (-1.32, 1.3, 0.13), (-0.75, 1.3, 0.13)], 0.11)
    detail(m, b)


def detail(m, b):
    """Bay interior with a half-built chassis, wall fittings and signage."""
    # Parts visible when the roof opens: chassis on stands, engine block, tool carts.
    b.box((0.5, 0.26, 0.06), (-0.06, -0.08, 0.26), "metal_bare", 0.014)
    for s in (-1, 1):
        b.box((0.56, 0.05, 0.09), (-0.06, -0.08 + s * 0.16, 0.27), "paint_trim", 0.012)
        for x in (-0.24, -0.06, 0.12):
            b.cyl((x, -0.08 + s * 0.19, 0.24), (x, -0.08 + s * 0.24, 0.24), 0.062, "rubber", seg=14, bevel=0.01)
            b.cyl((x, -0.08 + s * 0.235, 0.24), (x, -0.08 + s * 0.25, 0.24), 0.026, "metal_bare", seg=10)
        for x in (-0.22, 0.14):
            b.box((0.06, 0.06, 0.07), (x, -0.08 + s * 0.09, 0.2), "paint_accent", 0.008)
    b.box((0.14, 0.14, 0.09), (-0.18, -0.08, 0.33), "metal_dark", 0.02)
    for k in range(4):
        b.cyl((-0.23 + 0.033 * k, -0.08, 0.375), (-0.23 + 0.033 * k, -0.08, 0.41), 0.016, "metal_bare", seg=8)
    b.hose([(-0.14, -0.04, 0.37), (-0.02, 0.0, 0.38), (0.08, -0.04, 0.31)], 0.012, count=3, gap=(0, 0.028, 0))
    for x, y in ((-0.45, -0.55), (0.47, -0.2), (-0.48, 0.2)):
        b.toolbox((x, y, 0.2), (0.16, 0.11, 0.1), "paint_accent")
    for k in range(5):
        b.roll((-0.55 + 0.01 * k, 0.55 + 0.055 * k, 0.175), (-0.3 + 0.01 * k, 0.55 + 0.055 * k, 0.175), 0.022,
               "metal_bare", straps=0)
    for s in (-1, 1):
        for y in (-0.55, -0.15, 0.25, 0.65):
            b.box((0.03, 0.06, 0.5), (s * 0.71, y, 0.39), "metal_dark", 0.008)
        b.hose([(s * 0.705, -0.8, 0.5), (s * 0.69, -0.3, 0.47), (s * 0.705, 0.2, 0.5), (s * 0.69, 0.75, 0.47)], 0.018,
               count=3, gap=(0, 0, 0.046))
        cabinet(b, (s * 0.945, 0.68, 0.34), (s, 0, 0), "voltage" if s < 0 else "service")
        door(b, (s * 0.945, -0.68, 0.27), (s, 0, 0), 0.17, 0.25)
        b.placard("emblem", (s * 0.963, -0.1, 0.34), (s, 0, 0), (0.22, 0.22))
        b.placard("number", (s * 0.963, 0.4, 0.32), (s, 0, 0), (0.13, 0.13), "paint_trim")
        b.placard("stripes", (s * 0.82, -1.022, 0.52), (0, -1, 0), (0.1, 0.14), "paint_primary", bolts=False)
    roof_unit(b, (0.55, 0.95, 0.94), 0.2)
    roof_unit(b, (-0.55, 0.95, 0.94), 0.2)
    b.sensors((0.82, -0.92, 1.03), (0, -1, 0))
    b.rail([(-0.88, 0.89, 0.94), (-0.7, 0.89, 0.94)], 0.09)
    b.placard("emblem", (0, -0.99, 0.93), (0, -1, 0), (0.14, 0.14), "paint_accent", bolts=False)
    b.decal("clear", (0.0, -0.86, 0.157), Z, (0.5, 0.09), up=Y, under="rubber")
    b.decal("arrow", (-0.45, -1.22, 0.092), (0, -0.2, 0.98), (0.14, 0.14), up=Y, under="metal_dark")
    b.decal("arrow", (0.45, -1.22, 0.092), (0, -0.2, 0.98), (0.14, 0.14), up=Y, under="metal_dark")
    for name, s in (("roof_l", -1), ("roof_r", 1)):
        roof = m.get(name)
        n = V((s * 0.165, 0, 0.986))
        roof.placard("chevrons" if s < 0 else "karst", (s * 0.56, 0.0, 0.99), n,
                     (0.16, 0.16) if s < 0 else (0.3, 0.07), "paint_accent" if s < 0 else "paint_trim", up=(0, 1, 0))
        for y in (-0.7, -0.35, 0.05, 0.5, 0.72):
            roof.hinge((s * 0.86, y - 0.06, 0.945), (s * 0.86, y + 0.06, 0.945), 0.016)
        roof.handle((s * 0.12, -0.7, 1.045), (s * 0.12, -0.5, 1.045))
