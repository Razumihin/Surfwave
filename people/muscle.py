"""Muscle and bone under the skin, modelled as ridges and hollows on MakeHuman's smooth body.

MakeHuman gives the big forms; what makes a lean body read as one is where they meet: collar bones, the line under the
chest, the split of the shoulder, the furrow of the spine, kneecaps, tendons. Each is a line laid on the skin, by places
on the trunk or round a limb, with a width and a height (negative: a hollow). Checked against footage of surfers.
"""
import numpy as np
from mathutils import Vector
import anatomy as an
import cast
import shop
from anatomy import unit

MAN = an.WHO == "man"
BUILD = cast.PEOPLE[an.WHO]["build"]
NOTCH, NAVEL = BUILD["notch"], BUILD["navel"]        # heights of the pit of the neck and of the navel


class Lines:
    def __init__(self, skin):
        self.skin, self.all = skin, []

    def hit(self, far, way):
        h = self.skin.ray_cast(Vector(far), Vector(way), 0.6)
        return np.array(h[0]) if h[0] else None

    def trunk(self, pts, width, height, turn=0.0, where=1.0):
        """pts: (metres from the middle, height: 1 at the pit of the neck, 0 at the navel). turn: seen from the front (0),
        the side (90) or the back (180)."""
        a, s = np.radians(turn), an.H.v[an.H.points("body"), 2].max() / 1.81
        way = np.array([-np.sin(a), -np.cos(a), 0])
        out = []
        for x, v in curve(pts):
            z = NAVEL + (NOTCH - NAVEL) * v
            c = np.array([x * s, 0, z]) if turn in (0, 180) else np.array([0.02, x * s, z])
            out.append(self.hit(c - way * 0.45, way))
        self.add(out, width, height * where)

    def limb(self, a, b, pts, width, height):
        """pts: (0 at joint a .. 1 at joint b, degrees round it: 0 ahead, 90 outward, 180 behind, -90 inward)."""
        d = unit(b - a)
        f = unit(np.array([0, 1, 0]) - d * d[1])
        u = np.cross(f, d)
        u *= np.sign(u[0]) if abs(u[0]) > 0.05 else 1
        out = []
        for t, g in curve(pts):
            c, r = a + (b - a) * t, f * np.cos(np.radians(g)) + u * np.sin(np.radians(g))
            h = self.skin.ray_cast(Vector(c), Vector(r), 0.16)
            out.append(np.array(h[0]) if h[0] else None)
        self.add(out, width, height)

    def add(self, pts, width, height):
        pts = np.array([p for p in pts if p is not None])
        if len(pts):
            self.all.append((pts, width, height * BUILD["tone"]))

    def height(self, p):
        """Metres that the skin stands out at each point."""
        m = np.abs(p) * [1, 0, 0] + p * [0, 1, 1]
        out = np.zeros(len(p))
        for q, w, h in self.all:
            near = np.nonzero(((m > q.min(0) - 3 * w) & (m < q.max(0) + 3 * w)).all(1))[0]
            if not len(near):
                continue
            x = m[near]
            best, at = np.full(len(near), 9.0), np.zeros(len(near))
            n = max(len(q) - 1, 1)
            for i in range(n):
                a, b = q[i], q[min(i + 1, len(q) - 1)]
                d = b - a
                f = np.clip((x - a) @ d / max(d @ d, 1e-12), 0, 1)
                r = np.linalg.norm(x - a - f[:, None] * d, axis=1)
                k = r < best
                best[k], at[k] = r[k], ((i + f) / n)[k]
            # runs out toward its ends
            end = np.clip(np.minimum(at, 1 - at) * 5 + 0.35, 0, 1) if len(q) > 1 else 1
            out[near] += h * np.exp(-(best / w) ** 2) * end
        return out


def curve(pts, n=6):
    """Smooth line through the points."""
    p = np.array(pts, float)
    if len(p) < 3:
        return [p[0] + (p[-1] - p[0]) * t for t in (np.linspace(0, 1, 2 * n) if len(p) > 1 else [0])]
    q = np.vstack([2 * p[0] - p[1], p, 2 * p[-1] - p[-2]])
    out = []
    for i in range(1, len(p)):
        a, b, c, d = q[i - 1:i + 3]
        for t in np.linspace(0, 1, n, endpoint=i == len(p) - 1):
            out.append(0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t + (3 * b - a - 3 * c + d) * t ** 3))
    return out


MM = 0.001


def lines(skin):
    L = Lines(skin)
    T, chest, belly = L.trunk, BUILD["chest"], BUILD["belly"]
    # --- front
    bone = [(0.020, 0.985), (0.065, 1.010), (0.115, 1.035), (0.170, 1.085)]
    T(bone, 0.010, 5.5 * MM)
    T([(0.045, 1.065), (0.085, 1.085), (0.130, 1.120)], 0.017, -6 * MM)
    T([(0.085, 0.935), (0.125, 0.955), (0.155, 0.985)], 0.018, -4 * MM)
    T([(0, 1.0)], 0.013, -5 * MM)
    T([(0, 0.90), (0, 0.52)], 0.011, -4.5 * MM, where=chest)
    T([(0.020, 0.500), (0.062, 0.455), (0.110, 0.475), (0.150, 0.550), (0.170, 0.620)], 0.013, -6.5 * MM, where=chest)
    T([(0.050, 0.600), (0.095, 0.600), (0.135, 0.680)], 0.040, 4.5 * MM, where=chest)
    T([(0, 0.44), (0, 0.02)], 0.009, -4.5 * MM, where=belly)
    T([(0.066, 0.40), (0.073, 0.20), (0.068, 0.00), (0.050, -0.22)], 0.013, -5 * MM, where=belly)
    for v, x in ((0.330, 0.058), (0.195, 0.062), (0.060, 0.062)):
        T([(0.008, v), (x, v + 0.012)], 0.0085, -4 * MM, where=belly)
    for v in (0.265, 0.130, 0.395):
        T([(0.022, v), (0.044, v)], 0.020, 2.5 * MM, where=belly)
    T([(0.018, 0.455), (0.060, 0.385), (0.105, 0.255)], 0.013, 3.0 * MM)
    T([(0.140, -0.170), (0.112, -0.330), (0.070, -0.490)], 0.014, -5 * MM)
    # the saw of the ribs' muscles, seen from the side
    for i in range(4):
        v = 0.440 - 0.105 * i
        T([(0.010, v + 0.075), (0.045, v + 0.020), (0.072, v - 0.045)], 0.0105, 4.2 * MM, 90, BUILD["ribs"])
        T([(0.018, v + 0.020), (0.052, v - 0.035), (0.078, v - 0.098)], 0.0075, -2.6 * MM, 90, BUILD["ribs"])
    # --- back
    T([(0, 1.02), (0, 0.60), (0, 0.20), (0, -0.20)], 0.015, -7 * MM, 180)
    T([(0.036, 0.42), (0.040, 0.15), (0.034, -0.16)], 0.021, 5 * MM, 180)
    T([(0.078, 0.880), (0.075, 0.700), (0.095, 0.530)], 0.014, -5 * MM, 180)
    T([(0.075, 0.900), (0.130, 0.955), (0.190, 1.030)], 0.013, 4 * MM, 180)
    T([(0.115, 0.740), (0.150, 0.800)], 0.030, 5 * MM, 180)
    T([(0.170, 0.600), (0.140, 0.380), (0.095, 0.150), (0.060, -0.02)], 0.026, 5.5 * MM, 180)
    T([(0.105, 0.030), (0.140, 0.180), (0.158, 0.330)], 0.016, -3.5 * MM, 180)
    T([(0.028, 0.260), (0.060, 0.450), (0.082, 0.620)], 0.013, -3 * MM, 180)
    T([(0.045, -0.230)], 0.012, -3.5 * MM, 180)
    # slope of the neck into the shoulder, and the cord from ear to breastbone
    T([(0.040, 1.250), (0.085, 1.150), (0.140, 1.090)], 0.024, 8 * MM, 180, BUILD["neck"])
    nk, hd = an.NECK, an.EYE
    ear = np.array([0.060, hd[1] - 0.085, hd[2] - 0.055])
    pit = np.array([0.014, nk[1] + 0.055, NOTCH + 0.004])
    cord = []
    for t in np.linspace(0, 1, 10):
        c = ear + (pit - ear) * t
        axis = np.array([0, nk[1] + (hd[1] - 0.09 - nk[1]) * (1 - t) * 0.6, c[2]])
        w = unit((c - axis) * [1, 1, 0])
        cord.append(L.hit(axis + w * 0.20, -w))
    L.add(cord, 0.0095, 5.0 * MM * BUILD["neck"])
    # --- arm
    S, E, W = an.SHOULDER, an.ELBOW, an.WRIST
    A = L.limb
    A(S, E, [(0.02, 60), (0.16, 85), (0.28, 95)], 0.034, 4.5 * MM)
    A(S, E, [(-0.02, -10), (0.14, 22), (0.32, 58), (0.50, 88)], 0.011, -5.0 * MM)
    A(S, E, [(0.02, 175), (0.18, 148), (0.35, 118), (0.50, 94)], 0.011, -5.0 * MM)
    A(S, E, [(0.40, 5), (0.58, 0), (0.76, 2)], 0.019, 5.0 * MM)
    A(S, E, [(0.42, 72), (0.62, 68), (0.86, 55)], 0.009, -4.5 * MM)
    A(S, E, [(0.42, -72), (0.62, -70), (0.84, -62)], 0.009, -4.0 * MM)
    A(S, E, [(0.26, 145), (0.42, 135), (0.60, 128)], 0.017, 4.5 * MM)
    A(S, E, [(0.30, -150), (0.48, -145), (0.64, -140)], 0.017, 4.0 * MM)
    A(S, E, [(0.70, 178), (0.92, 178)], 0.013, -3.5 * MM)
    A(S, E, [(1.0, 178)], 0.013, 5.0 * MM)
    A(E, W, [(-0.12, 62), (0.06, 52), (0.24, 38), (0.42, 26)], 0.019, 4.0 * MM)
    A(E, W, [(0.04, 88), (0.22, 78), (0.44, 66)], 0.007, -3.0 * MM)
    A(E, W, [(0.10, 120), (0.24, 116), (0.40, 110)], 0.014, 3.5 * MM)
    A(E, W, [(0.06, 168), (0.34, 172), (0.70, 165)], 0.007, -2.6 * MM)
    A(E, W, [(0.10, -60), (0.25, -55), (0.42, -45)], 0.016, 3.5 * MM)
    A(E, W, [(0.70, -8), (0.96, -6)], 0.0045, 1.8 * MM)
    A(E, W, [(0.94, 140)], 0.009, 4.0 * MM)
    # --- leg
    H, K, N = an.HIP, an.KNEE, an.ANKLE
    A(H, K, [(0.38, 40), (0.58, 45), (0.80, 48)], 0.028, 4.5 * MM)
    A(H, K, [(0.72, -35), (0.82, -42), (0.90, -45)], 0.021, 7.5 * MM)
    A(H, K, [(0.45, 18), (0.65, 16), (0.86, 10)], 0.010, -3.0 * MM)
    A(H, K, [(0.45, -20), (0.62, -18), (0.78, -14)], 0.010, -3.0 * MM)
    A(H, K, [(0.35, 98), (0.62, 98), (0.94, 100)], 0.012, -4.0 * MM)
    A(H, K, [(0.45, 150), (0.68, 148), (0.92, 142)], 0.017, 4.0 * MM)
    A(H, K, [(0.45, -155), (0.68, -152), (0.94, -145)], 0.017, 4.0 * MM)
    A(H, K, [(0.60, 180), (0.80, 180), (1.02, 180)], 0.015, -4.5 * MM)
    A(H, K, [(0.985, 0), (1.01, 0)], 0.019, 6.0 * MM)
    A(H, K, [(0.93, -38), (1.00, -44), (1.05, -36)], 0.011, -4.5 * MM)
    A(H, K, [(0.93, 38), (1.00, 46), (1.05, 36)], 0.011, -4.5 * MM)
    A(K, N, [(0.05, 2), (0.14, 0)], 0.0085, 4.5 * MM)
    A(K, N, [(0.14, -8), (0.45, -12), (0.80, -20)], 0.0075, 2.8 * MM)
    A(K, N, [(0.14, 22), (0.32, 26), (0.52, 20)], 0.014, 3.5 * MM)
    A(K, N, [(0.12, -145), (0.26, -142), (0.40, -140)], 0.023, 7.0 * MM)
    A(K, N, [(0.12, 145), (0.24, 142), (0.35, 140)], 0.020, 5.5 * MM)
    A(K, N, [(0.10, 180), (0.28, 180), (0.44, 180)], 0.009, -4.0 * MM)
    A(K, N, [(0.46, -120), (0.485, -160), (0.46, 180), (0.43, 150), (0.40, 122)], 0.010, -3.8 * MM)
    A(K, N, [(0.36, 88), (0.62, 92), (0.85, 98)], 0.009, -2.6 * MM)
    A(K, N, [(0.68, 180), (0.96, 180)], 0.0075, 4.0 * MM)
    A(K, N, [(0.78, -130), (0.95, -128)], 0.011, -4.0 * MM)
    A(K, N, [(0.78, 130), (0.95, 128)], 0.011, -4.0 * MM)
    A(K, N, [(0.985, 92)], 0.012, 4.0 * MM)
    A(K, N, [(0.965, -88)], 0.012, 4.0 * MM)
    return L


def shape(o):
    """Raise the skin of a body mesh accordingly."""
    n = shop.normals(o)
    p = shop.coords(o)
    h = lines(shop.tree(o)).height(p)
    shop.place(o, p + n * h[:, None])
