# Surfwave: a Pacific reef break driven by measured swell

![Riding the biggest Waimea swell](whitewater_view.png)

    buoy spectrum -> shoal + refract to reef edge -> individual waves -> solved breaking slices -> 3D peel -> board

Run (Rust 1.97.1 is pinned for this folder and installed by rustup on first use):

    cd app && cargo run

| Where | What |
|---|---|
| `app/sim` | Spectrum, reef, wave library, board and rider physics, skeleton and animation blending, session. No engine dependency. |
| `app/game` | Bevy 0.20: water, sky and spray shaders (WESL), surfer, surfboard, wake, island, cameras, controls. |
| `app/data` | Wave library (`lib*`) and buoy spectra (`buoys.json`). |
| `data/fetch_buoys.py` | Refreshes `buoys.json` with the last 45 days from NOAA NDBC. |
| `solver/` | C++ potential-flow solver for overturning waves, and the script that bakes its output. |
| `solver/panorama.cpp` | The far mountains: uplift and river erosion, then one lit picture of the horizon. |
| `character/` | Blender: the surfer, his clothes, rig and animations. |
| `scenery/plants.py` | Blender: palms, trees and scrub modelled leaf by leaf and photographed for the game. |
| `godot/` | The original prototype, kept as the reference for the port. |

## Controls

**Press Space to catch a wave.** The surfer lines up, times the paddle, stands up and makes the first turn.
Then you steer. Every key does the same thing whichever camera is on: riding, left and right are the
surfer's own, so from a camera in front of them they look swapped.

| | Lying on the board | Riding |
|---|---|---|
| Space | go for the next good wave (a tap is enough) | |
| A / D | paddle along the reef (left / right looking out to sea) | steer: tap to shift your line, hold to carve, let go to hold the line |
| W / S | paddle out to sea / to the beach | weight on the front / back foot (back stalls) |
| Shift | duck dive | crouch; release in a turn to pump |

Paddling for the beach as a wave arrives also catches it; paddling any other way calls it off. P watches the
autopilot (any playing key takes over again), C camera, N next set wave, V fly over the scenery, 1-6 buoy data, 7-9 ideal swell,
Tab pause, Esc quit.

## Catching a wave

Waves stand up first at the peak (`PEAK` in `reef.rs`) and peel away from it. Too early and the wave is not
steep enough to slide down, too late and it throws you: a paddler has a window of about half a second. So
going for a wave is one decision, and the surfer works out the rest: `Surf::go` rehearses different starting
times and paddling strengths with the same physics as the ride and uses the one that ends best. Paddling can
be up to four times as strong as a real surfer's when that is what it takes; the wave still has to pick the
board up. A wave that cannot be made is let go by, and a surfer left alone holds their place in the lineup.
`tests/takeoff.rs` maps the window for an unaided paddler and plays the game as several kinds of player.

## How the live water works

A full 3D particle simulation was measured first (`cargo run -p gpubench`): on an M4, 7 m3 of water at
8 cm resolution takes a whole 60 fps frame, too little and too coarse to carry a board. Instead:

- `layer.rs`: free-surface waves on a 9 m x 9 m grid at 7 cm, solved by FFT so every ripple length has
  its true speed. Tested against wave theory, Kelvin's wake angle and towing-tank drag of planing hulls.
- `patch.rs`: wraps that grid onto the curved, moving wave and carries it with the wave's own water. The
  board's weight presses on it; its slope pushes back as drag and side force, and bumps jolt the board.
  Droplets are thrown by the rail, fly, and leave foam where they land.

## How the surfer works

- `surfer.rs`: planing lift and drag, fins and buried rail as lifting surfaces that can stall into a
  slide, and a rider who steers by leaning. A lean only holds if a turn supports it.
- `character/`: the surfer himself, sculpted, dressed, rigged and animated by scripts in Blender and exported
  to `surfer.glb`. Its README tells how to rebuild him or edit the animations by hand.
- `actions.rs` picks and blends those animations from what is happening: paddle stroke, sitting, diving,
  standing up, lean, crouch, load. `body.rs` keeps them true to the physics: feet planted on the deck by IK,
  body balanced against gravity plus acceleration, every joint following as a damped spring.

To reshape the reef change `edge_slope()` in `app/sim/src/reef.rs`; the shader follows automatically.

Checks:

    cd app
    cargo test -p surfwave-sim -- --nocapture   # physics, including 36 rides recorded from Godot
    cargo run -- --shots <dir>                  # save staged scenes from every camera
    cargo run -- --live <dir>                   # play normally for a minute, with pictures
    cargo run -- --bench                        # frame times without vsync

Rebuild the wave library (about four minutes; every step has to finish before the next):

    cd solver && mkdir -p lib
    F="-O3 -ffast-math -fno-finite-math-only -std=c++17 -framework Accelerate"
    clang++ breaker.cpp $F -o breaker && clang++ whitewater.cpp $F -o whitewater
    for h in 0.34 0.40 0.46 0.53 0.61 0.70; do ./breaker $h 0.35 0.125 lib/h$h.bin; done
    while read h k; do ./whitewater lib/h$h.bin $k 0.35 0.125 0.0145 190 lib/w$h.bin 6 > lib/w$h.log; done < starts.txt
    python3 bake_lib.py ../app/data $(while read h k; do echo "$h=lib/h$h.bin,lib/w$h.bin,$k"; done < starts.txt)

`starts.txt` holds the frame at which each wave is handed over, a few frames before its lip lands. The last
argument of `whitewater` prints the lip position from both solvers over that overlap.

## How the whitewater works

- `solver/whitewater.cpp` takes the exact water state from the overturning solver just before the lip lands
  and continues with a 2D free-surface Navier-Stokes solver (APIC particles, 9 cm cells on the 6 m reef):
  impact, splash-up, tube collapse, bore. The two solvers agree on the lip to a few centimetres.
- `bake_lib.py` turns that into the outline of the water, its speed, trapped air and droplet tracks.
- The game replays it along the reef with a ragged edge. Droplets finer than the simulation are added on
  top, driven by how fast the simulated splash is moving. The simulated speed shoves the board.

## How the land works

- The beach, bluff and houses are geometry built in `world.rs`. `shore()` there is the waterline, mirrored in
  `water.wesl`; the reef pass opens into a bay.
- Plants are cards showing pictures rendered in Cycles in the game's own sunlight from eight directions, so
  45,000 trees cost two triangles each. The sun must not move: it is baked into them and into the horizon.
- Mountains and their clouds are one picture on the sky dome, shifted a little as the camera moves. It is laid
  out like Oahu's North Shore (Koolau range left, Kaala and Kaena Point right), not measured from it.

Rebuild both (about two minutes, needs Blender; three plant jobs can run side by side):

    cd solver && clang++ panorama.cpp -O3 -ffast-math -std=c++17 -lz -o panorama && ./panorama ../app/game/assets/horizon.png
    cd .. && B=/Applications/Blender.app/Contents/MacOS/Blender
    $B -b --factory-startup --python scenery/plants.py -- /tmp/plants
    $B -b --factory-startup --python scenery/plants.py -- /tmp/plants join app/game/assets/plants.png

Known limits: the reef is fictional and is turned to face each buoy's average swell. Waves over 4.6 m
are capped to the largest shape in the library. Each spectral wave becomes a solitary wave of the same
height, so period sets the timing but not the shape. The whitewater is
solved in cross-section: its raggedness along the crest is added, not simulated.
Slices do not exchange water along the crest and waves do not interact. The board stays on the surface (no airs). The live water covers 9 m around the board, does not change the big wave.
