# Surfwave: a Pacific reef break driven by measured swell

![Riding the biggest Waimea swell](whitewater_view.png)

    buoy spectrum -> shoal + refract to reef edge -> individual waves -> solved breaking slices -> 3D peel -> board

Run (Rust 1.97.1 is pinned for this folder and installed by rustup on first use):

    cd app && cargo run

| Where | What |
|---|---|
| `app/sim` | Spectrum, reef, wave library, board and rider physics, skeleton and body mesh, session. No engine dependency. |
| `app/game` | Bevy 0.20: water, sky and spray shaders (WESL), surfer, surfboard, wake, island, cameras, controls. |
| `app/data` | Wave library (`lib*`) and buoy spectra (`buoys.json`). |
| `data/fetch_buoys.py` | Refreshes `buoys.json` with the last 45 days from NOAA NDBC. |
| `solver/` | C++ potential-flow solver for overturning waves, and the script that bakes its output. |
| `godot/` | The original prototype, kept as the reference for the port. |

## Controls

A/D lean up/down the face: tap to shift your line, hold to build a carve, let go to hold the line.
W/S weight on the front/back foot (back stalls). Hold Shift to crouch and
release it in a turn to pump for speed. P autopilot, C camera, N next wave, 1-6 buoy data,
7-9 ideal swell, Space pause.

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
- `body.rs`: the pose is computed every frame, not keyframed: feet planted by IK, body stacked along
  gravity plus acceleration, arms counterbalancing the turn.
- `body_mesh.rs`: the skin is built from blended distance shapes and weighted to the skeleton in code.

To reshape the reef change `edge_slope()` in `app/sim/src/reef.rs`; the shader follows automatically.

Checks:

    cd app
    cargo test -p surfwave-sim -- --nocapture   # physics, including 36 rides recorded from Godot
    cargo run -- --shots <dir>                  # save every camera view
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

Known limits: the reef is fictional and is turned to face each buoy's average swell. Waves over 4.6 m
are capped to the largest shape in the library. Each spectral wave becomes a solitary wave of the same
height, so period sets the timing but not the shape. The whitewater is
solved in cross-section: its raggedness along the crest is added, not simulated.
Slices do not exchange water along the crest and waves do not interact. The board stays on the surface (no airs). The live water covers 9 m around the board, does not change the big wave.
