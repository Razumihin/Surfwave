// The far land seen from the reef: a stand-in for Oahu's North Shore, with the Koolau range on
// the left, the plateau ahead and the Waianae range running out to Kaena Point on the right.
// The mountains are uplifted and cut by rivers (stream-power erosion, solved implicitly), then
// painted once into a picture of the horizon with its own light, shadows, forest and haze.
//   clang++ panorama.cpp -O3 -ffast-math -std=c++17 -lz -o panorama && ./panorama ../app/game/assets/horizon.png
// `./panorama ../app/game/assets/horizon_samoa.png samoa` paints the east end of Tutuila instead: a steep
// green ridge running away inland to Rainmaker Mountain, and the islet of Aunuu across a strait on the left.
// `... horizon_thorlakshofn.png thorlakshofn`: inland is west-north-west; past the harbour the bay swings round to
// the table mountain Ingolfsfjall, Hekla and the ice cap of Eyjafjallajokull, with the Westman Islands out at sea.
// `... horizon_grindavik.png grindavik`: Mount Thorbjorn close behind the town, Fagradalsfjall and Keilir to the right.
// Icelandic mountains stand in roughly their true directions, but nearer and somewhat taller than life.
// Axes as in the game: x inland, z to the right when facing the land, y up, metres.
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <functional>
#include <numeric>
#include <string>
#include <thread>
#include <vector>
#include <zlib.h>
using std::vector;
struct V { double x, y, z; };
static V operator+(V a, V b) { return {a.x+b.x, a.y+b.y, a.z+b.z}; }
static V operator*(V a, double s) { return {a.x*s, a.y*s, a.z*s}; }
static V mul(V a, V b) { return {a.x*b.x, a.y*b.y, a.z*b.z}; }
static double dot(V a, V b) { return a.x*b.x + a.y*b.y + a.z*b.z; }
static V norm(V a) { return a * (1 / std::sqrt(dot(a, a))); }
static V mix(V a, V b, double t) { return a*(1-t) + b*t; }
static double ss(double a, double b, double x) { double t = std::clamp((x-a)/(b-a), 0., 1.); return t*t*(3-2*t); }

static double hash(int x, int y, int z) { uint32_t h = x*0x9E3779B1u ^ y*0x85EBCA77u ^ z*0xC2B2AE3Du; h = (h^h>>15)*0x2C1B3C6Du; h = (h^h>>12)*0x297A2D39u; return (h^h>>15) / 4294967296.; }
static double noise(double x, double y, double z) { // value noise, 0..1
    int i = std::floor(x), j = std::floor(y), k = std::floor(z); double u = x-i, v = y-j, w = z-k; u = u*u*(3-2*u); v = v*v*(3-2*v); w = w*w*(3-2*w);
    auto l = [&](int c) { double a = hash(i,j,c), b = hash(i+1,j,c), d = hash(i,j+1,c), e = hash(i+1,j+1,c); return (a+(b-a)*u)*(1-v) + (d+(e-d)*u)*v; };
    return l(k)*(1-w) + l(k+1)*w; }
static double fbm(double x, double y, double z, int o) { double s = 0, a = .5, n = 0; for (int i = 0; i < o; i++) { s += a*noise(x, y, z); n += a; a *= .5; x = x*2.03+17; y = y*2.03+5; z = z*2.03+9; } return s/n; }
template <class F> static void each(int n, F f) { int T = std::max(1u, std::thread::hardware_concurrency()); vector<std::thread> t; for (int k = 0; k < T; k++) t.emplace_back([=] { for (int i = k; i < n; i += T) f(i); }); for (auto& q : t) q.join(); }

static double grad(double x, double y, double z) { // gradient noise, about -0.6..0.6: no blocky lattice, for clouds
    int i = std::floor(x), j = std::floor(y), k = std::floor(z); double u = x-i, v = y-j, w = z-k, s = 0; auto q = [](double t) { return t*t*t*(t*(t*6-15)+10); };
    for (int c = 0; c < 8; c++) { int a = c&1, b = c>>1&1, d = c>>2; double A = hash(i+a, j+b, k+d)*2*M_PI, h = hash(i+a+77, j+b, k+d)*2-1, m = std::sqrt(1-h*h);
        s += (a ? q(u) : 1-q(u))*(b ? q(v) : 1-q(v))*(d ? q(w) : 1-q(w))*(std::cos(A)*m*(u-a) + h*(v-b) + std::sin(A)*m*(w-d)); } return s; }
static double puff(double x, double y, double z, int o) { double s = 0, a = 1; for (int i = 0; i < o; i++) { s += a*grad(x, y, z); a *= .52; x = x*2.03+17; y = y*2.03+5; z = z*2.03+9; } return s; }

// --- the land ---
static double X0 = -7000; static const double Z0 = -17000, CELL = 28; static const int NX = 1040, NZ = 1360;
static vector<float> H(NX*NZ), LIGHT(NX*NZ), OPEN(NX*NZ), OPENED(NX*NZ); // height, sun, open sky, height smoothed over valleys
static bool SAMOA = false, ICELAND = false, THORLI = false;
static double table(const double (*k)[2], int n, double z) { int i = 0; while (i < n-2 && z > k[i+1][0]) i++; double t = std::clamp((z-k[i][0])/(k[i+1][0]-k[i][0]), 0., 1.); return k[i][1] + (k[i+1][1]-k[i][1])*t; }
static double coast(double z) { // x of the shoreline
    if (ICELAND) {
        static const double t[][2] = {{-17000,36000},{-3000,6200},{-700,820},{-200,250},{100,250},{400,600},{1000,900},{1800,1450},{2600,1000},{3000,-3000},{3250,-9000},{3400,-14500}};
        static const double g[][2] = {{-17000,9500},{-1500,2030},{-1000,1130},{-600,370},{0,300},{200,560},{500,1280},{1500,1400},{2600,1690},{6000,1100},{21000,-2200}};
        return (THORLI ? table(t, 12, z) : table(g, 11, z)) + 120*(fbm(z/900, 3, 1, 4)-.5)*ss(600, 2500, std::fabs(z)); }
    if (SAMOA) { auto off = [](double d) { return d > 0 ? 1.6*(std::hypot(d, 300)-300) : 0.; }; return 470 + 880*ss(230, 620, z) + off(-1400-z) + off(z-2300) + 60*(fbm(z/700, 3, 1, 4)-.5); } // as Place in app/game/src/place.rs
    static const double k[][2] = {{-17000,5200},{-12000,1900},{-6000,900},{-1000,520},{250,520},{650,1380},{2500,1500},{6000,2700},{9000,2500},{12000,900},{15000,-1200},{17500,-3600},{19000,-3900},{19800,3000},{21500,9000}};
    int i = 0, n = sizeof k / sizeof *k; while (i < n-2 && z > k[i+1][0]) i++;
    double t = std::clamp((z-k[i][0])/(k[i+1][0]-k[i][0]), 0., 1.); return k[i][1] + (k[i+1][1]-k[i][1])*t + 220*(fbm(z/900, 3, 1, 4)-.5); }
static double ridge(double x, double z, const double (*k)[3], int n, double wide) { // tent along a crest line with heights
    double best = 0; for (int i = 0; i+1 < n; i++) { double dx = k[i+1][0]-k[i][0], dz = k[i+1][1]-k[i][1], t = std::clamp(((x-k[i][0])*dx+(z-k[i][1])*dz)/(dx*dx+dz*dz), 0., 1.);
        double d = std::hypot(x-k[i][0]-t*dx, z-k[i][1]-t*dz); best = std::max(best, (k[i][2]+(k[i+1][2]-k[i][2])*t) * std::pow(std::max(0., 1-d/wide), 1.3)); } return best; }
static double isles(double x, double z) { // the Westman Islands: metres inside the nearest cliff
    static const double k[][3] = {{-12200,-4700,760},{-12800,-3900,420},{-12500,-5600,260},{-11200,-5100,200}}; double in = -1e9; if (!THORLI) return in; for (auto& i : k) in = std::max(in, i[2]*(1+.5*(fbm(x/400, z/400, 6, 3)-.5)) - std::hypot(x-i[0], z-i[1])); return in; }
static double inland(double x, double z) { return ICELAND ? std::max(x-coast(z), isles(x, z)) : SAMOA ? std::max(x-coast(z), 620+260*(fbm(x/500, z/500, 6, 3)-.5) - std::hypot(x-420, z+2950)) : x-coast(z); } // metres from the shore, islet included
static double aim(double x, double z) { // height the uplift strives for
    static const double koolau[][3] = {{4200,-13500,250},{5200,-9000,560},{6600,-5000,730},{8600,-500,860},{11500,4500,950},{15500,9000,900}};
    static const double waianae[][3] = {{-3300,17600,120},{-800,17000,480},{2500,16300,880},{5200,15400,1240},{8500,16000,900},{13000,17500,800}};
    double in = inland(x, z); if (in <= 0) return 0;
    if (ICELAND) {
        double i = isles(x, z); if (i > 0) return (70 + 170*fbm(x/420, z/420, 9, 3)) * ss(0, 90, i);
        double rough = fbm(x/900, z/900, 12, 5), plain = 6 + 34*ss(500, 9000, in), high = 0;
        auto dome = [&](double A, double d, double h, double wide, double power) { A *= M_PI/180; high = std::max(high, h*std::pow(std::max(0., 1-std::hypot(x-d*std::cos(A), z-d*std::sin(A))/wide), power)*(.75+.5*rough)); };
        auto mesa = [&](double A, double d, double h, double wide) { A *= M_PI/180; high = std::max(high, h*ss(wide*1.35, wide*.7, std::hypot(x-d*std::cos(A), z-d*std::sin(A)) + wide*.7*(rough-.5))); };
        if (THORLI) {
            static const double west[][3] = {{9000,-7500,330},{10500,-2500,420},{11000,3000,560},{9000,8000,520},{5000,12500,760},{1500,13500,640}};
            high = ridge(x, z, west, 6, 2600)*(.7+.6*rough); mesa(121, 11500, 520, 1900); dome(141, 13600, 1000, 3000, 1.25); dome(157, 13900, 700, 3000, .85);
        } else { dome(4, 4300, 330, 1250, .8); dome(17, 6200, 250, 1300, .9); dome(-24, 9500, 210, 2600, .9); mesa(62, 9500, 370, 2300); mesa(80, 8200, 330, 1700); dome(50, 14500, 370, 1100, 1.0); dome(101, 6000, 230, 1500, .8); dome(32, 13000, 330, 3500, .8); }
        return plain + high * ss(0, THORLI ? 900 : 500, in); }
    if (SAMOA) {
        static const double spine[][3] = {{1900,900,110},{3000,900,190},{4600,300,270},{6500,-500,400},{9500,-1500,560},{12500,-1200,480},{16000,-2500,700},{21000,-4200,520}};
        double isle = std::hypot(x-420, z+2950); if (isle < 1000) return std::max(5., 90*std::pow(std::max(0., 1-std::hypot(x-330, z+2800)/520), .7)) * ss(0, 120, in) + 2;
        return std::max(60*ss(100, 700, in), ridge(x, z, spine, 8, 3300)) * ss(0, 260, in) + 3; }
    double shelf = 190*ss(200, 1500, in) + 120*ss(2000, 7000, in);
    return std::max({shelf, ridge(x, z, koolau, 6, 5200), ridge(x, z, waianae, 6, 3600)}) * ss(0, 500, in) + 3; }

static void erode() {
    int n = NX*NZ; vector<float> up(n), h(n); vector<int> rec(n), order, first(n+1), kids(n), stack(n); vector<double> area(n), len(n);
    each(NZ, [&](int j) { for (int i = 0; i < NX; i++) { double x = X0+i*CELL, z = Z0+j*CELL; if (ICELAND) { double a = aim(x, z), cut = 1-std::fabs(2*fbm(x/520+3, z/520, 5, 4)-1); up[j*NX+i] = h[j*NX+i] = a > 0 ? std::max(3., a*(1 - .55*ss(60, 200, a)*(cut-.72))) : 0; continue; } up[j*NX+i] = aim(x, z) * (.75 + .5*fbm(x/2600, z/2600, 7, 3)); h[j*NX+i] = up[j*NX+i] > 0 ? .25*up[j*NX+i]+14*fbm(x/260, z/260, 3, 5) : 0; } });
    const int STEPS = ICELAND ? 0 : 170; const double K = .0135;
    for (int s = 0; s < STEPS; s++) {
        for (int j = 0; j < NZ; j++) for (int i = 0; i < NX; i++) { int c = j*NX+i; rec[c] = c; len[c] = CELL; if (up[c] <= 0 || !i || !j || i == NX-1 || j == NZ-1) continue; double best = 0;
            for (int b = -1; b <= 1; b++) for (int a = -1; a <= 1; a++) if (a || b) { double l = CELL*std::hypot(a, b), g = (h[c]-h[c+b*NX+a])/l; if (g > best) { best = g; rec[c] = c+b*NX+a; len[c] = l; } } }
        std::fill(first.begin(), first.end(), 0); for (int c = 0; c < n; c++) if (rec[c] != c) first[rec[c]+1]++; for (int c = 0; c < n; c++) first[c+1] += first[c];
        vector<int> at(first.begin(), first.end()-1); for (int c = 0; c < n; c++) if (rec[c] != c) kids[at[rec[c]]++] = c;
        int m = 0; for (int c = 0; c < n; c++) if (rec[c] == c) stack[m++] = c; for (int q = 0; q < m; q++) for (int k = first[stack[q]]; k < first[stack[q]+1]; k++) stack[m++] = kids[k];
        std::fill(area.begin(), area.end(), 1.); for (int q = m-1; q >= 0; q--) if (rec[stack[q]] != stack[q]) area[rec[stack[q]]] += area[stack[q]];
        for (int q = 0; q < m; q++) { int c = stack[q]; if (up[c] <= 0) { h[c] = 0; continue; } double u = h[c] + up[c]*.022; if (rec[c] == c) { h[c] = u; continue; }
            double f = K*std::sqrt(area[c])*CELL/len[c]*1.6; h[c] = (u + f*h[rec[c]])/(1+f); }
        vector<float> g = h; for (int j = 1; j < NZ-1; j++) for (int i = 1; i < NX-1; i++) { int c = j*NX+i; if (up[c] > 0) h[c] += .035*(g[c-1]+g[c+1]+g[c-NX]+g[c+NX]-4*g[c]); }
    }
    if (ICELAND) { for (int c = 0; c < n; c++) H[c] = h[c]; return; } // young land: hardly cut by rivers
    double top = *std::max_element(h.begin(), h.end()); printf("highest %.0f m before scaling\n", top); // deepen the valleys: old volcanoes here are fluted far more than one pass of erosion shows
    vector<float> soft = h; for (int k = 0; k < 40; k++) { vector<float> g = soft; each(NZ-2, [&](int q) { int j = q+1; for (int i = 1; i < NX-1; i++) { int c = j*NX+i; soft[c] = .2f*(g[c]+g[c-1]+g[c+1]+g[c-NX]+g[c+NX]); } }); }
    for (int c = 0; c < n; c++) h[c] = h[c] <= 0 ? 0 : std::max(6*top/1220, h[c] + 1.5*(h[c]-soft[c])*ss(60, 260, soft[c]*1220/top));
    top = *std::max_element(h.begin(), h.end()); for (int c = 0; c < n; c++) H[c] = h[c]*(SAMOA ? 640 : 1240)/top;
}
static double grid(const vector<float>& g, double x, double z) { double u = std::clamp((x-X0)/CELL, 1., NX-3.), v = std::clamp((z-Z0)/CELL, 1., NZ-3.); int i = u, j = v; u -= i; v -= j;
    auto w = [](double t, double* o) { o[0] = (((-t+3)*t-3)*t+1)/6; o[1] = ((3*t-6)*t*t+4)/6; o[2] = (((-3*t+3)*t+3)*t+1)/6; o[3] = t*t*t/6; }; double a[4], b[4], s = 0; w(u, a); w(v, b); // smooth: no facets
    for (int q = 0; q < 4; q++) for (int p = 0; p < 4; p++) s += a[p]*b[q]*g[(j+q-1)*NX+i+p-1]; return s; }
static double height(double x, double z, double d) { // with detail too fine for the grid, as far as it can be seen
    double h = grid(H, x, z); if (h < .5) return h; double rough = std::min(1., h/120);
    if (ICELAND) { auto cut = [&](double s, int k) { return std::exp(-std::fabs(2*fbm(x/s, z/s, k, 4)-1)*7); }; double high = ss(60, 330, h); h -= high*(70*cut(900, 21) + 26*cut(260, 22)); } // gullies
    h += rough*26*(fbm(x/170, z/170, 5, 4)-.5); if (d < 9000) h += rough*(ICELAND ? 7 : 11)*(noise(x/19, z/19, 2)-.5)*(1-ss(5000, 9000, d)); if (d < 5000) h += 5*(noise(x/8, z/8, 4)-.5)*(1-ss(2500, 5000, d)); return h; }

// --- light ---
static V SUN = norm({.52, .64, -.565}), HAZE = {.42, .60, .76}; static const V SUNLIGHT = {1.12, 1.03, .90}, SKY = {.27, .37, .52}; // as the places' light in app/game/src/place.rs
static void shade() { OPENED = H; for (int k = 0; k < 60; k++) { vector<float> g = OPENED; each(NZ-2, [&](int q) { int j = q+1; for (int i = 1; i < NX-1; i++) { int c = j*NX+i; OPENED[c] = .2f*(g[c]+g[c-1]+g[c+1]+g[c-NX]+g[c+NX]); } }); }
    each(NZ, [&](int j) { for (int i = 0; i < NX; i++) { double x = X0+i*CELL, z = Z0+j*CELL, h = H[j*NX+i], lit = 1;
        for (double t = CELL; t < 3500; t *= 1.07) { double c = h + 4 + t*SUN.y - grid(H, x+SUN.x*t, z+SUN.z*t); lit = std::min(lit, .5 + c/(t*.03+6)); if (lit <= 0) break; }
        LIGHT[j*NX+i] = std::clamp(lit, 0., 1.); double o = 0; for (int a = 0; a < 12; a++) { double A = a*M_PI/6, m = 0; for (double t = CELL; t < 1500; t *= 1.6) m = std::max(m, (grid(H, x+std::cos(A)*t, z+std::sin(A)*t)-h)/t); o += 1 - m/std::sqrt(1+m*m); } OPEN[j*NX+i] = o/12; } }); }
static V colour(double x, double z, double d, V eye) {
    double e = std::max(5., d*.0012), h = height(x, z, d); V n = norm({height(x-e, z, d)-height(x+e, z, d), 2*e, height(x, z-e, d)-height(x, z+e, d)});
    double steep = 1-n.y, patch = fbm(x/420, z/420, 8, 5), fine = fbm(x/38, z/38, 6, 4), dry = SAMOA ? -.9 : ss(9000, 15000, z);
    double crown = .5 + (.65*noise(x/15, z/15, 13) + .35*noise(x/6, z/6, 14) - .5)*(1-ss(4000, 11000, d)); // single trees, while they can be told apart
    V forest = mix({.018,.050,.014}, {.050,.095,.026}, ss(.3, .7, fine)) * (.45 + 1.1*ss(.2, .75, crown)); V grass = mix({.105,.125,.042}, {.17,.145,.065}, dry*.8+.2*patch); V soil = mix({.16,.075,.042}, {.10,.085,.062}, fine);
    V c = mix(forest, grass, ss(.50, .66, patch + .25*dry - .15*ss(300, 700, h)) * .75); c = mix(c, mix(soil, forest, .45), ss(.42, .62, steep + .25*(fine-.5)));
    if (ICELAND) { // brown rock and winter moss, snow where it lies
        double band = .72 + .56*ss(-.3, .5, std::sin(h/11 + 5*fine)); V rock = mix({.045,.039,.036}, {.095,.082,.070}, fine)*band, moss = mix({.095,.092,.045}, {.14,.115,.065}, patch); double cap = THORLI ? 900*ss(3300, 1900, std::hypot(x+12790, z-5430)) : -60;
        c = mix(moss, rock, ss(.10, .38, steep + .3*(fine-.5) + .12*ss(150, 400, h))); c = c*(.50 + 1.0*fbm(x/70, z/70, 31, 5)); // mottled like the ground before it
        c = mix(c, {.50,.55,.62}, ss(230, 430, h + cap + 330*(fine-.5) + 160*(patch-.5)) * (1-ss(.17, .36, steep + .22*(fine-.5)))); }
    double sun = grid(LIGHT, x, z), open = std::clamp(grid(OPEN, x, z), 0., 1.), nl = std::max(0., dot(n, SUN));
    double clouds = .45 + .55*ss(.40, .56, fbm(x/2300+3, z/2300, 4, 4)); // cloud shadows drift over real islands
    V lit = SUNLIGHT*(nl*sun*clouds) + SKY*(open*(.55+.45*n.y)) + V{.05,.06,.03}*open;
    V o = mul(c, lit)*1.55; if (ICELAND) return o; double back = std::pow(std::max(0., dot(eye, SUN)), 3)*sun*clouds; return o + mul(forest, {1.1,1.3,.5})*(back*.6); }

int main(int argc, char** argv) {
    SAMOA = argc > 2 && std::string(argv[2]) == "samoa"; THORLI = argc > 2 && std::string(argv[2]) == "thorlakshofn"; ICELAND = THORLI || (argc > 2 && std::string(argv[2]) == "grindavik");
    if (THORLI) X0 = -14500, SUN = norm({-.80, .40, -.447}), HAZE = {.50, .58, .66}; else if (ICELAND) SUN = norm({-.90, .40, .17}), HAZE = {.47, .55, .64};
    erode(); shade();
    const int W = 8192, R = 448, SS = 3; const double A0 = -105*M_PI/180, A1 = (THORLI ? 215 : 118)*M_PI/180, E0 = -.6*M_PI/180, E1 = 11.6*M_PI/180; const V EYE = {100, 2.5, 0};
    vector<uint8_t> px(size_t(W)*R*4);
    each(W, [&](int c) { vector<V> sum(R*SS); vector<double> al(R*SS, 0.); vector<V> col(R); vector<double> cov(R, 0.), dist(R, 1e9);
        for (int s = 0; s < SS; s++) { double A = A0 + (A1-A0)*(c+(s+.5)/SS)/W, dx = std::cos(A), dz = std::sin(A); int seen = 0;
            for (double d = 300; d < 26000 && seen < R*SS; d += std::max(3., d*.0011)) { double x = EYE.x+dx*d, z = EYE.z+dz*d; if (x < X0 || z < Z0 || x > X0+NX*CELL || z > Z0+NZ*CELL) break; double in = inland(x, z); if (in < 0) continue;
                double h = height(x, z, d) - d*d/(2*6371000.*1.15); double el = std::atan2(h-EYE.y, d); int top = std::min<double>(R*SS, (el-E0)/(E1-E0)*R*SS);
                if (top > seen) { V eye = norm({dx, (h-EYE.y)/d, dz}); double f = std::exp(-d*(ICELAND ? .000030 : .000060)); V v = mix(HAZE*.97, colour(x, z, d, eye), f); for (int r = seen; r < top; r++) { col[r/SS] = col[r/SS] + v; cov[r/SS]++; dist[r/SS] = std::min(dist[r/SS], d); } seen = top; } }
        }
        // trade-wind cumulus sitting on the high ground
        double A = A0 + (A1-A0)*(c+.5)/W, dx = std::cos(A), dz = std::sin(A);
        for (int r = 0; r < R; r++) { double el = E0+(E1-E0)*(r+.5)/R; if (el < .012) continue; double t = 1, up = std::tan(el); V g{0,0,0};
            for (double d = std::max(3000., 650/up) + 70*hash(c, r, 5); d < std::min(22000., dist[r]) && up*d < 2300 && t > .02; d += 70) { double x = EYE.x+dx*d, z = EYE.z+dz*d, y = EYE.y + up*d + d*d/14.6e6; if (x < X0+100 || z < Z0+100 || x > X0+NX*CELL-100 || z > Z0+NZ*CELL-100) break;
                double under = grid(H, x, z); if (y < under) continue; double high = grid(OPENED, x, z), lift = ICELAND ? .45*(THORLI ? ss(150, 420, high) : ss(60, 420, high)) : SAMOA ? ss(110, 380, high) : ss(260, 720, high); if (lift <= 0) continue;
                auto thick = [&](double x, double y, double z, int o) { double base = (SAMOA ? 640 : ICELAND ? 760 : 900) + 260*grad(x/2600, 1, z/2600), n = puff(x/1250, y/820, z/1250, o); return (n + .42*lift - .37 - .55*ss(900, 2000, y)) * ss(base-60, base+170, y); };
                double q = thick(x, y, z, 6); if (q <= 0) continue; q *= 1 - ss(.80, .985, (r+.5)/R); double a = 1-std::exp(-std::min(q*3.2, 1.)*70/110.), dark = 0; for (int k = 1; k <= 4; k++) dark += std::max(0., thick(x+SUN.x*90*k, y+SUN.y*90*k, z+SUN.z*90*k, 4));
                double li = std::exp(-dark*2.6); V v = mix({.44,.52,.62}, {1.05,1.02,.97}, li*(.5+.5*ss(700, 1300, y))); v = mix(HAZE, v, std::exp(-d*.00005)); g = g + v*(t*a); t *= 1-a; }
            if (t < .995) { col[r] = col[r]*t + g*double(SS*SS); cov[r] = cov[r]*t + (1-t)*SS*SS; } }
        for (int r = 0; r < R; r++) { double a = std::min(1., cov[r]/(SS*SS)); uint8_t* o = &px[(size_t(R-1-r)*W+c)*4]; V v = a > 0 ? col[r]*(1/cov[r]) : HAZE; double q[3] = {v.x, v.y, v.z};
            for (int k = 0; k < 3; k++) { double s = std::clamp(q[k], 0., 1.); s = s < .0031308 ? 12.92*s : 1.055*std::pow(s, 1/2.4)-.055; o[k] = s*255+.5; } o[3] = a*255+.5; } });
    // PNG
    vector<uint8_t> raw; raw.reserve(px.size()+R); for (int r = 0; r < R; r++) { raw.push_back(r ? 2 : 0); for (int i = 0; i < W*4; i++) raw.push_back(px[size_t(r)*W*4+i] - (r ? px[size_t(r-1)*W*4+i] : 0)); }
    uLongf n = compressBound(raw.size()); vector<uint8_t> z(n); compress2(z.data(), &n, raw.data(), raw.size(), 9); FILE* f = fopen(argv[1], "wb"); if (!f) { perror(argv[1]); return 1; }
    auto be = [](uint8_t* p, uint32_t v) { p[0] = v>>24; p[1] = v>>16; p[2] = v>>8; p[3] = v; };
    auto chunk = [&](const char* t, const uint8_t* d, uint32_t n) { uint8_t b[4]; be(b, n); fwrite(b, 1, 4, f); fwrite(t, 1, 4, f); if (n) fwrite(d, 1, n, f); uint32_t c = crc32(0, (const Bytef*)t, 4); if (n) c = crc32(c, d, n); be(b, c); fwrite(b, 1, 4, f); };
    fwrite("\x89PNG\r\n\x1a\n", 1, 8, f); uint8_t hd[13]; be(hd, W); be(hd+4, R); hd[8] = 8; hd[9] = 6; hd[10] = hd[11] = hd[12] = 0; chunk("IHDR", hd, 13); chunk("IDAT", z.data(), n); chunk("IEND", nullptr, 0); fclose(f); printf("%s %.1f MB\n", argv[1], n/1e6);
}
