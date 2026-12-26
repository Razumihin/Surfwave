"""Rash guard and boardshorts: cut from an offset of the body, then draped by Blender's cloth solver."""
import bpy, bmesh
import numpy as np
from mathutils import Vector
import anatomy as an
import sdf
from sdf import V, Clay, ell, loft


COLLAR = 1.525        # height of the neckline over the spine's axis
collar_edge = []      # points along it, for the painter


def shirt_shape():
    c = an.trunk()
    c.merge(an.arm(), 0.040)
    f = c.eval
    # looser at the hem and sleeve ends
    def g(p):
        loose = 0.0045 + 0.0085 * np.clip((1.12 - p[:, 2]) / 0.15, 0, 1)
        s = (p - an.SHOULDER) @ an.D
        loose = loose + 0.0060 * np.clip((s - 0.05) / 0.12, 0, 1) * (p[:, 0] > 0.20)
        return f(p) - loose
    return g


def shorts_shape():
    c = Clay()
    st = [(0.86, 0, 0, 0.165, 0.100, 0.112), (0.930, 0, 0, 0.176, 0.104, 0.120), (0.980, 0, 0, 0.170, 0.105, 0.112),
          (1.040, 0, 0, 0.156, 0.102, 0.091), (1.080, 0, 0, 0.150, 0.100, 0.086)]
    c.add(loft(V(0, 0, 0), V(0, 0, 1), V(0, 1, 0), [(z, cu, cv, w, w, f, b, 2.2) for z, cu, cv, w, f, b in st]))
    c.add(ell(V(0.078, -0.070, 0.925), (0.082, 0.068, 0.088)), 0.040)
    down = V(0.016, 0.004, -0.42)
    # u = front x down: the inner side
    c.add(loft(V(0.092, 0, 0.95), down, V(0, 1, 0), [
        (-0.02, 0, 0, 0.080, 0.080, 0.085, 0.095, 2.1), (0.06, 0, 0, 0.0865, 0.0880, 0.095, 0.108, 2.1),
        (0.16, 0, 0, 0.0860, 0.0920, 0.103, 0.104, 2.1), (0.28, 0, 0, 0.0890, 0.0940, 0.103, 0.100, 2.1),
        (0.44, 0, 0, 0.0910, 0.0980, 0.102, 0.102, 2.1)]), 0.040)
    return c.eval


def to_object(name, p, q):
    me = bpy.data.meshes.new(name)
    me.from_pydata(p, [], q)
    o = bpy.data.objects.new(name, me)
    bpy.context.collection.objects.link(o)
    return o


def clip(o, plane, normal, where=lambda c: True, drop=None):
    """Cut away everything beyond a plane, only among faces for which where(centre) holds."""
    bm = bmesh.new()
    bm.from_mesh(o.data)
    faces = [f for f in bm.faces if where(f.calc_center_median())]
    geom = list({v for f in faces for v in f.verts}) + list({e for f in faces for e in f.edges}) + faces
    bmesh.ops.bisect_plane(bm, geom=geom, plane_co=plane, plane_no=normal, clear_outer=False)
    n, c = Vector(normal), Vector(plane)
    gone = [f for f in bm.faces if (f.calc_center_median() - c).dot(n) > 0 and (drop or where)(f.calc_center_median())]
    bmesh.ops.delete(bm, geom=gone, context="FACES")
    # keep the biggest piece
    seen, best = set(), []
    for f in bm.faces:
        if f in seen:
            continue
        stack, piece = [f], []
        seen.add(f)
        while stack:
            g = stack.pop()
            piece.append(g)
            for e in g.edges:
                for h in e.link_faces:
                    if h not in seen:
                        seen.add(h)
                        stack.append(h)
        if len(piece) > len(best):
            best = piece
    keep = set(best)
    bmesh.ops.delete(bm, geom=[f for f in bm.faces if f not in keep], context="FACES")
    bm.to_mesh(o.data)
    bm.free()


def tidy(o):
    bm = bmesh.new()
    bm.from_mesh(o.data)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=0.0012)
    bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=0.0005)
    for _ in range(4):
        bad = [e for e in bm.edges if len(e.link_faces) > 2 or not e.link_faces]
        bad_f = list({f for e in bad for f in e.link_faces})
        if not bad:
            break
        bmesh.ops.delete(bm, geom=bad_f, context="FACES") if bad_f else bmesh.ops.delete(bm, geom=bad, context="EDGES")
    bmesh.ops.triangulate(bm, faces=bm.faces)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bm.to_mesh(o.data)
    bm.free()


def retopo(o, faces):
    tidy(o)
    bpy.ops.object.select_all(action="DESELECT")
    o.select_set(True)
    bpy.context.view_layer.objects.active = o
    bpy.ops.object.quadriflow_remesh(mode="FACES", target_faces=faces, use_preserve_boundary=True, use_preserve_sharp=False, seed=1)


def drape(o, colliders, frames, grow, pin=None, stiff=15.0, bend=0.4, mass=0.25, gravity=1.0, gap=0.0025):
    s = bpy.context.scene
    for c in colliders:
        if "Collision" not in c.modifiers:
            c.modifiers.new("Collision", "COLLISION")
        c.collision.thickness_outer = gap
        c.collision.cloth_friction = 12
    if pin is not None:
        g = o.vertex_groups.new(name="pin")
        w = pin(np.array([v.co[:] for v in o.data.vertices]))
        for i, x in enumerate(w):
            if x > 0:
                g.add([i], float(x), "REPLACE")
    m = o.modifiers.new("Cloth", "CLOTH")
    c = m.settings
    c.quality, c.mass, c.time_scale = 5, mass, 1.0
    c.tension_stiffness = c.compression_stiffness = stiff
    c.shear_stiffness, c.bending_stiffness = 5, bend
    c.tension_damping = c.compression_damping = c.shear_damping = 12
    c.air_damping = 3
    c.shrink_min = -grow
    c.effector_weights.gravity = gravity
    if pin is not None:
        c.vertex_group_mass = "pin"
    m.collision_settings.collision_quality = 2
    m.collision_settings.distance_min = gap
    m.collision_settings.use_self_collision = False
    m.point_cache.frame_start, m.point_cache.frame_end = 1, frames
    s.frame_start, s.frame_end = 1, frames
    import time
    t = time.time()
    for f in range(1, frames + 1):
        s.frame_set(f)
    print(f"draped {o.name} in {time.time() - t:.0f} s", flush=True)
    bpy.ops.object.select_all(action="DESELECT")
    o.select_set(True)
    bpy.context.view_layer.objects.active = o
    bpy.ops.object.modifier_apply(modifier="Cloth")
    s.frame_set(1)


def relax(o, rounds=2, amount=0.5):
    m = o.modifiers.new("s", "SMOOTH")
    m.iterations, m.factor = rounds, amount
    bpy.context.view_layer.objects.active = o
    bpy.ops.object.modifier_apply(modifier="s")


def calm_crotch(o):
    """Between the thighs there is no room for folds: iron the cloth there."""
    g = o.vertex_groups.new(name="crotch")
    for v in o.data.vertices:
        x, y, z = abs(v.co.x), v.co.y, v.co.z
        w = min(max((0.060 - x) / 0.02, 0), 1) * min(max((z - 0.755) / 0.03, 0), 1) * min(max((0.915 - z) / 0.03, 0), 1)
        if w > 0:
            g.add([v.index], w, "REPLACE")
    m = o.modifiers.new("s", "SMOOTH")
    m.iterations, m.factor, m.vertex_group = 40, 0.5, "crotch"
    bpy.context.view_layer.objects.active = o
    bpy.ops.object.modifier_apply(modifier="s")


def keep_out(o, f, gap, middle=0.0):
    """Push any vertex that ended up under the surface f = gap back out."""
    n = len(o.data.vertices)
    p = np.empty(n * 3)
    o.data.vertices.foreach_get("co", p)
    p = p.reshape(-1, 3)
    g = sdf.mirrored(f)
    for _ in range(3):
        d = g(p)
        e = 1e-3
        grad = np.stack([g(p + np.eye(3)[i] * e) - g(p - np.eye(3)[i] * e) for i in range(3)], 1)
        grad /= np.maximum(np.linalg.norm(grad, axis=1), 1e-9)[:, None]
        p = p + grad * (np.maximum(gap - d, 0) * (np.abs(p[:, 0]) > middle))[:, None]
    o.data.vertices.foreach_set("co", p.ravel())
    o.data.update()


def hem(o, depth=0.010, inset=0.0022):
    """Fold every open edge inward so the cloth has a visible thickness."""
    bm = bmesh.new()
    bm.from_mesh(o.data)
    bm.normal_update()
    edge = [e for e in bm.edges if e.is_boundary]
    into = {}
    for e in edge:
        f = e.link_faces[0]
        for v in e.verts:
            d = f.calc_center_median() - (e.verts[0].co + e.verts[1].co) / 2
            into[v] = into.get(v, Vector()) + d.normalized()
    normal = {v: v.normal.copy() for v in into}
    for step in ((0.0006, -inset), (depth, -inset)):
        r = bmesh.ops.extrude_edge_only(bm, edges=edge)
        new = [g for g in r["geom"] if isinstance(g, bmesh.types.BMVert)]
        old = {tuple(round(c, 7) for c in v.co): v for v in into}
        nxt_into, nxt_normal = {}, {}
        for v in new:
            src = old[tuple(round(c, 7) for c in v.co)]
            nxt_into[v], nxt_normal[v] = into[src], normal[src]
        for v in new:
            first = step[0] < 0.001
            v.co += nxt_into[v].normalized() * step[0] + (nxt_normal[v] * step[1] if first else Vector())
        into, normal = nxt_into, nxt_normal
        edge = [g for g in r["geom"] if isinstance(g, bmesh.types.BMEdge) and g.is_boundary]
    bm.to_mesh(o.data)
    bm.free()


def build(body_low, body_field):
    # --- shorts ---
    p, q = sdf.mesh(shorts_shape(), (0, -.25, .48), (.3, .25, 1.12), 0.004)
    shorts = to_object("Shorts", p, q)
    clip(shorts, (0, 0, 1.045), (0, 0.10, 1))
    clip(shorts, (0, 0, 0.575), (0, 0, -1))
    retopo(shorts, 9000)
    drape(shorts, [body_low], 26, 0.045, pin=lambda p: np.maximum(np.clip((p[:, 2] - 1.005) / 0.02, 0, 1), np.clip((0.046 - np.abs(p[:, 0])) / 0.012, 0, 1) * (p[:, 2] < 0.905)), stiff=12, bend=0.9, mass=0.35)
    keep_out(shorts, body_field, 0.0025, middle=0.035)
    calm_crotch(shorts)
    # --- rash guard ---
    p, q = sdf.mesh(shirt_shape(), (0, -.25, .88), (.5, .25, 1.6), 0.004)
    shirt = to_object("Shirt", p, q)
    sleeve = lambda c: abs(c.x) > 0.205 and c.z > 1.05
    for s in (-1, 1):
        d = Vector((s * an.D[0], 0.0, an.D[2]))
        at = Vector((s * an.SHOULDER[0], an.SHOULDER[1], an.SHOULDER[2])) + d * 0.185
        clip(shirt, at, d, where=lambda c, s=s: sleeve(c) and c.x * s > 0)
    clip(shirt, (0, 0.0, COLLAR), (0, 0.38, 1), where=lambda c: c.z > 1.40 and abs(c.x) < 0.11)
    clip(shirt, (0, 0, 0.950), (0, 0, -1))
    retopo(shirt, 10500)
    drape(shirt, [body_low, shorts], 26, 0.045, pin=lambda p: (p[:, 2] > COLLAR - 0.029 - 0.38 * p[:, 1]).astype(float) * (np.abs(p[:, 0]) < 0.10), stiff=20, bend=0.25, mass=0.25, gravity=0.6)
    both = lambda p: np.minimum(body_field(p), 9)
    keep_out(shirt, both, 0.0025)
    count = {}
    for f in shirt.data.polygons:
        for e in f.edge_keys:
            count[e] = count.get(e, 0) + 1
    collar_edge[:] = [tuple(shirt.data.vertices[i].co) for e, n in count.items() if n == 1 for i in e if shirt.data.vertices[i].co.z > 1.42]
    for o in (shorts, shirt):
        relax(o, 1, 0.4)
        o.data.shade_smooth()
        for m in list(o.modifiers):
            o.modifiers.remove(m)
        o.vertex_groups.clear()
    return shirt, shorts
