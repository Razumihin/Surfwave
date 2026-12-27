"""Skeleton, skin weights and control handles.

Bones that move the skin (all exported): pelvis, spine, chest, neck, head, eye, clavicle, upper_arm, forearm, hand,
five fingers of three joints, thigh, shin, foot, toe. Helpers, also exported but worked out rather than keyed:
`*_half` turn half as far as the joint they sit in, so elbows, knees, hips, shoulders and wrists keep their volume;
`forearm_twist` carries the turn of the hand along the forearm.

Handles for animating (not exported): `ctrl_hand`, `ctrl_foot` (IK), `ctrl_elbow`, `ctrl_knee` (which way they bend).
.L is the surfer's left (x < 0). The origin is the middle of the board, +y the nose.
"""
import math
import bpy
import numpy as np
from mathutils import Matrix, Quaternion, Vector
import anatomy as an
from anatomy import V

HALVES = {"shoulder_half": ("clavicle", "upper_arm"), "elbow_half": ("upper_arm", "forearm"),
          "hip_half": ("pelvis", "thigh"), "knee_half": ("thigh", "shin"),
          "wrist_half": ("forearm_twist", "hand")}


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
    b["upper_arm"] = (an.SHOULDER, an.ELBOW, "clavicle")
    b["forearm"] = (an.ELBOW, an.WRIST, "upper_arm")
    b["forearm_twist"] = (an.ELBOW, an.WRIST, "forearm")
    b["hand"] = (an.WRIST, an.WRIST + an.D * 0.09, "forearm")
    for n, pts in an.JOINTS.items():
        for i in range(3):
            b[f"{n}{i + 1}"] = (pts[i], pts[i + 1], "hand" if i == 0 else f"{n}{i}")
    b["thigh"] = (an.HIP, an.KNEE, "pelvis")
    b["shin"] = (an.KNEE, an.ANKLE, "thigh")
    b["foot"] = (an.ANKLE, an.BALL, "shin")
    b["toe"] = (an.BALL, an.BALL + an.FOOT * 0.06, "foot")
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
        make("ctrl_elbow" + s, an.ELBOW + V(0, -0.45, 0), an.ELBOW + V(0, -0.52, 0), None, flip, False)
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
        c.target_space = c.owner_space = "LOCAL"
        c.euler_order = "YXZ"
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

OURS = [("pelvis", "root|pelvis.*|spine05"), ("spine", "spine0[34]"), ("chest", "spine0[12]|breast.*"), ("neck", "neck0[12]"),
        ("clavicle", "clavicle"), ("upper_arm", "upperarm.*"), ("forearm", "lowerarm.*"), ("hand", "wrist|metacarpal.*"),
        ("thigh", "upperleg.*"), ("shin", "lowerleg.*"), ("foot", "foot"), ("toe", "toe.*")]
OURS += [(f"{n}{j}", f"finger{k + 1}-{j}") for k, n in enumerate(an.JOINTS) for j in (1, 2, 3)]


def names():
    out = []
    for n in list(layout()):
        out += [n] if n in MIDDLE else [n + ".L", n + ".R"]
    return out


def body_weights(smoothly):
    """Weight of each of our bones at every point of the body, from MakeHuman's finer skeleton.
    `smoothly(w, rounds, where)` spreads weights along the body's surface."""
    import re
    all_names = names()
    col = {n: i for i, n in enumerate(all_names)}
    w = np.zeros((len(an.H.v), len(all_names)))
    for n, a in an.H.weights().items():
        stem, dot, side = n.partition(".")
        side = dot + side
        if stem == "shoulder01":
            w[:, col["clavicle" + side]] += a / 2
            w[:, col["upper_arm" + side]] += a / 2
            continue
        ours = next((o for o, pat in OURS if re.fullmatch(pat, stem)), "head")
        w[:, col[ours if ours in MIDDLE else ours + side]] += a
    w /= np.maximum(w.sum(1), 1e-9)[:, None]
    # wider, softer folds at hips and shoulders, and along the back
    p = an.H.v * [1, 1, 1]
    m = np.abs(p) * [1, 0, 0] + p * [0, 1, 1]
    near = lambda j, r: np.exp(-(np.linalg.norm(m - j, axis=1) / r) ** 2)
    trunk = (m[:, 0] < 0.2) * np.clip((p[:, 2] - an.PELVIS[2]) / 0.05, 0, 1) * np.clip((an.NECK[2] - p[:, 2]) / 0.05, 0, 1)
    w = smoothly(w, 10, np.clip(near(an.SHOULDER, 0.10) + 0.7 * trunk, 0, 1))
    # the seat: everything above the crease of the hip stays with the pelvis, so that a waistband does not
    # ride down when the thighs come up; between the legs both pull alike
    legs = [col["pelvis"], col["thigh.L"], col["thigh.R"]]
    down = (m - an.HIP) @ an.unit(an.KNEE - an.HIP)
    bent = np.clip((down + 0.030) / 0.150, 0, 1)
    bent = bent * bent * (3 - 2 * bent)
    right = np.clip(p[:, 0] / 0.05 + 0.5, 0, 1)
    both = w[:, legs].sum(1)
    w[:, legs] = np.stack([both * (1 - bent), both * bent * (1 - right), both * bent * right], 1)
    w = smoothly(w, 24, np.clip(near(an.ELBOW, 0.065) + near(an.WRIST, 0.042) + near(an.KNEE, 0.085) + near(an.ANKLE, 0.05), 0, 1))
    for s in (".L", ".R"):
        def share(a, b, h):
            """Hand the overlap of two bones to the one that turns half as far."""
            wa, wb = w[:, col[a]].copy(), w[:, col[b]].copy()
            both = wa + wb
            t = wb / np.maximum(both, 1e-6)
            w[:, col[h]] = both * (1 - np.abs(2 * t - 1))
            w[:, col[a]], w[:, col[b]] = both * np.maximum(1 - 2 * t, 0), both * np.maximum(2 * t - 1, 0)
        share("forearm" + s, "hand" + s, "wrist_half" + s)
        for h, (a, b) in HALVES.items():
            if h != "wrist_half":
                share(a if a in MIDDLE else a + s, b + s, h + s)
        # twist grows from elbow to wrist
        q = p * [-1 if s == ".L" else 1, 1, 1]
        t = np.clip((q - an.ELBOW) @ an.unit(an.WRIST - an.ELBOW) / an.FORE, 0, 1)
        fore = w[:, col["forearm" + s]].copy()
        w[:, col["forearm_twist" + s]], w[:, col["forearm" + s]] = fore * t, fore * (1 - t)
    return all_names, w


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
