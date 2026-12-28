"""Tools of the workshop: meshes cut from the body, and pictures painted by place on the body."""
import bpy
import bmesh
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree
import os
import anatomy as an

SIZE = 1024 if os.environ.get("DRAFT") else 2048        # of the painted pictures

# --- meshes ------------------------------------------------------------------------------------------

def link(o):
    bpy.context.scene.collection.objects.link(o)
    return o


def activate(*obs):
    bpy.ops.object.select_all(action="DESELECT")
    for o in obs:
        o.select_set(True)
    bpy.context.view_layer.objects.active = obs[-1]


def coords(o):
    a = np.empty(len(o.data.vertices) * 3, np.float32)
    o.data.vertices.foreach_get("co", a)
    return a.reshape(-1, 3).astype(float)


def place(o, p):
    o.data.vertices.foreach_set("co", p.astype(np.float32).ravel())
    o.data.update()


def normals(o):
    a = np.empty(len(o.data.vertices) * 3, np.float32)
    o.data.vertices.foreach_get("normal", a)
    return a.reshape(-1, 3).astype(float)


def edges(o):
    e = np.empty(len(o.data.edges) * 2, int)
    o.data.edges.foreach_get("vertices", e)
    return e.reshape(-1, 2)


def spread(w, e, rounds, amount=0.5, where=None):
    """Even out values over neighbouring points."""
    deg = np.maximum(np.bincount(e.ravel(), minlength=len(w)), 1)[:, None]
    for _ in range(rounds):
        s = np.stack([np.bincount(e[:, 0], w[e[:, 1], c], len(w)) + np.bincount(e[:, 1], w[e[:, 0], c], len(w)) for c in range(w.shape[1])], 1)
        k = amount if where is None else amount * where[:, None]
        w = w * (1 - k) + s / deg * k
    return w


def dress(o, names, w):
    """Weights as vertex groups; cutting and subdividing keeps them."""
    o.vertex_groups.clear()
    for k, n in enumerate(names):
        g = o.vertex_groups.new(name=n)
        for i in np.nonzero(w[:, k] > 1e-4)[0]:
            g.add([int(i)], float(w[i, k]), "REPLACE")


def mesh(name, p, faces, uv=None, names=None, w=None):
    """faces: lists of (points, picture places)."""
    used = np.unique([i for f in faces for i in f[0]])
    to = {int(u): k for k, u in enumerate(used)}
    me = bpy.data.meshes.new(name)
    me.from_pydata(p[used].tolist(), [], [[to[i] for i in f[0]] for f in faces])
    if uv is not None:
        me.uv_layers.new(name="UVMap").data.foreach_set("uv", uv[[i for f in faces for i in f[1]]].astype(np.float32).ravel())
    me.shade_smooth()
    o = link(bpy.data.objects.new(name, me))
    if w is not None:
        dress(o, names, w[used])
    return o


def finer(o, levels=1):
    m = o.modifiers.new("s", "SUBSURF")
    m.levels = m.render_levels = levels
    activate(o)
    bpy.ops.object.modifier_apply(modifier="s")
    return o


def copy(o, name):
    c = o.copy()
    c.data = o.data.copy()
    c.name = c.data.name = name
    c.hide_render = False
    return link(c)


def cut(o, at, away, where=None):
    """Cut along a plane and drop what lies on the side `away` points to. where(centres) limits it."""
    b = bmesh.new()
    b.from_mesh(o.data)
    ok = lambda f: where is None or where(np.array(f.calc_center_median()))
    fs = [f for f in b.faces if ok(f)]
    geom = list({v for f in fs for v in f.verts}) + list({e for f in fs for e in f.edges}) + fs
    bmesh.ops.bisect_plane(b, geom=geom, plane_co=Vector(at), plane_no=Vector(away), dist=1e-5)
    away = Vector(away).normalized()
    bmesh.ops.delete(b, geom=[f for f in b.faces if ok(f) and (f.calc_center_median() - Vector(at)).dot(away) > 0], context="FACES")
    loose(b)
    b.to_mesh(o.data)
    b.free()
    o.data.shade_smooth()


def trim(o, f):
    """Cut along the curve f(points) = 0 and drop the side where it is negative."""
    b = bmesh.new()
    b.from_mesh(o.data)
    b.verts.ensure_lookup_table()
    h = f(np.array([v.co for v in b.verts]))
    new, on = [], {v: h[v.index] for v in b.verts}
    for e in list(b.edges):
        a, c = e.verts
        x, y = on[a], on[c]
        if x * y < 0:
            t = min(max(x / (x - y), 0.02), 0.98)
            # f need not be straight along the edge
            for _ in range(3):
                z = float(f(np.array([a.co.lerp(c.co, t)]))[0])
                if x * z < 0:
                    t = t * x / (x - z)
                elif z != y:
                    t = t + (1 - t) * z / (z - y)
                t = min(max(t, 0.02), 0.98)
            v = bmesh.utils.edge_split(e, a, t)[1]
            on[v] = 0.0
            new.append(v)
    bmesh.ops.connect_verts(b, verts=new)
    drop = []
    for g in b.faces:
        k = [on[v] for v in g.verts]
        if min(k) < 0 and (max(k) <= 0 or abs(min(k)) > max(k)):
            drop.append(g)
    bmesh.ops.delete(b, geom=drop, context="FACES")
    loose(b)
    b.to_mesh(o.data)
    b.free()
    o.data.shade_smooth()


def keep(o, test):
    """Keep faces where test(centres) holds."""
    n = len(o.data.polygons)
    c = np.empty(n * 3, np.float32)
    o.data.polygons.foreach_get("center", c)
    ok = test(c.reshape(-1, 3).astype(float))
    b = bmesh.new()
    b.from_mesh(o.data)
    b.faces.ensure_lookup_table()
    bmesh.ops.delete(b, geom=[b.faces[i] for i in np.nonzero(~ok)[0]], context="FACES")
    loose(b)
    b.to_mesh(o.data)
    b.free()
    o.data.shade_smooth()


def loose(b):
    bmesh.ops.delete(b, geom=[e for e in b.edges if not e.link_faces], context="EDGES")
    bmesh.ops.delete(b, geom=[v for v in b.verts if not v.link_faces], context="VERTS")


def tree(o):
    return BVHTree.FromPolygons([v.co for v in o.data.vertices], [p.vertices[:] for p in o.data.polygons])


def outside(p, skin, gap):
    """Push points out until they are `gap` above the skin."""
    gap = np.broadcast_to(gap, len(p))
    out = p.copy()
    for i, q in enumerate(p):
        at, n, _, _ = skin.find_nearest(Vector(q))
        d = (Vector(q) - at).dot(n)
        if d < gap[i]:
            out[i] = q + np.array(n) * (gap[i] - d)
    return out


def rim(o):
    """Which points lie on an open edge."""
    b = bmesh.new()
    b.from_mesh(o.data)
    r = np.array([v.is_boundary for v in b.verts])
    b.free()
    return r


def fit(o, skin, gap, rounds=6, amount=0.5):
    """Stretch over the body: smooth, but never closer than `gap`."""
    p, e, still = coords(o), edges(o), rim(o)
    for _ in range(rounds):
        p = spread(p, e, 2, amount, (~still).astype(float))
        p = outside(p, skin, gap)
    place(o, p)
    return o


def thick(o, t):
    """Give the open edges the thickness of the material, turned inward."""
    m = o.modifiers.new("t", "SOLIDIFY")
    m.thickness, m.offset, m.use_rim, m.use_rim_only = t, -1, True, True
    points, faces = len(o.data.vertices), len(o.data.polygons)
    activate(o)
    bpy.ops.object.modifier_apply(modifier="t")
    # the edge is painted like the border it hangs from, and takes no room in the picture
    uv = o.data.uv_layers[0].data
    for f in list(o.data.polygons)[faces:]:
        loops = list(f.loop_indices)
        at = [o.data.loops[i].vertex_index for i in loops]
        n = len(loops)
        for k, i in enumerate(loops):
            if at[k] >= points:
                near = loops[(k + 1) % n] if at[(k + 1) % n] < points else loops[k - 1]
                uv[i].uv = uv[near].uv


def mark(o, part):
    o.data.attributes.new("part", "FLOAT", "POINT").data.foreach_set("value", np.broadcast_to(np.float32(part), len(o.data.vertices)).copy())
    return o


def join(name, *obs):
    activate(*obs)
    if len(obs) > 1:
        bpy.ops.object.join()
    o = bpy.context.object
    b = bmesh.new()             # only faces of three or four corners can carry relief
    b.from_mesh(o.data)
    bmesh.ops.triangulate(b, faces=[f for f in b.faces if len(f.verts) > 4])
    b.to_mesh(o.data)
    b.free()
    o.name = o.data.name = name
    return o


def unwrap(o, chart):
    """Cut the mesh where chart numbers change and lay the pieces flat."""
    me = o.data
    n = len(me.polygons)
    c = np.empty(n * 3, np.float32)
    me.polygons.foreach_get("center", c)
    ids = chart(c.reshape(-1, 3).astype(float)).astype(int)
    b = bmesh.new()
    b.from_mesh(me)
    pairs = np.array([(e.link_faces[0].index, e.link_faces[1].index) for e in b.edges if len(e.link_faces) == 2])
    for _ in range(12):                 # straighten ragged borders by majority
        votes = np.zeros((n, ids.max() + 1))
        votes[np.arange(n), ids] += 1.1
        np.add.at(votes, (pairs[:, 0], ids[pairs[:, 1]]), 1)
        np.add.at(votes, (pairs[:, 1], ids[pairs[:, 0]]), 1)
        ids = votes.argmax(1)
    for e in b.edges:
        e.seam = len(e.link_faces) == 2 and bool(ids[e.link_faces[0].index] != ids[e.link_faces[1].index])
    b.to_mesh(me)
    b.free()
    activate(o)
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.unwrap(method="ANGLE_BASED", margin=0.002)
    bpy.ops.object.mode_set(mode="OBJECT")
    return o


def pack(o):
    activate(o)
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.select_all(action="SELECT")
    bpy.ops.uv.average_islands_scale()
    bpy.ops.uv.pack_islands(rotate=True, margin=0.004, shape_method="CONCAVE")
    bpy.ops.object.mode_set(mode="OBJECT")


# --- pictures ----------------------------------------------------------------------------------------

def step(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def noise(p, scale, seed=0):
    """Smooth noise in space, -1..1."""
    q = p * scale + seed * 17.31
    i = np.floor(q).astype(np.int64)
    f = (q - i).astype(np.float32)
    f = f * f * (3 - 2 * f)
    out = np.zeros(p.shape[:-1], np.float32)
    for c in range(8):
        o = np.array([c & 1, c >> 1 & 1, c >> 2 & 1])
        h = ((i + o) * np.array([73856093, 19349663, 83492791])).sum(-1) + seed * 9176
        h = (h ^ (h >> 13)) * 1274126177 & 0x7FFFFFFF
        k = np.prod(np.where(o, f, 1 - f), -1)
        out += k * ((h % 65536) / 32768.0 - 1).astype(np.float32)
    return out


def fbm(p, scale, octaves=4, seed=0):
    return sum(noise(p, scale * 2 ** k, seed + k) * 0.5 ** k for k in range(octaves)) / 1.8


def blur(a, r):
    """About a Gaussian of r texels."""
    if r < 0.4:
        return a
    f = np.fft.rfft2(a.astype(np.float32), axes=(0, 1))
    y, x = np.fft.fftfreq(a.shape[0]), np.fft.rfftfreq(a.shape[1])
    g = np.exp(-2 * (np.pi * r) ** 2 * (y[:, None] ** 2 + x[None] ** 2)).astype(np.float32)
    return np.fft.irfft2(f * (g if a.ndim == 2 else g[..., None]), s=a.shape[:2], axes=(0, 1)).astype(np.float32)


def pixels(im):
    a = np.empty(im.size[0] * im.size[1] * 4, np.float32)
    im.pixels.foreach_get(a)
    return a.reshape(im.size[1], im.size[0], 4)


def load(path):
    """RGBA of a picture file as stored (sRGB)."""
    im = bpy.data.images.load(path)
    a = pixels(im)
    bpy.data.images.remove(im)
    return a


def linear(c):
    return np.where(c < 0.04045, c / 12.92, ((np.maximum(c, 0) + 0.055) / 1.055) ** 2.4)


def srgb(c):
    c = np.clip(c, 0, 1)
    return np.where(c < 0.0031308, c * 12.92, 1.055 * np.maximum(c, 1e-6) ** (1 / 2.4) - 0.055)


def picture(name, a, data=False):
    h, w = a.shape[:2]
    im = bpy.data.images.new(name, w, h, alpha=a.shape[2] == 4)
    im.alpha_mode = "CHANNEL_PACKED" if a.shape[2] == 4 else "STRAIGHT"
    if data:
        im.colorspace_settings.name = "Non-Color"
    out = np.ones((h, w, 4), np.float32)
    out[..., :a.shape[2]] = a
    im.pixels.foreach_set(out.ravel())
    im.pack()
    return im


def open_sky(o, rays=28, reach=0.10):
    """At every point of a mesh: share of the space before it that is open for `reach` metres."""
    p, n, t = coords(o), normals(o), tree(o)
    k = np.arange(rays) + 0.5
    z, a = np.sqrt(1 - k / rays), k * 2.399963          # more of them straight ahead, as light counts
    fan = np.stack([np.cos(a) * np.sqrt(1 - z * z), np.sin(a) * np.sqrt(1 - z * z), z], -1)
    side = np.cross(n, np.where(np.abs(n[:, :1]) < 0.7, [[1.0, 0, 0]], [[0, 1.0, 0]]))
    side /= np.maximum(np.linalg.norm(side, axis=1, keepdims=True), 1e-9)
    d = np.einsum("rk,kvc->vrc", fan, np.stack([side, np.cross(n, side), n]))
    out, cast = np.ones(len(p), np.float32), t.ray_cast
    for i, (q, ways) in enumerate(zip((p + n * 0.0012).tolist(), d.tolist())):
        out[i] = 1 - sum(cast(q, w, reach)[0] is not None for w in ways) / rays
    return out


def spread_out(tri, val, size, margin=10):
    """What the corners of triangles carry (n, 3, k), laid over the picture they have in it (n, 3, 2: pixels).
    Gives (size, size, k) and where there is anything, a margin round every piece included."""
    out, on = np.zeros((size, size, val.shape[2]), np.float32), np.zeros((size, size), bool)
    lo, hi = np.floor(tri.min(1) - 0.5).astype(int), np.ceil(tri.max(1) - 0.5).astype(int)
    span, done = (hi - lo).max(1) + 1, np.zeros(len(tri), bool)
    A, B, C = tri[:, 0], tri[:, 1], tri[:, 2]
    area = (B[:, 0] - A[:, 0]) * (C[:, 1] - A[:, 1]) - (B[:, 1] - A[:, 1]) * (C[:, 0] - A[:, 0])
    side = 4
    while not done.all():
        these = np.nonzero(~done & (span <= side))[0]
        done[these] = True
        gy, gx = (g.ravel() for g in np.mgrid[:side, :side])
        for i in np.array_split(these, max(len(these) * side * side // 2000000, 1)):
            x, y = lo[i, 0, None] + gx, lo[i, 1, None] + gy
            px, py = x + 0.5, y + 0.5
            w = np.where(np.abs(area[i]) < 1e-9, 1e-9, area[i])[:, None]
            f = lambda P, Q: ((Q[i, 0, None] - P[i, 0, None]) * (py - P[i, 1, None]) - (Q[i, 1, None] - P[i, 1, None]) * (px - P[i, 0, None])) / w
            u, v = f(C, A), f(A, B)
            r, c = np.nonzero((u >= -1e-4) & (v >= -1e-4) & (u + v <= 1 + 1e-4) & (x >= 0) & (y >= 0) & (x < size) & (y < size))
            u, v, q = u[r, c, None], v[r, c, None], val[i[r]]
            out[y[r, c], x[r, c]] = q[:, 0] * (1 - u - v) + q[:, 1] * u + q[:, 2] * v
            on[y[r, c], x[r, c]] = True
        side *= 2
    for _ in range(margin):
        near = sum(np.roll(on, s, a).astype(np.float32) for a in (0, 1) for s in (-1, 1))
        new = ~on & (near > 0)
        total = sum(np.roll(np.where(on[..., None], out, 0), s, a) for a in (0, 1) for s in (-1, 1))
        out[new] = total[new] / near[new][:, None]
        on = on | new
    return out, on


class Map:
    """What lies under every texel of a mesh's picture: place, direction, part, light in the folds."""

    def __init__(self, o, size, around=()):
        me = o.data
        me.calc_loop_triangles()
        n = len(me.loop_triangles)
        loops, verts = np.empty(n * 3, np.int32), np.empty(n * 3, np.int32)
        me.loop_triangles.foreach_get("loops", loops)
        me.loop_triangles.foreach_get("vertices", verts)
        uv = np.empty(len(me.loops) * 2, np.float32)
        me.uv_layers.active.data.foreach_get("uv", uv)
        part = np.zeros(len(me.vertices), np.float32)
        if "part" in me.attributes:
            me.attributes["part"].data.foreach_get("value", part)
        flat = part[verts][:, None]
        lies = np.concatenate([coords(o)[verts], normals(o)[verts], open_sky(o)[verts][:, None], flat], 1).astype(np.float32)
        a, on = spread_out(uv.reshape(-1, 2)[loops].reshape(-1, 3, 2) * size, lies.reshape(n, 3, -1), size)
        self.on = on
        self.p, self.part = a[..., :3], np.round(a[..., 7])
        self.n = a[..., 3:6] / np.maximum(np.linalg.norm(a[..., 3:6], axis=-1, keepdims=True), 1e-6)
        self.ao = blur(np.where(on, a[..., 6], 1), 1.2)
        self.ao[~on] = 1
        self.du, self.dv = ((np.roll(self.p, -1, a) - np.roll(self.p, 1, a)) / 2 for a in (1, 0))
        self.su, self.sv = (np.linalg.norm(d, axis=-1) for d in (self.du, self.dv))
        ok = self.on & (self.su > 1e-6) & (self.sv > 1e-6)
        self.texel = float(np.median(self.su[ok]))           # metres
        self.inner = ok & (self.su < 6 * self.texel) & (self.sv < 6 * self.texel)

    def relief(self, h, most=1.2):
        """Height in metres to a normal map."""
        d = [np.where(self.inner, (np.roll(h, -1, a) - np.roll(h, 1, a)) / 2 / np.maximum(s, 1e-6), 0) for a, s in ((1, self.su), (0, self.sv))]
        n = np.stack([-np.clip(d[0], -most, most), -np.clip(d[1], -most, most), np.ones_like(h)], -1)
        return n / np.linalg.norm(n, axis=-1, keepdims=True) * 0.5 + 0.5

    def seams(self, region, width):
        """1 along the borders between regions, fading over `width` metres."""
        b = np.zeros(region.shape, np.float32)
        for a in (0, 1):
            other = np.roll(region, 1, a)
            jump = np.linalg.norm(self.p - np.roll(self.p, 1, a), axis=-1) > 6 * self.texel
            b[(region != other) & ~jump & self.on & np.roll(self.on, 1, a)] = 1
        r = max(width / self.texel / 2, 0.8)
        return np.clip(blur(b, r) * r * 2.5, 0, 1)


def material(name, color, normal=None, orm=None, rough=0.5, spec=0.5, coat=0.0, alpha=False, strength=1.0):
    """orm: a picture of occlusion, roughness, metal."""
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    t = m.node_tree
    b = t.nodes["Principled BSDF"]
    b.inputs["Coat Weight"].default_value, b.inputs["Coat Roughness"].default_value = coat, 0.25
    b.inputs["Specular IOR Level"].default_value, b.inputs["Roughness"].default_value = spec, rough

    def tex(im):
        n = t.nodes.new("ShaderNodeTexImage")
        n.image = im
        return n
    if alpha and hasattr(m, "blend_method"):
        m.blend_method = "BLEND"        # Blender 4.0 exports nothing see-through without
    if isinstance(color, tuple):
        b.inputs["Base Color"].default_value = (*color, 1)
    else:
        c = tex(color)
        t.links.new(c.outputs[0], b.inputs["Base Color"])
        if alpha:
            t.links.new(c.outputs[1], b.inputs["Alpha"])
    if orm:
        sep = t.nodes.new("ShaderNodeSeparateColor")
        t.links.new(tex(orm).outputs[0], sep.inputs[0])
        t.links.new(sep.outputs[1], b.inputs["Roughness"])
        t.links.new(sep.outputs[2], b.inputs["Metallic"])
        g = bpy.data.node_groups.get("glTF Material Output")
        if not g:
            g = bpy.data.node_groups.new("glTF Material Output", "ShaderNodeTree")
            g.interface.new_socket("Occlusion", socket_type="NodeSocketFloat")
        gn = t.nodes.new("ShaderNodeGroup")
        gn.node_tree = g
        t.links.new(sep.outputs[0], gn.inputs["Occlusion"])
    if normal:
        nm = t.nodes.new("ShaderNodeNormalMap")
        nm.inputs["Strength"].default_value = strength
        t.links.new(tex(normal).outputs[0], nm.inputs["Color"])
        t.links.new(nm.outputs[0], b.inputs["Normal"])
    return m


def half(a):
    return (a[::2, ::2] + a[1::2, ::2] + a[::2, 1::2] + a[1::2, 1::2]) / 4


def finish(name, m, color, rough, height, **k):
    """Material from what was painted: linear colour, roughness, relief in metres."""
    ao = m.ao
    c = color * (0.75 + 0.25 * ao)[..., None]
    orm = np.stack([ao, rough, np.zeros_like(ao)], -1)
    return material(name, picture(name + "_color", srgb(c).astype(np.float32)), picture(name + "_normal", m.relief(height).astype(np.float32), True),
                    picture(name + "_orm", half(orm), True), **k)
