"""Builds models and exports both sets, assets/models/{hi,lo}/<name>.glb. Usage:
blender --background --factory-startup --python-exit-code 1 --python build.py -- [NAME ...]

The files carry geometry only; the shared textures come from textures.py.
"""
import importlib
import sys
from pathlib import Path

import bpy

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE / "models")]
import kit  # noqa: E402

UNITS = ["gleaner", "jackal", "mastiff", "heron"]
STRUCTURES = ["anchor", "vane", "kiln", "foundry", "spire", "lance", "crucible"]
WEAPONS = ["missile"]

names = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
for name in names or UNITS + STRUCTURES + WEAPONS:
    for level in ("hi", "lo"):
        bpy.ops.wm.read_factory_settings(use_empty=True)
        model = kit.Model(name, level == "hi")
        importlib.import_module(name).build(model)
        model.finish(dust=0.22 if model.grounded else 1e-4)
        out = HERE.parent.parent / "assets" / "models" / level
        out.mkdir(parents=True, exist_ok=True)
        path = out / f"{name}.glb"
        bpy.ops.export_scene.gltf(filepath=str(path), export_format="GLB", export_apply=True, export_yup=True,
                                  export_image_format="NONE", export_vertex_color="ACTIVE",
                                  export_active_vertex_color_when_no_material=True)
        print(f"MODEL {name} {level} triangles={model.triangles()} kib={path.stat().st_size // 1024}")
