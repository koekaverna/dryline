"""Artillery walker: two thin backward-bending legs under a slim spine that carries a twin-bar rail."""
import math

from kit import V, X, Y, Z

HIP, KNEE, FOOT = (-0.04, 0.2, 0.74), (-0.29, 0.27, 0.45), (0.0, 0.29, 0.09)


def beam(part, a, b, wa, wb, depth, mat, bevel=0.012):
    """Tapered box girder between two points in the XZ plane."""
    a, b = V(a), V(b)
    d = (b - a).normalized()
    n = Y.cross(d).normalized()
    part.hull([p + n * w * i + Y * depth * j for p, w in ((a, wa / 2), (b, wb / 2))
               for i in (-1, 1) for j in (-0.5, 0.5)], mat, bevel)


def build(m):
    body = m.part("body", (-0.04, 0, 0.74))
    body.hull([(x, s * y, z) for s in (-1, 1) for x, y, z in (
        (-0.3, 0.09, 0.72), (-0.3, 0.09, 0.84), (-0.08, 0.14, 0.66), (-0.08, 0.14, 0.86),
        (0.12, 0.12, 0.68), (0.12, 0.12, 0.85), (0.3, 0.05, 0.74), (0.3, 0.05, 0.81))], "paint_primary", 0.022)
    body.cyl((-0.04, -0.19, 0.74), (-0.04, 0.19, 0.74), 0.06, "metal_dark", seg=16)
    body.cyl((0.0, 0, 0.84), (0.0, 0, 0.9), 0.11, "metal_dark", seg=20)
    body.box((0.1, 0.13, 0.08), (0.3, 0, 0.72), "metal_dark", 0.018)
    body.box((0.012, 0.09, 0.03), (0.353, 0, 0.725), "glass_glow", 0.003)
    body.lamp((0.34, 0, 0.67), V((1, 0, -0.3)), 0.022, "lamp_0")
    for i, s in enumerate((-1, 1)):
        body.plate((0.17, 0.07), (0.0, s * 0.132, 0.86), "paint_accent", thick=0.012)
        body.cyl((-0.3, s * 0.05, 0.75), (-0.38, s * 0.06, 0.72), 0.028, "metal_dark", seg=10)
        body.vent((0.11, 0.07), (-0.18, s * 0.115, 0.78), rot=("X", -90 * s), slats=4)
        body.rivets((0.02, s * 0.137, 0.69), (0.11, s * 0.126, 0.7), 4, Y * s)
        m.empty(f"exhaust_{i}", (-0.39, s * 0.062, 0.716), body)
        body.tube([(-0.28, s * 0.08, 0.72), (-0.2, s * 0.15, 0.66), (-0.08, s * 0.14, 0.7)], 0.016, "rubber")

    for side, s in (("l", 1), ("r", -1)):
        flip = lambda p: V((p[0], p[1] * s, p[2]))
        hip, knee, foot = flip(HIP), flip(KNEE), flip(FOOT)
        thigh = m.part(f"hip_{side}", hip, body)
        thigh.cyl(hip - Y * 0.055, hip + Y * 0.055, 0.082, "paint_primary", seg=18, bevel=0.015)
        thigh.cyl(hip + Y * s * 0.05, hip + Y * s * 0.075, 0.042, "metal_bare", seg=10)
        mid = V((0, (hip.y + knee.y) / 2, 0))
        h, k = V((hip.x, mid.y, hip.z)), V((knee.x, mid.y, knee.z))
        beam(thigh, h, k, 0.11, 0.075, 0.075, "paint_primary")
        beam(thigh, h.lerp(k, 0.2) + Y * s * 0.045, h.lerp(k, 0.75) + Y * s * 0.045, 0.06, 0.045, 0.02,
             "paint_accent", 0.006)
        thigh.piston(h + V((0.06, 0, -0.05)), k + V((0.07, 0, 0.07)), 0.022)

        shin = m.part(f"knee_{side}", knee, thigh)
        shin.cyl(knee - Y * 0.06, knee + Y * 0.06, 0.055, "metal_dark", seg=16)
        shin.cyl(knee + Y * s * 0.05, knee + Y * s * 0.078, 0.028, "metal_bare", seg=8)
        ankle = foot + Z * 0.02
        for off in (-0.032, 0.032):
            shin.cyl(knee + Y * off, ankle + Y * off, 0.022, "metal_bare", r2=0.018, seg=10)
        for t in (0.25, 0.72):
            c = knee.lerp(ankle, t)
            shin.box((0.065, 0.11, 0.035), c, "paint_primary", 0.01, rot=("Y", -40))
        beam(shin, knee.lerp(ankle, 0.3) + V((0.035, 0, 0.03)), knee.lerp(ankle, 0.8) + V((0.035, 0, 0.03)),
             0.035, 0.022, 0.09, "paint_primary", 0.008)
        shin.tube([knee + V((-0.05, 0, 0.02)), knee.lerp(ankle, 0.5) + V((-0.07, 0, -0.04)), ankle + V((-0.02, 0, 0.04))],
                  0.012, "rubber")

        pad = m.part(f"foot_{side}", foot, shin)
        pad.cyl(foot - Y * 0.05, foot + Y * 0.05, 0.04, "metal_dark", seg=14)
        pad.cyl((foot.x, foot.y, 0.02), (foot.x, foot.y, 0.085), 0.05, "metal_dark", r2=0.03, seg=12)
        for ang, length in ((28, 0.2), (-28, 0.2), (180, 0.17)):
            d = V((math.cos(math.radians(ang)), math.sin(math.radians(ang)), 0))
            q = V((-d.y, d.x, 0))
            root = V((foot.x, foot.y, 0))
            pad.hull([root + d * x + q * sg * w + Z * z for x, w, z in (
                (0.02, 0.035, 0.005), (0.02, 0.028, 0.065), (length, 0.022, 0.0), (length, 0.014, 0.025),
                (length + 0.04, 0.004, 0.0)) for sg in (-1, 1)], "paint_primary", 0.006)
            pad.bolt(root + d * length * 0.6 + Z * 0.043, Z, 0.012)

    t = m.part("turret", (0, 0, 0.9), body)
    t.box((0.24, 0.17, 0.09), (0.0, 0, 0.94), "paint_primary", 0.025)
    for s in (-1, 1):
        t.prism([(-0.09, 0.9), (0.09, 0.9), (0.04, 1.05), (-0.04, 1.05)], s * 0.085, s * 0.11, "paint_accent", 0.01)
        t.cyl((0, s * 0.11, 1.01), (0, s * 0.13, 1.01), 0.03, "metal_bare", seg=10)
    t.antenna((-0.09, 0.06, 0.98), 0.34, (-0.09, 0.03, 0))

    gun = m.part("barrel", (0, 0, 1.02), t)
    gun.box((0.34, 0.11, 0.1), (-0.06, 0, 1.02), "metal_dark", 0.022)
    for s in (-1, 1):
        gun.hull([(x, s * y, 1.02 + z) for x, y, z in (
            (0.1, 0.028, -0.04), (0.1, 0.055, -0.04), (0.1, 0.028, 0.04), (0.1, 0.055, 0.04),
            (0.92, 0.024, -0.016), (0.92, 0.042, -0.016), (0.92, 0.024, 0.016), (0.92, 0.042, 0.016))],
            "metal_bare", 0.007)
        gun.tube([(-0.3, s * 0.07, 1.05), (-0.12, s * 0.09, 1.11), (0.14, s * 0.07, 1.07)], 0.013, "rubber")
        # Capacitor drums behind the breech balance the rail.
        gun.cyl((-0.42, s * 0.07, 1.02), (-0.22, s * 0.07, 1.02), 0.058, "paint_primary", seg=16, bevel=0.015)
        for x in (-0.39, -0.33, -0.27):
            gun.cyl((x, s * 0.07, 1.02), (x + 0.02, s * 0.07, 1.02), 0.069, "metal_dark", seg=16)
        gun.cyl((-0.445, s * 0.07, 1.02), (-0.42, s * 0.07, 1.02), 0.028, "glass_glow", seg=10)
    for i, x in enumerate((0.2, 0.38, 0.56, 0.74, 0.9)):
        k = 1 - i * 0.1
        for z in (-0.052, 0.052):
            gun.box((0.035, 0.13 * k, 0.022), (x, 0, 1.02 + z * k), "paint_accent", 0.006)
        for s in (-1, 1):
            gun.box((0.035, 0.022, 0.125 * k), (x, s * 0.062 * k, 1.02), "paint_accent", 0.006)
        if i < 4:
            gun.box((0.03, 0.018, 0.018), (x + 0.07, 0, 1.02), "glass_glow", 0.003)
    m.empty("muzzle_0", (0.95, 0, 1.02), gun)
    detail(m)


def detail(m):
    """Joints with visible actuators and cables, spine armour and markings."""
    body = m.get("body")
    for s in (-1, 1):
        body.slab([(-0.24, s * 0.118, 0.72), (-0.1, s * 0.145, 0.69), (-0.1, s * 0.145, 0.84), (-0.24, s * 0.118, 0.82)],
                  0.012, "paint_trim", out=(0, s, 0))
        body.hose([(-0.3, s * 0.05, 0.86), (-0.16, s * 0.09, 0.89), (-0.04, s * 0.12, 0.885), (0.14, s * 0.1, 0.87),
                   (0.28, s * 0.05, 0.82)], 0.008, count=3)
        body.hinge((0.06, s * 0.135, 0.855), (0.12, s * 0.128, 0.855), 0.009)
        body.piston((-0.2, s * 0.1, 0.68), (-0.05, s * 0.19, 0.74), 0.016)
        for k in range(5):
            body.box((0.016, 0.012, 0.07), (0.15 + 0.027 * k, s * (0.112 - 0.012 * k), 0.73), "metal_dark", 0)
    body.sensors((0.27, 0.0, 0.85), X)
    body.roll((-0.33, -0.09, 0.66), (-0.33, 0.09, 0.66), 0.032, straps=3)
    body.decal("emblem", (-0.19, 0, 0.8565), (-0.15, 0, 1), (0.1, 0.1), up=X)
    for s in (-1, 1):
        body.placard("number" if s > 0 else "emblem", (0.03, s * 0.148, 0.78), (0, s, 0), (0.08, 0.08), bolts=False)

    for side, s in (("l", 1), ("r", -1)):
        flip = lambda p: V((p[0], p[1] * s, p[2]))
        hip, knee, foot = flip(HIP), flip(KNEE), flip(FOOT)
        mid = (hip.y + knee.y) / 2
        h, k = V((hip.x, mid, hip.z)), V((knee.x, mid, knee.z))
        thigh, shin, pad = m.get(f"hip_{side}"), m.get(f"knee_{side}"), m.get(f"foot_{side}")
        for axis, part, r, at in ((Y * s, thigh, 0.062, hip + Y * s * 0.056), (Y * s, shin, 0.042, knee + Y * s * 0.061)):
            # Bearing caps with a ring of bolts.
            for i in range(8):
                a = math.tau * i / 8
                part.bolt(at + V((math.cos(a) * r, 0, math.sin(a) * r)), axis, 0.008)
        thigh.hose([h + V((-0.05, 0, -0.01)), h.lerp(k, 0.5) + V((-0.085, 0, 0.02)), k + V((-0.04, 0, 0.06))], 0.008,
                   count=2, gap=(0, 0.02, 0))
        thigh.spring(h + V((0.035, s * 0.05, -0.05)), k + V((0.06, s * 0.05, 0.04)), 0.022, 7, 0.005)
        thigh.slab([h.lerp(k, t) + Y * s * w + Z * z for t, w, z in
                    ((0.18, -0.042, 0.05), (0.18, 0.042, 0.05), (0.72, 0.042, 0.045), (0.72, -0.042, 0.045))],
                   0.014, "paint_trim", out=(-0.6, 0, 0.8))
        ankle = foot + Z * 0.02
        shin.piston(knee + V((0.075, 0, 0.01)), knee.lerp(ankle, 0.55) + V((0.055, 0, 0.02)), 0.015)
        shin.decal("stripes", knee.lerp(ankle, 0.55) + V((0.052, s * 0.0465, 0.03)), (0, s, 0), (0.035, 0.11),
                   up=knee - ankle)
        pad.piston(foot + V((-0.06, 0, 0.1)), foot + V((-0.14, 0, 0.035)), 0.012)
        for i in range(6):
            a = math.tau * i / 6
            pad.bolt((foot.x + math.cos(a) * 0.04, foot.y + math.sin(a) * 0.04, 0.083), Z, 0.007)
    t = m.get("turret")
    t.sensors((0.135, 0.075, 0.95), X)
    for s in (-1, 1):
        t.hose([(-0.1, s * 0.06, 0.94), (-0.17, s * 0.1, 0.9), (-0.1, s * 0.12, 0.87)], 0.008, clamps=False)
    gun = m.get("barrel")
    for s in (-1, 1):
        gun.placard("voltage", (-0.06, s * 0.062, 1.02), (0, s, 0), (0.17, 0.043), "paint_trim", bolts=False)
        gun.hose([(-0.42, s * 0.07, 1.085), (-0.3, s * 0.05, 1.11), (-0.18, s * 0.04, 1.08)], 0.009, count=2,
                 gap=(0, 0.02, 0), clamps=False)
