"""High ice cloud for the sky: python3 scenery/cirrus.py app/game/assets/cirrus.png [side]

Ice crystals form in small tufts, fall, and are drawn out by a wind that changes with height. So nothing is
painted here: tufts are strewn about, and each is smeared along the wind until its crystals are gone. The wind
wavers a little, which bends and frays the fibres. The picture repeats both ways; brightness is thickness.
Needs numpy and scipy (Blender's own Python has numpy only)."""
import sys
import numpy as np
from scipy.ndimage import gaussian_filter, map_coordinates

out = sys.argv[1]; N = int(sys.argv[2]) if len(sys.argv) > 2 else 4096
rng = np.random.default_rng(5)
KX, KY = np.meshgrid(np.fft.rfftfreq(N, 1/N), np.fft.fftfreq(N, 1/N)); K = np.hypot(KX, KY); K[0, 0] = 1

def noise(lo, hi, slope, stretch=1.0):
    """Repeating noise with waves of lo to hi per side, drawn out along x by `stretch`; mean 0, spread 1."""
    k = np.hypot(KX*stretch, KY); k[0, 0] = 1
    f = np.fft.rfft2(rng.standard_normal((N, N)).astype(np.float32)) * k**-slope * (1-np.exp(-(k/lo)**4)) * np.exp(-(k/hi)**4)
    a = np.fft.irfft2(f, (N, N)).astype(np.float32); return (a-a.mean())/a.std()
def step(a, b, x): t = np.clip((x-a)/(b-a), 0, 1); return t*t*(3-2*t)
def at(im, y, x): return map_coordinates(im, [y, x], order=1, mode='grid-wrap', output=np.float32)
Y, X = np.meshgrid(np.arange(N, dtype=np.float32), np.arange(N, dtype=np.float32), indexing='ij')

def smear(src, length, bend, waver, spread=1.0, doublings=10):
    """Sum of src upwind of every point, fading over `length` (share of the side). Each round doubles the reach."""
    d = length*N*5/2**doublings
    # a wind without sources: across the gradient of a potential
    psi = noise(1.5, 9, 2.2); vy = np.roll(psi, -1, 1)-np.roll(psi, 1, 1); vx = np.roll(psi, 1, 0)-np.roll(psi, -1, 0)
    s = np.hypot(vx, vy).std(); fine = noise(14, 160, 1.7, 2.5)
    dx = -d*(1+bend*vx/s); dy = -d*(bend*vy/s+waver*fine)
    acc = src.copy(); fade = np.exp(-5/2**doublings)
    for i in range(doublings):
        y, x = Y+dy, X+dx
        # the older a streak, the wider its crystals have strayed
        acc = acc+fade*gaussian_filter(at(acc, y, x), spread*N/4096*2**(0.62*(i-doublings+6)), mode='wrap', truncate=2.5); dy, dx = dy+at(dy, y, x), dx+at(dx, y, x); fade *= fade
    return acc*d

def layer(length, bend, waver, patch, grain, slope, power):
    where = step(patch, patch+1.5, noise(2, 14, 1.8, 1.6))
    tufts = np.maximum(noise(20, grain, slope, 0.7), 0)**power * where
    a = smear(tufts, length, bend, waver); return a/np.percentile(a, 99)

long_ = layer(0.10, 0.10, 0.045, -0.5, 480, 1.15, 2.2)
short = layer(0.035, 0.17, 0.09, 0.1, 900, 1.0, 2.2)
veil = smear(np.maximum(noise(3, 120, 1.7, 2.0)+0.1, 0), 0.05, 0.12, 0.04, 2.5); veil /= np.percentile(veil, 99)
a = 0.55*long_ + 0.34*short*(0.4+0.6*np.clip(long_, 0, 1)) + 0.32*veil*(0.35+0.65*np.clip(long_, 0, 1))
a = 1-np.exp(-1.3*np.maximum(a-0.05, 0))
a = np.clip(a/np.percentile(a, 99.8), 0, 1)
from PIL import Image
Image.fromarray((a*255+rng.random((N, N))).clip(0, 255).astype(np.uint8)).save(out, optimize=True)
print(a.mean(), a.max())
