"""Contact sheet: the pieces at the sizes the game shows them. `python -B sheet.py OUT.png`."""
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFont

from lib import FONT, OUT

PANEL_CORNER, BUTTON_CORNER = 20, 11  # on screen, in interface units
INK = (232, 237, 227, 255)


def load(name):
    return Image.open(OUT / name).convert("RGBA")


def size(img, w, h=None):
    h = w if h is None else h
    return img.resize((int(w), int(h)), Image.LANCZOS)


def nine(img, corner, w, h, on_screen):
    """As a stretched nine-slice with corners `on_screen` pixels wide."""
    tw, th = img.size
    c = min(on_screen, w // 2, h // 2)
    out = Image.new("RGBA", (w, h))
    xs, xd = (0, corner, tw - corner, tw), (0, c, w - c, w)
    ys, yd = (0, corner, th - corner, th), (0, c, h - c, h)
    for i in range(3):
        for j in range(3):
            dw, dh = xd[i + 1] - xd[i], yd[j + 1] - yd[j]
            if dw > 0 and dh > 0:
                out.paste(img.crop((xs[i], ys[j], xs[i + 1], ys[j + 1])).resize((dw, dh), Image.BILINEAR),
                          (xd[i], yd[j]))
    return out


def desert(w, h, top=(96, 70, 52), bottom=(128, 90, 58)):
    v = np.linspace(0, 1, h)[:, None, None]
    a = np.array(top) * (1 - v) + np.array(bottom) * v
    a = a + np.random.default_rng(1).normal(0, 4, (h, w, 1))
    return Image.fromarray(np.clip(np.dstack([np.broadcast_to(a, (h, w, 3)), np.full((h, w), 255)]), 0, 255)
                           .astype(np.uint8), "RGBA")


def text(img, xy, string, px, fill=INK, centre=False):
    d = ImageDraw.Draw(img)
    f = ImageFont.truetype(str(FONT), int(px))
    d.text(xy, string, font=f, fill=fill, anchor="mm" if centre else "lt")


def block(k):
    """Everything at `k` pixels per interface unit."""
    def u(v):
        return int(round(v * k))

    out = desert(u(1350), u(1150))
    put = lambda im, x, y: out.alpha_composite(im, (u(x), u(y)))
    text(out, (u(10), u(6)), f"{k}x interface scale", u(14))
    for i, name in enumerate(("title_ru.png", "title_en.png")):
        t = load(name)
        put(size(t, u(500), u(500) * t.height / t.width), 20 + i * 560, 30)

    panel = load("panel.png")
    small = nine(panel, 48, u(400), u(150), u(PANEL_CORNER))
    text(small, (u(22), u(20)), "Сухой фронт  /  Dryline", u(20))
    text(small, (u(22), u(52)), "Стекло 1240    Энергия 86/120", u(14), (148, 166, 161, 255))
    put(small, 20, 185)
    put(nine(panel, 48, u(700), u(420), u(PANEL_CORNER)), 20, 345)

    states = ("button.png", "button_hover.png", "button_on.png")
    labels = ("Новая игра", "Наведение", "Selected")
    for i, (name, label) in enumerate(zip(states, labels)):
        for w, h, x, y, px in ((150, 34, 440 + i * 165, 190, 15), (320, 48, 750, 345 + i * 60, 19)):
            b = nine(load(name), 28, u(w), u(h), u(BUTTON_CORNER))
            text(b, (u(w) // 2, u(h) // 2), label, u(px), centre=True)
            put(b, x, y)

    machine = [(214, 201, 168, 255), (70, 72, 76, 255), (112, 134, 104, 255)]
    for j, (w, h, y, step) in enumerate(((76, 76, 535, 84), (80, 84, 620, 90), (152, 152, 712, 122))):
        for i, name in enumerate(("card.png", "card_hover.png", "card_on.png")):
            card = size(load(name), u(w), u(h))
            d = ImageDraw.Draw(card)
            # A stand-in machine, to judge contrast against cream, dark grey and sage.
            d.polygon([(u(w * a), u(h * b)) for a, b in ((0.22, 0.62), (0.34, 0.44), (0.62, 0.44), (0.80, 0.62),
                                                         (0.72, 0.72), (0.28, 0.72))], fill=machine[i])
            text(card, (u(w) // 2, u(h * 0.79)), "Mastiff", u(h * 0.12), centre=True)
            text(card, (u(w) // 2, u(h * 0.90)), "900", u(h * 0.11), (255, 184, 74, 255), centre=True)
            if j < 2:
                put(card, 750 + i * step, y)
            else:
                put(card, 750 + i * 128, y)

    for i, f in enumerate(("meridian", "cinder", "windward")):
        e = load(f"emblem_{f}.png")
        put(size(e, u(40)), 30 + i * 52, 785)
        put(size(e, u(96)), 200 + i * 110, 772)
        put(size(e, u(256)), 20 + i * 265, 872)

    strip = nine(panel, 48, u(520), u(128), u(PANEL_CORNER))
    for i, n in enumerate(("glass", "power", "storm", "sun", "attack", "stop", "sell", "map")):
        ic = load(f"icon_{n}.png")
        strip.alpha_composite(size(ic, u(24)), (u(26 + i * 40), u(18)))
        strip.alpha_composite(size(ic, u(64)), (u(14 + i * 62), u(50)))
    strip.alpha_composite(size(load("arrow.png"), u(36)), (u(360), u(12)))
    put(strip, 815, 880)

    cur = load("cursor.png")
    for i, ground in enumerate(((182, 140, 92, 255), (10, 17, 21, 255))):
        tile = Image.new("RGBA", (u(60), u(50)), ground)
        tile.alpha_composite(size(cur, u(32)), (u(14), u(9)))
        put(tile, 830 + i * 70, 1040)
    return out


def alpha_check():
    """Every file over black, white and sand, at its own size or shrunk to fit."""
    names = sorted(p.name for p in OUT.glob("*.png"))
    cell = 200
    cols = 11
    rows = (len(names) + cols - 1) // cols
    out = Image.new("RGBA", (cols * cell, rows * cell * 3), (0, 0, 0, 255))
    for g, ground in enumerate(((0, 0, 0, 255), (255, 255, 255, 255), (182, 140, 92, 255))):
        out.paste(Image.new("RGBA", (cols * cell, rows * cell), ground), (0, g * rows * cell))
        for i, n in enumerate(names):
            im = load(n)
            im.thumbnail((cell - 8, cell - 8), Image.LANCZOS)
            out.alpha_composite(im, (i % cols * cell + 4, g * rows * cell + i // cols * cell + 4))
    return out


if __name__ == "__main__":
    a, b = block(1), block(3)
    sheet = Image.new("RGBA", (b.width, a.height + b.height), (40, 32, 28, 255))
    sheet.alpha_composite(a, (0, 0))
    sheet.alpha_composite(b, (0, a.height))
    sheet.convert("RGB").save(sys.argv[1])
    alpha_check().convert("RGB").save(sys.argv[1].replace(".png", "_alpha.png"))
