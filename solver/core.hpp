#pragma once
// 2D fully nonlinear potential-flow solver for an overturning wave.
//
// A solitary wave travels in a periodic channel from deep water up a slope onto
// a shallow reef. Surface and bed are vortex sheets (Baker/Meiron/Orszag style);
// surface points are material particles, so the surface can fold over itself.
// Valid until the lip lands: potential flow has no splash-up or turbulence.
//
// Units: offshore depth = 1, g = 1.
// Shared by breaker.cpp (overturning) and whitewater.cpp (after the lip lands).
#include <vector>
#include <algorithm>
#ifdef __APPLE__
#define ACCELERATE_NEW_LAPACK
#include <Accelerate/Accelerate.h>
#include <dispatch/dispatch.h>
// f(k) for every k below n, on all cores
template <class F> static void each(size_t n, F f) { dispatch_apply(n, dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^(size_t k) { f(k); }); }
#else
#include <atomic>
#include <thread>
typedef int __LAPACK_int;
extern "C" void dgesv_(const int* n, const int* nrhs, double* a, const int* lda, int* piv, double* b, const int* ldb, int* info);
template <class F> static void each(size_t n, F f) {
    std::atomic<size_t> next{0}; std::vector<std::thread> t;
    for (unsigned c = std::max(1u, std::thread::hardware_concurrency()); c--;) t.emplace_back([&] { for (size_t k; (k = next++) < n;) f(k); });
    for (auto& q : t) q.join();
}
#endif
#include <complex>
#include <vector>
#include <cstdio>
#include <cstdlib>
#include <cmath>
#include <algorithm>
using cd = std::complex<double>;
using Vec = std::vector<double>;
using CVec = std::vector<cd>;

static const int N = 512;              // surface points (even)
static const int M = 256;              // bed points (even)
static const double L = 40.0;          // channel period
static const double XTOE = getenv("TOE") ? atof(getenv("TOE")) : 14.0; // start of slope: earlier for gentle ones, so that the whitewater has room
double DTMAX = 0.02, CFL = 0.2;
double H0 = 0.45, HR = 0.4, SLOPE = 1.0 / 12.0;

double smooth_step(double t) { t = std::clamp(t, 0.0, 1.0); return t*t*t*(t*(6*t-15)+10); }
double bed(double x) {
    x -= L * std::floor(x / L);
    double rise = 1.0 - HR;
    double w = rise / SLOPE;
    double up = smooth_step((x - XTOE) / w);
    double down = smooth_step((x - 35.0) / 4.0);
    return -1.0 + rise * (up - down);
}

// Derivative with respect to the (integer) index of a periodic array: 10th-order.
template <class T> std::vector<T> deriv(const std::vector<T>& f, double jump) {
    static const double c[5] = {5.0/6, -5.0/21, 5.0/84, -5.0/504, 1.0/1260};
    int n = f.size(); std::vector<T> d(n);
    auto at = [&](int i) -> T {
        if (i < 0) return f[i + n] - T(jump);
        if (i >= n) return f[i - n] + T(jump);
        return f[i]; };
    for (int i = 0; i < n; i++) {
        T s = T(0);
        for (int k = 1; k <= 5; k++) s += c[k-1] * (at(i+k) - at(i-k));
        d[i] = s;
    }
    return d;
}
// 15-point Longuet-Higgins & Cokelet-type filter against sawtooth modes.
template <class T> void filter(std::vector<T>& f, double jump, double strength) {
    // (delta^2)^4 high-order filter: removes only the grid-scale mode.
    int n = f.size(); std::vector<T> g(n);
    static const double b[5] = {70, -56, 28, -8, 1};
    auto at = [&](int i) -> T {
        if (i < 0) return f[i + n] - T(jump);
        if (i >= n) return f[i - n] + T(jump);
        return f[i]; };
    for (int i = 0; i < n; i++) {
        T s = b[0] * at(i);
        for (int k = 1; k <= 4; k++) s += b[k] * (at(i+k) + at(i-k));
        g[i] = f[i] - strength / 256.0 * s;
    }
    f = g;
}

CVec zb, zb_a;           // bed points and tangent
double PHIJUMP = 0;      // potential jump over one period (mean circulation)

CVec G_Z, G_ZA; Vec G_g; // last solve, for sampling the interior velocity

// Given surface z and potential phi, return material velocity (u + iv).
CVec velocity(const CVec& z, const Vec& phi) {
    const int T = N + M;
    CVec za = deriv(z, L);
    Vec pa = deriv(phi, PHIJUMP);
    CVec Z(T), ZA(T);
    for (int i = 0; i < N; i++) { Z[i] = z[i]; ZA[i] = za[i]; }
    for (int i = 0; i < M; i++) { Z[N+i] = zb[i]; ZA[N+i] = zb_a[i]; }
    // conj velocity: W(z) = 1/(2 i L) * sum gamma_k cot(pi (z - z_k)/L)
    static CVec K; K.assign((size_t)T * T, 0);
    const cd pref = 1.0 / (cd(0, 2) * L);
    cd* Kp = K.data(); const cd* Zp = Z.data();
    each(T, [&](size_t k) {
        for (int j = 0; j < T; j++) {
            if (j == (int)k) continue;
            // cot(a+ib) from real functions (faster than complex tan)
            cd a = 2 * M_PI * (Zp[j] - Zp[k]) / L;
            double b = a.imag(), e = std::exp(b), ch = 0.5 * (e + 1/e), sh = 0.5 * (e - 1/e);
            double den = ch - std::cos(a.real());
            Kp[j + k * T] = pref * cd(std::sin(a.real()) / den, -sh / den);
        }
    });
    // Diagonal of the principal-value integral (regular part at k = j):
    //   1/(2 pi i) * ( gamma z_aa / (2 z_a^2) - gamma' / z_a )
    static const double c5[5] = {5.0/6, -5.0/21, 5.0/84, -5.0/504, 1.0/1260};
    CVec zaa = deriv(za, 0.0), zbaa = deriv(zb_a, 0.0);
    const cd q0 = 1.0 / cd(0, 2 * M_PI);
    for (int j = 0; j < T; j++) {
        int o = j < N ? 0 : N, n = j < N ? N : M;
        cd zz = j < N ? zaa[j] : zbaa[j - N];
        K[j + (size_t)j * T] += q0 * zz / (2.0 * ZA[j] * ZA[j]);
        for (int m = 1; m <= 5; m++) {
            int kp = o + (j - o + m) % n, km = o + (j - o - m + n) % n;
            K[j + (size_t)kp * T] -= q0 * c5[m-1] / ZA[j];
            K[j + (size_t)km * T] += q0 * c5[m-1] / ZA[j];
        }
    }
    // One-sided limit: below a sheet, conj velocity = PV + s*gamma/(2 z_a).
    // For this orientation (left to right) below the sheet s = +1.
    static Vec A; A.assign((size_t)T * T, 0);
    Vec rhs(T, 0.0);
    for (int k = 0; k < T; k++) for (int j = 0; j < T; j++)
        A[j + (size_t)k * T] = std::real(ZA[j] * K[j + (size_t)k * T]);
    for (int j = 0; j < T; j++) A[j + (size_t)j * T] += 0.5;
    for (int j = 0; j < N; j++) rhs[j] = pa[j];  // bed rows: zero flow beneath the bed
    __LAPACK_int n = T, nrhs = 1, info; static std::vector<__LAPACK_int> piv(T);
    dgesv_(&n, &nrhs, A.data(), &n, piv.data(), rhs.data(), &n, &info);
    if (info) { fprintf(stderr, "solve failed %d\n", (int)info); exit(1); }
    G_Z = Z; G_ZA = ZA; G_g = rhs;
    CVec v(N);
    for (int j = 0; j < N; j++) {
        cd s = 0.5 * rhs[j] / za[j];
        for (int k = 0; k < T; k++) s += K[j + (size_t)k * T] * rhs[k];
        v[j] = std::conj(s);
    }
    return v;
}

struct State { CVec z; Vec phi; Vec label; };

// Redistribute points: fine around the crest, coarse elsewhere. Works in index
// space with 8-point Lagrange interpolation.
void regrid(State& s) {
    int ic = 0; for (int i = 0; i < N; i++) if (s.z[i].imag() > s.z[ic].imag()) ic = i;
    double xc = s.z[ic].real();
    CVec za = deriv(s.z, L); Vec cum(N + 1, 0), d(N);
    for (int i = 0; i < N; i++) {
        double dx = s.z[i].real() - xc - 0.3; dx -= L * std::round(dx / L);
        d[i] = std::abs(za[i]) * (1 + 8 * std::exp(-std::pow(dx / 1.8, 2)));
    }
    for (int i = 0; i < N; i++) cum[i+1] = cum[i] + 0.5 * (d[i] + d[(i+1)%N]);
    State o = s; int j = 0;
    for (int i = 1; i < N; i++) {
        double t = cum[N] * i / N; while (cum[j+1] < t) j++;
        double f = (t - cum[j]) / (cum[j+1] - cum[j]);
        double w[8];
        for (int a = 0; a < 8; a++) { w[a] = 1; for (int b = 0; b < 8; b++) if (b != a) w[a] *= (f - (b - 3)) / double(a - b); }
        cd z = 0; double p = 0, l = 0;
        for (int a = 0; a < 8; a++) {
            int q = j + a - 3, r = ((q % N) + N) % N; double tn = (q - r) / N;
            z += w[a] * (s.z[r] + tn * L); p += w[a] * (s.phi[r] + tn * PHIJUMP); l += w[a] * (s.label[r] + tn * L);
        }
        o.z[i] = z; o.phi[i] = p; o.label[i] = l;
    }
    s = o;
}
double energy(const State& s, const CVec& v) {
    // KE = 1/2 closed-integral phi dpsi, PE = 1/2 integral y^2 dx
    CVec za = deriv(s.z, L); double ke = 0, pe = 0;
    for (int i = 0; i < N; i++) {
        double dpsi = std::imag(std::conj(v[i]) * za[i]);
        ke += -0.5 * s.phi[i] * dpsi;
        pe += 0.5 * s.z[i].imag() * s.z[i].imag() * za[i].real();
    }
    // column at the periodic boundary: +1/2 * jump * flux
    double x = s.z[0].real(), yb = bed(x), h = s.z[0].imag() - yb, Q = 0; const int C = 40;
    for (int c = 0; c < C; c++) { cd p(x, yb + h * (c + .5) / C), w = 0;
        if (c < 4 || c >= C - 4) p = cd(x, yb + h * (c < 4 ? 4.5 : C - 4.5) / C); // avoid near-sheet quadrature
        for (size_t k = 0; k < G_Z.size(); k++) w += G_g[k] / (cd(0,2) * L) / std::tan(M_PI * (p - G_Z[k]) / L);
        Q += w.real() * h / C; }
    return pe + ke + 0.5 * PHIJUMP * Q;
}
double volume(const State& s) { CVec za = deriv(s.z, L); double a = 0;
    for (int i = 0; i < N; i++) a += s.z[i].imag() * za[i].real(); return a; }

