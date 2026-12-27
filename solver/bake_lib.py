"""Bake several solver runs (same reef, different wave heights) into one library.
Every layer has ROWS rows with "front goes vertical" at row VERT.
  - solved rows: potential flow
  - bridge rows: if the solve went unstable just before landing, bad frames are cut and the
    lip free-falls (|a| = g) to the water
  - post rows: whitewater.cpp, on the same clock: outline of the water including the tube, its
    speed, trapped air, and the tracks of the droplets thrown up
Usage: python3 bake_lib.py outdir H=wave.bin,whitewater.bin,startFrame ..."""
import struct, sys, json, math, array, os
VERT, ROWS, POST = 190, 392, 180
TRACKS, SEGS, SEG = 1536, 12, 15
ss = lambda a, b, x: (lambda t: t*t*(3-2*t))(min(1, max(0, (x-a)/(b-a))))

def load(path):
    raw = open(path, 'rb').read(); n, nf = struct.unpack('2i', raw[:8]); R = 1 + 5*n; F = []
    for k in range(nf):
        a = struct.unpack(f'{R}f', raw[8+4*R*k:8+4*R*(k+1)])
        F.append([a[0], list(a[1:1+2*n:2]), list(a[2:2+2*n:2]), list(a[1+2*n:1+4*n:2]), list(a[2+2*n:2+4*n:2]), list(a[1+4*n:])])
    return n, F

def crest(f): return max(range(len(f[2])), key=lambda i: f[2][i])
def tip(f):
    """Index of the foremost point of the overhang, or None while there is no overhang."""
    ic = crest(f); x = f[1]
    for i in range(ic, min(len(x)-1, ic+200)):
        if x[i+1] < x[i]: return i
    return None

def smooth(v, r):
    n = len(v); c = [0.0]
    for q in v: c.append(c[-1] + q)
    return [(c[min(n, i+r+1)] - c[max(0, i-r)]) / (min(n, i+r+1) - max(0, i-r)) for i in range(n)]

def slide(v, r, f):
    n = len(v); return [f(v[max(0, i-r):i+r+1]) for i in range(n)]

class White:
    """Output of whitewater.cpp."""
    X0, EX = 13.0, 0.02
    def __init__(s, path, start):
        s.d = open(path, 'rb').read(); s.rows, s.n, s.lp, s.k, s.segs, s.seg = struct.unpack('6i', s.d[:24])
        s.rs = 4*(1 + 4*s.lp + 4*s.n); s.start = start
        log = open(path.replace('.bin', '.log')).read(); s.frame = start + round(float(log.split('landed ')[1].split()[0]) / 0.04)
    def row(s, r):
        a = array.array('f'); a.frombytes(s.d[24+r*s.rs:24+(r+1)*s.rs]); q = 1 + 4*s.lp; n = s.n
        return a[0], a[1:1+2*s.lp], a[1+2*s.lp:q], list(a[q:q+n]), list(a[q+n:q+2*n]), list(a[q+2*n:q+3*n]), list(a[q+3*n:q+4*n])
    def tracks(s, r):
        a = array.array('f'); o = 24 + s.rows*s.rs + r*s.k*12; a.frombytes(s.d[o:o+s.k*12]); return a

def bake(path, white, start):
    n, F = load(path); dt = F[1][0] - F[0][0]
    sp = [max(math.hypot(u, v) for u, v in zip(f[3], f[4])) for f in F]
    good = len(F) - 1
    vert = next(k for k, f in enumerate(F) if tip(f) is not None)
    for k in range(vert + 3, len(F)):          # speed should grow smoothly
        if sp[k] > sp[k-1] + 0.12 or sp[k] > 2.6: good = k - 1; break
    good = min(good, len(F) - 2); F = F[:good+1]; solved = good
    ytip0 = F[-1][2][tip(F[-1])]
    # free-fall bridge, up to the moment the splashing solver saw the lip land
    W = White(white, start)
    while len(F) < W.frame:
        f = F[-1]; it = tip(f)
        if it is None: break
        surf = min((abs(f[1][i]-f[1][it]), f[2][i]) for i in range(it+25, n))[1]
        ic = crest(F[solved]); g = [f[0]+dt, [], [], [], [], list(f[5])]
        for i in range(n):
            w = ss(it-45, it-15, i) * (1 - ss(it+15, it+40, i))
            v = f[4][i] - w*dt
            g[1].append(f[1][i] + f[3][i]*dt); g[2].append(f[2][i] + 0.5*(v+f[4][i])*dt); g[3].append(f[3][i]); g[4].append(v)
        F.append(g)
    F = F[:W.frame]; solved = min(solved, len(F)-1); land = len(F) - 1
    ca, cb = F[vert-10], F[solved]
    c = (cb[1][crest(cb)] - ca[1][crest(ca)]) / (cb[0] - ca[0])
    r0 = vert - VERT                            # speed as the library begins
    c0 = (F[r0+50][1][crest(F[r0+50])] - F[r0][1][crest(F[r0])]) / (50*dt)
    rows = []
    for k, f in enumerate(F):
        fo = [0.0]*n; it = tip(f)
        if it is not None and k > vert + 8:
            w = ss(vert+8, land, k)
            fo = [0.75*w*math.exp(-((i-it)/14.0)**2) for i in range(n)]
        rows.append((f[1], f[2], f[3], f[4], f[5], fo))
    x0, y0, u0, v0, l0, f0 = rows[land]; f = F[land]; ic = crest(f); it = tip(f); xf = x0[it]
    touch = next((i for i in range(it+20, n) if x0[i] >= xf), it+60)   # where the lip meets the water ahead
    gx = [W.X0 + (k+.5)*W.EX for k in range(W.n)]
    def on(xs, vs, x):   # interpolate a function of increasing xs
        lo, hi = 0, len(xs)-1
        if x <= xs[0]: return vs[0]
        if x >= xs[-1]: return vs[-1]
        while hi - lo > 1:
            m = (lo+hi)//2
            if xs[m] <= x: lo = m
            else: hi = m
        return vs[lo] + (vs[hi]-vs[lo])*(x-xs[lo])/max(xs[hi]-xs[lo], 1e-9)
    grid = lambda v, x: v[-1] if x >= gx[-1] else (lambda k, q: v[k] + (v[k+1]-v[k])*q)(*(lambda q: (int(q), q-int(q)))(max(0.0, min(W.n-1.001, (x-W.X0)/W.EX-.5))))
    ox = [x0[i] for i in range(it+1)] + [x0[i] for i in range(touch, n)]; ol = [l0[i] for i in range(it+1)] + [l0[i] for i in range(touch, n)]
    oy = [y0[i] for i in range(it+1)] + [y0[i] for i in range(touch, n)]
    for i in range(1, len(ox)): ox[i] = max(ox[i], ox[i-1] + 1e-5)
    label = [on(ox, ol, x) for x in gx]; foam = [0.0]*W.n; air = 0.0
    neck = xf; front0 = None; orig = None; tracks = [W.tracks(q) for q in range(SEGS*(SEG+1))]; fronts = []
    held = 0.0; since = 0                       # mesh points last spent on the tube, rows since then
    for p in range(POST):
        area, loop, lv, top, tu, tv, tf = W.row(p)
        # the outline of the splash is a mass of foam: close the gaps between its sheets
        shut = slide(slide(top, 7, max), 7, min)
        rough = [min(1, abs(a-b)*8) for a, b in zip(shut, top)]
        top = smooth(shut, 2); tu = smooth(tu, 3); tv = smooth(tv, 3)
        # foam and surface markings travel with the water; broken water makes new foam
        back = [min(max(x - u*dt, gx[0]), gx[-1]) for x, u in zip(gx, tu)]
        if p: label = [grid(label, x) for x in back]
        src = smooth([min(1, 3.2*a + r) for a, r in zip(tf, rough)], 2)
        src = smooth(slide(src, 7, max), 3)   # foam spills down the front of the bore
        foam = [max(c*math.exp(-dt/3.2), q) for c, q in zip([grid(foam, x) for x in back] if p else foam, src)]
        # the leading edge moves on steadily; ignore the far wall and stray drops
        ahead = lambda x: any(src[k] > .3 and top[k] > .05 for k in range(max(0, int((x-W.X0)/W.EX)), min(W.n, int((x+(.8 if p < 25 else .25)-W.X0)/W.EX))))
        front = neck if p == 0 else front
        while front < min(33.5, neck + 6) and ahead(front + .02): front += .02
        # outline: back of the wave, round the inside of the tube, then on ahead
        tube = area > 0
        if tube: neck = max(neck - .02, min(neck + .12, loop[0]))
        else: neck += tu[int(max(0, min(W.n-1, (neck-W.X0)/W.EX)))]*dt
        left = [k for k in range(W.n) if gx[k] < neck]; right = [k for k in range(W.n) if gx[k] >= neck]
        tail = [i for i in range(n) if x0[i] < gx[0] + 1.0]; head = [i for i in range(it, n) if x0[i] > gx[-1] - 1.0]
        line = [(x0[i], y0[i], u0[i], v0[i], l0[i], 0.0) for i in tail]
        line += [(gx[k], top[k], tu[k], tv[k], label[k], foam[k]) for k in left if gx[k] > gx[0] + 1.0]
        a = len(line)
        if tube:
            for k in range(W.lp):
                j = it + (touch-it)*k/(W.lp-1); j0 = int(j); lb = l0[j0] + (l0[min(n-1, j0+1)]-l0[j0])*(j-j0)
                wear = foam[min(W.n-1, max(0, int((neck-W.X0)/W.EX)))]*math.exp(-min(k, W.lp-1-k)/9)
                line.append((loop[2*k], loop[2*k+1], lv[2*k], lv[2*k+1], lb, wear))
        z = len(line)
        line += [(gx[k], top[k], tu[k], tv[k], label[k], foam[k]) for k in right if gx[k] < gx[-1] - 1.0]
        line += [(x0[i], y0[i], u0[i], v0[i], l0[i], 0.0) for i in head]
        # spread the mesh points: fine over the breaking part
        # When the tube closes, its points are let go little by little and wait around the neck
        # meanwhile. Released at once they would shift every other point many metres in one row,
        # and stretch the mesh into a straight ledge there.
        since = 0 if tube else since + 1
        spare = held * (1 - ss(0, 60, since)); w = [0.0]
        bell = lambda x: math.exp(-((x-neck)/.35)**2) * spare / (.35*math.sqrt(math.pi))
        for i in range(1, len(line)):
            m = line[i][0]; d = math.hypot(line[i][0]-line[i-1][0], line[i][1]-line[i-1][1])
            fine = ss(neck-1.6, neck-.7, m) * (1 - ss(front+.2, front+.9, m))
            w.append(w[-1] + d*(1 + 14*fine) + 1e-7 + (0 if tube else bell(m)*max(0, line[i][0]-line[i-1][0])))
        if tube: held = w[z-1] - w[a-1]
        w = [q/w[-1] for q in w]
        if orig is None:
            # at landing, keep every point where it was
            orig = []
            for i in range(n):
                if i <= it: orig.append(on([q[0] for q in line[:a]], w[:a], x0[i]))
                elif i < touch and tube: orig.append(w[a] + (w[z-1]-w[a])*(i-it)/(touch-it))
                else: orig.append(on([q[0] for q in line[z:]], w[z:], x0[i]))
            for i in range(1, n): orig[i] = max(orig[i], orig[i-1])
        k = ss(0, 1.5, p*dt); X=[];Y=[];U=[];V=[];Lb=[];Fo=[]; j = 0
        for i in range(n):
            q = orig[i]*(1-k) + i/(n-1)*k
            while j < len(w)-2 and w[j+1] < q: j += 1
            g = min(1, max(0, (q-w[j])/max(w[j+1]-w[j], 1e-12))); P = [m + (o-m)*g for m, o in zip(line[j], line[j+1])]
            for arr, val in zip((X, Y, U, V, Lb, Fo), P): arr.append(val)
        # ease from the last solved outline over the first few rows
        e = ss(0, .28, (p+1)*dt)
        if e < 1:
            s = (p+1)*dt
            X = [x0[i] + u0[i]*s + (X[i]-x0[i]-u0[i]*s)*e for i in range(n)]; Y = [y0[i] + v0[i]*s + (Y[i]-y0[i]-v0[i]*s)*e for i in range(n)]
            Fo = [f0[i] + (Fo[i]-f0[i])*e for i in range(n)]
        rows.append((X, Y, U, V, Lb, Fo))
        fronts.append(front)
        if p == POST-1: c = (fronts[-1] - fronts[60]) / ((POST-1-60)*dt)
    rows = rows[vert-VERT:]                     # align "vertical" on row VERT
    rows = rows[:ROWS]; assert len(rows) == ROWS, len(rows)
    A = array.array('f'); B = array.array('f'); C = array.array('f')
    for r in rows:
        C.append(r[0][max(range(n), key=lambda i: r[1][i])])
        for i in range(n): A.extend((r[0][i], r[1][i], r[2][i], r[3][i])); B.extend((r[4][i], r[5][i]))
    info = dict(land=land-vert+VERT, solved=solved-vert+VERT, c=c, c0=c0, crest_y=F[vert][2][crest(F[vert])],
                crest_x=F[vert][1][crest(F[vert])], tip_x=xf, dt=dt, lip_y_when_cut=ytip0, front_path=[round(q, 2) for q in fronts[::20]], tracks_from=land-vert+VERT+1)
    # droplet tracks: x 16 bits over 13..35, y 10 bits over -0.5..1.7, visibility 6 bits
    T = array.array('I')
    for t in tracks:
        for k in range(TRACKS):
            x, y, q = t[3*k], t[3*k+1], t[3*k+2]
            T.append(int(min(65535, max(0, (x-13)/22*65535))) | int(min(1023, max(0, (y+.5)/2.2*1023))) << 16 | int(min(63, max(0, q*63))) << 26)
    return n, A, B, C, T, info

def one(spec):
    h, p = spec.split('='); wave, white, start = p.split(',')
    n, A, B, C, T, info = bake(wave, white, int(start)); info['h'] = float(h); return n, A.tobytes(), B.tobytes(), C.tobytes(), T.tobytes(), info

if __name__ == '__main__':
    from concurrent.futures import ProcessPoolExecutor
    out = sys.argv[1]
    with ProcessPoolExecutor(6) as ex: res = list(ex.map(one, sys.argv[2:]))
    for i, x in enumerate('abct'): open(os.path.join(out, f'lib_{x}.bin'), 'wb').write(b''.join(r[i+1] for r in res))
    for r in res: print({k: v if isinstance(v, list) else round(v, 3) for k, v in r[5].items()})
    json.dump(dict(n=res[0][0], rows=ROWS, vert=VERT, dt=res[0][5]['dt'], reef=0.35, slope=float(os.environ.get('SLOPE', .125)), toe=float(os.environ.get('TOE', 14)), tracks=TRACKS, segments=SEGS, segment_rows=SEG, layers=[r[5] for r in res]), open(os.path.join(out, 'lib.json'), 'w'), indent=1)
