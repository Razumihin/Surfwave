//! The running session: which waves are in the water, which one is being ridden.
use crate::{
    body::{Body, PELVIS, figure, target},
    patch::Patch,
    reef::{D, HIGHEST, RIGHT, Reef, Wave, of_station, side_of},
    spectrum::{Buoy, Spectrum},
    surfer::{Controls, End, Go, Keys, PADDLE_FROM, Stage, Surfer, TAKE_OFF_Z, TURN_FROM, outside, take_off_z},
};
use glam::{DVec3, Vec3};
use std::{collections::VecDeque, path::Path, sync::atomic::{AtomicBool, Ordering::Relaxed}};

/// Ways to go for a wave that are weighed against each other: when to start, how much help.
const LEADS: [f64; 7] = [8.5, 7.5, 6.5, 5.5, 4.5, 3.5, 2.5];
const HELPS: [f64; 4] = [0.0, 0.8, 1.8, 3.0];
/// Heights that can give a ride, m: smaller ones run out of push. Which of the larger ones throw too hard
/// depends on how they peel, and shows in rehearsal.
const RIDEABLE: std::ops::RangeInclusive<f64> = 1.5..=HIGHEST;
/// Seconds in the lineup before the wave breaks, after a cut.
pub const LINEUP_WAIT: f64 = 16.0;
const LOOKAHEAD: f64 = 240.0;
/// Waves lower than this share of the significant height are left for what comes behind them, if anything does.
const WORTH: f64 = 0.5;
/// Seconds before it breaks that a wave can still be turned for by someone who sits in the right place.
const SOON: f64 = 6.0;
/// Seconds before a wave breaks, and after, that the go key means to stand up on it.
const AT_HAND: std::ops::Range<f64> = -1.0..3.5;
/// Waits longer than this many seconds are run through fast, down to `READY`.
const LONG_WAIT: f64 = TURN_FROM + 8.0;
const READY: f64 = TURN_FROM + 2.5;
/// Metres a second made good on the way out, against the waves.
const TRAVEL: f64 = 2.5;
/// Further than this many metres is not paddled stroke by stroke but shown from afar (see `Trip`)...
const FAR: f64 = 90.0;
/// ...taking about this many seconds, with the clock this much faster.
const CROSSING: f64 = 8.0;
const CROSSING_RATE: f64 = 3.0;
/// A wave caught further along than this many metres before the end is hardly a ride: from there it is back to the peak.
const LEAST_RIDE: f64 = 120.0;
/// Deep-water Hs (m), Tp (s).
const IDEAL: [(&str, f64, f64); 4] = [("Small", 1.2, 12.0), ("Solid", 1.8, 15.0), ("Big", 2.6, 18.0), ("Huge", 4.6, 18.0)];

const UNTRIED: [[f64; HELPS.len()]; LEADS.len()] = [[f64::MIN; HELPS.len()]; LEADS.len()];

/// A sea and reef made to order.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Order {
    /// Significant height (m) and peak period (s) of the swell in deep water, and its direction off
    /// the way the reef faces (deg): positive runs with the rights and slows their peel, and hurries the lefts.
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

/// What would take minutes to play. Either the long way back to the peak: seen from one place that stays where it is,
/// or it would look as if the sea ran past a surfer who does not move. Or a wait, sitting still while the clock runs fast.
#[derive(Clone, Copy)]
struct Trip {
    from: DVec3,
    /// Metres to go at the start; 0 for a wait.
    whole: f64,
    /// Seconds since it began, as seen.
    age: f64,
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
    /// Side of the peak being surfed: where a new swell or session starts, and the way back to the peak leads.
    pub side: f64,
    /// Where a surfer left alone waits: passing waves wash them in, and they paddle back.
    station: (f64, f64),
    /// Station along the reef where the focus wave is to be met.
    post: f64,
    trip: Option<Trip>,
    /// The focus wave was picked by rehearsal for that station.
    chosen: bool,
    /// How many times more to look past the waves in sight, if none of them works out in rehearsal. On a reef
    /// that closes out none ever may: then the best there is has to do.
    doubt: u8,
    /// How fast the clock runs, 1 = as it should.
    pub rate: f64,
    /// Going only as long as the player keeps paddling for the beach.
    by_hand: bool,
    /// The player has said to stand up on the focus wave, whatever rehearsal thinks of it.
    pub daring: bool,
    /// A direction still held from before the last decision does not call it off.
    deaf: bool,
    /// The go key was already down.
    pressed: bool,
    /// It was pressed while they were still getting onto the board.
    eager: bool,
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
        let mut s = Surf { reef, buoys, sea, title: String::new(), swell: None, t: 0.0, waves: VecDeque::new(), focus, surfer, body, going: false, side: RIGHT, station: (0.0, 0.0), post: TAKE_OFF_Z, trip: None, chosen: false, doubt: 0, rate: 1.0, by_hand: false, daring: false, deaf: false, pressed: false, eager: false, passed: f64::MIN, plans: UNTRIED, turn: 0, board, water, since_end: 99.0, last: None, rides: 0, made: 0, cuts: 0, order: Order { height: 1.0, period: 12.0, direction: 0.0, sets: 0.5, wind: 0.45, peel: 1.0 } };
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

    /// Seconds until the focus wave stands up in front of the surfer, or where they are heading.
    pub fn due(&self) -> f64 {
        self.reef.break_point(&self.focus, if self.crossing().is_some() { self.post } else { self.surfer.pos.z }).1 - self.t
    }

    /// On the long way back to the peak: from where to where.
    pub fn crossing(&self) -> Option<(DVec3, DVec3)> {
        self.trip.filter(|t| t.whole > 0.0).map(|t| (t.from, self.spot()))
    }

    /// Sitting still while the clock runs fast.
    pub fn waiting(&self) -> bool {
        self.trip.is_some_and(|t| t.whole == 0.0)
    }

    /// Paddling to where the next wave is to be met.
    pub fn heading_out(&self) -> bool {
        self.going && !self.by_hand && self.surfer.stage == Stage::Prone && self.to_go() > 8.0
    }

    /// None of the waves in sight can be ridden.
    pub fn flat(&self) -> bool {
        self.doubt > 0
    }

    /// Too close to the beach to go further in.
    pub fn shallow(&self) -> bool {
        self.surfer.stage == Stage::Prone && self.surfer.pos.x > self.reef.shallows(self.surfer.pos.z) - 8.0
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

    /// Next wave worth riding at station `z` that can still be reached: not one of the smallest of this sea
    /// (`WORTH`), else the best coming.
    fn best(&self, z: f64, notice: f64) -> Wave {
        let due = |w: &Wave| self.reef.break_point(w, z).1 - self.t;
        let coming = || self.waves.iter().filter(|w| w.breaks && due(w) > notice);
        // a good one that can be ridden, before long; then any good one
        let good = |w: &&Wave| w.h > WORTH * self.sea.hs_reef;
        let good = coming().find(|w| good(w) && RIDEABLE.contains(&w.h)).or_else(|| coming().take(12).filter(|w| RIDEABLE.contains(&w.h)).max_by(|a, b| a.h.total_cmp(&b.h))).or_else(|| coming().find(good));
        let best = good.or_else(|| coming().max_by(|a, b| a.h.total_cmp(&b.h)));
        *best.unwrap_or(self.waves.back().unwrap())
    }

    /// Of the next few waves, the first that can be caught and ridden from station `z` according to rehearsal.
    fn choose(&self, z: f64, notice: f64) -> Option<Wave> {
        let (first, due) = (self.best(z, notice), |w: &Wave| self.reef.break_point(w, z).1);
        let mut next: Vec<Wave> = self.waves.iter().filter(|w| w.breaks && due(w) - self.t > notice && RIDEABLE.contains(&w.h) && **w != first).copied().collect();
        // the smallest only if nothing else will do
        next.sort_by_key(|w| w.h <= WORTH * self.sea.hs_reef);
        let works = |w: &Wave| {
            let t = due(w) - TURN_FROM;
            // one that is nearly there has to be caught from where they are now
            let (s, t) = if t < self.t { (self.surfer.clone(), self.t) } else { (Surfer::lineup(&self.reef, *w, self.reef.break_point(w, z).0 - outside(w), z, t), t) };
            // Any one start will do: `weigh` keeps looking for the best until the wave is there, and lets it go by
            // if none is left.
            let (s, found) = (&s, &AtomicBool::new(false));
            // side by side: this happens in the middle of a frame
            std::thread::scope(|sc| {
                for lead in LEADS {
                    sc.spawn(move || {
                        // hardest first: a wave that cannot be caught so is not caught with less
                        for help in HELPS.into_iter().rev() {
                            if found.load(Relaxed) {
                                return;
                            }
                            let score = s.rehearse(&self.reef, w, t, Go { lead, help });
                            if score > 0.0 {
                                found.store(true, Relaxed);
                            } else if score <= -2.0 {
                                return;
                            }
                        }
                    });
                }
            });
            found.load(Relaxed)
        };
        std::iter::once(first).chain(next).take(10).find(works)
    }

    fn aim(&mut self, w: Wave) {
        if w != self.focus {
            self.focus = w;
            self.plans = UNTRIED;
        }
    }

    /// The wave whose water is at (x, z) now: the one with the nearest crest of those that reach there. The
    /// solved water ends some 60 m behind a crest and before it.
    pub fn under(&self, x: f64, z: f64) -> Wave {
        let gap = |w: &Wave| (self.reef.crest_x(w, z, self.t) - x).abs();
        let near = |reach: bool| self.waves.iter().filter(|w| (w.t - self.t).abs() < 90.0 && (!reach || self.reef.reaches(w, x, z, self.t))).min_by(|a, b| gap(a).total_cmp(&gap(b)));
        *near(true).or_else(|| near(false)).unwrap_or(&self.focus)
    }

    /// Back in the lineup, with the clock moved on to shortly before the next good wave. This is a cut, for when
    /// a new swell or session starts: in play nobody is moved like that (see `seek`).
    pub fn skip(&mut self) {
        self.skip_to(LINEUP_WAIT);
    }

    /// The same, `wait` seconds before that wave breaks. `skip` again shortens a wait.
    pub fn skip_to(&mut self, wait: f64) {
        self.feed();
        let z = take_off_z(self.side);
        self.focus = self.choose(z, wait).unwrap_or_else(|| self.best(z, wait));
        self.t = self.t.max(self.reef.break_point(&self.focus, z).1 - wait);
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
        let z = take_off_z(self.side);
        let x = self.reef.break_point(&self.focus, z).0 - outside(&self.focus);
        let w = self.under(x, z);
        self.surfer = Surfer::lineup(&self.reef, w, x, z, self.t);
        self.water = Patch::new(&self.reef, &self.surfer, self.t);
        self.board = self.surfer.board(&self.reef, self.t);
        let who = self.body.who;
        self.body = Body::new(who, target(who, &self.surfer, self.board.1).0);
        self.since_end = 99.0;
        (self.going, self.daring) = (false, false);
        (self.trip, self.rate, self.doubt, self.post, self.chosen) = (None, 1.0, 0, z, true);
        self.station = (x, z);
        self.cuts += 1;
    }

    /// Where to wait for the focus wave.
    fn spot(&self) -> DVec3 {
        DVec3::new(self.reef.break_point(&self.focus, self.post).0 - outside(&self.focus), 0.0, self.post)
    }

    /// Metres from the surfer to there, round the break.
    fn to_go(&self) -> f64 {
        let (p, to) = (self.surfer.pos, self.spot());
        let abreast = self.reef.break_point(&self.focus, p.z).0 - outside(&self.focus);
        if (p.z - to.z).abs() < 3.0 { (p.x - to.x).hypot(p.z - to.z) } else { (p.x - abreast).abs() + 1.4 * (p.z - to.z).abs() }
    }

    /// Go for a wave at station `z`: the one coming if they are well placed for it, else set out for the next
    /// that can be ridden there, or if there is none, from the peak on the same side.
    fn seek(&mut self, z: f64) {
        (self.going, self.by_hand) = (true, false);
        let p = self.surfer.pos;
        let off = self.reef.break_point(&self.focus, p.z).0 - p.x;
        self.post = z;
        self.side = side_of(z);
        let peak = take_off_z(self.side);
        if (p.z - z).abs() < 15.0 && (8.0..45.0).contains(&off) && (-0.5..LONG_WAIT).contains(&self.due()) && self.t - self.passed > 1.0 {
            return;
        }
        self.feed();
        // sitting there already they can have one that is nearly there
        let notice = |s: &Self| if s.to_go() < 8.0 { SOON } else { s.time_to_go() + READY };
        let mut found = self.choose(z, notice(self));
        if found.is_none() && z != peak {
            self.post = peak;
            found = self.choose(peak, notice(self));
        }
        self.doubt = if found.is_some() { 0 } else { 6 };
        self.aim(found.unwrap_or_else(|| self.best(self.post, notice(self))));
        self.chosen = true;
        let whole = self.to_go();
        self.trip = (whole > FAR).then_some(Trip { from: p, whole, age: 0.0 });
    }

    /// Seconds by the clock of the sea to get to the spot.
    fn time_to_go(&self) -> f64 {
        let left = self.to_go();
        if left > FAR { (CROSSING + 3.0) * CROSSING_RATE } else { left / TRAVEL }
    }

    /// Go for the next good wave from here, if this is a place for it: a right or a left, by the side of the peak.
    fn want(&mut self) {
        let z = self.surfer.pos.z;
        let side = side_of(z);
        let peak = take_off_z(side);
        // along the ride from the take-off, whichever way that runs; not from right at the peak, where it breaks first
        let along = side * (z - peak);
        let last = side * (self.reef.kind.end(side) - peak) - LEAST_RIDE;
        self.seek(if along < last { peak + side * along.max(-10.0) } else { peak });
    }

    /// Lying in the lineup at the peak, on either side of it, or on the way there.
    pub fn at_the_peak(&self) -> bool {
        let there = |z: f64| (z - take_off_z(side_of(z))).abs() < 20.0;
        there(if self.going { self.post } else { self.surfer.pos.z })
    }

    /// Paddle back up to the peak, for the longest ride. From there, over to its other side, to ride the other way.
    pub fn to_the_peak(&mut self) {
        if self.surfer.stage == Stage::Prone && self.surfer.end.is_none() {
            // (`post` tells where they are bound for, `side` which side that is)
            let side = if self.going { self.side } else { side_of(self.surfer.pos.z) };
            self.seek(take_off_z(if self.at_the_peak() { -side } else { side }));
        }
    }

    /// One step of a `Trip`. Any key that points somewhere ends it, right there.
    fn travel(&mut self, mut trip: Trip, dt: f64, keys: Option<Keys>) {
        let stop = keys.is_some_and(|k| k.crouch || k.toward != (0.0, 0.0) && !self.deaf);
        trip.age += dt;
        let (p, left, due) = (self.surfer.pos, self.to_go(), self.due());
        let crossing = trip.whole > 0.0;
        let want = if crossing {
            CROSSING_RATE
        } else if trip.age < 1.2 {
            1.0 // the view is still on its way back to them
        } else {
            (1.0 + (due - READY) * 0.6).clamp(1.0, if self.doubt > 0 { 40.0 } else { 10.0 })
        };
        self.rate += (want - self.rate) * (1.0 - (-3.0 * dt).exp());
        self.t += dt * self.rate;
        self.feed();
        let w = self.under(p.x, p.z);
        if crossing {
            // behind time: leave that one, there will be others
            if left > 15.0 && due < TURN_FROM {
                self.aim(self.best(self.post, self.time_to_go() + READY + 4.0));
            }
            // straight out through the break, then along behind it
            let line = |z: f64| self.reef.break_point(&self.focus, z).0 - outside(&self.focus);
            let to = if (p.z - self.post).abs() < 3.0 {
                self.spot()
            } else if p.x > line(p.z) + 10.0 {
                DVec3::new(line(p.z), 0.0, p.z)
            } else {
                let z = p.z + (self.post - p.z).clamp(-12.0, 12.0);
                DVec3::new(line(z), 0.0, z)
            };
            // set off and arrive gently, whatever the distance
            let speed = (trip.whole / CROSSING).clamp(14.0, 66.0).min(5.0 + 1.6 * left).min(4.0 + 30.0 * trip.age);
            self.surfer.travel(&self.reef, w, self.t, dt, to, speed);
        } else {
            if self.doubt > 0 && due < READY + 4.0 {
                let found = self.choose(self.post, due + 1.0);
                // one that will not do is only waited for to see what comes after it
                self.doubt = if found.is_some() { 0 } else { self.doubt - 1 };
                if let Some(w) = found {
                    self.aim(w);
                } else if self.doubt > 0 {
                    self.aim(*self.waves.back().unwrap());
                }
            }
            self.surfer.travel(&self.reef, w, self.t, dt, p, 0.0);
        }
        self.water.rest(&self.reef, &self.surfer, self.t);
        self.station = (self.surfer.pos.x, self.surfer.pos.z);
        self.trip = Some(if crossing && left <= 1.0 { Trip { whole: 0.0, age: 0.0, ..trip } } else { trip });
        if stop {
            self.going = false;
        }
        if stop || !crossing && self.due() < READY + 0.5 {
            (self.trip, self.rate, self.doubt) = (None, 1.0, 0);
        }
    }

    /// The ride or the fall is over: back onto the board, right here.
    fn mount(&mut self) {
        let (at, rot) = self.board;
        let (hips, turn) = match &self.surfer.fall {
            Some(f) => (f.pos.as_vec3(), f.rot.as_quat()),
            None => (at + rot * (self.body.pose[PELVIS].pos + Vec3::Y * RIDER_UP), rot),
        };
        let w = self.under(self.surfer.pos.x, self.surfer.pos.z);
        self.surfer.mount(&self.reef, w, self.t);
        self.water.rebase(&self.reef, &self.surfer, self.t);
        self.surfer.shift = DVec3::ZERO;
        self.surfer.shift = at.as_dvec3() - self.surfer.board(&self.reef, self.t).0.as_dvec3();
        self.board = self.surfer.board(&self.reef, self.t);
        let back = self.board.1.inverse();
        self.body.take_hold(back * turn, back * (hips - self.board.0) - Vec3::Y * RIDER_UP);
        self.eager = false;
        self.station = (self.surfer.pos.x, self.surfer.pos.z);
        (self.going, self.daring) = (false, false);
        self.aim(self.best(self.surfer.pos.z, SOON));
    }

    /// Rehearse ways to go for the focus wave. One or two are tried each step, so the choice keeps up with
    /// where the board and the wave really are.
    fn weigh(&mut self) {
        let due = self.due();
        if due > TURN_FROM + 1.0 {
            self.plans = UNTRIED;
        } else if !self.surfer.gliding() {
            let ways = LEADS.len() * HELPS.len();
            for _ in 0..ways {
                self.turn = (self.turn + 1) % ways;
                let (i, j) = (self.turn / HELPS.len(), self.turn % HELPS.len());
                // starting times already gone by all mean "now": keep only the nearest
                if LEADS[i] > due && LEADS.get(i + 1).is_some_and(|l| *l > due) {
                    self.plans[i][j] = f64::MIN;
                    continue;
                }
                self.plans[i][j] = self.surfer.rehearse(&self.reef, &self.focus, self.t, Go { lead: LEADS[i], help: HELPS[j] });
                break;
            }
        }
    }

    /// The way that rehearsed best, and how well.
    fn way(&self) -> (Go, f64) {
        let (i, j) = (0..LEADS.len()).flat_map(|i| (0..HELPS.len()).map(move |j| (i, j))).max_by(|a, b| self.plans[a.0][a.1].total_cmp(&self.plans[b.0][b.1])).unwrap();
        (Go { lead: LEADS[i], help: HELPS[j] }, self.plans[i][j])
    }

    fn go(&mut self) -> Controls {
        self.weigh();
        let (go, score) = self.way();
        if self.daring {
            // with all they have if no way was found
            let go = if score > 0.0 { go } else { Go { lead: f64::MAX, help: 1.8 } };
            let c = self.surfer.catch(&self.reef, &self.focus, self.t, self.post, go);
            return Controls { stand: self.surfer.can_stand(), ..c };
        }
        // out of place for this one: let it go by and be ready for the next
        if (0.0..3.0).contains(&self.due()) && !self.surfer.gliding() && score < 0.0 && score > f64::MIN {
            self.passed = self.t;
            self.aim(self.best(self.post, SOON));
            self.chosen = false;
        } else if self.due() > LONG_WAIT && self.t - self.passed > 2.5 {
            if !self.chosen {
                self.seek(self.post);
            } else if self.to_go() < 6.0 && self.surfer.sit.x > 0.9 {
                self.trip = Some(Trip { from: self.surfer.pos, whole: 0.0, age: 1.0 });
            }
        }
        self.surfer.catch(&self.reef, &self.focus, self.t, self.post, go)
    }

    /// The wave that is about to break where the surfer lies, for them to stand up on if they say so.
    pub fn at_hand(&self) -> Option<Wave> {
        let p = self.surfer.pos;
        let due = |w: &Wave| self.reef.break_point(w, p.z).1 - self.t;
        let there = |w: &&Wave| w.breaks && AT_HAND.contains(&due(w)) && (-4.0..40.0 * w.grown).contains(&(p.x - self.reef.crest_x(w, p.z, self.t)));
        self.waves.iter().filter(there).min_by(|a, b| due(a).abs().total_cmp(&due(b).abs())).copied().filter(|_| self.surfer.stage == Stage::Prone && self.surfer.end.is_none())
    }

    /// What a player lying on the board wants. Going for a wave is one decision, made with the go key;
    /// pointing anywhere calls it off. Paddling for the beach as the wave comes gets help with it. The go key with
    /// the wave right there stands up on it, be it one that the game would let go by.
    fn lying(&mut self, k: Keys) -> Controls {
        let (x, z) = k.toward;
        let p = self.surfer.pos;
        let pointing = x != 0.0 || z != 0.0;
        let beach = x > 0.7 * x.hypot(z);
        self.deaf &= pointing;
        let here = self.at_hand().filter(|_| k.go && !self.pressed && (self.going || beach || self.t - self.passed < 3.0));
        if let Some(w) = here {
            self.aim(w);
            (self.going, self.by_hand, self.daring, self.post, self.deaf) = (true, false, true, p.z, pointing);
        } else if k.go && !self.pressed && (!self.going || self.by_hand) {
            self.deaf = pointing;
            self.want();
        } else if self.going && !self.surfer.gliding() && if self.by_hand { !beach } else { pointing && !self.deaf && !(beach && self.due() < PADDLE_FROM + 1.0) } {
            self.going = false;
        } else if !self.going && beach && (-1.0..TURN_FROM).contains(&self.due()) {
            // they keep paddling until it is time to: then the timing and the strength are lent to them
            self.weigh();
            let (go, score) = self.way();
            if score > 0.0 && self.due() < go.lead + 0.3 {
                (self.going, self.by_hand, self.post) = (true, true, self.surfer.pos.z);
            }
        }
        if self.going && !k.crouch {
            return self.go();
        }
        self.daring = false;
        let mut k = k;
        if pointing {
            self.station = (p.x, p.z);
        } else {
            let (dx, dz) = (self.station.0 - p.x, self.station.1 - p.z);
            // off the spot: paddle back, all the way once started
            if dx.hypot(dz) > if self.surfer.sit.x > 0.5 { 5.0 } else { 2.0 } {
                k.toward = (dx, dz);
            }
        }
        self.surfer.roam(&self.reef, k, self.t, pointing)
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
        if let (Some(trip), true) = (self.trip, prone) {
            self.deaf &= keys.is_some_and(|k| k.toward != (0.0, 0.0));
            self.travel(trip, dt, keys);
            self.pressed = keys.is_some_and(|k| k.go);
            self.since_end += dt;
            self.board = self.surfer.board(&self.reef, self.t);
            self.body.step(&self.surfer, self.board.1, dt as f32);
            return;
        }
        if prone {
            // waves pass underneath: hand over between them where the water is calm
            let w = self.under(self.surfer.pos.x, self.surfer.pos.z);
            if w != self.surfer.wave {
                self.surfer.change_wave(&self.reef, w, self.t);
                self.water.rebase(&self.reef, &self.surfer, self.t);
            }
            if self.due() < -4.0 {
                self.aim(self.best(self.surfer.pos.z, SOON));
                (self.chosen, self.daring) = (false, false);
            }
        }
        let going = self.surfer.end.is_none();
        if prone && self.surfer.getting_on.is_some() {
            self.eager |= keys.is_some_and(|k| k.go && !self.pressed);
        } else if prone && std::mem::take(&mut self.eager) && keys.is_some() {
            self.deaf = true;
            self.want();
        }
        let input = match keys {
            _ if prone && self.surfer.getting_on.is_some() => Some(Controls::default()),
            Some(k) if prone => Some(self.lying(k)),
            Some(k) => {
                if k.go && !self.pressed && self.riding() && self.surfer.time_up() > 1.5 {
                    self.surfer.step_off(&self.reef, self.t);
                }
                Some(self.surfer.hands(k, dt))
            }
            None if prone => {
                if !self.going || self.by_hand {
                    self.seek(take_off_z(side_of(self.surfer.pos.z)));
                }
                Some(self.go())
            }
            None => None,
        };
        self.pressed = keys.is_some_and(|k| k.go);
        for k in 0..2 {
            if self.surfer.end.is_none() || !going {
                self.surfer.step(&self.reef, self.t + k as f64 * dt * 0.5, dt * 0.5, input);
            }
        }
        if prone && self.surfer.stage == Stage::Up {
            self.focus = self.surfer.wave;
            (self.going, self.daring) = (false, false);
        }
        if going {
            if let Some(e) = self.surfer.end {
                self.since_end = 0.0;
                self.last = Some(e);
                if self.surfer.stage == Stage::Up {
                    self.rides += 1;
                    self.made += matches!(e, End::Channel | End::Reef) as u32;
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
        // play out the fall or the glide over the shoulder, then carry on from there
        let over = match self.surfer.end {
            None => f64::MAX,
            // slow already, on the calm back of the wave
            Some(End::Over) => 0.25,
            Some(e) if e.made() => 2.0,
            Some(_) => 4.4,
        };
        let ready = self.surfer.fall.is_none_or(|f| f.ready(self.surfer.pos, self.surfer.fwd)) || self.since_end > 8.0;
        if self.since_end > over && ready {
            self.mount();
        }
    }
}
