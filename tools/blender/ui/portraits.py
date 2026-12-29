"""Crops the pictures taken by the `portraits` example into build-card art.

    python tools/blender/ui/portraits.py FOLDER_WITH_PICTURES

Writes assets/ui/cards/KIND_LIVERY.png, 240x176, on a transparent background.
"""

import sys
from pathlib import Path

from PIL import Image, ImageEnhance

OUT = Path(__file__).resolve().parents[3] / "assets" / "ui" / "cards"
WIDTH, HEIGHT = 240, 176
# Tall ones are drawn larger and lose their foot behind the caption.
ZOOM = {"anchor": 1.3, "vane": 1.35, "spire": 1.35, "crucible": 1.35, "heron": 1.22, "lance": 1.15}


def card(path: Path) -> Image.Image:
    kind = path.stem.split("_")[0]
    picture = Image.open(path).convert("RGBA")
    picture = picture.crop(picture.getchannel("A").getbbox())
    scale = min((WIDTH - 8) / picture.width, (HEIGHT - 8) / picture.height * ZOOM.get(kind, 1.0))
    size = (round(picture.width * scale), round(picture.height * scale))
    # Premultiplied, so that no colour bleeds in from clear pixels.
    picture = picture.convert("RGBa").resize(size, Image.LANCZOS).convert("RGBA")
    alpha = picture.getchannel("A")
    picture = ImageEnhance.Contrast(ImageEnhance.Brightness(picture.convert("RGB")).enhance(1.12)).enhance(1.08)
    picture.putalpha(alpha)
    out = Image.new("RGBA", (WIDTH, HEIGHT), (0, 0, 0, 0))
    top = 4 if size[1] > HEIGHT - 8 else HEIGHT - 4 - size[1] - (HEIGHT - 8 - size[1]) // 2
    out.paste(picture, ((WIDTH - size[0]) // 2, top))
    return out


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    total = 0
    for path in sorted(Path(sys.argv[1]).glob("*_*.png")):
        target = OUT / path.name
        card(path).quantize(256, method=Image.Quantize.FASTOCTREE, dither=Image.Dither.FLOYDSTEINBERG).convert("RGBA").save(target, optimize=True)
        total += target.stat().st_size
    print(f"{total / 1e6:.2f} MB in {OUT}")


if __name__ == "__main__":
    main()
