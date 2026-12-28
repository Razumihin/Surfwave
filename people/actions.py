"""The surfer's actions, keyed pose by pose on the handles of the rig.

Space: the board's own, metres. +y nose, +x the surfer's right, z up; `deck(x, y)` is its surface.
The game plays them by *what is happening*, not by a clock:

    paddle        loop, one turn = a pull with each arm; right arm enters the water at frame 0 + half a turn
    glide         loop, lying and holding the rails
    sit_down      0 = lying .. 1 = sitting astride (played backwards to lie down)
    sit           loop, waiting for a set
    duck_dive     0 = lying .. 1 = under the wave
    pop_up        0 = lying .. 1 = in the riding stance, over POP_UP seconds
    ride          loop, relaxed riding stance with small shifts of weight
    crouch        0 = the stance .. 1 = as low as it goes
    trim          0 = neutral crouch .. 1 = small and low for speed (difference)
    carve_left, carve_right    0 = neutral crouch .. 1 = full turn (used as a difference from frame 0)
    pump          0 = neutral crouch .. 1 = springing up out of it (difference)
    tube          0 = neutral crouch .. 1 = tucked under the lip (difference)
    fall_off      0 = just lost it, arms up .. 1 = about to hit the water
    wipeout       loop, tumbling under water
    tread         loop, treading water with the head out

The poses are written for one figure (`Figure` below) and fitted to each person: feet stay where they are put on
the deck, legs and arms reach as far for their length, palms and soles rest on the board.

To change one by hand open man.blend or woman.blend, pick it in the Action editor, move the handles, then run
export.py. (Running build.py again would replace it with what is written here.)
"""
import math
import bpy
import numpy as np
from mathutils import Matrix, Quaternion, Vector
import anatomy as an

FPS = 30
SIDES = (".L", ".R")


# How a hand is held. Fingers from index to little: how far each joint is bent (root, middle, end; 0 = straight);
# spread (0 = side by side, 1 = as built, 2 = wide); thumb: toward the index, away from the palm, bend of its two joints.
HANDS = {
    "ease": (((.17, .30, .15), (.25, .41, .21), (.32, .48, .25), (.37, .52, .28)), 0.85, (.08, .02, .14, .24)),
    "loose": (((.09, .22, .11), (.19, .35, .18), (.29, .45, .23), (.36, .55, .30)), 1.05, (-.02, .10, .10, .18)),
    "lead": (((.00, .13, .07), (.07, .20, .10), (.14, .28, .14), (.17, .34, .18)), 1.15, (-.06, .12, .06, .12)),
    "trail": (((.07, .18, .09), (.12, .26, .13), (.20, .34, .17), (.20, .42, .21)), 1.35, (-.12, .10, .08, .15)),
    "flat": (((-.02, .04, .02), (-.02, .05, .03), (-.02, .06, .03), (-.02, .07, .04)), 1.45, (-.05, .82, -.08, -.10)),
    "cup": (((.15, .17, .09), (.18, .18, .10), (.18, .18, .10), (.14, .17, .09)), 0.10, (.13, .02, .06, .10)),
    "drip": (((.20, .32, .16), (.27, .40, .20), (.33, .44, .22), (.36, .48, .25)), 0.45, (.10, .02, .10, .20)),
    "rest": (((.16, .26, .12), (.20, .31, .15), (.23, .34, .17), (.24, .38, .20)), 0.95, (.02, .08, .10, .16)),
    "open": (((-.06, .17, .09), (.02, .26, .13), (.10, .33, .16), (.04, .40, .20)), 1.75, (-.22, .16, .05, .14)),
}


def vec(*a):
    return Vector(a)


def frame(up, face):
    """Rotation taking z to `up` and y as near as possible to `face`."""
    u = Vector(up).normalized()
    f = Vector(face)
    f = (f - u * f.dot(u)).normalized()
    r = f.cross(u)
    return Matrix((r, f, u)).transposed()


def lean(yaw, tip, toward=None, roll=0.0):
    """Trunk facing `yaw` (0 = nose, + = right), tipped by `tip` toward `toward` (default: where it faces)."""
    f = vec(math.sin(yaw), math.cos(yaw), 0)
    t = f if toward is None else vec(math.sin(toward), math.cos(toward), 0)
    ax = vec(0, 0, 1).cross(t)
    m = Matrix.Rotation(tip, 3, ax) @ frame((0, 0, 1), f)
    return Matrix.Rotation(roll, 3, f) @ m


def lying(rise, roll=0.0, yaw=0.0):
    """Trunk face down, head end lifted by `rise`; roll > 0 lifts the right shoulder."""
    m = frame((0, math.cos(rise), math.sin(rise)), (0, math.sin(rise), -math.cos(rise)))
    return Matrix.Rotation(yaw, 3, "Z") @ Matrix.Rotation(-roll, 3, "Y") @ m


class Pose:
    """Everything a key holds. Hands: (wrist, fingers, palm, elbow, one of HANDS);
    fingers is where they point, or ("hang", bend, sideways) to follow the forearm. Feet: (ankle, toes, up, knee, toe bend)."""

    def __init__(self, hips, pelvis, spine, chest, neck, head, hands, feet, shrug=(0, 0), gaze=(0, 0)):
        self.hips, self.trunk = Vector(hips), [pelvis, spine, chest, neck, head]
        self.hands, self.feet, self.shrug, self.gaze = [list(h) for h in hands], [list(f) for f in feet], list(shrug), gaze

    @property
    def stands(self):
        """Feet flat on the deck."""
        return all(Vector(f[2]).normalized().z > 0.999 for f in self.feet)

    def but(self, **k):
        p = Pose(self.hips, *self.trunk, self.hands, self.feet, self.shrug, self.gaze)
        names = ("pelvis", "spine", "chest", "neck", "head")
        for n, v in k.items():
            if n in names:
                p.trunk[names.index(n)] = v
            elif n in ("left", "right"):
                p.hands[n == "right"] = list(v)
            elif n in ("lfoot", "rfoot"):
                p.feet[n == "rfoot"] = list(v)
            elif n == "hips":
                p.hips = Vector(v)
            else:
                setattr(p, n, v)
        return p


class Figure:
    """The proportions the poses below were written for."""
    PELVIS, SPINE, CHEST, NECK = vec(0, 0, 0.97), vec(0, -0.01, 1.10), vec(0, -0.015, 1.27), vec(0, -0.015, 1.49)
    HIP, SHOULDER = vec(0.092, 0, 0.93), vec(0.180, -0.015, 1.43)
    ARM, LEG = 0.55, 0.845
    SOLE, PALM = 0.083, 0.025
    BELLY = 0.108       # pelvis to the front of the body


# spread of each finger that counts as 1 in HANDS
SPREAD = {"index": 0.095, "middle": 0.010, "ring": -0.075, "little": -0.160}


def fitted(p):
    """A pose moved over to this person."""
    q = p.but()
    arm, leg = an.ARM / Figure.ARM, an.LEG / Figure.LEG
    # standing height follows the legs, lying height does not
    tall = 0 if any(h[4] == "flat" for h in p.hands) else min(max((p.hips.z - 0.2) / 0.4, 0), 1)
    q.hips = vec(p.hips.x, p.hips.y, p.hips.z * (1 + (leg - 1) * tall))

    def places(hips, fig):
        """Hip and shoulder of the right and left side."""
        at, joints = Vector(hips), [Vector(j) for j in (fig.PELVIS, fig.SPINE, fig.CHEST)]
        for i in (1, 2):
            at = at + p.trunk[i - 1] @ (joints[i] - joints[i - 1])
        flip = lambda v, s: vec(v[0] * s, v[1], v[2])
        return ([Vector(hips) + p.trunk[0] @ (flip(fig.HIP, s) - joints[0]) for s in (-1, 1)],
                [at + p.trunk[2] @ (flip(fig.SHOULDER, s) - joints[2]) for s in (-1, 1)])
    (h0, s0), (h1, s1) = places(p.hips, Figure), places(q.hips, an)
    for k in (0, 1):
        w = Vector(p.hands[k][0])
        if p.hands[k][4] == "flat":
            y = s1[k].y + (w.y - s0[k].y) * arm
            q.hands[k][0] = vec(w.x, y, deck(w.x, y + 0.06) + (w.z - deck(w.x, w.y + 0.06)) + an.PALM - Figure.PALM)
        elif p.hands[k][4] == "rest":
            q.hands[k][0] = h1[k] + (w - h0[k]) * leg
        else:
            at = s1[k] + (w - s0[k]) * arm
            if p.hips.z < 0.2:          # lying down, the water is as deep for short arms as for long ones
                at.z += (w.z - at.z) * 0.8
                reach = at - s1[k]
                at = s1[k] + reach * min(1, 0.985 * an.ARM / reach.length)
            q.hands[k][0] = at
        a = Vector(p.feet[k][0])
        q.feet[k][0] = a + vec(0, 0, an.SOLE - Figure.SOLE) if p.stands else h1[k] + (a - h0[k]) * leg
    return q


def mirrored(v, sign):
    return vec(sign * v[0], v[1], v[2])


class Keyer:
    def __init__(self, rig):
        self.rig = rig
        self.rest = {b.name: b.matrix_local.copy() for b in rig.data.bones}
        self.last = {}

    def head(self, n):
        return self.rest[n].to_translation()

    def turn(self, name, m, f):
        """Key the bone so that relative to its parent it is turned by m (in rest space)."""
        r = self.rest[name].to_3x3()
        q = (r.inverted() @ m @ r).to_quaternion()
        if name in self.last and self.last[name].dot(q) < 0:
            q.negate()
        self.last[name] = q
        b = self.rig.pose.bones[name]
        b.rotation_quaternion = q
        b.keyframe_insert("rotation_quaternion", frame=f, group=name)

    def move(self, name, p, f):
        b = self.rig.pose.bones[name]
        b.location = self.rest[name].to_3x3().inverted() @ (Vector(p) - self.head(name))
        b.keyframe_insert("location", frame=f, group=name)

    def key(self, f, p):
        p = fitted(p)
        chain = ("pelvis", "spine", "chest", "neck", "head")
        self.move("pelvis", p.hips, f)
        at, parent = Vector(p.hips), Matrix.Identity(3)
        pos = {}
        for i, n in enumerate(chain):
            if i:
                at = at + parent @ (self.head(n) - self.head(chain[i - 1]))
            self.turn(n, parent.inverted() @ p.trunk[i], f)
            parent, pos[n] = p.trunk[i], at
        chest, pelvis = p.trunk[2], p.trunk[0]
        for k, s in enumerate(SIDES):
            sign = (-1, 1)[k]
            self.turn("eye" + s, Matrix.Rotation(-p.gaze[0], 3, "Z") @ Matrix.Rotation(p.gaze[1], 3, "X"), f)
            # --- arm: the collar bone gives way toward where the hand goes
            wrist, fingers, palm, elbow, curl = p.hands[k]
            wrist = Vector(wrist)
            socket = pos["chest"] + chest @ (self.head("upper_arm" + s) - self.head("chest"))
            d = chest.inverted() @ (wrist - socket)
            far = min(d.length / 0.5, 1.1)
            d.normalize()
            up = max(d.z + 0.35, 0) * 0.34 * far + p.shrug[k]
            fwd = d.y * 0.26 * far
            clav = Matrix.Rotation(-sign * up, 3, "Y") @ Matrix.Rotation(sign * fwd, 3, "Z")
            self.turn("clavicle" + s, clav, f)
            c0 = pos["chest"] + chest @ (self.head("clavicle" + s) - self.head("chest"))
            socket = c0 + chest @ clav @ (self.head("upper_arm" + s) - self.head("clavicle" + s))
            d_rest, p_rest = mirrored(an.D, sign), mirrored(an.P, sign)
            rest = Matrix((d_rest, p_rest, d_rest.cross(p_rest))).transposed()
            pa = Vector(palm)
            if fingers[0] == "hang":
                # carry on from the forearm: bent toward the palm by the first angle, toward the thumb by the second
                pole = (socket + wrist) / 2 + Vector(elbow).normalized() * 0.6 - socket
                line = wrist - socket
                far = min(line.length, an.UPPER + an.FORE - 0.002)
                line.normalize()
                out = (pole - line * pole.dot(line)).normalized()
                along = (an.UPPER ** 2 - an.FORE ** 2 + far ** 2) / (2 * far)
                bone = (line * far - line * along - out * math.sqrt(max(an.UPPER ** 2 - along ** 2, 0))).normalized()
                pa = (pa - bone * pa.dot(bone)).normalized()
                th = pa.cross(bone) * sign
                fi = bone * math.cos(fingers[1]) * math.cos(fingers[2]) + pa * math.sin(fingers[1]) + th * math.sin(fingers[2])
                fi.normalize()
            else:
                fi = Vector(fingers).normalized()
            pa = (pa - fi * pa.dot(fi)).normalized()
            self.turn("ctrl_hand" + s, Matrix((fi, pa, fi.cross(pa))).transposed() @ rest.transposed(), f)
            self.move("ctrl_hand" + s, wrist, f)
            self.move("ctrl_elbow" + s, (socket + wrist) / 2 + Vector(elbow).normalized() * 0.6, f)
            self.curl(s, sign, curl, f)
            # --- leg
            ankle, toes, up_, knee, bend = p.feet[k]
            ankle = Vector(ankle)
            hip = p.hips + pelvis @ (self.head("thigh" + s) - self.head("pelvis"))
            self.turn("ctrl_foot" + s, frame(up_, toes) @ frame((0, 0, 1), mirrored(an.FOOT, sign)).transposed(), f)
            self.move("ctrl_foot" + s, ankle, f)
            self.move("ctrl_knee" + s, (hip + ankle) / 2 + Vector(knee).normalized() * 0.6, f)
            self.turn("toe" + s, Matrix.Rotation(bend, 3, "X"), f)

    def curl(self, s, sign, style, f):
        """Set the fingers to one of HANDS."""
        fingers, spread, (toward, lift, bend2, bend3) = HANDS[style]
        d, pal, th = (mirrored(v, sign) for v in (an.D, an.P, an.F))
        for n, angles in zip(an.NAMES, fingers):
            bends, side = an.REST[n]
            for j, a in enumerate(angles):
                m = Matrix.Rotation(a - bends[j], 3, d.cross(pal))
                if j == 0:
                    m = Matrix.Rotation(SPREAD[n] * spread - side, 3, d.cross(th)) @ m
                self.turn(f"{n}{j + 1}{s}", m, f)
        t = an.JOINTS["thumb"]
        lies = [mirrored(an.unit(b - a), sign) for a, b in zip(t, t[1:])]
        # as if it were built relaxed along the hand
        ease = lies[0].rotation_difference((d * 0.79 + th * 0.53 + pal * 0.32).normalized()).to_matrix()
        self.turn("thumb1" + s, Matrix.Rotation(lift, 3, pal.cross(th)) @ Matrix.Rotation(toward, 3, th.cross(d)) @ ease, f)
        close = d.cross(pal * 0.6 - th * 0.8)
        self.turn("thumb2" + s, Matrix.Rotation(bend2, 3, close), f)
        self.turn("thumb3" + s, Matrix.Rotation(bend3, 3, close), f)


def new_action(rig, name, last, loop):
    a = bpy.data.actions.new(name)
    a.use_fake_user = True
    a.use_frame_range = True
    a.frame_start, a.frame_end = 0, last
    a.use_cyclic = loop
    rig.animation_data_create()
    rig.animation_data.action = a
    for b in rig.pose.bones:
        b.location, b.rotation_quaternion = (0, 0, 0), (1, 0, 0, 0)
    return a


def curves(a):
    """The curves of an action, wherever this Blender keeps them (since 5.0 in a bag for each slot)."""
    if hasattr(a, "fcurves"):
        return a.fcurves
    return [c for l in a.layers for s in l.strips for b in s.channelbags for c in b.fcurves]


def play(k, name, last, keys, loop=False):
    """keys: (phase 0..1, pose)."""
    a = new_action(k.rig, name, last, loop)
    k.last = {}
    if loop:
        # a turn before and after, so the curve runs smoothly through the seam
        keys = [(t - 1, p) for t, p in keys] + keys + [(t + 1, p) for t, p in keys]
    for t, p in keys:
        k.key(t * last, p)
    for c in curves(a):
        for q in c.keyframe_points:
            q.interpolation = "BEZIER"
            q.handle_left_type = q.handle_right_type = "AUTO" if loop else "AUTO_CLAMPED"
        c.update()
    return a


def mix(a, b, t):
    return a + (b - a) * t


# --- lying -------------------------------------------------------------------------------------------

def deck(x, y):
    """Height of the deck: the hull of rider.rs, seen from the rider (who stands 25 mm above its origin)."""
    t = y / 1.85 + 0.5
    nose = max(1 - max((t - .47) / .53, 0) ** 2.35, 0) ** .8
    half = 0.245 * nose * (.4 + .6 * (1 - (1 - min(t / .47, 1)) ** 2))
    rocker = .125 * max((t - .42) / .58, 0) ** 2.6 + .045 * max((.42 - t) / .42, 0) ** 2.2
    foil = 0.060 * max(1 - abs(2 * t - .95) ** 3.2, .10) ** .55
    side = min(abs(x) / half, 1) ** (1 / .62)
    return rocker + (0.35 + 0.65 * math.sqrt(1 - side * side) ** .75) * foil - 0.025


def foot_back(s, kick=0.0, spread=0.0):
    """Lying: toes point back, soles up."""
    return [(s * (0.095 + spread), -1.165, 0.125 + kick), (s * 0.10, -1, -0.12 + kick * 2), (0, -0.12, -1), (s * 0.12, 0.05, -1), 0.0]


PALM = 0.025           # wrist above whatever the hand lies on


def grip(s, y=0.20, x=0.205, up=0.0):
    """Hand flat on the deck by the rail."""
    return [(s * x, y, deck(x, y + 0.08) + PALM + up), (s * -0.10, 1, 0.02), (0, 0, -1), (s * 0.55, -0.50, 0.75), "flat"]


def glide_pose(breath=0.0, turn=0.0):
    return Pose((0, -0.300, 0.138), lying(0.02), lying(0.16 + 0.01 * breath), lying(0.36 + 0.02 * breath), lying(0.86),
                frame((0.03 * turn, -0.10, 1), (0.5 * turn, 1, -0.06)), [grip(-1), grip(1)], [foot_back(-1), foot_back(1)])


def paddle_pose(t):
    """t: 0..1; the left arm is at place t of its stroke, the right half a turn away."""
    # place, wrist (out, along, up), fingers, palm, elbow
    stroke = [
        (0.000, (0.175, 0.690, 0.050), (0.05, 0.90, -0.42), (0.05, -0.35, -0.93), (0.70, -0.2, 0.75), "cup"),
        (0.125, (0.225, 0.600, -0.110), (0.00, 0.55, -0.84), (0.05, -0.84, -0.55), (0.85, 0.0, 0.55), "cup"),
        (0.250, (0.265, 0.390, -0.235), (-0.12, 0.10, -1.0), (0.10, -1.0, -0.05), (0.90, -0.1, 0.40), "cup"),
        (0.375, (0.280, 0.110, -0.255), (-0.08, -0.25, -0.97), (0.10, -0.97, 0.25), (0.80, -0.5, 0.35), "cup"),
        (0.500, (0.300, -0.160, -0.110), (0.02, -0.72, -0.69), (0.25, -0.66, 0.70), (0.55, -0.6, 0.65), "drip"),
        (0.625, (0.370, -0.120, 0.110), (0.10, -0.45, -0.89), (-0.10, -0.89, 0.45), (0.45, -0.3, 0.90), "drip"),
        (0.750, (0.440, 0.180, 0.235), (0.05, 0.30, -0.95), (-0.15, -0.95, -0.30), (0.55, -0.15, 0.90), "drip"),
        (0.875, (0.320, 0.510, 0.185), (-0.10, 0.85, -0.52), (0.00, -0.52, -0.85), (0.70, -0.2, 0.75), "cup"),
    ]

    def hand(place, s):
        # keys are evenly spaced, so the nearest is exact
        _, w, fi, pa, el, c = stroke[round(place * 8) % 8]
        flip = lambda v: (v[0] * s, v[1], v[2])
        return [flip(w), flip(fi), flip(pa), flip(el), c]
    a = t * 2 * math.pi
    # a pulling arm drags its shoulder down and forward, the other lifts clear
    roll = 0.26 * math.sin(a)      # left pulls first: right shoulder up
    reach = 0.10 * math.cos(a)     # shoulder girdle turns toward the reaching arm
    kick = 0.035 * math.sin(a)
    return Pose((0, -0.300, 0.140), lying(0.03, 0.06 * math.sin(a)), lying(0.18, 0.12 * math.sin(a), -reach * 0.4), lying(0.40, roll, -reach),
                lying(0.86, roll * 0.5, -reach * 0.5), frame((0.05 * math.sin(a), -0.10, 1), (0.05 * math.sin(a), 1, -0.05)),
                [hand(t % 1, -1), hand((t + 0.5) % 1, 1)], [foot_back(-1, kick), foot_back(1, -kick)])


# --- sitting -----------------------------------------------------------------------------------------

def sit_foot(s, along=0.0, up=0.0):
    return [(s * 0.345, -0.050 + along, -0.345 + up), (s * 0.30, 1, -0.45), (0, 0.45, 1), (s * 0.70, 1.0, 0.45), 0.0]


def thigh_hand(s, y=-0.085, turn=0.35):
    return [(s * 0.225, y, 0.205), (s * turn, 1, -0.35), (s * 0.05, -0.32, -1), (s * 1.0, -0.65, 0.05), "rest"]


def sit_pose(look=0.0, sway=0.0, slump=0.0):
    f = lambda tip, yaw: Matrix.Rotation(0.03 * sway, 3, "Y") @ lean(yaw, tip)
    return Pose((0.010 * sway, -0.345, 0.140), f(-0.16, 0), f(0.05 + slump, look * 0.12), f(0.24 + slump, look * 0.30),
                f(0.22 + slump * 0.4, look * 0.62), lean(look, 0.03, roll=-0.03 * sway), [thigh_hand(-1), thigh_hand(1)], [sit_foot(-1), sit_foot(1)])


# --- riding ------------------------------------------------------------------------------------------

SOLE = 0.083           # ankle above the sole
LEFT_ANKLE, RIGHT_ANKLE = (-0.035, 0.300, deck(0.02, 0.32) + SOLE), (-0.045, -0.460, deck(0.02, -0.45) + SOLE)
LEFT_TOES, RIGHT_TOES = (0.86, 0.50, 0.0), (0.985, 0.17, 0.0)


def planted(lk=(0.80, 0.55, 0.0), rk=(0.75, 0.42, 0.0)):
    return [[LEFT_ANKLE, LEFT_TOES, (0, 0, 1), lk, 0.0], [RIGHT_ANKLE, RIGHT_TOES, (0, 0, 1), rk, 0.0]]


def ride_pose(c, sway=0.0, arms=0.0):
    """c: 0 = relaxed and tall, 1 = as low as it goes. Folded at the hips over a straight back, eyes down the line; the
    leading hand low and ahead, the other out behind (after footage of Pipeline). arms: the back one swings up."""
    e = c * c * (3 - 2 * c)
    hips = (mix(-0.105, -0.225, c), mix(-0.105, -0.155, c) + 0.015 * sway, mix(0.815, 0.485, c))
    tip = lambda a, b: mix(a, b, c)
    trunk = [lean(1.08, tip(0.34, 0.80), 1.12), lean(0.92, tip(0.38, 0.88), 1.05), lean(0.70 - 0.06 * sway + 0.10 * arms, tip(0.36, 0.86), 0.95),
             lean(0.38, tip(0.12, 0.34), 0.7), lean(0.06, tip(0.02, 0.06), 0.2)]
    z = hips[2]
    left = [(mix(0.130, 0.210, c), mix(0.500, 0.555, c) + 0.02 * sway, z + mix(0.150, 0.085, c) - 0.05 * arms), ("hang", 0.10, 0.0), (0.40, -0.20, -0.90),
            (-0.35, -0.15, -0.90), "lead"]
    right = [(mix(0.230, 0.200, c) + 0.05 * arms, mix(-0.520, -0.610, c) + 0.03 * max(arms, 0), z + mix(0.250, 0.250, c) + 0.26 * arms), ("hang", 0.10, 0.0), (0.45, 0.25, -0.86),
             (-0.25, -0.35, -0.90), "trail"]
    return Pose(hips, *trunk, [left, right], planted((0.78, 0.60, 0.10 + 0.3 * c), (0.72, 0.42 + 0.34 * e, 0.10 + 0.2 * c)))


NEUTRAL = 0.42


def build(rig):
    bpy.context.scene.render.fps = FPS
    k = Keyer(rig)
    g = glide_pose()

    play(k, "paddle", 32, [(i / 8, paddle_pose(i / 8)) for i in range(8)], True)
    play(k, "glide", 90, [(0, g), (0.45, glide_pose(1, 0.10)), (0.75, glide_pose(0.2, -0.08))], True)

    # --- lying to sitting: press up, slide the hips back, let the knees fall either side
    s = sit_pose()
    press = g.but(hips=(0, -0.330, 0.165), pelvis=lying(0.12), spine=lying(0.42), chest=lying(0.74), neck=lying(1.10),
                  left=grip(-1, 0.13), right=grip(1, 0.13), lfoot=[(-0.17, -1.10, 0.02), (-0.2, -1, -0.5), (0, -0.4, -1), (-0.6, 0.1, -0.8), 0],
                  rfoot=[(0.17, -1.10, 0.02), (0.2, -1, -0.5), (0, -0.4, -1), (0.6, 0.1, -0.8), 0])
    slide = Pose((0, -0.395, 0.190), lean(0, 1.00), lean(0, 0.80), lean(0, 0.70), lean(0, 0.40), lean(0, 0.10),
                 [[(-0.185, 0.060, deck(0.185, 0.14) + PALM), (0.1, 1, 0.03), (0, 0, -1), (-0.8, -0.6, 0.3), "flat"], [(0.185, 0.060, deck(0.185, 0.14) + PALM), (-0.1, 1, 0.03), (0, 0, -1), (0.8, -0.6, 0.3), "flat"]],
                 [[(-0.330, -0.640, -0.220), (-0.3, 0.35, -0.9), (-0.1, 0.9, 0.35), (-0.9, 0.7, 0.1), 0], [(0.330, -0.640, -0.220), (0.3, 0.35, -0.9), (0.1, 0.9, 0.35), (0.9, 0.7, 0.1), 0]])
    play(k, "sit_down", 30, [(0, g), (0.26, press), (0.60, slide), (1, s)])

    # --- waiting: eyes along the horizon, a hand trailing in the water, a stretch of the back
    dip = [(0.330, -0.270, 0.085), (0.20, 0.30, -0.93), (-0.10, -0.93, -0.32), (0.6, -0.8, 0.1), "rest"]
    dip2 = [(0.350, -0.190, 0.080), (0.22, 0.45, -0.86), (-0.25, -0.84, -0.48), (0.7, -0.7, 0.1), "loose"]
    wipe = [(0.075, -0.150, 0.735), (-0.45, 0.05, 0.89), (0.10, -1.0, 0.10), (0.9, 0.3, -0.5), "ease"]
    back = [(0.130, -0.330, 0.790), (-0.55, -0.55, 0.62), (-0.50, -0.20, -0.85), (0.9, 0.3, 0.1), "ease"]
    play(k, "sit", 420, [(0, s), (0.13, sit_pose(0.45, 0.4)), (0.27, sit_pose(0.50, 0.6, 0.02)), (0.38, sit_pose(0.05, 0.3).but(right=dip)),
                         (0.47, sit_pose(-0.10, -0.2).but(right=dip2)), (0.56, sit_pose(-0.15, -0.3).but(right=dip)), (0.70, sit_pose(-0.55, -0.5, 0.05)),
                         (0.80, sit_pose(-0.40, -0.3, 0.02)), (0.86, sit_pose(-0.15, 0.0, 0.05).but(right=wipe)),
                         (0.91, sit_pose(-0.05, 0.1, 0.02).but(right=back)), (0.96, sit_pose(-0.02, 0.1, -0.03).but(right=dip2))], True)

    # --- duck dive: arms sink the nose, a foot sinks the tail, the body follows the board down
    d1 = g.but(hips=(0, -0.290, 0.175), pelvis=lying(0.10), spine=lying(0.38), chest=lying(0.66), neck=lying(1.00), head=frame((0, -0.15, 1), (0, 1, -0.25)),
               left=grip(-1, 0.33, 0.195), right=grip(1, 0.33, 0.195))
    d2 = Pose((0, -0.330, 0.370), lying(-0.42), lying(-0.10), lying(0.12), lying(0.35), frame((0, 0.45, 1), (0, 1, -0.45)),
              [grip(-1, 0.36, 0.190), grip(1, 0.36, 0.190)],
              [[(-0.10, -1.060, 0.420), (-0.05, -0.9, 0.4), (0, -0.4, -0.9), (-0.1, 0.1, -1), 0.0], [(0.050, -0.640, 0.130), (0.05, -0.15, -1), (0, -1, 0.15), (0.35, 0.8, -0.4), 0.9]], (0.12, 0.12))
    d3 = Pose((0, -0.250, 0.300), lying(-0.22), lying(-0.02), lying(0.06), lying(0.02), frame((0, 0.85, 0.55), (0, 0.55, -0.85)),
              [grip(-1, 0.38, 0.190), grip(1, 0.38, 0.190)],
              [[(-0.08, -1.080, 0.300), (-0.05, -1, 0.10), (0, -0.1, -1), (-0.1, 0.1, -1), 0.0], [(0.060, -0.850, 0.150), (0.05, -0.55, -0.8), (0, -0.85, 0.5), (0.3, 0.6, -0.6), 0.7]], (0.15, 0.15))
    play(k, "duck_dive", 30, [(0, g), (0.30, d1), (0.62, d2), (1, d3)])

    # --- up on the feet: hands under the ribs, push, tuck through, plant, rise
    up = ride_pose(0.30)
    low = ride_pose(0.92)
    p1 = g.but(chest=lying(0.40), left=grip(-1, 0.115, 0.190), right=grip(1, 0.115, 0.190))
    p2 = Pose((0, -0.265, 0.345), lying(-0.02), lying(0.28), lying(0.60), lying(0.95), frame((0, -0.1, 1), (0, 1, -0.12)),
              [grip(-1, 0.130, 0.190), grip(1, 0.130, 0.190)],
              [[(-0.090, -1.030, 0.170), (-0.05, -0.35, -0.95), (0, -0.95, 0.35), (-0.1, 0.1, -1), 0.6], [(0.090, -1.000, 0.160), (0.05, -0.2, -1), (0, -1, 0.2), (0.1, 0.1, -1), 0.8]])
    p3 = Pose((-0.020, -0.210, 0.500), Matrix.Rotation(0.30, 3, "Y") @ lying(-0.55, 0.0, -0.20), lying(-0.12, 0.10, -0.12), lying(0.26, 0.05), lying(0.65), frame((0.05, 0.05, 1), (0, 1, -0.20)),
              [grip(-1, 0.150, 0.185), grip(1, 0.150, 0.185)],
              [[(-0.060, -0.330, 0.240), (0.25, 0.75, -0.60), (0.1, 0.6, 0.8), (-0.35, 0.95, 0.35), 0.0], [(0.020, -0.640, 0.150), (0.65, 0.45, -0.60), (0.35, 0.45, 0.8), (0.55, 0.75, -0.10), 0.4]], (0.10, 0.10))
    p4 = low.but(hips=(-0.110, -0.170, 0.470), pelvis=lean(0.95, 0.98, 0.70), spine=lean(0.75, 1.10, 0.62), chest=lean(0.50, 1.12, 0.55), neck=lean(0.25, 0.75, 0.4), head=lean(0.05, 0.22, 0.2),
                 left=[(-0.060, 0.330, 0.200), ("hang", 0.1, 0.0), (0.1, -0.4, -0.9), (-0.8, -0.2, 0.3), "ease"], right=[(0.195, 0.110, deck(0.195, 0.19) + PALM), (0.05, 1, 0), (0, 0, -1), (0.8, -0.5, 0.2), "flat"],
                 lfoot=[(-0.035, 0.235, 0.165), (0.75, 0.62, -0.05), (0, 0, 1), (0.45, 0.85, 0.35), 0.0])
    p5 = low.but(left=[(0.200, 0.520, 0.560), ("hang", 0.05, 0.0), (0.3, -0.1, -0.95), (-0.6, 0.0, -0.7), "trail"], right=[(0.330, -0.360, 0.480), ("hang", 0.12, 0.0), (0.2, 0.3, -0.9), (-0.3, -0.8, -0.2), "open"])
    play(k, "pop_up", 27, [(0, g), (0.12, p1), (0.29, p2), (0.44, p3), (0.58, p4), (0.74, p5), (1, up)])

    # --- riding
    r = ride_pose(0.0)
    play(k, "ride", 330, [(0, r), (0.10, ride_pose(0.10, 0.6, 0.55)), (0.20, ride_pose(0.04, 0.3, 1.0)), (0.32, ride_pose(0.08, -0.5, 0.25)), (0.44, ride_pose(0.0, -0.7, -0.35)),
                          (0.56, ride_pose(0.12, -0.1, 0.10)), (0.66, ride_pose(0.05, 0.7, 0.70)), (0.80, ride_pose(0.02, 0.2, -0.20)), (0.91, ride_pose(0.09, -0.3, 0.20))], True)
    play(k, "crouch", 20, [(i / 4, ride_pose(i / 4)) for i in range(5)])

    n = ride_pose(NEUTRAL)
    z = n.hips.z
    # heel side: sit into it, open the chest and the leading arm toward the beach
    wind = n.but(chest=lean(0.42, 0.40, 1.1), neck=lean(-0.10, 0.25, 0.8), head=lean(-0.55, 0.10, 0.0),
                 left=[(0.020, 0.500, z + 0.260), ("hang", 0.1, 0.0), (0.25, 0, -0.95), (-0.3, -0.2, -0.9), "lead"])
    left_full = n.but(hips=(-0.215, -0.120, z - 0.070), pelvis=lean(0.92, 0.42, 1.25), spine=lean(0.50, 0.50, 1.10), chest=lean(0.02, 0.50, 0.95), neck=lean(-0.50, 0.30, 0.4), head=lean(-0.95, 0.10, -0.4),
                      left=[(-0.430, 0.250, z + 0.250), ("hang", 0.08, 0.05), (0.05, -0.1, -1), (0.2, -0.5, -0.8), "trail"],
                      right=[(0.290, 0.040, z + 0.130), ("hang", 0.26, 0.0), (-0.2, 0.1, -0.95), (0.5, -0.6, -0.65), "ease"])
    play(k, "carve_left", 20, [(0, n), (0.45, wind), (1, left_full)])
    # toe side: drive the knees in, turn the shoulders to the wall, trail the back hand to the water
    wind = n.but(chest=lean(0.98, 0.52, 1.3), neck=lean(0.75, 0.32, 1.1), head=lean(0.70, 0.12, 0.6),
                 right=[(0.420, -0.420, z + 0.080), ("hang", 0.12, 0.0), (0.2, 0.1, -0.95), (-0.2, -0.9, -0.2), "trail"])
    right_full = n.but(hips=(-0.075, -0.075, z - 0.085), pelvis=lean(1.38, 0.62, 1.45), spine=lean(1.38, 0.82, 1.45), chest=lean(1.42, 0.92, 1.45), neck=lean(1.18, 0.52, 1.2), head=lean(0.98, 0.18, 0.9),
                       left=[(0.450, 0.440, z + 0.210), ("hang", 0.12, 0.0), (0.35, -0.3, -0.9), (-0.1, 0.6, -0.8), "lead"],
                       right=[(0.480, -0.420, z - 0.190), ("hang", -0.08, 0.0), (0.35, 0.3, -0.85), (-0.2, -0.95, 0.15), "trail"],
                       lfoot=planted((0.95, 0.30, 0.2))[0], rfoot=planted((1.0, 0.30, 0.2))[1])
    play(k, "carve_right", 20, [(0, n), (0.45, wind), (1, right_full)])
    # pump: arms throw upward and the chest lifts as the legs straighten
    lift = n.but(chest=lean(0.72, 0.30, 1.15), spine=lean(0.98, 0.34, 1.3), neck=lean(0.42, 0.20, 1.0),
                 left=[(0.250, 0.450, z + 0.520), ("hang", 0.38, 0.0), (0.45, 0.1, -0.85), (-0.5, 0.1, -0.8), "loose"],
                 right=[(0.260, -0.450, z + 0.500), ("hang", 0.3, 0.0), (0.45, 0, -0.85), (-0.5, -0.3, -0.75), "trail"])
    play(k, "pump", 12, [(0, n), (1, lift)])
    # speed: small in the wind, weight over the front foot, both arms drawn in low
    fast = n.but(hips=(-0.180, -0.060, z - 0.110), pelvis=lean(0.95, 0.80, 0.95), spine=lean(0.78, 0.96, 0.85), chest=lean(0.55, 1.00, 0.75), neck=lean(0.28, 0.42, 0.5), head=lean(0.02, 0.06, 0.2),
                 left=[(0.120, 0.690, z - 0.060), ("hang", 0.04, 0.0), (0.45, -0.1, -0.88), (-0.45, 0.0, -0.85), "lead"],
                 right=[(0.250, -0.330, z + 0.050), ("hang", 0.18, 0.0), (0.2, 0.2, -0.95), (-0.35, -0.75, -0.40), "ease"])
    play(k, "trim", 20, [(0, n), (1, fast)])
    # tube: fold up small, lead hand low and forward, back hand in the wall
    tuck = n.but(hips=(-0.180, -0.150, z - 0.140), pelvis=lean(1.05, 0.72, 1.15), spine=lean(0.85, 1.02, 0.95), chest=lean(0.60, 1.15, 0.80), neck=lean(0.32, 0.72, 0.6), head=lean(0.06, 0.14, 0.2),
                 left=[(0.130, 0.640, z - 0.020), ("hang", 0.02, 0.0), (0.35, -0.1, -0.9), (-0.55, 0.1, -0.7), "lead"],
                 right=[(0.560, -0.250, z + 0.170), ("hang", -0.18, 0.0), (0.40, 0.30, -0.85), (0.1, -0.7, -0.6), "trail"])
    play(k, "tube", 20, [(0, n), (1, tuck)])

    # --- tumbling: caught by the water, limbs thrown about, never symmetrical
    def tumble(tuck, twist, l, r, lf, rf, nod):
        c = vec(0, 0, 0.85)
        t = lambda a, y: lean(y, a)
        off = lambda q, hip=0.0: tuple(c + Vector(q))
        return Pose(c, t(0.1, 0), t(0.1 + 0.35 * tuck, 0.25 * twist), t(0.15 + 0.65 * tuck, 0.55 * twist), t(0.2 + 0.8 * tuck, 0.6 * twist), t(0.2 + 0.9 * tuck + nod, 0.5 * twist),
                    [[off(l[0]), ("hang", 0.10 + 0.25 * tuck, 0.0), l[2], (-0.5, -0.8, -0.3), "open"], [off(r[0]), ("hang", 0.35 - 0.25 * tuck, 0.0), r[2], (0.5, -0.8, -0.3), "open" if tuck > 0.6 else "loose"]],
                    [[off(lf[0]), lf[1], (0, 0.4, 1), (-0.2, 1, 0.2), 0.0], [off(rf[0]), rf[1], (0, 0.4, 1), (0.25, 1, 0.2), 0.0]])
    # curled up, one arm or both round the head, legs drifting
    guard = lambda x, y, z: ((x, y, z), None, (-x * 2, -0.3, -0.6))
    w = [tumble(0.75, 0.35, guard(-0.13, 0.42, 0.66), ((0.36, 0.40, 0.36), None, (-0.3, 0, -1)), ((-0.15, 0.24, -0.50), (-0.1, 0.6, -0.8)), ((0.18, 0.34, -0.28), (0.1, 0.5, -0.85)), 0.10),
         tumble(1.0, 0.0, guard(-0.10, 0.52, 0.56), guard(0.12, 0.50, 0.58), ((-0.15, 0.36, -0.28), (0, 0.5, -0.85)), ((0.15, 0.26, -0.40), (0.1, 0.4, -0.9)), 0.20),
         tumble(0.65, -0.40, ((-0.42, 0.26, 0.48), None, (0.1, 0.5, -0.8)), guard(0.13, 0.42, 0.66), ((-0.19, 0.30, -0.36), (-0.1, 0.5, -0.85)), ((0.18, 0.14, -0.56), (0.1, 0.4, -0.9)), 0.05),
         tumble(0.85, -0.10, guard(-0.11, 0.48, 0.62), ((0.40, 0.34, 0.42), None, (-0.2, 0.4, -0.8)), ((-0.17, 0.20, -0.52), (0, 0.4, -0.9)), ((0.18, 0.32, -0.32), (0.1, 0.6, -0.8)), 0.12)]
    play(k, "wipeout", 54, [(i / 4, p) for i, p in enumerate(w)], True)

    # --- coming off: arms fly up for balance that is gone, then reach out to meet the water
    c = vec(0, 0, 0.85)
    off = lambda *q: tuple(c + Vector(q))

    def air(tips, yaw, l, r, lf, rf, nod):
        t = [lean(yaw * f, a) for f, a in zip((0.0, 0.3, 0.6, 0.7), tips)]
        return Pose(c, *t, lean(yaw * 0.6, nod), [[off(*l), ("hang", 0.05, 0.0), (0, 0.2, -1), (-0.6, -0.6, -0.4), "open"], [off(*r), ("hang", 0.05, 0.0), (0, 0.2, -1), (0.6, -0.6, -0.4), "open"]],
                    [[off(*lf), (-0.1, 0.7, -0.6), (0, 0.6, 0.8), (-0.3, 1, 0.2), 0.0], [off(*rf), (0.1, 0.6, -0.75), (0, 0.6, 0.8), (0.35, 1, 0.1), 0.0]])
    play(k, "fall_off", 21, [(0, air((0.0, -0.05, -0.12, -0.05), 0.2, (-0.48, 0.12, 0.66), (0.46, 0.24, 0.74), (-0.20, 0.26, -0.66), (0.20, -0.22, -0.68), 0.10)),
                             (0.40, air((0.05, 0.05, 0.02, 0.10), -0.3, (-0.36, 0.34, 0.80), (0.54, -0.04, 0.42), (-0.24, 0.04, -0.72), (0.24, 0.30, -0.54), 0.25)),
                             (1, air((0.10, 0.25, 0.42, 0.40), 0.1, (-0.22, 0.56, 0.56), (0.24, 0.52, 0.66), (-0.20, 0.22, -0.50), (0.22, 0.02, -0.60), 0.30))])

    # --- treading water: hands scull flat to the sides, the legs circle in turn
    def tread(t):
        a = 2 * math.pi * t
        out = lambda s, p: (s * (0.42 + 0.13 * math.sin(2 * a + p)), 0.26 + 0.07 * math.cos(2 * a + p), 0.36 + 0.03 * math.sin(4 * a))

        def leg(s, p):
            return [off(s * (0.20 + 0.10 * math.sin(a + p)), 0.06 + 0.13 * math.cos(a + p), -0.62 + 0.09 * math.sin(a + p)), (s * 0.35, 0.75, -0.55), (0, 0.6, 0.8), (s * 0.75, 1.0, 0.25), 0.0]
        roll = 0.05 * math.sin(a)
        return Pose(c, lean(0, 0.12, roll=roll), lean(0.08 * math.sin(a), 0.16), lean(0.12 * math.sin(a), 0.18), lean(0.2 * math.sin(a), 0.0), lean(0.45 * math.sin(a), -0.14),
                    [[off(*out(-1, 0.0)), ("hang", 0.05, 0.0), (0, 0.1, -1), (-0.7, -0.6, -0.3), "cup"], [off(*out(1, 0.4)), ("hang", 0.05, 0.0), (0, 0.1, -1), (0.7, -0.6, -0.3), "cup"]],
                    [leg(-1, 0.0), leg(1, math.pi)])
    play(k, "tread", 54, [(i / 8, tread(i / 8)) for i in range(8)], True)
    rig.animation_data.action = bpy.data.actions["ride"]
    bpy.context.scene.frame_start, bpy.context.scene.frame_end = 0, 210
