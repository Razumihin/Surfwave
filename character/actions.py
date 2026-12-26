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
    carve_left, carve_right    0 = neutral crouch .. 1 = full turn (used as a difference from frame 0)
    pump          0 = neutral crouch .. 1 = springing up out of it (difference)
    tube          0 = neutral crouch .. 1 = tucked under the lip (difference)
    wipeout       loop, tumbling

To change one by hand open surfer.blend, pick it in the Action editor, move the handles, then run
export_surfer.py. (Running build_surfer.py again would replace it with what is written here.)
"""
import math
import bpy
import numpy as np
from mathutils import Matrix, Quaternion, Vector
import anatomy as an

FPS = 30
SIDES = (".L", ".R")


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
    """Everything a key holds. Hands: (wrist, fingers, palm, elbow, curl). Feet: (ankle, toes, up, knee, toe bend)."""

    def __init__(self, hips, pelvis, spine, chest, neck, head, hands, feet, shrug=(0, 0), gaze=(0, 0)):
        self.hips, self.trunk = Vector(hips), [pelvis, spine, chest, neck, head]
        self.hands, self.feet, self.shrug, self.gaze = [list(h) for h in hands], [list(f) for f in feet], list(shrug), gaze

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
            d_rest, p_rest = vec(sign * an.D[0], 0, an.D[2]), vec(sign * an.P[0], 0, an.P[2])
            rest = Matrix((d_rest, p_rest, d_rest.cross(p_rest))).transposed()
            fi = Vector(fingers).normalized()
            pa = Vector(palm)
            pa = (pa - fi * pa.dot(fi)).normalized()
            self.turn("ctrl_hand" + s, Matrix((fi, pa, fi.cross(pa))).transposed() @ rest.transposed(), f)
            self.move("ctrl_hand" + s, wrist, f)
            self.move("ctrl_elbow" + s, (socket + wrist) / 2 + Vector(elbow).normalized() * 0.6, f)
            self.curl(s, sign, curl, f)
            # --- leg
            ankle, toes, up_, knee, bend = p.feet[k]
            ankle = Vector(ankle)
            hip = p.hips + pelvis @ (self.head("thigh" + s) - self.head("pelvis"))
            self.turn("ctrl_foot" + s, frame(up_, toes) if abs(Vector(up_).normalized().dot(Vector(toes).normalized())) < 0.999 else Matrix.Identity(3), f)
            self.move("ctrl_foot" + s, ankle, f)
            self.move("ctrl_knee" + s, (hip + ankle) / 2 + Vector(knee).normalized() * 0.6, f)
            self.turn("toe" + s, Matrix.Rotation(bend, 3, "X"), f)

    def curl(self, s, sign, c, f):
        """c: 0 = flat, 0.3 = loose, 1 = fist; a pair adds spread."""
        c, spread = c if isinstance(c, tuple) else (c, 0.15)
        d, pal = vec(sign * an.D[0], 0, an.D[2]), vec(sign * an.P[0], 0, an.P[2])
        for i, n in enumerate(an.FINGERS):
            loose = (0.85, 0.95, 1.06, 1.15)[i]
            for j, (rest, full) in enumerate(zip(an.CURL, (1.45, 1.75, 1.05))):
                ang = c * full * loose - rest
                m = Matrix.Rotation(ang, 3, d.cross(pal))
                if j == 0:
                    m = Matrix.Rotation((spread - 0.15) * (1, 0.1, -0.7, -1.5)[i] * 1.0, 3, pal.cross(d).cross(d)) @ m
                self.turn(f"{n}{j + 1}{s}", m, f)
        for j, a in enumerate((0.35, 0.55, 0.60)):
            m = Matrix.Rotation(max(c - 0.15, 0) * -a, 3, d * 0.7 + pal * -0.4)
            if j == 0:      # a flat hand lifts its thumb level with the palm
                m = Matrix.Rotation(sign * 0.55 * min(max((0.12 - c) / 0.08, 0), 1), 3, d) @ m
            self.turn(f"thumb{j + 1}{s}", m, f)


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


def play(k, name, last, keys, loop=False):
    """keys: (phase 0..1, pose)."""
    a = new_action(k.rig, name, last, loop)
    k.last = {}
    if loop:
        # a turn before and after, so the curve runs smoothly through the seam
        keys = [(t - 1, p) for t, p in keys] + keys + [(t + 1, p) for t, p in keys]
    for t, p in keys:
        k.key(t * last, p)
    for c in a.fcurves:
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


PALM = 0.027           # wrist above whatever the hand lies on


def grip(s, y=0.20, x=0.205, up=0.0):
    """Hand flat on the deck by the rail."""
    return [(s * x, y, deck(x, y + 0.08) + PALM + up), (s * -0.10, 1, 0.02), (0, 0, -1), (s * 0.55, -0.50, 0.75), (0.03, 0.25)]


def glide_pose(breath=0.0, turn=0.0):
    return Pose((0, -0.300, 0.138), lying(0.02), lying(0.16 + 0.01 * breath), lying(0.36 + 0.02 * breath), lying(0.86),
                frame((0.03 * turn, -0.10, 1), (0.5 * turn, 1, -0.06)), [grip(-1), grip(1)], [foot_back(-1), foot_back(1)])


def paddle_pose(t):
    """t: 0..1; the left arm is at place t of its stroke, the right half a turn away."""
    # place, wrist (out, along, up), fingers, palm, elbow
    stroke = [
        (0.000, (0.175, 0.690, 0.050), (0.05, 0.90, -0.42), (0.05, -0.35, -0.93), (0.70, -0.2, 0.75), 0.10),
        (0.125, (0.225, 0.600, -0.110), (0.00, 0.55, -0.84), (0.05, -0.84, -0.55), (0.85, 0.0, 0.55), 0.10),
        (0.250, (0.265, 0.390, -0.235), (-0.12, 0.10, -1.0), (0.10, -1.0, -0.05), (0.90, -0.1, 0.40), 0.10),
        (0.375, (0.280, 0.110, -0.255), (-0.08, -0.25, -0.97), (0.10, -0.97, 0.25), (0.80, -0.5, 0.35), 0.10),
        (0.500, (0.300, -0.160, -0.110), (0.02, -0.72, -0.69), (0.25, -0.66, 0.70), (0.55, -0.6, 0.65), 0.18),
        (0.625, (0.370, -0.120, 0.110), (0.10, -0.45, -0.89), (-0.10, -0.89, 0.45), (0.45, -0.3, 0.90), 0.32),
        (0.750, (0.440, 0.180, 0.235), (0.05, 0.30, -0.95), (-0.15, -0.95, -0.30), (0.55, -0.15, 0.90), 0.34),
        (0.875, (0.320, 0.510, 0.185), (-0.10, 0.85, -0.52), (0.00, -0.52, -0.85), (0.70, -0.2, 0.75), 0.22),
    ]

    def hand(place, s):
        # keys are evenly spaced, so the nearest is exact
        _, w, fi, pa, el, c = stroke[round(place * 8) % 8]
        flip = lambda v: (v[0] * s, v[1], v[2])
        return [flip(w), flip(fi), flip(pa), flip(el), (c, 0.12)]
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
    return [(s * 0.225, y, 0.205), (s * turn, 1, -0.35), (s * 0.05, -0.32, -1), (s * 1.0, -0.65, 0.05), (0.22, 0.2)]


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
    """c: 0 = relaxed and tall, 1 = as low as it goes."""
    e = c * c * (3 - 2 * c)
    hips = (mix(-0.090, -0.185, c), -0.095 + 0.015 * sway, mix(0.830, 0.485, c))
    tip = lambda a, b: mix(a, b, c)
    trunk = [lean(1.18, tip(0.16, 0.62), 1.35), lean(1.02, tip(0.20, 0.80), 1.30), lean(0.80 - 0.05 * sway, tip(0.24, 0.90), 1.20),
             lean(0.45, tip(0.15, 0.55), 1.0), lean(0.12, tip(0.06, 0.16), 0.3)]
    z = hips[2]
    left = [(mix(0.060, 0.260, c), 0.440 + 0.02 * sway, z + mix(0.170, 0.130, c) + 0.03 * arms), (0.25, 0.92, mix(-0.25, -0.05, c)), (0.35, -0.20, -0.95),
            (-0.45, -0.10, -0.85), (0.20, 0.45)]
    right = [(mix(0.300, 0.300, c), mix(-0.400, -0.560, c), z + mix(0.300, 0.290, c) - 0.03 * arms), (0.80, -0.35, mix(-0.20, 0.05, c)), (0.35, 0.20, -0.92),
             (-0.55, -0.45, -0.70), (0.22, 0.45)]
    return Pose(hips, *trunk, [left, right], planted((0.80, 0.50, 0.10 + 0.3 * c), (0.80, 0.30 + 0.32 * e, 0.10 + 0.2 * c)))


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
                 [[(-0.185, 0.060, deck(0.185, 0.14) + PALM), (0.1, 1, 0.03), (0, 0, -1), (-0.8, -0.6, 0.3), (0.03, 0.3)], [(0.185, 0.060, deck(0.185, 0.14) + PALM), (-0.1, 1, 0.03), (0, 0, -1), (0.8, -0.6, 0.3), (0.03, 0.3)]],
                 [[(-0.330, -0.640, -0.220), (-0.3, 0.35, -0.9), (-0.1, 0.9, 0.35), (-0.9, 0.7, 0.1), 0], [(0.330, -0.640, -0.220), (0.3, 0.35, -0.9), (0.1, 0.9, 0.35), (0.9, 0.7, 0.1), 0]])
    play(k, "sit_down", 30, [(0, g), (0.26, press), (0.60, slide), (1, s)])

    # --- waiting: eyes along the horizon, a hand trailing in the water, a stretch of the back
    dip = [(0.330, -0.270, 0.085), (0.20, 0.30, -0.93), (-0.10, -0.93, -0.32), (0.6, -0.8, 0.1), (0.18, 0.3)]
    dip2 = [(0.350, -0.190, 0.080), (0.22, 0.45, -0.86), (-0.25, -0.84, -0.48), (0.7, -0.7, 0.1), (0.14, 0.35)]
    play(k, "sit", 330, [(0, s), (0.13, sit_pose(0.45, 0.4)), (0.27, sit_pose(0.50, 0.6, 0.02)), (0.38, sit_pose(0.05, 0.3).but(right=dip)),
                         (0.47, sit_pose(-0.10, -0.2).but(right=dip2)), (0.56, sit_pose(-0.15, -0.3).but(right=dip)), (0.70, sit_pose(-0.55, -0.5, 0.05)),
                         (0.84, sit_pose(-0.35, -0.2, -0.05))], True)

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
                 left=[(-0.060, 0.330, 0.200), (0.10, 0.85, -0.50), (0.1, -0.4, -0.9), (-0.8, -0.2, 0.3), (0.2, 0.4)], right=[(0.195, 0.110, deck(0.195, 0.19) + PALM), (0.05, 1, 0), (0, 0, -1), (0.8, -0.5, 0.2), (0.03, 0.3)],
                 lfoot=[(-0.035, 0.235, 0.165), (0.75, 0.62, -0.05), (0, 0, 1), (0.45, 0.85, 0.35), 0.0])
    p5 = low.but(left=[(0.200, 0.520, 0.560), (0.25, 0.95, 0.05), (0.3, -0.1, -0.95), (-0.6, 0.0, -0.7), (0.12, 0.6)], right=[(0.330, -0.360, 0.480), (0.80, -0.35, -0.35), (0.2, 0.3, -0.9), (-0.3, -0.8, -0.2), (0.15, 0.6)])
    play(k, "pop_up", 27, [(0, g), (0.12, p1), (0.29, p2), (0.44, p3), (0.58, p4), (0.74, p5), (1, up)])

    # --- riding
    r = ride_pose(0.0)
    play(k, "ride", 210, [(0, r), (0.20, ride_pose(0.05, 0.7, 0.6)), (0.42, ride_pose(0.02, -0.5, -0.5)), (0.60, ride_pose(0.10, -0.2, 0.4)), (0.82, ride_pose(0.03, 0.6, -0.6))], True)
    play(k, "crouch", 20, [(i / 4, ride_pose(i / 4)) for i in range(5)])

    n = ride_pose(NEUTRAL)
    z = n.hips.z
    # heel side: sit into it, open the chest and the leading arm toward the beach
    wind = n.but(chest=lean(0.42, 0.40, 1.1), neck=lean(-0.10, 0.25, 0.8), head=lean(-0.55, 0.10, 0.0),
                 left=[(0.020, 0.500, z + 0.260), (-0.25, 0.95, 0.0), (0.25, 0, -0.95), (-0.3, -0.2, -0.9), (0.16, 0.5)])
    left_full = n.but(hips=(-0.215, -0.120, z - 0.070), pelvis=lean(0.92, 0.42, 1.25), spine=lean(0.50, 0.50, 1.10), chest=lean(0.02, 0.50, 0.95), neck=lean(-0.50, 0.30, 0.4), head=lean(-0.95, 0.10, -0.4),
                      left=[(-0.430, 0.250, z + 0.250), (-0.95, 0.25, 0.05), (0.05, -0.1, -1), (0.2, -0.5, -0.8), (0.12, 0.6)],
                      right=[(0.290, 0.040, z + 0.130), (0.55, 0.80, -0.10), (-0.2, 0.1, -0.95), (0.5, -0.6, -0.65), (0.2, 0.4)])
    play(k, "carve_left", 20, [(0, n), (0.45, wind), (1, left_full)])
    # toe side: drive the knees in, turn the shoulders to the wall, trail the back hand to the water
    wind = n.but(chest=lean(0.98, 0.52, 1.3), neck=lean(0.75, 0.32, 1.1), head=lean(0.70, 0.12, 0.6),
                 right=[(0.420, -0.420, z + 0.080), (0.85, -0.35, -0.35), (0.2, 0.1, -0.95), (-0.2, -0.9, -0.2), (0.16, 0.5)])
    right_full = n.but(hips=(-0.075, -0.075, z - 0.085), pelvis=lean(1.38, 0.62, 1.45), spine=lean(1.38, 0.82, 1.45), chest=lean(1.42, 0.92, 1.45), neck=lean(1.18, 0.52, 1.2), head=lean(0.98, 0.18, 0.9),
                       left=[(0.450, 0.440, z + 0.210), (0.75, 0.65, 0.10), (0.35, -0.3, -0.9), (-0.1, 0.6, -0.8), (0.14, 0.55)],
                       right=[(0.480, -0.420, z - 0.190), (0.70, -0.45, -0.55), (0.35, 0.3, -0.85), (-0.2, -0.95, 0.15), (0.14, 0.6)],
                       lfoot=planted((0.95, 0.30, 0.2))[0], rfoot=planted((1.0, 0.30, 0.2))[1])
    play(k, "carve_right", 20, [(0, n), (0.45, wind), (1, right_full)])
    # pump: arms throw upward and the chest lifts as the legs straighten
    lift = n.but(chest=lean(0.72, 0.30, 1.15), spine=lean(0.98, 0.34, 1.3), neck=lean(0.42, 0.20, 1.0),
                 left=[(0.250, 0.450, z + 0.520), (0.40, 0.80, 0.45), (0.45, 0.1, -0.85), (-0.5, 0.1, -0.8), (0.12, 0.55)],
                 right=[(0.260, -0.450, z + 0.500), (0.65, -0.60, 0.45), (0.45, 0, -0.85), (-0.5, -0.3, -0.75), (0.12, 0.55)])
    play(k, "pump", 12, [(0, n), (1, lift)])
    # tube: fold up small, lead hand low and forward, back hand in the wall
    tuck = n.but(hips=(-0.180, -0.150, z - 0.140), pelvis=lean(1.05, 0.72, 1.15), spine=lean(0.85, 1.02, 0.95), chest=lean(0.60, 1.15, 0.80), neck=lean(0.32, 0.72, 0.6), head=lean(0.06, 0.14, 0.2),
                 left=[(0.130, 0.640, z - 0.020), (0.05, 0.98, 0.10), (0.35, -0.1, -0.9), (-0.55, 0.1, -0.7), (0.12, 0.5)],
                 right=[(0.560, -0.250, z + 0.170), (0.90, 0.10, 0.35), (0.40, 0.30, -0.85), (0.1, -0.7, -0.6), (0.10, 0.7)])
    play(k, "tube", 20, [(0, n), (1, tuck)])

    # --- tumbling: caught by the water, limbs thrown about, never symmetrical
    def tumble(tuck, twist, l, r, lf, rf, nod):
        c = vec(0, 0, 0.85)
        t = lambda a, y: lean(y, a)
        off = lambda q, hip=0.0: tuple(c + Vector(q))
        return Pose(c, t(0.1, 0), t(0.1 + 0.35 * tuck, 0.25 * twist), t(0.15 + 0.65 * tuck, 0.55 * twist), t(0.2 + 0.8 * tuck, 0.6 * twist), t(0.2 + 0.9 * tuck + nod, 0.5 * twist),
                    [[off(l[0]), l[1], l[2], (-0.5, -0.8, -0.3), (0.28, 0.6)], [off(r[0]), r[1], r[2], (0.5, -0.8, -0.3), (0.28, 0.6)]],
                    [[off(lf[0]), lf[1], (0, 0.4, 1), (-0.2, 1, 0.2), 0.0], [off(rf[0]), rf[1], (0, 0.4, 1), (0.25, 1, 0.2), 0.0]])
    w = [tumble(0.5, 0.6, ((-0.52, 0.22, 0.62), (-0.7, 0.3, 0.6), (0.2, 0.8, -0.5)), ((0.34, 0.42, 0.30), (0.3, 0.9, 0.1), (-0.3, 0, -1)), ((-0.16, 0.16, -0.62), (-0.1, 0.7, -0.6)), ((0.20, 0.30, -0.34), (0.1, 0.6, -0.8)), 0.0),
         tumble(0.9, 0.1, ((-0.40, 0.44, 0.34), (-0.3, 0.9, 0.2), (0.4, 0, -1)), ((0.50, 0.20, 0.66), (0.7, 0.2, 0.7), (-0.2, 0.9, -0.4)), ((-0.18, 0.34, -0.36), (0, 0.6, -0.8)), ((0.16, 0.06, -0.66), (0.1, 0.5, -0.85)), 0.15),
         tumble(0.4, -0.6, ((-0.46, -0.10, 0.70), (-0.6, -0.2, 0.8), (-0.2, 0.9, 0.1)), ((0.56, 0.16, 0.42), (0.9, 0.3, 0.1), (0, 0.1, -1)), ((-0.24, 0.10, -0.64), (-0.2, 0.4, -0.9)), ((0.20, 0.36, -0.30), (0.1, 0.7, -0.7)), -0.15),
         tumble(0.8, -0.1, ((-0.52, 0.30, 0.36), (-0.8, 0.6, 0.1), (0.1, 0, -1)), ((0.42, 0.36, 0.60), (0.4, 0.6, 0.7), (-0.3, 0.7, -0.6)), ((-0.18, 0.38, -0.32), (0, 0.7, -0.7)), ((0.26, 0.02, -0.62), (0.2, 0.4, -0.9)), 0.1)]
    play(k, "wipeout", 40, [(i / 4, p) for i, p in enumerate(w)], True)
    rig.animation_data.action = bpy.data.actions["ride"]
    bpy.context.scene.frame_start, bpy.context.scene.frame_end = 0, 210
