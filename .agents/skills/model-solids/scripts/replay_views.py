"""Render replay GLBs in an isolated background Blender session."""
import json
import math
from pathlib import Path
import sys
from types import SimpleNamespace

import bpy
import numpy as np
from mathutils import Matrix, Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
from render_glb import frame


def scene(path, size, angles):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = "BLENDER_EEVEE"
    sc.render.resolution_x, sc.render.resolution_y = size
    sc.render.resolution_percentage = 100
    sc.render.film_transparent = True
    sc.render.image_settings.file_format = "PNG"
    sc.render.image_settings.color_mode = "RGBA"
    sc.render.image_settings.compression = 14
    if hasattr(sc, "eevee"):
        sc.eevee.taa_render_samples = 14
    sc.view_settings.view_transform = "AgX"
    sc.view_settings.look = "AgX - Medium High Contrast"
    sc.view_settings.exposure = -0.37
    sc.world = bpy.data.worlds.new("Studio")
    sc.world.color = (0.56, 0.59, 0.64)
    bpy.ops.import_scene.gltf(filepath=path)
    bpy.context.view_layer.update()
    frame(sc, SimpleNamespace(azimuth=angles[0], elevation=angles[1], size=size, transparent=True))
    for obj in sc.objects:
        if obj.type == "LIGHT":
            obj.data.use_shadow = False
    return sc


def vertices(sc, moving=()):
    clouds = {obj: [] for obj in [None, *moving]}
    for obj in sc.objects:
        if obj.type != "MESH" or not obj.data.vertices:
            continue
        coordinates = np.empty(len(obj.data.vertices)*3, np.float32)
        obj.data.vertices.foreach_get("co", coordinates)
        matrix = obj.matrix_world
        parent = obj
        while parent and parent not in clouds:
            parent = parent.parent
        if parent:
            matrix = parent.matrix_world.inverted() @ matrix
        mat = np.asarray(matrix)[:3]
        clouds[parent].append(coordinates.reshape(-1, 3) @ mat[:, :3].T + mat[:, 3])
    if any(not clouds[obj] for obj in moving):
        raise ValueError("No geometry in moving group")
    return {obj: np.vstack(v) for obj, v in clouds.items() if v}


def pose(points, azimuth, elevation, size):
    az, el = map(math.radians, (azimuth, elevation))
    eye = Vector((math.sin(az)*math.cos(el), -math.cos(az)*math.cos(el), math.sin(el)))
    right = Vector((math.cos(az), math.sin(az), 0))
    axes = Matrix((right, eye.cross(right), eye))
    projected = points @ np.asarray(axes).T
    low, high = projected.min(0), projected.max(0)
    width = max((high-low)[:2] / size) * max(size) / 0.84
    center = axes.transposed() @ Vector((high+low)*0.5)
    return axes, center, width


def shoot(sc, camera, path):
    axes, center, width = camera
    sc.camera.data.ortho_scale = width
    sc.camera.location = center + axes[2] * width * 4
    sc.camera.rotation_euler = axes.transposed().to_euler()
    sc.render.filepath = str(path)
    bpy.ops.render.render(write_still=True)


def rigid_motion(start, end):
    # Recover the pivot from two real rigid poses. Linear interpolation of
    # translation would make the hinge detach in the middle of the shot.
    delta = end @ start.inverted()
    if np.allclose(np.asarray(delta.to_3x3()), np.eye(3), atol=1e-6):
        return lambda t: Matrix.Translation(t*delta.translation) @ start
    axis, angle = delta.to_quaternion().to_axis_angle()
    pivot = Vector(np.linalg.lstsq(np.eye(3)-np.asarray(delta.to_3x3()), delta.translation[:], rcond=1e-5)[0])
    def motion(t):
        return Matrix.Translation(pivot) @ Matrix.Rotation(t*angle, 4, axis) @ Matrix.Translation(-pivot) @ start
    if not np.allclose(np.asarray(motion(1)), np.asarray(end), atol=1e-6):
        raise ValueError("The selected group does not describe a rigid hinge")
    return motion


def render(folder, stages, final, size, angles, frames, prior, joint, reveal):
    a, e, b, f = angles
    start = (a-12 if prior else a, e)
    base = scene(stages[-1], size, angles)
    camera = pose(vertices(base)[None], *start, size)
    before = {name: base.objects[name].matrix_basis.copy() for name in joint}
    # Reveal reconstructed parts in their assembled positions. In a script a
    # parent transform can occur hundreds of lines after the first member.
    objects = {obj.name: obj for obj in base.objects if obj.type == "MESH"}
    for i, names in enumerate(reveal):
        if not names or not objects.keys() >= set(names):
            continue
        visible = set(names)
        for name, obj in objects.items():
            obj.hide_render = name not in visible
        shoot(base, camera, folder / f"stage-{i:04}.png")
    for obj in objects.values():
        obj.hide_render = False

    def orbit(sc, prefix, begin, end, count, motions):
        clouds = vertices(sc, motions)
        for i in range(count):
            def ease(t):
                t = min(1, max(0, t))
                return t*t*(3-2*t)
            u = i / max(1, count-1)
            t = ease((u-.33)/.67 if motions else u)
            for obj, motion in motions.items():
                obj.matrix_basis = motion(ease(u/.49))
            if motions:
                bpy.context.view_layer.update()
            pts = []
            for obj, xyz in clouds.items():
                if obj:
                    mat = np.asarray(obj.matrix_world)[:3]
                    xyz = xyz @ mat[:, :3].T + mat[:, 3]
                pts.append(xyz)
            az, el = (x + (y-x)*t for x, y in zip(begin, end))
            cam = pose(np.vstack(pts) if len(pts)>1 else pts[0], az, el, size)
            shoot(sc, cam, folder / f"{prefix}-{i:04}.png")

    if prior:
        orbit(base, "prior", start, (a,e), prior, {})
    sc = scene(final, size, angles) if prior else base
    motions = {sc.objects[n]: rigid_motion(mat, sc.objects[n].matrix_basis.copy()) for n,mat in before.items()}
    orbit(sc, "turn", (a,e), (b,f), frames, motions)
    for i, stage in enumerate(stages[:-1]):
        path = folder / f"stage-{i:04}.png"
        if not path.exists():
            # Real saved revisions retain their own geometry and poses.
            sc = scene(stage, size, angles)
            shoot(sc, pose(vertices(sc)[None], *start, size), path)


if __name__ == "__main__":
    if not bpy.app.background:
        raise SystemExit("Use background Blender")
    directory = Path(sys.argv[sys.argv.index("--")+1]).resolve()
    render(directory, **json.loads((directory / "scene.json").read_text()))
