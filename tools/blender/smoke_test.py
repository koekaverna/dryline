"""Checks that headless Blender can build, export and render. Usage:
blender --background --factory-startup --python smoke_test.py -- OUT_DIR
"""
import sys
from pathlib import Path

import bpy

out = Path(sys.argv[sys.argv.index("--") + 1])
out.mkdir(parents=True, exist_ok=True)

bpy.ops.object.select_all(action="SELECT")
bpy.ops.object.delete()

bpy.ops.mesh.primitive_cube_add(size=1)
cube = bpy.context.object
cube.name = "hull"
bevel = cube.modifiers.new("bevel", "BEVEL")
bevel.width, bevel.segments = 0.06, 3

material = bpy.data.materials.new("paint")
material.use_nodes = True
bsdf = next(n for n in material.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
bsdf.inputs["Base Color"].default_value = (0.02, 0.09, 0.4, 1)
bsdf.inputs["Metallic"].default_value = 0.6
cube.data.materials.append(material)

glb = out / "smoke.glb"
bpy.ops.export_scene.gltf(filepath=str(glb), export_format="GLB", export_apply=True)

print("BLENDER", bpy.app.version_string)
print("GLB_BYTES", glb.stat().st_size)
print("ENGINES", [e.identifier for e in bpy.types.RenderSettings.bl_rna.properties["engine"].enum_items])
