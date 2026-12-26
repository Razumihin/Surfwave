"""Quick Workbench pictures while sculpting: blender -b --python preview.py -- out.png part mm view..."""
import sys, os, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bpy, numpy as np
from mathutils import Vector


def add_mesh(name, p, q, smooth=True):
    me = bpy.data.meshes.new(name)
    me.from_pydata(p, [], q)
    if smooth:
        me.shade_smooth()
    o = bpy.data.objects.new(name, me)
    bpy.context.collection.objects.link(o)
    return o


def shoot(path, views, size=(900, 900)):
    """views: list of (eye, target, orthographic width). Files get _0, _1..."""
    s = bpy.context.scene
    s.render.engine = "BLENDER_WORKBENCH"
    s.display.shading.light = "STUDIO"
    s.display.shading.show_cavity = True
    s.display.shading.cavity_type = "BOTH"
    s.display.shading.show_shadows = True
    s.display.shading.color_type = "MATERIAL"
    s.render.resolution_x, s.render.resolution_y = size
    cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam"))
    bpy.context.collection.objects.link(cam)
    cam.data.type = "ORTHO"
    cam.data.clip_start = 0.01
    s.camera = cam
    for i, (eye, look, w) in enumerate(views):
        cam.location = eye
        cam.rotation_euler = (Vector(look) - Vector(eye)).to_track_quat("-Z", "Y").to_euler()
        cam.data.ortho_scale = w
        s.render.filepath = path.replace(".png", f"_{i}.png")
        bpy.ops.render.render(write_still=True)
    bpy.data.objects.remove(cam)


VIEWS = {
    "body": [((0, 4, .9), (0, 0, .9), 2.0), ((4, 0.01, .9), (0, 0, .9), 2.0), ((0, -4, .9), (0, 0, .9), 2.0), ((2.5, 3, 1.2), (0, 0, .9), 2.0)],
    "head": [((0, 2, 1.68), (0, 0, 1.68), .29), ((2, 0.01, 1.68), (0, 0, 1.68), .29), ((1.2, 1.6, 1.75), (0, 0, 1.68), .29), ((1, -1.7, 1.75), (0, 0, 1.68), .29)],
    "hand": [((1.2, 0.1, 3), (.72, 0, 1.06), .3), ((.2, 0, -1), (.72, 0, 1.06), .3), ((.8, 2, 1.4), (.72, 0, 1.06), .3), ((3, 1, 1.2), (.72, 0, 1.06), .3)],
    "foot": [((.1, .06, 2), (.105, .06, .05), .32), ((-2, .05, .3), (.105, .06, .1), .32), ((2, .8, .9), (.105, .06, .1), .32), ((.1, 2, .6), (.105, .06, .1), .32)],
}

if __name__ == "__main__":
    import anatomy, sdf
    out, part, mm = sys.argv[sys.argv.index("--") + 1:][:3]
    bpy.ops.wm.read_factory_settings(use_empty=True)
    c = {"body": anatomy.body, "head": anatomy.body, "hand": anatomy.arm, "foot": anatomy.leg}[part]()
    box = {"body": ((0, -.3, -.01), (.9, .3, 1.83)), "head": ((0, -.2, 1.52), (.12, .2, 1.83)), "hand": ((.55, -.12, .9), (.9, .15, 1.2)), "foot": ((0, -.12, -.01), (.2, .22, .3))}[part]
    t = time.time()
    p, q = sdf.mesh(c.eval, *box, float(mm) / 1000)
    print("mesh", len(p), time.time() - t)
    if part in ("hand", "foot"):
        keep = p[:, 0] > 0
        q = q[keep[q].all(1)]
    o = add_mesh("m", p, q)
    m = bpy.data.materials.new("m"); m.diffuse_color = (.75, .52, .42, 1); o.data.materials.append(m)
    if part == "head":
        for s in (-1, 1):
            bpy.ops.mesh.primitive_uv_sphere_add(radius=anatomy.EYE_R, location=anatomy.EYE * [s, 1, 1], segments=48, ring_count=24)
            bpy.ops.object.shade_smooth()
    shoot(out, VIEWS[part])
