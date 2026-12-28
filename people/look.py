"""Pictures of a finished surfer in outdoor light.

    blender -b man.blend --python look.py -- out.png warm|cold head|body|hands|legs|back|<action>[:phase,phase...] ...
"""
import math
import sys
import bpy
from mathutils import Vector

VIEWS = {"head": [((.55, 1.0, 1.72), (0, 0.02, 1.66), .42), ((0, 1.1, 1.68), (0, 0.02, 1.66), .42), ((1.1, .12, 1.70), (0, 0, 1.66), .42), ((-.7, -1, 1.9), (0, 0, 1.66), .42)],
         "body": [((0, 4, 1.1), (0, 0, .92), 2.0), ((-2.8, 2.8, 1.3), (0, 0, .92), 2.0), ((0, -4, 1.1), (0, 0, .92), 2.0)],
         "hands": [((.9, 1.0, 1.7), (.70, 0, 1.08), .30), ((.2, .3, .2), (.70, 0, 1.08), .30)],
         "legs": [((.8, 1.2, .7), (0.05, 0.02, .28), .75), ((.8, -1.2, .7), (0.05, 0.02, .28), .75)]}


def setup(size):
    s = bpy.context.scene
    try:
        s.render.engine = "BLENDER_EEVEE_NEXT"
    except TypeError:                   # its name before 4.2 and since 5.0
        s.render.engine = "BLENDER_EEVEE"
    s.eevee.taa_render_samples = 24
    s.render.resolution_x, s.render.resolution_y = size
    s.view_settings.view_transform = "AgX"
    w = bpy.data.worlds.new("sky")
    w.use_nodes = True
    w.node_tree.nodes["Background"].inputs[0].default_value = (.42, .60, .80, 1)
    w.node_tree.nodes["Background"].inputs[1].default_value = .9
    s.world = w
    sun = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN"))
    sun.data.energy, sun.data.angle = 3.6, .01
    sun.rotation_euler = (math.radians(42), math.radians(12), math.radians(145))
    s.collection.objects.link(sun)
    cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam"))
    s.collection.objects.link(cam)
    cam.data.type = "ORTHO"
    s.camera = cam
    return s, cam


def shot(s, cam, eye, look, w, path):
    cam.location = eye
    cam.rotation_euler = (Vector(look) - Vector(eye)).to_track_quat("-Z", "Y").to_euler()
    cam.data.ortho_scale = w
    s.render.filepath = path
    bpy.ops.render.render(write_still=True)


out, wear, *what = sys.argv[sys.argv.index("--") + 1:]
s, cam = setup((640, 640))
rig = bpy.data.objects.get("Surfer")
b = bpy.data.objects.get("Board (not exported)")
for o in bpy.data.objects:
    o.hide_render = o.name.endswith("_warm" if wear == "cold" else "_cold")
head = rig.data.bones["eye.R"].head_local.z
VIEWS["head"] = [(tuple(Vector(e) + Vector((0, 0, head - 1.69))), tuple(Vector(l) + Vector((0, 0, head - 1.67))), w) for e, l, w in VIEWS["head"]]
n = 0
for w in what:
    name, _, at = w.partition(":")
    if name in VIEWS:
        if b:
            b.hide_render = True
        if rig:
            rig.data.pose_position = "REST"
        jobs = VIEWS[name]
    else:
        b.hide_render = False
        rig.data.pose_position = "POSE"
        a = bpy.data.actions[name]
        rig.animation_data.action = a
        if hasattr(a, "slots"):         # since 4.4
            rig.animation_data.action_slot = a.slots[0]
        lie = name in ("paddle", "glide", "duck_dive", "sit_down", "sit")
        jobs = []
        for p in (at.split(",") if at else ["0", "0.5", "1"]):
            f = float(p) * a.frame_end
            c = (0, -.1, .25 if lie else .72)
            jobs += [(f, (2.6, 2.2, 1.5), c, 1.9), (f, (-2.6, 1.6, 1.0), c, 1.9)]
    for j in jobs:
        if len(j) == 4:
            s.frame_set(int(j[0]), subframe=j[0] % 1)
            j = j[1:]
        shot(s, cam, *j, f"{out[:-4]}_{n:02}.png")
        n += 1
