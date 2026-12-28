//! Where the surfing is: every buoy (or wave model, where no buoy is open) has a coast that looks
//! like the land behind it. The two
//! Pacific places share one fictional coral reef; the Icelandic ones have reefs of their own, shaped
//! after real depths and waterlines (see Break in the sim's reef.rs).
use crate::{Session, control, noise, world::step};
use bevy::{math::ops, prelude::*};
use std::sync::OnceLock;
use surfwave_sim::{reef::{BOULDERS, Break, CORAL, DZ, LAVA, NZ, Z0}, surf::Surf};

/// What grows and stands behind the beach.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Style {
    /// Wooden beach houses, lifeguard towers, a patchy forest on a low bluff.
    Hawaii,
    /// A village of open houses and a white church, palms, lava rock, jungle up steep ridges.
    Samoa,
    /// Black sand and lava, winter moss, a fishing town with its lighthouse. No trees.
    Iceland,
}

/// The light of a place. The shaders take it from the scene's sun and fog (see sky.wesl).
pub struct Light {
    /// Toward the sun; solver/panorama.cpp paints the far land with the same.
    pub sun: Vec3,
    pub haze: [f32; 3],
    pub zenith: [f32; 3],
    /// 0 fair-weather clouds, 1 nearly closed.
    pub overcast: f32,
    /// Dust and salt in the air: 1 is a clear day.
    pub haziness: f32,
    /// How bright the sun makes the sky.
    pub strength: f32,
    pub colour: f32,
}
const NORTH: Light = Light { sun: vec3(-0.66, 0.40, 0.63), haze: [0.50, 0.58, 0.66], zenith: [0.13, 0.24, 0.40], overcast: 0.6, haziness: 1.6, strength: 5.0, colour: 0.88 };
const WIDE: [f32; 2] = [-1.8325957, 2.0594885];
const TROPICS: Light = Light { sun: vec3(0.52, 0.64, -0.565), haze: [0.42, 0.60, 0.76], zenith: [0.045, 0.16, 0.46], overcast: 0.0, haziness: 2.2, strength: 5.5, colour: 1.0 };

pub struct Place {
    pub name: &'static str,
    pub about: &'static str,
    /// NDBC station, or MODELS entry in data/fetch_buoys.py, whose swells arrive here.
    pub station: &'static str,
    pub style: Style,
    /// The far land, painted by `solver/panorama.cpp`.
    pub horizon: &'static str,
    /// Left and right end of that picture, radians from straight inland.
    pub view: [f32; 2],
    pub reef: &'static Break,
    /// The waterline, for `shore`, unless the reef has a mapped one: x of the beach, how far it steps back into the bay beyond the
    /// pass, and how far down the coast either way (-z, +z) it turns away inland.
    pub shore: [f32; 4],
    /// Share of the lagoon floor that is coral instead of sand; how far the sea goes on shoreward, m;
    /// 1 for cold green water over dark rock.
    pub sea: [f32; 3],
    /// How far inland the ground is built, m, before the painting takes over.
    pub inland: f32,
    pub light: Light,
}

pub const PLACES: [Place; 4] = [
    Place {
        name: "Waimea Bay, Oahu",
        about: "Hawaii's North Shore: long-period winter swell from the North Pacific.",
        station: "51201",
        style: Style::Hawaii,
        horizon: "horizon.png",
        view: WIDE,
        reef: &CORAL,
        shore: [500.0, 880.0, 1e9, 1e9],
        sea: [0.0, 3000.0, 0.0],
        inland: 1150.0,
        light: TROPICS,
    },
    Place {
        name: "Tutuila, American Samoa",
        about: "The east end of the island, across from Aunuu: trade-wind swell on a jungle coast.",
        station: "51209",
        style: Style::Samoa,
        horizon: "horizon_samoa.png",
        view: WIDE,
        reef: &CORAL,
        shore: [450.0, 880.0, 1400.0, 2300.0],
        sea: [0.55, 25000.0, 0.0],
        inland: 1150.0,
        light: TROPICS,
    },
    Place {
        name: "Thorlakshofn, Iceland",
        about: "Iceland's long right: swell wraps along a point of round boulders to the harbour.",
        station: "thorlakshofn",
        style: Style::Iceland,
        horizon: "horizon_thorlakshofn.png",
        view: [-1.8325957, 3.7524579],
        reef: &BOULDERS,
        shore: [0.0; 4],
        sea: [0.0, 3000.0, 1.0],
        inland: 9000.0,
        light: Light { sun: vec3(-0.80, 0.40, -0.447), ..NORTH },
    },
    Place {
        name: "Grindavik Lighthouse, Iceland",
        about: "Hopsnes: raw Atlantic swell on a lava shelf. Fast from the first second, and often closes out.",
        station: "grindavik",
        style: Style::Iceland,
        horizon: "horizon_grindavik.png",
        view: WIDE,
        reef: &LAVA,
        shore: [0.0; 4],
        sea: [0.0, 3000.0, 1.0],
        inland: 9000.0,
        light: Light { sun: vec3(-0.90, 0.40, 0.17), haze: [0.47, 0.55, 0.64], overcast: 0.45, ..NORTH },
    },
];

impl Place {
    /// x of the waterline. The water shader is given it as a table.
    pub fn shore(&self, z: f32) -> f32 {
        if !self.reef.shore.is_empty() {
            static MAPPED: [OnceLock<Vec<f32>>; 2] = [OnceLock::new(), OnceLock::new()];
            let line = MAPPED[std::ptr::eq(self.reef, &LAVA) as usize].get_or_init(|| self.reef.waterline());
            let at = (z - Z0 as f32) / DZ as f32;
            let f = at.clamp(0.0, NZ as f32 - 1.001);
            let (i, far) = (f as usize, at - f);
            let k = i.min(NZ - 201);
            let on = if far == 0.0 { 0.0 } else { far * (line[k + 200] - line[k]) / 200.0 };
            return line[i] + (line[i + 1] - line[i]) * f.fract() + on;
        }
        let away = |d: f32| if d > 0.0 { 1.6 * (d.hypot(300.0) - 300.0) } else { 0.0 };
        self.shore[0] + self.shore[1] * step(230.0, 620.0, z) + away(-z - self.shore[2]) + away(z - self.shore[3]) + 16.0 * ops::sin(z * 0.011) + 7.0 * ops::sin(z * 0.031 + 1.0)
    }

    /// Height of the ground `s` metres inland of the waterline.
    pub fn ground(&self, s: f32, z: f32) -> f32 {
        if s < 0.0 {
            return s * 0.05;
        }
        let beach = 2.9 * (1.0 - ops::exp(-s / 26.0)) + 0.9 * step(24.0, 40.0, s);
        let p = vec2(s, z);
        let small = step(45.0, 90.0, s) * 1.6 * noise::fbm(p * 0.02, 0, 4, 5);
        match self.style {
            Style::Hawaii => {
                // the bluff steps back behind a coastal strip and is cut by gullies; a river valley meets the bay
                let line = 190.0 + 90.0 * noise::fbm(vec2(z * 0.0021, 3.0), 0, 3, 21);
                let gully = noise::ridged(vec2(s * 0.0022, z * 0.0062), 4, 9);
                let valley = 1.0 - 0.85 * ops::exp(-((z - 1050.0) / 330.0).powi(2));
                let up = step(line, line + 210.0, s);
                let bluff = up * valley * (20.0 + 38.0 * gully) + (s - line - 120.0).max(0.0) * 0.022 * valley;
                beach + bluff + small + up * 9.0 * noise::fbm(p * 0.018, 0, 4, 15)
            }
            Style::Iceland => {
                // an old lava field: hummocks and cracks, rising a little toward the mountains
                let rough = if std::ptr::eq(self.reef, &LAVA) { 1.7 } else { 1.0 - 0.75 * step(900.0, 1400.0, z) }; // sand and grass past the harbour
                let lava = step(26.0, 70.0, s) * rough;
                let near = 1.0 - step(1500.0, 4000.0, s);
                beach + step(38.0, 160.0, s) * 4.5 + s * 0.0035 + lava * near * (2.6 * noise::ridged(p * 0.021, 4, 51) - 0.6) + small
            }
            Style::Samoa => {
                // the mountain comes down in spurs; between them there is just room for a village
                let line = self.foot(z);
                let up = step(line, line + 620.0, s);
                let spur = noise::ridged(vec2(s * 0.0007 + 4.0, z * 0.0026), 4, 31);
                let flute = noise::ridged(vec2(s * 0.0028, z * 0.0105), 3, 12);
                beach + small + up * (75.0 + 190.0 * spur + 34.0 * flute) + ops::sqrt(up) * 16.0 * noise::fbm(p * 0.014, 0, 4, 15)
            }
        }
    }

    /// Where the mountain begins behind a steep coast, metres from the water.
    pub fn foot(&self, z: f32) -> f32 {
        (150.0 + 210.0 * noise::fbm(vec2(z * 0.0024, 7.0), 0, 3, 23) + 60.0 * ops::exp(-(z / 260.0).powi(2))).max(38.0)
    }

    /// The swells on offer, as numbers for `Surf::set_swell`: this buoy's, then the ideal ones.
    pub fn swells(&self, surf: &Surf) -> Vec<usize> {
        (0..surf.swells()).filter(|&k| surf.buoys.get(k).is_none_or(|b| b.station == self.station)).collect()
    }
}

/// The place whose buoy measured this swell, if it was measured.
pub fn of(surf: &Surf, swell: usize) -> Option<usize> {
    surf.buoys.get(swell).and_then(|b| PLACES.iter().position(|p| p.station == b.station))
}

/// Waves in the next minutes that are big enough to break and ride.
fn worth(surf: &Surf) -> usize {
    surf.waves.iter().filter(|w| w.breaks && w.t > surf.t && w.h > 1.7).count()
}

/// Run the newest swell of this place that has something to ride; if none has, the biggest.
pub fn arrive(surf: &mut Surf, place: usize, seed: u64) {
    surf.reef.turn_into(PLACES[place].reef);
    for k in PLACES[place].swells(surf).into_iter().filter(|&k| of(surf, k).is_some()).collect::<Vec<_>>() {
        surf.set_swell(k, seed);
        if worth(surf) >= 3 {
            break;
        }
    }
}

/// Move on to the next place, or back.
pub fn travel(s: &mut Session, by: isize, seed: u64) {
    s.place = (s.place as isize + by).rem_euclid(PLACES.len() as isize) as usize;
    arrive(&mut s.surf, s.place, seed);
    // see it from the start of the flight
    control::tour(s);
}

/// The next swell of this place, or the one before.
pub fn change_swell(s: &mut Session, by: isize, seed: u64) {
    let all = PLACES[s.place].swells(&s.surf);
    let at = s.surf.swell.and_then(|k| all.iter().position(|a| *a == k));
    let next = at.map_or(0, |i| (i as isize + by).rem_euclid(all.len() as isize) as usize);
    s.surf.set_swell(all[next], seed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_place_starts_with_waves() {
        let mut surf = Surf::new(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"), 3, 11);
        for (i, p) in PLACES.iter().enumerate() {
            for seed in 1..5 {
                arrive(&mut surf, i, seed);
                println!("{}: {} -> {:.1} m at the reef, {} waves to ride", p.name, surf.title, surf.sea.hs_reef, worth(&surf));
                assert!(worth(&surf) >= 3, "{}: flat", p.name);
            }
        }
    }

    #[test]
    fn every_buoy_has_its_place() {
        let surf = Surf::new(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"), 3, 11);
        for k in 0..surf.buoys.len() {
            assert!(of(&surf, k).is_some(), "station {} has no place", surf.buoys[k].station);
        }
        for p in &PLACES {
            let reef = surfwave_sim::reef::Reef::load_kind(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"), p.reef);
            let all = p.swells(&surf);
            assert!(all.len() > 3 && surf.buoys[all[0]].station == p.station, "{}: no measured swell", p.name);
            assert!(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join(p.horizon).exists());
            // the lagoon has to have room for the reef, as far as it is ridden
            for z in (p.reef.left_end as i32 - 70..=p.reef.ride_end as i32 + 70).step_by(5) {
                let (shore, stop) = (p.shore(z as f32), reef.shallows(z as f64) as f32);
                assert!((15.0..90.0).contains(&(shore - stop)), "{}: surfers stop {:.0} m from the beach at {z}", p.name, shore - stop);
            }
            for z in (-2000..250).step_by(10) {
                assert!(p.shore(z as f32) > reef.edge(z as f64) as f32 + 180.0, "{}: beach on the reef at {z}", p.name);
            }
        }
    }
}
