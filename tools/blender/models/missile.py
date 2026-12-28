"""The missile that carries a Small Sun: two stages and a shroud on one engine, standing on
its nozzle at the origin, `LENGTH` (3.2) tall."""
import math

from kit import V, X, Y, Z

# Radius of the first stage and of everything above the interstage taper.
R = 0.25
R2 = 0.215
LENGTH = 3.2
# The side toward the game camera, and the raceway a little off it.
FRONT = 270
RACE = 318


def radial(deg):
    a = math.radians(deg)
    return V((math.cos(a), math.sin(a), 0))


def on(deg, z, out=0.0, r=R):
    return radial(deg) * (r + out) + Z * z


def band(p, z0, z1, mat, r0=R, r1=None, shade=0.9):
    p.lathe([(r0, z0), (r0 if r1 is None else r1, z1)], (0, 0, 0), mat, seg=40 if p.hi else 30, shade=shade)


def patch(p, deg, z0, z1, width, mat, out=0.003, shade=0.9, r=R):
    """A curved plate lying on the skin, `width` degrees wide."""
    p.lathe([(r, z0 - 0.004), (r + out, z0), (r + out, z1), (r, z1 + 0.004)], (0, 0, 0), mat,
            seg=4 if p.hi else 6, shade=shade, sweep=width, start=deg - width / 2)


def joint(p, z, r=R):
    """A raised ring where two sections are bolted."""
    p.lathe([(r, z - 0.016), (r + 0.007, z - 0.01), (r + 0.007, z + 0.01), (r, z + 0.016)], (0, 0, 0), "metal_bare",
            seg=40 if p.hi else 30, shade=0.62)
    for i in range(28 if p.hi else 0):
        d = radial(i * 360 / 28 + 4)
        p.bolt(d * (r + 0.007) + Z * z, d, 0.0055)


def build(m):
    m.grounded = False
    b = m.root
    b.wrap = True
    hi = b.hi
    seg = 40 if hi else 30

    # Engine bell: heat-stained steel outside, a dark throat that lights with the thrust.
    b.lathe([(0.165, 0), (0.17, 0.012), (0.15, 0.06), (0.118, 0.13), (0.088, 0.19), (0.085, 0.235)], (0, 0, 0),
            "metal_bare", seg=seg, shade=0.55)
    b.lathe([(0.158, 0.002), (0.14, 0.06), (0.105, 0.13), (0.065, 0.19), (0.0, 0.2)], (0, 0, 0), "glass_glow",
            seg=seg, shade=0.5)
    for z, r in ((0.045, 0.156), (0.095, 0.135)) if hi else ():
        b.lathe([(r, z - 0.007), (r + 0.006, z), (r - 0.004, z + 0.007)], (0, 0, 0), "metal_dark", seg=seg, shade=0.6)
    m.empty("exhaust_0", (0, 0, 0.0))
    # Actuators that swing the bell.
    for deg in (45, 135, 225, 315):
        b.cyl(on(deg, 0.1, r=0.13), on(deg, 0.24, r=0.21), 0.012, "metal_dark", seg=8 if hi else 5)

    # Skirt and four small fins.
    b.lathe([(0.1, 0.24), (0.2, 0.22), (R + 0.012, 0.225), (R + 0.012, 0.25), (R, 0.3)], (0, 0, 0), "metal_dark",
            seg=seg, shade=0.55)
    band(b, 0.3, 0.46, "hull", shade=0.8)
    for deg in (0, 90, 180, 270):
        d = radial(deg + 45)
        q = V((-d.y, d.x, 0)) * 0.011
        b.hull([d * r + Z * z + q * s for r, z in ((R - 0.01, 0.24), (R + 0.11, 0.25), (R + 0.11, 0.34),
                                                   (R - 0.01, 0.56)) for s in (-1, 1)], "metal_dark", 0.005)
    joint(b, 0.46)

    # First stage.
    band(b, 0.47, 1.5, "hull")
    joint(b, 1.0)
    # Interstage: a tapered dark composite collar with its row of vents.
    joint(b, 1.515)
    band(b, 1.53, 1.58, "hull", R, shade=0.11)
    band(b, 1.58, 1.71, "hull", R, R2, shade=0.11)
    for i in range(12):
        patch(b, i * 30 + 15, 1.54, 1.575, 11, "rubber", out=0.004)
    joint(b, 1.725, R2)
    # Second stage: the cold tank.
    band(b, 1.74, 2.34, "frost", R2)
    joint(b, 2.36, R2)
    band(b, 2.38, 2.43, "hull", R2)
    band(b, 2.43, 2.49, "paint_accent", R2 + 0.001)
    band(b, 2.49, 2.52, "hull", R2)
    joint(b, 2.535, R2)

    # Shroud: a long ogive to a blunt metal tip.
    steps = 14 if hi else 9
    z0, z1, tip = 2.55, 3.13, 0.04
    rho = (R2 * R2 + (z1 - z0) ** 2) / (2 * R2)
    profile = []
    for i in range(steps + 1):
        t = i / steps * (z1 - z0)
        profile.append((max(tip, math.sqrt(rho * rho - t * t) + R2 - rho), z0 + t))
    b.lathe(profile, (0, 0, 0), "hull", seg=seg, shade=0.9)
    b.lathe([(tip, z1), (tip * 0.78, 3.17), (tip * 0.4, 3.195), (0, LENGTH)], (0, 0, 0), "metal_bare", seg=seg,
            shade=0.6)

    # Roll pattern: four thin black stripes and a low band of alternating quarters.
    for deg in (FRONT - 45, FRONT + 45, FRONT + 135, FRONT + 225):
        patch(b, deg, 1.12, 1.47, 9, "hull", shade=0.07, out=0.0015)
    for i in range(4):
        patch(b, FRONT - 22 + i * 90, 0.49, 0.56, 45, "hull", shade=0.07, out=0.002)
        patch(b, FRONT + 23 + i * 90, 0.56, 0.63, 45, "hull", shade=0.07, out=0.002)
    # Army bands on the first stage.
    band(b, 0.9, 0.945, "paint_accent", R + 0.0035)
    band(b, 0.962, 0.975, "paint_accent", R + 0.0035)

    # Cable raceway down the side, with its clamps and break-outs.
    for za, zb, r in ((0.34, 1.49, R), (1.75, 2.51, R2)):
        d = radial(RACE)
        q = V((-d.y, d.x, 0))
        b.hull([d * out + q * w + Z * z for out, w, zz in ((r - 0.006, 0.033, 0), (r + 0.026, 0.02, 0.02))
                for w in (-w, w) for z in (za + zz, zb - zz)], "hull", 0.004)
        for i in range(int((zb - za) / 0.14) + 1 if hi else 0):
            z = za + 0.05 + i * 0.14
            if z < zb - 0.03:
                b.box((0.012, 0.062, 0.016), d * (r + 0.024) + Z * z, "metal_bare", 0.002, rot=("Z", RACE))
    b.tube([on(RACE, 1.45, 0.028), on(RACE, 1.54, 0.03), on(RACE, 1.68, 0.02), on(RACE, 1.8, 0.028, R2)], 0.011,
           "rubber", seg=6)

    # Access hatches and umbilical plates, each a lifted plate with its screws.
    for deg, z, w, h in ((FRONT + 8, 0.72, 26, 0.17), (FRONT - 62, 1.14, 18, 0.1), (FRONT + 70, 0.66, 16, 0.12),
                         (FRONT - 20, 1.9, 20, 0.11), (FRONT + 100, 2.18, 14, 0.09), (FRONT - 90, 2.2, 22, 0.13),
                         (FRONT + 12, 2.66, 17, 0.08), (FRONT + 190, 0.8, 24, 0.16), (FRONT + 150, 1.3, 18, 0.12)):
        r = R if z < 1.6 else R2 if z < 2.55 else R2 - 0.01
        patch(b, deg, z - h / 2, z + h / 2, w, "frost" if 1.74 < z < 2.34 else "hull", out=0.005, shade=0.8, r=r)
        for sx in (-1, 1) if hi else ():
            for sz in (-1, 1):
                a = deg + sx * (w / 2 - 2.6)
                b.bolt(on(a, z + sz * (h / 2 - 0.016), 0.005, r), radial(a), 0.0048)
    # Fill and drain couplings facing the service tower.
    for z, R_ in ((1.1, R), (2.07, R2)):
        d = radial(150)
        b.cyl(d * R_ + Z * z, d * (R_ + 0.025) + Z * z, 0.035, "metal_bare", seg=10)
        b.cyl(d * (R_ + 0.022) + Z * z, d * (R_ + 0.032) + Z * z, 0.024, "metal_dark", seg=10)

    # Our own stencils: army emblem and warnings.
    n = radial(FRONT)
    b.decal("emblem", on(FRONT, 2.05, 0.004, R2), n, (0.19, 0.19), up=Z, under="frost")
    b.decal("arrow", on(FRONT - 30, 0.84, 0.004), radial(FRONT - 30), (0.06, 0.06), up=Z, under="hull")
    b.decal("service", on(FRONT + 24, 0.62, 0.008), radial(FRONT + 24), (0.11, 0.028), up=Z, under="hull")
    b.decal("clear", on(FRONT - 14, 1.82, 0.004, R2), radial(FRONT - 14), (0.13, 0.033), up=Z, under="frost")
    for slot, deg in enumerate((FRONT + 38, FRONT - 40)):
        b.decal("barcode", on(deg, 2.27 - slot * 1.58, 0.004, R2 if slot == 0 else R), radial(deg), (0.07, 0.07), up=Z, under="hull")
