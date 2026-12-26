//! The running session: which waves are in the water, which one is being ridden.
use crate::{
    patch::Patch,
    reef::{D, Reef, Wave},
    spectrum::{Buoy, Spectrum},
    surfer::{End, Keys, Surfer},
};
use std::{collections::VecDeque, path::Path};

const LOOKAHEAD: f64 = 240.0;
/// Deep-water Hs (m), Tp (s).
const IDEAL: [(&str, f64, f64); 3] = [("Small", 1.2, 12.0), ("Solid", 1.8, 15.0), ("Big", 2.6, 18.0)];

pub struct Surf {
    pub reef: Reef,
    pub buoys: Vec<Buoy>,
    pub sea: Spectrum,
    pub title: String,
    pub t: f64,
    pub waves: VecDeque<Wave>,
    /// Wave being ridden or waited for.
    pub focus: Wave,
    /// The current ride, or the last one until the next take-off.
    pub surfer: Option<Surfer>,
    /// Live water around the board.
    pub water: Option<Patch>,
    pub since_end: f64,
    pub rides: u32,
    pub made: u32,
    /// Counts camera cuts: goes up whenever the scene jumps.
    pub cuts: u32,
}

impl Surf {
    pub fn new(data: &Path, swell: usize, seed: u64) -> Self {
        let reef = Reef::load(data);
        let buoys: Vec<Buoy> = serde_json::from_slice(&std::fs::read(data.join("buoys.json")).expect("buoys.json")).expect("buoys.json");
        let mut sea = Spectrum::ideal(D, 1.0, 12.0, 0.0, 0);
        let focus = reef.make_wave(&sea.next_wave());
        let mut s = Surf { reef, buoys, sea, title: String::new(), t: 0.0, waves: VecDeque::new(), focus, surfer: None, water: None, since_end: 99.0, rides: 0, made: 0, cuts: 0 };
        s.set_swell(swell, seed);
        s
    }

    pub fn swells(&self) -> usize {
        self.buoys.len() + IDEAL.len()
    }
    pub fn riding(&self) -> bool {
        self.surfer.as_ref().is_some_and(|s| s.end.is_none())
    }

    pub fn set_swell(&mut self, k: usize, seed: u64) {
        if let Some(b) = self.buoys.get(k) {
            self.sea = Spectrum::buoy(D, b, seed);
            self.title = format!("{}, {} (buoy {}, {}): {:.1} m, peak {:.0} s from {:03.0} deg", b.name, b.label, b.station, b.time, b.hs, b.tp, b.dir);
        } else {
            let (name, hs, tp) = IDEAL[k - self.buoys.len()];
            self.sea = Spectrum::ideal(D, hs, tp, 28.0, seed);
            self.title = format!("{name} ideal groundswell: {hs:.1} m at {tp:.0} s");
        }
        self.waves.clear();
        self.surfer = None;
        self.water = None;
        self.t = 60.0;
        self.feed();
        self.skip();
    }

    /// Pull waves out of the spectrum until the horizon is covered.
    fn feed(&mut self) {
        while self.waves.back().is_none_or(|w| w.t < self.t + LOOKAHEAD) {
            let w = self.reef.make_wave(&self.sea.next_wave());
            if let Some(last) = self.waves.back_mut()
                && w.t - last.t < 6.0
            {
                // overlapping crests: keep the larger
                if w.h > last.h && *last != self.focus {
                    *last = w;
                }
                continue;
            }
            self.waves.push_back(w);
        }
        while self.waves[0].t < self.t - 60.0 && self.waves[0] != self.focus {
            self.waves.pop_front();
        }
    }

    /// Next wave worth riding: at least 0.8 of the significant height, else the best coming.
    fn pick(&mut self) {
        let coming = || self.waves.iter().filter(|w| w.breaks && w.t > self.t + 3.0);
        let good = coming().find(|w| w.h > 0.8 * self.sea.hs_reef);
        let best = good.or_else(|| coming().max_by(|a, b| a.h.total_cmp(&b.h)));
        // nothing rideable in sight: watch the last wave of the horizon and look again after it
        self.focus = *best.unwrap_or(self.waves.back().unwrap());
        self.cuts += 1;
    }

    /// Jump to just before the next good wave.
    pub fn skip(&mut self) {
        self.surfer = None;
        self.water = None;
        self.since_end = 99.0;
        self.pick();
        self.t = self.t.max(self.focus.t - 5.0);
    }

    /// Move the session on. `keys` of None leaves the riding to the autopilot.
    pub fn advance(&mut self, dt: f64, keys: Option<Keys>) {
        self.feed();
        let input = keys.and_then(|k| self.surfer.as_mut().map(|s| s.hands(k, dt)));
        if self.riding() {
            let s = self.surfer.as_mut().unwrap();
            for k in 0..2 {
                if s.end.is_none() {
                    s.step(&self.reef, self.t + k as f64 * dt * 0.5, dt * 0.5, input);
                }
            }
            if let Some(e) = s.end {
                self.since_end = 0.0;
                self.rides += 1;
                self.made += (e == End::Channel) as u32;
            }
        } else {
            // play out the fall, or glide over the shoulder
            if let Some(s) = &mut self.surfer {
                s.step(&self.reef, self.t, dt * 0.5, input);
                s.step(&self.reef, self.t + dt * 0.5, dt * 0.5, input);
            }
            self.since_end += dt;
            if self.since_end > 2.5 {
                if self.focus.t < self.t - 1.0 {
                    self.surfer = None;
        self.water = None;
                    self.pick();
                }
                if self.t >= self.focus.t && self.focus.breaks {
                    let s = Surfer::take_off(&self.reef, self.focus, self.t);
                    self.water = Some(Patch::new(&self.reef, &s, self.t));
                    self.surfer = Some(s);
                    self.cuts += 1;
                }
            }
        }
        self.t += dt;
        if let (Some(p), Some(s)) = (&mut self.water, &mut self.surfer) {
            p.step(&self.reef, s, self.t, dt);
        }
    }
}
