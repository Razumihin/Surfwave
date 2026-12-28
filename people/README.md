# The surfers

A man and a woman, each with clothes for warm and for cold water. Scripts in headless Blender (5.3.1; anything from 4.0 on works) make both:

    people/build.sh            # some eight minutes; `people/build.sh rig` redoes only rig and actions

| File | What |
|---|---|
| `cast.py` | Who they are: build, face, skin, eyes, hair. **Change the people here.** |
| `human.py` | MakeHuman's body: shapes mixed, joints, weights, things fitted to it. |
| `anatomy.py` | Where this person's joints are. |
| `muscle.py` | Collar bones, muscles, tendons, kneecaps: ridges and hollows laid on MakeHuman's smooth body. |
| `outfits.py` | The clothes: cut, draped and painted. |
| `looks.py` | Skin, eyes, brows, lashes, hair. |
| `shop.py` | Tools: cutting, fitting, unwrapping, and painting by place on the body. |
| `rig.py`, `actions.py` | Skeleton, weights, handles; every action, key by key. |
| `build.py`, `export.py`, `look.py` | The pipeline, the .glb, pictures while working. |
| `scrub.py` | Takes your user name out of the .blend files. Run it after saving one by hand, before sharing it. |

## What comes from where

Body shape, skin photographs, eyes, lashes, brows and hair strips are MakeHuman's, all released as CC0: from the data
of MPFB 2.0.18 (extensions.blender.org) and the packs `makehuman_system_assets` (everything else) and `skins01` (her skin, by
onlytheghosts), both at static.makehumancommunity.org. `makehuman/` holds only the
files these two need; for another skin, hairstyle or shape take the file from there. The add-on itself is not needed.

MakeHuman's upper arms come out shorter than the forearms and the hands too long; `limbs` in `cast.py` sets that right. `build`
there says how much of the relief in `muscle.py` shows. The pictures are laid out by `Map` in `shop.py`, without baking in Cycles.

The clothes are made here. MakeHuman's body comes with a second skin around it; that is cut along hems and
necklines, stretched over the body (never closer than the thickness of the material), and given edges as thick as the cloth:

- Boardshorts (his long, hers short): widened toward the hem, then dropped onto the body by Blender's cloth solver.
- Surf top: stretched flat over the body, over the waistband.
- Winter wetsuit: 4 mm rubber with a chest zip, separate boots with soles, five-finger gloves over the sleeves, and a
  hood wrapped round skull and ears whose lower end goes inside the collar.

Skin that clothes cover is cut away, and its part of the picture is plain skin colour.

What people and clothes look like was checked against photographs of surfers on Wikimedia Commons (categories Female
surfers, Male surfers, Wetsuits), and how they stand and move against footage of surfing at Pipeline; no photograph of a real person was used as a model or a texture for these two.

## Animating by hand

1. Open `man.blend` or `woman.blend`. The board is there to animate against and is not exported.
2. Select the rig, Pose Mode, and pick an action in the Action editor. Move the handles: `ctrl_hand`,
   `ctrl_foot` (IK), `ctrl_elbow`, `ctrl_knee` (where they point), and rotate the trunk, head and fingers.
3. Save, then

       /Applications/Blender.app/Contents/MacOS/Blender -b people/man.blend --python people/export.py

Running `build.sh` again replaces hand-made changes with what is in `actions.py`. The poses there are written once and
fitted to each body (`fitted`), so a change there reaches both.

Keep the action names, and keep these meanings: `sit_down`, `duck_dive`, `pop_up`, `crouch` run from
their first frame (not at all) to their last (completely); `carve_left`, `carve_right`, `pump`, `trim` and `tube` are
added to the stance as the difference from their own first frame; `fall_off` runs from losing
balance to meeting the water; `paddle`, `glide`, `sit`, `ride`, `wipeout` (under water) and `tread` loop. Feet in the riding actions belong where the first frame of `crouch` has them.

How a hand is held is one word per key in `actions.py`, from the list `HANDS`.

## In the game

Meshes named `*_warm` and `*_cold` are shown for that water, the others always. `app/sim/src/actions.rs` reads
skeletons and actions from the .glb files; `body.rs` picks and blends them from the physics; `app/game/src/rider.rs`
puts the result on the skinned meshes. Helper bones (`*_half`, `forearm_twist`) are worked out there and keep joints
from collapsing.
