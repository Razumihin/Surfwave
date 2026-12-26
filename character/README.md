# The surfer

Built from nothing by scripts in headless Blender (4.5 LTS): no downloaded meshes, textures or add-ons.

| File | What |
|---|---|
| `build_surfer.py` | The whole pipeline, about three minutes. Writes `surfer.blend` and `../app/game/assets/surfer.glb`. |
| `sdf.py` | Sculpting tools: smooth unions, cuts and lofts, meshed through OpenVDB. |
| `anatomy.py` | The body from measurements: joints, bones, muscles, face, hands, feet. |
| `garments.py` | Rash guard and boardshorts, cut from the body and draped by Blender's cloth solver. |
| `hair.py` | Locks combed over the skull. |
| `paint.py` | Colours and roughness of skin and cloth, painted on the detailed sculpt and baked. |
| `rig.py` | Skeleton, weights, IK handles. |
| `actions.py` | Every action, key by key, with a list of what drives each one in the game. |
| `export_surfer.py` | `surfer.blend` -> `surfer.glb`. |
| `look.py`, `preview.py`, `check_ik.py` | Pictures and checks while working. |

Rebuild everything:

    /Applications/Blender.app/Contents/MacOS/Blender -b --factory-startup --python character/build_surfer.py

Only the rig and actions, reusing the last mesh (seconds): add `-- rig`.

## Animating by hand

1. Open `surfer.blend`. The board is there to animate against and is not exported.
2. Select the rig, Pose Mode, and pick an action in the Action editor. Move the handles: `ctrl_hand`,
   `ctrl_foot` (IK), `ctrl_elbow`, `ctrl_knee` (where they point), and rotate the trunk, head and fingers.
3. Save, then

       /Applications/Blender.app/Contents/MacOS/Blender -b character/surfer.blend --python character/export_surfer.py

Running `build_surfer.py` again replaces hand-made changes with what is in `actions.py`.

Keep the action names, and keep these meanings: `sit_down`, `duck_dive`, `pop_up`, `crouch` run from
their first frame (not at all) to their last (completely); `carve_left`, `carve_right`, `pump` and `tube` are
added to the stance as the difference from their own first frame; `paddle`, `glide`, `sit`, `ride` and
`wipeout` loop. Feet in the riding actions belong where the first frame of `crouch` has them.

## In the game

`app/sim/src/actions.rs` reads skeleton and actions from the `.glb`; `body.rs` picks and blends them from the
physics, balances the body, plants the feet and lets the limbs lag; `app/game/src/rider.rs` puts the result on the
skinned mesh. Helper bones (`*_half`, `forearm_twist`) are worked out there and keep joints from collapsing.
