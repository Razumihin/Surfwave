# Surfwave

A surfing game where the waves are real: the swell comes from ocean buoys, the breaking waves are solved from the
equations of water, and the board rides on the pressure that water puts on it.

![Dropping in at Waimea Bay](docs/images/popup.jpg)

| | |
|---|---|
| ![Down the line at Waimea](docs/images/waimea.jpg) | ![Inside the tube](docs/images/tube.jpg) |
| ![Winter wetsuit in Thorlakshofn, Iceland](docs/images/iceland.jpg) | ![The village on Tutuila](docs/images/tutuila.jpg) |
| ![The reef from above](docs/images/reef.jpg) | ![Choosing a surfer](docs/images/menu.jpg) |

- **Measured swell.** Wave spectra from NOAA buoys in Hawaii and American Samoa, and from a wave model for Iceland.
- **Solved waves.** A potential-flow solver overturns the wave, a Navier-Stokes solver takes over where the lip lands.
- **A board that planes, carves and stalls.** Lift, drag, fins and rail, on live water that the board itself disturbs.
- **Four coasts** with their own reefs, light and buildings, from jungle ridges to a lava point with a lighthouse.
- **Two surfers**, animated by what is happening to them, wipe-outs included, and dressed for the water they are in.
- **A wave lab** to shape your own swell and reef, then surf it.

## Run it

You need [Rust](https://rustup.rs) (the right version installs itself on first use) and a graphics card that Bevy
supports. On a Mac also the Xcode command line tools.

    git clone https://github.com/Razumihin/Surfwave.git
    cd Surfwave/app
    cargo run

The first build takes several minutes. Everything the game needs is in the repository, some 300 MB. It has only been
tried on macOS (Apple M4, about 60 frames a second); Linux and Windows should work but are untested.

The start menu picks who surfs, the place and the swell, and offers the wave lab and a flight along the coast. Esc
comes back to it from anywhere.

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
autopilot (any playing key takes over again), C camera, N next set wave, V fly over the scenery, 1-3 measured swell, 4-7 ideal swell,
Tab pause, Esc menu.

## Wave lab

L opens sliders for the swell (height, period, direction, how clean the sets are), the wind chop, the peel and
the speed of time, with the break in view. Drag them or use the arrow keys; L again surfs the result.

- Peel reshapes the reef edge (`Reef::shape`): below about 70 % with the swell against the ride, the wall comes
  down at once and there is nothing to ride. The surfer lets such waves go by.
- Period sets spacing and how much the swell grows over the reef, not the shape of the breaking wave: that comes
  from the solved library, which was made for one reef slope. Waves over 4.6 m are its largest ones scaled up, to 9 m.
- Wind chop is only drawn; the board does not feel it.

## Places

Each source of swell has the coast that lies behind it: shoreline, terrain, what grows and stands there, the far
land, the light and the water. The places are drawn after the real ones, not measured from them.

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
| `godot/` | The original prototype, kept as the reference for the port. |

[How it works](docs/how-it-works.md) explains the water, the surfer, the reefs and the land, how to rebuild each part,
and the known limits. Rebuilding needs Blender (5.3.1; anything from 4.0 on makes the surfers), for the waves a C++ compiler; playing needs neither.

## Tests

    cd app
    cargo test -p surfwave-sim -- --nocapture   # physics, including 36 rides recorded from Godot
    cargo run -- --shots <dir>                  # save staged scenes from every camera
    cargo run -- --falls <dir>                  # come off the board in three ways, picture by picture
    cargo run -- --live <dir>                   # play normally for a minute, with pictures
    cargo run -- --tour <dir>                   # stop along the flight over the scenery for pictures
    cargo run -- --bench                        # frame and graphics card times without vsync; --flight times the flight instead

Add `--surfer man|woman` to any of them.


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
