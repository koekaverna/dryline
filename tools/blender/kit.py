"""Small modelling kit: parts (glTF nodes) filled with chamfered primitives.

Coordinates are Blender's (+X forward, +Y left, +Z up), always in model space; a
part's pivot only decides where its node origin ends up.
"""
import math
import random

import bmesh
import bpy
from mathutils import Matrix, Vector
from mathutils.bvhtree import BVHTree

X, Y, Z = Vector((1, 0, 0)), Vector((0, 1, 0)), Vector((0, 0, 1))

# name: (linear base colour, metallic, roughness, emission). The order is the material index
# written into the vertex colours; the game's shader keeps its palette in the same order.
MATERIALS = {
    "paint_primary": ((0.60, 0.54, 0.40), 0.15, 0.55, 0),
    "paint_accent": ((0.02, 0.08, 0.38), 0.2, 0.45, 0),
    "metal_dark": ((0.045, 0.047, 0.055), 0.75, 0.5, 0),
    "metal_bare": ((0.36, 0.34, 0.31), 0.9, 0.34, 0),
    "rubber": ((0.016, 0.015, 0.014), 0.0, 0.9, 0),
    "glass_glow": ((0.006, 0.27, 0.235), 0.0, 0.1, 0.75),
    "lamp": ((1.0, 0.62, 0.25), 0.0, 0.3, 4.0),
    "stone": ((0.20, 0.125, 0.08), 0.0, 0.95, 0),
    "decal": ((0.8, 0.78, 0.7), 0.0, 0.6, 0),
    "paint_trim": ((0.40, 0.36, 0.28), 0.2, 0.55, 0),
    "beacon": ((1.0, 0.005, 0.002), 0.0, 0.3, 4.0),
    # The missile's pale paint, and the same paint where frost gathers on it.
    "hull": ((0.62, 0.61, 0.57), 0.0, 0.4, 0),
    "frost": ((0.62, 0.61, 0.57), 0.0, 0.4, 0),
}
INDEX = {name: i for i, name in enumerate(MATERIALS)}
PAINTED = {"paint_primary", "paint_accent", "paint_trim", "metal_dark", "metal_bare"}
# Atlas cells of `textures.py`: (column, row, width in cells).
DECALS = {
    "digit": (0, 0, 1), "stripes": (2, 1, 1), "hazard": (2, 1, 1), "chevrons": (3, 1, 1), "barcode": (4, 1, 1), "arrow": (5, 1, 1),
    "tow": (6, 1, 1), "emblem": (0, 2, 1), "lift": (0, 3, 4), "no_step": (4, 3, 4), "hot": (0, 4, 4),
    "glass": (4, 4, 4), "karst": (0, 5, 4), "voltage": (4, 5, 4), "clear": (0, 6, 4), "service": (4, 6, 4),
    "pad": (0, 7, 4), "blast": (4, 7, 4),
}

# Radius that unrolls the face positions of a `wrap` part.
WRAP_RADIUS = 0.26


DIGIT_TRIM = 0.19


def V(p):
    return Vector(p)


class Part:
    def __init__(self, model, name, pivot, parent):
        # Face positions follow the angle round the axis instead of each face.
        self.wrap = False
        self.model, self.name, self.pivot, self.parent = model, name, V(pivot), parent
        self.verts, self.faces, self.mats, self.shades = [], [], [], []
        self.decals = {}
        self.edges = set()

    # -- geometry ---------------------------------------------------------

    @property
    def hi(self):
        return self.model.hi

    def _take(self, bm, mat, bevel=0.0, matrix=None, shade=None):
        """Chamfers the hard edges of `bm`, then moves its faces into the part."""
        if not self.hi and bevel > 0:
            # The light set keeps chamfers on the big volumes only.
            size = [max(v.co[i] for v in bm.verts) - min(v.co[i] for v in bm.verts) for i in range(3)]
            if sorted(size)[0] < 0.11 or sorted(size)[1] < 0.24:
                bevel = 0.0
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        worn = set()
        if bevel > 0:
            hard = [e for e in bm.edges if len(e.link_faces) == 2 and e.calc_face_angle(0) > 0.55]
            if hard:
                out = bmesh.ops.bevel(bm, geom=hard, offset=bevel, offset_type="OFFSET", segments=1,
                                      affect="EDGES", profile=0.5, clamp_overlap=True)
                worn = set(out["faces"])
        edge = 1.0 if shade is None else min(1.0, shade * 1.25)
        if shade is None:
            # On glass the shade is how hot it glows: plain panes stay calm.
            shade = 0.5 if mat == "glass_glow" else self.model.rng.uniform(0.82, 0.95)
        base = len(self.verts)
        bm.verts.index_update()
        matrix = matrix or Matrix()
        self.verts += [matrix @ v.co for v in bm.verts]
        flip = matrix.determinant() < 0
        for f in bm.faces:
            ids = [base + v.index for v in f.verts]
            self.faces.append(ids[::-1] if flip else ids)
            if f in worn:
                self.edges.add(len(self.faces) - 1)
            self.mats.append(mat)
            self.shades.append(edge if f in worn else shade)
        bm.free()

    def box(self, size, at, mat, bevel=0.015, rot=None):
        bm = bmesh.new()
        bmesh.ops.create_cube(bm, size=1)
        bmesh.ops.scale(bm, vec=V(size), verts=bm.verts)
        m = Matrix.Translation(V(at))
        if rot:
            m = m @ Matrix.Rotation(math.radians(rot[1]), 4, rot[0])
        self._take(bm, mat, min(bevel, min(size) * 0.3), m)

    def hull(self, points, mat, bevel=0.02):
        """Convex solid around `points`: armour shells, wedges, frustums."""
        bm = bmesh.new()
        for p in points:
            bm.verts.new(V(p))
        out = bmesh.ops.convex_hull(bm, input=bm.verts)
        loose = [v for v in out["geom_interior"] if isinstance(v, bmesh.types.BMVert)]
        bmesh.ops.delete(bm, geom=loose, context="VERTS")
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        bmesh.ops.dissolve_limit(bm, angle_limit=0.02, verts=bm.verts, edges=bm.edges)
        self._take(bm, mat, bevel)

    def prism(self, profile, y0, y1, mat, bevel=0.02):
        """Side profile [(x, z), ...] extruded between y0 and y1; may be concave."""
        bm = bmesh.new()
        face = bm.faces.new([bm.verts.new((x, y0, z)) for x, z in profile])
        ext = bmesh.ops.extrude_face_region(bm, geom=[face])
        bmesh.ops.translate(bm, vec=(0, y1 - y0, 0),
                            verts=[v for v in ext["geom"] if isinstance(v, bmesh.types.BMVert)])
        self._take(bm, mat, bevel)

    def cyl(self, a, b, r, mat, r2=None, seg=12, bevel=0.006, caps=True):
        a, b = V(a), V(b)
        d = b - a
        if not self.hi:
            seg = max(5, round(seg * 0.45))
            bevel = 0
        bm = bmesh.new()
        bmesh.ops.create_cone(bm, cap_ends=caps, segments=seg, radius1=r, radius2=r if r2 is None else r2,
                              depth=d.length)
        m = Matrix.Translation((a + b) / 2) @ Z.rotation_difference(d.normalized()).to_matrix().to_4x4()
        self._take(bm, mat, min(bevel, r * 0.3), m)

    def lathe(self, profile, at, mat, axis=Z, seg=24, bevel=0.0, shade=None, sweep=360.0, start=0.0):
        """Revolves [(radius, height), ...] around `axis` through `at`."""
        bm = bmesh.new()
        if not self.hi:
            seg = max(6, round(seg * 0.45))
        full = sweep >= 360
        n = seg if full else seg + 1
        rings = []
        for r, h in profile:
            angles = [math.radians(start + sweep * i / seg) for i in range(n)]
            rings.append([bm.verts.new((r * math.cos(t), r * math.sin(t), h)) for t in angles])
        for lo, hi in zip(rings, rings[1:]):
            for i in range(n if full else n - 1):
                j = (i + 1) % n
                bm.faces.new((lo[i], lo[j], hi[j], hi[i]))
        bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5)
        m = Matrix.Translation(V(at)) @ Z.rotation_difference(V(axis).normalized()).to_matrix().to_4x4()
        self._take(bm, mat, bevel, m, shade)

    def tube(self, points, r, mat, seg=6, smooth=5):
        """Cable or pipe through `points` (Catmull-Rom; smooth=1 keeps them straight)."""
        if not self.hi:
            seg, smooth = 4, min(smooth, 2)
        pts = [V(p) for p in points]
        ext = [pts[0] * 2 - pts[1], *pts, pts[-1] * 2 - pts[-2]]
        path = []
        for p0, p1, p2, p3 in zip(ext, ext[1:], ext[2:], ext[3:]):
            for i in range(smooth):
                t = i / smooth
                path.append(0.5 * (2 * p1 + (p2 - p0) * t + (2 * p0 - 5 * p1 + 4 * p2 - p3) * t * t
                                   + (3 * p1 - p0 - 3 * p2 + p3) * t ** 3))
        path.append(pts[-1])
        bm = bmesh.new()
        rings, normal = [], None
        for i, p in enumerate(path):
            d = (path[min(i + 1, len(path) - 1)] - path[max(i - 1, 0)]).normalized()
            normal = d.orthogonal() if normal is None else (normal - d * normal.dot(d)).normalized()
            side = d.cross(normal)
            rings.append([bm.verts.new(p + (normal * math.cos(t) + side * math.sin(t)) * r)
                          for t in (math.tau * k / seg for k in range(seg))])
        for lo, hi in zip(rings, rings[1:]):
            for i in range(seg):
                bm.faces.new((lo[i], lo[(i + 1) % seg], hi[(i + 1) % seg], hi[i]))
        bm.faces.new(rings[0][::-1])
        bm.faces.new(rings[-1])
        self._take(bm, mat)

    # -- details ----------------------------------------------------------

    def bolt(self, at, normal=Z, r=0.012):
        # The shader draws bolts along panel edges; only the full set has them in relief.
        if not self.hi:
            return
        at, n = V(at), V(normal).normalized()
        self.cyl(at - n * 0.004, at + n * 0.012, r, "metal_bare", seg=6, bevel=0)

    def plate(self, size, at, mat, bolts=True, rot=None, thick=0.018, shade=None):
        """Raised armour panel lying flat (before `rot`) with corner bolts; `shade` darkens it."""
        m = Matrix.Translation(V(at))
        if rot:
            m = m @ Matrix.Rotation(math.radians(rot[1]), 4, rot[0])
        bm = bmesh.new()
        bmesh.ops.create_cube(bm, size=1)
        bmesh.ops.scale(bm, vec=(size[0], size[1], thick), verts=bm.verts)
        self._take(bm, mat, thick * 0.35, m, shade)
        if bolts:
            up = m.to_3x3() @ Z
            inset = min(0.035, min(size) * 0.18)
            for sx in (-1, 1):
                for sy in (-1, 1):
                    p = m @ V((sx * (size[0] / 2 - inset), sy * (size[1] / 2 - inset), thick / 2))
                    self.bolt(p, up, min(0.012, inset * 0.45))

    def vent(self, size, at, rot=None, slats=5):
        """Framed louvre lying flat before `rot`; slats run along Y."""
        m = Matrix.Translation(V(at))
        if rot:
            m = m @ Matrix.Rotation(math.radians(rot[1]), 4, rot[0])
        sx, sy = size

        def piece(dim, off, mat, tilt=0.0):
            bm = bmesh.new()
            bmesh.ops.create_cube(bm, size=1)
            bmesh.ops.scale(bm, vec=dim, verts=bm.verts)
            self._take(bm, mat, min(0.005, min(dim) * 0.3),
                       m @ Matrix.Translation(off) @ Matrix.Rotation(tilt, 4, "Y"))

        if not self.hi:
            slats = 2
        piece((sx, sy, 0.008), (0, 0, 0), "rubber")
        for s in (-1, 1):
            piece((0.022, sy, 0.03), (s * sx / 2, 0, 0.012), "metal_dark")
            piece((sx + 0.022, 0.022, 0.03), (0, s * sy / 2, 0.012), "metal_dark")
        step = sx / (slats + 1)
        for i in range(slats):
            piece((step * 0.75, sy - 0.03, 0.007), (-sx / 2 + step * (i + 1), 0, 0.016), "metal_dark", 0.6)

    def piston(self, a, b, r=0.022):
        a, b = V(a), V(b)
        if not self.hi:
            self.cyl(a, b, r * 0.8, "metal_bare", seg=10)
            return
        mid = a.lerp(b, 0.55)
        self.cyl(a, mid, r, "metal_dark", seg=10)
        self.cyl(mid, b, r * 0.6, "metal_bare", seg=10)
        d = (b - a).normalized()
        self.cyl(mid - d * r * 0.8, mid + d * r * 0.3, r * 1.25, "metal_dark", seg=10)
        for p in (a, b):
            self.cyl(p - Y * r * 1.3, p + Y * r * 1.3, r * 0.85, "metal_dark", seg=8)

    def hatch(self, at, r=0.06, mat="paint_primary"):
        at = V(at)
        if not self.hi:
            self.cyl(at, at + Z * 0.025, r, mat, seg=10)
            return
        self.cyl(at - Z * 0.006, at + Z * 0.014, r * 1.18, "metal_dark", seg=14, bevel=0)
        self.cyl(at + Z * 0.01, at + Z * 0.028, r, mat, seg=14)
        self.box((r * 0.9, r * 0.14, 0.012), at + Z * 0.033, "metal_bare", bevel=0)
        for s in (-1, 1):
            self.box((r * 0.3, r * 0.24, 0.016), at + V((-r, s * r * 0.45, 0.02)), "metal_dark", bevel=0)

    def handle(self, a, b, out=Z * 0.03, r=0.006):
        if not self.hi:
            return
        a, b, out = V(a), V(b), V(out)
        self.tube([a, a + out, b + out, b], r, "metal_bare", seg=5, smooth=1)

    def rivets(self, a, b, count, normal=Z, r=0.008):
        a, b = V(a), V(b)
        for i in range(count if self.hi else 0):
            self.bolt(a.lerp(b, i / (count - 1)), normal, r)

    def stripes(self, at, count, step, size, mat="paint_accent", rot=None):
        """Recognition bars."""
        for i in range(count):
            self.box(size, V(at) + V(step) * i, mat, bevel=0, rot=rot)

    def lamp(self, at, facing=X, r=0.028, name=None):
        at, d = V(at), V(facing).normalized()
        self.cyl(at - d * r * 1.2, at, r * 1.25, "metal_dark", seg=10)
        self.lathe([(r, 0), (r * 0.75, r * 0.35), (0, r * 0.45)], at, "lamp", axis=d, seg=10)
        self.cyl(at - d * r * 0.2, at + d * r * 0.3, r * 1.18, "metal_bare", seg=10, caps=False, bevel=0)
        if name:
            self.model.empty(name, at + d * r, self)

    def antenna(self, at, height, lean=(-0.05, 0, 0)):
        at = V(at)
        self.cyl(at, at + Z * 0.05, 0.022, "metal_dark", seg=8)
        tip = at + V(lean) + Z * height
        self.cyl(at + Z * 0.04, tip, 0.007, "metal_bare", r2=0.004, seg=5, bevel=0)
        self.cyl(tip, tip + Z * 0.025, 0.011, "paint_accent", seg=6)

    def rail(self, points, height=0.09, r=0.008, mat="metal_bare"):
        """Handrail: posts under a continuous bar."""
        pts = [V(p) for p in points]
        self.tube([p + Z * height for p in pts], r, mat, seg=5, smooth=1)
        for a, b in zip(pts, pts[1:]):
            n = max(1, round((b - a).length / 0.22))
            for i in range(n + 1 if self.hi else 0):
                p = a.lerp(b, i / n)
                self.cyl(p, p + Z * height, r * 0.9, mat, seg=5, bevel=0)

    def chunks(self, center, spread, count, size, seed=5):
        """A heap of broken glass lumps."""
        rng = random.Random(seed)
        center = V(center)
        for _ in range(count):
            c = center + V((rng.uniform(-1, 1) * spread[0], rng.uniform(-1, 1) * spread[1], rng.uniform(0, size * 0.5)))
            self.hull([c + V((rng.uniform(-1, 1), rng.uniform(-1, 1), rng.uniform(-0.7, 0.9))) * size
                       for _ in range(7)], "glass_glow", 0)

    def shard(self, root, direction, length, radius, rng, depth=2, glow=0.25):
        """One branching fulgurite tube: dark thick root, bright thin tips."""
        root, d = V(root), V(direction).normalized()
        sides = 5 if self.hi else 4
        bend = V((rng.uniform(-1, 1), rng.uniform(-1, 1), rng.uniform(-1, 1))) * length * 0.16
        points = [root, root + d * length * 0.5 + bend, root + d * length]
        radii = [radius, radius * 0.7, radius * 0.28]
        levels = [glow * 0.25, min(0.85, glow * 0.8 + 0.34), 1.0]
        side = d.orthogonal().normalized()
        base = len(self.verts)
        for p, r in zip(points, radii):
            for k in range(sides):
                a = math.tau * k / sides
                self.verts.append(p + (side * math.cos(a) + d.cross(side).normalized() * math.sin(a))
                                  * r * rng.uniform(0.75, 1.25))
        for ring in range(2):
            for k in range(sides):
                i, j = base + ring * sides + k, base + ring * sides + (k + 1) % sides
                self.faces.append([i, j, j + sides, i + sides])
                self.mats.append("glass_glow")
                jitter = rng.uniform(0.55, 1.15)
                self.shades.append([levels[ring] * jitter, levels[ring] * jitter,
                                    levels[ring + 1] * jitter, levels[ring + 1] * jitter])
        if depth > 0:
            for t, at in ((0.5, points[1]), (0.8, points[1].lerp(points[2], 0.6))):
                if depth < 2 and t > 0.6:
                    continue
                off = V((rng.uniform(-1, 1), rng.uniform(-1, 1), rng.uniform(-0.3, 1)))
                self.shard(at, d * 0.4 + off.normalized(), length * rng.uniform(0.4, 0.65), radius * 0.45, rng,
                           depth - 1, levels[1])

    def shards(self, center, spread, count, size, seed=3):
        """A cluster of fulgurite growing from around `center`."""
        rng = random.Random(seed)
        center = V(center)
        for _ in range(count):
            root = center + V((rng.uniform(-1, 1) * spread[0], rng.uniform(-1, 1) * spread[1], 0))
            lean = V((rng.uniform(-0.7, 0.7), rng.uniform(-0.7, 0.7), 1))
            self.shard(root, lean, size * rng.uniform(0.8, 1.4), size * 0.17, rng, 2 if self.hi else 1,
                       rng.uniform(0.08, 0.3))

    def chunks(self, center, spread, count, size, seed=5):
        """A heap of broken glass lumps, mostly dark with a few hot ones."""
        rng = random.Random(seed)
        center = V(center)
        for _ in range(count if self.hi else count * 2 // 3):
            c = center + V((rng.uniform(-1, 1) * spread[0], rng.uniform(-1, 1) * spread[1], rng.uniform(0, size * 0.5)))
            bm = bmesh.new()
            for _ in range(7 if self.hi else 5):
                bm.verts.new(c + V((rng.uniform(-1, 1), rng.uniform(-1, 1), rng.uniform(-0.7, 0.9))) * size)
            out = bmesh.ops.convex_hull(bm, input=bm.verts)
            bmesh.ops.delete(bm, geom=[v for v in out["geom_interior"] if isinstance(v, bmesh.types.BMVert)],
                             context="VERTS")
            self._take(bm, "glass_glow", 0, shade=rng.choice((0.0, 0.03, 0.06, 0.1, 0.18, 0.75)))

    def decal(self, cell, at, normal, size, up=None, under="paint_primary", slot=0):
        """Painted marking: a quad just off a surface. `size` is (width, height) in units."""
        at, n = V(at), V(normal).normalized()
        up = V(up) if up else (X if abs(n.z) > 0.7 else Z)
        up = (up - n * up.dot(n)).normalized()
        right = up.cross(n)
        col, row, cells = DECALS[cell]
        w, h = size
        base = len(self.verts)
        at += n * 0.0025
        self.verts += [at + right * sx * w / 2 + up * sy * h / 2 for sx, sy in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
        u0, u1, v0, v1 = col / 8, (col + cells) / 8, row / 8, (row + 1) / 8
        if cell == "digit":
            # Cut the empty sides off so the two quads of a number do not cover each other.
            u0, u1 = u0 + DIGIT_TRIM / 8, u1 - DIGIT_TRIM / 8
            verts = self.verts[base:]
            mid = sum(verts, Vector()) / 4
            self.verts[base:] = [p - right * (p - mid).dot(right) * 2 * DIGIT_TRIM for p in verts]
        kind = {"digit": 1, "emblem": 2, "hazard": 3}.get(cell, 0)
        if not self.wrap:
            self.decals[len(self.faces)] = ([(u0, v1), (u1, v1), (u1, v0), (u0, v0)], (kind, slot))
            self.faces.append([base, base + 1, base + 2, base + 3])
            self.mats.append("decal")
            self.shades.append(INDEX[under] / 16)
            return
        # On a round body the marking bends with the skin, or it would read as a flat plate.
        corners = self.verts[base:]
        del self.verts[base:]
        radius = math.hypot(at.x, at.y)
        columns = 6
        for i in range(columns + 1):
            for low, high in ((corners[0], corners[1]), (corners[3], corners[2])):
                p = low.lerp(high, i / columns)
                flat = V((at.x, at.y, 0)).normalized()
                turn = (p - flat * p.dot(flat) - Z * p.z).dot(Z.cross(flat)) / radius
                spoke = Matrix.Rotation(turn, 3, "Z") @ flat
                self.verts.append(spoke * radius + Z * p.z)
        for i in range(columns):
            a, b = u0 + (u1 - u0) * i / columns, u0 + (u1 - u0) * (i + 1) / columns
            j = base + i * 2
            self.decals[len(self.faces)] = ([(a, v1), (b, v1), (b, v0), (a, v0)], (kind, slot))
            self.faces.append([j, j + 2, j + 3, j + 1])
            self.mats.append("decal")
            self.shades.append(INDEX[under] / 16)

    def number(self, at, normal, height, up=None, under="paint_primary"):
        """Two stencil digits; the game picks them per unit."""
        n = V(normal).normalized()
        up = V(up) if up else (X if abs(n.z) > 0.7 else Z)
        right = (up - n * up.dot(n)).normalized().cross(n)
        for slot, side in enumerate((-1, 1)):
            self.decal("digit", V(at) + right * side * height * (0.5 - DIGIT_TRIM), n, (height, height), up, under, slot)

    def placard(self, cell, at, normal, size, mat="paint_primary", up=None, bolts=True):
        """A bolted sign plate with a marking; `cell` "number" gives two unit digits."""
        at, n = V(at), V(normal).normalized()
        up = V(up) if up else (X if abs(n.z) > 0.7 else Z)
        up = (up - n * up.dot(n)).normalized()
        right = up.cross(n)
        w, h = size
        quad = [at + right * sx * w * 0.6 + up * sy * h * 0.64 for sx, sy in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
        face, n = self.slab(quad, 0.012, mat, out=n, bolts=bolts)
        if cell == "number":
            self.number(face, n, h, up=up, under=mat)
        else:
            self.decal(cell, face, n, size, up=up, under=mat)

    # -- mechanics --------------------------------------------------------

    def slab(self, quad, thick, mat="paint_primary", out=None, bolts=True, shade=None):
        """A thick armour plate standing on `quad` (four coplanar corners, in order).

        Returns (centre of the outer face, its normal) for bolting things on.
        """
        q = [V(p) for p in quad]
        n = (q[2] - q[0]).cross(q[3] - q[1]).normalized()
        center = (q[0] + q[1] + q[2] + q[3]) / 4
        if n.dot(V(out) if out else center) < 0:
            n = -n
        bm = bmesh.new()
        for p in q:
            bm.verts.new(p)
            bm.verts.new(p + n * thick)
        bmesh.ops.convex_hull(bm, input=bm.verts)
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        bmesh.ops.dissolve_limit(bm, angle_limit=0.02, verts=bm.verts, edges=bm.edges)
        self._take(bm, mat, min(0.006, thick * 0.3), shade=shade)
        if bolts:
            for p in q:
                self.bolt(p.lerp(center, 0.16) + n * thick, n, 0.008)
        return center + n * thick, n

    def ladder(self, a, b, width, out, r=0.006):
        """Two rails from `a` to `b`, `width` apart, standing `out` off the surface."""
        a, b, out = V(a), V(b), V(out)
        side = (b - a).cross(out).normalized() * width / 2
        for s in (-1, 1):
            self.tube([a + side * s, a + side * s + out, b + side * s + out, b + side * s], r, "metal_bare",
                      seg=5, smooth=1)
        n = max(2, int((b - a).length / 0.05))
        for i in range(1, n if self.hi else 1):
            c = a.lerp(b, i / n) + out
            self.cyl(c - side, c + side, r * 0.75, "metal_bare", seg=5, bevel=0)

    def roll(self, a, b, r, mat="paint_trim", straps=2):
        """A strapped bundle: tarpaulin, bedroll or filter drum."""
        a, b = V(a), V(b)
        self.cyl(a, b, r, mat, seg=12, bevel=r * 0.4)
        for i in range(straps):
            c = a.lerp(b, (i + 1) / (straps + 1))
            d = (b - a).normalized() * 0.01
            self.cyl(c - d, c + d, r * 1.08, "rubber", seg=12, bevel=0)


    def hinge(self, a, b, r=0.012):
        a, b = V(a), V(b)
        for i in range(3 if self.hi else 0):
            t0, t1 = (i / 3, i / 3 + 0.24) if self.hi else (0, 1)
            self.cyl(a.lerp(b, t0), a.lerp(b, t1), r, "metal_dark", seg=8, bevel=0)

    def hose(self, points, r=0.009, count=1, gap=(0, 0, 0.022), clamps=True):
        """A bundle of `count` cables side by side, with clamps at the inner points."""
        gap = V(gap)
        for i in range(count if self.hi else 1):
            off = gap * (i - (count - 1) / 2) if self.hi else Vector()
            self.tube([V(p) + off for p in points], r if self.hi else r * 1.4, "rubber" if i % 2 == 0 else "metal_dark",
                      seg=5)
        if clamps and self.hi:
            for p in points[1:-1]:
                self.cyl(V(p) - gap * count * 0.55, V(p) + gap * count * 0.55, r * 1.3, "metal_bare", seg=6, bevel=0)

    def spring(self, a, b, r=0.028, turns=6, wire=0.006):
        a, b = V(a), V(b)
        d = b - a
        if not self.hi:
            self.cyl(a, b, r * 0.8, "metal_dark", seg=8)
            return
        side = d.orthogonal().normalized()
        other = d.normalized().cross(side)
        steps = turns * 8
        self.tube([a + d * (i / steps) + (side * math.cos(i * math.tau / 8) + other * math.sin(i * math.tau / 8)) * r
                   for i in range(steps + 1)], wire, "metal_bare", seg=4, smooth=1)
        self.cyl(a, b, r * 0.45, "metal_dark", seg=8)

    def toolbox(self, at, size, mat="paint_trim", rot=None):
        at = V(at)
        sx, sy, sz = size
        self.box(size, at, mat, 0.01, rot)
        self.box((sx * 1.04, sy * 1.04, sz * 0.12), at + Z * sz * 0.2, "metal_dark", 0, rot)
        if self.hi:
            for s in (-1, 1):
                self.box((0.014, 0.012, sz * 0.42), at + V((s * sx * 0.3, -sy / 2 - 0.003, sz * 0.12)), "metal_bare", 0, rot)
                self.box((0.014, 0.012, sz * 0.42), at + V((s * sx * 0.3, sy / 2 + 0.003, sz * 0.12)), "metal_bare", 0, rot)
            self.handle(at + V((-sx * 0.2, 0, sz / 2)), at + V((sx * 0.2, 0, sz / 2)), Z * 0.02, 0.005)

    def towhook(self, at, facing=X, r=0.02):
        at, d = V(at), V(facing).normalized()
        self.box((0.03, 0.05, 0.035), at, "metal_dark", 0.006)
        if not self.hi:
            return
        c = at + d * (0.015 + r)
        side = d.cross(Z).normalized()
        self.tube([c + (d * math.cos(t) + side * math.sin(t)) * r for t in (math.tau * i / 8 for i in range(9))],
                  r * 0.32, "metal_bare", seg=5, smooth=1)

    def louvres(self, at, width, height, depth, facing=X, slats=5):
        """A deep vent: a dark cavity behind tilted slats, framed. `facing` is +-X or +-Y."""
        at, d = V(at), V(facing).normalized()
        side = Z.cross(d)
        yaw = ("Z", math.degrees(math.atan2(d.y, d.x)))
        self.box((depth * 0.4, width, height), at - d * depth * 0.8, "rubber", 0, yaw)
        for s in (-1, 1):
            self.box((depth, 0.016, height + 0.032), at - d * depth * 0.35 + side * s * (width / 2 + 0.008),
                     "metal_dark", 0.004, yaw)
            self.box((depth, width, 0.016), at - d * depth * 0.35 + Z * s * (height / 2 + 0.008), "metal_dark", 0.004, yaw)
        n = slats if self.hi else 2
        for i in range(n):
            self.box((depth * 0.55, width, height / n * 0.34), at - d * depth * 0.25 + Z * (height * ((i + 0.5) / n - 0.5)),
                     "metal_bare", 0, yaw)

    def sensors(self, at, facing=X):
        """A cluster of one big and two small optics on a bracket."""
        at, d = V(at), V(facing).normalized()
        side = Z.cross(d).normalized()
        self.box((0.075, 0.1, 0.07), at, "paint_trim", 0.012, ("Z", math.degrees(math.atan2(d.y, d.x))))
        for off, r in ((side * -0.022, 0.024), (side * 0.028 + Z * 0.014, 0.013), (side * 0.028 - Z * 0.018, 0.011)):
            c = at + off + d * 0.036
            self.cyl(c, c + d * 0.022, r, "metal_dark", seg=10)
            self.cyl(c + d * 0.02, c + d * 0.026, r * 0.68, "glass_glow", seg=10, bevel=0)


class Model:
    def __init__(self, name, hi=True):
        self.name, self.hi = name, hi
        self.rng = random.Random(name)
        # Stands on the ground, which shades its foot and drifts sand against it.
        self.grounded = True
        self.parts = []
        self.empties = []
        self.root = self.part("root", (0, 0, 0), None)

    def part(self, name, pivot=(0, 0, 0), parent="root"):
        if parent == "root":
            parent = self.root
        elif isinstance(parent, str):
            parent = self.get(parent)
        p = Part(self, name, pivot, parent)
        self.parts.append(p)
        return p

    def get(self, name):
        return next(p for p in self.parts if p.name == name)

    def empty(self, name, at, parent=None):
        self.empties.append((name, V(at), parent or self.root))

    # -- finishing --------------------------------------------------------

    def _occlusion(self):
        verts, polys = [], []
        for p in self.parts:
            base = len(verts)
            verts += p.verts
            polys += [[base + i for i in f] for f, m in zip(p.faces, p.mats) if m != "decal"]
        if not self.grounded:
            return BVHTree.FromPolygons(verts, polys)
        base = len(verts)
        verts += [V((-9, -9, 0)), V((9, -9, 0)), V((9, 9, 0)), V((-9, 9, 0))]
        polys.append([base, base + 1, base + 2, base + 3])
        return BVHTree.FromPolygons(verts, polys)

    def _attributes(self, part, tree, rays, dust):
        """Per corner: two UV layers and the colour (occlusion, shade, sand, material + heat).

        uv0 is the position on the face in units, uv1 the face's size (x = -1 on chamfers,
        0 where no panel edges belong). Decals carry atlas coordinates and their kind instead.
        """
        hot = [at for name, at, _ in self.empties if name.startswith("exhaust")]
        uv0, uv1, colors = [], [], []
        cache = {}
        for index, (f, shade, mat) in enumerate(zip(part.faces, part.shades, part.mats)):
            pts = [part.verts[i] for i in f]
            center = sum(pts, V((0, 0, 0))) / len(pts)
            normal = V((0, 0, 0))
            for i in range(2, len(pts)):
                normal += (pts[i - 1] - pts[0]).cross(pts[i] - pts[0])
            area = normal.length / 2
            normal.normalize()

            if index in part.decals:
                coords, info = part.decals[index]
                uv0 += coords
                if part.wrap:
                    # The marking also carries where it lies on the skin, so the paint
                    # under it matches: x = -(1 + round the body + 8 * kind), y = height.
                    assert info[1] == 0, "no unit numbers on wrapped parts"
                    uv1 += [(-(1 + (math.atan2(p.y, p.x) - math.pi / 2) % math.tau * WRAP_RADIUS + 8 * info[0]), p.z)
                            for p in pts]
                else:
                    uv1 += [info] * len(pts)
            elif part.wrap:
                # Continuous around an upright body; the seam sits at the back (+Y).
                angles = [(math.atan2(p.y, p.x) - math.pi / 2) % math.tau for p in pts]
                if max(angles) - min(angles) > math.pi:
                    angles = [a + math.tau if a < math.pi else a for a in angles]
                uv0 += [(a * WRAP_RADIUS, p.z) for a, p in zip(angles, pts)]
                uv1 += [(0.0, 0.0)] * len(pts)
            else:
                longest = max((pts[i] - pts[i - 1] for i in range(len(pts))), key=lambda e: e.length)
                u = longest.normalized()
                v = normal.cross(u)
                if abs(u.z) > abs(v.z):
                    u, v = v, -u
                if v.z < 0:
                    u, v = -u, -v
                pu, pv = [p.dot(u) for p in pts], [p.dot(v) for p in pts]
                w, h = max(pu) - min(pu), max(pv) - min(pv)
                uv0 += [(a - min(pu), b - min(pv)) for a, b in zip(pu, pv)]
                if index in part.edges:
                    size = (-1.0, 0.0)
                elif mat in PAINTED and min(w, h) > 0.085 and area > 0.78 * w * h:
                    size = (w, h)
                else:
                    size = (0.0, 0.0)
                uv1 += [size] * len(pts)

            key_n = tuple(round(c, 1) for c in normal)
            turn = Z.rotation_difference(normal)
            for corner, p in enumerate(pts):
                key = (tuple(round(c, 3) for c in p), key_n)
                occ = cache.get(key)
                if occ is None:
                    o = p.lerp(center, 0.08) + normal * 0.006
                    hits = sum(tree.ray_cast(o, turn @ d, 0.16)[0] is not None for d in rays)
                    occ = cache[key] = hits / len(rays)
                low = max(0.0, 1.0 - p.z / dust)
                sand = min(1.0, low * 0.85 + occ * 0.5 * max(0.0, 1.0 - p.z / (dust * 2.5)))
                heat = max((1.0 - (p - at).length / 0.16 for at in hot), default=0.0)
                value = shade[corner] if isinstance(shade, list) else shade
                alpha = (INDEX[mat] + 0.05 + 0.9 * max(0.0, heat)) / 16
                colors.append((1.0 - 0.65 * occ, value, sand, alpha))
        return uv0, uv1, colors

    def finish(self, dust=0.22):
        """Turns the parts into Blender objects."""
        rays = []
        count = 14 if self.hi else 8
        for i in range(count):
            z = 1 - (i + 0.5) / count * 0.85
            a = i * 2.39996
            rays.append(V((math.cos(a) * math.sqrt(1 - z * z), math.sin(a) * math.sqrt(1 - z * z), z)))
        tree = self._occlusion()

        mats = {}
        for name, (rgb, metal, rough, glow) in MATERIALS.items():
            m = bpy.data.materials.new(name)
            m.use_nodes = True
            bsdf = next(n for n in m.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
            bsdf.inputs["Base Color"].default_value = (*rgb, 1)
            bsdf.inputs["Metallic"].default_value = metal
            bsdf.inputs["Roughness"].default_value = rough
            if glow:
                bsdf.inputs["Emission Color"].default_value = (*rgb, 1)
                bsdf.inputs["Emission Strength"].default_value = glow
            mats[name] = m

        objects = {}
        scene = bpy.context.scene.collection
        for p in self.parts:
            data = None
            if p.faces:
                data = bpy.data.meshes.new(p.name)
                data.from_pydata([v - p.pivot for v in p.verts], [], p.faces)
                used = sorted(set(p.mats))
                for name in used:
                    data.materials.append(mats[name])
                data.polygons.foreach_set("material_index", [used.index(n) for n in p.mats])
                data.polygons.foreach_set("use_smooth", [True] * len(p.faces))
                data.set_sharp_from_angle(angle=math.radians(50))
                uv0, uv1, colors = self._attributes(p, tree, rays, dust)
                for layer, uvs in (("UVMap", uv0), ("Size", uv1)):
                    # The glTF exporter flips V; flip here so the file holds the values as they are.
                    data.uv_layers.new(name=layer).data.foreach_set("uv", [c for a, b in uvs for c in (a, 1 - b)])
                attr = data.color_attributes.new("Col", "FLOAT_COLOR", "CORNER")
                attr.data.foreach_set("color", [c for col in colors for c in col])
                data.color_attributes.active_color = attr
            name = self.name if p is self.root else p.name
            ob = bpy.data.objects.new(name, data)
            scene.objects.link(ob)
            objects[p] = ob
            if p.parent:
                ob.parent = objects[p.parent]
                ob.location = p.pivot - p.parent.pivot
            if data:
                mod = ob.modifiers.new("normals", "WEIGHTED_NORMAL")
                mod.keep_sharp = True
        for name, at, parent in self.empties:
            ob = bpy.data.objects.new(name, None)
            scene.objects.link(ob)
            ob.parent = objects[parent]
            ob.location = at - parent.pivot

    def triangles(self):
        return sum(len(f) - 2 for p in self.parts for f in p.faces)
