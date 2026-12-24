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


def thin_panes(sc):
    """Approximate clear glass in Eevee, keeping mapped tint, relief and roughness."""
    panes = set()
    for material in bpy.data.materials:
        tree = material.node_tree
        if not tree:
            continue
        output = next((n for n in tree.nodes if n.type == "OUTPUT_MATERIAL" and n.is_active_output), None)
        if not output or not output.inputs["Surface"].links or output.inputs["Volume"].is_linked:
            continue
        shader = output.inputs["Surface"].links[0].from_node
        if shader.type != "BSDF_PRINCIPLED":
            continue
        inputs = shader.inputs
        transmission = inputs.get("Transmission Weight")
        # Preserve ordinary alpha, partial transmission, frosted and volume materials.
        if (not transmission or transmission.is_linked or transmission.default_value < .9
                or inputs["Metallic"].default_value > .05 or inputs["Alpha"].is_linked
                or inputs["Alpha"].default_value < .999 or (not inputs["Roughness"].is_linked
                and inputs["Roughness"].default_value > .2)):
            continue

        def copy(src, dst):
            if src.is_linked:
                tree.links.new(src.links[0].from_socket, dst)
            else:
                dst.default_value = src.default_value

        node, link = tree.nodes.new, tree.links.new
        clear = node("ShaderNodeBsdfTransparent")
        gloss = node("ShaderNodeBsdfAnisotropic")
        fresnel = node("ShaderNodeFresnel")
        mix = node("ShaderNodeMixShader")
        tint = node("ShaderNodeGamma")
        tint.inputs["Gamma"].default_value = .5
        copy(inputs["Base Color"], tint.inputs["Color"])
        link(tint.outputs[0], clear.inputs["Color"])
        copy(inputs["IOR"], fresnel.inputs["IOR"])
        copy(inputs["Roughness"], gloss.inputs["Roughness"])
        if inputs["Normal"].is_linked:
            for target in (fresnel, gloss):
                copy(inputs["Normal"], target.inputs["Normal"])
        link(fresnel.outputs[0], mix.inputs[0])
        link(clear.outputs[0], mix.inputs[1])
        link(gloss.outputs[0], mix.inputs[2])
        link(mix.outputs[0], output.inputs["Surface"])
        if hasattr(material, "surface_render_method"):
            material.surface_render_method = "BLENDED"
        else:
            material.blend_method = "BLEND"
        material.use_backface_culling = True
        panes.add(material)
    for obj in sc.objects:
        if obj.type == "MESH" and obj.data.materials and all(m in panes for m in obj.data.materials):
            obj.visible_shadow = False


def scene(path, size, angles, thin_glass=False, studio=False):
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
    if thin_glass:
        thin_panes(sc)
    if studio:
        sc.view_settings.view_transform = "Khronos PBR Neutral"
        sc.view_settings.look = "None"
        sc.world.color = (.32, .33, .35)
    for obj in sc.objects:
        if obj.type == "LIGHT":
            obj.data.use_shadow = studio and obj.name.startswith(("Key", "Rim"))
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


def render(folder, stages, final, size, angles, frames, prior, joint, reveal, thin_glass=False,
           studio=False, construction=None, wanted=None):
    a, e, b, f = angles
    start = (a-12 if prior else a, e)
    base = scene(construction or stages[-1], size, angles, thin_glass, studio)
    camera = pose(vertices(base)[None], *start, size)
    # Reveal reconstructed parts in their assembled positions. In a script a
    # parent transform can occur hundreds of lines after the first member.
    objects = {obj.name: obj for obj in base.objects if obj.type == "MESH"}
    for i, names in enumerate(reveal):
        if (folder / f"stage-{i:04}.png").exists() or not names or not objects.keys() >= set(names):
            continue
        visible = set(names)
        for name, obj in objects.items():
            obj.hide_render = name not in visible
        shoot(base, camera, folder / f"stage-{i:04}.png")
    for obj in objects.values():
        obj.hide_render = False

    # A finished model may have print knockouts in the surface. Show the intact
    # assembly until all labels are present, then switch to its finished look.
    if construction and construction != stages[-1]:
        base = scene(stages[-1], size, angles, thin_glass, studio)
    before = {name: base.objects[name].matrix_basis.copy() for name in joint}

    def orbit(sc, prefix, begin, end, count, motions):
        clouds = vertices(sc, motions)
        for i in range(count):
            path = folder / f"{prefix}-{i:04}.png"
            if (wanted is not None and path.name not in wanted) or path.exists():
                continue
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
            shoot(sc, cam, path)

    if prior:
        orbit(base, "prior", start, (a,e), prior, {})
    sc = scene(final, size, angles, thin_glass, studio) if prior else base
    motions = {sc.objects[n]: rigid_motion(mat, sc.objects[n].matrix_basis.copy()) for n,mat in before.items()}
    orbit(sc, "turn", (a,e), (b,f), frames, motions)
    for i, stage in enumerate(stages[:-1]):
        path = folder / f"stage-{i:04}.png"
        if not path.exists():
            # Real saved revisions retain their own geometry and poses.
            sc = scene(stage, size, angles, thin_glass, studio)
            shoot(sc, pose(vertices(sc)[None], *start, size), path)


if __name__ == "__main__":
    if not bpy.app.background:
        raise SystemExit("Use background Blender")
    directory = Path(sys.argv[sys.argv.index("--")+1]).resolve()
    render(directory, **json.loads((directory / "scene.json").read_text()))
