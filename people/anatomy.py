"""Where this person's joints are, read off their body. $SURFER says who (see cast.py).

Right side only; the left is its mirror image.
"""
import os
import numpy as np
import cast

WHO = os.environ.get("SURFER", "man")
H = cast.human(WHO)


def V(*a):
    return np.array(a, float)


def unit(a):
    return a / np.linalg.norm(a)


def middle(*names):
    return np.mean([H.joint(n) for n in names], 0) * [0, 1, 1]


PELVIS, SPINE, CHEST, NECK = middle("pelvis"), middle("spine-4"), middle("spine-2"), middle("neck")
HEAD = NECK * 0.55 + middle("head") * 0.45
HIP, KNEE, ANKLE = (H.right(n) for n in ("upper-leg", "knee", "ankle"))
CLAVICLE, SHOULDER, ELBOW, WRIST = (H.right(n) for n in ("clavicle", "shoulder", "elbow", "hand"))
EYE = H.right("eye")
BALL = (H.right("toe-1-1") + H.right("toe-5-1")) / 2 * [1, 1, 0] + [0, 0, 0.018]
FOOT = unit((BALL - ANKLE) * [1, 1, 0])          # where the foot points
UPPER, FORE = np.linalg.norm(ELBOW - SHOULDER), np.linalg.norm(WRIST - ELBOW)
ARM, LEG = UPPER + FORE, np.linalg.norm(KNEE - HIP) + np.linalg.norm(ANKLE - KNEE)
SOLE = ANKLE[2]                                  # ankle above the sole

NAMES = ("index", "middle", "ring", "little")
JOINTS = {n: [H.right(f"finger-{k + 1}-{j}") for j in (1, 2, 3, 4)] for k, n in enumerate(("thumb",) + NAMES)}

# the hand's own axes: along it, toward the palm, toward the thumb
D = unit((JOINTS["middle"][0] + JOINTS["ring"][0]) / 2 - WRIST)
_across = JOINTS["index"][0] - JOINTS["little"][0]
F = unit(_across - D * (_across @ D))
P = np.cross(F, D)                               # so that D x P = F, as on any right hand


def finger(name):
    return JOINTS[name]


def rest(name):
    """How far each joint of a finger is bent as built, and how far it is spread from the hand's line."""
    j = JOINTS[name]
    bend, last = [], 0.0
    for a, b in zip(j, j[1:]):
        s = b - a
        t = np.arctan2(s @ P, np.hypot(s @ D, s @ F))
        bend.append(t - last)
        last = t
    s = j[1] - j[0]
    return bend, np.arctan2(s @ F, s @ D)


REST = {n: rest(n) for n in NAMES}
PALM = 0.025                                     # wrist above what the hand lies on
