class_name Reef
extends RefCounted
## The reef, the library of solved breaking waves, and the waves currently in the water.
## World axes: +X shoreward, +Z along the reef toward the pass, Y up (still water = 0).
## The reef edge is the curve x = edge(z). Each slice along it plays the 2D solution with
## a delay, so where a wave breaks, and how fast it peels, follows from reef shape and
## swell direction. wave.gdshader mirrors profile().

const D := 6.0                     # depth at the foot of the reef, m (solver length unit)
const G := 9.81
const TOE := 14.0                  # solver x of the foot of the reef slope
const RIDE_END := 255.0            # the reef bends away into the pass here
const Z0 := -2600.0
const NZ := 8192
var dz := 5200.0 / NZ
var n: int; var rows: int; var vert: int; var dt: float
var layers: Array
var a: PackedFloat32Array; var b: PackedFloat32Array; var cx: PackedFloat32Array
var tex := {}
var tunit := sqrt(D / G); var vunit := sqrt(D * G)
var edge_x := PackedFloat32Array()

class W:
	var layer: int; var s: float      # library layer and Froude scale
	var t: float                      # time the front goes vertical at z = 0
	var p: float                      # along-reef slowness from swell direction
	var c0: float; var c1: float      # speed before / after the table
	var breaks: bool; var row_max: float
	var y: float                      # height factor
	var h: float; var period: float; var crest_h: float

func _init() -> void:
	var m: Dictionary = JSON.parse_string(FileAccess.get_file_as_string("res://lib.json"))
	n = int(m.n); rows = int(m.rows); vert = int(m.vert); dt = m.dt; layers = m.layers
	tex.table = _array("res://lib_a.bin", 4, Image.FORMAT_RGBAF, n)
	tex.table2 = _array("res://lib_b.bin", 2, Image.FORMAT_RGF, n)
	a = FileAccess.get_file_as_bytes("res://lib_a.bin").to_float32_array()
	b = FileAccess.get_file_as_bytes("res://lib_b.bin").to_float32_array()
	var cb := FileAccess.get_file_as_bytes("res://lib_c.bin"); cx = cb.to_float32_array()
	tex.crest = ImageTexture.create_from_image(Image.create_from_data(rows, layers.size(), false, Image.FORMAT_RF, cb))
	var x := 0.0
	edge_x.resize(NZ)
	for i in NZ:
		edge_x[i] = x; x += _edge_slope(Z0 + i * dz) * dz
	var x0 := edge(0.0)
	for i in NZ: edge_x[i] -= x0
	tex.reef = ImageTexture.create_from_image(Image.create_from_data(NZ / 128, 128, false, Image.FORMAT_RF, edge_x.to_byte_array()))

func _array(path: String, ch: int, fmt: int, w: int) -> Texture2DArray:
	var raw := FileAccess.get_file_as_bytes(path); var sz := w * rows * ch * 4; var im: Array[Image] = []
	for l in layers.size(): im.append(Image.create_from_data(w, rows, false, fmt, raw.slice(l * sz, (l + 1) * sz)))
	var t := Texture2DArray.new(); t.create_from_images(im); return t

## Slope of the reef edge: 1.0 is a 45 degree peel for a wave arriving square-on.
func _edge_slope(z: float) -> float:
	var along := smoothstep(-300.0, -150.0, z) * (1.0 - smoothstep(420.0, 600.0, z))
	var sections := 1.0 + 0.15 * cos(z / 14.0) + 0.10 * cos(z / 37.0 + 1.0)
	var pass_bend := 3.2 * smoothstep(235.0, 330.0, z) * (1.0 - smoothstep(420.0, 520.0, z))
	return sections * along + pass_bend

func edge(z: float) -> float:
	var f := clampf((z - Z0) / dz, 0.0, NZ - 1.001); var i := int(f)
	return lerpf(edge_x[i], edge_x[i + 1], f - i)

## Turn one wave from the spectrum (crest over the reef foot at time t) into a library wave.
func make_wave(d: Dictionary) -> W:
	var w := W.new(); var h0: float = minf(d.h / D, 0.76)
	w.h = d.h; w.period = d.period; w.p = clampf(d.p, -0.05, 0.05)
	var best := 1e9
	for l in layers.size():
		var r := absf(log(h0 / layers[l].h))
		if r < best: best = r; w.layer = l
	var L: Dictionary = layers[w.layer]
	w.s = clampf(h0 / L.h, 0.80, 1.12)
	w.breaks = h0 >= 0.27                       # smaller swells roll over the reef intact
	w.y = 1.0 if w.breaks else h0 / (L.h * w.s)
	w.row_max = rows - 1.001 if w.breaks else vert - 40.0
	w.c0 = L.c0 * vunit * sqrt(w.s); w.c1 = L.c * vunit * sqrt(w.s) if w.breaks else w.c0
	w.crest_h = L.crest_y * D * w.s * w.y
	w.t = d.t + (L.crest_x - TOE) * D / w.c0
	return w

func delay(w: W, z: float) -> float: return edge(z) / w.c0 + w.p * z
func row_at(w: W, z: float, t: float) -> float:
	return vert + (t - w.t - delay(w, z)) / (tunit * sqrt(w.s) * dt)
func lip_time(w: W) -> float: return (layers[w.layer].land - vert) * dt * tunit * sqrt(w.s)

## Along-reef position where this wave is just going vertical.
func pocket_z(w: W, t: float) -> float:
	var lo := -900.0; var hi := 900.0
	for i in 26:
		var m := 0.5 * (lo + hi)
		if w.t + delay(w, m) < t: lo = m
		else: hi = m
	return 0.5 * (lo + hi)

## Surface point i of wave w at station z: (x, y, u, v) in world units.
func profile(w: W, i: float, z: float, t: float) -> Vector4:
	var row := row_at(w, z, t); var r := clampf(row, 0.0, w.row_max)
	i = clampf(i, 0.0, n - 1.001)
	var i0 := int(i); var r0 := int(r); var fi := i - i0; var fr := r - r0
	var q := _at(w.layer, i0, r0).lerp(_at(w.layer, i0 + 1, r0), fi).lerp(_at(w.layer, i0, r0 + 1).lerp(_at(w.layer, i0 + 1, r0 + 1), fi), fr)
	var v := vunit * sqrt(w.s)
	return Vector4(_wx(w, q.x, row, r) + edge(z), q.y * D * w.s * w.y, q.z * v * w.y, q.w * v * w.y)

func _wx(w: W, x: float, row: float, r: float) -> float:
	var xr: float = layers[w.layer].crest_x
	return (x - xr) * D * w.s + xr * D + (row - r) * dt * tunit * sqrt(w.s) * (w.c0 if row < r else w.c1)

func _at(l: int, i: int, r: int) -> Vector4:
	var k := ((l * rows + r) * n + i) * 4
	return Vector4(a[k], a[k + 1], a[k + 2], a[k + 3])

func foam(w: W, i: float, z: float, t: float) -> float:
	var r := int(clampf(row_at(w, z, t), 0, w.row_max))
	return b[((w.layer * rows + r) * n + int(clampf(i, 0, n - 1))) * 2 + 1]

## Centre of the hollow at station z while the wave is throwing: (x, y, half-width).
func tube(w: W, z: float, t: float) -> Vector3:
	var top := -9.0; var ic := 0
	for i in range(0, n, 2):
		var y := profile(w, i, z, t).y
		if y > top: top = y; ic = i
	var it := ic; var tip := profile(w, ic, z, t)
	while it < n - 2:
		var q := profile(w, it + 1, z, t)
		if q.x < tip.x: break
		tip = q; it += 1
	var wall := tip
	for i in range(it, mini(it + 200, n - 1)):
		var q := profile(w, i, z, t)
		if q.x < wall.x: wall = q
	return Vector3(0.5 * (wall.x + tip.x), wall.y, 0.5 * (tip.x - wall.x))

## Where the lip touches down at station z.
func lip_x(w: W, z: float) -> float:
	return _wx(w, layers[w.layer].tip_x, 0, 0) + edge(z)
