"""Skeleton, skin weights and control handles.

Bones that move the skin (all exported): pelvis, spine, chest, neck, head, eye, clavicle, upper_arm, forearm, hand,
five fingers of three joints, thigh, shin, foot, toe. Helpers, also exported but worked out rather than keyed:
`*_half` turn half as far as the joint they sit in, so elbows, knees, hips and shoulders keep their volume;
`forearm_twist` carries the turn of the hand along the forearm.

Handles for animating (not exported): `ctrl_hand`, `ctrl_foot` (IK), `ctrl_elbow`, `ctrl_knee` (which way they bend).
.L is the surfer's left (x < 0). The origin is the middle of the board, +y the nose.
"""
import math
import os
import bpy
import numpy as np
from mathutils import Matrix, Quaternion, Vector
from mathutils.bvhtree import BVHTree
import anatomy as an
import paint
import sdf
from sdf import V

HALVES = {"shoulder_half": ("clavicle", "upper_arm"), "elbow_half": ("upper_arm", "forearm"),
          "hip_half": ("pelvis", "thigh"), "knee_half": ("thigh", "shin")}
ELBOW = an.ELBOW + V(0, -0.006, 0)     # a hint of bend tells the IK which way elbows go


def layout():
    """name -> (head, tail, parent, deform), right side and middle only."""
    b = {}
    b["pelvis"] = (an.PELVIS, an.SPINE, None)
    b["spine"] = (an.SPINE, an.CHEST, "pelvis")
    b["chest"] = (an.CHEST, an.NECK, "spine")
    b["neck"] = (an.NECK, an.HEAD, "chest")
    b["head"] = (an.HEAD, an.HEAD + V(0, 0, 0.2), "neck")
    b["eye"] = (an.EYE, an.EYE + V(0, 0.03, 0), "head")
    b["clavicle"] = (an.CLAVICLE, an.SHOULDER, "chest")
    b["upper_arm"] = (an.SHOULDER, ELBOW, "clavicle")
    b["forearm"] = (ELBOW, an.WRIST, "upper_arm")
    b["forearm_twist"] = (ELBOW, an.WRIST, "forearm")
    b["hand"] = (an.WRIST, an.WRIST + an.D * 0.09, "forearm")
    for n in an.FINGERS:
        pts = an.finger(n)[0]
        for i in range(3):
            b[f"{n}{i + 1}"] = (pts[i], pts[i + 1], "hand" if i == 0 else f"{n}{i}")
    t = an.thumb()[0]
    for i in range(3):
        b[f"thumb{i + 1}"] = (t[i], t[i + 1], "hand" if i == 0 else f"thumb{i}")
    b["thigh"] = (an.HIP, an.KNEE, "pelvis")
    b["shin"] = (an.KNEE, an.ANKLE, "thigh")
    ball = V(0.112, 0.118, 0.018)
    b["foot"] = (an.ANKLE, ball, "shin")
    b["toe"] = (ball, ball + V(0.003, 0.06, -0.004), "foot")
    for h, (a, c) in HALVES.items():
        b[h] = (b[c][0], b[c][1], a)
    return b


MIDDLE = ("pelvis", "spine", "chest", "neck", "head")


def build_armature():
    arm = bpy.data.armatures.new("Surfer")
    o = bpy.data.objects.new("Surfer", arm)
    bpy.context.collection.objects.link(o)
    bpy.context.view_layer.objects.active = o
    bpy.ops.object.select_all(action="DESELECT")
    o.select_set(True)
    bpy.ops.object.mode_set(mode="EDIT")
    eb = arm.edit_bones
    lay = layout()

    def make(name, head, tail, parent, flip, deform=True, up=None):
        k = V(-1, 1, 1) if flip else V(1, 1, 1)
        b = eb.new(name)
        b.head, b.tail = Vector(head * k), Vector(tail * k)
        b.align_roll(Vector(up if up is not None else (0, 1, 0) if abs(b.vector.normalized().y) < 0.8 else (0, 0, 1)))
        b.use_deform = deform
        if parent:
            b.parent = eb[parent]
        return b
    for name, (h, t, p) in lay.items():
        if name in MIDDLE:
            make(name, h, t, p, False)
    for s, flip in ((".L", True), (".R", False)):
        for name, (h, t, p) in lay.items():
            if name not in MIDDLE:
                make(name + s, h, t, p if p in MIDDLE else p + s, flip)
        make("ctrl_hand" + s, lay["hand"][0], lay["hand"][1], None, flip, False)
        make("ctrl_foot" + s, lay["foot"][0], lay["foot"][1], None, flip, False)
        make("ctrl_elbow" + s, ELBOW + V(0, -0.45, 0), ELBOW + V(0, -0.52, 0), None, flip, False)
        make("ctrl_knee" + s, an.KNEE + V(0, 0.45, 0), an.KNEE + V(0, 0.52, 0), None, flip, False)
    bpy.ops.object.mode_set(mode="POSE")
    pb = o.pose.bones
    for b in pb:
        b.rotation_mode = "QUATERNION"
    ctrl, helper = arm.collections.new("Handles"), arm.collections.new("Helpers")
    body = arm.collections.new("Body")
    for b in arm.bones:
        (ctrl if b.name.startswith("ctrl") else helper if "half" in b.name or "twist" in b.name else body).assign(b)
    helper.is_visible = False
    for s in (".L", ".R"):
        for end, goal, pole in (("forearm", "ctrl_hand", "ctrl_elbow"), ("shin", "ctrl_foot", "ctrl_knee")):
            c = pb[end + s].constraints.new("IK")
            c.target, c.subtarget, c.pole_target, c.pole_subtarget = o, goal + s, o, pole + s
            c.chain_count, c.iterations = 2, 200
            c.use_stretch = False
        for bone, goal in (("hand", "ctrl_hand"), ("foot", "ctrl_foot")):
            c = pb[bone + s].constraints.new("COPY_ROTATION")
            c.target, c.subtarget = o, goal + s
        for h, (a, b_) in HALVES.items():
            c = pb[h + s].constraints.new("COPY_ROTATION")
            c.target, c.subtarget, c.influence = o, b_ + s, 0.5
        c = pb["forearm_twist" + s].constraints.new("COPY_ROTATION")
        c.target, c.subtarget = o, "hand" + s
        c.use_x = c.use_z = False
        c.target_space = c.owner_space = "LOCAL_WITH_PARENT"
        for n, col in (("ctrl_hand", "THEME01"), ("ctrl_foot", "THEME01"), ("ctrl_elbow", "THEME09"), ("ctrl_knee", "THEME09")):
            pb[n + s].color.palette = col
    bpy.ops.object.mode_set(mode="OBJECT")
    set_poles(o)
    arm.display_type = "OCTAHEDRAL"
    o.show_in_front = True
    return o


def set_poles(o):
    """Bend each limb a little and turn the pole angle until it bends exactly toward its handle."""
    pb = o.pose.bones
    for s in (".L", ".R"):
        for up, low, goal, pole, pull in (("upper_arm", "forearm", "ctrl_hand", "ctrl_elbow", 0.16), ("thigh", "shin", "ctrl_foot", "ctrl_knee", 0.22)):
            c = next(k for k in pb[low + s].constraints if k.type == "IK")
            rest = o.data.bones[goal + s].matrix_local
            toward = (o.data.bones[up + s].head_local - rest.to_translation()).normalized()
            pb[goal + s].location = rest.to_3x3().inverted() @ (toward * pull)

            def error(angle):
                c.pole_angle = angle
                bpy.context.view_layer.update()
                A, B, C = pb[up + s].head, pb[low + s].head, pb[low + s].tail
                ax = (C - A).normalized()
                flat = lambda v: v - ax * v.dot(ax)
                a, b = flat(B - A), flat(pb[pole + s].head - A)
                return math.atan2(a.cross(b).dot(ax), a.dot(b))
            e = error(0.0)
            best = min((e, -e), key=lambda t: abs(error(t)))
            assert abs(error(best)) < 0.02, (low + s, error(best))
            pb[goal + s].location = (0, 0, 0)


# --- weights ----------------------------------------------------------------------------------------

def heat(full, rig):
    """Blender's bone heat on the coarse closed body, only with the main bones."""
    off = [b for b in rig.data.bones if b.use_deform and any(k in b.name for k in ("half", "twist", "index", "middle", "ring", "little", "thumb", "eye", "toe"))]
    for b in off:
        b.use_deform = False
    bpy.ops.object.select_all(action="DESELECT")
    full.hide_set(False)
    full.select_set(True)
    rig.select_set(True)
    bpy.context.view_layer.objects.active = rig
    bpy.ops.object.parent_set(type="ARMATURE_AUTO")
    for b in off:
        b.use_deform = True
    names = [g.name for g in full.vertex_groups]
    w = np.zeros((len(full.data.vertices), len(names)))
    for v in full.data.vertices:
        for g in v.groups:
            w[v.index, g.group] = g.weight
    missing = (w.sum(1) < 1e-4).sum()
    print("bone heat left", missing, "vertices without weight")
    w /= np.maximum(w.sum(1), 1e-6)[:, None]
    return names, w


def neighbours(o):
    e = np.empty(len(o.data.edges) * 2, int)
    o.data.edges.foreach_get("vertices", e)
    return e.reshape(-1, 2)


def smooth(w, edges, rounds, amount=0.5, mask=None):
    n = len(w)
    deg = np.bincount(edges.ravel(), minlength=n)[:, None]
    for _ in range(rounds):
        s = np.zeros_like(w)
        np.add.at(s, edges[:, 0], w[edges[:, 1]])
        np.add.at(s, edges[:, 1], w[edges[:, 0]])
        k = amount if mask is None else amount * mask[:, None]
        w = w * (1 - k) + s / np.maximum(deg, 1) * k
    return w


def carry(o, full, w):
    """Weights of the nearest point of the coarse body."""
    me = full.data
    tree = BVHTree.FromPolygons([v.co for v in me.vertices], [p.vertices[:] for p in me.polygons])
    out = np.zeros((len(o.data.vertices), w.shape[1]))
    for v in o.data.vertices:
        at, _, f, _ = tree.find_nearest(v.co)
        idx = list(me.polygons[f].vertices)
        d = np.array([1 / ((me.vertices[i].co - at).length + 1e-4) for i in idx])
        out[v.index] = (w[idx] * d[:, None]).sum(0) / d.sum()
    return out


def share_joints(p, names, w):
    """Hand the overlap of two bones to the half-turning bone between them, add twist, fingers and toes."""
    col = {n: i for i, n in enumerate(names)}
    all_names = list(names)
    extra = []

    def add(name, v):
        all_names.append(name)
        extra.append(v)
    q = p * [1, 1, 1]
    for s in (".L", ".R"):
        side = -1 if s == ".L" else 1
        m = q * [side, 1, 1]
        # fingers, by the nearest one
        a = (m - an.WRIST) @ an.D
        on_hand = (m[:, 0] > 0.5) & (a > 0.0)
        hand = w[:, col["hand" + s]]
        best, owner = np.full(len(p), 9.0), np.full(len(p), -1)
        lines = {**{n: an.finger(n)[0] for n in an.FINGERS}, "thumb": an.thumb()[0]}
        for k, (n, pts) in enumerate(lines.items()):
            d = sdf.chain([np.array(x) for x in pts], [0.0] * 4)[0](m)
            if n == "thumb":
                d = d - 0.002
            owner = np.where(d < best, k, owner)
            best = np.minimum(d, best)
        taken = np.zeros(len(p))
        for k, (n, pts) in enumerate(lines.items()):
            mine = on_hand & (owner == k)
            seg = [np.array(x) for x in pts]
            # how far past each joint a point lies
            past = []
            for i in range(3):
                d = seg[i + 1] - seg[i]
                before = seg[i] - (seg[i - 1] if i else an.WRIST)
                t = d / np.linalg.norm(d) + before / np.linalg.norm(before)
                t /= np.linalg.norm(t)
                r = (0.010, 0.0055, 0.0045)[i] * (1.5 if n == "thumb" and i == 0 else 1)
                past.append(paint.step(-r, r, (m - seg[i]) @ t))
            f1, f2, f3 = (x * mine for x in past)
            add(n + "1" + s, hand * f1 * (1 - f2))
            add(n + "2" + s, hand * f2 * (1 - f3))
            add(n + "3" + s, hand * f3)
            taken += f1 * (1 - f2) + f2 * (1 - f3) + f3
        w[:, col["hand" + s]] = hand * np.clip(1 - taken, 0, 1)
        foot = w[:, col["foot" + s]]
        toe = paint.step(0.104, 0.132, m[:, 1] + 0.12 * (0.112 - m[:, 0]) * -1.0) * (m[:, 2] < 0.05)
        add("toe" + s, foot * toe)
        w[:, col["foot" + s]] = foot * (1 - toe)
        # twist grows from elbow to wrist
        fore = w[:, col["forearm" + s]]
        t = np.clip(((m - an.ELBOW) @ an.D) / an.FORE, 0, 1)
        add("forearm_twist" + s, fore * t)
        w[:, col["forearm" + s]] = fore * (1 - t)
        for h, (x, y) in HALVES.items():
            x = x if x in MIDDLE else x + s
            wx, wy = w[:, col[x]].copy(), w[:, col[y + s]].copy()
            both = wx + wy
            t = wy / np.maximum(both, 1e-6)
            add(h + s, both * (1 - np.abs(2 * t - 1)))
            w[:, col[x]] = both * np.maximum(1 - 2 * t, 0)
            w[:, col[y + s]] = both * np.maximum(2 * t - 1, 0)
    return all_names, np.concatenate([w, np.stack(extra, 1)], 1)


def assign(o, rig, names, w):
    # the four strongest, as the game's vertices carry four
    order = np.argsort(-w, 1)[:, :4]
    o.vertex_groups.clear()
    groups = [o.vertex_groups.new(name=n) for n in names]
    top = np.take_along_axis(w, order, 1)
    top = np.where(top < 0.004, 0, top)
    top /= np.maximum(top.sum(1), 1e-9)[:, None]
    for i in range(len(w)):
        for k in range(top.shape[1]):
            if top[i, k] > 0:
                groups[order[i, k]].add([i], float(top[i, k]), "REPLACE")
    o.modifiers.clear()
    m = o.modifiers.new("Armature", "ARMATURE")
    m.object = rig
    o.parent = rig


def points(o):
    a = np.empty(len(o.data.vertices) * 3)
    o.data.vertices.foreach_get("co", a)
    return a.reshape(-1, 3)


def stage(cache, here, say):
    bpy.ops.wm.open_mainfile(filepath=os.path.join(cache, "mesh.blend"))
    rig = build_armature()
    full = bpy.data.objects["FullBody"]
    names, w = heat(full, rig)
    p = points(full)
    edges = neighbours(full)
    # wider, softer folds at hips and shoulders
    m = np.stack([np.abs(p[:, 0]), p[:, 1], p[:, 2]], 1)
    big = np.exp(-(np.linalg.norm(m - an.SHOULDER, axis=1) / 0.10) ** 2) + np.exp(-(np.linalg.norm(m - an.HIP, axis=1) / 0.13) ** 2)
    w = smooth(w, edges, 14, 0.6, np.clip(big, 0, 1))
    w = smooth(w, edges, 3, 0.5)
    say("bone heat")
    for name in ("Skin", "Cloth"):
        o = bpy.data.objects[name]
        k = carry(o, full, w)
        if name == "Cloth":
            k = smooth(k, neighbours(o), 8, 0.5)
        n2, k = share_joints(points(o), names, k)
        assign(o, rig, n2, k)
    for name, bone in (("Hair", "head"), ("Eyes", None), ("Cuff", "shin.R")):
        o = bpy.data.objects[name]
        n = len(o.data.vertices)
        if bone:
            assign(o, rig, [bone], np.ones((n, 1)))
        else:
            left = (points(o)[:, 0] < 0).astype(float)
            assign(o, rig, ["eye.L", "eye.R"], np.stack([left, 1 - left], 1))
    bpy.data.objects.remove(full)
    say("weights")
    board_prop()
    import actions
    actions.build(rig)
    say("actions", [a.name for a in bpy.data.actions])
    s = bpy.context.scene
    s.render.fps = actions.FPS
    bpy.ops.object.select_all(action="DESELECT")
    bpy.context.view_layer.objects.active = rig
    bpy.ops.outliner.orphans_purge(do_recursive=True)
    bpy.context.preferences.filepaths.save_version = 0
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(here, "surfer.blend"), compress=True)
    say("surfer.blend saved")


def board_prop():
    """The board, only to animate against: same outline and deck height as in rider.rs."""
    v, q = [], []
    N, M = 40, 12
    for i in range(N + 1):
        t = i / N
        nose = max(1 - max((t - .47) / .53, 0) ** 2.35, 0) ** .8
        tail = .4 + .6 * (1 - (1 - min(t / .47, 1)) ** 2)
        half = max(.245 * nose * tail * math.sqrt(min(t / .012, 1)), .004)
        rock = .125 * max((t - .42) / .58, 0) ** 2.6 + .045 * max((.42 - t) / .42, 0) ** 2.2
        for k in range(M):
            a = 2 * math.pi * k / M
            v.append((half * math.copysign(abs(math.cos(a)) ** .6, math.cos(a)), (t - .5) * 1.85, rock + .030 * math.sin(a) + .030 - .025))
    for i in range(N):
        for k in range(M):
            a, b = i * M + k, i * M + (k + 1) % M
            q.append((a, a + M, b + M, b))
    me = bpy.data.meshes.new("Board (not exported)")
    me.from_pydata(v, [], q)
    me.shade_smooth()
    o = bpy.data.objects.new("Board (not exported)", me)
    bpy.context.collection.objects.link(o)
    m = bpy.data.materials.new("Board (not exported)")
    m.diffuse_color = (.8, .78, .7, 1)
    me.materials.append(m)
