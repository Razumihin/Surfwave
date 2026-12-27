"""Fetch the last ~45 days of directional wave spectra from NOAA NDBC and keep a few
representative hours per buoy as app/data/buoys.json (engine-neutral).
Usage: python3 fetch_buoys.py [dir_with_already_downloaded_files]
       python3 fetch_buoys.py --models    # refresh only the places without an open buoy

Where no buoy publishes spectra, a wave model stands in (MODELS): its wind sea and two swells, each
with a height, period and direction, are turned back into a spectrum. Data: open-meteo.com, CC BY 4.0.

Per bin: f (Hz), e (m^2/Hz), dir (degrees the waves come FROM), r1 (0..1, higher = narrower)."""
import json, math, os, re, subprocess, sys
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../app/data/buoys.json")
ONLY_MODELS = "--models" in sys.argv
STATIONS = {"51209": "Aunuu, American Samoa", "51201": "Waimea Bay, Oahu"}
# name, where, and the way the 20-40 m contours face (EMODnet bathymetry): swell is bent from there to the reef
MODELS = {"thorlakshofn": ("Thorlakshofn, Iceland", 63.75, -21.35, 130), "grindavik": ("Grindavik, Iceland", 63.77, -22.38, 155)}
URL = "https://www.ndbc.noaa.gov/data/realtime2/%s.%s"
PAIR = re.compile(r"(\S+) \((\S+)\)")

def table(st, ext):
    if len(sys.argv) > 1: txt = open(os.path.join(sys.argv[1], f"{st}.{ext}")).read()
    else: txt = subprocess.run(["curl", "-sf", "-m", "60", "-A", "Mozilla/5.0 wave-research-script", URL % (st, ext)], capture_output=True, text=True, check=True).stdout
    return {l[:16]: [(float(b), float(a)) for a, b in PAIR.findall(l)] for l in txt.splitlines() if l[0] != "#"}

def widths(f): return [((f[min(i+1, len(f)-1)] - f[max(i-1, 0)]) / (2 if 0 < i < len(f)-1 else 1)) for i in range(len(f))]

def jonswap(f, fp, g): return f**-5 * math.exp(-1.25*(fp/f)**4) * g**math.exp(-((f-fp)/((.07 if f <= fp else .09)*fp))**2/2)

def model(lat, lon):
    """Hourly spectra from the parts of a modelled sea. Periods are means; the peak is about a fifth longer."""
    parts = [("wind_wave", 3.3, .80), ("swell_wave", 5.0, .95), ("secondary_swell_wave", 5.0, .95)]
    keys = [f"{p}_{q}" for p, *_ in parts for q in ("height", "period", "direction")]
    url = f"https://marine-api.open-meteo.com/v1/marine?latitude={lat}&longitude={lon}&hourly={','.join(keys)}&past_days=45&forecast_days=1"
    h = json.loads(subprocess.run(["curl", "-sf", "-m", "60", url], capture_output=True, text=True, check=True).stdout)["hourly"]
    now = __import__("datetime").datetime.now(__import__("datetime").timezone.utc).strftime("%Y-%m-%dT%H:00")
    f = [round(.035 * 1.045**i, 4) for i in range(62)]; w = widths(f); E, A, R = {}, {}, {}
    for i, t in enumerate(h["time"]):
        if t > now: break
        e, x, y = [0.]*len(f), [0.]*len(f), [0.]*len(f)
        for p, g, r in parts:
            hs, tm, d = (h[f"{p}_{q}"][i] for q in ("height", "period", "direction"))
            if not hs or not tm or d is None or hs < .05: continue
            s = [jonswap(v, 1/(1.2*tm), g) for v in f]; k = hs*hs/16/sum(a*b for a, b in zip(s, w))
            for j, v in enumerate(s): e[j] += v*k; x[j] += v*k*r*math.sin(math.radians(d)); y[j] += v*k*r*math.cos(math.radians(d))
        if max(e) <= 0: continue
        E[t] = list(zip(f, (round(v, 5) for v in e))); A[t] = [(v, round(math.degrees(math.atan2(a, b)) % 360, 1)) for v, a, b in zip(f, x, y)]
        R[t] = [(v, round(math.hypot(a, b)/max(q, 1e-12), 3) if q > 1e-9 else 0.) for v, a, b, q in zip(f, x, y, e)]
    return E, A, R

out = [b for b in json.load(open(OUT)) if b["station"] not in MODELS] if ONLY_MODELS else []
places = [] if ONLY_MODELS else [(st, name, None) for st, name in STATIONS.items()]
for st, name, where in places + [(st, m[0], m[1:]) for st, m in MODELS.items()]:
    E, A, R = model(*where[:2]) if where else (table(st, x) for x in ("data_spec", "swdir", "swr1")); hours = []
    for k in sorted(set(E) & set(A) & set(R)):
        f = [x for x, _ in E[k]]; e = [v for _, v in E[k]]; d = [v for _, v in A[k]]; r = [v for _, v in R[k]]
        if len(f) < 20 or not len(e) == len(d) == len(r) or max(e) > 900 or max(d) > 360 or max(r) > 1: continue
        w = widths(f); m0 = sum(a*b for a, b in zip(e, w)); sw = [a*b if x < 0.10 else 0 for a, b, x in zip(e, w, f)]
        ip = max(range(len(e)), key=lambda i: e[i])
        hours.append(dict(time=k.replace(" ", "-", 2)[:10] + " " + k[11:13] + ":" + k[14:16] + " UTC", hs=4*math.sqrt(m0), tp=1/f[ip], swell=4*math.sqrt(sum(sw)),
            dir=d[ip], f=f, e=e, d=d, r1=r, sx=sum(a*q*math.sin(math.radians(t)) for a, q, t in zip(sw, r, d)), cx=sum(a*q*math.cos(math.radians(t)) for a, q, t in zip(sw, r, d))))
    # the reef is taken to face the average swell direction over the whole record
    faces = math.degrees(math.atan2(sum(h["sx"] for h in hours), sum(h["cx"] for h in hours))) % 360
    if where: faces = where[2]
    s = sorted(hours, key=lambda h: h["swell"])
    picks = {"latest": hours[-1], "typical": s[len(s)//2], "biggest swell": s[-1]}
    print(name, len(hours), "hours, reef faces %.0f deg" % faces)
    for label, h in picks.items():
        out.append(dict(station=st, name=name, label=label, faces=round(faces, 1), time=h["time"], hs=round(h["hs"], 2), swell_hs=round(h["swell"], 2), tp=round(h["tp"], 1),
                        dir=h["dir"], f=h["f"], e=h["e"], d=h["d"], r1=h["r1"]))
        print("  %-14s %s  Hs %.2f m (swell %.2f)  Tp %.1f s from %.0f deg" % (label, h["time"], h["hs"], h["swell"], h["tp"], h["dir"]))
json.dump(out, open(OUT, "w"))
