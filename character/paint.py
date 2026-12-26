"""Colour, roughness and material masks painted onto the detailed sculpt, point by point (linear RGB)."""
import numpy as np
import anatomy as an
import garments
from sdf import V, cone, chain, ell, unit


# turns the lattice of the noise away from the body's axes, so its cells do not show as a grid
TILT = np.array([[0.36, 0.48, -0.80], [-0.80, 0.60, 0.00], [0.48, 0.64, 0.60]])


def noise(p, scale, seed=0):
    """Smooth value noise in -1..1."""
    q = p @ TILT * scale + seed * 17.17
    i = np.floor(q).astype(np.int64)
    f = q - i
    f = f * f * f * (f * (f * 6 - 15) + 10)

    def rnd(c):
        h = (c[:, 0] * 374761393 + c[:, 1] * 668265263 + c[:, 2] * 2147483647 + seed * 144665) & 0xFFFFFFFF
        h = ((h ^ (h >> 13)) * 1274126177) & 0xFFFFFFFF
        return ((h ^ (h >> 16)) & 0xFFFF) / 32767.5 - 1
    out = 0
    for x in (0, 1):
        for y in (0, 1):
            for z in (0, 1):
                w = (f[:, 0] if x else 1 - f[:, 0]) * (f[:, 1] if y else 1 - f[:, 1]) * (f[:, 2] if z else 1 - f[:, 2])
                out = out + w * rnd(i + [x, y, z])
    return out


def fbm(p, scale, octaves=4, seed=0):
    return sum(noise(p, scale * 2 ** o, seed + o) * 0.5 ** o for o in range(octaves)) / 1.6


def step(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def over(base, colour, mask):
    return base + (np.asarray(colour) - base) * np.clip(mask, 0, 1)[:, None]


SKIN = V(0.580, 0.325, 0.215)


def skin(p, n):
    """p: points, n: outward normals. Returns rgb, roughness."""
    raw = p
    p = p.copy()
    p[:, 0] = np.abs(p[:, 0])
    x, y, z = p.T
    near = lambda c, r: np.exp(-(((p - np.asarray(c)) / np.asarray(r)) ** 2).sum(1))
    c = np.tile(SKIN, (len(p), 1))
    c *= (1 + 0.10 * fbm(raw, 14, 4, 1) + 0.06 * noise(raw, 160, 5))[:, None]
    # blood under the skin: redder in patches and where skin is thin
    c = over(c, c * [1.10, 0.80, 0.76], 0.5 + 0.5 * fbm(raw, 26, 3, 9))
    flush = 0.5 * near((0, 0.112, 1.650), (0.018, 0.020, 0.016)) + 0.40 * near((0.040, 0.075, 1.655), (0.022, 0.03, 0.018)) + 0.8 * near((0.080, -0.02, 1.668), (0.014, 0.03, 0.036))
    flush += 0.35 * near((0, 0.088, 1.590), (0.018, 0.02, 0.012))
    for name in an.FINGERS:
        pts, nail, r = an.finger(name)
        for q in pts[:3]:
            flush += 0.55 * near(q + nail * r * 0.7, (0.009, 0.009, 0.009))
        flush += 0.35 * near(pts[3], (0.012, 0.012, 0.012))
    flush += 0.5 * near(an.KNEE + V(0, 0.05, 0), (0.035, 0.03, 0.04)) + 0.5 * near(an.ELBOW - V(0, 0.035, 0), (0.03, 0.02, 0.03))
    flush += 0.45 * near((0.11, 0.17, 0.01), (0.05, 0.035, 0.02)) + 0.45 * near((0.10, -0.078, 0.03), (0.03, 0.02, 0.03))
    c = over(c, c * [1.12, 0.70, 0.64], np.clip(flush, 0, 1))
    # palms and soles stay pale
    a = (p - an.WRIST) @ an.D
    palm = step(-0.005, 0.02, a) * step(0.25, 0.7, n @ np.array([an.P[0], 0, an.P[2]]) * 1.0) * (p[:, 0] > 0.5)
    left = raw[:, 0] < 0
    if left.any():
        palm[left] = (step(-0.005, 0.02, a) * step(0.25, 0.7, n @ np.array([-an.P[0], 0, an.P[2]])) * (p[:, 0] > 0.5))[left]
    c = over(c, [0.66, 0.41, 0.31], palm * 0.75)
    c = over(c, [0.66, 0.41, 0.30], step(0.012, 0.004, z) * 0.7)
    rough = 0.46 + 0.05 * fbm(raw, 30, 3, 3)
    face = step(1.55, 1.60, z)
    # oil on forehead and nose, sun on cheekbones
    rough -= 0.06 * face * np.clip(near((0, 0.10, 1.735), (0.04, 0.03, 0.03)) + near((0, 0.11, 1.655), (0.014, 0.02, 0.02)), 0, 1)

    # lips
    up = chain([V(0.0245, 0.0790, 1.6208), V(0.0110, 0.0895, 1.6240), V(0.0035, 0.0915, 1.6252), V(0, 0.0912, 1.6243)], (0.0024, 0.0046, 0.0048, 0.0046))[0](p)
    lo = chain([V(0.0220, 0.0800, 1.6188), V(0.0100, 0.0888, 1.6146), V(0, 0.0905, 1.6140)], (0.0024, 0.0056, 0.0060))[0](p)
    lip = step(0.0010, -0.0006, np.minimum(up, lo)) * (y > 0.076)
    c = over(c, [0.430, 0.185, 0.140], lip * 0.80)
    rough = rough - lip * 0.10
    line = chain([V(0.0245, 0.0835, 1.6203), V(0.0120, 0.0950, 1.6200), V(0, 0.0965, 1.6196)], (0.0008, 0.0010, 0.0010))[0](p)
    c = over(c, [0.10, 0.03, 0.022], step(0.0022, 0.0004, line) * 0.7 * (y > 0.076))
    # stubble: a few days of beard
    beard = step(0.010, 0.030, y + (1.64 - z) * 0.5) * step(1.652, 1.640, z + np.clip(x - 0.026, 0, 1) * -0.25) * step(1.548, 1.572, z)
    beard *= 1 - step(0.004, 0.0015, np.minimum(up, lo)) * 1.0
    beard *= 1 - 0.75 * near((0.020, 0.088, 1.605), (0.012, 0.02, 0.006))
    side = step(0.050, 0.060, x) * step(1.60, 1.63, z) * step(1.690, 1.665, z) * step(-0.004, 0.006, y) * step(0.030, 0.020, y)
    beard = np.clip(np.maximum(beard, side), 0, 1) * (z > 1.54)
    grain = 0.55 + 0.45 * noise(raw, 900, 21)
    c = over(c, [0.105, 0.065, 0.045], beard * (0.16 + 0.36 * grain))
    rough += beard * 0.08
    # brows, drawn as short strands
    arc = chain([V(0.0110, 0.093, 1.6985), V(0.0260, 0.093, 1.7025), V(0.0400, 0.082, 1.7030), V(0.0510, 0.067, 1.6975)], (0.0044, 0.0052, 0.0040, 0.0016))[0]
    slant = noise(np.stack([raw[:, 0] * 1.0 + np.sign(raw[:, 0]) * z * -0.7, y * 0.2, z * 0.25], 1), 900, 33)
    brow = step(0.0014, -0.0022, arc(np.stack([x, np.interp(x, (0.011, 0.026, 0.040, 0.051), (0.093, 0.093, 0.082, 0.067)), z], 1))) * (y > 0.04)
    c = over(c, [0.045, 0.026, 0.016], brow * (0.62 + 0.38 * slant))
    rough += brow * 0.12
    # eyes: lash line, pink corner, shade in the socket
    ex, ey, ez = an.EYE
    half, high, low = 0.0148, 0.0044, 0.0042
    ru, rl = (half ** 2 + high ** 2) / (2 * high), (half ** 2 + low ** 2) / (2 * low)
    qx = x - ex - 0.0002
    qz = z - ez + 0.0002 - 0.07 * qx
    du = np.hypot(qx + 0.0008, qz - high + ru) - ru
    dl = np.hypot(qx - 0.0010, qz + low - rl) - rl
    d = np.maximum(du, dl)
    eye = (y > 0.066) * (np.abs(qx) < 0.02)
    c = over(c, [0.030, 0.016, 0.011], step(0.0013, 0.0002, np.abs(d)) * (du > dl) * eye * 0.92)
    c = over(c, [0.20, 0.085, 0.060], step(0.0010, 0.0001, np.abs(d)) * (du <= dl) * eye * 0.6)
    c = over(c, c * [0.80, 0.68, 0.66], (0.65 * step(0.011, 0.001, d) + 0.0) * (d > 0) * eye)
    c = over(c, [0.42, 0.13, 0.10], near((ex - 0.0150, 0.080, ez - 0.0005), (0.0022, 0.01, 0.0018)))
    # inside nostrils and ears
    c = over(c, [0.10, 0.030, 0.020], near((0.0076, 0.1005, 1.6405), (0.0034, 0.0060, 0.0036)) * 0.95)
    c = over(c, c * [0.66, 0.48, 0.42], near((0.076, -0.017, 1.668), (0.010, 0.0085, 0.010)))
    # scalp in the shade of the hair
    c = over(c, HAIR_ROOT, scalp(p) * 0.92)
    # nails
    for (pts, nail, r), size in [(an.finger(k), 1.0) for k in an.FINGERS] + [(an.thumb(), 1.25)]:
        dd = unit(pts[3] - pts[2])
        nn = unit(nail - dd * (nail @ dd))
        top = pts[3] - dd * 0.0085 * size + nn * r * 0.66
        m = ell(top, (0.0064 * size, r * 0.70, 0.0040), dd, np.cross(nn, dd))[0](p)
        m = step(0.0004, -0.0004, m)
        c = over(c, [0.56, 0.30, 0.24], m * 0.85)
        tip = step(0.0040 * size, 0.0052 * size, (p - top) @ dd)
        c = over(c, [0.66, 0.52, 0.42], m * tip * 0.8)
        rough = rough - m * 0.16
    toes = (z > 0.012) * (z < 0.036) * (n[:, 2] > 0.55)
    for i, (m_, a_, b_, r) in enumerate([(0.0310, 0.200, 0.262, 0.0128), (0.0095, 0.206, 0.262, 0.0088), (-0.0065, 0.204, 0.253, 0.0084), (-0.0215, 0.198, 0.241, 0.0081), (-0.0350, 0.188, 0.226, 0.0080)]):
        s_ = b_ - (0.0125 if i == 0 else 0.0085)
        at = V(an.ANKLE[0] + 0.055 * s_ - (m_ - 0.001 * i), -0.076 + s_, 0.0125 + r * 0.80 if i == 0 else 0.0100 + r * 0.74)
        m = step(1.1, 0.8, np.sqrt(((x - at[0]) / (r * 0.72)) ** 2 + ((y - at[1]) / (0.0074 if i == 0 else 0.0048)) ** 2)) * toes
        c = over(c, [0.55, 0.30, 0.235], m * 0.8)
        rough = rough - m * 0.14
    # freckles and salt-worn shoulders of the nose
    fr = step(0.45, 0.75, noise(raw, 330, 41)) * (near((0.03, 0.09, 1.66), (0.04, 0.05, 0.022)) + 0.5 * (x > 0.3) * step(0.2, 0.6, -n @ np.array([0, 0, -1.0])))
    c = over(c, c * [0.72, 0.60, 0.52], np.clip(fr, 0, 1) * 0.5)
    return np.clip(c, 0.004, 1), np.clip(rough, 0.2, 0.9)


HAIR_ROOT = V(0.050, 0.028, 0.016)


def scalp(p):
    """1 where hair grows."""
    x, y, z = np.abs(p[:, 0]), p[:, 1], p[:, 2]
    # hairline: forehead, temple, in front of the ear, round it, nape
    line = np.interp(y, (-0.11, -0.075, -0.040, -0.028, -0.006, 0.006, 0.018, 0.030, 0.045, 0.060, 0.075, 0.10),
                     (1.612, 1.612, 1.628, 1.652, 1.706, 1.690, 1.684, 1.716, 1.738, 1.746, 1.750, 1.753))
    line = line - 0.006 * step(0.02, 0.0, x) * (y > 0.05) + 0.0035 * noise(p, 220, 8)
    return step(line - 0.003, line + 0.004, z)


# --- cloth ------------------------------------------------------------------------------------------
NAVY, PANEL, SEAM = V(0.0165, 0.022, 0.032), V(0.030, 0.075, 0.092), V(0.10, 0.13, 0.15)
RUST, CREAM, DEEP = V(0.330, 0.075, 0.032), V(0.52, 0.44, 0.32), V(0.022, 0.050, 0.085)


def shirt(p, n):
    x, y, z = np.abs(p[:, 0]), p[:, 1], p[:, 2]
    s = (np.stack([x, y, z], 1) - an.SHOULDER) @ an.D
    arm = (x > 0.19) & (z > 1.15)
    c = np.tile(NAVY, (len(p), 1)) * (1 + 0.10 * fbm(p, 40, 3, 2))[:, None]
    # raglan seam from the collar to the armpit, side panel
    rag = x - (0.075 + (1.500 - z) * 0.62)
    rag = np.where(z > 1.24, rag, 1)
    sidep = 0.118 + 0.018 * np.sin((z - 1.0) * 9) - x
    sidep = np.where((z < 1.30) & ~arm, sidep, 1)
    c = over(c, PANEL * 1.0, (sidep < 0).astype(float))
    seam = np.minimum(np.abs(rag) * 0.85, np.abs(sidep))
    c = over(c, SEAM, step(0.0024, 0.0014, np.abs(seam - 0.0022)) * 0.75)
    ends = np.minimum(np.where(arm, np.abs(0.185 - s), 1), np.where(~arm, z - 0.950, 1))
    edge = np.array(garments.collar_edge)
    high = z > 1.40
    neck = np.full(len(p), 1.0)
    if high.any() and len(edge):
        neck[high] = np.sqrt(((p[high][:, None] - edge[None]) ** 2).sum(2)).min(1)
    c = over(c, SEAM, step(0.0014, 0.0006, np.abs(ends - 0.016)) * 0.55)
    c = over(c, PANEL * 0.9, step(0.0190, 0.0175, neck))
    # small chest mark: a wave in a ring
    q = np.stack([p[:, 0] + 0.072, z - 1.392], 1)
    r = np.hypot(*q.T)
    front = (y > 0.02)
    ring = step(0.0016, 0.0008, np.abs(r - 0.0200))
    curl = step(0.0022, 0.0012, np.abs(q[:, 1] - 0.0055 * np.sin(q[:, 0] * 300) + 0.002)) * (r < 0.0185)
    curl2 = step(0.0016, 0.0008, np.abs(q[:, 1] - 0.0040 * np.sin(q[:, 0] * 300 + 0.6) + 0.0085)) * (r < 0.0185)
    c = over(c, [0.50, 0.50, 0.47], np.maximum(np.maximum(ring, curl), curl2) * front * 0.85)
    bump = -0.0005 * step(0.0024, 0.0006, seam) - 0.0004 * step(0.0014, 0.0004, np.abs(ends - 0.016))
    return np.clip(c, 0.002, 1), 0.50 + 0.10 * fbm(p, 25, 3, 7), bump


def shorts(p, n):
    x, y, z = np.abs(p[:, 0]), p[:, 1], p[:, 2]
    c = np.tile(RUST, (len(p), 1)) * (1 + 0.12 * fbm(p, 20, 4, 2))[:, None]
    # faded tonal print of long swell lines
    swell = np.sin(z * 190 + 1.6 * np.sin(p[:, 0] * 26 + 1.0) + 2.2 * fbm(p, 9, 2, 4))
    c = over(c, c * [0.62, 0.55, 0.60], step(0.25, 0.75, swell) * 0.55)
    # sweeping hem panel with piping
    edge = 0.690 - 0.45 * (y + 0.02) * 0.5 - z
    c = over(c, DEEP * (1 + 0.12 * fbm(p, 20, 4, 6))[:, None], (edge > 0).astype(float))
    c = over(c, CREAM, step(0.0085, 0.0070, np.abs(edge - 0.004)))
    side = np.where(x > 0.13, np.abs(y + 0.004), 1)
    c = over(c, c * 0.45, step(0.0016, 0.0006, side) * 0.8)
    hem = np.abs(z - 0.575 - 0.022)
    c = over(c, c * 0.5, step(0.0013, 0.0005, hem) * 0.7)
    bump = -0.0007 * step(0.0025, 0.0006, side) - 0.0006 * step(0.0020, 0.0005, hem) - 0.0004 * step(0.0015, 0.0005, np.minimum(np.abs(edge + 0.0045), np.abs(edge - 0.0125)))
    return np.clip(c, 0.002, 1), 0.60 + 0.10 * fbm(p, 25, 3, 7), bump
