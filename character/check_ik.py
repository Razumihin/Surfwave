"""Do the hands and feet reach their handles, and do elbows and knees bend toward theirs?"""
import bpy
rig = bpy.data.objects["Surfer"]
dg = bpy.context.evaluated_depsgraph_get()
bad = 0
for a in bpy.data.actions:
    rig.animation_data.action = a
    rig.animation_data.action_slot = a.slots[0]
    for i in range(9):
        f = a.frame_end * i / 8
        bpy.context.scene.frame_set(int(f), subframe=f % 1)
        p = rig.evaluated_get(bpy.context.evaluated_depsgraph_get()).pose.bones
        for s in (".L", ".R"):
            for u, l, g, k in (("upper_arm", "forearm", "ctrl_hand", "ctrl_elbow"), ("thigh", "shin", "ctrl_foot", "ctrl_knee")):
                A, B, C = p[u + s].head, p[l + s].head, p[l + s].tail
                ax = (C - A).normalized()
                off = (B - A) - ax * (B - A).dot(ax)
                w = p[k + s].head - A
                w = w - ax * w.dot(ax)
                miss = (C - p[g + s].head).length
                turn = off.angle(w) * 57.3 if off.length > .02 else 0
                if miss > .012 or turn > 8:
                    bad += 1
                    print(f"{a.name:12} {i/8:.2f} {l+s:10} misses by {miss*100:5.1f} cm, bends {turn:4.0f} deg off")
print("problems:", bad)
