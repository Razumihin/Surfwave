"""Skin, eyes, brows, lashes and hair."""
import os
import bpy
import numpy as np
import anatomy as an
import cast
import outfits
import shop
from mathutils import Vector
from human import DATA
from shop import fbm, noise, step

LOOK = cast.PEOPLE[an.WHO]["look"]


def side(p):
    return outfits.side(p)


def mark_mouth(o):
    """Part 9: inside the mouth, whatever has lips in front of it."""
    p, skin = shop.coords(o), shop.tree(o)
    q = p - an.EYE * [0, 1, 1]
    near = (np.abs(p[:, 0]) < 0.028) & (np.abs(q[:, 2] + 0.072) < 0.020) & (q[:, 1] > -0.045)
    inside = np.zeros(len(p), np.float32)
    for i in np.nonzero(near)[0]:
        inside[i] = 9 * (skin.ray_cast(Vector(p[i] + [0, 0.0015, 0]), Vector((0, 1, 0)), 0.1)[0] is not None)
    shop.mark(o, inside)


def skin_material(o):
    """MakeHuman's photographed skin, tanned, wetted, with pores raised from the photograph itself."""
    mark_mouth(o)
    m = shop.Map(o, shop.SIZE, [o])
    p = m.p
    src = shop.linear(shop.load(os.path.join(DATA, "skins", LOOK["skin"]))[..., :3])
    if shop.SIZE < len(src):
        src = shop.half(src)
    # pores and fine lines: whatever is darker than its surroundings lies deeper
    lum = src @ np.array([0.3, 0.55, 0.15])
    tone = np.log(np.maximum(lum, 0.004))
    pores = np.clip(blur_in(tone, m.on, 0.7) - blur_in(tone, m.on, 5), -0.35, 0.25)
    s = side(p)
    face = p[..., 2] > an.NECK[2] + 0.02
    # what clothes always cover is plain skin
    bare = outfits.shown_warm(p.reshape(-1, 3)).reshape(p.shape[:2])
    k = shop.blur(bare.astype(np.float32), 4)[..., None]
    ok = m.on & bare
    mean = src[ok].mean(0)
    c = src * k + mean * (1 - k)
    c = c * np.array(LOOK["tint"])
    # sun: shoulders, nose, cheekbones, forearms
    big = fbm(p, 5, 4, 1)
    up = step(-0.2, 0.9, m.n[..., 2])
    nose = np.exp(-(((s - np.array([0, an.EYE[1] + 0.03, an.EYE[2] - 0.035])) / np.array([0.055, 0.05, 0.022])) ** 2).sum(-1))
    burn = np.clip(0.30 * up * (p[..., 2] > an.CHEST[2]) + 0.55 * nose + 0.12 * big, 0, 1)[..., None]
    c = c * (1 - burn * np.array([0.10, 0.26, 0.30]))
    freckle = step(0.55, 0.75, noise(p, 330, 4)) * step(0.0, 0.5, noise(p, 90, 5) + 0.3) * np.clip(1.1 * nose + 0.25 * up * (s[..., 2] > an.CHEST[2]), 0, 1)
    c = c * (1 - LOOK["freckles"] * freckle[..., None] * np.array([0.35, 0.50, 0.60]))
    h = 0.00045 * pores + 0.00005 * noise(p, 700, 6)
    if LOOK["stubble"]:
        jaw = beard(p)
        dots = step(0.0, 0.7, noise(p, 1 / max(0.0009, 1.3 * m.texel), 7))
        g = (LOOK["stubble"] * jaw * (0.65 + 0.35 * dots))[..., None]
        c = c + (np.array(LOOK["hair"]) * 0.5 - c) * g
        h = h + 0.00010 * jaw * dots
    # wet skin shines; the forehead, nose and lips most
    lips = np.exp(-(((s - np.array([0, an.EYE[1] + 0.02, an.EYE[2] - 0.070])) / np.array([0.028, 0.03, 0.012])) ** 2).sum(-1))
    rough = 0.56 - 0.07 * nose - 0.10 * lips + 0.06 * big - 0.05 * up
    drops = step(0.62, 0.80, noise(p, 160, 8)) * step(0.1, 0.5, noise(p, 28, 9)) * (~face)
    rough = rough - 0.25 * drops
    h = h + 0.00020 * drops
    inside = np.clip(2.5 * shop.blur((m.part > 4).astype(np.float32), 1.6), 0, 1)     # and the line where the lips meet
    c = c + (np.array([0.020, 0.006, 0.005]) - c) * inside[..., None]          # no light gets in there
    rough = rough + inside
    m.ao = 0.35 + 0.65 * m.ao          # light goes round inside skin
    return shop.finish("Skin", m, c, np.clip(rough, 0.12, 1).astype(np.float32), h, spec=0.42)


def blur_in(a, on, r):
    k = shop.blur(on.astype(np.float32), r)
    return shop.blur(np.where(on, a, 0), r) / np.maximum(k, 1e-3)


def beard(p):
    """Where a man's stubble grows: jaw, chin, upper lip."""
    s = side(p)
    y, z = s[..., 1] - an.EYE[1], s[..., 2] - an.EYE[2]
    low = step(-0.045, -0.075, z + 0.25 * np.minimum(y + 0.03, 0) + 0.10 * (0.05 - s[..., 0])) * step(-0.165, -0.130, z)
    front = step(-0.105, -0.075, y)
    lip = np.exp(-((z + 0.057) / 0.007) ** 2) * (s[..., 0] < 0.030) * (y > 0)
    mouth = np.exp(-((z + 0.071) / 0.0075) ** 2 - (s[..., 0] / 0.026) ** 4) * (y > -0.01)
    return np.clip(np.maximum(low * front, lip) - 1.3 * mouth, 0, 1)


def worn(name, path, names, material):
    """All of it rides on the head."""
    p, uv, faces, _ = an.H.wear(os.path.join(DATA, path))
    k = np.zeros((len(p), len(names)))
    k[:, names.index("head")] = 1
    o = shop.mesh(name, p, faces, uv, names, k)
    o.data.materials.append(material)
    return o


def cards(name, file, tint, rough, spec, gain=1.0, deep=None, clear=()):
    """Hair, brows and lashes: strips with strands painted on them. Colour from the picture's own light and dark."""
    a = shop.load(os.path.join(DATA, file))
    if not name.startswith("Hair"):
        a = shop.half(a)
    c, alpha = shop.linear(a[..., :3]), a[..., 3]
    alpha = alpha * step(0.10, 0.45 if name.startswith("Hair") else 0.25, alpha)     # smudges too faint to be strands
    alpha[:4] = alpha[-4:] = 0
    alpha[:, :4] = alpha[:, -4:] = 0
    if name != "Lashes":                # stray strokes far from the rest
        alpha = alpha * step(*LOOK.get("stray", (0.03, 0.12)), shop.blur(alpha, 14))
    lum = c @ np.array([0.3, 0.55, 0.15])
    on = alpha > 0.5
    lum = lum / max(float(np.median(lum[on])), 1e-4)
    v = np.clip(lum, 0, 3) ** LOOK.get("contrast", 0.75)
    col = np.array(tint) * np.minimum(v, 2.2)[..., None]
    if deep is not None:                # darker at the roots, bleached toward the ends
        col = col * deep(a.shape[:2])[..., None]
    out = np.concatenate([shop.srgb(col), np.clip(alpha * gain, 0, 1)[..., None]], -1).astype(np.float32)
    # fill the empty parts with hair colour, or edges turn pale at a distance
    for u0, u1, v0, v1 in clear:
        h, w = alpha.shape
        out[int(v0 * h):int(v1 * h), int(u0 * w):int(u1 * w), 3] = 0
    fill = shop.srgb(np.array(tint) * 0.8)
    out[alpha < 0.02, :3] = fill
    normal = None
    if name.startswith("Hair"):
        h = shop.blur(np.log(np.maximum(lum, 0.05)), 1.0)
        gx, gy = (np.roll(h, -1, 1) - np.roll(h, 1, 1)) * 0.9, (np.roll(h, -1, 0) - np.roll(h, 1, 0)) * 0.9
        n = np.stack([-gx, -gy, np.ones_like(h)], -1)
        n = shop.half(n)
        normal = shop.picture(name + "_normal", (n / np.linalg.norm(n, axis=-1, keepdims=True) * 0.5 + 0.5).astype(np.float32), True)
    m = shop.material(name, shop.picture(name + "_color", out), normal, rough=rough, spec=spec, alpha=True)
    m.use_backface_culling = False
    return m


def eye_picture():
    """The iris in its own colour, the white of the eye less than white."""
    a = shop.load(os.path.join(DATA, "eyes/materials", LOOK["eyes"]))
    c = shop.linear(a[..., :3])
    lum = c.mean(-1)
    white = step(0.30, 0.12, (c.max(-1) - c.min(-1)) / np.maximum(c.max(-1), 1e-3)) * step(0.10, 0.35, lum)
    iris = np.array(LOOK["iris"]) * (np.minimum(lum / LOOK.get("iris_light", 0.12), 3))[..., None]
    c = iris * (1 - white[..., None]) + c * np.array([0.95, 0.84, 0.74]) * white[..., None]
    a[..., :3] = shop.srgb(c)
    return shop.picture("eyes", a.astype(np.float32))


def head_things(names):
    """Eyes, lashes, brows; hair for warm water only: in cold water it is under the hood."""
    eye = shop.material("Eyes", eye_picture(), rough=0.22, spec=0.25, alpha=LOOK.get("cornea", True))
    out = [worn("Eyes", "eyes/high-poly/high-poly.mhclo", names, eye)]
    left = shop.coords(out[0])[:, 0] < 0
    k = np.zeros((len(left), len(names)))
    k[left, names.index("eye.L")] = k[~left, names.index("eye.R")] = 1
    shop.dress(out[0], names, k)
    dark = np.array(LOOK["hair"]) * LOOK["brow_shade"]
    for n, kind, name in (("Lashes", "eyelashes", LOOK["lashes"]), ("Brows", "eyebrows", LOOK["brows"])):
        png = f"{kind}/{name}/{name}.png"
        out.append(worn(n, f"{kind}/{name}/{name}.mhclo", names, cards(n, png, dark * (0.35 if n == "Lashes" else 1), 0.6, 0.2)))
    hair = LOOK["style"]
    folder = os.path.join(DATA, "hair", hair)
    png = next(f for f in sorted(os.listdir(folder)) if f.endswith("diffuse.png"))
    out.append(worn("Hair_warm", f"hair/{hair}/{hair}.mhclo", names, cards("Hair", f"hair/{hair}/{png}", LOOK["hair"], 0.42, 0.35, 1.15, clear=LOOK.get("clear", ()))))
    return out
