"""How far soles and palms are from the board's deck, measured on the skin itself."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bpy
import numpy as np
from actions import deck
rig, skin = bpy.data.objects["Surfer"], bpy.data.objects["Skin"]
names = [g.name for g in skin.vertex_groups]
def part(prefixes):
    ids = {i for i, n in enumerate(names) if n.startswith(prefixes)}
    return np.array([v.index for v in skin.data.vertices if sum(g.weight for g in v.groups if g.group in ids) > .5])
for name, at, what in (("crouch", 0, "foot"), ("crouch", 1, "foot"), ("carve_right", 1, "foot"), ("glide", 0, "hand"), ("pop_up", .29, "hand"), ("duck_dive", .62, "hand"), ("sit_down", .3, "hand")):
    a = bpy.data.actions[name]
    rig.animation_data.action = a
    rig.animation_data.action_slot = a.slots[0]
    f = a.frame_end * at
    bpy.context.scene.frame_set(int(f), subframe=f % 1)
    o = skin.evaluated_get(bpy.context.evaluated_depsgraph_get())
    p = np.array([v.co for v in o.data.vertices])
    for s in (".L", ".R"):
        roots = ("foot", "toe") if what == "foot" else ("hand", "index", "middle", "ring", "little", "thumb")
        i = part(tuple(r + s if r in ("foot", "toe", "hand") else r + k + s for r in roots for k in ("1", "2", "3")))
        q = p[i]
        d = q[:, 2] - np.array([deck(x, y) for x, y in q[:, :2]])
        low = np.sort(d)[: len(d) // 6]
        print(f"{name:12} {at:.2f} {what}{s}: lowest {d.min()*1000:6.1f} mm, underside {np.median(low)*1000:6.1f} mm above the deck")
