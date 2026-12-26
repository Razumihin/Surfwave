//! A live layer of water on top of the solved wave.
//!
//! Small disturbances of a free surface: height `eta` along the surface normal and velocity
//! potential `phi`, riding on the big wave's flow (linear theory for deep water):
//!     D eta / Dt = |k| phi          D phi / Dt = -g eta - p / rho
//! |k| is applied by FFT, so ripples and wakes of every length travel at their true speeds.
//! `g` is the local pull along the surface normal and `p` whatever presses on the water.
//! The grid has `N` rows along the crest (z) and `N` columns along the surface.
use std::f32::consts::{PI, TAU};

pub const N: usize = 128;
/// Cell size, m.
pub const H: f32 = 0.07;
const RHO: f32 = 1025.0;
/// Cells over which waves are absorbed at the border.
const SPONGE: f32 = 14.0;

#[derive(Clone, Copy, Default)]
struct C(f32, f32);

pub struct Layer {
    pub eta: Vec<f32>,
    pub phi: Vec<f32>,
    pub foam: Vec<f32>,
    /// Vertical speed of the surface at the last step, m/s.
    pub rise: Vec<f32>,
    k: Vec<f32>,
    calm: Vec<f32>,
    twiddle: Vec<C>,
    work: Vec<C>,
}

impl Default for Layer {
    fn default() -> Self {
        let f = |i: usize| if i <= N / 2 { i as f32 } else { i as f32 - N as f32 } * TAU / (N as f32 * H);
        let edge = |i: usize| ((i.min(N - 1 - i)) as f32 / SPONGE).min(1.0);
        let grid = |g: &dyn Fn(usize, usize) -> f32| (0..N * N).map(|q| g(q / N, q % N)).collect::<Vec<f32>>();
        Layer {
            eta: vec![0.0; N * N],
            phi: vec![0.0; N * N],
            foam: vec![0.0; N * N],
            rise: vec![0.0; N * N],
            k: grid(&|r, c| f(r).hypot(f(c))),
            calm: grid(&|r, c| (1.0 - edge(r).min(edge(c))).powi(2)),
            twiddle: (0..N / 2).map(|i| { let a = -TAU * i as f32 / N as f32; C(a.cos(), a.sin()) }).collect(),
            work: vec![C::default(); N * N],
        }
    }
}

/// Four-point cubic interpolation of a row at column `x`; zero outside.
fn cubic(row: &[f32], x: f32) -> f32 {
    if !(1.0..(N - 3) as f32).contains(&x) {
        return 0.0;
    }
    let i = x as usize;
    let f = x - i as f32;
    let (a, b, c, d) = (row[i - 1], row[i], row[i + 1], row[i + 2]);
    b + 0.5 * f * (c - a + f * (2.0 * a - 5.0 * b + 4.0 * c - d + f * (3.0 * (b - c) + d - a)))
}

impl Layer {
    /// Move the pattern along the crest by whole cells (the grid follows the board).
    pub fn shift_rows(&mut self, by: isize) {
        for f in [&mut self.eta, &mut self.phi, &mut self.foam] {
            if by.unsigned_abs() >= N {
                f.fill(0.0);
            } else if by > 0 {
                f.copy_within(by as usize * N.., 0);
                f[(N - by as usize) * N..].fill(0.0);
            } else if by < 0 {
                let b = by.unsigned_abs();
                f.copy_within(..(N - b) * N, b * N);
                f[..b * N].fill(0.0);
            }
        }
    }

    /// Carry everything with the flow: `from[cell]` is the column its water came from.
    pub fn carry(&mut self, from: &[f32], dt: f32) {
        let mut out = [0.0; N];
        for f in [&mut self.eta, &mut self.phi, &mut self.foam] {
            for (row, src) in f.chunks_mut(N).zip(from.chunks(N)) {
                for (o, x) in out.iter_mut().zip(src) {
                    *o = cubic(row, *x);
                }
                row.copy_from_slice(&out);
            }
        }
        let fade = (-dt / 1.1).exp();
        self.foam.iter_mut().for_each(|f| *f = (*f * fade).clamp(0.0, 1.5));
    }

    fn fft_rows(&mut self, inverse: bool) {
        let bits = N.trailing_zeros();
        for row in self.work.chunks_mut(N) {
            for i in 0..N {
                let j = i.reverse_bits() >> (usize::BITS - bits);
                if i < j {
                    row.swap(i, j);
                }
            }
            let mut len = 2;
            while len <= N {
                for s in (0..N).step_by(len) {
                    for i in 0..len / 2 {
                        let mut w = self.twiddle[i * N / len];
                        if inverse {
                            w.1 = -w.1;
                        }
                        let (a, b) = (row[s + i], row[s + i + len / 2]);
                        let t = C(b.0 * w.0 - b.1 * w.1, b.0 * w.1 + b.1 * w.0);
                        row[s + i] = C(a.0 + t.0, a.1 + t.1);
                        row[s + i + len / 2] = C(a.0 - t.0, a.1 - t.1);
                    }
                }
                len *= 2;
            }
        }
        for r in 0..N {
            for c in 0..r {
                self.work.swap(r * N + c, c * N + r);
            }
        }
    }

    /// Advance the water. `g` and `p` are per cell (m/s2, Pa).
    pub fn step(&mut self, g: &[f32], p: &[f32], dt: f32) {
        // potential first, then height from the new potential: stable, and conserves energy
        for q in 0..N * N {
            let e = self.eta[q];
            // steep water spills instead of growing without limit
            let spill = 1.0 + 30.0 * (e.abs() - 0.22).max(0.0);
            self.phi[q] = (self.phi[q] - dt * (g[q] * e + p[q] / RHO)) * (1.0 - (dt * (0.10 + 9.0 * self.calm[q]) * spill).min(0.9));
            self.work[q] = C(self.phi[q], 0.0);
        }
        self.fft_rows(false);
        self.fft_rows(false);
        let kmax = PI / H;
        for (w, k) in self.work.iter_mut().zip(&self.k) {
            // drop the shortest waves the grid cannot carry
            let m = k * (-(k / (0.80 * kmax)).powi(6)).exp() / (N * N) as f32;
            *w = C(w.0 * m, w.1 * m);
        }
        self.fft_rows(true);
        self.fft_rows(true);
        for q in 0..N * N {
            self.rise[q] = self.work[q].0;
            let e = (self.eta[q] + dt * self.rise[q]) * (1.0 - (dt * 9.0 * self.calm[q]).min(0.9));
            self.eta[q] = if e.abs() > 0.16 { e.signum() * (0.16 + 0.12 * ((e.abs() - 0.16) / 0.12).tanh()) } else { e };
        }
    }

    /// (value, d/dcolumn, d/drow) of the height at fractional (row, column), slopes per metre.
    pub fn height(&self, r: f32, c: f32) -> (f32, f32, f32) {
        if !(0.0..(N - 1) as f32).contains(&r) || !(0.0..(N - 1) as f32).contains(&c) {
            return (0.0, 0.0, 0.0);
        }
        let (i, j) = (r as usize, c as usize);
        let (u, v) = (r - i as f32, c - j as f32);
        let e = |a: usize, b: usize| self.eta[(i + a) * N + j + b];
        let (a, b, c, d) = (e(0, 0), e(0, 1), e(1, 0), e(1, 1));
        let top = a + (b - a) * v;
        let low = c + (d - c) * v;
        (top + (low - top) * u, ((b - a) * (1.0 - u) + (d - c) * u) / H, (low - top) / H)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A standing ripple must swing at omega^2 = g k.
    #[test]
    fn ripples_have_the_right_period() {
        for m in [4, 9, 20] {
            let mut l = Layer::default();
            l.calm.fill(0.0);
            let k = TAU * m as f32 / (N as f32 * H);
            for q in 0..N * N {
                l.eta[q] = 0.01 * (k * (q % N) as f32 * H).cos();
            }
            let (g, p) = (vec![9.81; N * N], vec![0.0; N * N]);
            let dt = 1.0 / 120.0;
            let (mut t, mut last) = (0.0, l.eta[0]);
            let quarter = loop {
                l.step(&g, &p, dt);
                t += dt;
                if l.eta[0] <= 0.0 {
                    break t - dt * l.eta[0] / (l.eta[0] - last);
                }
                last = l.eta[0];
            };
            let expect = TAU / (9.81 * k).sqrt() / 4.0;
            println!("wavelength {:.2} m: quarter period {quarter:.3} s, theory {expect:.3}", TAU / k);
            assert!((quarter / expect - 1.0).abs() < 0.05);
        }
    }

    /// Pressure patch of a planing board on a stream: returns (drag over lift, max wave behind).
    fn tow(speed: f32, load: f32, beam: f32, length: f32) -> (Layer, f32) {
        let mut l = Layer::default();
        let mut p = vec![0.0; N * N];
        let (r0, c0) = (64.0, 38.0);
        for q in 0..N * N {
            let (z, x) = (((q / N) as f32 - r0) * H, ((q % N) as f32 - c0) * H);
            let (u, v) = (z / (beam / 2.0), x / length);
            if u.abs() < 1.0 && (0.0..1.0).contains(&v) {
                p[q] = (1.0 - u * u).sqrt() * (1.0 - v).sqrt();
            }
        }
        let sum: f32 = p.iter().sum::<f32>() * H * H;
        p.iter_mut().for_each(|x| *x *= load / sum);
        let g = vec![9.81; N * N];
        let dt = 1.0 / 120.0;
        let from: Vec<f32> = (0..N * N).map(|q| (q % N) as f32 - speed * dt / H).collect();
        for _ in 0..400 {
            l.carry(&from, dt);
            l.step(&g, &p, dt);
        }
        // the hull pushes along its own slope
        let drag: f32 = (0..N * N).filter(|q| p[*q] > 0.0).map(|q| p[q] * (l.eta[q + 1] - l.eta[q - 1]) / (2.0 * H) * H * H).sum();
        (l, drag.abs() / load)
    }

    /// Resistance of the simulated water against Savitsky's towing-tank fit for planing plates.
    #[test]
    fn planing_drag_is_realistic() {
        for v in [5.0f32, 7.0, 10.0] {
            let (beam, len, load) = (0.46f32, 0.75f32, 600.0f32);
            let (l, sim) = tow(v, load, beam, len);
            let cl = load / (0.5 * RHO * v * v * beam * beam);
            let trim = (cl / (0.012 * (len / beam).sqrt())).powf(1.0 / 1.1).to_radians();
            let deepest = l.eta.iter().fold(0f32, |a, b| a.min(*b));
            println!("{v:4.1} m/s: drag/lift simulated {sim:.3}, Savitsky {:.3}; trough {deepest:.2} m", trim.tan());
            assert!((0.4..2.0).contains(&(sim / trim.tan())));
        }
    }

    /// The wake of something slow and small stays inside Kelvin's 19.5 degree wedge.
    #[test]
    fn wake_has_kelvin_angle() {
        let (l, _) = tow(2.2, 60.0, 0.3, 0.3);
        let (mut inside, mut outside) = (0.0, 0.0);
        for r in 16..N - 16 {
            for c in 70..N - 16 {
                let a = ((r as f32 - 64.0) / (c as f32 - 40.0)).atan().abs().to_degrees();
                let e = l.eta[r * N + c].powi(2);
                if a < 23.0 { inside += e } else if a > 30.0 { outside += e }
            }
        }
        println!("wave energy inside 23 deg {inside:.4}, outside 30 deg {outside:.5}");
        assert!(inside > 8.0 * outside);
    }

    #[test]
    fn step_is_fast() {
        let mut l = Layer::default();
        let (g, p) = (vec![9.81; N * N], vec![1.0; N * N]);
        let t = std::time::Instant::now();
        (0..200).for_each(|_| l.step(&g, &p, 1.0 / 120.0));
        println!("one step: {:.2} ms", t.elapsed().as_secs_f64() * 5.0);
    }
}
