"""Who surfs: their bodies, skin and hair."""
from human import Human

PEOPLE = {
    "man": dict(
        body=dict(gender="male", muscle=0.97, weight=0.52, height=0.55, ideal=0.50, race=dict(caucasian=0.80, african=0.10, asian=0.10), metres=1.81,
                  shape={"head/head-fat-decr": 0.25, "mouth/mouth-angles-up": 0.25, "torso/torso-muscle-pectoral-incr": 0.6, "torso/torso-muscle-dorsi-incr": 0.25,
                         "torso/torso-vshape-incr": 0.3, "arms/*-upperarm-muscle-incr": 0.7, "arms/*-upperarm-shoulder-muscle-incr": 0.7, "arms/*-lowerarm-muscle-incr": 0.6,
                         "legs/*-upperleg-muscle-incr": 0.4, "legs/*-lowerleg-muscle-incr": 0.5, "stomach/stomach-tone-incr": 0.8, "neck/neck-scale-horiz-incr": 0.2}),
        look=dict(skin="man.png", tint=(0.88, 0.76, 0.64), freckles=0.25, stubble=0.35, eyes="blue_eye.png", iris=(0.060, 0.105, 0.120), lashes="eyelashes01", brows="eyebrow012", brow_shade=0.55,
                  stray=(0.10, 0.30), style="short04", clear=((0, 0.125, 0.78, 0.90), (0.868, 1, 0.78, 0.90)), hair=(0.175, 0.095, 0.042)),
    ),
    "woman": dict(
        body=dict(gender="female", muscle=0.80, weight=0.43, height=0.55, ideal=0.50, race=dict(caucasian=0.60, african=0.15, asian=0.25), metres=1.69, cup=0.36, firm=0.8,
                  shape={"mouth/mouth-angles-up": 0.35, "stomach/stomach-tone-incr": 0.5, "arms/*-upperarm-shoulder-muscle-incr": 0.4}),
        look=dict(skin="woman.png", tint=(0.94, 0.80, 0.68), freckles=0.55, stubble=0, eyes="brown_eye.png", iris=(0.085, 0.052, 0.022), iris_light=0.030, lashes="eyelashes01", brows="eyebrow001", brow_shade=0.50,
                  style="ponytail01", hair=(0.150, 0.075, 0.032)),
    ),
}


def human(who):
    return Human(**PEOPLE[who]["body"])
