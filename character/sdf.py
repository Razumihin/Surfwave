"""Sculpting with distance shapes: smooth unions, cuts and lofts, meshed through OpenVDB.

A `Clay` is an ordered list of strokes. Every stroke knows the box it can affect, so each small block
of space only evaluates the few strokes near it and millimetre detail stays affordable.
Coordinates are Blender's: x right, y forward, z up, metres. Shapes are built for x > 0 and mirrored.
"""
from concurrent.futures import ThreadPoolExecutor
import warnings
import numpy as np

FAR = 0.25
warnings.filterwarnings("ignore", message=".*matmul")   # false alarms from Accelerate on Apple silicon


def V(*a):
    return np.array(a, dtype=np.float64)


def unit(v):
    v = np.asarray(v, float)
    return v / np.linalg.norm(v)


def smin(a, b, k):
    if k <= 0:
        return np.minimum(a, b)
    h = np.maximum(k - np.abs(a - b), 0) / k
    return np.minimum(a, b) - h * h * k * 0.25


def smax(a, b, k):
    return -smin(-a, -b, k)


def cone(a, b, ra, rb):
    """Round cone (capsule with two radii)."""
    a, b = np.asarray(a, float), np.asarray(b, float)
    ba = b - a
    bb = max(ba @ ba, 1e-12)
    r = max(ra, rb)

    def f(p):
        pa = p - a
        h = np.clip(pa @ ba / bb, 0, 1)
        return np.linalg.norm(pa - h[:, None] * ba, axis=1) - (ra + (rb - ra) * h)
    return f, np.minimum(a, b) - r, np.maximum(a, b) + r


def chain(pts, radii):
    """Several round cones end to end, hard-joined (they share end spheres)."""
    parts = [cone(pts[i], pts[i + 1], radii[i], radii[i + 1]) for i in range(len(pts) - 1)]

    def f(p):
        d = parts[0][0](p)
        for q in parts[1:]:
            d = np.minimum(d, q[0](p))
        return d
    return f, np.min([q[1] for q in parts], 0), np.max([q[2] for q in parts], 0)


def ell(c, r, x=None, y=None):
    """Ellipsoid; `x`, `y` optionally give the directions of its first two axes."""
    c, r = np.asarray(c, float), np.asarray(r, float)
    if x is None:
        m, ext = None, r
    else:
        x = unit(x)
        y = np.asarray(y if y is not None else (V(0, 0, 1) if abs(x[2]) < 0.9 else V(0, 1, 0)), float)
        y = unit(y - x * (x @ y))
        m = np.stack([x, y, np.cross(x, y)], 1)
        ext = np.sqrt(((m * r) ** 2).sum(1))

    def f(p):
        q = p - c
        if m is not None:
            q = q @ m
        k0 = np.linalg.norm(q / r, axis=1)
        k1 = np.linalg.norm(q / (r * r), axis=1)
        return np.where(k1 < 1e-6, -r.min(), k0 * (k0 - 1) / np.maximum(k1, 1e-6))
    return f, c - ext, c + ext


def pchip(x, y):
    """Smooth interpolation without overshoot; `y` may have several columns."""
    x, y = np.asarray(x, float), np.asarray(y, float)
    h, d = np.diff(x)[:, None], np.diff(y, axis=0) / np.diff(x)[:, None]
    m = np.zeros_like(y)
    m[0], m[-1] = d[0], d[-1]
    same = d[:-1] * d[1:] > 0
    w1, w2 = 2 * h[1:] + h[:-1], h[1:] + 2 * h[:-1]
    with np.errstate(divide="ignore", invalid="ignore"):
        m[1:-1] = np.where(same, (w1 + w2) / (w1 / d[:-1] + w2 / d[1:]), 0)

    def f(t):
        t = np.clip(t, x[0], x[-1])
        i = np.clip(np.searchsorted(x, t, "right") - 1, 0, len(x) - 2)
        s = ((t - x[i]) / h[i, 0])[:, None]
        return ((1 + 2 * s) * (1 - s) ** 2 * y[i] + s * (1 - s) ** 2 * h[i] * m[i]
                + s * s * (3 - 2 * s) * y[i + 1] + s * s * (s - 1) * h[i] * m[i + 1])
    return f


def loft(a, axis, front, stations):
    """Tube along `axis` from `a` with a different outline at each station.

    A station is (s, cu, cv, right, left, front, back, n): distance along the axis, centre offset,
    the four half-widths, and the squareness of the outline (2 = ellipse).
    """
    a, w = np.asarray(a, float), unit(axis)
    v = np.asarray(front, float)
    v = unit(v - w * (v @ w))
    u = np.cross(v, w)
    st = np.array(stations, float)
    prof = pchip(st[:, 0], st[:, 1:])
    lo, hi = st[0, 0], st[-1, 0]
    r = np.abs(st[:, 1:3]).max() + st[:, 3:7].max()
    ends = np.array([a + w * lo, a + w * hi])

    def f(p):
        q = p - a
        s, x, y = q @ w, q @ u, q @ v
        c = prof(s)
        x, y = x - c[:, 0], y - c[:, 1]
        rx, ry = np.where(x > 0, c[:, 2], c[:, 3]), np.where(y > 0, c[:, 4], c[:, 5])
        n = c[:, 6]
        rho = (np.abs(x / rx) ** n + np.abs(y / ry) ** n + 1e-12) ** (1 / n)
        radial = np.sqrt(x * x + y * y)
        d = np.where(rho > 0.15, radial * (1 - 1 / np.maximum(rho, 0.15)), -np.minimum(rx, ry)) * 0.9
        beyond = np.maximum(np.maximum(lo - s, s - hi), 0)
        return np.where(beyond > 0, np.sqrt(np.maximum(d, 0) ** 2 + beyond ** 2) + np.minimum(d, 0) * (beyond < 1e-9), d)
    return f, ends.min(0) - r, ends.max(0) + r


class Clay:
    def __init__(self):
        self.ops = []

    def add(self, s, k=0.0):
        self.ops.append(("add", s, k))
        return self

    def cut(self, s, k=0.0):
        self.ops.append(("cut", s, k))
        return self

    def push(self, fn, lo, hi):
        """Displace the surface inside a box by fn(p) metres (positive = outward)."""
        self.ops.append(("push", (fn, np.asarray(lo, float), np.asarray(hi, float)), 0.0))
        return self

    def merge(self, other, k):
        self.ops.append(("add", other.shape(), k))
        return self

    def trim(self, fn, k):
        """Keep only where fn(p) < 0."""
        self.ops.append(("trim", (fn, V(-9, -9, -9), V(9, 9, 9)), k))
        return self

    def shape(self):
        adds = [o for o in self.ops if o[0] == "add"]
        return self.eval, np.min([o[1][1] for o in adds], 0), np.max([o[1][2] for o in adds], 0)

    def eval(self, p):
        d = np.full(len(p), FAR)
        lo, hi = p.min(0), p.max(0)
        for kind, (f, a, b), k in self.ops:
            gap = np.linalg.norm(np.maximum(np.maximum(a - hi, lo - b), 0))
            if kind == "add":
                if gap > 0.03 + k:
                    # too far to matter for the surface, but keep the distance honest
                    d = np.minimum(d, np.maximum(gap, 0.02))
                    continue
                d = smin(d, f(p), k)
            elif gap > k:
                continue
            elif kind == "cut":
                d = smax(d, -f(p), k)
            elif kind == "push":
                d = d - f(p)
            else:
                d = smax(d, f(p), k)
        return d


def mirrored(f):
    def g(p):
        q = p.copy()
        q[:, 0] = np.abs(q[:, 0])
        return f(q)
    return g


def mesh(f, lo, hi, h, block=16, slack=1.5):
    """Surface of f (defined for x >= 0) and its mirror image. Returns points, quads."""
    import openvdb
    lo_i = np.floor(np.asarray(lo) / h / block).astype(int)
    hi_i = np.ceil(np.asarray(hi) / h / block).astype(int)
    lo_i[0] = 0
    grid = openvdb.FloatGrid(FAR)
    ijk = np.stack(np.meshgrid(*[np.arange(lo_i[i], hi_i[i]) for i in range(3)], indexing="ij"), -1).reshape(-1, 3) * block
    cells = np.stack(np.meshgrid(*[np.arange(block)] * 3, indexing="ij"), -1).reshape(-1, 3)
    half = block * h / 2

    def one(b):
        c = (b + block / 2) * h
        # probe corners and centre: strokes are only roughly true distances
        probe = c + half * np.array([[x, y, z] for x in (-1, 0, 1) for y in (-1, 0, 1) for z in (-1, 0, 1)], float)
        probe[:, 0] = np.abs(probe[:, 0])
        d = f(probe)
        if np.abs(d).min() > half * slack:
            return b, float(np.sign(d[13])) * FAR
        return b, f((b + cells) * h).reshape(block, block, block).astype(np.float32)

    with ThreadPoolExecutor(9) as pool:
        for b, d in pool.map(one, ijk, chunksize=8):
            i, j, k = (int(v) for v in b)
            if isinstance(d, float):
                if d > 0:
                    continue
                d = np.full((block,) * 3, d, np.float32)
            grid.copyFromArray(d, ijk=(i, j, k))
            m = np.ascontiguousarray(d[::-1])
            grid.copyFromArray(m if i else m[:-1].copy(), ijk=(-i - block + 1, j, k))
    p, q = grid.convertToQuads(0.0)
    return np.asarray(p) * h, np.asarray(q)
