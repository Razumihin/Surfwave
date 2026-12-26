"""Wet, salt-stiff hair: a few hundred tapered locks laid over the skull along a combed direction."""
import bpy
import numpy as np
import anatomy as an
import paint
import sdf
from sdf import V

LOCKS, RINGS, SIDES = 600, 7, 4


def comb(p):
    """Which way hair lies at p."""
    x, y, z = p.T
    top = paint.step(1.715, 1.765, z)[:, None]
    front = paint.step(-0.01, 0.07, y)[:, None]
    side = np.sign(x + 1e-9)[:, None]
    crown = np.stack([0.55 + 0 * x, -0.80 + 0 * x, 0.10 + 0 * x], 1)
    fringe = np.stack([0.85 + 0 * x, -0.35 + 0 * x, 0.25 + 0 * x], 1)
    lateral = np.concatenate([side * 0.05, -0.75 + 0 * side, -0.60 + 0 * side], 1)
    back = np.stack([0.10 + 0 * x, -0.10 + 0 * x, -1.0 + 0 * x], 1)
    behind = paint.step(-0.03, -0.085, y)[:, None]
    low = lateral * (1 - behind) + back * behind
    return (crown * (1 - front) + fringe * front) * top + low * (1 - top)


def build(field, scalp_points):
    rng = np.random.default_rng(7)
    f = sdf.mirrored(field)

    def grad(p):
        e = 1e-3
        g = np.stack([f(p + np.eye(3)[i] * e) - f(p - np.eye(3)[i] * e) for i in range(3)], 1)
        return g / np.maximum(np.linalg.norm(g, axis=1), 1e-9)[:, None]

    # spread the roots evenly
    pick, order = [], rng.permutation(len(scalp_points))
    P = scalp_points[order]
    gap = 0.0084
    while len(pick) < LOCKS and gap > 0.004:
        pick = []
        for q in P[:9000]:
            if all((q - k) @ (q - k) > gap * gap for k in pick):
                pick.append(q)
        gap *= 0.94
    root = np.array(pick[:LOCKS])
    n = len(root)
    z, y = root[:, 2], root[:, 1]
    top = paint.step(1.70, 1.765, z)
    length = 0.040 + 0.042 * top + 0.012 * paint.step(-0.05, -0.09, y) + rng.uniform(-0.008, 0.012, n)
    width = rng.uniform(0.0046, 0.0078, n) * (0.85 + 0.25 * top)
    lift = 0.0045 + 0.0085 * top + rng.uniform(0, 0.005, n)
    stray = rng.normal(0, 0.17, (n, 3))
    curl = rng.uniform(-1, 1, n)
    line, across, p = [root - grad(root) * 0.002], [], root.copy()
    for i in range(1, RINGS):
        t = i / (RINGS - 1)
        g = grad(p)
        d = comb(p) + stray * (0.6 + 0.9 * t) + np.cross(g, comb(p)) * (curl * 0.55 * t)[:, None]
        d -= g * (d * g).sum(1)[:, None]
        d /= np.linalg.norm(d, axis=1)[:, None]
        p = p + d * (length / (RINGS - 1))[:, None]
        g = grad(p)
        want = lift * np.sin(np.pi * min(0.18 + 0.72 * t, 1)) + 0.0012
        p = p + g * (want - f(p))[:, None]
        line.append(p.copy())
    line = np.stack(line, 1)                       # lock, ring, xyz
    verts, faces, uv = [], [], []
    for k in range(n):
        shift = rng.uniform(0, 1)
        nrm = grad(line[k])
        base = len(verts)
        for i in range(RINGS):
            t = i / (RINGS - 1)
            a = line[k][min(i + 1, RINGS - 1)] - line[k][max(i - 1, 0)]
            a /= np.linalg.norm(a)
            s = np.cross(a, nrm[i])
            s /= np.linalg.norm(s)
            up = np.cross(s, a)
            w = width[k] * (0.75 + 0.5 * np.sin(np.pi * min(t * 1.25, 1))) * (1 - t ** 2.6) + 0.0004
            h = w * 0.42
            for c, q in enumerate([(-1, -0.25), (0, 1), (1, -0.25), (0, -0.6)]):
                verts.append(line[k][i] + s * q[0] * w + up * q[1] * h)
        for i in range(RINGS - 1):
            for c in range(SIDES):
                a, b = base + i * SIDES + c, base + i * SIDES + (c + 1) % SIDES
                faces.append((a, b, b + SIDES, a + SIDES))
                u0, u1 = shift + c * 0.09, shift + (c + 1) * 0.09
                v0, v1 = i / (RINGS - 1), (i + 1) / (RINGS - 1)
                uv += [(u0, v0), (u1, v0), (u1, v1), (u0, v1)]
        tip = base + (RINGS - 1) * SIDES
        faces.append((tip, tip + 1, tip + 2, tip + 3))
        uv += [(shift, 0.99)] * 4
    me = bpy.data.meshes.new("Hair")
    me.from_pydata([tuple(v) for v in verts], [], faces)
    lay = me.uv_layers.new(name="UVMap")
    lay.data.foreach_set("uv", np.array(uv, np.float32).ravel())
    me.shade_smooth()
    me.validate()
    o = bpy.data.objects.new("Hair", me)
    bpy.context.collection.objects.link(o)
    return o


def textures(size=512):
    """Strands running along v: colour and height."""
    rng = np.random.default_rng(3)
    v, u = np.mgrid[0:size, 0:size] / size

    def streak(freq, seed, wob=0.012):
        r = np.random.default_rng(seed).uniform(-1, 1, freq)
        q = (u + wob * np.sin(v * 6.3 * 1 + seed)) % 1 * freq
        i = q.astype(int) % freq
        f = q - np.floor(q)
        f = f * f * (3 - 2 * f)
        return r[i] * (1 - f) + r[(i + 1) % freq] * f
    h = 0.5 * streak(48, 1) + 0.35 * streak(110, 2) + 0.25 * streak(230, 3)
    t = np.clip(v, 0, 1)[..., None]
    root, tip = V(0.030, 0.0165, 0.0095), V(0.135, 0.078, 0.040)
    rgb = root * (1 - t ** 1.3) + tip * t ** 1.3
    rgb = rgb * (1 + 0.62 * h[..., None])
    return np.clip(rgb, 0.003, 1), h
