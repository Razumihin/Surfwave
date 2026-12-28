"""Shared by ground.py, rocks.py and buildings.py: noise, stones, meshes with a colour per corner, Cycles."""
import bpy, math, os, sys, numpy as np
ARGS = sys.argv[sys.argv.index('--')+1:] if '--' in sys.argv else []
unit = lambda v: v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-9)
step = lambda a, b, x: (lambda t: t*t*(3-2*t))(np.clip((np.asarray(x, float)-a)/(b-a), 0, 1))

def _hash(i, seed):
    h = np.full(i.shape[:-1], seed*0x9E3779B1 & 0xFFFFFFFF, np.uint64)
    for k in range(i.shape[-1]): h = ((h ^ (i[..., k].astype(np.int64) & 0xFFFFFFFF).astype(np.uint64))*np.uint64(0x85EBCA77)) & np.uint64(0xFFFFFFFF); h ^= h >> np.uint64(13)
    h = (h*np.uint64(0xC2B2AE3D)) & np.uint64(0xFFFFFFFF); return (h ^ (h >> np.uint64(16))).astype(float)/2**32
def noise(p, seed=0, tile=0):
    """Gradient noise in 2 or 3 dimensions, about -0.7..0.7, repeating every `tile` cells."""
    p = np.asarray(p, float); n = p.shape[-1]; i = np.floor(p); f = p-i; u = f**3*(f*(f*6-15)+10); out = 0
    for c in range(2**n):
        o = np.array([(c >> k) & 1 for k in range(n)]); q = i+o; q = np.mod(q, tile) if tile else q
        g = unit(np.stack([_hash(q, seed+97*k)*2-1 for k in range(n)], -1)); out = out + np.prod(np.where(o, u, 1-u), -1)*np.sum(g*(f-o), -1)
    return out
def fbm(p, octaves=4, seed=0, tile=0, gain=.5): return sum(noise(np.asarray(p)*2**o, seed+o, tile*2**o)*gain**o for o in range(octaves))
def ridged(p, octaves=4, seed=0, tile=0): return sum((1-np.abs(noise(np.asarray(p)*2**o, seed+o, tile*2**o))*2.2)*.5**o for o in range(octaves))/2

_ball = {}
def ball(n):
    """Unit sphere of triangles: corners, faces."""
    if n not in _ball:
        import bmesh; b = bmesh.new(); bmesh.ops.create_icosphere(b, subdivisions=n, radius=1); b.verts.ensure_lookup_table()
        _ball[n] = np.array([v.co for v in b.verts]), np.array([[v.index for v in f.verts] for f in b.faces]); b.free()
    return _ball[n]
def stone(d, seed, sharp=1., rough=.06, cuts=11):
    """Points of a stone in directions d: a ball cut by random planes. sharp 1 broken lava, 0 a sea-worn boulder."""
    r = np.random.default_rng(seed); n = unit(r.normal(size=(cuts, 3))); far = r.uniform(.62, 1.0, cuts); s = np.maximum(d @ n.T, .04)/far
    k = 5+45*sharp; R = np.sum(s**k, -1)**(-1/k); R = np.minimum(R, 1.25)
    return d*(R*(1 + rough*(fbm(d*2.1+seed*3.7, 4, seed) + .5*sharp*ridged(d*4.3+seed, 3, seed+9))))[..., None]

class Mesh:
    """Polygons of 3 or 4 corners, a colour each and a number saying what they are made of."""
    def __init__(s): s.v, s.f, s.c, s.k, s.n = [], [], [], [], 0
    def add(s, v, f, c, kind=0):
        v, f = np.asarray(v, float).reshape(-1, 3), np.asarray(f, int); s.v.append(v); s.f.append(f+s.n); s.n += len(v)
        s.c.append(np.array(np.broadcast_to(np.asarray(c, float), (len(f), 3)))); s.k.append(np.full(len(f), kind))
    def quads(s, q, c, kind=0): q = np.asarray(q, float).reshape(-1, 4, 3); s.add(q, np.arange(len(q)*4).reshape(-1, 4), c, kind)
    def make(s, name='m', smooth=False):
        me = bpy.data.meshes.new(name); v = np.concatenate(s.v); size = np.concatenate([np.full(len(f), f.shape[1]) for f in s.f]); ix = np.concatenate([f.ravel() for f in s.f])
        me.vertices.add(len(v)); me.vertices.foreach_set('co', v.ravel()); me.loops.add(len(ix)); me.loops.foreach_set('vertex_index', ix); me.polygons.add(len(size)); me.polygons.foreach_set('loop_start', np.cumsum(size)-size)
        c = np.repeat(np.concatenate(s.c), size, 0); a = me.color_attributes.new('tint', 'FLOAT_COLOR', 'CORNER'); a.data.foreach_set('color', np.hstack([c, np.ones((len(c), 1))]).ravel())
        me.polygons.foreach_set('material_index', np.concatenate(s.k).astype(int)); me.update(calc_edges=True); me.polygons.foreach_set('use_smooth', np.full(len(size), smooth)); return me

def graphics_card(sc):
    """Render on the graphics card, whichever kind this Blender can use here; else on the processor."""
    pf = bpy.context.preferences.addons['cycles'].preferences
    # not OPTIX: it hangs on the shade of the ground (Blender 5.3.1, RTX 3080)
    for kind in ('METAL', 'CUDA', 'HIP', 'ONEAPI'):
        try: pf.compute_device_type = kind
        except TypeError: continue
        pf.get_devices(); mine = [d for d in pf.devices if d.type == kind]
        if mine:
            for d in pf.devices: d.use = d.type == kind
            sc.cycles.device = 'GPU'; print('rendering on', mine[0].name, kind); return
    print('rendering on the processor')
def studio(samples):
    bpy.ops.wm.read_factory_settings(use_empty=True); sc = bpy.context.scene; sc.render.engine = 'CYCLES'; sc.cycles.samples = samples; sc.cycles.use_denoising = False; sc.view_settings.view_transform = 'Raw'; sc.render.use_persistent_data = True
    graphics_card(sc); return sc
def show(me, *mats):
    for m in mats: me.materials.append(m)
    o = bpy.data.objects.new(me.name, me); bpy.context.scene.collection.objects.link(o); return o
def srgb(x): x = np.clip(x, 0, 1); return np.where(x < .0031308, 12.92*x, 1.055*x**(1/2.4)-.055)
def save(a, path):
    """Rows top to bottom, values as they are to be stored."""
    im = bpy.data.images.new('out', a.shape[1], a.shape[0], alpha=True); im.colorspace_settings.name = 'Non-Color'; im.alpha_mode = 'CHANNEL_PACKED'; im.pixels.foreach_set(a[::-1].astype(np.float32).ravel()); im.filepath_raw = os.path.abspath(path); im.file_format = 'PNG'; im.save(); print('wrote', path, a.shape)
def pixels(path):
    im = bpy.data.images.load(path); im.colorspace_settings.name = 'Non-Color'; a = np.empty(im.size[0]*im.size[1]*4, np.float32); im.pixels.foreach_get(a); a = a.reshape(im.size[1], im.size[0], 4)[::-1].copy(); bpy.data.images.remove(im); return a
def write_models(path, models):
    """For Model::load in world.rs: count, then for each its name, corners (place, normal, uv) and triangles. Game axes."""
    import struct
    with open(path, 'wb') as f:
        f.write(struct.pack('<I', len(models)))
        for name, v, ix in models: b = name.encode(); f.write(struct.pack('<III', len(b), len(v), np.size(ix))); f.write(b); f.write(np.asarray(v, '<f4').tobytes()); f.write(np.asarray(ix, '<u4').tobytes()); print(f'{name}: {np.size(ix)//3} triangles')
