"""Who surfs: their bodies, skin and hair."""
from human import Human

PEOPLE = {
    "man": dict(
        body=dict(gender="male", muscle=0.97, weight=0.52, height=0.55, ideal=0.50, race=dict(caucasian=0.80, african=0.10, asian=0.10), metres=1.81, limbs=dict(upper=0.115, fore=-0.02, hand=0.93, waist=0.955, back=1.02),
                  shape={"head/head-fat-decr": 0.25, "mouth/mouth-angles-up": 0.25, "torso/torso-muscle-pectoral-incr": 0.6, "torso/torso-muscle-dorsi-incr": 0.25,
                         "torso/torso-vshape-incr": 0.3, "arms/*-upperarm-muscle-incr": 0.7, "arms/*-upperarm-shoulder-muscle-incr": 0.7, "arms/*-lowerarm-muscle-incr": 0.6,
                         "legs/*-upperleg-muscle-incr": 0.4, "legs/*-lowerleg-muscle-incr": 0.5, "stomach/stomach-tone-incr": 0.8, "neck/neck-scale-horiz-incr": 0.2}),
        # see muscle.py: heights of the pit of the neck and the navel; how much of the relief shows, and where
        build=dict(notch=1.488, navel=1.108, tone=1.0, chest=0.9, belly=0.60, ribs=0.8, neck=1.0),
        look=dict(skin="man.png", tint=(0.88, 0.76, 0.64), freckles=0.25, stubble=0.35, eyes="blue_eye.png", iris=(0.060, 0.105, 0.120), lashes="eyelashes01", brows="eyebrow012", brow_shade=0.55,
                  stray=(0.10, 0.30), style="short04", clear=((0, 0.125, 0.78, 0.90), (0.868, 1, 0.78, 0.90)), hair=(0.175, 0.095, 0.042)),
    ),
    "woman": dict(
        body=dict(gender="female", muscle=0.80, weight=0.43, height=0.55, ideal=0.50, race=dict(caucasian=0.60, african=0.15, asian=0.25), metres=1.69, limbs=dict(upper=0.12, fore=0.02, hand=0.97), cup=0.36, firm=0.8,
                  shape={"mouth/mouth-angles-up": 0.35, "stomach/stomach-tone-incr": 0.5, "arms/*-upperarm-shoulder-muscle-incr": 0.4}),
        build=dict(notch=1.372, navel=1.026, tone=0.62, chest=0.0, belly=0.75, ribs=0.5, neck=0.55),
        look=dict(skin="woman.png", tint=(0.94, 0.80, 0.68), freckles=0.55, stubble=0, eyes="brown_eye.png", iris=(0.085, 0.052, 0.022), iris_light=0.030, lashes="eyelashes01", brows="eyebrow001", brow_shade=0.50,
                  style="ponytail01", hair=(0.150, 0.075, 0.032)),
    ),
}


def human(who):
    return Human(**PEOPLE[who]["body"])
