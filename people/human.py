"""A person from MakeHuman's body (CC0): its shapes mixed, its joints, its weights, and things fitted to it.

Space: metres, z up, facing +y, the person's right on +x: the board's own space in `actions.py`.
Only the data files are used, not the add-on.
"""
import gzip
import json
import os
import re
import numpy as np

DATA = os.environ.get("MAKEHUMAN", os.path.join(os.path.dirname(os.path.abspath(__file__)), "makehuman"))
BODY, TIGHTS = "body", "helper-tights"


def turned(p):
    """MakeHuman's axes (y up, facing +z, left on +x) to ours."""
    return np.stack([-p[..., 0], p[..., 2], p[..., 1]], -1)


def read_obj(path):
    """Points, picture places, and for every group its faces as (points, picture places)."""
    v, t, groups, g = [], [], {}, ""
    with open(path) as f:
        for line in f:
            w = line.split()
            if not w:
                continue
            if w[0] == "v":
                v.append([float(x) for x in w[1:4]])
            elif w[0] == "vt":
                t.append([float(x) for x in w[1:3]])
            elif w[0] == "g":
                g = w[1] if len(w) > 1 else ""
            elif w[0] == "f":
                c = [(x.split("/") + ["1"])[:2] for x in w[1:]]
                groups.setdefault(g, []).append(([int(a) - 1 for a, _ in c], [int(b or 1) - 1 for _, b in c]))
    return np.array(v), np.array(t), groups


def target(name):
    """A shape: which points it moves and how far."""
    i, d = [], []
    with gzip.open(os.path.join(DATA, "targets", name + ".target.gz"), "rt") as f:
        for line in f:
            w = line.split()
            if len(w) == 4 and not line.startswith("#"):
                i.append(int(w[0]))
                d.append([float(x) for x in w[1:]])
    return np.array(i, int), np.array(d).reshape(-1, 3)


def split(value, low, mid, high):
    """A slider from 0 to 1 as shares of its named ends."""
    a = {low: max(1 - 2 * value, 0), mid: 1 - abs(2 * value - 1), high: max(2 * value - 1, 0)}
    return {k: w for k, w in a.items() if w > 1e-6}


class Human:
    def __init__(self, gender, muscle, weight, height, ideal, race, metres, cup=0.5, firm=0.5, shape=None, limbs=None):
        self.v, self.uv, self.groups = read_obj(os.path.join(DATA, "base.obj"))
        self.used = []
        m, w = split(muscle, "minmuscle", "averagemuscle", "maxmuscle"), split(weight, "minweight", "averageweight", "maxweight")
        for r, k in race.items():
            self.add(f"macrodetails/{r}-{gender}-young", k)
        for a, x in m.items():
            for b, y in w.items():
                k = x * y
                self.add(f"macrodetails/universal-{gender}-young-{a}-{b}", k)
                for h, z in split(height, "minheight", "", "maxheight").items():
                    if h:
                        self.add(f"macrodetails/height/{gender}-young-{a}-{b}-{h}", k * z)
                for h, z in split(ideal, "uncommonproportions", "", "idealproportions").items():
                    if h:
                        self.add(f"macrodetails/proportions/{gender}-young-{a}-{b}-{h}", k * z)
                if gender == "female":
                    for c, z in split(cup, "mincup", "averagecup", "maxcup").items():
                        for f, q in split(firm, "minfirmness", "averagefirmness", "maxfirmness").items():
                            if (c, f) != ("averagecup", "averagefirmness"):
                                self.add(f"breast/female-young-{a}-{b}-{c}-{f}", k * z * q)
        for n, k in (shape or {}).items():
            for name in ([n.replace("*", s) for s in "lr"] if "*" in n else [n]):
                self.add(name, k)
        self.v = turned(self.v)
        body = self.points(BODY)
        low = self.v[body, 2].min()
        self.v = (self.v - [0, 0, low]) * metres / (self.v[body, 2].max() - low)
        # middle of the ankles over the origin
        self.v[:, 1] -= self.joint("l-ankle")[1] + 0.015
        self.proportion(**(limbs or {}))

    def proportion(self, upper=0.0, fore=0.0, hand=1.0, waist=1.0, back=1.0):
        """What the sliders cannot say: upper and lower arm longer by a share, hands scaled, waist and upper back
        narrowed or widened. Joints, second skin and all move along."""
        v, out = self.v, self.v.copy()
        mid, chest = self.joint("spine-4")[2], self.joint("spine-2")[2]
        for s, n in ((1, "r"), (-1, "l")):
            S, E, W = (self.joint(f"{n}-{j}") for j in ("shoulder", "elbow", "hand"))
            tip = self.joint(f"{n}-finger-3-4")
            U, F, D = ((b - a) / np.linalg.norm(b - a) for a, b in ((S, E), (E, W), (W, tip)))
            up, low = np.linalg.norm(E - S), np.linalg.norm(W - E)

            def off(a, b, d, far=0.0):
                l = np.linalg.norm(b - a) + far
                t = np.clip((v - a) @ d, 0, l)
                return np.linalg.norm(v - a - t[:, None] * d, axis=1)
            near = np.minimum(np.minimum(off(S, E, U), off(E, W, F)), off(W, tip, D, 0.05))
            arm = (near < 0.125) & (v[:, 0] * s > abs(S[0]) * 0.80) & ((v - S) @ U > 0)
            # past the armpit, or the chest would come along
            soft = np.clip((0.122 - near) / 0.040, 0, 1)
            a = np.clip((v - S) @ U - 0.02, 0, up - 0.02) * arm * soft * soft * (3 - 2 * soft)
            b = np.clip((v - E) @ F, 0, low) * arm
            step = np.clip(((v - W) @ F + 0.03) / 0.05, 0, 1)
            step = step * step * (3 - 2 * step) * (arm & (np.linalg.norm(v - W, axis=1) < 0.30))
            out += a[:, None] * U * upper * up / (up - 0.02) + b[:, None] * F * fore + ((v - W) * (hand - 1)) * step[:, None]
            trunk = ~arm & (v[:, 0] * s > 0)
            bell = lambda z, w: np.exp(-((v[:, 2] - z) / w) ** 2)
            out[:, 0] += trunk * v[:, 0] * ((waist - 1) * bell(mid + 0.02, 0.085) + (back - 1) * bell(chest + 0.03, 0.075) * (np.abs(v[:, 0]) < abs(S[0])))
        self.v = out

    def add(self, name, k):
        i, d = target(name)
        self.used.append(name)
        self.v[i] += d * k

    def points(self, group):
        return np.unique([i for f in self.groups[group] for i in f[0]])

    def joint(self, name):
        return self.v[self.points("joint-" + name)].mean(0)

    def right(self, name):
        """A joint of the right side, exactly mirrored between both."""
        return (self.joint("r-" + name) + self.joint("l-" + name) * [-1, 1, 1]) / 2

    def weights(self):
        """name of MakeHuman's bone -> weight at every point."""
        with open(os.path.join(DATA, "weights.default.json")) as f:
            w = json.load(f)["weights"]
        out = {}
        for n, l in w.items():
            a = np.zeros(len(self.v))
            if l:
                l = np.array(l)
                a[l[:, 0].astype(int)] = l[:, 1]
            out[n] = a
        return out

    def wear(self, path):
        """Something made for MakeHuman (.mhclo), fitted. Gives points, uv, faces, and how each point hangs on the body."""
        scale, rows, on, obj = {}, [], False, None
        with open(path) as f:
            for line in f:
                w = line.split()
                if not w or w[0].startswith("#"):
                    continue
                if re.fullmatch("[xyz]_scale", w[0]):
                    scale["xyz".index(w[0][0])] = (int(w[1]), int(w[2]), float(w[3]))
                elif w[0] == "obj_file":
                    obj = w[1]
                elif w[0] == "verts":
                    on = True
                elif on and re.fullmatch(r"-?\d+", w[0]):
                    if len(w) == 1:
                        rows.append([int(w[0])] * 3 + [1, 0, 0, 0, 0, 0])
                    elif len(w) == 9:
                        rows.append([int(x) for x in w[:3]] + [float(x) for x in w[3:]])
        r = np.array(rows, float)
        at, k = r[:, :3].astype(int), r[:, 3:6]
        # offsets are in MakeHuman's axes, stretched like the body
        ours = {0: 0, 1: 2, 2: 1}
        s = np.array([abs(self.v[scale[i][0], ours[i]] - self.v[scale[i][1], ours[i]]) / scale[i][2] for i in range(3)])
        p = (self.v[at] * k[..., None]).sum(1) + turned(r[:, 6:9] * s)
        _, uv, g = read_obj(os.path.join(os.path.dirname(path), obj))
        return p, uv, [f for l in g.values() for f in l], (at, k)
