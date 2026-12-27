"""What the coast is made of, seen from straight above: sand, grass, forest floor, boulders, moss, broken lava and
bare rock are modelled piece by piece on a square that repeats, and photographed as colour, height, slope and shade.

    Blender -b --factory-startup --python scenery/ground.py -- <work folder> [numbers, eg 0,3]
    Blender -b --factory-startup --python scenery/ground.py -- <work folder> join app/game/assets

LAYERS in land.wesl lists the same materials with the size of their squares."""
import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from kit import *
SIZE = 1024
out, rest = ARGS[0], ARGS[1:]

def around(m, v, f, c, T, reach):
    """Add a piece, again on the far side where it sticks out."""
    x, y = v[:, 0], v[:, 1]
    for i in (-1, 0, 1):
        for j in (-1, 0, 1):
            if (i or j) and (x.max()+i*T < -reach or x.min()+i*T > T+reach or y.max()+j*T < -reach or y.min()+j*T > T+reach): continue
            m.add(v+[i*T, j*T, 0], f, c)
def wrap(q, T):
    """The same for many small ones at once (n x 4 x 3): those near an edge again on the other side."""
    r = [q]
    for i in (-1, 0, 1):
        for j in (-1, 0, 1):
            if i or j: p = q+[i*T, j*T, 0]; c = p.mean(1); ok = (c[:, 0] > -.4) & (c[:, 0] < T+.4) & (c[:, 1] > -.4) & (c[:, 1] < T+.4); r.append((p, ok))
    return [np.arange(len(q))]+[np.nonzero(ok)[0] for _, ok in r[1:]], np.concatenate([q]+[p[ok] for p, ok in r[1:]])
def field(m, T, n, height, colour):
    """A sheet: height and colour are functions of points in the square, in cells of 0..1."""
    g = np.linspace(-.02, 1.02, n+1); x, y = np.meshgrid(g, g, indexing='ij'); p = np.stack([x, y], -1); h = height(p); v = np.concatenate([p*T, h[..., None]], -1).reshape(-1, 3)
    i = np.arange((n+1)**2).reshape(n+1, n+1); f = np.stack([i[:-1, :-1], i[1:, :-1], i[1:, 1:], i[:-1, 1:]], -1).reshape(-1, 4); q = (p[:-1, :-1]+p[1:, 1:])/2; hh = (h[:-1, :-1]+h[1:, 1:])/2; m.add(v, f, colour(q, hh).reshape(-1, 3))
def leaves(m, at, along, length, width, c, T, rise=.3, bend=.5):
    """Blades: two quads each, bending over."""
    along = unit(along*[1, 1, 0]); side = np.stack([-along[:, 1], along[:, 0], along[:, 0]*0], 1)*width[:, None]/2; up = np.array([0, 0, 1.]); L = length[:, None]
    a, b, t = at, at+along*L*.5+up*L*rise, at+along*L+up*L*rise*(1-bend)
    for q, k in ((np.stack([a-side*.6, a+side*.6, b+side, b-side], 1), .85), (np.stack([b-side, b+side, t+side*.12, t-side*.12], 1), 1.1)): ix, w = wrap(q, T); m.quads(w, (c*k)[np.concatenate(ix)])
def pile(m, T, sizes, sharp, colour, R, flat=.75, gap=.82, fine=3):
    """Stones from large to small, each where it finds room; the small ones lie deeper."""
    done = np.empty((0, 3)); k = 0
    for r in sizes:
        for _ in range(30):
            p = R.random(2)*T; d = np.abs(done[:, :2]-p); d = np.hypot(*np.minimum(d, T-d).T)
            if np.all(d > gap*(done[:, 2]+r)): break
        else: continue
        done = np.vstack([done, [*p, r]]); k += 1; b, f = ball(fine if r > .12 else 2); a = R.uniform(0, 7); c, s = math.cos(a), math.sin(a)
        v = stone(b, int(R.integers(1e6)), sharp, .10+.12*sharp)*[r*1.12, r*.92, r*flat]; v = v @ np.array([[c, s, 0], [-s, c, 0], [0, 0, 1]]) + [*p, .25*r-.06]
        tone = colour(R)*(1+.35*np.clip(fbm(v[f].mean(1)*9, 3, k), -1, 1)[:, None]); around(m, v, f, tone, T, .1)
    print(k, 'stones')

def sand(R, T=3.):
    """Coarse coral sand, trodden and blown smooth again, with crumbs of shell and coral."""
    m = Mesh(); pits = np.concatenate([R.random((70, 2)), R.uniform(.03, .075, (70, 1)), R.uniform(.3, 1, (70, 1)), R.uniform(0, 3.2, (70, 1))], 1)
    def h(p):
        z = .035*fbm(p*4, 4, 3, 4) + .006*fbm(p*40, 2, 5, 40)
        for x, y, r, k, a in pits: d = np.mod(p-[x, y]+.5, 1)-.5; u, v = d[..., 0]*math.cos(a)+d[..., 1]*math.sin(a), d[..., 1]*math.cos(a)-d[..., 0]*math.sin(a); q = np.hypot(u, v*1.9)/r; z = z + .030*k*(-np.exp(-q**2*2.2)+.45*np.exp(-(q-1.25)**2*9))
        return z
    def c(p, z): g = R.random(p.shape[:-1]); return np.array([.60, .50, .355])*(.90 + .22*g + .30*fbm(p*7, 3, 8, 7))[..., None]*np.where(g > .985, .45, 1.)[..., None]
    field(m, T, 900, h, c)
    for k in range(520): r = R.uniform(.004, .014)*(3 if k < 14 else 1); b, f = ball(1); p = R.random(2)*T; around(m, stone(b, k, 1)*[r, r*.7, r*.5]+[*p, h(p[None]/T)[0]+r*.2], f, [.72, .68, .60] if R.random() < .6 else [.16, .12, .09], T, .05)
    return m, T
def grass(R, T=3.):
    """Short salty turf with dry blades in it."""
    m = Mesh(); field(m, T, 200, lambda p: .03*fbm(p*5, 3, 2, 5), lambda p, z: np.array([.075, .062, .032])*(1+.8*fbm(p*11, 3, 4, 11))[..., None]); n = 95000; at = np.hstack([R.random((n, 2))*T, np.zeros((n, 1))])
    q = at[:, :2]/T; lush = np.clip(.55+1.1*fbm(q*4, 4, 7, 4), 0, 1); keep = R.random(n) < .30+.75*lush; at, lush = at[keep], lush[keep]; n = len(at); a = R.uniform(0, 6.3, n); g = R.random((n, 1))
    c = np.array([.150, .150, .058])*(1-lush[:, None]) + np.array([.066, .128, .026])*lush[:, None]; c = np.where(g > .90, [.30, .24, .11], c)*R.uniform(.6, 1.4, (n, 1))
    leaves(m, at, np.stack([np.cos(a), np.sin(a), a*0], 1), R.uniform(.03, .085, n)*(.6+.8*lush), R.uniform(.004, .008, n), c, T, .9); return m, T
def litter(R, T=5.):
    """Forest floor: dead leaves in the dark, ferns and broad young leaves over them."""
    m = Mesh(); field(m, T, 200, lambda p: .08*fbm(p*4, 4, 2, 4), lambda p, z: np.array([.030, .021, .012])*(1+.8*fbm(p*11, 3, 4, 11))[..., None]); n = 9000; at = np.hstack([R.random((n, 2))*T, R.uniform(.02, .06, (n, 1))]); a = R.uniform(0, 6.3, n)
    leaves(m, at, np.stack([np.cos(a), np.sin(a), a*0], 1), R.uniform(.06, .16, n), R.uniform(.03, .07, n), np.array([[.10, .058, .024], [.055, .038, .018], [.14, .10, .045], [.05, .07, .02]])[R.integers(0, 4, n)]*R.uniform(.5, 1.2, (n, 1)), T, .1)
    for k in range(1300):
        q = R.random(2); 
        if fbm(q[None]*3, 3, 6, 3)[0] < -.22: continue
        big = R.uniform(.12, .42); n = int(R.integers(7, 15)); a = np.arange(n)*2.4+R.uniform(0, 6); z = R.uniform(.05, .30); c = np.array([[.030, .085, .018], [.055, .120, .024], [.022, .062, .020]])[k % 3]*R.uniform(.7, 1.3); L = big*R.uniform(.7, 1.1, n)
        leaves(m, np.tile([*(q*T), z], (n, 1)), np.stack([np.cos(a), np.sin(a), a*0], 1), L, L*(.42 if k % 3 else .2), np.tile(c, (n, 1))*R.uniform(.75, 1.25, (n, 1)), T, .35, .9)
    return m, T
def cobbles(R, T=6.):
    """The point at Thorlakshofn: dark stones rounded by the sea, a few pale ones, gravel between."""
    m = Mesh(); field(m, T, 700, lambda p: -.10+.05*fbm(p*5, 5, 2, 5)+.02*fbm(p*60, 2, 3, 60), lambda p, z: np.array([.050, .047, .044])*(.7+.8*R.random(p.shape[:-1]))[..., None])
    tone = lambda R: np.array([1.03, 1., .96])*(R.uniform(.030, .085) if R.random() < .9 else R.uniform(.12, .24))
    pile(m, T, np.concatenate([np.sort(R.uniform(.16, .46, 90))[::-1], np.sort(.05+.13*R.random(2600)**2)[::-1]]), .0, tone, R); return m, T
def moss(R, T=6.):
    """Woolly fringe moss, grey-green, over the lumps and holes of an old lava field."""
    m = Mesh(); rough = lambda p: .42*ridged(p*4, 4, 3, 4)+.10*fbm(p*14, 3, 5, 14)
    field(m, T, 800, lambda p: rough(p)-.03, lambda p, z: np.array([.044, .038, .034])*(.6+.9*R.random(p.shape[:-1])+.8*fbm(p*20, 3, 6, 20))[..., None])
    b, f = ball(2); n = 5200; at = R.random((n, 2)); e = .004; z = rough(at); slope = np.hypot(rough(at+[e, 0])-z, rough(at+[0, e])-z)/(e*T); wool = fbm(at*3, 4, 9, 3)
    for k in range(n):
        if slope[k]*.55 > .62+.9*wool[k]+R.uniform(-.15, .15): continue
        r = R.uniform(.05, .15); v = b*(1+.30*fbm(b*3.1+k, 3, k)[:, None])*[r*1.25, r*1.25, r*.55]+[*(at[k]*T), z[k]-.01]; top = np.clip(b[f].mean(1)[:, 2:], 0, 1); base = np.array([.205, .195, .130]) if wool[k]+R.normal(0, .18) > -.02 else np.array([.135, .130, .055]); c = base*(.35+.65*top**.6)*R.uniform(.7, 1.25)*(1+.5*(R.random((len(f), 1))-.5)); around(m, v, f, c, T, .1)
    return m, T
def rubble(R, T=8.):
    """Lava broken into blocks, along the shelf at Hopsnes."""
    m = Mesh(); field(m, T, 500, lambda p: -.18+.10*fbm(p*7, 5, 2, 7), lambda p, z: np.array([.022, .020, .019])*(.7+.7*R.random(p.shape[:-1]))[..., None]); tone = lambda R: np.array([1.06, 1., .94])*R.uniform(.026, .066)
    pile(m, T, np.concatenate([np.sort(R.uniform(.35, .85, 70))[::-1], np.sort(.08+.26*R.random(1500)**2)[::-1]]), 1., tone, R, .62, .74, 4); return m, T
def rock(R, T=4.):
    """The face of a block of basalt: cracks, broken steps, holes left by gas."""
    m = Mesh(); seeds = np.hstack([R.random((34, 2)), R.uniform(0, .05, (34, 1))]); pits = lambda p: np.minimum(0, noise(p*46, 11, 46)+.22)*.10
    def h(p):
        w = p+.05*np.stack([fbm(p*4, 3, 1, 4), fbm(p*4, 3, 2, 4)], -1); s = 2.2*fbm(w*3, 5, 3, 3); near = np.full((2,)+p.shape[:-1], 9.)
        for q in seeds: d = np.mod(w-q[:2]+.5, 1)-.5; d = np.hypot(d[..., 0], d[..., 1])-q[2]; near[1] = np.minimum(near[1], np.maximum(near[0], d)); near[0] = np.minimum(near[0], d) # blocks between straight cracks
        return .09*s+.08*np.floor(s*3)/3 - .09*np.exp(-(near[1]-near[0])*70)*step(-.25, .2, fbm(p*3, 2, 31, 3)) + pits(p) + .035*fbm(p*24, 4, 5, 24)
    field(m, T, 1000, h, lambda p, z: (np.array([.060, .055, .051])*(1+.7*fbm(p*5, 4, 21, 5)+.35*(R.random(p.shape[:-1])-.5))[..., None] + np.array([.045, .045, .036])*step(.10, .60, fbm(p*9, 4, 22, 9))[..., None])); return m, T
GROUND = [sand, grass, litter, cobbles, moss, rubble, rock]

if rest and rest[0] == 'join':
    a = np.concatenate([np.concatenate([srgb(pixels(f'{out}/g{i}_colour.exr')[..., :3]), pixels(f'{out}/g{i}_height.exr')[..., :1]], -1) for i in range(len(GROUND))])
    b = np.concatenate([np.concatenate([pixels(f'{out}/g{i}_slope.exr')[..., :2], pixels(f'{out}/g{i}_shade.exr')[..., :1], np.ones((SIZE, SIZE, 1))], -1) for i in range(len(GROUND))])
    save(a, rest[1]+'/ground.png'); save(b, rest[1]+'/ground_shape.png'); sys.exit()
os.makedirs(out, exist_ok=True)
for i in ([int(x) for x in rest[0].split(',')] if rest else range(len(GROUND))):
    sc = studio(48); m, T = GROUND[i](np.random.default_rng(70+i)); me = m.make('ground', i in (3, 4)); z = np.concatenate(m.v)[:, 2]; lo, hi = np.percentile(z, 1), np.percentile(z, 99.7); print(f'GROUND {i} {GROUND[i].__name__}: {len(me.polygons)} faces, {T} m square, {lo:.2f}..{hi:.2f}', flush=True)
    cam = bpy.data.cameras.new('cam'); cam.type = 'ORTHO'; cam.ortho_scale = T; co = bpy.data.objects.new('cam', cam); co.location = (T/2, T/2, 20); sc.collection.objects.link(co); sc.camera = co
    sc.render.resolution_x = sc.render.resolution_y = SIZE; sc.render.image_settings.file_format = 'OPEN_EXR'; sc.render.image_settings.color_depth = '32'
    mat = bpy.data.materials.new('all'); mat.use_nodes = True; nt = mat.node_tree; nt.nodes.clear(); N, K = nt.nodes.new, nt.links.new; em, o = N('ShaderNodeEmission'), N('ShaderNodeOutputMaterial'); K(em.outputs[0], o.inputs[0])
    col = N('ShaderNodeVertexColor'); col.layer_name = 'tint'; geo = N('ShaderNodeNewGeometry'); half = N('ShaderNodeVectorMath'); half.operation = 'MULTIPLY_ADD'; half.inputs[1].default_value = half.inputs[2].default_value = (.5, .5, .5); K(geo.outputs['Normal'], half.inputs[0])
    sep = N('ShaderNodeSeparateXYZ'); K(geo.outputs['Position'], sep.inputs[0]); mr = N('ShaderNodeMapRange'); mr.inputs[1].default_value, mr.inputs[2].default_value = lo, hi; K(sep.outputs[2], mr.inputs[0]); ao = N('ShaderNodeAmbientOcclusion'); ao.samples = 8; ao.inputs['Distance'].default_value = .5; show(me, mat)
    for name, s in (('colour', col.outputs[0]), ('height', mr.outputs[0]), ('slope', half.outputs[0]), ('shade', ao.outputs['AO'])): K(s, em.inputs[0]); sc.render.filepath = f'{os.path.abspath(out)}/g{i}_{name}.exr'; bpy.ops.render.render(write_still=True)
