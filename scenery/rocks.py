"""Stones of the shore: broken lava, sea-worn boulders and flat shelves of rock, each in three grades.

    Blender -b --factory-startup --python scenery/rocks.py -- app/game/assets/rocks.bin

Their surface comes from the rock in ground.png; uv.x is how open a corner is to the sky."""
import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from kit import *
KINDS = [('lava', 8, 1.8, (1., .78, 1.2)), ('boulder', 5, .12, (1., .74, 1.1)), ('shelf', 4, .9, (1.5, .30, 1.9))]
models = []
for name, n, sharp, size in KINDS:
    for i in range(n):
        for fine in (4, 3, 2):
            d, f = ball(fine); at = lambda d: stone(d, 100*len(name)+i, sharp, .05+.06*sharp, 8 if name == 'lava' else 11)*size; p = at(d)
            # normals of the shape itself, not of its few triangles
            a = unit(np.cross(d, [.31, .92, .23])); b = np.cross(d, a); e = .3*.6**fine; q = [at(unit(d+k*v*e)) for v in (a, b) for k in (1, -1)]; nor = unit(np.cross(q[0]-q[1], q[2]-q[3])); nor *= np.sign(np.sum(nor*d, 1))[:, None]
            high = p[:, 1]/size[1]; dent = np.linalg.norm(p/size, axis=1); open_ = np.clip(.62+.42*high+.7*(dent-.85), .12, 1)
            f = f[:, ::-1] if np.sum(np.cross(p[f[0, 1]]-p[f[0, 0]], p[f[0, 2]]-p[f[0, 0]])*d[f[0, 0]]) < 0 else f; models.append((name, np.hstack([p, nor, open_[:, None], open_[:, None]*0]), f))
write_models(ARGS[0], models)
