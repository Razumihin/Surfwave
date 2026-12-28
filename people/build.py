"""Builds one surfer: body, skin, hair, clothes for warm and cold water, rig, actions, .blend and .glb.

    SURFER=man /Applications/Blender.app/Contents/MacOS/Blender -b --factory-startup --python people/build.py

`build.sh` makes both. After `--`: `rig` starts from the rig, using the meshes of an earlier run (kept in
$SURFER_CACHE or the system's temporary folder); `noexport` stops before the .glb.
"""
import os
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import bpy
import numpy as np
from mathutils import Vector
import anatomy as an
import outfits
import looks
import muscle
import rig
import shop

CACHE = os.environ.get("SURFER_CACHE", os.path.join(tempfile.gettempdir(), "surfwave_people"))
T0 = time.time()
np.seterr(all="ignore")          # numpy on Apple chips reports overflows in products that have none; `stage_rig` checks


def say(*a):
    print(f"[{an.WHO} {time.time() - T0:4.0f} s]", *a, flush=True)


def cuff(name, body):
    """The leash's padded strap round the right ankle, over skin or boot, with the swivel its cord ties to behind."""
    c = an.ANKLE + an.V(0, -0.004, 0.050)
    skin = shop.tree(body)

    def ring(z):
        out = []
        for k in range(40):
            a = k / 40 * 2 * np.pi
            d = an.V(np.cos(a), np.sin(a), 0)
            at = c + an.V(0, 0, z)
            hit = skin.ray_cast(Vector(at + d * 0.12), Vector(-d), 0.12)
            out.append(d * (0.12 - hit[3] if hit[0] else 0.045))
        out = np.array(out)
        return sum(np.roll(out, i, 0) for i in (-2, -1, 0, 1, 2)) / 5
    prof = [(0.0005, -0.023), (0.0050, -0.024), (0.0068, -0.017), (0.0068, 0.017), (0.0050, 0.024), (0.0005, 0.023)]
    rings = [ring(z) for _, z in prof]
    v, q = [], []
    for k in range(40):
        for (o, z), r in zip(prof, rings):
            v.append(c + r[k] + an.unit(r[k]) * (o + 0.0015) + an.V(0, 0, z))
    m = len(prof)
    q = [(k * m + j, (k + 1) % 40 * m + j, (k + 1) % 40 * m + j + 1, k * m + j + 1) for k in range(40) for j in range(m - 1)]
    base = len(v)
    hub = c + ring(0)[30] + an.V(0, -0.010, 0)
    v += [hub + an.V(x, y, z) for x in (-0.007, 0.007) for y in (-0.009, 0.006) for z in (-0.008, 0.008)]
    q += [tuple(base + i for i in f) for f in ((0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3))]
    names = ["shin.R"]
    o = shop.mesh(name, np.array(v), [(list(f), [0] * 4) for f in q], np.zeros((1, 2)), names, np.ones((len(v), 1)))
    shop.activate(o)
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.mesh.normals_make_consistent(inside=False)
    bpy.ops.object.mode_set(mode="OBJECT")
    if hasattr(o.data, "set_sharp_from_angle"):
        o.data.set_sharp_from_angle(angle=0.7)
    else:                               # Blender 4.0
        o.data.use_auto_smooth, o.data.auto_smooth_angle = True, 0.7
    return o


def stage_mesh():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    H = an.H
    faces = [f for g in ("body", "helper-tights") for f in H.groups[g]]
    e = np.unique(np.sort(np.array([(f[0][i], f[0][i - 1]) for f in faces for i in range(4)]), 1), axis=0)
    names, w = rig.body_weights(lambda w, rounds, where: shop.spread(w, e, rounds, 0.6, where))
    say("weights")
    body = shop.mesh("Skin", H.v, H.groups["body"], H.uv, names, w)
    shop.finer(body)
    muscle.shape(body)
    shop.copy(body, "Collider").hide_render = True
    tights = shop.mesh("Tights", H.v, H.groups["helper-tights"], H.uv, names, w)
    tights.hide_render = True
    skin = shop.tree(bpy.data.objects["Collider"])
    head = H.v[H.points("body")]
    say("body", len(body.data.vertices))
    warm = outfits.warm(tights, skin)
    say("warm clothes", len(warm.data.polygons))
    cold = outfits.cold(H, tights, names, w, skin, head)
    say("cold clothes", len(cold.data.polygons))
    for o in (warm, cold):
        shop.pack(o)
    warm.data.materials.append(outfits.paint_warm(warm))
    say("warm painted")
    cold.data.materials.append(outfits.paint_cold(cold))
    say("cold painted")
    body.data.materials.append(looks.skin_material(body))
    say("skin painted")
    strap = shop.material("Cuff", (0.02, 0.035, 0.045), rough=0.55)
    for n, on in (("Cuff_warm", body), ("Cuff_cold", cold)):
        cuff(n, on).data.materials.append(strap)
    # only what shows
    shop.copy(body, "Skin_cold")
    body.name = body.data.name = "Skin_warm"
    shop.keep(body, outfits.shown_warm)
    shop.keep(bpy.data.objects["Skin_cold"], outfits.shown_cold)
    looks.head_things(names)
    for n in ("Tights", "Collider"):
        bpy.data.objects.remove(bpy.data.objects[n])
    os.makedirs(CACHE, exist_ok=True)
    bpy.context.preferences.filepaths.save_version = 0
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(CACHE, an.WHO + "_mesh.blend"))
    say("meshes done")


def stage_rig():
    bpy.ops.wm.open_mainfile(filepath=os.path.join(CACHE, an.WHO + "_mesh.blend"))
    arm = rig.build_armature()
    for o in [o for o in bpy.data.objects if o.type == "MESH"]:
        assert np.isfinite(shop.coords(o)).all(), o.name
        names = [g.name for g in o.vertex_groups]
        w = np.zeros((len(o.data.vertices), len(names)))
        for v in o.data.vertices:
            for g in v.groups:
                w[v.index, g.group] = g.weight
        if o.name == "Clothes_warm":
            w = shop.spread(w, shop.edges(o), 2)          # cloth hangs together more than skin does
        rig.assign(o, arm, names, w)
    say("skinned")
    rig.board_prop()
    import actions
    actions.build(arm)
    say("actions")
    bpy.context.scene.render.fps = actions.FPS
    shop.activate(arm)
    bpy.ops.outliner.orphans_purge(do_recursive=True)
    bpy.context.preferences.filepaths.save_version = 0
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(HERE, an.WHO + ".blend"), compress=True)
    say("saved")


if __name__ == "__main__":
    args = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    if "rig" not in args:
        stage_mesh()
    stage_rig()
    if "noexport" not in args:
        import export
        export.run(HERE, an.WHO, say)
    say("done")
