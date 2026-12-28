"""Running gear shared by several vehicles."""
import math

from kit import V, Y, Z


def wheel(part, center, r, width, lugs=12, seg=18):
    """Tyre with tread blocks, dished rim and bolted hub, axle along Y."""
    c = V(center)
    w = width / 2
    part.lathe([(r * 0.6, -w * 0.8), (r * 0.84, -w), (r * 0.95, -w * 0.55), (r * 0.95, w * 0.55), (r * 0.84, w),
                (r * 0.6, w * 0.8), (r * 0.6, -w * 0.8)], c, "rubber", axis=Y, seg=seg)
    for i in range(lugs):
        a = math.tau * i / lugs
        for side in (-1, 1):
            b = a + (0.5 if side > 0 else 0) * math.tau / lugs
            part.box((r * 0.2, w * 0.9, r * 0.11), c + V((math.cos(b) * r * 0.945, side * w * 0.46, math.sin(b) * r * 0.945)),
                     "rubber", bevel=0, rot=("Y", 90 - math.degrees(b)))
    for side in (-1, 1):
        o = Y * side
        part.lathe([(r * 0.62, 0), (r * 0.55, 0.012), (r * 0.42, -0.004), (r * 0.22, 0.012), (r * 0.2, 0.03),
                    (0, 0.034)], c + o * w * 0.66, "metal_dark", axis=o, seg=12)
        part.cyl(c + o * (w * 0.66 + 0.02), c + o * (w * 0.66 + 0.055), r * 0.13, "metal_bare", seg=8)
        for k in range(6):
            a = math.tau * k / 6
            part.bolt(c + V((math.cos(a) * r * 0.32, side * (w * 0.66 + 0.004), math.sin(a) * r * 0.32)), o, r * 0.055)
