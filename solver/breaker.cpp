// Overturning solitary wave on a reef, up to the moment the lip lands. See core.hpp.
// Build: clang++ -O3 -ffast-math -fno-finite-math-only -std=c++17 breaker.cpp -framework Accelerate -o breaker
// Usage: ./breaker H0 reefDepth slope out.bin
#include "core.hpp"

int main(int argc, char** argv) {
    if (argc > 1) H0 = atof(argv[1]);
    if (argc > 2) HR = atof(argv[2]);
    if (argc > 3) SLOPE = atof(argv[3]);
    const char* out = argc > 4 ? argv[4] : "profiles.bin";
    zb.resize(M);
    for (int i = 0; i < M; i++) { double x = L * i / M; zb[i] = cd(x, bed(x)); }
    zb_a = deriv(zb, L);

    // Surface points clustered where the wave will break (density bump).
    const double XB = XTOE + (1 - HR) / SLOPE + 1.0, X0 = 6.5;
    State s; s.label.resize(N); s.z.resize(N); s.phi.resize(N);
    {
        const int F = 40000; Vec cum(F + 1, 0);
        auto dens = [&](double x) { return 1 + 5 * std::exp(-std::pow((x - XB) / 3.2, 2)); };
        for (int i = 0; i < F; i++) cum[i+1] = cum[i] + dens((i + .5) * L / F);
        int j = 0; double c = std::sqrt(1 + H0), k = std::sqrt(0.75 * H0);
        double tw = std::tanh(k * (L/2)); (void)tw;
        for (int i = 0; i < N; i++) {
            double t = cum[F] * i / N; while (cum[j+1] < t) j++;
            double x = (j + (t - cum[j]) / (cum[j+1] - cum[j])) * L / F;
            double e = H0 / std::pow(std::cosh(k * (x - X0)), 2);
            s.z[i] = cd(x, e);
        }
        // Surface potential from u ~ c*eta/(1+eta), integrated along the surface.
        double acc = 0, px = 0; j = 0;
        const int Q = 400000;
        for (int q = 0; q <= Q && j < N; q++) {
            double x = L * q / Q, e = H0 / std::pow(std::cosh(k * (x - X0)), 2);
            while (j < N && s.z[j].real() <= x) { s.phi[j++] = acc; }
            acc += c * e / (1 + e) * L / Q; px = x;
        }
        while (j < N) s.phi[j++] = acc;
        PHIJUMP = 0; for (int q = 0; q < Q; q++) { double x = L*q/Q, e = H0/std::pow(std::cosh(k*(x-X0)),2); PHIJUMP += c*e/(1+e)*L/Q; }
    }
    for (int i = 0; i < N; i++) s.label[i] = s.z[i].real();
    regrid(s);
    FILE* f = fopen(out, "wb");
    int hdr[2] = {N, 0}; fwrite(hdr, 4, 2, f);
    double t = 0, tout = 0; int frames = 0, step = 0;
    double E0 = 0, V0 = volume(s); double tv = -1; bool landed = false;
    while (t < 40 && !landed) {
        if (t >= tout - 1e-9 && step) regrid(s);
        CVec v1 = velocity(s.z, s.phi);
        // adaptive step from particle spacing
        double dt = DTMAX;
        for (int i = 0; i < N; i++) {
            cd dz = (i + 1 < N ? s.z[i+1] : s.z[0] + L) - s.z[i];
            cd dv = v1[(i+1)%N] - v1[i];
            dt = std::min(dt, CFL * std::abs(dz) / (std::abs(dv) + 0.25 * std::sqrt(std::abs(dz)) + 1e-9) );
        }
        dt = std::max(dt, 5e-4);
        if (step == 0) E0 = energy(s, v1);
        if (t >= tout - 1e-9) {
            std::vector<float> row; row.push_back((float)t);
            for (auto& p : s.z) { row.push_back(p.real()); row.push_back(p.imag()); }
            for (auto& p : v1) { row.push_back(p.real()); row.push_back(p.imag()); }
            for (double l : s.label) row.push_back(l);
            fwrite(row.data(), 4, row.size(), f); frames++; tout += 0.04;
        }
        dt = std::min(dt, tout - t + 1e-12);
        auto rate = [&](const State& q, const CVec& v) { Vec r(N);
            for (int i = 0; i < N; i++) r[i] = 0.5 * std::norm(v[i]) - q.z[i].imag(); return r; };
        auto add = [&](const State& q, const CVec& v, const Vec& r, double h) { State o = q;
            for (int i = 0; i < N; i++) { o.z[i] += h * v[i]; o.phi[i] += h * r[i]; } return o; };
        Vec r1 = rate(s, v1);
        State a = add(s, v1, r1, dt/2); CVec v2 = velocity(a.z, a.phi); Vec r2 = rate(a, v2);
        State b = add(s, v2, r2, dt/2); CVec v3 = velocity(b.z, b.phi); Vec r3 = rate(b, v3);
        State c = add(s, v3, r3, dt);   CVec v4 = velocity(c.z, c.phi); Vec r4 = rate(c, v4);
        for (int i = 0; i < N; i++) {
            s.z[i] += dt/6 * (v1[i] + 2.0*v2[i] + 2.0*v3[i] + v4[i]);
            s.phi[i] += dt/6 * (r1[i] + 2*r2[i] + 2*r3[i] + r4[i]);
        }
        t += dt; step++;
        if (step % 2 == 0) { filter(s.z, L, 0.5); filter(s.phi, PHIJUMP, 0.5); }
        // vertical front + landing detection
        double ymax = -9, xc = 0; bool vert = false, bad = false;
        for (int i = 0; i < N; i++) {
            if (!std::isfinite(s.z[i].real())) bad = true;
            if (s.z[i].imag() > ymax) { ymax = s.z[i].imag(); xc = s.z[i].real(); }
            if (i && s.z[i].real() < s.z[i-1].real() - 1e-6) vert = true;
        }
        if (vert && tv < 0) { tv = t; printf("front vertical at t=%.2f x=%.2f crest=%.3f\n", t, xc, ymax); }
        if (vert) for (int i = 0; i < N && !landed; i++) for (int k = i + 8; k < std::min(N, i + 300); k++) {
            // segment intersection
            if (i + 1 >= N || k + 1 >= N) break;
            cd p = s.z[i], r = s.z[i+1] - p, q = s.z[k], u = s.z[k+1] - q;
            double den = r.real()*u.imag() - r.imag()*u.real(); if (std::fabs(den) < 1e-14) continue;
            cd d = q - p; double aa = (d.real()*u.imag()-d.imag()*u.real())/den, bb = (d.real()*r.imag()-d.imag()*r.real())/den;
            if (aa >= 0 && aa <= 1 && bb >= 0 && bb <= 1) { landed = true; printf("lip lands at t=%.2f x=%.2f y=%.3f\n", t, p.real(), p.imag()); break; }
        }
        if (step % 200 == 0 || landed || bad) {
            CVec v = velocity(s.z, s.phi);
            double um = 0; for (auto& q : v) um = std::max(um, std::abs(q));
            printf("step %d t=%.2f crest x=%.2f y=%.3f umax=%.2f dE=%.2e dV=%.2e\n", step, t, xc, ymax, um, energy(s, v)/E0 - 1, volume(s) - V0);
            fflush(stdout);
        }
        if (bad || step > 6000) { printf("stopped (bad=%d)\n", bad); break; }
    }
    fseek(f, 4, SEEK_SET); fwrite(&frames, 4, 1, f); fclose(f);
    printf("%d frames, %d steps\n", frames, step);
}
