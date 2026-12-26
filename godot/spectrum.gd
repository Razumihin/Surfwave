class_name SwellSpectrum
extends RefCounted
## Offshore directional spectrum -> what arrives at the reef edge, wave by wave.
##
##  1. JONSWAP groundswell with a cos^2s directional spread, in deep water.
##  2. Each component is shoaled and refracted to the reef-edge depth (linear theory:
##     energy flux conserved, Snell's law, straight parallel contours).
##  3. Random-phase sum gives surface height there; zero up-crossings split it into waves.
##     Sets are not scripted: they are the beating of nearby swell frequencies.
## A separate wind sea is turned into the chop drawn on top.

const G := 9.81
const N := 180
var depth: float
var hs0: float; var tp: float; var dir_deg: float   # deep-water swell
var gamma := 5.0
var spread := 40.0          # cos^2s exponent; groundswell is narrow
var wind_hs := 0.45; var wind_tp := 3.6; var wind_dir := 35.0

var amp := PackedFloat32Array(); var om := PackedFloat32Array()
var kz := PackedFloat32Array(); var ph := PackedFloat32Array()
var hs_reef := 0.0
var rng := RandomNumberGenerator.new()
var _t := 0.0; var _eta := 0.0
var _w := {}                # wave being assembled
const DT := 0.4

static func jonswap(f: float, fp: float, g: float) -> float:
	var s := 0.07 if f <= fp else 0.09
	return pow(f, -5.0) * exp(-1.25 * pow(fp / f, 4.0)) * pow(g, exp(-pow((f - fp) / (s * fp), 2.0) / 2.0))

static func wavenumber(w: float, h: float) -> float:
	var k := w * w / G / sqrt(tanh(w * w * h / G))
	for i in 12:
		var th := tanh(k * h)
		k -= (G * k * th - w * w) / (G * th + G * k * h * (1.0 - th * th))
	return k

func setup(d: float, hs: float, period: float, direction: float, rng_seed: int) -> void:
	depth = d; hs0 = hs; tp = period; dir_deg = direction; rng.seed = rng_seed
	amp.clear(); om.clear(); kz.clear(); ph.clear(); _chop.clear(); _w = {}; _t = 0.0
	var fp := 1.0 / tp; var f0 := 0.6 * fp; var f1 := 2.2 * fp; var df := (f1 - f0) / N
	var fs := []; var m0 := 0.0
	for i in N:
		var f := f0 + (i + rng.randf()) * df  # jittered, so the record never repeats
		fs.append([f, jonswap(f, fp, gamma)]); m0 += fs[-1][1] * df
	var norm := hs * hs / 16.0 / m0
	var m0r := 0.0
	for p in fs:
		var w: float = TAU * p[0]
		var th0 := clampf(deg_to_rad(direction) + _spread_sample(), -1.2, 1.2)
		var k0 := w * w / G; var k := wavenumber(w, d)
		var kh := 2.0 * k * d
		var cg0 := 0.5 * G / w
		var cg := 0.5 * (1.0 + kh / sinh(kh)) * w / k
		var sin1 := sin(th0) * k0 / k                       # Snell
		var gain := sqrt(cg0 / cg * cos(th0) / sqrt(1.0 - sin1 * sin1))
		var a := sqrt(2.0 * p[1] * norm * df) * gain
		amp.append(a); om.append(w); kz.append(k * sin1); ph.append(rng.randf() * TAU)
		m0r += a * a / 2.0
	hs_reef = 4.0 * sqrt(m0r)
	_eta = eta(0.0).x

## Same chain from a measured buoy spectrum (see data/fetch_buoys.py). Energy below SPLIT
## becomes the breaking waves; the rest is drawn as chop. Directions are relative to the way
## the reef faces; anything arriving from more than 80 degrees off cannot reach it.
const SPLIT := 0.15
var _chop := PackedVector4Array()
func setup_buoy(d: float, b: Dictionary, rng_seed: int) -> void:
	depth = d; hs0 = b.hs; tp = b.tp; rng.seed = rng_seed
	amp.clear(); om.clear(); kz.clear(); ph.clear(); _chop.clear(); _w = {}; _t = 0.0
	var m0r := 0.0; var f1: float = b.f[-1]
	for band in [[0.04, SPLIT, N], [SPLIT, minf(f1, 0.45), 16]]:
		var df: float = (band[1] - band[0]) / band[2]
		for i in int(band[2]):
			var f: float = band[0] + (i + rng.randf()) * df
			var j := 0
			while j < b.f.size() - 2 and b.f[j + 1] < f: j += 1
			var u := clampf((f - b.f[j]) / (b.f[j + 1] - b.f[j]), 0.0, 1.0)
			var near := j if u < 0.5 else j + 1           # directions do not interpolate safely
			var e: float = lerpf(b.e[j], b.e[j + 1], u) * df
			var th := wrapf(deg_to_rad(b.d[near] - b.faces) + _half_angle_sample(b.r1[near]), -PI, PI)
			if absf(th) > deg_to_rad(80.0): continue
			var w := TAU * f; var k := wavenumber(w, d); var k0 := w * w / G
			var kh := 2.0 * k * d
			var cg := 0.5 * (1.0 + kh / sinh(kh)) * w / k
			var s1 := sin(th) * k0 / k
			var a := sqrt(2.0 * e * (0.5 * G / w) / cg * cos(th) / sqrt(1.0 - s1 * s1))
			if band[1] == SPLIT:
				amp.append(a); om.append(w); kz.append(k * s1); ph.append(rng.randf() * TAU); m0r += a * a / 2.0
			else: _chop.append(Vector4(k * sqrt(1.0 - s1 * s1), k * s1, a, w))
	while _chop.size() < 16: _chop.append(Vector4(1, 0, 0, 1))
	hs_reef = 4.0 * sqrt(m0r); _eta = eta(0.0).x

## cos^2s(x/2) spreading, with s from the buoy's first directional moment r1.
func _half_angle_sample(r1: float) -> float:
	var s := clampf(r1, 0.0, 0.98) / (1.0 - clampf(r1, 0.0, 0.98))
	for tries in 400:
		var x := rng.randf_range(-PI, PI)
		if rng.randf() < pow(cos(x / 2.0), 2.0 * s): return x
	return 0.0

func _spread_sample() -> float:
	while true:
		var x := rng.randf_range(-PI / 2, PI / 2)
		if rng.randf() < pow(cos(x), 2.0 * spread): return x
	return 0.0

## Height, d/dt and d/dz at the reef edge, z = 0.
func eta(t: float) -> Vector3:
	var e := 0.0; var et := 0.0; var ez := 0.0
	for i in amp.size():
		var q := om[i] * t - ph[i]; var s := amp[i] * sin(q)
		e += amp[i] * cos(q); et -= om[i] * s; ez += kz[i] * s
	return Vector3(e, et, ez)

## Next individual wave: {t: crest time, h: height, period, p: along-reef slowness (s/m)}.
func next_wave() -> Dictionary:
	while true:
		_t += DT
		var v := eta(_t)
		if _eta < 0.0 and v.x >= 0.0:
			var tc := _t - DT * v.x / (v.x - _eta)
			var done := _w
			_w = {"t0": tc, "hi": 0.0, "lo": 0.0, "t": tc, "stz": 0.0, "stt": 0.0}
			if not done.is_empty():
				_eta = v.x
				return {"t": done.t, "h": done.hi - done.lo, "period": tc - done.t0, "p": -done.stz / done.stt}
		if not _w.is_empty():
			if v.x > _w.hi: _w.hi = v.x; _w.t = _t
			_w.lo = minf(_w.lo, v.x)
			_w.stz += v.y * v.z; _w.stt += v.y * v.y
		_eta = v.x
	return {}

## Wind-sea components for the shader: (kx, kz, amplitude, omega).
func chop() -> PackedVector4Array:
	if not _chop.is_empty(): return _chop
	var out := PackedVector4Array(); var m := 16
	var fp := 1.0 / wind_tp; var fr := []; var m0 := 0.0
	var r := RandomNumberGenerator.new(); r.seed = 5
	for i in m:
		var a := 0.75 * fp * pow(4.2, float(i) / m); var b := 0.75 * fp * pow(4.2, float(i + 1) / m)
		var f := lerpf(a, b, r.randf()); var e := jonswap(f, fp, 3.3) * (b - a)
		fr.append([f, e]); m0 += e
	for p in fr:
		var w: float = TAU * p[0]; var k := wavenumber(w, depth)
		var th := deg_to_rad(wind_dir) + r.randfn(0.0, 0.55)
		out.append(Vector4(k * cos(th), k * sin(th), sqrt(2.0 * p[1] / m0) * wind_hs / 4.0, w))
	return out
