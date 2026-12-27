"""man.blend or woman.blend -> app/game/assets/*.glb. Use this after editing the .blend by hand:

    /Applications/Blender.app/Contents/MacOS/Blender -b people/man.blend --python people/export.py
"""
import os
import bpy


def run(here, who, say=print):
    out = os.path.join(here, "..", "app", "game", "assets", who + ".glb")
    bpy.ops.object.select_all(action="DESELECT")
    for o in bpy.data.objects:
        if "not exported" not in o.name:
            o.hide_set(False)
            o.select_set(True)
    bpy.ops.export_scene.gltf(filepath=out, export_format="GLB", use_selection=True, export_yup=True, export_apply=False,
                              export_animations=True, export_animation_mode="ACTIONS", export_force_sampling=True, export_frame_step=1,
                              export_optimize_animation_size=False, export_anim_single_armature=True, export_reset_pose_bones=True,
                              export_def_bones=True, export_skins=True, export_influence_nb=4, export_all_influences=False,
                              export_tangents=True, export_image_format="AUTO", export_morph=False, export_lights=False, export_cameras=False,
                              export_rest_position_armature=True)
    say(f"{who}.glb: {os.path.getsize(out) / 1e6:.1f} MB")


if __name__ == "__main__" and bpy.data.filepath:
    run(os.path.dirname(os.path.abspath(bpy.data.filepath)), os.path.splitext(os.path.basename(bpy.data.filepath))[0])
