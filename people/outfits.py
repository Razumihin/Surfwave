"""What they wear, made as clothes: cut from a second skin around the body, stretched or draped over it, with edges
as thick as the material. Warm water: boardshorts, or a surf top and short boardshorts. Cold water: a hooded
winter wetsuit, boots and gloves.
"""
import bpy
import numpy as np
from mathutils import Vector
import anatomy as an
import shop
from anatomy import V, unit
from shop import fbm, noise, step

ARM = unit(an.ELBOW - an.SHOULDER)
FOREARM = unit(an.WRIST - an.ELBOW)
THIGH = unit(an.KNEE - an.HIP)
SHIN = unit(an.ANKLE - an.KNEE)
MAN = an.WHO == "man"


def side(p):
    """Everything on the right."""
    return np.abs(p) * [1, 0, 0] + p * [0, 1, 1]


def flip(v, s):
    return np.asarray(v) * [s, 1, 1]


def along_arm(m):
    """0 at the shoulder, 1 at the elbow, 2 at the wrist; below zero on the trunk."""
    a, b = (m - an.SHOULDER) @ ARM / an.UPPER, (m - an.ELBOW) @ FOREARM / an.FORE
    t = np.where(b > 0, 1 + b, np.minimum(a, 1))
    # near the line of the arm, not just level with it
    up, low = m - an.SHOULDER, m - an.ELBOW
    d = np.where(b > 0, np.linalg.norm(low - (low @ FOREARM)[..., None] * FOREARM, axis=-1), np.linalg.norm(up - (up @ ARM)[..., None] * ARM, axis=-1))
    return np.where((a > -0.2) & (m[..., 0] > an.SHOULDER[0] * 0.82) & (d < np.where(b > 0.9, 0.16, 0.098)), t, -1)


def along_leg(m):
    """0 at the hip, 1 at the knee, 2 at the ankle."""
    a = (m - an.HIP) @ THIGH / np.linalg.norm(an.KNEE - an.HIP)
    b = (m - an.KNEE) @ SHIN / np.linalg.norm(an.ANKLE - an.KNEE)
    return np.where(b > 0, 1 + b, np.minimum(a, 1))


WAIST = an.PELVIS[2] + (0.055 if MAN else 0.070)
HEM = 0.80 if MAN else 0.36          # of the thigh
TOP_HEM = an.PELVIS[2] + 0.020
SLEEVE = 0.50                        # of the upper arm
BOOT = an.ANKLE[2] + 0.115


def charts(c):
    """Pieces to lay flat: front and back of trunk, arms and legs."""
    m = side(c)
    arm, leg = along_arm(m), along_leg(m)
    on_arm, on_leg = arm > 0.12, (arm < 0.12) & (leg > 0.10)
    a = np.where(arm[:, None] > 1, an.ELBOW + FOREARM * ((arm - 1) * an.FORE)[:, None], an.SHOULDER + ARM * (arm * an.UPPER)[:, None])
    l = np.where(leg[:, None] > 1, an.KNEE + (an.ANKLE - an.KNEE) * (leg - 1)[:, None], an.HIP + (an.KNEE - an.HIP) * leg[:, None])
    ahead = np.where(on_arm, (m - a) @ unit(np.array([0.5, 0.2, 0.6])) > 0, np.where(on_leg, m[:, 1] > l[:, 1], m[:, 1] > an.SPINE[1] + 0.035))
    return ahead + 2 * np.where(on_arm, 1 + (c[:, 0] > 0), np.where(on_leg, 3 + (c[:, 0] > 0), 0))


def neckline(p):
    """Metres outward from the edge of a round neck, lower in front; negative inside it."""
    q = p - an.NECK * [0, 1, 1]
    r = np.hypot(q[..., 0] / 1.06, q[..., 1] - 0.012) - (0.072 + 0.010 * step(0.0, 0.06, q[..., 1]))
    return np.where(q[..., 2] > -0.05 - 0.14 * step(-0.04, 0.05, q[..., 1]), r, 0.1)


def hem_plane(s):
    return flip(an.HIP + THIGH * HEM * np.linalg.norm(an.KNEE - an.HIP), s), flip(unit(THIGH * [0.4, 1, 1]), s)


# --- warm --------------------------------------------------------------------------------------------

def shorts(tights, skin):
    o = shop.finer(shop.copy(tights, "Shorts"))
    shop.cut(o, (0, 0, WAIST), (0, -0.10, 1))
    for s in (-1, 1):
        at, away = hem_plane(s)
        shop.cut(o, at, away, lambda c, s=s: c[0] * s > 0)
    shop.fit(o, skin, 0.004)
    if not MAN:
        o = shop.finer(o)
    o = o if not MAN else shop.finer(o)
    # width: none at the waistband, most at the hem
    p = shop.coords(o)
    m = side(p)
    t = along_leg(m)
    axis = an.HIP + THIGH * (np.clip(t, 0, 1) * np.linalg.norm(an.KNEE - an.HIP))[:, None]
    out = (m - axis) - ((m - axis) @ THIGH)[:, None] * THIGH
    out /= np.maximum(np.linalg.norm(out, axis=1), 1e-6)[:, None]
    ease = (0.030 if MAN else 0.012) * step(0.12, HEM, t)
    ease = ease * (1 - 0.45 * (out[:, 0] < 0) * -np.minimum(out[:, 0], 0))
    new = m + out * ease[:, None]
    new[:, 0] = np.maximum(new[:, 0], np.minimum(m[:, 0], 0.0))
    p = new * np.where(p[:, :1] < 0, [[-1, 1, 1]], [[1, 1, 1]])
    seat = step(WAIST - 0.02, WAIST - 0.09, p[:, 2]) * step(0.35, 0.10, t)
    p += shop.normals(o) * (0.006 * seat)[:, None]
    shop.place(o, p)
    drape(o, skin, WAIST - 0.035, 34 if MAN else 22)
    shop.unwrap(o, charts)
    shop.thick(o, 0.0022)
    return shop.mark(o, 1)


def drape(o, skin_tree, pinned, frames):
    """Let cloth fall and wrinkle over the body, held at the waistband."""
    s = bpy.context.scene
    body = bpy.data.objects["Collider"]
    c = body.modifiers.get("Collision") or body.modifiers.new("Collision", "COLLISION")
    body.collision.thickness_outer, body.collision.cloth_friction = 0.003, 12
    g = o.vertex_groups.new(name="pin")
    z = shop.coords(o)[:, 2]
    for i, k in enumerate(step(pinned - 0.03, pinned, z)):
        if k > 0.01:
            g.add([i], float(k), "REPLACE")
    m = o.modifiers.new("cloth", "CLOTH")
    q = m.settings
    q.quality, q.mass, q.air_damping = 8, 0.25, 2.0
    q.tension_stiffness = q.compression_stiffness = 25
    q.shear_stiffness, q.bending_stiffness = 8, 0.25
    q.shrink_min = -0.015           # a little more cloth than needed, so that it folds
    q.vertex_group_mass = "pin"
    m.collision_settings.distance_min, m.collision_settings.collision_quality = 0.003, 3
    m.collision_settings.use_self_collision = True
    m.collision_settings.self_distance_min = 0.002
    m.point_cache.frame_start, m.point_cache.frame_end = 1, frames
    for f in range(1, frames + 1):
        s.frame_set(f)
    shop.activate(o)
    bpy.ops.object.modifier_apply(modifier="cloth")
    s.frame_set(1)
    o.vertex_groups.remove(o.vertex_groups["pin"])
    shop.place(o, shop.outside(shop.coords(o), skin_tree, 0.003))


def top(tights, skin):
    """A close-fitting surf top with short sleeves."""
    o = shop.finer(shop.copy(tights, "Top"))
    shop.trim(o, neckline)
    shop.cut(o, (0, 0, TOP_HEM), (0, 0, -1), lambda c: along_arm(side(c)) < 0.2)
    for s in (-1, 1):
        shop.cut(o, flip(an.SHOULDER + ARM * SLEEVE * an.UPPER, s), flip(ARM, s), lambda c, s=s: c[0] * s > 0 and along_arm(side(c)) > 0.1)
    p = shop.coords(o)
    # lies over the waistband of the shorts
    gap = 0.0035 + 0.008 * step(WAIST + 0.05, WAIST + 0.005, p[:, 2]) * (along_arm(side(p)) < 0.1)
    shop.fit(o, skin, gap, 10)
    shop.unwrap(o, charts)
    shop.thick(o, 0.0018)
    return shop.mark(o, 2)


def warm(tights, skin):
    parts = [shorts(tights, skin)]
    if not MAN:
        parts.append(top(tights, skin))
    return shop.join("Clothes_warm", *parts)


def shown_warm(c):
    """Faces of the skin that can be seen in warm water."""
    m = side(c)
    arm, leg = along_arm(m), along_leg(m)
    hidden = (c[:, 2] < WAIST - 0.055) & (leg < HEM - (0.14 if MAN else 0.07)) & (arm < 0.5)
    if not MAN:
        trunk = (c[:, 2] > TOP_HEM - 0.02) & (neckline(c) > 0.014) & (c[:, 2] < an.NECK[2] - 0.02) & (arm < SLEEVE - 0.09)
        hidden |= trunk
    return ~hidden


# --- cold --------------------------------------------------------------------------------------------

def suit(tights, skin):
    o = shop.finer(shop.copy(tights, "Suit"))
    shop.cut(o, (0, 0, BOOT - 0.045), (0, 0, -1))
    shop.cut(o, (0, an.NECK[1], COLLAR), (0, 0.12, 1))
    shop.fit(o, skin, 0.0045, 10, 0.6)
    shop.unwrap(o, charts)
    shop.thick(o, 0.004)
    return shop.mark(o, 1)


def boots(tights, skin):
    o = shop.finer(shop.copy(tights, "Boots"))
    shop.cut(o, (0, 0, BOOT), (0, 0, 1))
    o = shop.finer(o)
    p, e = shop.coords(o), shop.edges(o)
    p = shop.spread(p, e, 6, 0.6, (~shop.rim(o)).astype(float))
    shop.place(o, p)
    p = p + shop.normals(o) * 0.0085
    shop.place(o, p)
    # a flat rubber sole with a welt round it
    welt = step(0.026, 0.012, p[:, 2])
    p += shop.normals(o) * [1, 1, 0] * (0.0035 * welt)[:, None]
    p[:, 2] = np.where(p[:, 2] < 0.010, np.maximum(p[:, 2], -0.006), p[:, 2])
    shop.place(o, p)
    shop.thick(o, 0.004)
    return shop.mark(o, 3)


def gloves(H, names, w, skin):
    ring = lambda c: (side(c) - an.WRIST) @ FOREARM
    faces = [f for f in H.groups["body"] if ring(H.v[f[0]].mean(0)) > -0.075 and abs(H.v[f[0][0]][0]) > an.ELBOW[0]]
    o = shop.finer(shop.mesh("Gloves", H.v, faces, H.uv, names, w))
    for s in (-1, 1):
        shop.cut(o, flip(an.WRIST - FOREARM * 0.050, s), flip(-FOREARM, s), lambda c, s=s: c[0] * s > 0)
    p = shop.coords(o)
    m = side(p)
    cuff = step(0.0, -0.025, (m - an.WRIST) @ FOREARM)
    still = shop.rim(o)
    p = shop.spread(p, shop.edges(o), 3, 0.5, (~still).astype(float))      # no nails or creases
    shop.place(o, p)
    p = p + shop.normals(o) * (0.0024 + 0.0065 * cuff)[:, None]
    p = shop.outside(p, skin, 0.0018 + 0.0070 * cuff)
    shop.place(o, p)
    shop.thick(o, 0.003)
    return shop.mark(o, 4)


def hood(H, names, w, head):
    """Drawn over head and ears: a surface wrapped round the skull and neck, open at the face."""
    top = head[:, 2].max()
    mid = V(0, an.HEAD[1] + 0.004, an.EYE[2] + 0.012)
    low = V(0, an.NECK[1] * 0.7 + an.HEAD[1] * 0.3 + 0.004, COLLAR - 0.040)
    AROUND, OVER, DOWN = 72, 20, 34
    rays = []
    turn = np.linspace(0, 2 * np.pi, AROUND, endpoint=False)
    for j in range(OVER + DOWN + 1):
        if j <= OVER:       # over the crown
            up = np.pi / 2 * (1 - j / OVER)
            c, d = mid, np.stack([np.sin(turn) * np.cos(up), np.cos(turn) * np.cos(up), np.full(AROUND, np.sin(up))], 1)
        else:               # down the neck
            t = (j - OVER) / DOWN
            c, d = mid + (low - mid) * t, np.stack([np.sin(turn), np.cos(turn), np.zeros(AROUND)], 1)
        rays.append((np.tile(c, (AROUND, 1)), d))
    c, d = np.stack([r[0] for r in rays]), np.stack([r[1] for r in rays])
    skin = shop.tree(bpy.data.objects["Collider"])
    r = np.zeros(c.shape[:2])
    for j in range(c.shape[0]):
        for i in range(AROUND):
            hit = skin.ray_cast(Vector(c[j, i] + d[j, i] * 0.30), Vector(-d[j, i]), 0.30)
            r[j, i] = 0.30 - hit[3] if hit[0] else 0.06
    r[0] = r[0].mean()
    # stretched over hollows and ears: nowhere inside the head
    wide = np.maximum.reduce([np.roll(r, k, 1) for k in (-1, 0, 1)])
    wide[1:-1] = np.maximum.reduce([wide[:-2], wide[1:-1], wide[2:]])
    for _ in range(6):
        wide[1:-1] = (wide[:-2] + wide[2:] + 2 * wide[1:-1]) / 4
        wide = (np.roll(wide, 1, 1) + np.roll(wide, -1, 1) + 2 * wide) / 4
        wide = np.maximum(wide, r)
    for _ in range(2):
        wide[1:-1] = (wide[:-2] + wide[2:] + 2 * wide[1:-1]) / 4
        wide = (np.roll(wide, 1, 1) + np.roll(wide, -1, 1) + 2 * wide) / 4
    r = wide
    # its lower end goes inside the collar of the suit
    z = c[:, 0, 2] + r.mean(1) * d[:, 0, 2]
    r = r + (0.0042 - 0.0036 * step(COLLAR + 0.004, COLLAR - 0.012, z))[:, None]
    p = c + d * r[..., None]
    p = p.reshape(-1, 3)
    uv = np.array([(0.5 + (j + 0.5) / 120 * np.sin(a), 0.5 + (j + 0.5) / 120 * np.cos(a)) for j in range(OVER + DOWN + 1) for a in turn])
    q = lambda j, i: j * AROUND + i % AROUND
    faces = [([q(j, i), q(j, i + 1), q(j + 1, i + 1), q(j + 1, i)],) * 2 for j in range(OVER + DOWN) for i in range(AROUND)]
    # weights of the nearest skin
    body = H.points("body")
    from mathutils.kdtree import KDTree
    kd = KDTree(len(body))
    for i in body:
        kd.insert(Vector(H.v[i]), int(i))
    kd.balance()
    hw = np.array([np.mean([w[i] for _, i, _ in kd.find_n(Vector(x), 6)], 0) for x in p])
    o = shop.mesh("Hood", p, faces, uv, names, hw)
    shop.activate(o)
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.mesh.remove_doubles(threshold=1e-5)
    bpy.ops.mesh.normals_make_consistent(inside=False)
    bpy.ops.object.mode_set(mode="OBJECT")
    o = shop.finer(o)
    shop.trim(o, lambda x: np.where(x[:, 1] > an.EYE[1] - 0.070, face_hole(x) - 1, 1.0))
    even_rim(o, 4)
    shop.thick(o, 0.0045)
    return shop.mark(o, 2)


COLLAR = float(an.H.v[an.H.points("helper-tights")][:, 2].max()) - 0.022      # top edge of the suit
FACE = V(0, 0, an.EYE[2] - 0.034)


def face_hole(p):
    """1 on the edge of the hood's opening: from the brows' upper end to under the chin."""
    x, z = np.abs(p[:, 0]) / 0.060, (p[:, 2] - FACE[2])
    z = np.where(z > 0, z / 0.083, z / 0.087)
    return (x ** 2.5 + np.abs(z) ** 2.5) ** (1 / 2.5)


def even_rim(o, rounds):
    """Smooth an open edge along itself."""
    b = shop.bmesh.new()
    b.from_mesh(o.data)
    p = {v.index: v.co.copy() for v in b.verts if v.is_boundary}
    near = {v.index: [e.other_vert(v).index for e in v.link_edges if e.is_boundary] for v in b.verts if v.is_boundary}
    b.free()
    for _ in range(rounds):
        p = {i: p[i] * 0.5 + sum((p[k] for k in near[i]), Vector()) / len(near[i]) * 0.5 for i in p}
    for i, q in p.items():
        o.data.vertices[i].co = q


def cold(H, tights, names, w, skin, head):
    return shop.join("Clothes_cold", suit(tights, skin), hood(H, names, w, head), boots(tights, skin), gloves(H, names, w, skin))


def shown_cold(c):
    """Only the face looks out."""
    mouth = (np.abs(c[:, 0]) < 0.035) & (np.abs(c[:, 2] - an.EYE[2] + 0.075) < 0.035) & (c[:, 1] > an.EYE[1] - 0.10)
    return mouth | (c[:, 1] > an.HEAD[1] + 0.012) & (face_hole(c) < 1.22) & (c[:, 2] > FACE[2] - 0.15)


# --- paint -------------------------------------------------------------------------------------------

def weave(m, across=2.2e-3):
    """Threads, kept no finer than the picture can show."""
    w = max(across, 5 * m.texel)
    return np.sin(m.p @ V(1, 0.4, 0.3) * 2 * np.pi / w) * np.sin(m.p[..., 2] * 2 * np.pi / w)


def emblem(q, x, y, r):
    """A little wave in a ring. q: place on the cloth; returns 0..1."""
    u, v = (q[..., 0] - x) / r, (q[..., 1] - y) / r
    d = np.hypot(u, v)
    ring = step(0.14, 0.06, np.abs(d - 1))
    crest = 0.28 * np.sin(u * 3.0 + 0.6)
    lines = np.maximum.reduce([step(0.12, 0.05, np.abs(v - crest * k - o)) for k, o in ((1.0, 0.18), (0.8, -0.18), (0.6, -0.5))])
    return np.maximum(ring, lines * (d < 0.80))


def folds(m, k):
    """Creases where limbs bend, across them."""
    s = side(m.p)
    a, l = along_arm(s), along_leg(s)
    wob = fbm(m.p, 14, 3, 5)
    out = np.zeros(m.ao.shape, np.float32)
    for t, c, wide, n, length in ((a, 1.0, 0.16, 15, an.UPPER), (l, 1.0, 0.10, 14, 0.45), (l, 1.86, 0.08, 16, 0.45)):
        ridge = np.sin((t - c) * length * 2 * np.pi * n * 2.6 + 3.5 * wob)
        out += np.exp(-((t - c) / wide) ** 2) * (0.5 + 0.5 * ridge) ** 1.5 * (0.6 + 0.6 * fbm(m.p, 9, 2, 8))
    waist = np.exp(-((m.p[..., 2] - an.SPINE[2] - 0.02) / 0.05) ** 2) * (a < 0) * (0.5 + 0.5 * np.sin(m.p[..., 2] * 150 + 9 * wob)) ** 2 * step(-0.3, 0.5, fbm(m.p, 11, 3, 12))
    return k * (out + 0.45 * waist)


def paint_warm(o):
    m = shop.Map(o, shop.SIZE, [o])
    p, n = m.p, m.n
    s = side(p)
    leg, arm = along_leg(s), along_arm(s)
    fine = weave(m)
    big = fbm(p, 6, 4, 3)
    # --- shorts
    band = p[..., 2] + 0.10 * p[..., 1] * -1 > WAIST - 0.034
    at, away = hem_plane(1)
    below = (s - at) @ away                                    # distance above the hem, negative
    if MAN:
        # deep blue fading into sea green, a broad pale stripe on a slant and thin lines beside it
        slant = below + 0.35 * (p[..., 0] * 0.5 + p[..., 1] * 0.25)
        base = np.array([0.012, 0.045, 0.085]) + (np.array([0.020, 0.150, 0.170]) - np.array([0.012, 0.045, 0.085])) * step(-0.26, -0.02, slant)[..., None]
        c = base * (1 + 0.10 * big)[..., None]
        for lo, hi, col in ((-0.150, -0.105, (0.62, 0.56, 0.44)), (-0.092, -0.082, (0.55, 0.13, 0.05)), (-0.172, -0.166, (0.62, 0.56, 0.44))):
            k = step(lo - 0.0008, lo + 0.0008, slant) * step(hi + 0.0008, hi - 0.0008, slant)
            c = c + (np.array(col) - c) * k[..., None]
        c = np.where(band[..., None], np.array([0.010, 0.030, 0.055]), c)
    else:
        c = np.array([0.012, 0.022, 0.042]) * (1 + 0.12 * big)[..., None]
        k = step(-0.030, -0.028, below) * step(-0.012, -0.014, below)
        c = c + (np.array([0.50, 0.20, 0.12]) - c) * k[..., None]
    region = np.where(band, 1, 0) + 2 * (p[..., 0] > 0) + 4 * (n[..., 1] < 0) * (np.abs(n[..., 0]) < 2)
    seam = m.seams(region, 0.0022)
    hem = np.exp(-((below + 0.016) / 0.0010) ** 2)
    h = 0.00006 * fine + 0.0004 * seam - 0.0003 * hem + 0.0004 * fbm(p, 45, 3, 4)
    rough = np.full(m.ao.shape, 0.62, np.float32) - 0.10 * step(-0.2, 0.4, big)
    c = c * (1 - 0.35 * seam)[..., None]
    if MAN:
        # laced fly: a cord tied in front
        q = np.stack([p[..., 0], p[..., 2] - WAIST + 0.020], -1)
        front = (p[..., 1] > 0)
        cord = np.zeros_like(h)
        for a, b in (((-.016, .008), (.016, -.004)), ((.016, .008), (-.016, -.004)), ((0, .0), (-.014, -.046)), ((0, .0), (.010, -.052)), ((0, 0), (-.020, .012)), ((0, 0), (.020, .012))):
            a, b = np.array(a), np.array(b)
            t = np.clip((q - a) @ (b - a) / ((b - a) @ (b - a)), 0, 1)
            cord = np.maximum(cord, step(0.0026, 0.0016, np.linalg.norm(q - a - t[..., None] * (b - a), axis=-1)))
        cord *= front
        c = c + (np.array([0.60, 0.57, 0.50]) - c) * cord[..., None]
        h = h + 0.0010 * cord
        logo = emblem(np.stack([p[..., 1] * 1.0 + 0.0, below], -1), 0.045, -0.060, 0.013) * (p[..., 0] < 0) * (n[..., 0] < -0.5)
        c = c + (np.array([0.65, 0.60, 0.50]) - c) * logo[..., None]
    else:
        # --- top: deep teal, sleeves and flanks lighter, flat seams
        t = m.part == 2
        round_ = np.degrees(np.arctan2(s[..., 0], p[..., 1] - an.SPINE[1] - 0.02))
        flank = (np.abs(round_ - 94) < 20 + 10 * step(an.CHEST[2], an.HIP[2], p[..., 2])) & (arm < 0.02)
        sleeve = arm > -0.05 + 0.10 * (p[..., 2] - an.SHOULDER[2]) / 0.1
        c2 = np.broadcast_to(np.array([0.010, 0.085, 0.105]), c.shape).copy()
        c2[sleeve] = np.array([0.40, 0.42, 0.40])
        c2[flank] = np.array([0.006, 0.030, 0.045])
        c2 = c2 * (1 + 0.08 * big)[..., None]
        r2 = flank * 1 + sleeve * 2
        s2 = m.seams(np.where(t, r2, 0), 0.0018)
        stitch = s2 * (0.5 + 0.5 * np.sin((p @ V(0.6, 0.5, 0.62)) * 2 * np.pi / 0.0035))
        collar = step(0.0145, 0.0135, neckline(p))
        c2 = c2 + (np.array([0.006, 0.030, 0.045]) - c2) * collar[..., None]
        c2 = c2 + (np.array([0.55, 0.25, 0.14]) - c2) * (0.8 * stitch)[..., None]
        logo = emblem(np.stack([p[..., 0], p[..., 2]], -1), -0.070, an.CLAVICLE[2] - 0.085, 0.016) * (n[..., 1] > 0.2)
        c2 = c2 + (np.array([0.60, 0.58, 0.50]) - c2) * logo[..., None]
        pull = np.sin((p[..., 2] * 0.8 + s[..., 0] * 0.9) * 210 + 5 * fbm(p, 12, 3, 6)) * np.exp(-((arm + 0.05) / 0.16) ** 2)
        gather = np.sin(p[..., 2] * 170 + 5 * fbm(p, 9, 3, 7)) * np.exp(-((p[..., 2] - an.SPINE[2]) / 0.055) ** 2)
        h2 = 0.0005 * s2 + 0.00004 * fine + 0.0005 * pull + 0.0008 * gather * (arm < 0) + 0.0005 * logo * 0.3
        c, h = np.where(t[..., None], c2, c), np.where(t, h2, h)
        rough = np.where(t, 0.42 + 0.06 * big, rough)
    return shop.finish("Clothes_warm", m, c, rough.astype(np.float32), h, spec=0.4)


def paint_cold(o):
    m = shop.Map(o, shop.SIZE, [o])
    p, n, part = m.p, m.n, m.part
    s = side(p)
    leg, arm = along_leg(s), along_arm(s)
    round_ = np.degrees(np.arctan2(s[..., 0], p[..., 1] - an.SPINE[1] - 0.02))         # 0 in front, 180 behind
    up = np.clip((p[..., 2] - an.HIP[2]) / (an.SHOULDER[2] - an.HIP[2]), -1, 1)
    trunk = (arm < 0.02) & (p[..., 2] > an.PELVIS[2] - 0.02)
    big = fbm(p, 7, 4, 3)
    grain = noise(p, 1 / max(0.0014, 2.5 * m.texel), 2)
    black, char = np.array([0.019, 0.020, 0.023]), np.array([0.052, 0.056, 0.064])
    accent = np.array([0.020, 0.200, 0.250]) if MAN else np.array([0.300, 0.030, 0.065])
    yoke = an.CLAVICLE[2] - 0.075 - 0.10 * (s[..., 0] / 0.2) ** 2 * -0.5      # the chest zip runs along it
    chest = trunk & (n[..., 1] > 0.05) & (p[..., 2] < yoke) & (p[..., 2] > an.CHEST[2] - 0.02 + 0.9 * np.maximum(s[..., 0] - 0.09, 0))
    shoulder = (p[..., 2] > yoke) & (arm < 0.85)
    flank = (arm < 0.02) & (np.abs(round_ - 92) < 27 * np.clip(1 - ((up - 0.42) / 0.58) ** 2, 0, 1) ** 0.6) & (p[..., 2] < yoke - 0.02)
    knee = (np.abs(leg - 1.02) < 0.20) & (n[..., 1] > 0.15) & (p[..., 2] < an.PELVIS[2])
    calf = (leg > 1.22) & (p[..., 2] < an.PELVIS[2])
    inner = (n[..., 0] * np.sign(p[..., 0]) < -0.55) & (p[..., 2] < an.PELVIS[2] - 0.05)
    fore = arm > 1.18
    region = np.select([part == 2, part == 3, part == 4, chest, shoulder, flank, knee, calf, inner, fore], [20, 21, 22, 1, 2, 3, 4, 5, 6, 7], 0)
    c = np.broadcast_to(black, p.shape).copy()
    c[(region == 2)] = char
    c[(region == 3) | (region == 7)] = accent * 0.75
    c[region == 4] = char * 0.8
    c[region == 6] = char * 0.6
    c = c * (1 + 0.15 * big + 0.10 * grain)[..., None]
    rough = np.select([region == 1, region == 4, part == 3], [0.24, 0.62, 0.55], 0.50) + 0.05 * big
    h = 0.00005 * grain
    # glued and blind-stitched seams
    seam = m.seams(np.where(part == 1, region, part + 30), 0.0034)
    dash = seam * (0.5 + 0.5 * np.sin((p @ V(0.55, 0.45, 0.70)) * 2 * np.pi / 0.0042))
    h = h + 0.0005 * seam + 0.00025 * dash
    c = c + (char * 1.5 - c) * (0.55 * dash)[..., None]
    # chest zip with its puller
    on = (part == 1) & (n[..., 1] > 0.0) & (s[..., 0] < 0.125)
    d = p[..., 2] - yoke
    tape = on * step(0.0095, 0.0085, np.abs(d))
    teeth = on * step(0.0036, 0.0028, np.abs(d))
    c = c * (1 - 0.5 * tape)[..., None] + accent * (1.3 * teeth * (0.5 + 0.5 * np.sin(p[..., 0] * 2 * np.pi / 0.0032)))[..., None]
    h = h + 0.0010 * tape + 0.0010 * teeth * (0.5 + 0.5 * np.sin(p[..., 0] * 2 * np.pi / 0.0032))
    pull = on * step(0.0045, 0.0035, np.abs(p[..., 0] - 0.112)) * step(0.034, 0.032, np.abs(d + 0.020))
    c = c + (accent * 2.2 - c) * pull[..., None]
    h = h + 0.0015 * pull
    # knees: hexagons pressed into the rubber
    k = 2 * np.pi / 0.013
    hexes = np.cos(k * p[..., 0]) + np.cos(k * (p[..., 0] * 0.5 + p[..., 2] * 0.866)) + np.cos(k * (p[..., 0] * 0.5 - p[..., 2] * 0.866))
    h = h + np.where(region == 4, 0.0007 * step(-0.9, -0.2, hexes), 0)
    # emblem on the chest and down one thigh
    logo = emblem(np.stack([p[..., 0], p[..., 2]], -1), -0.075, an.CHEST[2] + 0.075, 0.020) * (n[..., 1] > 0.2) * (part == 1)
    logo = np.maximum(logo, emblem(np.stack([p[..., 1], p[..., 2]], -1), 0.005, an.HIP[2] - 0.20, 0.022) * (p[..., 0] > 0) * (n[..., 0] > 0.6) * (part == 1))
    c = c + (np.array([0.50, 0.50, 0.48]) - c) * (0.9 * logo)[..., None]
    # creases in the rubber
    h = h + np.where(part == 1, folds(m, 0.0022), 0) + np.where(part == 2, 0.0008 * np.sin(p[..., 2] * 260 + 5 * fbm(p, 16, 3, 9)) * step(an.NECK[2] + 0.075, an.NECK[2] + 0.03, p[..., 2]), 0)
    # boots: sole, toe line, strap
    sole = (part == 3) & (p[..., 2] < 0.020)
    c[sole] = char * 0.7
    h = h + np.where(sole & (p[..., 2] > 0.002), 0.0006 * np.sign(np.sin(p[..., 1] * 2 * np.pi / 0.008)) * 0.5, 0)
    strap = (part == 3) * step(0.013, 0.011, np.abs((p[..., 2] - an.ANKLE[2] + 0.006) + 0.42 * (p[..., 1] - 0.03))) * step(0.085, 0.075, p[..., 1])
    c = c + (accent * 0.6 - c) * (0.9 * strap)[..., None]
    h = h + 0.0012 * strap
    rough = rough - 0.08 * step(0.0, 0.5, fbm(p, 24, 3, 11))        # still wet in places
    return shop.finish("Clothes_cold", m, c, np.clip(rough, 0.15, 1).astype(np.float32), h, spec=0.45)
