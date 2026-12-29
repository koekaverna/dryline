"""Emblems, command icons, the direction arrow and the cursor."""
import sys

import numpy as np

from lib import SUN, Canvas, blur, lin, mix, save, smooth

BRASS = lin(0.80, 0.62, 0.34)
STEEL = lin(0.27, 0.32, 0.40)
CHAR = lin(0.20, 0.19, 0.19)
DARK = np.array((0.006, 0.007, 0.010), np.float32)


def union(*ds):
    d = ds[0]
    for e in ds[1:]:
        d = np.minimum(d, e)
    return d


def enamel(c, d, colour, bevel=8.0, wear=0.5, gloss=1.0):
    """Glassy paint in a slight dome."""
    t = np.clip(-d / bevel, 0, 1)
    h = np.sqrt(np.clip(1 - (1 - t) ** 2, 0, 1)) * bevel * 0.55
    h = blur(h.astype(np.float32), 1.0 * c.s) + c.noise(2.5, 2) * 0.12
    nx, ny, nz = c.normals(h)
    lam = np.clip(nx * SUN[0] + ny * SUN[1] + nz * SUN[2], 0, 1)
    rz = 2 * nz * nz - 1
    spec = np.clip(2 * nz * nx * SUN[0] + 2 * nz * ny * SUN[1] + rz * SUN[2], 0, 1) ** 18
    colour = np.asarray(colour, np.float32)
    col = np.broadcast_to(colour, c.rgb.shape) * (0.28 + 1.25 * lam)[..., None]
    col = col * (1 + 0.20 * c.noise(c.w / 9, 3))[..., None]
    col = col + (spec * 0.55 * gloss)[..., None] * np.array((1.0, 0.85, 0.62), np.float32)
    c.over(col, c.cover(d))
    if wear > 0:
        chips = smooth(0.50, 0.72, c.noise(c.w / 24, 4) - np.clip(-d, 0, 12) / 40) * wear
        c.over(np.broadcast_to(BRASS * 0.42, c.rgb.shape), chips * c.cover(d))


def emissive(c, d, edge, core, depth=8.0):
    """Hot glass: `edge` colour at the outline, `core` deep inside."""
    t = smooth(0.0, depth, -d)
    c.over(mix(np.broadcast_to(np.asarray(edge, np.float32), c.rgb.shape), np.asarray(core, np.float32), t),
           c.cover(d))


def facet(c, pts, colour, top=1.35, bottom=0.6):
    d = c.poly(pts)
    ys = [p[1] for p in pts]
    v = np.clip((c.y - min(ys)) / (max(ys) - min(ys)), 0, 1)
    col = np.asarray(colour, np.float32) * (top + (bottom - top) * v)[..., None]
    col = col * (1 + 0.22 * c.noise(c.w / 11, 3))[..., None]
    c.over(col.astype(np.float32), c.cover(d))
    return d


def seat(c, d, width=4.5):
    """Dark keyline and soft shade, so that the shape holds on any ground."""
    c.halo(d - width, 3.0, DARK, 0.55)
    c.fill(d - width, DARK, 0.96)


# -- faction emblems --------------------------------------------------------

def meridian():
    c = Canvas(384, 384, s=3, seed=21, pad=16)
    blue, ivory = lin(0.27, 0.47, 0.95), lin(0.93, 0.90, 0.80)
    tri = [(192, 30), (362, 318), (22, 318)]
    body = c.poly(tri) - 12
    rod = union(c.segment((192, 24), (192, 362), 11), c.circle(192, 24, 17), c.circle(192, 360, 17))
    whole = union(body, rod)
    seat(c, whole, 7)
    c.metal(rod, BRASS, bevel=10, rough=0.3, wear=0.6, sand=0.4)
    c.shadow(body, dist=9, soft=5, strength=0.6)
    c.metal(body, BRASS, bevel=15, height=12, rough=0.34, wear=0.7, sand=0.5)
    inner = c.poly([(192, 74), (326, 300), (58, 300)])
    enamel(c, inner, blue * 0.85, bevel=10)
    mark = union(c.line([(192, 116), (277, 272), (107, 272), (192, 116)], 10.5),
                 c.segment((192, 74), (192, 300), 8.5))
    mark = union(mark, c.circle(192, 221, 33))
    c.shadow(mark, dist=6, soft=3, strength=0.6)
    c.metal(mark, ivory * 0.85, bevel=7, rough=0.55, wear=0.35, tarnish=0.2)
    enamel(c, c.circle(192, 221, 18), blue * 0.6, bevel=8, wear=0)
    c.metal(c.circle(192, 221, 6.5), ivory, bevel=6, rough=0.4, wear=0.2)
    for x, y in ((192, 55), (340, 309), (44, 309)):
        c.screw(x, y, 8.5, BRASS * 0.9, angle=x * 0.05)
    save(c.image(), "emblem_meridian.png", step=4)


def cinder():
    c = Canvas(384, 384, s=3, seed=22, pad=16)
    red, ivory = lin(0.93, 0.32, 0.16), lin(0.95, 0.89, 0.76)

    def hexagon(r):
        return c.poly([(192 + r * np.cos(t), 192 + r * np.sin(t)) for t in np.arange(6) * np.pi / 3 + np.pi / 2])

    outer = hexagon(176) - 6
    seat(c, outer, 6)
    c.metal(outer, CHAR * 1.2, bevel=18, height=14, rough=0.4, wear=0.9, sand=0.55)
    c.metal(np.maximum(hexagon(154), -hexagon(137)), BRASS * 0.85, bevel=7, rough=0.34, wear=0.7, sand=0.4)
    enamel(c, hexagon(137), red * 0.8, bevel=10)
    flames = []
    for x, top, lean, w in ((132, 156, -10, 24), (192, 68, 14, 30), (254, 128, 8, 24)):
        flames.append(c.poly([(x - w, 250), (x - w * 0.9, (top + 250) / 2 + 8), (x + lean, top),
                              (x + w * 0.45, (top + 250) / 2 - 8), (x + w, 250)]))
    bar = c.poly([(98, 264), (286, 264), (264, 298), (120, 298)])
    mark = union(*flames, bar)
    c.shadow(mark, dist=6, soft=3, strength=0.6)
    c.metal(mark, ivory * 0.85, bevel=8, rough=0.55, wear=0.35, tarnish=0.2)
    for t in np.arange(6) * np.pi / 3 + np.pi / 2:
        c.screw(192 + 163 * np.cos(t), 192 + 163 * np.sin(t), 9, BRASS * 0.9, angle=t)
    save(c.image(), "emblem_cinder.png", step=4)


def windward():
    c = Canvas(384, 384, s=3, seed=23, pad=16)
    violet, ivory, sage = lin(0.66, 0.47, 0.98), lin(0.93, 0.92, 0.84), lin(0.55, 0.66, 0.52)

    def fin(a0):
        def p(deg, r):
            t = np.radians(a0 + deg)
            return (192 + r * np.cos(t), 192 + r * np.sin(t))
        return c.poly([p(-10, 120), p(8, 152), p(30, 172), p(62, 188), p(56, 160), p(58, 138), p(64, 120)])

    fins = union(*(fin(a) for a in (-88, 32, 152)))
    disc = c.circle(192, 192, 143)
    whole = union(fins, disc)
    seat(c, whole, 6)
    c.metal(fins, sage, bevel=10, height=8, rough=0.38, wear=0.8, sand=0.4)
    c.shadow(disc, dist=7, soft=4, strength=0.6)
    c.metal(disc, STEEL * 1.5, bevel=16, height=12, rough=0.34, wear=0.8, sand=0.5)
    c.metal(np.maximum(c.circle(192, 192, 127), -c.circle(192, 192, 114)), BRASS, bevel=6, rough=0.3, wear=0.6)
    enamel(c, c.circle(192, 192, 114), violet * 0.72, bevel=10)
    gusts = union(*(c.line([(x0, y + 20), (x0 + 36, y), (x1, y)], 11)
                    for y, x0, x1 in ((137, 110, 196), (188, 96, 180), (239, 116, 166))))
    bolt = c.poly([(232, 98), (199, 200), (229, 195), (201, 292), (286, 169), (248, 174), (274, 98)])
    mark = union(gusts, bolt)
    c.shadow(mark, dist=6, soft=3, strength=0.6)
    c.metal(mark, ivory * 0.85, bevel=8, rough=0.55, wear=0.35, tarnish=0.2)
    save(c.image(), "emblem_windward.png", step=4)


# -- command icons ----------------------------------------------------------

def new(seed):
    return Canvas(128, 128, s=4, seed=seed, pad=9)


def done(c, name):
    save(c.image(), f"icon_{name}.png", step=2)


def glass():
    c = new(31)
    teal = lin(0.20, 0.86, 0.76)
    shards = [  # outline, then the ridge from the tip to the foot
        ([(16, 56), (34, 48), (52, 108), (28, 110), (20, 92)], [(16, 56), (38, 108)]),
        ([(112, 40), (116, 66), (102, 108), (74, 110), (92, 56)], [(112, 40), (92, 110)]),
        ([(62, 6), (84, 30), (86, 100), (68, 118), (42, 102), (44, 34)], [(62, 6), (66, 118)]),
    ]
    whole = union(*(c.poly(s[0]) for s in shards))
    seat(c, whole)
    for i, (pts, ridge) in enumerate(shards):
        d = c.poly(pts)
        c.fill(d - 2.2, DARK)
        facet(c, pts, teal * 0.34, 1.6, 0.5)
        (ax, ay), (bx, by) = ridge
        side = c.x - (ax + (bx - ax) * np.clip((c.y - ay) / (by - ay), 0, 1))
        c.over(np.broadcast_to(teal * 1.05, c.rgb.shape), c.cover(np.maximum(d, side)) * 0.85)
        c.add(np.array((0.55, 1.0, 0.92), np.float32), c.cover(c.segment(ridge[0], ridge[1], 1.6, 0.6)) * 0.55)
        c.add(np.array((0.3, 0.7, 0.65), np.float32), np.exp(-((d + 2.0) / 1.2) ** 2) * 0.35)
    c.add(np.array((0.8, 1.0, 0.95), np.float32), np.exp(-c.circle(56, 36, 0).clip(0) ** 2 / 50) * 0.8)
    done(c, "glass")


def power():
    c = new(32)
    pts = [(58, 6), (102, 6), (78, 49), (106, 49), (38, 122), (54, 70), (24, 70)]
    d = c.poly(pts) - 1.0
    seat(c, d, 5)
    c.metal(d, BRASS * 1.1, bevel=5, rough=0.3, wear=0.5)
    emissive(c, d + 6, lin(1.0, 0.56, 0.08), lin(1.0, 0.90, 0.55), depth=13)
    done(c, "power")


def storm():
    c = new(33)
    violet = lin(0.66, 0.50, 0.96)
    cloud = union(c.circle(38, 52, 24), c.circle(67, 36, 30), c.circle(96, 54, 23), c.box(16, 52, 118, 76, r=12))
    bolt = c.poly([(64, 62), (90, 62), (74, 86), (90, 86), (48, 124), (59, 96), (44, 96)])
    seat(c, union(cloud, bolt))
    enamel(c, cloud, violet * 0.60, bevel=16, wear=0, gloss=0.5)
    c.add(np.array((0.5, 0.35, 0.9), np.float32), np.exp(-((cloud + 2.5) / 1.8) ** 2) * smooth(62, 20, c.y) * 0.6)
    c.fill(bolt - 4, DARK)
    emissive(c, bolt, lin(0.80, 0.68, 1.0), lin(1.0, 0.97, 1.0), depth=8)
    done(c, "storm")


def sun():
    c = new(34)
    rays = []
    for i in range(8):
        t = i * np.pi / 4
        r, w = (61, 0.24) if i % 2 == 0 else (52, 0.22)
        rays.append(c.poly([(64 + r * np.cos(t), 64 + r * np.sin(t)),
                            (64 + 31 * np.cos(t + w * 1.5), 64 + 31 * np.sin(t + w * 1.5)),
                            (64 + 31 * np.cos(t - w * 1.5), 64 + 31 * np.sin(t - w * 1.5))]))
    rays = union(*rays)
    disc = c.circle(64, 64, 30)
    seat(c, union(rays, disc), 3.5)
    emissive(c, rays, lin(0.95, 0.34, 0.05), lin(1.0, 0.66, 0.15), depth=7)
    c.fill(disc - 4, DARK)
    emissive(c, disc, lin(1.0, 0.40, 0.04), lin(1.0, 0.96, 0.76), depth=26)
    done(c, "sun")


def attack():
    c = new(35)
    red = lin(0.98, 0.36, 0.24)
    ring = np.maximum(c.circle(64, 64, 45), -c.circle(64, 64, 31))
    ticks = union(*(c.poly(p) for p in (
        [(55, 5), (73, 5), (68, 46), (60, 46)], [(55, 123), (73, 123), (68, 82), (60, 82)],
        [(5, 55), (5, 73), (46, 68), (46, 60)], [(123, 55), (123, 73), (82, 68), (82, 60)])))
    dot = c.circle(64, 64, 8)
    seat(c, union(ring, ticks, dot))
    enamel(c, ring, red, bevel=6, wear=0.3)
    c.fill(ticks - 3, DARK)
    c.metal(ticks, BRASS * 1.15, bevel=5, rough=0.3, wear=0.4)
    emissive(c, dot, red, lin(1.0, 0.82, 0.55), depth=7)
    done(c, "attack")


def stop():
    c = new(36)

    def octagon(r):
        return c.poly([(64 + r * np.cos(t), 64 + r * np.sin(t)) for t in np.arange(8) * np.pi / 4 + np.pi / 8])

    seat(c, octagon(59))
    c.metal(octagon(59), BRASS, bevel=8, rough=0.32, wear=0.6)
    enamel(c, octagon(47), lin(0.85, 0.22, 0.16), bevel=8, wear=0.3)
    square = c.box(43, 43, 85, 85, r=5)
    c.shadow(square, dist=4, soft=2, strength=0.6)
    c.metal(square, lin(0.96, 0.92, 0.82), bevel=5, rough=0.55, wear=0.2, tarnish=0.1)
    done(c, "stop")


def sell():
    c = new(37)
    gold = lin(0.95, 0.72, 0.32)
    coin = c.circle(52, 74, 45)
    arrow = c.poly([(72, 8), (122, 8), (122, 58), (106, 43), (83, 66), (64, 47), (87, 24)])
    seat(c, union(coin, arrow))
    c.metal(coin, gold, bevel=9, height=7, rough=0.34, wear=0.7)
    c.metal(np.maximum(c.circle(52, 74, 33), -c.circle(52, 74, 28)), gold * 0.55, bevel=2.5, rough=0.4)
    shard = c.poly([(52, 50), (66, 74), (52, 100), (38, 74)])
    c.fill(shard - 3, DARK, 0.75)
    emissive(c, shard, lin(0.10, 0.55, 0.50), lin(0.55, 1.0, 0.88), depth=10)
    c.fill(arrow - 5, DARK)
    emissive(c, arrow, lin(1.0, 0.70, 0.22), lin(1.0, 0.95, 0.70), depth=10)
    done(c, "sell")


def map_():
    c = new(38)
    paper = lin(0.86, 0.73, 0.50)
    xs, top, bot = [8, 46, 82, 120], [28, 14, 28, 14], [114, 100, 114, 100]
    leaves = [[(xs[i], top[i]), (xs[i + 1], top[i + 1]), (xs[i + 1], bot[i + 1]), (xs[i], bot[i])]
              for i in range(3)]
    whole = union(*(c.poly(p) for p in leaves))
    seat(c, whole, 5)
    for i, p in enumerate(leaves):
        facet(c, p, paper * (0.90, 0.48, 0.78)[i], 1.15, 0.8)
    route = union(*(c.segment(a, b, 3.6) for a, b in (((22, 92), (34, 78)), ((44, 67), (58, 66)),
                                                       ((69, 64), (80, 57)))))
    c.fill(np.maximum(route, whole), lin(0.20, 0.12, 0.08))
    x = union(c.segment((87, 38), (109, 62), 5.5), c.segment((109, 38), (87, 62), 5.5))
    c.fill(x - 2.5, DARK, 0.8)
    emissive(c, x, lin(0.90, 0.22, 0.10), lin(1.0, 0.50, 0.25), depth=5)
    done(c, "map")


# -- pointers ---------------------------------------------------------------

def arrow():
    c = Canvas(128, 128, s=4, seed=41, pad=6)
    pts = [(122, 64), (70, 18), (70, 45), (10, 40), (24, 64), (10, 88), (70, 83), (70, 110)]
    d = c.poly(pts)
    c.halo(d - 3, 3.0, DARK, 0.5)
    c.fill(d - 3.5, DARK, 0.9)
    c.metal(d, lin(0.73, 0.66, 0.92), bevel=6, rough=0.3, wear=0.6, tarnish=0.35)
    core = c.poly([(108, 64), (78, 37), (78, 54), (30, 52), (37, 64), (30, 76), (78, 74), (78, 91)])
    emissive(c, core, lin(0.45, 0.30, 0.82), lin(0.90, 0.82, 1.0), depth=13)
    c.add(np.array((0.9, 0.85, 1.0), np.float32), c.cover(c.segment((32, 64), (104, 64), 1.6, 0.6)) * 0.6)
    save(c.image(), "arrow.png", step=2)


def cursor():
    c = Canvas(96, 96, s=8, seed=42)
    # The first point is the hot spot.
    d = c.poly([(6, 6), (6, 76), (24, 60), (37, 88), (53, 80.5), (40, 54), (64, 52)])
    c.halo(d - 0.5, 2.2, DARK, 0.45)
    c.over(np.broadcast_to(DARK, c.rgb.shape), c.cover(d))
    c.metal(d + 3.5, BRASS * 1.35, bevel=3.0, rough=0.3, wear=0.3, tarnish=0.2)
    glass_ = d + 8.5
    emissive(c, glass_, lin(0.66, 0.84, 0.82), lin(0.97, 0.99, 0.93), depth=8)
    save(c.image(), "cursor.png")


ALL = {f.__name__.strip("_"): f for f in (meridian, cinder, windward, glass, power, storm, sun, attack,
                                          stop, sell, map_, arrow, cursor)}

if __name__ == "__main__":
    for name in sys.argv[1:] or ALL:
        ALL[name]()
