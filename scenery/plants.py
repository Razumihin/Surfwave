"""Plants of the four coasts, modelled leaf by leaf and photographed for the game.
Each plant is rendered in Cycles, in the game's own sunlight, from VIEWS directions on the seaward side.
The game shows the picture taken from nearest its camera (app/game/assets/shaders/plants.wesl).

    Blender -b --factory-startup --python scenery/plants.py -- <out folder> [plant numbers, eg 0,3]
    Blender -b --factory-startup --python scenery/plants.py -- <out folder> join app/game/assets/plants.png

Game axes: x inland, y up, z along the shore. Blender: x inland, y = -z, z up."""
import bpy, sys, os, math, numpy as np
CELL, VIEWS, SPREAD, SAMPLES = 384, 8, math.radians(200), 96
SUN = np.array([.52, .565, .64])          # game (.52, .64, -.565)
out, rest = sys.argv[sys.argv.index('--')+1], sys.argv[sys.argv.index('--')+2:]
R = np.random.default_rng(1)
unit = lambda v: v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-9)

class Mesh:
    """Quads with a colour each and a share of light let through."""
    def __init__(s): s.v, s.c = [], []
    def quads(s, q, c, glow=0.):          # q: n x 4 x 3
        q = np.asarray(q, float).reshape(-1, 4, 3); c = np.broadcast_to(np.asarray(c, float), (len(q), 3))
        s.v.append(q); s.c.append(np.hstack([c, np.full((len(q), 1), glow)]))
    def tube(s, path, rad, c, sides=9, rings=0.):
        path = np.asarray(path, float); d = unit(np.gradient(path, axis=0)); a = unit(np.cross(d, [.3, .9, .2])); b = np.cross(d, a)
        t = np.linspace(0, 2*math.pi, sides+1); rad = np.asarray(rad)*(1 + rings*(np.arange(len(path)) % 2))
        p = path[:, None] + rad[:, None, None]*(a[:, None]*np.cos(t)[None, :, None] + b[:, None]*np.sin(t)[None, :, None])
        q = np.stack([p[:-1, :-1], p[:-1, 1:], p[1:, 1:], p[1:, :-1]], 2).reshape(-1, 4, 3); s.quads(q, np.asarray(c)*R.uniform(.75, 1.2, (len(q), 1)))
    def leaves(s, at, along, normal, length, width, c, glow, fold=.25):
        """Leaves as pairs of quads folded at the midrib, pointed at both ends."""
        along = unit(along); side = unit(np.cross(along, normal)); up = np.cross(side, along); L, W = np.broadcast_to(length, len(at))[:, None], np.broadcast_to(width, len(at))[:, None]
        tip, mid = at + along*L - up*L*.12, at + along*L*.45
        for k in (-1, 1): s.quads(np.stack([at, mid + side*k*W/2 + up*W*fold, tip, mid], 1), c, glow)
    def make(s):
        v = np.concatenate(s.v); c = np.concatenate(s.c); n = len(v); m = bpy.data.meshes.new('plant'); m.vertices.add(n*4); m.vertices.foreach_set('co', v.ravel())
        m.loops.add(n*4); m.loops.foreach_set('vertex_index', np.arange(n*4)); m.polygons.add(n); m.polygons.foreach_set('loop_start', np.arange(n)*4)
        a = m.color_attributes.new('tint', 'FLOAT_COLOR', 'CORNER'); a.data.foreach_set('color', np.repeat(c, 4, 0).ravel()); m.update(calc_edges=True); return m

def branch(m, a, b, r0, r1, c, sag=0., n=9, wild=.05):
    t = np.linspace(0, 1, n)[:, None]; L = np.linalg.norm(np.subtract(b, a)); p = np.asarray(a)*(1-t) + np.asarray(b)*t + [[0, 0, 1]]*(np.sin(t*math.pi)*sag*L)
    p[1:-1] += R.normal(0, wild*L/3, (n-2, 3)); p[1:-1] = (p[:-2] + 2*p[1:-1] + p[2:])/4; m.tube(p, np.linspace(r0, r1, n), c); return p

def broad(kind):
    """Spreading trees: 0 kamani, dense and dark; 1 monkeypod, a wide umbrella; 2 sea grape / hau, low and ragged;
    3 banyan and 4 breadfruit, the tall round crowns of a wet jungle."""
    m = Mesh(); bark = [.17, .135, .10]
    H, W, base, lobes, leaves, size = [(10, 5.4, .13, 38, 1400, .20), (10.5, 7.4, .30, 42, 1250, .17), (7.6, 5.2, .04, 32, 1000, .24), (13, 5.0, .10, 46, 1100, .22), (11, 4.2, .10, 34, 1000, .34)][kind]
    tint = np.array([[.036, .080, .018], [.075, .120, .026], [.060, .105, .024], [.050, .098, .022], [.080, .135, .030]][kind])
    fork = np.array([R.normal(0, .3), R.normal(0, .3), H*base*.9 + .8]); branch(m, [0, 0, -.5], fork, H*.036, H*.027, bark, n=7)
    for k in range(lobes):
        a, u = k*2.39996 + R.uniform(-.3, .3), math.sqrt((k+.5)/lobes); top = H*(1 - [.42, .22, .42, .66, .70][kind]*u**2.2)*R.uniform(.68, 1.0)
        c = np.array([math.cos(a)*u*W*.84, math.sin(a)*u*W*.84, top - H*.10])*[*[R.uniform(.82, 1.12)]*2, 1]; s = np.array([1.65, 1.65, [1., .62, 1., 1.35, 1.3][kind]])*R.uniform(.7, 1.2)*W/5
        limb = fork + (c-fork)*[.5, .5, .35]; branch(m, fork, limb, H*.017, H*.009, bark, .05); branch(m, limb, c, H*.009, H*.003, bark, .06)
        for _ in range(5): branch(m, c - [0, 0, s[2]*.5], c + unit(R.normal(size=3))*s*.8, .035, .010, bark, n=5)
        n = leaves; d = unit(R.normal(size=(n, 3))); d[:, 2] = np.abs(d[:, 2])*np.where(R.random(n) < .78, 1, -.7); clump = R.integers(0, 60, n); cc = unit(R.normal(size=(60, 3))); d = unit(d*.55 + cc[clump]*[1, 1, .8]*.75)
        p = c + d*s*(R.random((n, 1))**.30)*R.uniform(.82, 1.12, 60)[clump][:, None]; out_ = unit(d + [0, 0, .5] + R.normal(0, .45, (n, 3)))
        age = R.random((n, 1)); col = tint*R.uniform(.7, 1.3, (n, 1))*(1 + .35*(R.random(60)[clump][:, None]-.5)); col = np.where(age > .975, [.24, .15, .03], np.where(age > .82, col*[1.7, 1.45, 1.2], col))
        m.leaves(p, np.cross(out_, R.normal(size=(n, 3))), out_, size*R.uniform(.7, 1.3, n), size*.62*R.uniform(.7, 1.2, n), col, .40)
    return m, H*1.05, W*2.35

def ironwood(kind):
    """Casuarina: a tall airy cone of drooping needles, common all along this shore."""
    m = Mesh(); H = [17., 14.][kind]; bark = [.15, .115, .09]; trunk = branch(m, [0, 0, -.5], [R.normal(0, .5), R.normal(0, .5), H*.97], H*.018, .02, bark, n=16, wild=.02)
    for k in range(150):
        t = .14 + .84*((k+.5)/150)**.9; foot = trunk[0] + (trunk[-1]-trunk[0])*t; foot[:2] = [np.interp(foot[2], trunk[:, 2], trunk[:, i]) for i in (0, 1)]; a = k*2.39996 + R.uniform(-.4, .4)
        long = H*.25*(1.02-t)**.85*R.uniform(.45, 1.35); tip = foot + [math.cos(a)*long, math.sin(a)*long, long*(.15+.75*t)]; p = branch(m, foot, tip, .012+.055*(1-t), .006, bark, .08, n=7)
        n = int(90 + 300*(1-t)); u = R.random(n)**.7; at = np.stack([np.interp(u*6, range(7), p[:, i]) for i in range(3)], 1) + R.normal(0, .03+.05*long, (n, 3)); fall = unit(np.stack([math.cos(a)+R.normal(0, .8, n), math.sin(a)+R.normal(0, .8, n), R.uniform(-1.6, .7, n)], 1))
        m.leaves(at, fall, R.normal(size=(n, 3)), R.uniform(.28, .62, n), R.uniform(.018, .036, n), np.array([.082, .110, .048])*R.uniform(.6, 1.45, (n, 1)), .25)
    return m, H*1.03, H*.52

def palm(kind):
    """Coconut palms, leaning to the sea, fronds from upright spear to hanging brown."""
    m = Mesh(); H, lean = [(12.5, -2.6), (9.2, -1.0), (15.0, -3.4)][kind]; t = np.linspace(0, 1, 70); path = np.stack([lean*t**1.6 + .25*np.sin(t*4), [-.5, .8, 1.2][kind]*t**1.4, H*t - .4*(1-t)], 1)
    m.tube(path, .15 - .055*t + .13*np.exp(-t*16), [.21, .18, .145], 11, .06); head = path[-1]
    for k in range(9): a = k*2.4; b = head + [math.cos(a)*.24, math.sin(a)*.24, -.28-.1*(k % 3)]; o = np.linspace(-math.pi/2, math.pi/2, 7); m.tube(b + np.stack([o*0, o*0, np.sin(o)*.16], 1), np.maximum(np.cos(o), .02)*.125, [.10, .115, .03] if k % 3 else [.17, .10, .04], 8)
    N = 27
    for k in range(N):
        age = k/(N-1); yaw = k*2.39996 + R.uniform(-.15, .15); pitch = 1.42 - 2.25*age**.9 + R.uniform(-.1, .1); long = R.uniform(3.9, 4.8)*(.72 if k < 2 else 1); d = np.array([math.cos(yaw), math.sin(yaw), 0.]); side = np.array([-d[1], d[0], 0.])
        n = 46; p = [head.copy()]; dirs = []
        for i in range(n): w = d*math.cos(pitch) + np.array([0, 0, 1.])*math.sin(pitch) + np.array([.10, -.08, 0])*i/n; dirs.append(unit(w)); p.append(p[-1] + dirs[-1]*long/n); pitch -= (.018 + .038*i/n)*(1.15 if age > .2 else .75)
        p, dirs = np.array(p), np.array(dirs+[dirs[-1]]); green = np.array([.075, .145, .028])*(1.25-.5*age); col = green if age < .86 else np.array([.25, .175, .075]); m.tube(p, np.linspace(.030, .006, n+1), [.17, .19, .06] if age < .86 else [.22, .15, .08], 5)
        i = np.arange(5, n+1); u = i/n; L = .98*np.sin(np.clip(u*.92+.06, 0, 1)*math.pi)**.55
        for q in (-1, 1):
            for half in (0, .5):
                at = p[i] - dirs[i]*half*long/n; up = np.cross(np.broadcast_to(side, dirs[i].shape)*q, dirs[i])*q; a = dirs[i]*.62 + side*q*1.0 + up*.18 + [0, 0, -.42-.55*age] + R.normal(0, .07, (len(i), 3))
                m.leaves(at, a, up, L*R.uniform(.85, 1.1, len(i)), .050, col*R.uniform(.75, 1.3, (len(i), 1)), .45, .35)
    return m, H + 3.4, 11.5

def scrub(kind):
    """Beach naupaka: bright mounds at the edge of the sand."""
    m = Mesh(); W = 2.6
    for k in range(26):
        a, u = k*2.39996, math.sqrt((k+.5)/26); c = np.array([math.cos(a)*u*W*.8, math.sin(a)*u*W*.85, .35 + .95*(1-u**2)*R.uniform(.7, 1.15)]); branch(m, [c[0]*.4, c[1]*.4, -.1], c, .03, .012, [.18, .14, .10], n=5)
        n = 900; d = unit(R.normal(size=(n, 3))); d[:, 2] = np.abs(d[:, 2])*np.where(R.random(n) < .8, 1, -.8); p = c + d*[.72, .72, .50]*R.random((n, 1))**.3; o = unit(d + [0, 0, .8] + R.normal(0, .4, (n, 3)))
        m.leaves(p, d + [0, 0, .5] + R.normal(0, .5, (n, 3)), o, R.uniform(.09, .17, n), R.uniform(.045, .07, n), np.array([.090, .165, .036])*R.uniform(.7, 1.35, (n, 1)), .35)
    return m, 2.3, 6.4

def under(kind):
    """What fills the gaps in a jungle: wild banana, ferns, broad-leaved shrubs."""
    m = Mesh(); bark = [.12, .11, .06]
    for k in range(5):
        a = k*2.4+R.uniform(-.4, .4); foot = np.array([math.cos(a)*1.5*(k > 0), math.sin(a)*1.7*(k > 0), 0]); H = R.uniform(1.6, 2.7); branch(m, foot-[0, 0, .2], foot+[0, 0, H], .11, .07, [.13, .15, .06], n=5, wild=.01)
        for q in range(9):
            b = q*2.4+R.uniform(-.3, .3); L = R.uniform(1.4, 2.1); d = np.array([math.cos(b), math.sin(b), 0]); s = np.linspace(0, 1, 13); rise = R.uniform(.5, 1.25); p = foot+[0, 0, H]+d*(s*L*.85)[:, None]+[0, 0, 1]*((rise*s-1.35*s**2)*L*.8)[:, None]; w = .26*np.sin(np.clip(s*.95+.05, 0, 1)*math.pi)**.6; side = np.array([-d[1], d[0], 0]); c = np.array([.095, .165, .032])*R.uniform(.7, 1.25) if q < 8 else np.array([.22, .15, .06])
            for e in (-1, 1): edge = p+side*(w*e)[:, None]+[0, 0, 1]*(w*.35)[:, None]; m.quads(np.stack([p[:-1], edge[:-1]*.8+edge[1:]*.2, edge[1:], p[1:]], 1), c*R.uniform(.8, 1.2, (12, 1)), .45)
    for k in range(34):
        a, u = k*2.39996, math.sqrt((k+.5)/34); c = np.array([math.cos(a)*u*2.7, math.sin(a)*u*2.7, .35+1.0*R.random()*(1.1-u)]); n = 260; d = unit(R.normal(size=(n, 3))); d[:, 2] = np.abs(d[:, 2]); big = R.uniform(.10, .26); col = [[.045, .095, .022], [.080, .140, .030], [.035, .075, .024]][k % 3]
        m.leaves(c+d*[.6, .6, .55]*R.random((n, 1))**.4, d+[0, 0, .3]+R.normal(0, .4, (n, 3)), unit(d+[0, 0, .8]+R.normal(0, .3, (n, 3))), big*R.uniform(.7, 1.3, n), big*.45*R.uniform(.7, 1.2, n), np.array(col)*R.uniform(.65, 1.35, (n, 1)), .4)
    return m, 4.3, 6.8

def lyme(kind):
    """Lyme grass in winter: straw-coloured tufts on black sand and at the edge of the lava."""
    m = Mesh()
    for k in range(17):
        a, u = k*2.39996, math.sqrt((k+.5)/17); c = np.array([math.cos(a)*u*.95, math.sin(a)*u*.95, 0]); n = 170; b = R.uniform(0, 6.3, n); lean = R.uniform(.05, .75, n); H = R.uniform(.35, .85, n)*(1.1-.4*u); d = np.stack([np.cos(b), np.sin(b), b*0], 1)+[.35, .25, 0]; s = np.linspace(0, 1, 5); foot = c+R.normal(0, .13, (n, 3))*[1, 1, 0]
        p = foot[:, None]+d[:, None]*(lean*H)[:, None, None]*(s**1.8)[None, :, None]+np.array([0, 0, 1.])*(H[:, None]*(s-.28*lean[:, None]*s**2.5))[..., None]; w = np.array([.007, .008, .007, .005, .001]); side = np.stack([-np.sin(b), np.cos(b), b*0], 1)[:, None]*w[None, :, None]*1.5; col = np.where(R.random((n, 1)) < .75, [.36, .29, .15], [.17, .19, .075])*R.uniform(.6, 1.2, (n, 1))
        for i in range(4): m.quads(np.stack([p[:, i]-side[:, i], p[:, i]+side[:, i], p[:, i+1]+side[:, i+1], p[:, i+1]-side[:, i+1]], 1), col*(.55+.15*i), .3)
    return m, 1.0, 2.6

PLANTS = [(palm, 0), (palm, 1), (palm, 2), (broad, 0), (broad, 1), (broad, 2), (ironwood, 0), (ironwood, 1), (scrub, 0), (broad, 3), (broad, 4), (under, 0), (lyme, 0)]

def join(target):
    sheet = np.zeros((CELL*len(PLANTS), CELL*VIEWS, 4), np.float32); im = None
    for i in range(len(PLANTS)):
        for v in range(VIEWS):
            im = bpy.data.images.load(f'{out}/p{i}_{v}.png'); a = np.empty(CELL*CELL*4, np.float32); im.pixels.foreach_get(a); a = a.reshape(CELL, CELL, 4); y = (len(PLANTS)-1-i)*CELL; sheet[y:y+CELL, v*CELL:(v+1)*CELL] = a; bpy.data.images.remove(im)
    # spread leaf colour into the clear parts, or smaller copies get dark rims
    a = sheet[..., 3:]; col, w = sheet[..., :3]*a, a.copy()
    for k in range(5):
        s = 2**k; c2, w2 = col.copy(), w.copy()
        for ax, st in ((0, s), (0, -s), (1, s), (1, -s)): c2 += np.roll(col, st, ax); w2 += np.roll(w, st, ax)
        full = w > .02; col = np.where(full, col, c2*.2); w = np.where(full, w, w2*.2)
    sheet[..., :3] = np.where(a > .5, sheet[..., :3], np.clip(col/np.maximum(w, 1e-4), 0, 1))
    o = bpy.data.images.new('sheet', CELL*VIEWS, CELL*len(PLANTS), alpha=True); o.pixels.foreach_set(sheet.ravel()); o.filepath_raw = target; o.file_format = 'PNG'; o.save(); print('joined', target)

if rest and rest[0] == 'join': join(os.path.abspath(rest[1])); sys.exit()
os.makedirs(out, exist_ok=True); bpy.ops.wm.read_factory_settings(use_empty=True); sc = bpy.context.scene
sc.render.engine = 'CYCLES'; sc.cycles.samples = SAMPLES; sc.cycles.use_denoising = False; sc.cycles.max_bounces = 6; sc.render.film_transparent = True; sc.render.resolution_x = sc.render.resolution_y = CELL
sc.view_settings.view_transform = 'Standard'; sc.render.image_settings.file_format = 'PNG'; sc.render.image_settings.color_mode = 'RGBA'; sc.render.use_persistent_data = True
try:
    pf = bpy.context.preferences.addons['cycles'].preferences; pf.compute_device_type = 'METAL'; pf.get_devices(); [setattr(d, 'use', True) for d in pf.devices]; sc.cycles.device = 'GPU'
except Exception as e: print('CPU:', e)
w = bpy.data.worlds.new('sky'); sc.world = w; w.use_nodes = True; nt = w.node_tree; bg = nt.nodes['Background']; g = nt.nodes.new('ShaderNodeTexCoord'); sx = nt.nodes.new('ShaderNodeSeparateXYZ'); cr = nt.nodes.new('ShaderNodeValToRGB')
nt.links.new(g.outputs['Generated'], sx.inputs[0]); nt.links.new(sx.outputs[2], cr.inputs[0]); nt.links.new(cr.outputs[0], bg.inputs[0]) # sand-coloured light from below
cr.color_ramp.elements[0].position, cr.color_ramp.elements[0].color = 0., (.20, .19, .13, 1); cr.color_ramp.elements[1].position, cr.color_ramp.elements[1].color = .08, (.44, .60, .82, 1)
l = bpy.data.lights.new('sun', 'SUN'); l.energy = 1; l.color = (1, 1, 1); l.angle = .01; l.use_nodes = False; lo = bpy.data.objects.new('sun', l); sc.collection.objects.link(lo); import mathutils
l.color = (1.0, .92, .80); l.energy = math.pi*1.74; lo.rotation_euler = mathutils.Vector(SUN).to_track_quat('Z', 'Y').to_euler()
mat = bpy.data.materials.new('leaf'); mat.use_nodes = True; nt = mat.node_tree; nt.nodes.clear(); N = nt.nodes.new; at = N('ShaderNodeVertexColor'); at.layer_name = 'tint'; di, tr, gl, mx, m2, o = N('ShaderNodeBsdfDiffuse'), N('ShaderNodeBsdfTranslucent'), N('ShaderNodeBsdfGlossy'), N('ShaderNodeMixShader'), N('ShaderNodeMixShader'), N('ShaderNodeOutputMaterial')
warm = N('ShaderNodeMix'); warm.data_type = 'RGBA'; warm.blend_type = 'MULTIPLY'; warm.inputs[0].default_value = 1; warm.inputs[7].default_value = (2.0, 2.2, .8, 1); gl.inputs['Roughness'].default_value = .42; gl.inputs['Color'].default_value = (.9, .95, 1, 1); m2.inputs[0].default_value = .045
K = nt.links.new; K(at.outputs[0], di.inputs[0]); K(at.outputs[0], warm.inputs[6]); K(warm.outputs[2], tr.inputs[0]); K(at.outputs[1], mx.inputs[0]); K(di.outputs[0], mx.inputs[1]); K(tr.outputs[0], mx.inputs[2]); K(mx.outputs[0], m2.inputs[1]); K(gl.outputs[0], m2.inputs[2]); K(m2.outputs[0], o.inputs[0])
cam = bpy.data.cameras.new('cam'); cam.type = 'ORTHO'; co = bpy.data.objects.new('cam', cam); sc.collection.objects.link(co); sc.camera = co; cam.clip_end = 200
for i in ([int(x) for x in rest[0].split(',')] if rest else range(len(PLANTS))):
    lo.rotation_euler = mathutils.Vector((-.80, .20, .40) if PLANTS[i][0] is lyme else SUN).to_track_quat('Z', 'Y').to_euler() # Iceland has its own sun
    R = np.random.default_rng(40+i); f, k = PLANTS[i]; m, tall, wide = f(k); size = max(tall, wide); me = m.make(); me.materials.append(mat); ob = bpy.data.objects.new('plant', me); sc.collection.objects.link(ob)
    print(f'PLANT {i} {f.__name__} {k}: {len(me.polygons)} faces, picture {size:.1f} m square', flush=True); cam.ortho_scale = size
    for v in range(VIEWS):
        a = math.pi + SPREAD*((v+.5)/VIEWS - .5)  # where the camera stands, as atan2(z, x) in the game
        d = mathutils.Vector((math.cos(a), -math.sin(a), .0)); co.location = d*60 + mathutils.Vector((0, 0, size/2)); co.rotation_euler = d.to_track_quat('Z', 'Y').to_euler(); sc.render.filepath = f'{os.path.abspath(out)}/p{i}_{v}.png'; bpy.ops.render.render(write_still=True)
    bpy.data.objects.remove(ob); bpy.data.meshes.remove(me)
