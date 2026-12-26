"""Builds the surfer from nothing: sculpt, clothes, hair, textures, rig, actions, .blend and .glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b --factory-startup --python character/build_surfer.py

Options after `--`: `mesh`, `rig`, `export` start from that stage using the files of an earlier run
(kept in the system's temporary folder, or $SURFER_CACHE).
"""
import os
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import bpy
import bmesh
import numpy as np
from concurrent.futures import ThreadPoolExecutor
import anatomy as an
import garments
import hair
import paint
import sdf
from sdf import V

CACHE = os.environ.get("SURFER_CACHE", os.path.join(tempfile.gettempdir(), "surfer_build"))
SKIN_TEX, CLOTH_TEX = 2048, 2048
T0 = time.time()


def say(*a):
    print(f"[{time.time() - T0:5.0f} s]", *a, flush=True)


def coords(o):
    a = np.empty(len(o.data.vertices) * 3, np.float32)
    o.data.vertices.foreach_get("co", a)
    return a.reshape(-1, 3).astype(float)


def normals(o):
    a = np.empty(len(o.data.vertices) * 3, np.float32)
    o.data.vertices.foreach_get("normal", a)
    return a.reshape(-1, 3).astype(float)


def activate(*obs):
    bpy.ops.object.select_all(action="DESELECT")
    for o in obs:
        o.select_set(True)
    bpy.context.view_layer.objects.active = obs[-1]


def fast_mesh(name, p, q, field):
    """Mesh of a surface of `field`, facing outward (from_pydata is slow for millions of faces)."""
    me = bpy.data.meshes.new(name)
    q = q[:, ::-1]
    me.vertices.add(len(p))
    me.vertices.foreach_set("co", p.astype(np.float32).ravel())
    me.loops.add(q.size)
    me.loops.foreach_set("vertex_index", q.astype(np.int32).ravel())
    me.polygons.add(len(q))
    me.polygons.foreach_set("loop_start", np.arange(0, q.size, 4, dtype=np.int32))
    me.update(calc_edges=True)
    o = bpy.data.objects.new(name, me)
    bpy.context.collection.objects.link(o)
    k = np.linspace(0, len(p) - 1, 400).astype(int)
    f = sdf.mirrored(field.eval)
    if np.median(f(p[k] + normals(o)[k] * 0.0006) - f(p[k])) < 0:
        me.flip_normals()
    me.shade_smooth()
    return o


def in_chunks(f, *arrays, size=60000):
    parts = [tuple(a[i:i + size] for a in arrays) for i in range(0, len(arrays[0]), size)]
    with ThreadPoolExecutor(8) as pool:
        out = list(pool.map(lambda a: f(*a), parts))
    return [np.concatenate([o[k] for o in out]) for k in range(len(out[0]))]


def paint_on(o, how):
    p, n = coords(o), normals(o)
    r = in_chunks(how, p, n)
    c, rough = r[0], r[1]
    at = o.data.attributes.new("paint", "FLOAT_COLOR", "POINT")
    at.data.foreach_set("color", np.concatenate([c, np.ones((len(c), 1))], 1).astype(np.float32).ravel())
    at = o.data.attributes.new("rough", "FLOAT", "POINT")
    at.data.foreach_set("value", rough.astype(np.float32))
    return r


def detail_skin(field):
    """The full-resolution sculpt, in overlapping pieces fine enough for their detail."""
    f = field.eval
    pieces = [("head", (0, -.16, 1.505), (.115, .16, 1.83), .0009), ("hand", (.585, -.10, .90), (.86, .14, 1.17), .0009),
              ("foot", (0, -.11, -.01), (.19, .22, .155), .0011), ("arm", (.27, -.12, 1.02), (.66, .12, 1.45), .0018),
              ("leg", (0, -.14, .12), (.22, .14, .72), .0018), ("neck", (0, -.16, 1.40), (.18, .16, 1.54), .0018)]
    out = []
    for name, lo, hi, h in pieces:
        p, q = sdf.mesh(f, lo, hi, h)
        # throw away the walls where the piece was cut off
        block = 16 * h
        a, b = np.floor(np.array(lo) / block) * block, np.ceil(np.array(hi) / block) * block
        x = np.abs(p)[:, 0]
        ok = (x < b[0] - 2 * h) & (p[:, 1:] > a[1:] + 2 * h).all(1) & (p[:, 1:] < b[1:] - 2 * h).all(1) & ((x > a[0] + 2 * h) | (a[0] == 0))
        q = q[ok[q].all(1)]
        o = fast_mesh("hi_" + name, p, q, field)
        m = o.modifiers.new("s", "SMOOTH")
        m.iterations, m.factor = (1, 0.4) if h < .0015 else (8, 0.5)
        activate(o)
        bpy.ops.object.modifier_apply(modifier="s")
        paint_on(o, paint.skin)
        out.append(o)
    return out


def game_skin(field, tris=38000):
    """The mesh the game draws: only skin that can be seen, dense where it bends or has a face."""
    p, q = sdf.mesh(field.eval, (0, -.3, -.01), (.9, .3, 1.83), .0022)
    x = np.abs(p[:, 0])
    s = (np.stack([x, p[:, 1], p[:, 2]], 1) - an.SHOULDER) @ an.D
    arm = (x > 0.21) & (p[:, 2] > 0.88)
    covered = np.where(arm, s < 0.140, (p[:, 2] < garments.COLLAR - 0.38 * p[:, 1] - 0.030) & (p[:, 2] > 0.655))
    q = q[~covered[q].all(1)]
    o = fast_mesh("Skin", p, q, field)
    # drop loose vertices
    bm = bmesh.new()
    bm.from_mesh(o.data)
    bmesh.ops.delete(bm, geom=[v for v in bm.verts if not v.link_faces], context="VERTS")
    bm.to_mesh(o.data)
    bm.free()
    p = coords(o)
    x, y, z = np.abs(p[:, 0]), p[:, 1], p[:, 2]
    face = paint.step(1.56, 1.59, z) * paint.step(0.0, 0.05, y) * paint.step(1.75, 1.72, z)
    hands = paint.step(an.WRIST[0] - .02, an.WRIST[0] + .02, x)
    feet = paint.step(.07, .04, z)
    ears = np.exp(-(((p - np.array([0, -.015, 1.668])) * [0, 1, 1] / .035) ** 2).sum(1)) * (x > .066)
    joints = np.exp(-((z - an.KNEE[2]) / .06) ** 2) * (x < .2) + np.exp(-(np.linalg.norm(np.stack([x, y, z], 1) - an.ELBOW, axis=1) / .06) ** 2)
    keep = np.clip(np.maximum.reduce([face, .75 * hands, .55 * feet, .8 * ears, .25 * joints]), 0, 1)
    keep *= 1 - 0.9 * paint.scalp(p) * (ears < .3)
    g = o.vertex_groups.new(name="keep")
    for lvl in range(0, 21):
        idx = np.nonzero(np.round(keep * 20) == lvl)[0]
        g.add(idx.tolist(), 1 - lvl / 20 * 0.97, "REPLACE")
    m = o.modifiers.new("d", "DECIMATE")
    m.ratio = tris / (len(o.data.polygons) * 2)
    m.vertex_group, m.vertex_group_factor = "keep", 1.0
    m.use_symmetry = True
    activate(o)
    bpy.ops.object.modifier_apply(modifier="d")
    o.vertex_groups.clear()
    o.data.shade_smooth()
    return o


# --- texture coordinates -----------------------------------------------------------------------------

def unwrap(o, chart, scale=None):
    """Cut the mesh where chart numbers change, flatten each chart, give some more texture."""
    me = o.data
    nf = len(me.polygons)
    c, n = np.empty(nf * 3), np.empty(nf * 3)
    me.polygons.foreach_get("center", c)
    me.polygons.foreach_get("normal", n)
    ids = chart(c.reshape(-1, 3), n.reshape(-1, 3)).astype(int)
    bm = bmesh.new()
    bm.from_mesh(me)
    bm.faces.ensure_lookup_table()
    pairs = np.array([(e.link_faces[0].index, e.link_faces[1].index) for e in bm.edges if len(e.link_faces) == 2])
    k = ids.max() + 1
    # tidy ragged borders by majority vote, then absorb crumbs
    for _ in range(14):
        votes = np.zeros((nf, k))
        votes[np.arange(nf), ids] += 1.1
        np.add.at(votes, (pairs[:, 0], ids[pairs[:, 1]]), 1)
        np.add.at(votes, (pairs[:, 1], ids[pairs[:, 0]]), 1)
        ids = votes.argmax(1)
    for _ in range(6):
        seen, small = -np.ones(nf, int), 0
        for f in bm.faces:
            if seen[f.index] >= 0:
                continue
            stack, piece = [f], [f.index]
            seen[f.index] = f.index
            while stack:
                for e in stack.pop().edges:
                    for h in e.link_faces:
                        if seen[h.index] < 0 and ids[h.index] == ids[f.index]:
                            seen[h.index] = f.index
                            stack.append(h)
                            piece.append(h.index)
            if len(piece) < 160:
                near = [ids[h.index] for i in piece for e in bm.faces[i].edges for h in e.link_faces if ids[h.index] != ids[f.index]]
                if near:
                    ids[piece] = np.bincount(near).argmax()
                    small += 1
        if not small:
            break
    for e in bm.edges:
        e.seam = len(e.link_faces) == 2 and bool(ids[e.link_faces[0].index] != ids[e.link_faces[1].index])
    bm.to_mesh(me)
    bm.free()
    if not me.uv_layers:
        me.uv_layers.new(name="UVMap")
    activate(o)
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.unwrap(method="ANGLE_BASED", fill_holes=True, margin=0.002)
    bpy.ops.uv.select_all(action="SELECT")
    bpy.ops.uv.average_islands_scale()
    bpy.ops.object.mode_set(mode="OBJECT")
    if scale:
        start = np.empty(nf, int)
        me.polygons.foreach_get("loop_total", start)
        per_loop = np.repeat(ids, start)
        uv = np.empty(len(me.loops) * 2)
        me.uv_layers[0].data.foreach_get("uv", uv)
        uv = uv.reshape(-1, 2) * np.array([scale.get(i, 1.0) for i in range(k)])[per_loop][:, None]
        me.uv_layers[0].data.foreach_set("uv", uv.ravel())


def pack(*obs):
    activate(*obs)
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.select_all(action="SELECT")
    bpy.ops.uv.pack_islands(rotate=True, margin=0.004, shape_method="CONCAVE")
    bpy.ops.object.mode_set(mode="OBJECT")


def skin_charts(c, n):
    x, y, z = c.T
    s = np.sign(x)
    ax = np.stack([np.abs(x), y, z], 1)
    arm = (ax[:, 0] > 0.20) & (z > 0.80)
    palm = n[:, 0] * s * an.P[0] + n[:, 2] * an.P[2] > 0.0
    leg = z < 0.75
    sole = leg & (z < 0.05) & (n[:, 2] < -0.45)
    out = np.where(y > 0.012 + 0.10 * np.clip(1.60 - z, 0, 1), 0, 1)     # face, back of the head
    out = np.where(arm, 2 + palm * 1 + (x > 0) * 2, out)
    out = np.where(leg, 6 + ((n[:, 1] < 0) & (z > 0.02) & ~((z < 0.09) & (y > 0))) * 1 + (x > 0) * 2, out)
    return np.where(sole, 10 + (x > 0), out)


# --- baking -------------------------------------------------------------------------------------------

def image(name, size, data):
    im = bpy.data.images.new(name, size, size, alpha=False, float_buffer=False)
    if data:
        im.colorspace_settings.name = "Non-Color"
    return im


def bake_material(kind, bump):
    """Material of the detailed mesh for one bake pass."""
    m = bpy.data.materials.new("bake_" + kind)
    m.use_nodes = True
    t = m.node_tree
    t.nodes.clear()
    out = t.nodes.new("ShaderNodeOutputMaterial")
    if kind in ("paint", "rough"):
        a, e = t.nodes.new("ShaderNodeAttribute"), t.nodes.new("ShaderNodeEmission")
        a.attribute_name = kind
        t.links.new(a.outputs["Color" if kind == "paint" else "Fac"], e.inputs["Color"])
        t.links.new(e.outputs[0], out.inputs[0])
        return m
    b = t.nodes.new("ShaderNodeBsdfPrincipled")
    t.links.new(b.outputs[0], out.inputs[0])
    pos = t.nodes.new("ShaderNodeNewGeometry")
    last = None
    for tex, scale, depth in bump:
        n = t.nodes.new("ShaderNodeTexNoise" if tex == "noise" else "ShaderNodeTexVoronoi")
        n.inputs["Scale"].default_value = scale
        t.links.new(pos.outputs["Position"], n.inputs["Vector"])
        src = n.outputs[0]
        if tex == "beads":      # water drops: only the middle of each cell stands up
            r = t.nodes.new("ShaderNodeMapRange")
            r.interpolation_type = "SMOOTHSTEP"
            r.inputs[1].default_value, r.inputs[2].default_value, r.inputs[3].default_value, r.inputs[4].default_value = 0.10, 0.30, 1, 0
            t.links.new(src, r.inputs[0])
            src = r.outputs[0]
        k = t.nodes.new("ShaderNodeBump")
        k.inputs["Distance"].default_value = depth
        t.links.new(src, k.inputs["Height"])
        if last:
            t.links.new(last.outputs[0], k.inputs["Normal"])
        last = k
    if last:
        t.links.new(last.outputs[0], b.inputs["Normal"])
    return m


def bake(low, highs, size, bump, name, extrude=0.004):
    s = bpy.context.scene
    s.render.engine = "CYCLES"
    s.cycles.device = "CPU"
    s.cycles.samples = 1
    s.render.bake.use_selected_to_active = True
    s.render.bake.cage_extrusion = extrude
    s.render.bake.max_ray_distance = extrude * 2.5
    s.render.bake.margin = 12
    target = bpy.data.materials.new(name + "_target")
    target.use_nodes = True
    node = target.node_tree.nodes.new("ShaderNodeTexImage")
    target.node_tree.nodes.active = node
    low.data.materials.clear()
    low.data.materials.append(target)
    out = {}
    for kind, typ, data in (("paint", "EMIT", False), ("rough", "EMIT", True), ("normal", "NORMAL", True)):
        m = bake_material(kind, bump)
        for h in highs:
            h.data.materials.clear()
            h.data.materials.append(m)
        im = node.image = image(f"{name}_{kind}", size, data)
        activate(*highs, low)
        bpy.ops.object.bake(type=typ)
        out[kind] = im
        say("baked", name, kind)
    return out, node


def bake_occlusion(low, highs, node, size, name):
    """Shade in the folds, taken from the detailed mesh: the coarse one would print its own facets."""
    s = bpy.context.scene
    s.cycles.samples = 24
    s.world = s.world or bpy.data.worlds.new("w")
    s.world.light_settings.distance = 0.12
    im = node.image = image(name + "_ao", size // 2, True)
    activate(*highs, low)
    bpy.ops.object.bake(type="AO")
    say("baked", name, "occlusion")
    return im


def pixels(im):
    a = np.empty(im.size[0] * im.size[1] * 4, np.float32)
    im.pixels.foreach_get(a)
    return a.reshape(im.size[1], im.size[0], 4)


def finish(name, maps, ao):
    """Occlusion, roughness, metal in one picture; a little occlusion in the colour as well."""
    size = maps["paint"].size[0]
    o = pixels(ao)[..., 0].repeat(size // ao.size[0], 0).repeat(size // ao.size[0], 1)
    blur = sum(np.roll(np.roll(o, i, 0), j, 1) for i in (-1, 0, 1) for j in (-1, 0, 1)) / 9
    orm = np.ones((size, size, 4), np.float32)
    orm[..., 0], orm[..., 1], orm[..., 2] = blur, pixels(maps["rough"])[..., 0], 0
    im = image(name + "_orm", size, True)
    im.pixels.foreach_set(orm.ravel())
    c = pixels(maps["paint"])
    c[..., :3] *= (0.80 + 0.20 * blur)[..., None]
    maps["paint"].pixels.foreach_set(c.ravel())
    for i in (im, maps["paint"], maps["normal"]):
        i.pack()
    return dict(color=maps["paint"], normal=maps["normal"], orm=im)


def material(name, maps, normal_strength=1.0, coat=0.0, rough=None, spec=0.5):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    t = m.node_tree
    b = t.nodes["Principled BSDF"]
    b.inputs["Coat Weight"].default_value = coat
    b.inputs["Coat Roughness"].default_value = 0.18
    b.inputs["Specular IOR Level"].default_value = spec

    def tex(im):
        n = t.nodes.new("ShaderNodeTexImage")
        n.image = im
        return n
    t.links.new(tex(maps["color"]).outputs[0], b.inputs["Base Color"])
    if "orm" in maps:
        sep = t.nodes.new("ShaderNodeSeparateColor")
        t.links.new(tex(maps["orm"]).outputs[0], sep.inputs[0])
        t.links.new(sep.outputs[1], b.inputs["Roughness"])
        t.links.new(sep.outputs[2], b.inputs["Metallic"])
        g = bpy.data.node_groups.get("glTF Material Output")
        if not g:
            g = bpy.data.node_groups.new("glTF Material Output", "ShaderNodeTree")
            g.interface.new_socket("Occlusion", socket_type="NodeSocketFloat")
        gn = t.nodes.new("ShaderNodeGroup")
        gn.node_tree = g
        t.links.new(sep.outputs[0], gn.inputs["Occlusion"])
    else:
        b.inputs["Roughness"].default_value = rough
    if "normal" in maps:
        nm = t.nodes.new("ShaderNodeNormalMap")
        nm.inputs["Strength"].default_value = normal_strength
        t.links.new(tex(maps["normal"]).outputs[0], nm.inputs["Color"])
        t.links.new(nm.outputs[0], b.inputs["Normal"])
    return m


def picture(name, rgb, data=False):
    """An image from linear RGB (stored as sRGB unless it is data)."""
    h, w = rgb.shape[:2]
    im = bpy.data.images.new(name, w, h, alpha=False)
    if data:
        im.colorspace_settings.name = "Non-Color"
    else:
        rgb = np.where(rgb < 0.0031308, rgb * 12.92, 1.055 * np.maximum(rgb, 1e-6) ** (1 / 2.4) - 0.055)
    a = np.ones((h, w, 4), np.float32)
    a[..., :3] = rgb
    im.pixels.foreach_set(a.ravel())
    im.pack()
    return im


def height_to_normal(h, strength):
    gx = (np.roll(h, -1, 1) - np.roll(h, 1, 1)) * strength
    gy = (np.roll(h, -1, 0) - np.roll(h, 1, 0)) * strength
    n = np.stack([-gx, -gy, np.ones_like(h)], -1)
    return n / np.linalg.norm(n, axis=-1, keepdims=True) * 0.5 + 0.5


def eyes():
    """Two eyeballs looking along +y, with a picture of the iris projected from the front."""
    size = 256
    v, u = (np.mgrid[0:size, 0:size] + 0.5) / size * 2 - 1
    r, a = np.hypot(u, v), np.arctan2(v, u)
    rng = np.random.default_rng(5)
    ray = sum(np.sin(a * k + rng.uniform(0, 6)) * rng.uniform(.3, 1) for k in (17, 23, 31, 43, 59)) / 3
    white = np.array([0.56, 0.52, 0.48]) * (1 - 0.35 * paint.step(0.55, 1.0, r))[..., None]
    vein = paint.step(0.93, 1.0, np.abs(np.sin(a * 9 + 3 * np.sin(r * 9)))) * paint.step(0.6, 0.95, r)
    white = white * (1 - vein[..., None] * np.array([0.05, 0.35, 0.35]))
    k = r / 0.50
    iris = np.array([0.085, 0.060, 0.030]) * (1 + 0.45 * ray * paint.step(0.3, 0.6, k))[..., None] + np.array([0.055, 0.030, 0.008]) * paint.step(0.75, 0.42, k)[..., None]
    iris = iris * (1 - 0.8 * paint.step(0.82, 1.0, k))[..., None]
    c = np.where((k < 1)[..., None], iris, white)
    c = np.where((k < 0.40)[..., None], 0.003, c)
    mat = material("Eyes", dict(color=picture("eyes", c)), rough=0.06, spec=0.6)
    out = []
    for s in (-1, 1):
        bpy.ops.mesh.primitive_uv_sphere_add(radius=an.EYE_R, location=an.EYE * [s, 1, 1], rotation=(-np.pi / 2, 0, 0), segments=28, ring_count=18)
        o = bpy.context.object
        bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
        p = coords(o) - an.EYE * [s, 1, 1]
        me = o.data
        idx = np.empty(len(me.loops), int)
        me.loops.foreach_get("vertex_index", idx)
        q = p[idx] / an.EYE_R
        uv = np.stack([q[:, 0] * s * s, q[:, 2]], 1) * 0.49 + 0.5
        me.uv_layers[0].data.foreach_set("uv", uv.ravel())
        me.shade_smooth()
        me.materials.append(mat)
        out.append(o)
    activate(*out)
    bpy.ops.object.join()
    o = bpy.context.object
    o.name = "Eyes"
    return o


def leash_cuff(field):
    """Padded strap round the back ankle."""
    c = an.ANKLE + V(0, -0.004, 0.052)
    f = sdf.mirrored(field)

    def ring(z):
        """The ankle's outline at one height."""
        out = []
        for k in range(40):
            a = k / 40 * 2 * np.pi
            d = V(np.cos(a), np.sin(a), 0)
            t = np.linspace(0.015, 0.075, 121)
            out.append(d * t[np.argmax(f(c + V(0, 0, z) + d * t[:, None]) > 0)])
        out = np.array(out)
        return sum(np.roll(out, i, 0) for i in (-2, -1, 0, 1, 2)) / 5
    prof = [(0.0005, -0.023), (0.0050, -0.024), (0.0068, -0.017), (0.0068, 0.017), (0.0050, 0.024), (0.0005, 0.023)]
    rings = [ring(z) for _, z in prof]
    v, q = [], []
    for k in range(40):
        for (o, z), r in zip(prof, rings):
            n = r[k] / np.linalg.norm(r[k])
            v.append(tuple(c + r[k] + n * (o + 0.0012) + V(0, 0, z)))
    m = len(prof)
    for k in range(40):
        for j in range(m - 1):
            a, b = k * m + j, (k + 1) % 40 * m + j
            q.append((a, b, b + 1, a + 1))
    # the swivel the cord ties to, at the back
    base = len(v)
    hub = c + ring(0)[30] + V(0, -0.010, 0)
    v += [tuple(hub + V(x, y, z)) for x in (-0.007, 0.007) for y in (-0.009, 0.006) for z in (-0.008, 0.008)]
    q += [tuple(base + i for i in f) for f in ((0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3))]
    me = bpy.data.meshes.new("Cuff")
    me.from_pydata(v, [], q)
    me.uv_layers.new(name="UVMap")
    o = bpy.data.objects.new("Cuff", me)
    bpy.context.collection.objects.link(o)
    m = bpy.data.materials.new("Cuff")
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (0.02, 0.035, 0.045, 1)
    b.inputs["Roughness"].default_value = 0.55
    me.materials.append(m)
    activate(o)
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.mesh.normals_make_consistent(inside=False)
    bpy.ops.object.mode_set(mode="OBJECT")
    me.shade_smooth()
    me.set_sharp_from_angle(angle=0.7)
    return o


def cloth_detail(o, how):
    """Finer copy of a garment with seams pressed in, for baking."""
    h = o.copy()
    h.data = o.data.copy()
    h.name = "hi_" + o.name
    bpy.context.collection.objects.link(h)
    m = h.modifiers.new("s", "SUBSURF")
    m.levels = 3
    activate(h)
    bpy.ops.object.modifier_apply(modifier="s")
    for a in list(h.data.uv_layers):
        h.data.uv_layers.remove(a)
    r = paint_on(h, how)
    p, n = coords(h), normals(h)
    crease = 0.0004 * paint.fbm(p, 60, 3, 12)
    p += n * (r[2] + crease)[:, None]
    h.data.vertices.foreach_set("co", p.astype(np.float32).ravel())
    h.data.update()
    return h


def stage_mesh():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    field = an.body()
    # full body, coarse: collider for the cloth and source of the bone weights
    p, q = sdf.mesh(field.eval, (0, -.3, -.01), (.9, .3, 1.83), .008)
    full = fast_mesh("FullBody", p, q, field)
    say("body", len(p))
    shirt, shorts = garments.build(full, field.eval)
    say("clothes")
    skin = game_skin(field)
    say("game skin", len(skin.data.polygons))
    unwrap(skin, skin_charts, {0: 1.75, 1: 0.8, 2: 1.1, 3: 1.1, 4: 1.1, 5: 1.1, 10: 0.6, 11: 0.6})
    pack(skin)
    say("skin unwrapped")
    side = lambda c, n: (n[:, 1] < 0).astype(int)
    for o in (shirt, shorts):
        garments.hem(o)
        unwrap(o, side)
    pack(shirt, shorts)
    say("cloth unwrapped")
    hi = detail_skin(field)
    say("detail skin", sum(len(o.data.vertices) for o in hi))
    maps, node = bake(skin, hi, SKIN_TEX, [("noise", 900, .00014), ("noise", 260, .00024), ("beads", 170, .00018)], "skin")
    full.hide_render = True          # must not cast its shadow into the occlusion
    ao = bake_occlusion(skin, hi, node, SKIN_TEX, "skin")
    for o in hi:
        bpy.data.objects.remove(o)
    fine, fq = sdf.mesh(field.eval, (0, -.15, 1.55), (.1, .15, 1.83), .003)
    fine = fine[paint.scalp(fine) > 0.85]
    locks = hair.build(field.eval, fine)
    say("hair", len(locks.data.polygons))
    rgb, h = hair.textures()
    locks.data.materials.append(material("Hair", dict(color=picture("hair", rgb), normal=picture("hair_n", height_to_normal(h, 1.6), True)), rough=0.48, spec=0.3))
    ball = eyes()
    cuff = leash_cuff(field.eval)
    skin.data.materials.clear()
    skin.data.materials.append(material("Skin", finish("skin", maps, ao), coat=0.25))
    # both garments share one picture
    his = [cloth_detail(shirt, paint.shirt), cloth_detail(shorts, paint.shorts)]
    activate(shirt, shorts)
    bpy.ops.object.join()
    cloth = bpy.context.object
    maps, node = bake(cloth, his, CLOTH_TEX, [("noise", 1400, .0003)], "cloth", extrude=0.003)
    ao = bake_occlusion(cloth, his, node, CLOTH_TEX, "cloth")
    for o in his:
        bpy.data.objects.remove(o)
    cloth.data.materials.clear()
    cloth.data.materials.append(material("Cloth", finish("cloth", maps, ao)))
    cloth.name = "Cloth"
    full.modifiers.clear()
    full.hide_render = True
    os.makedirs(CACHE, exist_ok=True)
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(CACHE, "mesh.blend"))
    say("mesh stage saved")


if __name__ == "__main__":
    args = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    first = args[0] if args else "mesh"
    if first == "mesh":
        stage_mesh()
    if "stop" in args:
        sys.exit()
    import rig
    if first in ("mesh", "rig"):
        rig.stage(CACHE, HERE, say)
    import export_surfer
    export_surfer.run(HERE, say)
    say("done")
