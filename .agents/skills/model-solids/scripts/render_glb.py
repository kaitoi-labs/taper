"""Render a GLB in an isolated background Blender process, using Cycles."""
import argparse
from pathlib import Path
from math import sin, cos, radians, isfinite
import sys

import bpy
import numpy as np
from mathutils import Matrix, Vector


def arguments():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--azimuth", type=float, default=28, help="Degrees from front toward right")
    parser.add_argument("--elevation", type=float, default=24, help="Degrees above horizontal")
    parser.add_argument("--size", type=int, nargs=2, default=[1440, 1080], metavar=("WIDTH", "HEIGHT"))
    parser.add_argument("--samples", type=int, default=32)
    parser.add_argument("--transparent", action="store_true", help="Remove the floor and background")
    parser.add_argument("--mirror-lights", action="store_true", help="Swap the studio lights left to right at the same view")
    parser.add_argument("--reflection-cards", action="store_true", help="Add studio reflections for polished metal and clear covers")
    args = parser.parse_args(sys.argv[sys.argv.index("--") + 1:])
    if not bpy.app.background:
        parser.error("Run in a new Blender background process")
    if not args.source.is_file() or args.source.suffix.lower() != ".glb":
        parser.error("Expected an existing .glb file")
    if args.output.suffix.lower() != ".png" or args.output.exists() or args.output.is_symlink():
        parser.error("Choose an unused .png path")
    if not isfinite(args.azimuth) or not -90 <= args.elevation <= 90:
        parser.error("Use a finite azimuth and an elevation from -90 to 90")
    if not all(16 <= n <= 8192 for n in args.size) or not 1 <= args.samples <= 4096:
        parser.error("Use 16–8192 pixels per side and 1–4096 samples")
    return args


def frame(scene, args, *, mirror_lights=False, reflection_cards=False):
    az, el = map(radians, (args.azimuth, args.elevation))
    eye = Vector((sin(az) * cos(el), -cos(az) * cos(el), sin(el)))
    right = Vector((cos(az), sin(az), 0))
    up = eye.cross(right)
    axes = np.array([right, up, eye, (0, 0, 1)])
    low, high = np.full(4, np.inf), np.full(4, -np.inf)
    # Transform actual vertices so rotated parts make contact with the floor.
    for obj in scene.objects:
        if obj.type != "MESH" or obj.hide_render or not obj.data.vertices:
            continue
        points = np.empty(len(obj.data.vertices) * 3, dtype=np.float32)
        obj.data.vertices.foreach_get("co", points)
        xf = axes @ np.asarray(obj.matrix_world)[:3]
        projected = points.reshape(-1, 3) @ xf[:, :3].T + xf[:, 3]
        low = np.minimum(low, projected.min(axis=0))
        high = np.maximum(high, projected.max(axis=0))
    if not np.isfinite([low, high]).all() or max(high[:2] - low[:2]) <= 0:
        raise ValueError("No visible mesh to frame")
    x, y, z, _ = map(float, (low + high) * 0.5)
    center = x * right + y * up + z * eye
    width, height, depth, _ = map(float, high - low)
    size = max(width, height, depth)
    camera = bpy.data.cameras.new("Product")
    obj = bpy.data.objects.new(camera.name, camera)
    scene.collection.objects.link(obj)
    scene.camera = obj
    camera.type = "ORTHO"
    w, h = args.size
    camera.ortho_scale = max(width / w, height / h) * max(w, h) / 0.84
    obj.location = center + eye * size * 4
    obj.rotation_euler = Matrix((right, up, eye)).transposed().to_euler()
    camera.clip_start, camera.clip_end = max(size * 1e-4, 1e-6), size * 200
    if not args.transparent and args.elevation >= 0:
        bpy.ops.mesh.primitive_plane_add(size=200 * size, location=(center.x, center.y, low[3] - size * 1e-5))
        floor = bpy.data.materials.new("Studio floor")
        floor.diffuse_color = (0.54, 0.52, 0.49, 1)
        floor.roughness = 0.7
        bpy.context.object.data.materials.append(floor)
        if reflection_cards:
            bpy.context.object.visible_glossy = False

    def light(label, a, b, c, w, h, power, color):
        area = bpy.data.lights.new(label, "AREA")
        area.shape = "RECTANGLE"
        area.size, area.size_y = size * w, size * h
        area.energy, area.color = power * size**2, color
        box = bpy.data.objects.new(label, area)
        scene.collection.objects.link(box)
        if mirror_lights:
            a = -a
        box.location = center + size * (right * a + eye * b + up * c)
        box.rotation_euler = (center - box.location).to_track_quat("-Z", "Y").to_euler()
        return box

    light("Key", -0.8, 1.25, 1.4, 1.1, 0.88, 65, (1, 0.945, 0.86))
    light("Strip", 1.15, 0.36, 0.58, 0.24, 1.55, 26, (0.84, 0.92, 1))
    light("Rim", -0.58, -0.84, 1.45, 1.55, 0.38, 60, (1, 0.94, 0.85))
    light("Fill", -1.23, -0.1, 0.18, 0.28, 1.2, 12, (0.91, 0.96, 1))

    if reflection_cards:
        # A broad sweep and a strip below eye level break up flat reflections.
        # Leave direct diffuse lighting and the imported materials alone.
        for card in (
            light("Sweep", -0.90, 1.14, -1.22, 2.0, 1.32, 8.5, (1, 0.98, 0.95)),
            light("Edge", 0.87, 0.81, -0.84, 0.34, 1.7, 2.5, (0.93, 0.97, 1)),
        ):
            card.visible_diffuse = card.visible_transmission = card.visible_volume_scatter = False


def main():
    args = arguments()
    # Blender runs a script without adding its directory to the import path.
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from model_credit import generator

    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.samples = args.samples
    scene.cycles.use_denoising = True
    scene.cycles.transmission_bounces = 10
    scene.render.resolution_x, scene.render.resolution_y = args.size
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "PNG"
    label = generator(args.source)
    if label:
        scene.render.use_stamp = False
        scene.render.use_stamp_note = True
        scene.render.stamp_note_text = "Model generated with " + label
    scene.render.image_settings.color_mode = "RGBA" if args.transparent else "RGB"
    scene.render.film_transparent = args.transparent
    scene.view_settings.view_transform = "AgX"
    scene.view_settings.look = "AgX - Medium High Contrast"
    scene.view_settings.exposure = -0.55
    scene.view_settings.gamma = 1
    scene.world = bpy.data.worlds.new("Studio")
    scene.world.color = (0.33, 0.35, 0.38)
    bpy.ops.import_scene.gltf(filepath=str(args.source.resolve()))
    bpy.context.view_layer.update()
    frame(scene, args, mirror_lights=args.mirror_lights, reflection_cards=args.reflection_cards)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    scene.render.filepath = str(args.output.resolve())
    bpy.ops.render.render(write_still=True)


if __name__ == "__main__":
    main()
