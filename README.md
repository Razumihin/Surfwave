# Surfwave

A surfing game where the waves are real: the swell comes from ocean buoys, the breaking waves are solved from the
equations of water, and the board rides on the pressure that water puts on it.

![Dropping into a 7 m wave at Waimea Bay](docs/images/drop.jpg)

| | |
|---|---|
| ![A left on Tutuila, seen from inside the tube](docs/images/tube.jpg)<br>A left on Tutuila, seen from inside the tube | ![In the air off the lip at Waimea](docs/images/air.jpg)<br>In the air off the lip at Waimea |
| ![A bottom turn at Thorlakshofn, Iceland, in a winter wetsuit](docs/images/iceland.jpg)<br>A bottom turn at Thorlakshofn, Iceland, in a winter wetsuit | ![Carving on a left on Tutuila](docs/images/left.jpg)<br>Carving on a left on Tutuila |

All pictures are straight from the game and not retouched; only the text on the screen is turned off in most of them.

**The waves**
- **Measured swell.** Wave spectra from NOAA buoys in Hawaii and American Samoa, and from a wave model for Iceland.
- **Solved, not animated.** A potential-flow solver overturns the wave, a Navier-Stokes solver takes over where the lip
  lands. They throw, barrel and peel both ways from the peak, up to 9 m high.
- **A wave lab** to shape your own swell and reef, then surf it.

**The surfing**
- **A board that planes, carves and stalls.** Lift, drag, fins and rail, on live water that the board itself disturbs.
- **Easy to start, hard to master.** One key catches a wave and gets you up. Or pick the moment and stand up yourself.
- **Rights, lefts and airs.** Ride either side of the peak. Hit the lip with speed and the board leaves the water: spin, and
  land it, or not.
- **Keyboard or game controller**, with a stick that leans by degrees and a rumble when you land. The mouse turns the camera.

**The place**
- **Four coasts** with their own reefs, light and buildings, from jungle ridges to a lava point with a lighthouse.
- **Water, sky and spray** with volumetric clouds, foam that tears and drifts, and the reef showing through.
- **Two surfers**, animated by what is happening to them, wipe-outs included, and dressed for the water they are in.

## Run it

You need [Rust](https://rustup.rs) (the right version installs itself on first use) and a graphics card that Bevy
supports. On a Mac also the Xcode command line tools.

    git clone https://github.com/Razumihin/Surfwave.git
    cd Surfwave/app
    cargo run

The first build takes several minutes. Everything the game needs is in the repository, some 400 MB. It runs at about 60
frames a second on macOS (Apple M4) and on Linux (GeForce RTX 3080 in a laptop). Windows should work but is untested.

![The start menu, choosing a surfer](docs/images/menu.jpg)

The start menu picks who surfs, the place and the swell, and offers the wave lab and a flight along the coast. Esc
comes back to it from anywhere.

## Controls

**Your first wave:** press Space. The surfer lines up, times the paddle, stands up and makes the first turn. Then you steer:
tap A or D to shift your line, hold to carve, let go to hold the line.

**Standing up yourself.** Press Space again as the wave reaches you and you stand up as soon as it carries the board, without
waiting for the surfer to find the best moment. It also works when you paddle for the beach on your own, and on a wave
that the surfer is letting go by: those mostly throw you, but it is yours to try.

**After a ride.** The surfer is never moved behind your back: after a fall or a ride they climb back on the board right there,
and Space catches the next wave from that part of the reef. Only near the end of the ride, where little of it is left, do
they go back to the peak, on the same side: that long way is shown from afar, in some ten seconds. The clock runs fast only
while they sit and wait for a wave. W, A, S or D stops either at any point.

**Rights and lefts.** On which side of the peak you lie decides which way you ride. You start on the right; N at the peak
paddles over to its other side, for a left, and N again back. The surfers ride with the left foot forward, so with their
back to the wave on a left, and A leads up its face there, D down.

**Jumping.** Drop down the face for speed, then hold a hard carve up and over the lip, a little before it breaks. The key you
came up with does nothing more once you are in the air: let go to land straight, or press A or D again to spin, all the way round if
you are high enough. With speed the lip throws you back onto the face; go slowly, or far out on the shoulder, and you drop
down the back of the wave, where the surfer lies down on the board again. Too late, and the lip takes you.

Every key does the same thing whichever camera is on: riding, left and right are the
surfer's own, so from a camera in front of them they look swapped.

| | Lying on the board | Riding |
|---|---|---|
| Space | go for the next good wave from here (a tap is enough); with the wave right there, stand up on it | let the wave go: jump off over its back |
| N | paddle back up to the peak, for the longest ride; at the peak, over to its other side | |
| A / D | paddle along the reef (left / right looking out to sea) | steer: tap to shift your line, hold to carve, let go to hold the line |
| W / S | paddle out to sea / to the beach | weight on the front / back foot (back stalls) |
| Mouse | drag to turn the camera | drag to turn the camera |
| Shift | duck dive | crouch; release in a turn to pump |

| Any time | |
|---|---|
| C | next camera; drag with the left mouse button to turn it round the surfer, right-click to turn it back |
| P | watch the autopilot; any playing key takes over again |
| V | fly over the scenery, while lying on the board |
| L | wave lab |
| 1-3, 4-7 | measured swell, ideal swell |
| Tab | pause, also to look about |
| Esc | menu |

Paddling for the beach as a wave arrives also catches it; paddling any other way calls it off. Some 25 m from the
beach it gets too shallow: a ride ends there, and nobody paddles further in.

**With a game controller** the stick leans by degrees, for finer lines than keys can draw. Just start using it; the prompts
follow whatever you touched last. The buttons are named as on an Xbox controller.

| | Lying on the board | Riding |
|---|---|---|
| Left stick | paddle | steer; up / down: weight on the front / back foot |
| A | go for the next good wave from here; with the wave right there, stand up on it | crouch; release to pump, or for a higher jump |
| B | | let the wave go |
| Y | back to the peak; at the peak, over to its other side | |
| Right / left trigger | duck dive / - | crouch / stall |
| Right stick | turn the camera; press it to turn back | the same |

Left bumper: next camera. Select: pause. Start: menu. Stick or D-pad and A work the menu and the wave lab. It rumbles when you
stand up, land and fall. The autopilot and picking swells by number are on the keyboard only.

## Wave lab

L opens sliders for the swell (height, period, direction, how clean the sets are), the wind chop, the peel and
the speed of time, with the break in view. Drag them or use the arrow keys; L again surfs the result.

![The wave lab, with a 6 m swell breaking on the reef](docs/images/lab.jpg)

- Peel reshapes the reef edge (`Reef::shape`): below about 70 % with the swell against that side, the wall comes
  down at once and there is nothing to ride. The surfer lets such waves go by.
- Direction favours one side: swell that slows the rights hurries the lefts.
- Period sets spacing and how much the swell grows over the reef, not the shape of the breaking wave: that comes
  from the solved library, which was made for one reef slope. Waves over 4.6 m are its largest ones scaled up, to 9 m.
- Wind chop is only drawn; the board does not feel it.

## Places

Each source of swell has the coast that lies behind it: shoreline, terrain, what grows and stands there, the far
land, the light and the water. The places are drawn after the real ones, not measured from them.

| | |
|---|---|
| ![The beach at Waimea Bay, Oahu](docs/images/waimea.jpg)<br>The beach at Waimea Bay, Oahu | ![The village church on Tutuila, American Samoa](docs/images/tutuila.jpg)<br>The village church on Tutuila, American Samoa |
| ![The boulder point at Thorlakshofn, Iceland](docs/images/thorlakshofn.jpg)<br>The boulder point at Thorlakshofn, Iceland | ![Swell on the lava point at Grindavik, Iceland](docs/images/grindavik.jpg)<br>Swell on the lava point at Grindavik, Iceland |

| Place | Swell | Coast |
|---|---|---|
| Waimea Bay, Oahu | buoy 51201 | beach houses and forest under the Koolau and Waianae ranges |
| Tutuila, American Samoa | buoy 51209 (Aunuu) | jungle ridges, a village with its church, Aunuu across the strait |
| Thorlakshofn, Iceland | wave model | a long point of round boulders, harbour and town, snowy mountains round the bay |
| Grindavik Lighthouse, Iceland | wave model | the lava point of Hopsnes with Mount Thorbjorn behind |

No buoy off Iceland publishes spectra openly, so there the wind sea and two swells of a wave model are turned back
into one. The swells are a snapshot; `python3 data/fetch_buoys.py` fetches the last 45 days.

## What is where

| Where | What |
|---|---|
| `app/sim` | Spectrum, reef, wave library, board and rider physics, skeleton and animation blending, session. No engine dependency. |
| `app/game` | Bevy 0.20: water, sky, spray and lens shaders (WESL), surfer, surfboard, wake, coast, cameras, menu, controls. |
| `app/data` | Wave libraries (`lib*`) and buoy spectra (`buoys.json`). |
| `data/` | Fetches the buoy spectra. |
| `solver/` | C++ solvers for the breaking waves, the script that bakes their output, and the painter of the far mountains. |
| `people/` | Blender: the two surfers, their clothes, rig and animations. [README](people/README.md) |
| `scenery/` | Blender: ground, rocks, buildings and plants, modelled by scripts and baked for the game; the high clouds; the paint of the surfboard. |
| `godot/` | The original prototype. The game has moved on from it and no longer has to match it. |

[How it works](docs/how-it-works.md) explains the water, the surfer, the reefs and the land, how to rebuild each part,
and the known limits. Rebuilding needs Blender (5.3.1; anything from 4.0 on makes the surfers), for the waves a C++ compiler; playing needs neither.

## Tests

    cd app
    cargo test -p surfwave-sim -- --nocapture   # physics, with whole rides, jumps and sessions
    cargo run -- --shots <dir>                  # save staged scenes from every camera
    cargo run -- --falls <dir>                  # come off the board in three ways, picture by picture
    cargo run -- --play <dir>                   # play from the keyboard: catch, fall, go again, paddle about; --pad with a controller
    cargo run -- --live <dir>                   # play normally for a minute, with pictures
    cargo run -- --tour <dir>                   # stop along the flight over the scenery for pictures
    cargo run -- --bench                        # frame and graphics card times without vsync; --flight times the flight instead

Add `--surfer man|woman` or `--left` (start on the lefts) to any of them.


## Data and credits

| What | Source | Terms |
|---|---|---|
| Buoy spectra | [NOAA National Data Buoy Center](https://www.ndbc.noaa.gov) | public domain |
| Swell off Iceland | [Open-Meteo](https://open-meteo.com) marine forecast, turned into spectra | CC BY 4.0 |
| Icelandic waterlines | © [OpenStreetMap](https://www.openstreetmap.org/copyright) contributors, smoothed | ODbL |
| Depths behind the Icelandic reef shapes | [EMODnet Bathymetry](https://emodnet.ec.europa.eu/en/bathymetry) | CC BY 4.0 |
| Bodies, skin, eyes and hair of the surfers | [MakeHuman](https://static.makehumancommunity.org) | CC0, see [people/makehuman](people/makehuman/README.md) |

The rest is made here: clothes, animations, coasts, waves and code. No picture or model shows a real person.

Not for navigation, and no guide to surfing these places: the reefs and their dangers here are invented.

## Licence

[MIT](LICENSE) for the code and everything made here. The data above keeps its own terms.
