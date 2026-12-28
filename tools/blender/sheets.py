"""Renders every model in the game shader and composes the preview sheets.

    cargo build -p dryline-models --example preview --target-dir target/models
    python tools/blender/sheets.py [NAME ...]

Close-ups go to previews/closeups/, the sheets are previews/units.png and structures.png.
"""
import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
CRATE = ROOT / "crates" / "models"
EXE = ROOT / "target" / "models" / "debug" / "examples" / "preview.exe"
SHOTS = HERE / "previews" / "closeups"
UNITS = ["gleaner", "jackal", "mastiff", "heron"]
STRUCTURES = ["anchor", "vane", "kiln", "foundry", "spire", "lance", "crucible"]


def render(args):
    path, options = args
    subprocess.run([str(EXE), *options, "--screenshot", str(path)], cwd=CRATE, check=True, timeout=120,
                   env={**os.environ, "CARGO_MANIFEST_DIR": str(CRATE)}, capture_output=True)


def cropped(path):
    """The middle of a shot, where the model stands."""
    image = Image.open(path).convert("RGB")
    w, h = image.size
    return image.crop((int(w * 0.28), int(h * 0.14), int(w * 0.72), int(h * 0.86)))


def sheet(names, columns, out):
    tiles = [cropped(SHOTS / f"{n}.png").resize((800, 737), Image.LANCZOS) for n in names]
    rows = (len(tiles) + columns - 1) // columns
    image = Image.new("RGB", (800 * columns, 737 * rows), (20, 14, 10))
    font = ImageFont.truetype(str(ROOT / "assets" / "fonts" / "FiraSans-Medium.ttf"), 30)
    for i, (name, tile) in enumerate(zip(names, tiles)):
        at = (800 * (i % columns), 737 * (i // columns))
        image.paste(tile, at)
        ImageDraw.Draw(image).text((at[0] + 20, at[1] + 14), name, font=font, fill=(40, 20, 8))
    image.save(out)


if __name__ == "__main__":
    SHOTS.mkdir(parents=True, exist_ok=True)
    names = sys.argv[1:] or UNITS + STRUCTURES
    with ThreadPoolExecutor(3) as pool:
        list(pool.map(render, [(SHOTS / f"{n}.png", ["--only", n]) for n in names]))
    if all((SHOTS / f"{n}.png").exists() for n in UNITS):
        sheet(UNITS, 2, HERE / "previews" / "units.png")
    if all((SHOTS / f"{n}.png").exists() for n in STRUCTURES):
        sheet(STRUCTURES, 3, HERE / "previews" / "structures.png")
