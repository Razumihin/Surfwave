"""Everything built on the four coasts, modelled board by board and lit in Cycles by the sun of its own place. Light,
shade under the eaves, weather and colour are baked into one picture each; the game only looks them up.

    Blender -b --factory-startup --python scenery/buildings.py -- <work folder> [numbers, eg 0,3]
    Blender -b --factory-startup --python scenery/buildings.py -- <work folder> join app/game/assets

Game axes in metres: x inland (fronts face -x, the sea), y up from the ground, z along the shore."""
import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from kit import *
import mathutils
CELL, COLS, ROWS, SAMPLES = 640, 5, 4, 128
out, rest = ARGS[0], ARGS[1:]
TROPIC, THORLI, HOPSNES, NORTH = (.52, .64, -.565), (-.80, .40, -.447), (-.90, .40, .17), (-.86, .40, -.15)
PAINT, BOARDS, IRON, PLASTER, THATCH, GLASS, WOOD = range(7)
WHITE, TRIM, DARK, PANE, GREY = (.74, .74, .70), (.66, .66, .62), (.035, .04, .045), (.022, .032, .042), (.30, .30, .29)
FACES = [((1, 0, 0), (0, 1, 0)), ((-1, 0, 0), (0, 1, 0)), ((0, 1, 0), (0, 0, 1)), ((0, -1, 0), (0, 0, 1)), ((0, 0, 1), (0, 1, 0)), ((0, 0, -1), (0, 1, 0))]
def turn(axis, a): c, s = math.cos(a), math.sin(a); return np.array({'x': [[1, 0, 0], [0, c, -s], [0, s, c]], 'y': [[c, 0, s], [0, 1, 0], [-s, 0, c]], 'z': [[c, -s, 0], [s, c, 0], [0, 0, 1]]}[axis])

class House(Mesh):
    def box(s, at, size, c, kind=PAINT, rot=None, skip=''):
        """skip: faces never seen, of x X y Y z Z (small is the negative side)."""
        for (n, u), name in zip(FACES, 'XxYyZz'):
            if name in skip: continue
            n, u = np.array(n, float), np.array(u, float); v = np.cross(n, u); q = np.array([(n+a*u+b*v)*np.array(size)/2 for a, b in ((-1, -1), (1, -1), (1, 1), (-1, 1))]); s.quads((q if rot is None else q @ rot.T)+at, c, kind)
    def poly(s, p, c, kind=PAINT, out=(0, 1, 0)):
        """out: the way it faces. Only that side is lit."""
        p = np.asarray(p, float); n = sum(np.cross(p[i]-p[0], p[i+1]-p[0]) for i in range(1, len(p)-1)); p = p if n @ np.array(out, float) >= 0 else p[::-1]; s.add(p, [list(range(len(p)))], c, kind)
    def tube(s, foot, rings, c, sides=20, wide=(1, 1), kind=PAINT):
        a = np.linspace(0, 2*math.pi, sides+1)
        for (r, y), (q, z) in zip(rings, rings[1:]):
            lo, hi = [np.stack([np.cos(a)*k*wide[0], a*0+h, np.sin(a)*k*wide[1]], 1)+foot for k, h in ((r, y), (q, z))]; s.quads(np.stack([lo[:-1], hi[:-1], hi[1:], lo[1:]], 1), c, kind)
    def window(s, at, w, h, side, frame=TRIM, bars=1, sill=True):
        """side: the wall it is in, x X z or Z. at: on the face of the wall."""
        n = np.array({'x': (-1, 0, 0), 'X': (1, 0, 0), 'z': (0, 0, -1), 'Z': (0, 0, 1)}[side], float); along = np.array([0, 0, 1.]) if side in 'xX' else np.array([1., 0, 0]); up = np.array([0, 1., 0]); at = np.array(at, float)
        back = 'X' if side == 'x' else 'x' if side == 'X' else 'Z' if side == 'z' else 'z'; d = lambda a, u, k: np.abs(along)*a+up*u+np.abs(n)*k
        s.box(at+n*.015, d(w, h, .03), PANE, GLASS, skip=back+'XxZz'.replace(side, ''))
        for k in (-1, 1): s.box(at+along*k*(w/2+.04)+n*.05, d(.10, h+.18, .10), frame, skip=back); s.box(at+up*k*(h/2+.04)+n*.05, d(w+.02, .10, .10), frame, skip=back)
        for k in range(bars): s.box(at+along*w*((k+1)/(bars+1)-.5)+n*.035, d(.055, h, .05), frame, skip=back+'yY')
        if h > 1.2 and bars: s.box(at+up*h*.12+n*.035, d(w, .05, .05), frame, skip=back)
        if sill: s.box(at-up*(h/2+.12)+n*.09, d(w+.30, .07, .20), frame, skip=back)
    def door(s, at, side, c=(.16, .09, .05), w=.95, h=2.05): s.window(np.array(at)+[0, h/2, 0], w, h, side, bars=0, sill=False); n = -1 if side in 'xz' else 1; s.box(np.array(at)+[n*.03 if side in 'xX' else 0, h/2, 0 if side in 'xX' else n*.03], (.05, h, w) if side in 'xX' else (w, h, .05), c, WOOD)
    def roof(s, at, d, w, pitch, over, c, kind=IRON, hip=0., wall=None, wallkind=BOARDS, thick=.16, fascia=TRIM):
        """Ridge along z over a body d deep and w long whose walls end at `at`. hip: how far the ridge ends draw in."""
        x0, y0, z0 = at; D, W, T = d/2+over, w/2+over, math.tan(pitch); top = y0+d/2*T; low = y0-over*T; r = W-hip
        for k in (-1, 1): p = [(x0+k*D, low, z0-W), (x0, top, z0-r), (x0, top, z0+r), (x0+k*D, low, z0+W)]; s.poly(np.array(p)+[0, thick, 0], c, kind); s.poly(p, np.array(fascia)*.7, out=(0, -1, 0)); s.box((x0+k*D, low+thick/2, z0), (.05, thick+.06, 2*W+.04), fascia)
        for k in (-1, 1):
            if hip: p = [(x0-D, low, z0+k*W), (x0, top, z0+k*r), (x0+D, low, z0+k*W)]; s.poly(np.array(p)+[0, thick, 0], c, kind); s.poly(p, np.array(fascia)*.7, out=(0, -1, 0)); s.box((x0, low+thick/2, z0+k*W), (2*D, thick+.06, .05), fascia); continue
            s.poly([(x0-d/2, y0, z0+k*w/2), (x0+d/2, y0, z0+k*w/2), (x0, top, z0+k*w/2)], wall, wallkind, (0, 0, k))
            for q in (-1, 1): L = D/math.cos(pitch); s.box((x0+q*D/2, (low+top)/2+thick/2, z0+k*W), (L, thick+.06, .05), fascia, rot=turn('z', -q*pitch))
        s.box((x0, top+thick+.02, z0), (.36, .06, 2*r), np.array(c)*.9)
    def rail(s, a, b, c=TRIM, h=.95, gap=.42):
        a, b = np.array(a, float), np.array(b, float); L = np.linalg.norm(b-a); n = max(2, round(L/gap)); d = np.abs(b-a); m = (a+b)/2
        for y in (h, .16): s.box(m+[0, y, 0], np.maximum(d, .07)*[1, 0, 1]+[0, .08, 0], c)
        for k in range(n+1): s.box(a+(b-a)*k/n+[0, h/2, 0], (.05, h, .05), c, skip='yY')

def beach_house(R, w, d, floors, wall, roof, hip, kind=BOARDS):
    """North Shore: boards on short posts, a deep covered lanai to the sea."""
    m = House(); y = .95; H = 2.75*floors; L = 2.7; wood = (.25, .19, .13); m.box((0, y+H/2, 0), (d, H, w), wall, kind, skip='y'); m.box((0, y-.12, 0), (d+.06, .24, w+.06), TRIM)
    for sx in (-1, 1):
        for sz in (-1, 1): m.box((sx*d/2, y+H/2, sz*w/2), (.16, H, .16), TRIM, skip='yY')
    for x in np.linspace(-d/2-L+.1, d/2-.2, 5):
        for z in np.linspace(-w/2+.2, w/2-.2, 5): m.box((x, y/2-.45, z), (.2, y+.7, .2), (.20, .17, .14), WOOD, skip='yY')
    m.box((.3, y/2-.2, 0), (d-1.2, y+.3, w-1.2), (.05, .045, .04), WOOD, skip='yY')
    for f in range(floors):
        Y = y+2.75*f; m.box((-d/2-L/2, Y-.08, 0), (L, .16, w), wood, WOOD); n = 5; zs = np.linspace(-w/2+.1, w/2-.1, n)
        T = 2.62 if f+1 < floors else 2.12
        for z in zs: m.box((-d/2-L+.1, Y+T/2-.04, z), (.13, T, .13), TRIM, skip='yY')
        for k in range(n-1):
            if f or k != 2: m.rail((-d/2-L+.1, Y, zs[k]), (-d/2-L+.1, Y, zs[k+1]))
        for q in (-1, 1): m.rail((-d/2-L+.1, Y, q*(w/2-.1)), (-d/2, Y, q*(w/2-.1)))
        m.window((-d/2, Y+1.18, -w*.27), w*.25, 2.05, 'x', bars=3, sill=False); m.window((-d/2, Y+1.45, w*.32), w*.17, 1.25, 'x', bars=1); m.door((-d/2, Y, w*.10), 'x', (.10, .17, .20))
        for q, s in ((-1, 'z'), (1, 'Z')): m.window((-d*.22, Y+1.5, q*w/2), 1.5, 1.15, s); m.window((d*.24, Y+1.6, q*w/2), 1.1, .9, s)
        for z in (-.3, .05, .33): m.window((d/2, Y+1.55, w*z), 1.3, 1.05, 'X')
        m.box((-d/2+.8, Y+.45, -w/2+w*.30), (.7, .9, .7), wood, WOOD); m.box((-d/2-1.2, Y+.35, w*.33), (.75, .5, 1.5), (.30, .33, .30))
    zs = np.linspace(-w/2+.1, w/2-.1, 5)
    for k in range(5): m.box((-d/2-L-.15-.27*k, y-.10-.19*k, (zs[2]+zs[3])/2), (.30, .07, 1.5), wood, WOOD)
    for q in (-1, 1): m.box((-d/2-L-.75, y-.45, (zs[2]+zs[3])/2+q*.75), (1.55, .24, .06), wood, WOOD, rot=turn('z', .60))
    P = .40; top = y+H; m.roof((0, top, 0), d, w, P, .65, roof, IRON, hip, wall, kind)
    s0 = .20; e = L+.35; m.box((-d/2-e/2, top-.02-e/2*math.tan(s0), 0), (e/math.cos(s0), .10, w+.7), roof, IRON, rot=turn('z', s0)); m.box((-d/2-e, top-.06-e*math.tan(s0), 0), (.05, .22, w+.74), TRIM)
    for k in (-1, 1): m.box((0, top+d/2*math.tan(P)*.55, k*(w/2+.02)), (.9, .55, .06), DARK) if not hip else None
    m.box((d/2+.45, .7, w*.3), (.9, 1.5, .9), GREY, PLASTER); return m
def tower(R):
    """The yellow lifeguard tower every beach here has."""
    m = House(); paint, wood = (.74, .43, .045), (.52, .48, .40)
    for x in (-1.25, 1.25):
        for z in (-1.25, 1.25): m.box((x, 1.1, z), (.16, 3.4, .16), wood, WOOD)
    for z in (-1.25, 1.25): m.box((0, 1.4, z), (3.6, .1, .08), wood, WOOD, rot=turn('z', .75)); m.box((0, 1.4, z), (3.6, .1, .08), wood, WOOD, rot=turn('z', -.75))
    m.box((0, 2.78, 0), (3.6, .16, 3.6), wood, WOOD); m.box((.35, 3.95, 0), (2.2, 2.2, 2.5), paint, BOARDS, skip='y'); m.window((-.75, 4.25, 0), 1.9, .95, 'x', wood, 1); m.window((.35, 4.25, -1.25), 1.3, .9, 'z', wood, 1); m.window((.35, 4.25, 1.25), 1.3, .9, 'Z', wood, 1); m.door((1.45, 2.86, .3), 'X', (.5, .3, .05), h=1.95)
    m.box((0, 5.2, 0), (3.7, .14, 3.7), (.60, .58, .52)); m.box((0, 5.1, 0), (3.5, .1, 3.5), wood, WOOD); a = 1.72
    for p, q in (((-a, 2.86, -a), (-a, 2.86, a)), ((-a, 2.86, -a), (a, 2.86, -a)), ((-a, 2.86, a), (a, 2.86, a))): m.rail(p, q, wood)
    for z in (-.45, .45): m.box((2.9, 1.35, z), (3.7, .12, .1), wood, WOOD, rot=turn('z', -.85))
    for k in range(8): m.box((1.95+.27*k, 2.55-.31*k, 0), (.22, .05, .9), wood, WOOD)
    m.box((-1.78, 3.35, .9), (.10, .5, 1.3), (.62, .06, .035)); m.box((1.5, 6.0, -1.4), (.05, 2.6, .05), WHITE); m.box((1.5, 6.95, -.95), (.03, .6, .9), (.70, .05, .03)); return m
def fale(R, wide, roof, kind):
    """A Samoan fale: a domed roof on posts over a stone floor, no walls."""
    m = House(); foot = np.array([0, .1, 0.]); m.tube(foot, [(1.12, -1.0), (1.12, .30), (1.04, .32), (1.04, .58), (0, .60)], (.22, .21, .19), 28, wide, PLASTER); rings = [(1.24, 2.62), (1.18, 2.86), (1.03, 3.38), (.84, 4.10), (.60, 4.80), (.34, 5.32), (.12, 5.58), (0, 5.60)]
    m.tube(foot, rings, roof, 28, wide, kind); m.tube(foot, [(0, 5.3), (.55, 4.6), (.98, 3.2), (1.22, 2.60)], (.12, .085, .05), 28, wide, WOOD)
    for k in range(18): a = k*2*math.pi/18; m.tube(foot+[wide[0]*.97*math.cos(a), 0, wide[1]*.97*math.sin(a)], [(.10, .55), (.085, 3.3)], (.42, .33, .22), 6, kind=WOOD)
    m.tube(foot, [(1.0, 3.05), (1.0, 3.25)], (.30, .22, .13), 28, wide, WOOD)
    for k in range(5): m.box((R.uniform(-.5, .5)*wide[0], 1.0, R.uniform(-.6, .6)*wide[1]), (.5, .8, .5), [(.45, .10, .06), (.08, .20, .32), (.40, .34, .20)][k % 3])
    for k in (-1, 1): m.box((0, 5.72, k*wide[1]*.10), (.22, .22, wide[1]*.5), np.array(roof)*.8, kind)
    return m
def church(R):
    """The white church every village has, its towers to the sea."""
    m = House(); red = (.27, .075, .05); m.box((4, 3.4, 0), (24, 8.0, 10), WHITE, PLASTER, skip='y'); m.box((4, .3, 0), (24.4, 1.4, 10.4), (.42, .42, .40), PLASTER)
    x0, x1, T = -8.3, 16.3, .70
    for k in (-1, 1): z = k*5.6; y = 7.4-.6*T; m.poly([(x0, y, z), (x0, 7.4+5*T, 0), (x1, 7.4+5*T, 0), (x1, y, z)], red, IRON); m.box((4, y-.02, z), (x1-x0, .2, .12), TRIM); m.poly([(x0, y-.15, z), (x0, 7.25+5*T, 0), (x1, 7.25+5*T, 0), (x1, y-.15, z)], (.4, .4, .38), out=(0, -1, 0))
    m.poly([(16, 7.4, -5), (16, 7.4, 5), (16, 7.4+5*T, 0)], WHITE, PLASTER, (1, 0, 0)); m.box((4, 7.4+5*T+.05, 0), (24.6, .12, .4), red)
    blue = (.04, .10, .17)
    def arched(at, w, h, side):
        m.window(at, w, h, side, WHITE, 1); at = np.array(at, float); q = np.linspace(0, math.pi, 9); n = {'x': (-1, 0, 0), 'z': (0, 0, -1), 'Z': (0, 0, 1)}[side]; al = np.array([0, 0, 1.] if side == 'x' else [1., 0, 0])
        for r, c, e, kk in ((w/2+.13, WHITE, .03, PAINT), (w/2, blue, .06, GLASS)): m.poly([at+[0, h/2, 0]+al*r*math.cos(t)+np.array([0, r*math.sin(t), 0])+np.array(n)*e for t in q], c, kk, n)
    for k in (-1, 1):
        for i in range(6): arched((-3.6+3.7*i, 3.9, k*5.0), 1.15, 2.7, 'z' if k < 0 else 'Z'); m.box((-5.45+3.7*i, 3.0, k*5.2), (.55, 6.4, .5), WHITE, PLASTER); m.box((-5.45+3.7*i, 6.3, k*5.15), (.6, .15, .6), TRIM)
        z = k*4.2; m.box((-8.8, 5.6, z), (3.5, 12.4, 3.5), WHITE, PLASTER, skip='y')
        for y, e in ((.35, .5), (5.6, .28), (8.6, .28), (11.75, .5)): m.box((-8.8, y, z), (3.5+e, .30 if y > 1 else 1.5, 3.5+e), TRIM, PLASTER)
        arched((-10.55, 3.2, z), 1.0, 2.2, 'x'); arched((-10.55, 10.0, z), 1.3, 1.5, 'x'); arched((-8.8, 10.0, z+k*1.75), 1.3, 1.5, 'z' if k < 0 else 'Z'); arched((-8.8, 3.6, z+k*1.75), 1.0, 2.2, 'z' if k < 0 else 'Z')
        m.tube((-8.8, 11.9, z), [(1.75, 0), (1.75, .5), (1.62, .55), (1.62, .9), (1.75, 1.0), (1.60, 1.9), (1.10, 2.75), (.45, 3.25), (.16, 3.4), (.14, 4.0), (0, 4.02)], red, 20); m.box((-8.8, 16.6, z), (.09, 1.5, .09), WHITE); m.box((-8.8, 16.85, z), (.09, .09, .75), WHITE)
    for k in range(9): m.box((-8.35, 7.55+.45*k, 0), (.55, .46, 8.6-.95*k), WHITE, PLASTER)
    m.box((-8.45, 5.5, 0), (.5, 11, 5), WHITE, PLASTER, skip='y'); m.door((-8.72, .6, 0), 'x', (.17, .085, .045), 2.0, 3.0); q = np.linspace(0, math.pi, 13); m.poly([(-8.80, 3.6+1.0*math.sin(t), 1.0*math.cos(t)) for t in q], blue, GLASS, (-1, 0, 0)); m.tube((0, 0, 0), [(0, 0), (0, 0)], WHITE, 3)
    m.poly([(-8.80, 7.2+1.05*math.sin(t), 1.05*math.cos(t)) for t in np.linspace(0, 2*math.pi, 20)[:-1]], blue, GLASS, (-1, 0, 0)); m.box((-8.85, 7.2, 0), (.06, 2.1, .1), WHITE); m.box((-8.85, 7.2, 0), (.06, .1, 2.1), WHITE)
    for k in range(5): m.box((-9.5-.35*k, .45-.17*k, 0), (.5, .22, 5+.5*k), (.40, .40, .38), PLASTER)
    m.box((-8.35, 12.5, 0), (.10, 1.9, .10), WHITE); m.box((-8.35, 12.8, 0), (.10, .10, .95), WHITE); return m
def palagi(R, wall, roof):
    """A family house on Tutuila: blockwork, louvres, a deep porch under an iron roof."""
    m = House(); w, d = 12.5, 8.; m.box((0, .15, 0), (d+.5, .7, w+.5), (.33, .33, .31), PLASTER); m.box((0, 1.9, 0), (d, 2.9, w), wall, PLASTER, skip='y'); m.box((-d/2-1.5, .15, 0), (3., .7, w+.5), (.33, .33, .31), PLASTER)
    for z in np.linspace(-w/2+.1, w/2-.1, 5): m.box((-d/2-2.7, 1.8, z), (.22, 2.6, .22), WHITE, PLASTER)
    for k in (0, 1, 3): a = np.linspace(-w/2+.1, w/2-.1, 5); m.rail((-d/2-2.7, .5, a[k]), (-d/2-2.7, .5, a[k+1]), WHITE)
    for z in (-.32, -.08, .34): m.window((-d/2, 1.9, w*z), 1.7, 1.2, 'x', WHITE, 2)
    m.door((-d/2, .5, w*.13), 'x', (.30, .10, .06))
    for q, s in ((-1, 'z'), (1, 'Z')): m.window((-1.8, 1.95, q*w/2), 1.5, 1.1, s, WHITE, 2); m.window((1.9, 1.95, q*w/2), 1.5, 1.1, s, WHITE, 2)
    m.roof((-1.35, 3.35, 0), d+2.9, w, .36, .5, roof, IRON, 3.2, wall, PLASTER); m.box((d/2+.9, .9, -w*.3), (1.6, 1.8, 1.6), (.10, .13, .12)); return m
def gabled(R, size, wall, roof, kind=IRON):
    """A plain Icelandic house clad in painted corrugated iron."""
    m = House(); d, H, w = size; m.box((0, .0, 0), (d+.1, 1.2, w+.1), (.30, .30, .29), PLASTER, skip='y'); m.box((0, .6+H/2, 0), (d, H, w), wall, kind, skip='y'); P = .66
    for f in range(int(H/2.6)):
        for z in (-.33, .0, .33) if w > 12 else (-.27, .27): m.window((-d/2, 2.05+2.65*f, w*z), 1.35, 1.25, 'x', WHITE, 1); m.window((d/2, 2.05+2.65*f, w*z), 1.2, 1.1, 'X', WHITE, 1)
        for q, s in ((-1, 'z'), (1, 'Z')): m.window((-d*.22, 2.05+2.65*f, q*w/2), 1.15, 1.25, s, WHITE, 1); m.window((d*.22, 2.05+2.65*f, q*w/2), 1.15, 1.25, s, WHITE, 1)
    for q, s in ((-1, 'z'), (1, 'Z')): m.window((0, .6+H+.95, q*w/2), .95, 1.05, s, WHITE, 1)
    m.door((-d/2, .6, -w*.16), 'x', (.12, .20, .16)); m.box((-d/2-.7, .3, -w*.16), (1.4, .6, 1.8), (.38, .38, .36), PLASTER); m.box((-d/2-.6, 2.95, -w*.16), (1.3, .1, 1.9), roof)
    for sx in (-1, 1):
        for sz in (-1, 1): m.box((sx*d/2, .6+H/2, sz*w/2), (.14, H, .14), WHITE, skip='yY')
    m.roof((0, .6+H, 0), d, w, P, .3, roof, IRON, 0, wall, kind, .10, WHITE); m.box((.7, .6+H+d/2*math.tan(P)+.1, w*.2), (.75, 1.5, .75), (.46, .46, .44), PLASTER); m.box((.7, .6+H+d/2*math.tan(P)+.9, w*.2), (.9, .12, .9), DARK); return m
def works(R):
    """The fish works on the quay."""
    m = House(); d, w = 24, 48; blue = (.10, .19, .32); m.box((0, 4, 0), (d, 9, w), (.56, .58, .58), IRON, skip='y'); m.box((0, .4, 0), (d+.1, 1.8, w+.1), (.30, .30, .29), PLASTER, skip='y'); m.box((0, 7.6, 0), (d+.12, .9, w+.12), blue, IRON, skip='yY')
    m.roof((0, 8.5, 0), d, w, .14, .3, (.36, .38, .39), IRON, 0, (.56, .58, .58), IRON, .2, blue)
    for k in range(5): z = -19+9.5*k; m.box((-d/2-.03, 2.7, z), (.12, 4.2, 4.0), [(.62, .62, .60), blue, (.62, .62, .60), (.45, .10, .06), blue][k], IRON); m.box((-d/2-.6, .6, z), (1.2, 1.2, 4.4), (.35, .35, .34), PLASTER); m.window((-d/2, 6.1, z+4.7), 3.0, .9, 'x', WHITE, 2)
    for k in range(3): m.box((-2+4*k, 10.6, -12+11*k), (1.6, 1.5, 2.2), GREY)
    m.tube((4, 8, 18), [(.5, 0), (.5, 6)], GREY, 12); m.box((-d/2-5, 1.2, -21), (2.5, 2.5, 6), (.52, .12, .06), IRON); m.box((-d/2-5, 1.2, -13), (2.5, 2.5, 6), (.12, .30, .20), IRON)
    for k in range(14): m.box((-d/2-6+R.uniform(-1.4, 1.4), .45+.8*(k % 3), 4+1.35*(k//3)*1.2), (1.1, .75, 1.2), (.50, .42, .10) if k % 4 else (.16, .28, .44))
    return m
def hopsnes(R):
    """The orange light at Hopsnes: a small concrete tower, white rail, red lantern."""
    m = House(); o, w, red = (.80, .235, .02), WHITE, (.58, .045, .03); m.box((0, 3.1, 0), (3.5, 7.8, 3.5), o, PLASTER, skip='y'); m.box((-1.95, 1.2, .55), (.8, 3.6, 1.9), o, PLASTER, skip='y'); m.box((-2.0, 3.05, .55), (1.0, .14, 2.1), np.array(o)*.8, PLASTER)
    m.window((-2.35, 1.9, .55), .7, 1.0, 'x', w, 1); m.window((-1.75, 4.9, -.4), .55, .95, 'x', w, 1)
    for s, z in (('z', -1.75), ('Z', 1.75)): m.window((.1, 1.9, z), .55, 1.0, s, w, 1); m.window((.1, 4.9, z), .55, .95, s, w, 1)
    m.door((1.75, 0, 0), 'X', w); m.box((0, 6.85, 0), (3.9, .18, 3.9), o, PLASTER); m.box((0, 7.1, 0), (4.4, .28, 4.4), w, PLASTER); a = 2.05
    for p, q in (((-a, 7.2, -a), (-a, 7.2, a)), ((a, 7.2, -a), (a, 7.2, a)), ((-a, 7.2, -a), (a, 7.2, -a)), ((-a, 7.2, a), (a, 7.2, a))): m.rail(p, q, w, 1.05, .8)
    m.tube((0, 7.2, 0), [(1.05, 0), (1.05, .75), (1.12, .8)], red, 12); m.tube((0, 7.2, 0), [(.95, .8), (.95, 1.75)], PANE, 12, kind=GLASS); m.tube((0, 7.2, 0), [(1.25, 1.72), (1.25, 1.85), (.75, 2.45), (.16, 2.95), (.14, 3.3), (0, 3.32)], red, 12)
    for k in range(6): t = k*math.pi/3; m.box((1.0*math.cos(t), 8.45, 1.0*math.sin(t)), (.07, 1.0, .07), red)
    m.box((1.9, 6.6, -1.9), (.07, 3.2, .07), GREY); m.tube((1.95, 5.6, 1.9), [(.4, 0), (.4, .1), (0, .12)], WHITE, 12); return m
def hafnarnes(R):
    """The light at Thorlakshofn: a bare slab of concrete with slots under a round lantern."""
    m = House(); c = (.235, .225, .205); m.box((0, 4.2, 0), (3.4, 9.6, 7.2), c, PLASTER, skip='y'); m.box((0, 10.1, 2.0), (3.4, 2.4, 3.2), c, PLASTER, skip='y'); m.box((0, 11.35, 1.7), (3.7, .14, 4.2), DARK)
    for y in (7.4, 7.9, 8.4): m.box((-1.0, y, -1.6), (1.6, .14, 4.4), DARK); m.box((-.95, y+.22, -1.6), (1.7, .22, 4.5), c, PLASTER)
    m.tube((-.2, 9.0, -1.6), [(1.15, 0), (1.15, .5)], c, 16, kind=PLASTER); m.tube((-.2, 9.0, -1.6), [(1.08, .5), (1.08, 1.7)], PANE, 16, kind=GLASS); m.tube((-.2, 9.0, -1.6), [(1.25, 1.7), (1.25, 1.95), (0, 2.05)], c, 16, kind=PLASTER)
    for k in range(8): t = k*math.pi/4; m.box((-.2+1.1*math.cos(t), 10.1, -1.6+1.1*math.sin(t)), (.06, 1.2, .06), WHITE)
    m.box((0, -.2, 0), (5.2, 1.2, 9.0), (.30, .29, .27), PLASTER); m.door((1.7, .4, 1.2), 'X', (.10, .13, .15)); m.box((0, 12.3, 3.0), (.06, 2.0, .06), GREY); return m
def trawler(R):
    """A blue line boat, afloat: y 0 is the water. Bow to -z."""
    m = House(); blue, L = (.030, .075, .20), 21.; z = np.linspace(-L/2, L/2, 15); t = (z+L/2)/L; half = 2.9*np.minimum(1, (t*2.6)**.62)*(1-.18*t**4); deck = 1.7+2.0*(1-t)**2.2+.5*t**3; rake = -1.6*(1-t)**3
    for k in (-1, 1):
        for i in range(14):
            for (a0, w0), (a1, w1), c in (((-.8, .72), (0.12, .90), (.30, .05, .035)), ((.12, .90), (.86, 1.), blue), ((.86, 1.), (1., 1.01), WHITE)): P = lambda j, a, w: (k*half[j]*w, deck[j]*a if a > 0 else a, z[j]+rake[j]*max(a, 0)); m.poly([P(i, a0, w0), P(i, a1, w1), P(i+1, a1, w1), P(i+1, a0, w0)], c, out=(k, -.2, 0))
    for i in range(14): m.poly([(-half[i]*.98, deck[i]*.80, z[i]+rake[i]*.8), (-half[i+1]*.98, deck[i+1]*.80, z[i+1]+rake[i+1]*.8), (half[i+1]*.98, deck[i+1]*.80, z[i+1]+rake[i+1]*.8), (half[i]*.98, deck[i]*.80, z[i]+rake[i]*.8)], (.16, .24, .19))
    j = -1; m.poly([(-half[j]*.7, -.8, z[j]), (-half[j], deck[j], z[j]), (half[j], deck[j], z[j]), (half[j]*.7, -.8, z[j])], blue, out=(0, 0, 1))
    m.box((0, 2.6, 3.4), (4.0, 2.5, 6.6), WHITE); m.box((0, 4.7, 2.2), (3.3, 2.1, 3.4), WHITE); m.box((0, 5.85, 2.1), (3.8, .16, 4.1), (.6, .6, .58))
    for q, s in ((-1, 'x'), (1, 'X')): m.window((q*1.65, 5.0, 2.2), 2.7, .8, s, WHITE, 2, False); m.window((q*2.0, 2.9, 4.4), .5, .5, s, WHITE, 0, False); m.window((q*2.0, 2.9, 2.4), .5, .5, s, WHITE, 0, False)
    m.window((0, 5.0, .5), 2.7, .8, 'z', WHITE, 2, False); m.box((0, 7.6, 2.8), (.2, 5.5, .2), (.65, .42, .08)); m.box((0, 5.2, -6.0), (.22, 7.6, .22), (.65, .42, .08)); m.box((0, 6.7, -2.6), (.12, .12, 7.0), (.65, .42, .08), rot=turn('x', .28)); m.box((0, 9.4, 2.8), (2.2, .1, .1), WHITE); m.box((0, 2.9, -7.8), (1.4, .9, 1.0), (.18, .2, .2)); m.box((1.0, 2.2, -2.5), (1.3, .8, 2.0), (.50, .42, .10)); m.box((-1.0, 2.1, 8.4), (1.5, .8, 1.6), (.16, .28, .44)); return m
def canoe(R):
    """An outrigger canoe drawn up on the sand."""
    m = House(); L = 9.; z = np.linspace(-L/2, L/2, 17); u = 2*z/L; half = .30*(1-np.abs(u)**2.6)+.02; keel = -.06+.50*np.abs(u)**3.2; top = .62+.42*np.abs(u)**3
    for k in (-1, 1):
        for i in range(16):
            for (a, wa), (b, wb), c in (((0, .25), (.45, .95), (.50, .07, .035)), ((.45, .95), (.85, 1.), (.50, .07, .035)), ((.85, 1.), (1., .9), (.72, .60, .30))): P = lambda j, a, w: (k*half[j]*w, keel[j]+(top[j]-keel[j])*a, z[j]); m.poly([P(i, a, wa), P(i, b, wb), P(i+1, b, wb), P(i+1, a, wa)], c, out=(k, -.2, 0))
            m.poly([(k*half[i]*.85, top[i]-.01, z[i]), (0, .2, z[i]), (0, .2, z[i+1]), (k*half[i+1]*.85, top[i+1]-.01, z[i+1])], (.16, .09, .05), WOOD)
    a = np.linspace(-2.7, 2.7, 11); lift = .02+.28*np.abs(a/2.7)**3; fat = .13*(1-np.abs(a/2.75)**4); q = np.linspace(0, 2*math.pi, 9)
    ring = np.stack([-2.1+fat[:, None]*np.cos(q), lift[:, None]+.12+fat[:, None]*np.sin(q), np.broadcast_to(a[:, None], (11, 9))], -1); m.quads(np.stack([ring[:-1, :-1], ring[:-1, 1:], ring[1:, 1:], ring[1:, :-1]], 2), (.72, .60, .30))
    [m.box((-1.0, .52, k), (2.7, .08, .10), (.40, .26, .13), WOOD, rot=turn('z', .19)) for k in (-1.5, 1.4)]; [m.box((0, .60, k), (.5, .05, .25), (.40, .26, .13), WOOD) for k in (-3, -1.7, -.3, 1.1, 2.5)]; return m
RED, BLACK, GREEN, STEEL = (.33, .06, .042), (.055, .06, .065), (.075, .16, .115), (.27, .29, .31)
BUILT = [
    ('beach', lambda R: beach_house(R, 13, 8, 1, (.27, .36, .37), (.17, .18, .19), 0), TROPIC), ('beach', lambda R: beach_house(R, 11, 8.5, 2, (.62, .60, .52), (.26, .11, .07), 0), TROPIC),
    ('beach', lambda R: beach_house(R, 15, 9, 1, (.45, .38, .27), (.14, .21, .17), 3.5), TROPIC), ('beach', lambda R: beach_house(R, 10, 7.5, 1, (.20, .28, .21), (.30, .28, .25), 0), TROPIC), ('tower', tower, TROPIC),
    ('fale', lambda R: fale(R, (4.0, 5.6), (.25, .19, .115), THATCH), TROPIC), ('fale', lambda R: fale(R, (4.6, 7.4), (.24, .075, .05), IRON), TROPIC), ('palagi', lambda R: palagi(R, (.58, .62, .52), (.26, .27, .27)), TROPIC), ('church', church, TROPIC), ('palagi', lambda R: palagi(R, (.30, .46, .47), (.29, .10, .065)), TROPIC),
    ('gabled', lambda R: gabled(R, (8, 2.9, 11), WHITE, RED), NORTH), ('gabled', lambda R: gabled(R, (8.5, 5.4, 12.5), (.60, .60, .57), BLACK), NORTH), ('gabled', lambda R: gabled(R, (7.8, 2.9, 14), RED, STEEL), NORTH), ('gabled', lambda R: gabled(R, (8, 5.4, 10.5), (.50, .40, .19), GREEN), NORTH), ('works', works, NORTH),
    ('hopsnes', hopsnes, HOPSNES), ('hafnarnes', hafnarnes, THORLI), ('trawler', trawler, THORLI), ('canoe', canoe, TROPIC), ('gabled', lambda R: gabled(R, (8, 2.9, 12), (.12, .21, .33), WHITE), NORTH)]

def material(kind, picture):
    """What a surface is made of: its colour comes with the mesh, its grain, wear and dirt from here."""
    mat = bpy.data.materials.new(f'k{kind}'); mat.use_nodes = True; nt = mat.node_tree; nt.nodes.clear(); N, K = nt.nodes.new, nt.links.new
    def op(f, a, b=0.): n = N('ShaderNodeMath'); n.operation = f; [K(v, n.inputs[i]) if hasattr(v, 'node') else setattr(n.inputs[i], 'default_value', v) for i, v in enumerate((a, b))]; return n.outputs[0]
    geo = N('ShaderNodeNewGeometry'); s = N('ShaderNodeSeparateXYZ'); K(geo.outputs['Position'], s.inputs[0]); X, Y, Z = s.outputs; nrm = N('ShaderNodeSeparateXYZ'); K(geo.outputs['True Normal'], nrm.inputs[0]); flat = op('ABSOLUTE', nrm.outputs[1])
    def cloud(sx, sy, sz, detail=4): v = N('ShaderNodeCombineXYZ'); [K(op('MULTIPLY', a, k), v.inputs[i]) for i, (a, k) in enumerate(((X, sx), (Y, sy), (Z, sz)))]; n = N('ShaderNodeTexNoise'); n.inputs['Detail'].default_value = detail; n.inputs['Scale'].default_value = 1; K(v.outputs[0], n.inputs['Vector']); return n.outputs['Fac']
    side = op('ADD', op('MULTIPLY', X, op('GREATER_THAN', flat, .7)), op('MULTIPLY', Y, op('LESS_THAN', flat, .7))); saw = lambda v, w: op('FRACT', op('DIVIDE', v, w)) # along the wall or eave
    wear = op('ADD', .74, op('MULTIPLY', cloud(.6, .6, .6), .32)); streak = op('ADD', .80, op('MULTIPLY', cloud(3.2, 3.2, .22), .38)); dirt = op('SUBTRACT', 1., op('MULTIPLY', op('MAXIMUM', 0., op('SUBTRACT', 1., op('DIVIDE', Z, 1.1))), .35)); tone = op('MULTIPLY', op('MULTIPLY', wear, streak), dirt); height = None
    if kind == BOARDS: q = saw(Z, .22); height = q; tone = op('MULTIPLY', tone, op('SUBTRACT', 1., op('MULTIPLY', op('LESS_THAN', q, .20), .38)))
    if kind == IRON: q = op('ABSOLUTE', op('SINE', op('MULTIPLY', side, math.pi/.26))); height = q; tone = op('MULTIPLY', tone, op('ADD', .74, op('MULTIPLY', q, .34)))
    if kind == PLASTER: tone = op('MULTIPLY', tone, op('ADD', .82, op('MULTIPLY', cloud(9, 9, 9), .36)))
    if kind == THATCH: q = cloud(9, 9, 1.4, 6); height = q; tone = op('MULTIPLY', op('MULTIPLY', wear, op('ADD', .35, op('MULTIPLY', q, 1.4))), op('SUBTRACT', 1., op('MULTIPLY', op('LESS_THAN', saw(Z, .42), .16), .35)))
    if kind == WOOD: tone = op('MULTIPLY', op('MULTIPLY', wear, dirt), op('ADD', .60, op('MULTIPLY', cloud(14, 1.2, 14), .8)))
    if kind == GLASS: tone = op('ADD', .7, op('MULTIPLY', cloud(.9, .9, 1.6, 1), .9))
    c = N('ShaderNodeVertexColor'); c.layer_name = 'tint'; mul = N('ShaderNodeVectorMath'); mul.operation = 'SCALE'; K(c.outputs[0], mul.inputs[0]); K(tone, mul.inputs['Scale']); b = N('ShaderNodeBsdfDiffuse'); K(mul.outputs[0], b.inputs[0])
    if height is not None: bump = N('ShaderNodeBump'); bump.inputs['Distance'].default_value = .05; bump.inputs['Strength'].default_value = .7; K(height, bump.inputs['Height']); K(bump.outputs[0], b.inputs['Normal'])
    o = N('ShaderNodeOutputMaterial'); K(b.outputs[0], o.inputs[0]); t = N('ShaderNodeTexImage'); t.image = picture; nt.nodes.active = t; return mat

if rest and rest[0] == 'join':
    sheet = np.zeros((CELL*ROWS, CELL*COLS, 4), np.float32); models = []
    for i, (name, _, _) in enumerate(BUILT):
        z = np.load(f'{out}/b{i}.npz'); r, c = divmod(i, COLS); sheet[r*CELL:(r+1)*CELL, c*CELL:(c+1)*CELL] = z['picture']; v = z['v'].copy(); v[:, 6] = (v[:, 6]+c)/COLS; v[:, 7] = (1-v[:, 7]+r)/ROWS; models.append((name, v, np.arange(len(v)) if 'ix' not in z else z['ix']))
    save(sheet, rest[1]+'/buildings.png'); write_models(rest[1]+'/buildings.bin', models); sys.exit()
os.makedirs(out, exist_ok=True)
for i in ([int(x) for x in rest[0].split(',')] if rest else range(len(BUILT))):
    name, f, sun = BUILT[i]; sc = studio(SAMPLES); m = f(np.random.default_rng(200+i))
    for k, v in enumerate(m.v): m.v[k] = np.stack([v[:, 0], -v[:, 2], v[:, 1]], 1)
    im = bpy.data.images.new('light', CELL, CELL, float_buffer=True); im.colorspace_settings.name = 'Non-Color'; o = show(m.make(name), *[material(k, im) for k in range(7)]); me = o.data
    w = bpy.data.worlds.new('sky'); sc.world = w; w.use_nodes = True; w.node_tree.nodes['Background'].inputs[0].default_value = (.44, .60, .82, 1)
    if name != 'trawler':
        bpy.ops.mesh.primitive_plane_add(size=300); g = bpy.data.materials.new('ground'); g.use_nodes = True; g.node_tree.nodes['Principled BSDF'].inputs[0].default_value = (.16, .16, .085, 1) if sun == TROPIC else (.09, .085, .06, 1); bpy.context.object.data.materials.append(g)
    l = bpy.data.lights.new('sun', 'SUN'); l.color = (1., .92, .80); l.energy = math.pi*1.74; l.angle = .015; lo = bpy.data.objects.new('sun', l); sc.collection.objects.link(lo); lo.rotation_euler = mathutils.Vector((sun[0], -sun[2], sun[1])).to_track_quat('Z', 'Y').to_euler()
    bpy.ops.object.select_all(action='DESELECT'); o.select_set(True); bpy.context.view_layer.objects.active = o; me.uv_layers.new(name='uv'); bpy.ops.object.mode_set(mode='EDIT'); bpy.ops.mesh.select_all(action='SELECT'); bpy.ops.mesh.remove_doubles(threshold=.0005); bpy.ops.uv.smart_project(angle_limit=math.radians(40), island_margin=.0022, margin_method='ADD', area_weight=0., correct_aspect=False, scale_to_bounds=False); bpy.ops.object.mode_set(mode='OBJECT')
    sc.render.bake.margin = 3; sc.render.bake.use_pass_glossy = False; bpy.ops.object.bake(type='COMBINED'); a = np.empty(CELL*CELL*4, np.float32); im.pixels.foreach_get(a); a = a.reshape(CELL, CELL, 4)[::-1].copy(); a[..., :3] = srgb(a[..., :3]); a[..., 3] = 0
    me = o.data; me.calc_loop_triangles(); n = len(me.loop_triangles); li = np.empty(n*3, int); me.loop_triangles.foreach_get('loops', li); pi = np.empty(n, int); me.loop_triangles.foreach_get('polygon_index', pi); kind = np.empty(len(me.polygons), int); me.polygons.foreach_get('material_index', kind)
    uv = np.empty(len(me.loops)*2, np.float32); me.uv_layers['uv'].data.foreach_get('uv', uv); uv = uv.reshape(-1, 2)[li]; vi = np.empty(len(me.loops), int); me.loops.foreach_get('vertex_index', vi); p = np.empty(len(me.vertices)*3, np.float32); me.vertices.foreach_get('co', p); p = p.reshape(-1, 3)[vi[li]]; fn = np.empty(len(me.polygons)*3, np.float32); me.polygons.foreach_get('normal', fn); fn = np.repeat(fn.reshape(-1, 3)[pi], 3, 0)
    for t in np.nonzero(kind[pi] == GLASS)[0]: # alpha: where the sky is mirrored
        q = uv[t*3:t*3+3]*CELL; lo_, hi_ = np.floor(q.min(0)).astype(int), np.ceil(q.max(0)).astype(int); x, y = np.meshgrid(np.arange(lo_[0], hi_[0]+1), np.arange(lo_[1], hi_[1]+1)); e = lambda a, b: (b[0]-a[0])*(y+.5-a[1])-(b[1]-a[1])*(x+.5-a[0]); s = np.sign(e(q[0], q[1])), np.sign(e(q[1], q[2])), np.sign(e(q[2], q[0])); inn = (np.minimum(np.minimum(*s[:2]), s[2]) >= 0) | (np.maximum(np.maximum(*s[:2]), s[2]) <= 0); x, y = np.clip(x[inn], 0, CELL-1), np.clip(CELL-1-y[inn], 0, CELL-1); a[y, x, 3] = 1
    back = lambda v: np.stack([v[:, 0], v[:, 2], -v[:, 1]], 1); V = np.hstack([back(p), back(fn), uv]).round(5); V, ix = np.unique(V, axis=0, return_inverse=True); np.savez(f'{out}/b{i}.npz', picture=a, v=V, ix=ix.ravel()); save(a[..., :4]*[1, 1, 1, 0]+[0, 0, 0, 1], f'{out}/b{i}.png'); print(f'BUILT {i} {name}: {n} triangles', flush=True)
    # a look at it, from the sea
    if len(rest) > 1:
        sc.cycles.samples = 16; sc.view_settings.view_transform = 'Standard'; co = bpy.data.objects.new('c', bpy.data.cameras.new('c')); sc.collection.objects.link(co); sc.camera = co; r = float(np.abs(p[:, :2]).max()); d = mathutils.Vector((-1, .75, .35)); co.location = d*r*2.6; co.data.lens = 40; co.rotation_euler = (d-mathutils.Vector((0, 0, .10))).to_track_quat('Z', 'Y').to_euler(); sc.render.resolution_x, sc.render.resolution_y = 640, 420; sc.render.filepath = os.path.abspath(f'{out}/look{i}.png'); bpy.ops.render.render(write_still=True)
