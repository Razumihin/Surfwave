"""The surfboard's paint, glass and wax: python3 scenery/board.py app/game/assets

Writes board.png (colour) and board_shape.png (slope across and along in red and green, roughness, and how far
water is kept from lying on it as a film: wax and foam rubber). Two strips, each `SPAN` m of girth by the length
of the board, tail to the left: the deck above, seen from above, and the bottom below, seen from below. About half
a millimetre to a pixel. `section` and `outline` are those of rider.rs, which lays the pictures on by the same rules.
Needs numpy and pillow."""
import sys
import numpy as np
from PIL import Image

W, H = 4096, 1024
LENGTH, WIDTH, THICK, SPAN = 1.85, 0.49, 0.060, 0.60
DX, DY = LENGTH / W, SPAN / H
rng = np.random.default_rng(7)


def step(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return (t * t * (3 - 2 * t)).astype(np.float32)


def outline(t):
    nose = np.maximum(1 - np.maximum((t - 0.47) / 0.53, 0) ** 2.35, 0) ** 0.80
    tail = 0.40 + 0.60 * (1 - (1 - np.minimum(t / 0.47, 1)) ** 2)
    return np.maximum(0.5 * WIDTH * nose * tail * np.sqrt(np.minimum(t / 0.012, 1)), 0.008)


def girth(t, deck):
    """From the middle round to the rail, m."""
    foil = THICK * np.maximum(1 - np.abs(2 * t - 0.95) ** 3.2, 0.10) ** 0.55
    a = np.linspace(np.pi / 2, 0, 200)[:, None]
    s, c = np.sin(a), np.cos(a)
    x = np.abs(c) ** 0.62 * outline(t)
    y = (0.35 + 0.65 * s ** 0.75 if deck else 0.35 - 0.35 * s ** 0.45) * foil
    return np.hypot(np.diff(x, axis=0), np.diff(y, axis=0)).sum(0)


FX, FY = np.fft.rfftfreq(W, DX), np.fft.fftfreq(H, DY)


def noise(long, short, slope=1.5, stretch=1.0):
    """Mean 0, spread 1; waves from `long` to `short` metres, drawn out along the board by `stretch`."""
    k = np.hypot(FX * stretch, FY[:, None])
    k[0, 0] = 1
    f = np.fft.rfft2(rng.standard_normal((H, W))) * k ** -slope * (1 - np.exp(-(k * long) ** 4)) * np.exp(-(k * short) ** 4)
    a = np.fft.irfft2(f, (H, W))
    return ((a - a.mean()) / a.std()).astype(np.float32)


U = ((np.arange(W) + 0.5) / W).astype(np.float32)[None, :]
X = U * LENGTH                                                      # from the tail, m
Y = ((np.arange(H) + 0.5) / H - 0.5).astype(np.float32)[:, None] * SPAN   # from the middle, m
HALF = outline(U)

CREAM, TEAL, CORAL, INK = (np.array(c, np.float32) for c in ((0.915, 0.900, 0.855), (0.150, 0.475, 0.545), (0.890, 0.360, 0.230), (0.085, 0.170, 0.215)))
WHITE = np.array((0.95, 0.94, 0.91), np.float32)


def lay(c, colour, k):
    """Put a colour over the picture where k is 1."""
    k = np.broadcast_to(k, (H, W))[..., None]
    c += (colour - c) * k


def line(d, half, soft=0.0006):
    """1 within `half` metres of where d is 0."""
    return 1 - step(half - soft, half + soft, np.abs(d))


def strokes(paths, x0, y0, size, lean=0.0):
    """Distance in metres to lines drawn in a box one unit high, x along the board, y up in the picture."""
    out = np.full((H, W), 9.0, np.float32)
    for path in paths:
        for (ax, ay), (bx, by) in zip(path, path[1:]):
            a = np.array([x0 + (ax + lean * ay) * size, y0 - ay * size])
            b = np.array([x0 + (bx + lean * by) * size, y0 - by * size])
            d = b - a
            f = np.clip(((X - a[0]) * d[0] + (Y - a[1]) * d[1]) / max(d @ d, 1e-12), 0, 1)
            out = np.minimum(out, np.hypot(X - a[0] - f * d[0], Y - a[1] - f * d[1]))
    return out


def arc(cx, cy, rx, ry, a, b, n=14):
    return [(cx + rx * np.cos(np.radians(t)), cy + ry * np.sin(np.radians(t))) for t in np.linspace(a, b, n)]


S = arc(0.33, 0.75, 0.27, 0.25, 40, 270) + arc(0.33, 0.25, 0.27, 0.25, 90, -140)
LETTERS = {"S": ([S], 0.66), "U": ([[(0.06, 1), (0.06, 0.3)] + arc(0.33, 0.3, 0.27, 0.3, 180, 360) + [(0.60, 1)]], 0.66),
           "R": ([[(0.06, 0), (0.06, 1), (0.36, 1)] + arc(0.36, 0.74, 0.24, 0.26, 90, -90) + [(0.06, 0.48)], [(0.33, 0.48), (0.60, 0)]], 0.66),
           "F": ([[(0.06, 0), (0.06, 1), (0.56, 1)], [(0.06, 0.52), (0.48, 0.52)]], 0.56),
           "W": ([[(0.0, 1), (0.20, 0), (0.42, 0.8), (0.64, 0), (0.84, 1)]], 0.84), "A": ([[(0, 0), (0.31, 1), (0.62, 0)], [(0.12, 0.34), (0.50, 0.34)]], 0.62),
           "V": ([[(0, 1), (0.30, 0), (0.60, 1)]], 0.60), "E": ([[(0.54, 1), (0.06, 1), (0.06, 0), (0.54, 0)], [(0.06, 0.52), (0.46, 0.52)]], 0.56)}


def word(text, x0, y0, size, gap=0.24, lean=0.22):
    at, paths = 0.0, []
    for ch in text:
        p, w = LETTERS[ch]
        paths += [[(x + at, y) for x, y in q] for q in p]
        at += w + gap
    return strokes(paths, x0, y0, size, lean), (at - gap) * size


def emblem(cx, cy, r):
    """The ring with three waves that is on the boardshorts too."""
    px, py = X - cx, Y - cy
    ring = line(np.hypot(px, py) - r, 0.06 * r)
    k = ring
    for i in (-1, 0, 1):
        k = np.maximum(k, line(px - i * 0.48 * r - 0.20 * r * np.sin(py / r * 2.6), 0.10 * r) * (np.hypot(px, py) < r))
    return k


def strip(deck):
    A = girth(U[0], deck).astype(np.float32)[None, :]
    rail = np.maximum(A - np.abs(Y), 0)                             # from the rail, m
    # foam under clear glass: a little uneven, yellowed by the sun toward the rails
    c = np.ones((H, W, 3), np.float32) * CREAM
    c *= 1 + (0.012 * noise(0.40, 0.02, 1.6) + 0.006 * noise(0.004, 0.0009, 0.3))[..., None]
    c *= 1 - np.array((0.01, 0.035, 0.10), np.float32) * (0.5 * (1 - step(0, 0.05, rail)) + 0.25 * step(-0.5, 2, noise(0.6, 0.08)))[..., None]
    weave = np.sin(X * 2 * np.pi / 0.0026) * np.sin(Y * 2 * np.pi / 0.0026)
    c *= 1 + 0.010 * weave[..., None]
    h = 0.000010 * weave                                            # height, m
    rough = np.full((H, W), 0.13, np.float32) + 0.03 * step(-1, 2, noise(0.15, 0.004, 1.2))
    dry = np.zeros((H, W), np.float32)

    # colour in the resin: the nose, two bands, a pinline round the deck
    wave = 0.010 * np.cos(Y / 0.245 * 1.6)                          # the bands bow toward the nose
    along = U - wave
    grain = noise(0.02, 0.0010, 0.6)
    shade = np.broadcast_to(step(0.79, 1.0, U), (H, W))[..., None]
    lay(c, TEAL * (1.10 - 0.30 * shade) * (1 + 0.035 * noise(0.30, 0.010, 1.7) + 0.012 * grain)[..., None], step(0.7893, 0.7900, along))
    lay(c, CORAL * (1 + 0.03 * noise(0.2, 0.01)[..., None]), np.maximum(line(along - 0.740, 0.0120, 0.0003), line(along - 0.7745, 0.0048, 0.0003)))
    if deck:
        lay(c, TEAL * 0.8, line(rail - 0.044, 0.0016, 0.0004) * step(0.235, 0.236, U) * (1 - step(0.727, 0.728, along)))
    else:
        # sprayed rails, each droplet of paint to be seen where it fades
        fade = 1 - step(0.012, 0.062, rail + 0.010 * grain)
        lay(c, TEAL * (1 + 0.03 * noise(0.2, 0.02)[..., None]), fade * (1 - step(0.727, 0.7275, along)))

    # stringer: cedar, with a dark line of glue on both sides
    wood = noise(0.02, 0.0007, 0.8, 0.02)
    cedar = np.array((0.60, 0.42, 0.27), np.float32) * (1 + 0.13 * wood + 0.05 * noise(0.3, 0.02))[..., None]
    lay(c, np.array((0.36, 0.27, 0.19), np.float32), 0.75 * line(Y, 0.0033, 0.0006))
    lay(c, cedar, line(Y, 0.0024, 0.0005))

    if deck:
        lay(c, WHITE, 0.95 * emblem(0.868 * LENGTH, 0.0, 0.034))
        # leash plug
        px = np.hypot(X - 0.036 * LENGTH, Y)
        # dents of heels and knees in the soft foam
        for x, y, r, d in [(0.62, 0.03, 0.030, 1.0), (0.57, -0.05, 0.034, 0.9), (0.66, -0.02, 0.026, 0.7), (0.51, 0.06, 0.036, 0.8), (0.47, -0.08, 0.030, 0.6), (0.36, 0.05, 0.030, 0.7), (0.32, -0.04, 0.028, 0.8), (0.55, 0.10, 0.025, 0.6)]:
            h -= 0.0012 * d * np.exp(-((X - x * LENGTH) ** 2 / 1.7 + (Y - y) ** 2) / r ** 2)
        # wax: rubbed on in circles until it beads, thickest where the front foot goes; grey with sand in the hollows
        where = step(0.225, 0.250, U + 0.006 * noise(0.05, 0.004)) * (1 - step(0.700, 0.735, U + 0.012 * noise(0.06, 0.004))) * step(0.040, 0.066, rail + 0.010 * noise(0.05, 0.004))
        thick = where * step(-1.7, 0.5, noise(0.22, 0.015, 1.7))
        bead = step(-0.30, 1.1, noise(0.0066, 0.0030, 0.2)) * (0.75 + 0.25 * step(-1, 1, noise(0.02, 0.006, 0.5)))
        swirl = noise(0.03, 0.0016, 0.9, 0.35)
        lay(c, np.array((0.80, 0.77, 0.69), np.float32), 0.42 * thick * (1 - bead))
        lay(c, np.array((0.955, 0.950, 0.925), np.float32), 0.62 * thick * bead)
        lay(c, np.array((0.50, 0.45, 0.36), np.float32), thick * 0.75 * step(3.0, 3.5, noise(0.005, 0.0014, 0.0)))
        h += thick * (0.00065 * bead + 0.00005 * swirl)
        rough = rough + (0.50 + 0.05 * swirl - rough) * np.clip(1.3 * thick, 0, 1)
        dry = np.maximum(dry, thick)

        # foam rubber under the back foot: three pieces, cut into small blocks, the middle one ribbed
        edge = np.minimum(np.minimum(X - 0.032 * LENGTH, (0.215 + 0.014 * np.cos(Y / 0.17 * 1.5)) * LENGTH - X), np.minimum(0.80 * HALF, 0.165) - np.abs(Y))
        gap = np.abs(np.abs(Y) - 0.029)
        edge = np.minimum(edge, gap - 0.0012)
        pad = step(0.0, 0.0007, edge)
        p, q = (X + Y) / np.sqrt(2), (X - Y) / np.sqrt(2)
        pitch = 0.0078
        cut = lambda v, w: 1 - step(0.00045, 0.00105, np.abs((v / w + 0.5) % 1 - 0.5) * w)
        middle = np.abs(Y) < 0.029
        groove = np.where(middle, cut(Y, 0.0066), np.maximum(cut(p, pitch), cut(q, pitch))) * step(0.004, 0.0046, edge)
        rubber = np.where(middle[..., None], TEAL * 0.62, np.array((0.150, 0.158, 0.170), np.float32))
        rubber = rubber * (1 + 0.05 * noise(0.002, 0.0009, 0.0) + 0.10 * step(-0.5, 2, noise(0.12, 0.01)) - 0.45 * groove)[..., None]
        lay(c, np.array((0.35, 0.34, 0.32), np.float32), 0.5 * (1 - pad) * step(-0.0035, 0.0, edge))
        lay(c, rubber, pad)
        lay(c, np.array((0.72, 0.68, 0.58), np.float32), pad * np.clip(0.25 + groove, 0, 1) * 0.8 * step(2.7, 3.2, noise(0.004, 0.0012, 0.0)))   # sand
        h = h * (1 - pad) + pad * (0.0030 * step(0, 0.0035, edge) - 0.0011 * groove + 0.00003 * noise(0.002, 0.0009, 0.0))
        rough = rough + (0.80 - 0.08 * groove - rough) * pad
        dry = np.maximum(dry, pad * (0.95 - 0.35 * groove))

        cup = 1 - step(0.0128, 0.0134, px)
        lay(c, np.array((0.80, 0.80, 0.78), np.float32), cup)
        lay(c, np.array((0.07, 0.07, 0.07), np.float32), 1 - step(0.0095, 0.0100, px))
        lay(c, np.array((0.62, 0.63, 0.64), np.float32), line(Y - 0.0, 0.0014) * (px < 0.0098))
        h = h * (1 - cup) - 0.0025 * (1 - step(0.0085, 0.0105, px))
        rough, dry = rough + (0.3 - rough) * cup, dry * (1 - cup)
    else:
        d, long = word("SURFWAVE", 0.33 * LENGTH, 0.034, 0.072)
        lay(c, INK, line(d, 0.0058, 0.0004))
        lay(c, INK, 0.9 * emblem(0.33 * LENGTH - 0.060, -0.002, 0.036))
        # boxes the fins are screwed into (`fin_at` in rider.rs; the picture is seen from below, so its sides are swapped)
        for x, y in ((0.925 - 0.63, 0.118), (0.925 - 0.63, -0.118), (0.925 - 0.80, 0.0)):
            qx, qy = np.abs(X - x) - 0.052, np.abs(Y - y) - 0.0045
            d = np.hypot(np.maximum(qx, 0), np.maximum(qy, 0)) + np.minimum(np.maximum(qx, qy), 0) - 0.006
            box = 1 - step(-0.0003, 0.0003, d)
            lay(c, np.array((0.86, 0.87, 0.86), np.float32), box)
            lay(c, np.array((0.30, 0.31, 0.32), np.float32), line(d, 0.0004) * 0.6)
            for sx in (-0.024, 0.024):
                lay(c, np.array((0.35, 0.36, 0.37), np.float32), 1 - step(0.0026, 0.0031, np.hypot(X - x - sx, Y - y)))
            h -= 0.0003 * line(d, 0.0006)
        # shuffled up the sand now and then
        scratch = step(2.1, 3.0, noise(0.012, 0.0010, 0.5, 0.05)) * step(-0.3, 1.2, noise(0.4, 0.05))
        rough += 0.25 * scratch
        c *= 1 - 0.05 * scratch[..., None]

    # knocks along the rails, filled with resin and sanded; hair cracks that let in a little water
    for _ in range(5 if deck else 7):
        x, side, r = rng.uniform(0.1, 0.93), rng.choice((-1, 1)), rng.uniform(0.007, 0.014)
        y = side * (A[0, int(x * W)] - rng.uniform(0.004, 0.035))
        px, py = X - x * LENGTH, Y - y
        d = np.hypot(px / 1.5, py) + 0.0016 * np.sin(np.arctan2(py, px) * 3 + x * 90)
        mend = 1 - step(r, r + 0.0015, d)
        lay(c, np.array((0.90, 0.86, 0.75), np.float32), 0.50 * mend)
        lay(c, np.array((0.45, 0.40, 0.32), np.float32), 0.35 * line(d - r, 0.0004))
        rough = rough + (0.34 - rough) * mend * 0.8
    knocks = step(3.3, 3.8, noise(0.010, 0.0022, 0.3)) * (1 - step(0.01, 0.08, rail)) * (1 - dry)
    c *= 1 - 0.20 * knocks[..., None]
    h -= 0.00012 * knocks

    slope = np.stack([-np.gradient(h, DX, axis=1), np.gradient(h, DY, axis=0)], -1)     # as in glTF: up is toward the top of the picture
    shape = np.concatenate([np.clip(slope * 0.5 / 0.8 + 0.5, 0, 1), np.clip(rough, 0.05, 1)[..., None], dry[..., None]], -1)
    return c, shape


top, under = strip(True), strip(False)
for name, k in (("board.png", 0), ("board_shape.png", 1)):
    a = np.concatenate([top[k], under[k]])
    if k == 0:
        a = np.concatenate([a, np.ones((2 * H, W, 1), np.float32)], -1)
        a[..., :3] = np.clip(a[..., :3], 0, 1)
    a = np.clip(a * 255 + rng.random(a.shape[:2])[..., None] * (1 if k == 0 else 0.99), 0, 255).astype(np.uint8)
    im = Image.fromarray(a if k else a[..., :3])
    im.save(f"{sys.argv[1]}/{name}", optimize=True)
