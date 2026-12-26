"""Draw rows of whitewater output: python3 view_ww.py in.bin out.svg row row ..."""
import struct, sys
d = open(sys.argv[1], 'rb').read(); rows, ex, lp, K, _, _ = struct.unpack('6i', d[:24]); sel = [int(a) for a in sys.argv[3:]]
rs = 4*(1 + 4*lp + 4*ex); o = [f'<svg xmlns="http://www.w3.org/2000/svg" width="1500" height="{250*((len(sel)+1)//2)}"><rect width="100%" height="100%" fill="white"/>']
base = 24 + rows*rs
for n, r in enumerate(sel):
    if r >= rows: continue
    a = struct.unpack(f'{rs//4}f', d[24+r*rs:24+(r+1)*rs]); top = a[1+4*lp:][:ex]; foam = a[1+4*lp+3*ex:][:ex]; loop = a[1:1+2*lp]
    t = struct.unpack(f'{3*K}f', d[base+r*K*12:base+(r+1)*K*12])
    x0 = 21.2 + 0.028*r; ox, oy = 750*(n % 2), 250*(n//2) + 200; S = 150
    P = lambda x, y: f'{ox+(x-x0)*S:.1f},{oy-y*S:.1f}'
    pts = [(13+(k+.5)*.02, top[k]) for k in range(ex) if x0 < 13+k*.02 < x0+4.9]
    o.append('<polyline fill="none" stroke="#06c" stroke-width="1.5" points="' + ' '.join(P(*p) for p in pts) + '"/>')
    if a[0] > 0: o.append('<polyline fill="none" stroke="#c30" points="' + ' '.join(P(loop[2*k], loop[2*k+1]) for k in range(lp)) + '"/>')
    for k in range(K):
        x, y, v = t[3*k:3*k+3]
        if v > .15 and x0 < x < x0+4.9: o.append(f'<circle cx="{ox+(x-x0)*S:.1f}" cy="{oy-y*S:.1f}" r="1.3" fill="#444" fill-opacity="{v*.7:.2f}"/>')
    for k in range(0, ex, 2):
        if foam[k] > .1 and x0 < 13+k*.02 < x0+4.9: o.append(f'<rect x="{ox+(13+k*.02-x0)*S:.1f}" y="{oy-top[k]*S:.1f}" width="6" height="{5+18*foam[k]:.0f}" fill="#fa0" fill-opacity=".5"/>')
    o.append(f'<text x="{ox+20}" y="{oy-170}" font-size="15">row {r}  t+{r*.04:.2f}</text>')
open(sys.argv[2], 'w').write('\n'.join(o) + '</svg>')
