// What happens after the lip lands: impact, splash-up, tube collapse and the churning bore.
//
// Takes the water exactly as the potential-flow solver left it (shape and interior velocity)
// and carries on with a 2D free-surface Navier-Stokes solver (APIC particles, variational
// pressure solve against the bed, ghost-fluid free surface). Air is empty space: in a real
// peeling wave the tube is open at the end, so it can empty.
//
// Build: see bake.sh
// Usage: ./whitewater in.bin startFrame reefDepth slope cell rows out.bin [compareFrames [seed]]
// The splash is chaotic: another seed, compiler or machine gives another one, as good as the first.
// Units as core.hpp: offshore depth 1, g 1. Output rows are 0.04 apart, starting at landing.
#include "core.hpp"
#include <cstring>
#include <numeric>
struct V2 { float x, y; };
struct Part { V2 p, v; float cxx, cxy, cyx, cyy; float air; };

static double X0 = 13, X1 = 35, Y0 = -1.02, Y1 = 1.75, h;
static int nx, ny;
static std::vector<float> U, VV, wU, wV, mU, mV, phi, pres;
static std::vector<char> okU, okV;
inline int iu(int i, int j) { return j * (nx + 1) + i; }
inline int iv(int i, int j) { return j * nx + i; }
inline int ic(int i, int j) { return j * nx + i; }
double bedAt(double x) { return x < XTOE - 1 ? -1.0 : bed(x); }

template <class F> void around(float gx, float gy, int w, int hh, F f) {
    int i = (int)std::floor(gx), j = (int)std::floor(gy); float a = gx - i, b = gy - j;
    if (i < 0 || j < 0 || i + 1 >= w || j + 1 >= hh) return;
    f(i, j, (1-a)*(1-b), -a, -b); f(i+1, j, a*(1-b), 1-a, -b); f(i, j+1, (1-a)*b, -a, 1-b); f(i+1, j+1, a*b, 1-a, 1-b);
}
V2 sample(float x, float y) {
    float gx = (x - X0) / h, gy = (y - Y0) / h; V2 r{0, 0};
    around(gx, gy - .5f, nx + 1, ny, [&](int i, int j, float w, float, float) { r.x += w * U[iu(i, j)]; });
    around(gx - .5f, gy, nx, ny + 1, [&](int i, int j, float w, float, float) { r.y += w * VV[iv(i, j)]; });
    return r;
}

// Conjugate gradients with an incomplete Cholesky preconditioner on the fluid cells.
struct Solver {
    std::vector<int> id, cell; std::vector<double> D, R, T, pc, x, b, r, z, s, q;
    int solve(const std::vector<char>& fluid, const std::vector<int>& cnt, float dt) {
        id.assign(nx * ny, -1); cell.clear();
        for (int c = 0; c < nx * ny; c++) if (fluid[c]) { id[c] = cell.size(); cell.push_back(c); }
        int n = cell.size(); for (auto* v : {&D, &R, &T, &pc, &x, &b, &z, &s, &q}) v->assign(n, 0);
        double k = dt / (h * h);
        for (int a = 0; a < n; a++) {
            int c = cell[a], i = c % nx, j = c / nx;
            double wl = wU[iu(i, j)], wr = wU[iu(i+1, j)], wb = wV[iv(i, j)], wt = wV[iv(i, j+1)];
            b[a] = -(wr * U[iu(i+1, j)] - wl * U[iu(i, j)] + wt * VV[iv(i, j+1)] - wb * VV[iv(i, j)]) / h;
            // hold the density of the interior at its starting value, so the volume cannot drift
            if (i > 1 && j > 1 && i < nx-2 && j < ny-2) { int m = 0; bool deep = true; for (int q = -1; q <= 1; q++) for (int p = -1; p <= 1; p++) { m += cnt[ic(i+p, j+q)]; deep &= fluid[ic(i+p, j+q)] && Y0 + (j+q) * h > bedAt(X0 + (i+p+.5) * h); }
                if (deep) b[a] += std::clamp(m / 36.0 - 1, -.25, .4) * .04 / dt; }
            auto side = [&](int ci, int cj, double w, std::vector<double>* off) {
                if (ci < 0 || cj < 0 || ci >= nx || cj >= ny || w <= 0) return;
                int d = ic(ci, cj);
                if (id[d] >= 0) { D[a] += w * k; if (off) (*off)[a] = -w * k; }
                else { double th = phi[c] / (phi[c] - std::max(phi[d], 1e-4f)); D[a] += w * k / std::clamp(th, 0.08, 1.0); }
            };
            side(i-1, j, wl, nullptr); side(i+1, j, wr, &R); side(i, j-1, wb, nullptr); side(i, j+1, wt, &T);
            if (D[a] < 1e-9 * k) D[a] = k;
        }
        for (int a = 0; a < n; a++) {
            int c = cell[a], i = c % nx, j = c / nx; double e = D[a];
            int l = i ? id[c-1] : -1, d = j ? id[c-nx] : -1;
            if (l >= 0) e -= std::pow(R[l] * pc[l], 2) + .97 * R[l] * T[l] * pc[l] * pc[l];
            if (d >= 0) e -= std::pow(T[d] * pc[d], 2) + .97 * T[d] * R[d] * pc[d] * pc[d];
            if (e < .25 * D[a]) e = D[a];
            pc[a] = 1 / std::sqrt(e);
        }
        auto prec = [&](const std::vector<double>& r, std::vector<double>& z) {
            for (int a = 0; a < n; a++) { int c = cell[a]; double t = r[a]; int l = c % nx ? id[c-1] : -1, d = c >= nx ? id[c-nx] : -1;
                if (l >= 0) t -= R[l] * pc[l] * z[l]; if (d >= 0) t -= T[d] * pc[d] * z[d]; z[a] = t * pc[a]; }
            for (int a = n - 1; a >= 0; a--) { int c = cell[a]; double t = z[a]; int rr = c % nx < nx-1 ? id[c+1] : -1, u = c + nx < nx*ny ? id[c+nx] : -1;
                if (rr >= 0) t -= R[a] * pc[a] * z[rr]; if (u >= 0) t -= T[a] * pc[a] * z[u]; z[a] = t * pc[a]; }
        };
        r = b; prec(r, z); s = z;
        double sig = std::inner_product(r.begin(), r.end(), z.begin(), 0.0), top = 0; for (double v : b) top = std::max(top, std::fabs(v));
        int it = 0;
        for (; it < 400 && top > 0; it++) {
            for (int a = 0; a < n; a++) { int c = cell[a]; double t = D[a] * s[a]; int i = c % nx;
                if (i < nx-1 && id[c+1] >= 0) t += R[a] * s[id[c+1]]; if (c + nx < nx*ny && id[c+nx] >= 0) t += T[a] * s[id[c+nx]];
                if (i && id[c-1] >= 0) t += R[id[c-1]] * s[id[c-1]]; if (c >= nx && id[c-nx] >= 0) t += T[id[c-nx]] * s[id[c-nx]]; q[a] = t; }
            double al = sig / std::inner_product(s.begin(), s.end(), q.begin(), 1e-300), m = 0;
            for (int a = 0; a < n; a++) { x[a] += al * s[a]; r[a] -= al * q[a]; m = std::max(m, std::fabs(r[a])); }
            if (m < 1e-4 * top) break;
            prec(r, z); double sn = std::inner_product(r.begin(), r.end(), z.begin(), 0.0), be = sn / sig; sig = sn;
            for (int a = 0; a < n; a++) s[a] = z[a] + be * s[a];
        }
        pres.assign(nx * ny, 0); for (int a = 0; a < n; a++) pres[cell[a]] = x[a];
        return it;
    }
};

void extrapolate(std::vector<float>& f, std::vector<char>& ok, int w, int hh) {
    for (int pass = 0; pass < 5; pass++) { auto was = ok;
        for (int j = 1; j < hh-1; j++) for (int i = 1; i < w-1; i++) { int k = j*w+i; if (was[k]) continue; float s = 0; int n = 0;
            for (int d : {k-1, k+1, k-w, k+w}) if (was[d]) { s += f[d]; n++; } if (n) { f[k] = s/n; ok[k] = 1; } } }
}

int main(int argc, char** argv) {
    int start = atoi(argv[2]); HR = atof(argv[3]); SLOPE = atof(argv[4]); h = atof(argv[5]); int rows = atoi(argv[6]);
    int compare = argc > 8 ? atoi(argv[8]) : 0, seed = argc > 9 ? atoi(argv[9]) : 1;
    // --- the wave as the potential-flow solver left it ---
    FILE* f = fopen(argv[1], "rb"); int hd[2]; fread(hd, 4, 2, f); int R = 1 + 5 * N;
    std::vector<std::vector<float>> fr(hd[1], std::vector<float>(R)); for (auto& r : fr) fread(r.data(), 4, R, f); fclose(f);
    zb.resize(M); for (int i = 0; i < M; i++) { double x = L * i / M; zb[i] = cd(x, bed(x)); } zb_a = deriv(zb, L);
    CVec z(N), v(N); for (int i = 0; i < N; i++) { z[i] = cd(fr[start][1+2*i], fr[start][2+2*i]); v[i] = cd(fr[start][1+2*N+2*i], fr[start][2+2*N+2*i]); }
    CVec za = deriv(z, L); Vec ph(N, 0.0); PHIJUMP = 0;
    { double a = 0; for (int i = 0; i < N; i++) { ph[i] = a; a += .5 * (std::real(std::conj(v[i]) * za[i]) + std::real(std::conj(v[(i+1)%N]) * za[(i+1)%N])); } PHIJUMP = a; }
    CVec vc = velocity(z, ph); double err = 0; for (int i = 0; i < N; i++) err = std::max(err, std::abs(vc[i] - v[i]));
    printf("reconstructed surface velocity to within %.3f\n", err);

    nx = std::lround((X1 - X0) / h); ny = std::lround((Y1 - Y0) / h);
    U.assign((nx+1)*ny, 0); VV.assign(nx*(ny+1), 0); mU = U; mV = VV; wU = U; wV = VV;
    // share of each cell face that is open water rather than reef
    auto open = [&](double xa, double ya, double xb, double yb) { double a = ya - bedAt(xa), b = yb - bedAt(xb);
        if (a >= 0 && b >= 0) return 1.0; if (a <= 0 && b <= 0) return 0.0; return std::max(a, b) / std::fabs(a - b); };
    for (int j = 0; j < ny; j++) for (int i = 0; i <= nx; i++) wU[iu(i,j)] = i == 0 || i == nx ? 0 : open(X0+i*h, Y0+j*h, X0+i*h, Y0+(j+1)*h);
    for (int j = 0; j <= ny; j++) for (int i = 0; i < nx; i++) wV[iv(i,j)] = j == 0 || j == ny ? 0 : open(X0+i*h, Y0+j*h, X0+(i+1)*h, Y0+j*h);

    // inside test and velocity from the vortex sheets
    auto inside = [&](double x, double y) { bool in = false; for (int i = 0; i + 1 < N; i++) { double xa = z[i].real(), ya = z[i].imag(), xb = z[i+1].real(), yb = z[i+1].imag();
        if ((xa > x) != (xb > x) && y < ya + (yb - ya) * (x - xa) / (xb - xa)) in = !in; } return in && y > bedAt(x); };
    auto flow = [&](double x, double y) { cd p(x, y), w = 0; double best = 1e9; cd near = 0; double gap = 1;
        for (int i = 0; i + 1 < N; i++) { cd e = z[i+1] - z[i]; double t = std::clamp(std::real((p - z[i]) * std::conj(e)) / std::norm(e), 0.0, 1.0); double d = std::abs(p - z[i] - t * e);
            if (d < best) { best = d; near = v[i] + t * (v[i+1] - v[i]); gap = std::abs(e); } }
        for (size_t k = 0; k < G_Z.size(); k++) w += G_g[k] / (cd(0, 2) * L) / std::tan(M_PI * (p - G_Z[k]) / L);
        double yb = y - bedAt(x); if (yb < .16) { cd q(x, bedAt(x) + .16); w = 0; for (size_t k = 0; k < G_Z.size(); k++) w += G_g[k] / (cd(0, 2) * L) / std::tan(M_PI * (q - G_Z[k]) / L); }
        double m = std::clamp(best / gap - .5, 0.0, 1.0); return near * (1 - m) + std::conj(w) * m; };
    std::vector<Part> P; srand(seed); auto rnd = [] { return rand() / (float)RAND_MAX - .5f; };
    for (int j = 0; j < ny; j++) for (int i = 0; i < nx; i++) for (int s = 0; s < 4; s++) {
        double x = X0 + (i + .25 + .5 * (s & 1) + .3 * rnd()) * h, y = Y0 + (j + .25 + .5 * (s >> 1) + .3 * rnd()) * h;
        if (y < 1.0 && inside(x, y)) P.push_back({{(float)x, (float)y}, {0, 0}, 0, 0, 0, 0, 0});
    }
    Part* pp = P.data(); size_t pn = P.size(); auto* fl = &flow;
    each(P.size() / 256 + 1, [&](size_t b) {
        for (size_t k = b * 256; k < std::min(pn, (b + 1) * 256); k++) { cd w = (*fl)(pp[k].p.x, pp[k].p.y); pp[k].v = {(float)w.real(), (float)w.imag()}; } });
    size_t np = P.size(); printf("%zu particles, grid %dx%d\n", np, nx, ny); fflush(stdout);

    // --- run ---
    Solver so; std::vector<char> fluid(nx*ny); std::vector<int> cnt(nx*ny);
    std::vector<float> track; std::vector<float> spray(np, 0);   // positions and visibility per row
    FILE* o = fopen(argv[7], "wb"); const int EX = 1100; const float ex = .02f; int head[6] = {rows, EX, 128, 0, 0, 0}; fwrite(head, 4, 6, o);
    double t = 0, tnext = 0; int row = -1, step = 0; bool landed = false; double E0 = 0;
    std::vector<float> top(EX), topu(EX), topv(EX), topf(EX);
    while (row < rows && step < 40000) {
        // surface distance and fluid cells
        phi.assign(nx*ny, 3*h); std::fill(cnt.begin(), cnt.end(), 0);
        for (auto& p : P) { int ci = (p.p.x - X0)/h, cj = (p.p.y - Y0)/h; if (ci < 1 || cj < 1 || ci >= nx-1 || cj >= ny-1) continue; cnt[ic(ci,cj)]++;
            for (int b = -1; b <= 1; b++) for (int a = -1; a <= 1; a++) { float dx = X0+(ci+a+.5)*h-p.p.x, dy = Y0+(cj+b+.5)*h-p.p.y; float& q = phi[ic(ci+a,cj+b)]; q = std::min(q, std::sqrt(dx*dx+dy*dy) - .72f*(float)h); } }
        for (int c = 0; c < nx*ny; c++) fluid[c] = phi[c] < 0 && Y0 + (c / nx + 1) * h > bedAt(X0 + (c % nx + .5) * h);

        // --- output on the 0.04 beat ---
        if (t >= tnext - 1e-9) {
            // flood the outside air from the top; what air is left is trapped: the tube
            std::vector<char> out(nx*ny, 0); std::vector<int> st; for (int i = 0; i < nx; i++) { st.push_back(ic(i, ny-1)); out[ic(i, ny-1)] = 1; }
            auto wet = [&](int c) { return phi[c] < .35 * h || Y0 + (c / nx + .5) * h < bedAt(X0 + (c % nx + .5) * h); };
            while (!st.empty()) { int c = st.back(); st.pop_back(); int i = c % nx, j = c / nx;
                auto go = [&](int a, int b) { if (a < 0 || b < 0 || a >= nx || b >= ny) return; int d = ic(a, b); if (!out[d] && !wet(d)) { out[d] = 1; st.push_back(d); } };
                go(i-1,j); go(i+1,j); go(i,j-1); go(i,j+1); }
            std::vector<char> seen(nx*ny, 0); std::vector<int> hole; static double hx = 0, hy = 0; static bool gone = false; double bestScore = 0;
            for (int c = 0; c < nx*ny; c++) if (!out[c] && !wet(c) && !seen[c]) { std::vector<int> g{c}; seen[c] = 1; for (size_t k = 0; k < g.size(); k++) { int d = g[k];
                for (int e : {d-1, d+1, d-nx, d+nx}) if (e >= 0 && e < nx*ny && !out[e] && !wet(e) && !seen[e]) { seen[e] = 1; g.push_back(e); } } 
                if (g.size() * h * h < .003) continue;
                double gx = 0, gy = 0; for (int e : g) { gx += X0 + (e % nx + .5) * h; gy += Y0 + (e / nx + .5) * h; } gx /= g.size(); gy /= g.size();
                double near = landed ? std::hypot(gx - hx, gy - hy) : 0, score = near < .16 ? g.size() * (1 - near / .2) : 0;
                if (score > bestScore) { bestScore = score; hole = g; } }
            if (landed && hole.empty()) gone = true; if (gone) hole.clear();
            if (!hole.empty()) { hx = hy = 0; for (int e : hole) { hx += X0 + (e % nx + .5) * h; hy += Y0 + (e / nx + .5) * h; } hx /= hole.size(); hy /= hole.size(); }
            double area = hole.size() * h * h;
            if (compare && !landed) { // lip tip against the potential-flow solver
                int k = start + (int)std::lround(t / .04);
                if (k < (int)fr.size() && k <= start + compare) { auto& q = fr[k]; int cr = 0; for (int i = 0; i < N; i++) if (q[2+2*i] > q[2+2*cr]) cr = i; int tp = cr; while (tp+1 < N && q[1+2*(tp+1)] >= q[1+2*tp]) tp++;
                    // the same lip in the particles: furthest forward water above half its height
                    float ty = q[2+2*tp], fx = -9, hi = -9; for (auto& p : P) { if (std::fabs(p.p.y - ty) < .03f) fx = std::max(fx, p.p.x); if (p.p.x < q[1+2*tp] + .1f) hi = std::max(hi, p.p.y); }
                    printf("  t+%.2f lip x %.3f vs %.3f, crest %.3f vs %.3f\n", t, fx, q[1+2*tp], hi, q[2+2*cr]); } }
            if (!landed && area > .012) { landed = true; row = 0; printf("landed %.2f after hand-over, tube area %.3f\n", t, area); }
            if (landed && row < rows) {
                // topmost water in each column, with its velocity and share of aerated water
                std::fill(top.begin(), top.end(), -9.f); std::vector<float> sm(EX, 0), su(EX, 0), sv(EX, 0), sf(EX, 0);
                for (int k = 0; k < EX; k++) { int i = (k * ex) / h; i = std::min(i, nx-1); for (int j = ny-2; j > 0; j--) { int c = ic(i,j);
                    // solid water, not flying drops: several filled cells in a row
                    if (phi[c] < 0 && phi[c-nx] < 0 && (j < 3 || phi[c-2*nx] < 0) && cnt[c-nx] >= 2) { float a = phi[c+nx], b = phi[c]; top[k] = Y0 + (j + .5 + b / (b - std::max(a, 1e-3f))) * h; break; } } }
                for (auto& p : P) { int k = (p.p.x - X0) / ex; if (k < 0 || k >= EX) continue; float d = top[k] - p.p.y; if (d > -.02f && d < .07f) { sm[k]++; su[k] += p.v.x; sv[k] += p.v.y; sf[k] += p.air; } }
                for (int k = 0; k < EX; k++) { float m = 0, a = 0, b = 0, c = 0; for (int d = -2; d <= 2; d++) if (k+d >= 0 && k+d < EX) { m += sm[k+d]; a += su[k+d]; b += sv[k+d]; c += sf[k+d]; } m = std::max(m, 1.f); topu[k] = a/m; topv[k] = b/m; topf[k] = c/m; }
                // outline of the tube, starting where the lip meets the water and going up the lip
                std::vector<float> loop(512, 0); float harea = area > .004 ? area : 0;
                if (harea > 0) { double cx = 0, cy = 0; for (int c : hole) { cx += X0+(c%nx+.5)*h; cy += Y0+(c/nx+.5)*h; } cx /= hole.size(); cy /= hole.size();
                    // distance to the edge in each direction from the middle (the tube is close to star-shaped)
                    std::vector<char> in(nx*ny, 0); for (int c : hole) in[c] = 1; std::vector<float> rad(360);
                    for (int a = 0; a < 360; a++) { double A = a * M_PI / 180, r = 0, last = 0; while (r < 1.2) { int i = (cx + r*std::cos(A) - X0)/h, j = (cy + r*std::sin(A) - Y0)/h; if (i < 0 || j < 0 || i >= nx || j >= ny) break; if (in[ic(i,j)]) last = r; r += .5*h; } rad[a] = last + .5*h; }
                    std::vector<float> rs(360); for (int a = 0; a < 360; a++) { float s = 0; for (int d = -4; d <= 4; d++) s += rad[(a+d+360)%360]; rs[a] = s/9; }
                    int a0 = 0; double far = -9; for (int a = 270; a < 390; a++) { double A = a*M_PI/180, d = rs[a%360]*(std::cos(A) - .5*std::sin(A)); if (d > far) { far = d; a0 = a%360; } }
                    for (int k = 0; k < 128; k++) { int a = (a0 + k * 360 / 127) % 360; double A = a*M_PI/180; loop[2*k] = cx + rs[a]*std::cos(A); loop[2*k+1] = cy + rs[a]*std::sin(A); }
                    std::vector<float> m(128, 0); for (auto& p : P) if (std::hypot(p.p.x - cx, p.p.y - cy) < 1) { double A = std::atan2(p.p.y - cy, p.p.x - cx) * 180 / M_PI; int a = ((int)A + 720) % 360; float d = std::hypot(p.p.x - cx, p.p.y - cy) - rs[a]; if (d < 3*h) { int k = ((a - a0 + 360) % 360) * 127 / 360; m[k]++; loop[256+2*k] += p.v.x; loop[257+2*k] += p.v.y; } }
                    for (int k = 0; k < 128; k++) if (m[k] > 0) { loop[256+2*k] /= m[k]; loop[257+2*k] /= m[k]; } }
                fwrite(&harea, 4, 1, o); fwrite(loop.data(), 4, 512, o); fwrite(top.data(), 4, EX, o); fwrite(topu.data(), 4, EX, o); fwrite(topv.data(), 4, EX, o); fwrite(topf.data(), 4, EX, o);
                // how much of each particle is spray right now: clear of the closed-up foam surface.
                // None of it within a cell of that surface: particles lie that far above it all over the
                // box, and would be drawn as droplets on calm water.
                std::vector<float> shut(EX), wide(EX); for (int k = 0; k < EX; k++) { float m = -9; for (int d = -7; d <= 7; d++) m = std::max(m, top[std::clamp(k+d, 0, EX-1)]); wide[k] = m; }
                for (int k = 0; k < EX; k++) { float m = 9; for (int d = -7; d <= 7; d++) m = std::min(m, wide[std::clamp(k+d, 0, EX-1)]); shut[k] = m; }
                for (size_t k = 0; k < np; k++) { auto& p = P[k]; int e = (p.p.x - X0)/ex, i = (p.p.x - X0)/h, j = (p.p.y - Y0)/h; float vis = 0;
                    if (e >= 0 && e < EX && i > 1 && j > 1 && i < nx-2 && j < ny-2) { int c = 0; for (int b = -1; b <= 1; b++) for (int a = -1; a <= 1; a++) c += cnt[ic(i+a, j+b)];
                        float above = p.p.y - shut[e]; vis = std::clamp((above - (float)h) / .03f, 0.f, 1.f) * std::clamp((30.f - c) / 14.f, .25f, 1.f); }
                    track.push_back(p.p.x); track.push_back(p.p.y); track.push_back(vis); }
                row++;
            }
            if (row % 20 == 0 || !landed) { double E = 0, vm = 0, vol = 0; for (auto& p : P) { double s = p.v.x*p.v.x + p.v.y*p.v.y; E += .5*s + p.p.y; vm = std::max(vm, s); } for (char c : fluid) vol += c; if (!E0) E0 = E;
                double foam = 0; for (auto& p : P) foam += p.air; if (landed) printf("row %3d t=%.2f umax %.2f energy %+.4f volume %.3f tube %.3f aerated %.1f%%\n", row, t, std::sqrt(vm), (E-E0)/np, vol*h*h, area, 100*foam/np); fflush(stdout); }
            tnext += .04; if (row >= rows) break;
        }

        float um = .3f; for (auto& p : P) um = std::max(um, std::max(std::fabs(p.v.x), std::fabs(p.v.y)));
        float dt = std::min({.012, 1.4 * h / um, tnext - t + 1e-7}); dt = std::max(dt, 2e-4f);
        // particles to grid
        std::fill(U.begin(), U.end(), 0.f); std::fill(VV.begin(), VV.end(), 0.f); std::fill(mU.begin(), mU.end(), 0.f); std::fill(mV.begin(), mV.end(), 0.f);
        for (auto& p : P) { float gx = (p.p.x - X0)/h, gy = (p.p.y - Y0)/h;
            around(gx, gy-.5f, nx+1, ny, [&](int i, int j, float w, float dx, float dy) { int k = iu(i,j); mU[k] += w; U[k] += w * (p.v.x + (p.cxx*dx + p.cxy*dy)*h); });
            around(gx-.5f, gy, nx, ny+1, [&](int i, int j, float w, float dx, float dy) { int k = iv(i,j); mV[k] += w; VV[k] += w * (p.v.y + (p.cyx*dx + p.cyy*dy)*h); }); }
        okU.assign(U.size(), 0); okV.assign(VV.size(), 0);
        for (size_t k = 0; k < U.size(); k++) if (mU[k] > 1e-6f) { U[k] /= mU[k]; okU[k] = 1; }
        for (size_t k = 0; k < VV.size(); k++) if (mV[k] > 1e-6f) { VV[k] = VV[k]/mV[k] - dt; okV[k] = 1; }
        extrapolate(U, okU, nx+1, ny); extrapolate(VV, okV, nx, ny+1);
        so.solve(fluid, cnt, dt);
        okU.assign(U.size(), 0); okV.assign(VV.size(), 0);
        auto grad = [&](int a, int b) { float pa = pres[a], pb = pres[b]; if (fluid[a] && fluid[b]) return (pb - pa); 
            float in = fluid[a] ? phi[a] : phi[b], ou = std::max(fluid[a] ? phi[b] : phi[a], 1e-4f); float th = std::clamp(in/(in-ou), .08f, 1.f); return (pb - pa)/th; };
        for (int j = 0; j < ny; j++) for (int i = 1; i < nx; i++) { int k = iu(i,j), a = ic(i-1,j), b = ic(i,j); if (wU[k] > 0 && (fluid[a] || fluid[b])) { U[k] -= dt/h * grad(a,b); okU[k] = 1; } }
        for (int j = 1; j < ny; j++) for (int i = 0; i < nx; i++) { int k = iv(i,j), a = ic(i,j-1), b = ic(i,j); if (wV[k] > 0 && (fluid[a] || fluid[b])) { VV[k] -= dt/h * grad(a,b); okV[k] = 1; } }
        extrapolate(U, okU, nx+1, ny); extrapolate(VV, okV, nx, ny+1);
        // grid to particles, and move
        for (auto& p : P) { float gx = (p.p.x - X0)/h, gy = (p.p.y - Y0)/h; int ci = gx, cj = gy; int c = std::clamp(ci,0,nx-1) + std::clamp(cj,0,ny-1)*nx;
            int crowd = 0; if (ci > 0 && cj > 0 && ci < nx-1 && cj < ny-1) for (int b = -1; b <= 1; b++) for (int a = -1; a <= 1; a++) crowd += cnt[ic(ci+a,cj+b)];
            if (crowd > 5) { V2 v{0,0}; float a=0,b=0,cc=0,d=0;
                around(gx, gy-.5f, nx+1, ny, [&](int i, int j, float w, float dx, float dy) { float q = U[iu(i,j)]; v.x += w*q; a += q*(dx > 0 ? 1 : -1)*w/std::max(1-std::fabs(dx),1e-3f)*(1-std::fabs(dx) > 1e-3f)*(1); b += q*(dy > 0 ? 1 : -1)*w/std::max(1-std::fabs(dy),1e-3f)*(1-std::fabs(dy) > 1e-3f); });
                around(gx-.5f, gy, nx, ny+1, [&](int i, int j, float w, float dx, float dy) { float q = VV[iv(i,j)]; v.y += w*q; cc += q*(dx > 0 ? 1 : -1)*w/std::max(1-std::fabs(dx),1e-3f)*(1-std::fabs(dx) > 1e-3f); d += q*(dy > 0 ? 1 : -1)*w/std::max(1-std::fabs(dy),1e-3f)*(1-std::fabs(dy) > 1e-3f); });
                p.v = v; float lim = 40; p.cxx = std::clamp(a/(float)h,-lim,lim); p.cxy = std::clamp(b/(float)h,-lim,lim); p.cyx = std::clamp(cc/(float)h,-lim,lim); p.cyy = std::clamp(d/(float)h,-lim,lim);
            } else { p.v.y -= dt; p.cxx = p.cxy = p.cyx = p.cyy = 0; } // a lone drop just falls
            // water picks up air where it breaks apart or lands hard, and loses it as bubbles rise out
            float shear = std::fabs(p.cxy - p.cyx) + std::fabs(p.cxx) ; float apart = crowd < 9 ? 1.f : 0.f; float near = phi[c] > -1.0f*h ? 1.f : .25f;
            if (landed || t > 0) { float gain = apart * 5.f + near * std::max(shear - 9.f, 0.f) * .35f; p.air += dt * (gain * (1 - p.air) - p.air * (.10f + .25f * near)); }
            V2 m = crowd > 5 ? sample(p.p.x + .5f*dt*p.v.x, p.p.y + .5f*dt*p.v.y) : p.v;
            p.p.x += dt*m.x; p.p.y += dt*m.y;
            p.p.x = std::clamp(p.p.x, (float)(X0+1.01*h), (float)(X1-1.01*h)); p.p.y = std::min(p.p.y, (float)(Y1-2*h));
            float lo = bedAt(p.p.x) + .15*h; if (p.p.y < lo) { p.p.y = lo; p.v.y = std::max(p.v.y, 0.f); } }
        // gentle spreading keeps particles from clumping (and the volume from drifting)
        if (step % 2 == 0) { static std::vector<int> first, next; first.assign(nx*ny, -1); next.assign(np, -1); for (size_t k = 0; k < np; k++) { int c = ic((P[k].p.x-X0)/h, (P[k].p.y-Y0)/h); next[k] = first[c]; first[c] = k; }
            float rr = .42f*h; for (int c = nx+1; c < nx*(ny-1)-1; c++) for (int a = first[c]; a >= 0; a = next[a]) for (int d : {c, c+1, c+nx, c+nx+1, c+nx-1}) for (int b = d == c ? next[a] : first[d]; b >= 0; b = next[b]) {
                float dx = P[a].p.x-P[b].p.x, dy = P[a].p.y-P[b].p.y, q = dx*dx+dy*dy; if (q < rr*rr && q > 1e-14f) { q = std::sqrt(q); float s = .12f*(rr-q)/q; P[a].p.x += dx*s; P[a].p.y += dy*s; P[b].p.x -= dx*s; P[b].p.y -= dy*s; } } }
        t += dt; step++;
    }
    // for each short stretch of time keep the particles that are most in the air
    const int K = 1536, SEG = 15; int segs = (row - 1) / SEG; std::vector<int> pick(np); std::vector<float> out(K*3);
    for (int g = 0; g < segs; g++) {
        double seen = 0; for (size_t k = 0; k < np; k++) { float v = 0; for (int q = 0; q <= SEG; q++) v += track[3*((g*SEG+q)*np + k) + 2]; spray[k] = v * (.6f + .4f * (rand() / (float)RAND_MAX)); }
        std::iota(pick.begin(), pick.end(), 0); std::nth_element(pick.begin(), pick.begin()+K, pick.end(), [&](int a, int b) { return spray[a] > spray[b]; });
        for (int q = 0; q <= SEG; q++) { for (int k = 0; k < K; k++) { std::memcpy(&out[3*k], &track[3*((g*SEG+q)*np + pick[k])], 12); seen += out[3*k+2]; } fwrite(out.data(), 4, out.size(), o); }
        printf("spray %.2f: %.0f%% of kept droplets airborne\n", g*SEG*.04, 100*seen/K/(SEG+1)); }
    head[0] = row; head[3] = K; head[4] = segs; head[5] = SEG; fseek(o, 0, SEEK_SET); fwrite(head, 4, 6, o); fclose(o);
    printf("%d rows, %d steps\n", row, step);
}
