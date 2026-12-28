//! The running session: which waves are in the water, which one is being ridden.
use crate::{
    body::{Body, PELVIS, figure, target},
    patch::Patch,
    reef::{D, HIGHEST, Reef, Wave, of_station},
    spectrum::{Buoy, Spectrum},
    surfer::{Controls, End, Go, Keys, PADDLE_FROM, Stage, Surfer, TAKE_OFF_Z, TURN_FROM, outside},
};
use std::{collections::VecDeque, path::Path};

/// Ways to go for a wave that are weighed against each other: when to start, how much help.
const LEADS: [f64; 7] = [8.5, 7.5, 6.5, 5.5, 4.5, 3.5, 2.5];
const HELPS: [f64; 4] = [0.0, 0.8, 1.8, 3.0];
/// Heights that can give a ride, m: smaller ones run out of push. Which of the larger ones throw too hard
/// depends on how they peel, and shows in rehearsal.
const RIDEABLE: std::ops::RangeInclusive<f64> = 1.5..=HIGHEST;
/// Seconds in the lineup before the wave breaks, after a cut.
pub const LINEUP_WAIT: f64 = 16.0;
const LOOKAHEAD: f64 = 240.0;
/// Deep-water Hs (m), Tp (s).
const IDEAL: [(&str, f64, f64); 4] = [("Small", 1.2, 12.0), ("Solid", 1.8, 15.0), ("Big", 2.6, 18.0), ("Huge", 4.6, 18.0)];

const UNTRIED: [[f64; HELPS.len()]; LEADS.len()] = [[f64::MIN; HELPS.len()]; LEADS.len()];

/// A sea and reef made to order.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Order {
    /// Significant height (m) and peak period (s) of the swell in deep water, and its direction off
    /// the way the reef faces (deg): positive runs with the ride and peels slower.
    pub height: f64,
    pub period: f64,
    pub direction: f64,
    /// 0 a jumble, 1 long clean sets.
    pub sets: f64,
    /// Height of the wind chop, m.
    pub wind: f64,
    /// See `Reef::shape`.
    pub peel: f64,
}

pub struct Surf {
    pub reef: Reef,
    pub buoys: Vec<Buoy>,
    pub sea: Spectrum,
    pub title: String,
    /// Which of `swells` is running, unless it is one made to order.
    pub swell: Option<usize>,
    pub t: f64,
    pub waves: VecDeque<Wave>,
    /// The wave being ridden, or the one to go for next.
    pub focus: Wave,
    pub surfer: Surfer,
    pub body: Body,
    /// The player has chosen to go for the focus wave: the surfer lines up, paddles and stands.
    pub going: bool,
    /// Where a surfer left alone waits: passing waves wash them in, and they paddle back.
    station: (f64, f64),
    /// When a wave was last let go by.
    pub passed: f64,
    /// How well each way of going for it turned out in rehearsal, and which is due next.
    plans: [[f64; HELPS.len()]; LEADS.len()],
    turn: usize,
    /// The board's place this frame.
    pub board: (glam::Vec3, glam::Quat),
    /// Live water around the board.
    pub water: Patch,
    /// Seconds since the last ride or wipe-out ended.
    pub since_end: f64,
    pub last: Option<End>,
    pub rides: u32,
    pub made: u32,
    /// The present sea in the terms of `Order`; measured ones only roughly.
    pub order: Order,
    /// Counts camera cuts: goes up whenever the scene jumps.
    pub cuts: u32,
}

/// How far above the board's origin the rider's own space lies.
pub const RIDER_UP: f32 = 0.025;

impl Surf {
    pub fn new(data: &Path, swell: usize, seed: u64) -> Self {
        let reef = Reef::load(data);
        let buoys: Vec<Buoy> = serde_json::from_slice(&std::fs::read(data.join("buoys.json")).expect("buoys.json")).expect("buoys.json");
        let mut sea = Spectrum::ideal(D, 1.0, 12.0, 0.0, 0);
        let focus = reef.make_wave(&sea.next_wave());
        let surfer = Surfer::lineup(&reef, focus, 100.0, TAKE_OFF_Z, 0.0);
        let water = Patch::new(&reef, &surfer, 0.0);
        let board = surfer.board(&reef, 0.0);
        let who = figure(0);
        let body = Body::new(who, target(who, &surfer, board.1).0);
        let mut s = Surf { reef, buoys, sea, title: String::new(), swell: None, t: 0.0, waves: VecDeque::new(), focus, surfer, body, going: false, station: (0.0, 0.0), passed: f64::MIN, plans: UNTRIED, turn: 0, board, water, since_end: 99.0, last: None, rides: 0, made: 0, cuts: 0, order: Order { height: 1.0, period: 12.0, direction: 0.0, sets: 0.5, wind: 0.45, peel: 1.0 } };
        s.set_swell(swell, seed);
        s
    }

    /// Send someone else out, in the same place and posture.
    pub fn send(&mut self, who: usize) {
        let who = figure(who);
        self.body = Body::new(who, target(who, &self.surfer, self.board.1).0);
    }

    pub fn swells(&self) -> usize {
        self.buoys.len() + IDEAL.len()
    }
    /// One of the swells in a few words.
    pub fn describe(&self, k: usize) -> String {
        match self.buoys.get(k) {
            Some(b) => format!("{}: {:.1} m, {:.0} s", b.label, b.hs, b.tp),
            None => IDEAL.get(k - self.buoys.len()).map_or(String::new(), |(name, hs, tp)| format!("{} ideal: {hs:.1} m, {tp:.0} s", name.to_lowercase())),
        }
    }
    /// On the feet and still going.
    pub fn riding(&self) -> bool {
        self.surfer.stage == Stage::Up && self.surfer.end.is_none()
    }

    /// Seconds until the focus wave stands up in front of the surfer.
    pub fn due(&self) -> f64 {
        self.reef.break_point(&self.focus, self.surfer.pos.z).1 - self.t
    }

    pub fn set_swell(&mut self, k: usize, seed: u64) {
        self.swell = Some(k);
        self.order.peel = 1.0;
        self.reef.shape(1.0);
        if let Some(b) = self.buoys.get(k) {
            let off = (b.dir - b.faces + 180.0).rem_euclid(360.0) - 180.0;
            self.order = Order { height: b.hs, period: b.tp, direction: off, sets: 0.5, wind: 0.45, peel: 1.0 };
            self.sea = Spectrum::buoy(D, b, seed);
            self.reef.turn_into(of_station(&b.station));
            self.sea.lean_from(self.reef.kind.off);
            let source = if b.station.starts_with(|c: char| c.is_ascii_digit()) { format!("buoy {}", b.station) } else { "wave model".into() };
            self.title = format!("{}, {} ({source}, {}): {:.1} m, peak {:.0} s from {:03.0} deg", b.name, b.label, b.time, b.hs, b.tp, b.dir);
        } else {
            let (name, hs, tp) = IDEAL[k - self.buoys.len()];
            self.sea = Spectrum::ideal(D, hs, tp, 28.0, seed);
            self.order = Order { height: hs, period: tp, direction: 28.0, sets: 0.5, wind: 0.45, peel: 1.0 };
            self.title = format!("{name} ideal groundswell: {hs:.1} m at {tp:.0} s");
        }
        self.start();
    }

    /// Make the sea and reef to order. Wind changes at once; anything else starts a new swell.
    pub fn set_order(&mut self, o: Order, seed: u64) {
        let was = std::mem::replace(&mut self.order, o);
        self.swell = None;
        self.title = format!("Your own swell: {:.1} m at {:.0} s", o.height, o.period);
        if was == (Order { wind: was.wind, ..o }) {
            self.sea.set_wind(o.wind);
            return;
        }
        if was.peel != o.peel {
            self.reef.shape(o.peel);
        }
        self.sea = Spectrum::custom(D, o.height, o.period, o.direction, o.sets, o.wind, seed);
        self.start();
    }

    fn start(&mut self) {
        self.waves.clear();
        self.last = None;
        self.t = 90.0;
        self.feed();
        self.focus = self.waves[self.waves.len() / 2];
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
        while self.waves[0].t < self.t - 70.0 && self.waves[0] != self.focus {
            self.waves.pop_front();
        }
    }

    /// Next wave worth riding that can still be reached: at least 0.8 of the significant height,
    /// else the best coming.
    fn pick(&mut self, notice: f64) {
        let due = |w: &Wave| self.reef.break_point(w, TAKE_OFF_Z).1 - self.t;
        let coming = || self.waves.iter().filter(|w| w.breaks && due(w) > notice);
        // a good one that can be ridden, before long; then any good one
        let good = |w: &&Wave| w.h > 0.8 * self.sea.hs_reef;
        let good = coming().find(|w| good(w) && RIDEABLE.contains(&w.h)).or_else(|| coming().take(12).filter(|w| RIDEABLE.contains(&w.h)).max_by(|a, b| a.h.total_cmp(&b.h))).or_else(|| coming().find(good));
        let best = good.or_else(|| coming().max_by(|a, b| a.h.total_cmp(&b.h)));
        self.focus = *best.unwrap_or(self.waves.back().unwrap());
    }

    /// The wave whose water is at (x, z) now: the one with the nearest crest.
    fn under(&self, x: f64, z: f64) -> Wave {
        let gap = |w: &Wave| (self.reef.crest_x(w, z, self.t) - x).abs();
        *self.waves.iter().filter(|w| (w.t - self.t).abs() < 90.0).min_by(|a, b| gap(a).total_cmp(&gap(b))).unwrap_or(&self.focus)
    }

    /// Back in the lineup, with the clock moved on to shortly before the next good wave.
    pub fn skip(&mut self) {
        self.skip_to(LINEUP_WAIT);
    }

    /// The same, `wait` seconds before that wave breaks. `skip` again shortens a wait.
    pub fn skip_to(&mut self, wait: f64) {
        self.feed();
        self.pick(wait);
        // of the next few, the first that works out in rehearsal from the usual spot
        let (first, due) = (self.focus, |s: &Self, w: &Wave| s.reef.break_point(w, TAKE_OFF_Z).1);
        let mut next: Vec<Wave> = self.waves.iter().filter(|w| w.breaks && due(self, w) - self.t > wait && RIDEABLE.contains(&w.h)).copied().collect();
        // the sets of a big sea before the small waves between them
        next.sort_by_key(|w| w.grown == 1.0 && first.grown > 1.0);
        let good = std::iter::once(first).chain(next.into_iter().filter(|w| *w != first)).take(10).find(|w| {
            let t = due(self, w) - TURN_FROM;
            let x = self.reef.break_point(w, TAKE_OFF_Z).0 - outside(w);
            let s = Surfer::lineup(&self.reef, *w, x, TAKE_OFF_Z, t);
            // more than one start has to work, so that it does not hang on perfect timing
            let (leads, helps) = if w.grown > 1.0 { (&LEADS[1..], &HELPS[..3]) } else { (&LEADS[..4], &HELPS[..2]) };
            leads.iter().filter(|l| helps.iter().any(|h| s.rehearse(&self.reef, w, t, Go { lead: **l, help: *h }) > 1.0)).count() >= 2
        });
        self.focus = good.unwrap_or(first);
        self.t = self.t.max(due(self, &self.focus) - wait);
        self.feed();
        self.place();
    }

    /// Cut a long wait short, keeping the wave that was being waited for.
    pub fn hasten(&mut self) {
        if self.surfer.stage == Stage::Prone && self.due() > LINEUP_WAIT + 1.0 {
            self.t += self.due() - LINEUP_WAIT;
            self.feed();
            self.place();
        }
    }

    /// Put the surfer in the lineup for the focus wave.
    fn place(&mut self) {
        let x = self.reef.break_point(&self.focus, TAKE_OFF_Z).0 - outside(&self.focus);
        let w = self.under(x, TAKE_OFF_Z);
        self.surfer = Surfer::lineup(&self.reef, w, x, TAKE_OFF_Z, self.t);
        self.water = Patch::new(&self.reef, &self.surfer, self.t);
        self.board = self.surfer.board(&self.reef, self.t);
        let who = self.body.who;
        self.body = Body::new(who, target(who, &self.surfer, self.board.1).0);
        self.since_end = 99.0;
        self.going = false;
        self.station = (x, TAKE_OFF_Z);
        self.cuts += 1;
    }

    /// Go for the focus wave the way that rehearses best. A couple of ways are tried each step,
    /// so the choice keeps up with where the board and the wave really are.
    fn go(&mut self) -> Controls {
        let due = self.due();
        if due > TURN_FROM + 1.0 {
            self.plans = UNTRIED;
        } else if !self.surfer.gliding() {
            let ways = LEADS.len() * HELPS.len();
            let mut tried = 0;
            for _ in 0..ways {
                self.turn = (self.turn + 1) % ways;
                let (i, j) = (self.turn / HELPS.len(), self.turn % HELPS.len());
                // starting times already gone by all mean "now": keep only the nearest
                if LEADS[i] > due && LEADS.get(i + 1).is_some_and(|l| *l > due) {
                    self.plans[i][j] = f64::MIN;
                    continue;
                }
                self.plans[i][j] = self.surfer.rehearse(&self.reef, &self.focus, self.t, Go { lead: LEADS[i], help: HELPS[j] });
                tried += 1;
                if tried == 1 {
                    break;
                }
            }
        }
        let best = (0..LEADS.len()).flat_map(|i| (0..HELPS.len()).map(move |j| (i, j))).max_by(|a, b| self.plans[a.0][a.1].total_cmp(&self.plans[b.0][b.1])).unwrap();
        // out of place for this one: let it go by and be ready for the next
        if (0.0..3.0).contains(&due) && !self.surfer.gliding() && self.plans[best.0][best.1] < 0.0 && self.plans[best.0][best.1] > f64::MIN {
            self.pick(TURN_FROM);
            self.plans = UNTRIED;
            self.passed = self.t;
        }
        self.surfer.catch(&self.reef, &self.focus, self.t, Go { lead: LEADS[best.0], help: HELPS[best.1] })
    }

    /// What a player lying on the board wants. Going for a wave is one decision, made with the
    /// go key or by paddling for the beach as the wave comes; paddling elsewhere calls it off.
    fn lying(&mut self, k: Keys) -> Controls {
        let (x, z) = k.toward;
        let beach = x > 0.7 * x.hypot(z) && x > 0.0;
        if k.go || beach && (-1.5..PADDLE_FROM + 1.0).contains(&self.due()) {
            self.going = true;
        } else if (x != 0.0 || z != 0.0) && !beach && !self.surfer.gliding() {
            self.going = false;
        }
        // nothing worth waiting for soon after letting one go: cut to the next that is
        if self.going && self.due() > 25.0 && self.t - self.passed > 3.5 {
            self.skip();
            self.going = true;
        }
        if self.going && !k.crouch {
            self.go()
        } else {
            let p = self.surfer.pos;
            let mut k = k;
            if x != 0.0 || z != 0.0 {
                self.station = (p.x, p.z);
            } else {
                let (dx, dz) = (self.station.0 - p.x, self.station.1 - p.z);
                // off the spot: paddle back, all the way once started
                if dx.hypot(dz) > if self.surfer.sit.x > 0.5 { 5.0 } else { 2.0 } {
                    k.toward = (dx, dz);
                }
            }
            self.surfer.roam(&self.reef, k, self.t)
        }
    }

    /// Move the session on by one displayed frame of any length.
    pub fn frame(&mut self, dt: f64, keys: Option<Keys>) {
        // an engine's first frame can have no length at all, and rates are changes per second
        if !(dt > 1e-5) {
            return;
        }
        let n = (dt.min(0.1) * 60.0).ceil().max(1.0);
        for _ in 0..n as usize {
            self.advance(dt.min(0.1) / n, keys);
        }
    }

    /// Move the session on. `keys` of None leaves everything to the autopilot.
    pub fn advance(&mut self, dt: f64, keys: Option<Keys>) {
        self.feed();
        let prone = self.surfer.stage == Stage::Prone && self.surfer.end.is_none();
        if prone {
            // waves pass underneath: hand over between them where the water is calm
            let w = self.under(self.surfer.pos.x, self.surfer.pos.z);
            if w != self.surfer.wave {
                self.surfer.change_wave(&self.reef, w, self.t);
                self.water.rebase(&self.reef, &self.surfer, self.t);
            }
            if self.due() < -4.0 {
                self.pick(9.0);
            }
        }
        let input = match keys {
            Some(k) if prone => Some(self.lying(k)),
            Some(k) => Some(self.surfer.hands(k, dt)),
            None if prone => Some(self.go()),
            None => None,
        };
        let going = self.surfer.end.is_none();
        for k in 0..2 {
            if self.surfer.end.is_none() || !going {
                self.surfer.step(&self.reef, self.t + k as f64 * dt * 0.5, dt * 0.5, input);
            }
        }
        if prone && self.surfer.stage == Stage::Up {
            self.focus = self.surfer.wave;
        }
        if going {
            if let Some(e) = self.surfer.end {
                self.since_end = 0.0;
                self.last = Some(e);
                if self.surfer.stage == Stage::Up {
                    self.rides += 1;
                    self.made += (e == End::Channel) as u32;
                }
            }
        }
        self.since_end += dt;
        self.t += dt;
        self.water.step(&self.reef, &mut self.surfer, self.t, dt);
        if let Some(f) = self.surfer.fall.as_mut().filter(|f| f.age == 0.0) {
            // from here the body moves on its own, starting exactly where it was
            let (at, rot) = self.board;
            let hips = at + rot * (self.body.pose[PELVIS].pos + glam::Vec3::Y * RIDER_UP);
            (f.pos, f.rot) = (hips.as_dvec3(), (rot * self.body.let_go()).as_dquat());
        }
        self.board = self.surfer.board(&self.reef, self.t);
        self.body.step(&self.surfer, self.board.1, dt as f32);
        // play out the fall or the glide over the shoulder, then paddle back out (off camera)
        if self.surfer.end.is_some() && self.since_end > if self.surfer.fall.is_some() { 4.4 } else { 3.5 } {
            self.t += 6.0;
            self.skip();
        }
    }
}
