# How Surfwave works

    buoy spectrum -> shoal + refract to reef edge -> individual waves -> solved breaking slices -> 3D peel -> board

## The reefs

The two Pacific places share one fictional coral reef. The Icelandic ones have their own (`Break` in `reef.rs`):

| | Coral ledge | Boulder point, Thorlakshofn | Lava shelf, Hopsnes |
|---|---|---|---|
| Slope of the bed | 1:8 | 1:20 (the depths say 1:16 to 1:30) | 1:14 |
| Peel | 7-8 m/s | an even 7-10 m/s for 340 m | 12 m/s, easing to 9 |
| Break to shore | wide lagoon | about 100 m | about 150 m |

A 12 s swell from 200 degrees was marched over EMODnet's depths (emodnet-bathymetry.eu; cells of 50 x 115 m) and
timed along the 4 m contour; the edge of each reef is shaped to peel the same. Waterlines are OpenStreetMap's
(ODbL), smoothed. Each slope has its own solved waves. What the depths do not show is invented: the ledge where one
takes off, bumps in the wall, and everything under about 100 m in size. The Hopsnes lighthouse really stands some
900 m from the rideable corner; here it is nearer.
The other way, to the left, every reef has the same wall: the coral reef's right in a mirror (`far_slope`), somewhat slower
because most swells run against it, and shorter, some 200 m: beyond `left_end` the edge straightens and the rest breaks all at
once. That side is invented for the Icelandic reefs too.
To add a place: a station in `data/fetch_buoys.py`, an entry in `PLACES`, a picture from `solver/panorama.cpp`.

## Catching a wave

Waves stand up first at the peak (`PEAK` in `reef.rs`) and peel away from it both ways: rights toward +z, lefts toward -z.
Where the surfer lies decides which it will be (`side_of`), and `Surfer::side` keeps it from when they stand up; it
turns round what is ahead, where the ride ends and what the pilot steers by, while lean, roll and forces are the
board's own left and right on either side. `tests/lefts.rs` rides a reef and its mirror image and fails if the two rides
differ. The way from one side to the other leads round outside the peak, where waves break first. Too early and the wave is not
steep enough to slide down, too late and it throws you: a paddler has a window of about half a second. So
going for a wave is one decision, and the surfer works out the rest: `Surf::go` rehearses different starting
times and paddling strengths with the same physics as the ride and uses the one that ends best. Paddling can
be up to four times as strong as a real surfer's when that is what it takes; the wave still has to pick the
board up. `Surf::choose` turns down only the smallest waves of a sea (`WORTH`) and those that no way of going for them
makes. A wave that cannot be made is let go by, unless the player presses go with it right there (`Surf::at_hand`,
`daring`): then they stand up as soon as the board is carried (`Surfer::can_stand`), and what comes of it is up to the
physics. A surfer left alone holds their place in the lineup.
Nothing in play cuts to another place or time. After a fall or a ride the surfer gets back on the board where they
are (`Surf::mount`), and a wave can be caught at any station along the reef where rehearsal says so (`Surf::seek`).
What would take minutes is shortened (`Trip`): a lull runs fast while the surfer sits still, and the long way back to
the peak is watched from a camera that stays where it is, with the surfer moved over the water without forces. A
camera that goes along would make it look as if the sea ran past them; that is also why the clock never runs fast
while someone paddles close by. `Reef::hem` keeps everyone
between the open sea and the shallows. `tests/staying.rs` plays sessions and fails if anyone jumps.
`tests/takeoff.rs` maps the window for an unaided paddler and plays the game as several kinds of player and counts
the waves let by.

## Large waves

The reefs were solved with 6 m of water at their foot, which lets by waves of up to 4.6 m. A higher one breaks the same
way in deeper water, further out. The equations do not care about size (Froude), so `Reef::make_wave` takes the largest
solved wave and scales everything: lengths by `grown`, times and speeds by its root. It ends at 9 m (`HIGHEST`), about
the size of Pipeline's second reef on a big day. `tests/large.rs` holds it to that.

- What does not scale has to be added, or a large wave looks like a small one seen from close by. In `water.wesl`:
  ribs on the face, larger billows in the foam. In `spray.wesl`: larger clouds of mist, but drops of the same size.
- The teeth of broken water along the crest get longer with the wave, or its splash stands up in spires.
- A large wave is faster than the ones around it only where it was solved. Outside that it eases to their speed
  (`Reef::run_on`); on the reef flat its bore may still run down a small one and swallows it (`sea_share`).
- No arms can catch such a wave. The help with paddling grows with it, as if a jet ski gave a tow, and one waits
  further out (`outside`). At Grindavik most of the large ones close out on the fast section.

## How the live water works

A full 3D particle simulation was measured first (`cargo run -p gpubench`): on an M4, 7 m3 of water at
8 cm resolution takes a whole 60 fps frame, too little and too coarse to carry a board. Instead:

- `layer.rs`: free-surface waves on a 9 m x 9 m grid at 7 cm, solved by FFT so every ripple length has
  its true speed. Tested against wave theory, Kelvin's wake angle and towing-tank drag of planing hulls.
- `patch.rs`: wraps that grid onto the curved, moving wave and carries it with the wave's own water. Its rows line
  up square to the reef, not along the points of the wave library, or wakes and forces come out sheared. In calm
  water, where those points are a metre apart, it is drawn on a mesh of its own (`own_grid` in `water.rs`). The
  board's weight presses on it; its slope pushes back as drag and side force, and bumps jolt the board.
  Droplets are thrown by the rail, fly, and leave foam where they land.

## How the surfer works

- `surfer.rs`: planing lift and drag, fins and buried rail as lifting surfaces that can stall into a
  slide, and a rider who steers by leaning. A lean only holds if a turn supports it.
- `people/`: a man and a woman, shaped from MakeHuman's body (CC0), dressed, rigged and animated by scripts in
  Blender and exported to `man.glb` and `woman.glb`. Its README tells how to rebuild them or edit the animations by hand.
  Each wears light clothes in warm water and a hooded wetsuit, boots and gloves in cold: the place decides.
- `actions.rs` picks and blends those animations from what is happening: paddle stroke, sitting, diving,
  standing up, lean, crouch, load. `body.rs` keeps them true to the physics: feet planted on the deck by IK,
  body balanced against gravity plus acceleration, every joint following as a damped spring. It also lets the fingers hang
  loose while riding (`LOOSE`) and stops wrists from bending further sideways than wrists do (`ASIDE`).
- Jumps (`Air` in `surfer.rs`): the water can push the board but hardly pull it. Where it drops away faster than the board falls,
  and the board is rising at more than `LAUNCH`, `launch` lets go of it, and `fly` is free fall with a rider who can turn it. Two
  things are for the fun of it: the lip kicks a little harder than it would (`KICK`), and carries a fast rider along so that they come
  down just before the crest (`thrown`). Landing costs balance by how hard the board hits and how far it points from where it is going.
  Behind the wave the ride ends quietly (`End::Over`). `tests/airs.rs` jumps on every reef, and fails if a quiet ride leaves the water.
- A fall (`Fall` in `surfer.rs`) starts from the posture of that moment and turns over according to its cause: over the
  nose, over the low rail, with the lip, off swept feet, or sitting back when the wave is lost. The wave holds the body
  under for longer the bigger it is; then it floats up, head first, and treads water beside the board on its leash.
- Getting back on (`over_the_tail` in `body.rs`): the board comes round with its tail toward the surfer, who puts both hands
  on it, kicks, and slides on over the edge. After a ride they lie down as they got up, the other way round.
  `tests/climbing.rs` fails if any bone passes through the board.

To reshape the reef change `edge_slope()` in `app/sim/src/reef.rs`; the shader follows automatically.

## Rebuilding the waves

Rebuild the wave libraries (`bake.sh` lists the three slopes; a few minutes each, on ten cores). By hand:

    cd solver && mkdir -p lib
    F="-O3 -ffast-math -fno-finite-math-only -std=c++17 -framework Accelerate"   # Linux: g++, and -pthread -l:liblapack.so.3 for the framework
    clang++ breaker.cpp $F -o breaker && clang++ whitewater.cpp $F -o whitewater
    for h in 0.34 0.40 0.46 0.53 0.61 0.70; do ./breaker $h 0.35 0.125 lib/h$h.bin; done
    while read h k; do ./whitewater lib/h$h.bin $k 0.35 0.125 0.0145 190 lib/w$h.bin 6 $([ $h = 0.70 ] && echo 2) > lib/w$h.log; done < starts.txt
    python3 bake_lib.py ../app/data $(while read h k; do echo "$h=lib/h$h.bin,lib/w$h.bin,$k"; done < starts.txt)

`starts.txt` holds the frame at which each wave is handed over, a few frames before its lip lands. The last
argument of `whitewater` prints the lip position from both solvers over that overlap; one more is a seed.
The splash is chaotic, so another seed, compiler or machine gives another one; `bake.sh` notes the wave that needs seed 2.

## How the whitewater works

- `solver/whitewater.cpp` takes the exact water state from the overturning solver just before the lip lands
  and continues with a 2D free-surface Navier-Stokes solver (APIC particles, 9 cm cells on the 6 m reef):
  impact, splash-up, tube collapse, bore. The two solvers agree on the lip to a few centimetres.
- `bake_lib.py` turns that into the outline of the water, its speed, trapped air and droplet tracks.
- The solver's box has a seaward wall that echoes. `bake_lib.py` smooths those echoes out of the calm water behind
  the breaker, and eases both ends of the box into the water beyond; a step there shows as ripples racing along the reef.
  For the same reason only water under foam is ragged (`Reef::torn`), and neighbouring waves are joined along a steadied
  crest line (`Reef::steady`), not at the highest splash of the moment.
- The solver's surface is made of particles and grainy by a few cm. Where no foam hides that, `still_water` smooths it,
  and the mesh points move steadily from row to row: either fault flashes around the falling lip.
- The game replays it along the reef with a ragged edge. Droplets finer than the simulation are added on
  top, driven by how fast the simulated splash is moving. The simulated speed shoves the board.

## How the surface is drawn

The mesh carries the shape of the waves; everything finer is worked out per pixel in `water.wesl`, where it cannot
crawl or flash as the mesh moves. Detail that a mesh drops because it is too wide belongs there, not in the mesh.

- The slopes of the wind chop (`chop_at`) are per pixel, so waves on a coarse mesh have them too. What is too fine for
  a pixel is not dropped but counted as roughness: it blurs the mirrored sky, dims it toward the horizon and widens
  the sun's glitter. Gusts roughen the water in passing patches.
- Foam is lit by its lumps and by its heaps of bubbles, not by the facets of the mesh, which look like crumpled paper.
- A broken wave leaves foam behind (`wake`): lace and milky water from where it first broke up to the bore, gone after
  some 13 s. The next wave lifts it up its face. It is worked out from the waves' timing; nothing is stored.
- The splash is solved in cross-section, so a jet would be drawn out along the crest into a wall. The mesh keeps only the
  body of the splash and the foot of its jets (`burst` in `corner`); `spray.wesl` throws the rest up as bursts of drops
  and wisps of mist (`mist.wesl`; the board's own spray in `drops.wesl` is made of the same). Thick foam is textured from three sides (`heaps_at`), or its steep faces would smear.
- Wind off the land tears a veil of water off the crest where the wave stands up and carries it out to sea (`spindrift` in
  `spray.wesl`); `update_spray` in `water.rs` looks up where the crest is and how hard it is torn.
- Light goes deep into thick foam, so it is lit by its big billows (`form`), not by facets or creases of the surface.
- The board's foam trails behind it in threads, along the way it has come (`run`).
- As the lip lands, the points of the outline take new places within a few rows, which kinks its edge. `corner` averages
  them over a short stretch of the crest (`landing`), and the edge of the lip is torn into fingers (`tip`).
- The hollow wall is a mirror bent round the tube, which would draw the sun as one hard white line along it. So `corner`
  finds what of it lies in the shade of the lip (`shaded`), and ripples too small to see count as roughness there too.
- Under a lip that is coming down, the water mirrors only the open end of the tube, and foam is lit through green water.

- The water is drawn after the board and the surfer, over a picture of them (Bevy's transmission pass) and knowing how
  far off they are (depth prepass). So it shows what of them is under it, bent by the ripples and fading with depth,
  mirrors what stands on it (`mirrored_body`), carries their shadow, and froths where it laps at them. All this is worked
  out only within a few metres of the surfer.

## How the surfer and the board are lit

`rider.wesl` lights them with what lights the water: the painted sky, the sun, the shadows of the clouds, and the sea from
below. `wet.rs` feeds it and lists what things are made of (`Stuff`).

- Light goes round in skin before it comes out, red the furthest (`bleed`), which softens the edge of the shade. Pores,
  creases and changes of tone finer than the pictures come from the noise texture.
- Everything has a film of water with a shine of its own over the shine of what is below: runs and beads on skin and rubber,
  sheets running to the tail over the glass of the board, beads on the wax. It is wetter near the sea.
- Hair shines across its strands. It is left out of the depth prepass (`WetMaterial<false>`), as its soft edges would cut
  holes there.
- `scenery/board.py` paints the board, half a millimetre to a pixel: resin colours, stringer, glass cloth, wax, foam rubber
  under the back foot, fin boxes and knocks. `hull` in `rider.rs` lays it on by the distance round from the middle, with the
  outline and section that the script has too: change them in both.

## How the sky works

The clouds are marched through afresh for every point of the screen, so they are as sharp as the screen is. That is
affordable because everything that stays the same at a place is worked out once, when we come to it.

- `cumulus.rs` grows the bodies of the clouds as cumulus grow: towers on a common flat foot, lumps on the towers, lumps on
  those. It keeps the distance to the nearest cloud in a block 16 km wide that repeats sideways. A cloud made by
  thresholding noise is a hill with noise on it, and its tops come out as cones.
- `cumulus.wesl` adds what is finer than the block (32 m): domes with creases, down to the size of a point on the screen,
  torn feet, sides that dry up.
- The march is decoupled (after Kulla 2011): it first finds only where the cloud is, leaping as far as the block says it
  may, then lights two depths in each stretch of cloud. How much cloud lies toward the sun and how much sky is seen has
  been worked out for the whole block beforehand (`shine` in `skymap.wesl`); only the last 60 m are looked up in detail.
- The sun stands still and the wind carries the clouds along whole, so that light stays true. They always leave a gap at
  the sun, as the light on the coast is baked with the sun out. The sea gets their shadows, the land for that reason none.
- `scenery/cirrus.py` makes the ice cloud: tufts strewn about, each smeared along a wavering wind until its crystals are gone.
- `air.wesl` is sunlight scattered by air, salt haze and ozone, summed up along the line of sight (after Hillaire 2020).
- The water mirrors a smaller picture of all this (`sky.wesl`), as does the haze over it. A new one is painted every 3 s, a
  strip per frame, while the two before it melt into each other, each shifted by the wind to where its clouds are by then.
- `Light` in `place.rs` sets haziness, cloudiness (over 0.2 the sky is a broken sheet) and strength of each place. `haze` there has to stay close to the
  horizon of the painted sky, as the far mountains fade into it.
- `lens.rs` adds what a camera does, before the tone curve: glare when the sun is in view, darker corners, a trace of
  colour fringe, sharpening and grain.

## How the land works

Everything on land is modelled by scripts in `scenery/` and rendered in Blender; nothing is downloaded, so there
are no outside sources or licences. (Photographs on Wikimedia Commons were looked at for reference, not used.)

| Script | Makes | What it is |
|---|---|---|
| `ground.py` | `ground.png`, `ground_shape.png` | Sand, turf, forest floor, boulders, moss, broken lava and bare rock, built piece by piece on repeating squares and photographed from above: colour and height, slope and shade. |
| `buildings.py` | `buildings.bin`, `buildings.png` | 20 models: beach houses, lifeguard tower, fales, church, Icelandic houses, fish works, both lighthouses, a trawler, a canoe. Light, eave shadows and wear are baked in, in the sun of their own place. |
| `rocks.py` | `rocks.bin` | Lava blocks, boulders and rock shelves in three grades of detail. |
| `cirrus.py` | `cirrus.png` | Streaks of ice cloud. Runs in plain Python with numpy, scipy and Pillow. |
| `board.py` | `board.png`, `board_shape.png` | The surfboard: colour; slope, roughness and wax. `python3 scenery/board.py app/game/assets`, with numpy and Pillow; under a minute. |
| `plants.py` | `plants.png` | Cards showing pictures taken from eight directions, so 45,000 trees cost two triangles each. |

- `world.rs` lays out each coast and places all this; `scenery.rs` loads it. `Place::shore()` is the waterline, which
  the water shader gets as a table. Terrain and shoreline do not depend on `scenery/`.
- `land.wesl` lays the materials by what each corner of the ground says it is: high parts of one show through low
  parts of the next, and snow fills hollows first. With distance a larger, turned copy takes over, so squares do not
  show. `coat()` there lists what each place is made of. Stones take the rock from three sides and are black where wet.
- Shadows of trees, houses and stones on the ground are worked out once at the start (`Shade` in `scenery.rs`).
- The sun must not move: it is baked into plants, buildings, shadows and the horizon. If a `Light` in `place.rs`
  changes, change it in `buildings.py`, `plants.py` and `panorama.cpp` too.
- Mountains and their clouds are one picture on the sky dome, shifted a little as the camera moves. Waimea's is laid
  out like Oahu's North Shore (Koolau range left, Kaala and Kaena Point right), not measured from it.
- The lighthouses follow the real ones: Hopsnes an orange tower with a red lantern, Hafnarnes at Thorlakshofn a bare
  slab of concrete.

Rebuild with Blender 5.3.1, on a Mac as written here, elsewhere with its own path to Blender; the graphics card is used if there is one (each script takes a list of numbers, so jobs can run side by side; `cargo build` afterwards, as the models
are part of the program):

    bl() { /Applications/Blender.app/Contents/MacOS/Blender -b --factory-startup --python "$@"; }
    bl scenery/rocks.py -- app/game/assets/rocks.bin
    for s in ground buildings; do bl scenery/$s.py -- /tmp/$s; bl scenery/$s.py -- /tmp/$s join app/game/assets; done
    bl scenery/plants.py -- /tmp/plants; bl scenery/plants.py -- /tmp/plants join app/game/assets/plants.png
    cd solver && clang++ panorama.cpp -O3 -ffast-math -std=c++17 -lz -o panorama && ./panorama ../app/game/assets/horizon.png

`panorama.cpp` lists the commands for the other three horizons. `buildings.py -- /tmp/buildings 8 look` also saves a
view of model 8.

## Known limits

The coral reef is fictional and is turned to face each buoy's average swell. Waves over 4.6 m
all have the largest shape in the library, scaled, and end at 9 m. Each spectral wave becomes a solitary wave of the same
height, so period sets the timing but not the shape. The whitewater is
solved in cross-section: its raggedness along the crest is added, not simulated.
Slices do not exchange water along the crest and waves do not interact. The live water covers 9 m around the board, does not change the big wave.
