"""Fetch the last ~45 days of directional wave spectra from NOAA NDBC and keep a few
representative hours per buoy as app/data/buoys.json (engine-neutral).
Usage: python3 fetch_buoys.py [dir_with_already_downloaded_files]

Per bin: f (Hz), e (m^2/Hz), dir (degrees the waves come FROM), r1 (0..1, higher = narrower)."""
import json, math, os, re, subprocess, sys
STATIONS = {"51209": "Aunuu, American Samoa", "51201": "Waimea Bay, Oahu"}
URL = "https://www.ndbc.noaa.gov/data/realtime2/%s.%s"
PAIR = re.compile(r"(\S+) \((\S+)\)")

def table(st, ext):
    if len(sys.argv) > 1: txt = open(os.path.join(sys.argv[1], f"{st}.{ext}")).read()
    else: txt = subprocess.run(["curl", "-sf", "-m", "60", "-A", "Mozilla/5.0 wave-research-script", URL % (st, ext)], capture_output=True, text=True, check=True).stdout
    return {l[:16]: [(float(b), float(a)) for a, b in PAIR.findall(l)] for l in txt.splitlines() if l[0] != "#"}

def widths(f): return [((f[min(i+1, len(f)-1)] - f[max(i-1, 0)]) / (2 if 0 < i < len(f)-1 else 1)) for i in range(len(f))]

out = []
for st, name in STATIONS.items():
    E, A, R = (table(st, x) for x in ("data_spec", "swdir", "swr1")); hours = []
    for k in sorted(set(E) & set(A) & set(R)):
        f = [x for x, _ in E[k]]; e = [v for _, v in E[k]]; d = [v for _, v in A[k]]; r = [v for _, v in R[k]]
        if len(f) < 20 or not len(e) == len(d) == len(r) or max(e) > 900 or max(d) > 360 or max(r) > 1: continue
        w = widths(f); m0 = sum(a*b for a, b in zip(e, w)); sw = [a*b if x < 0.10 else 0 for a, b, x in zip(e, w, f)]
        ip = max(range(len(e)), key=lambda i: e[i])
        hours.append(dict(time=k.replace(" ", "-", 2)[:10] + " " + k[11:13] + ":" + k[14:16] + " UTC", hs=4*math.sqrt(m0), tp=1/f[ip], swell=4*math.sqrt(sum(sw)),
            dir=d[ip], f=f, e=e, d=d, r1=r, sx=sum(a*q*math.sin(math.radians(t)) for a, q, t in zip(sw, r, d)), cx=sum(a*q*math.cos(math.radians(t)) for a, q, t in zip(sw, r, d))))
    # the reef is taken to face the average swell direction over the whole record
    faces = math.degrees(math.atan2(sum(h["sx"] for h in hours), sum(h["cx"] for h in hours))) % 360
    s = sorted(hours, key=lambda h: h["swell"])
    picks = {"latest": hours[-1], "typical": s[len(s)//2], "biggest swell": s[-1]}
    print(name, len(hours), "hours, reef faces %.0f deg" % faces)
    for label, h in picks.items():
        out.append(dict(station=st, name=name, label=label, faces=round(faces, 1), time=h["time"], hs=round(h["hs"], 2), swell_hs=round(h["swell"], 2), tp=round(h["tp"], 1),
                        dir=h["dir"], f=h["f"], e=h["e"], d=h["d"], r1=h["r1"]))
        print("  %-14s %s  Hs %.2f m (swell %.2f)  Tp %.1f s from %.0f deg" % (label, h["time"], h["hs"], h["swell"], h["tp"], h["dir"]))
json.dump(out, open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "../app/data/buoys.json"), "w"))
