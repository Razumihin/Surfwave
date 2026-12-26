class_name Surfer
extends Node3D
## Point-mass board constrained to the water surface.
## Forces: gravity, low drag along the board, strong resistance across it, all
## measured against the water's own velocity from the solver.

const CF := 0.018        # forward drag, 1/m
const CL := 7.0          # sideways (rail/fin) damping, 1/s
var reef: Reef
var w: Reef.W            # wave being ridden
var idx := 0.0           # position along the profile
var vel := Vector3.ZERO
var heading := 0.25      # 0 = straight down the line (+Z), + = toward the beach
var autopilot := true
var steer := 0.0
var brake := 0.0
var normal := Vector3.UP
var speed_ground := 0.0; var speed_water := 0.0
var ahead := 0.0; var top_speed := 0.0
var riding := false
var result := ""

func take_off(wave: Reef.W, t: float) -> void:
	w = wave; riding = true; result = ""; top_speed = 0.0
	var z := reef.pocket_z(w, t) + 5.0
	var best := 0; var top := -9.0
	for i in reef.n:
		var y := reef.profile(w, i, z, t).y
		if y > top: top = y; best = i
	idx = best
	while idx < reef.n - 2 and reef.profile(w, idx, z, t).y > 0.62 * w.crest_h: idx += 1.0
	var p := reef.profile(w, idx, z, t)
	position = Vector3(p.x, p.y, z)
	vel = Vector3(w.c0 * 0.9, 0, 1.0 / ((reef.edge(z + 1) - reef.edge(z - 1)) * 0.5 / w.c0 + w.p))
	heading = 0.35

func step(t: float, dt: float) -> void:
	if not riding: return
	var z := position.z; var h := 0.1
	var p := reef.profile(w, idx, z, t)
	var a := reef.profile(w, idx - 1.0, z, t); var b := reef.profile(w, idx + 1.0, z, t)
	var za := reef.profile(w, idx, z - h, t); var zb := reef.profile(w, idx, z + h, t)
	normal = Vector3(zb.x - za.x, zb.y - za.y, 2.0 * h).cross(Vector3(b.x - a.x, b.y - a.y, 0.0)).normalized()
	var water := Vector3(p.z, p.w, 0.0)
	ahead = z - reef.pocket_z(w, t)
	if autopilot: _pilot()
	heading = clampf(heading + steer * 2.6 * dt, -1.2, 1.5)
	var fwd := Vector3(sin(heading), 0.0, cos(heading))
	fwd = (fwd - normal * fwd.dot(normal)).normalized()
	var side := fwd.cross(normal)
	var rel := vel - water
	rel -= normal * rel.dot(normal)
	var g := Vector3.DOWN * Reef.G
	rel += (g - normal * g.dot(normal)) * dt
	var vf := rel.dot(fwd)
	rel -= fwd * (CF * (1.0 + 4.0 * brake) * vf * absf(vf) * dt)
	rel -= side * (rel.dot(side) * (1.0 - exp(-CL * dt)))
	vel = water + rel
	position += vel * dt
	speed_water = rel.length(); speed_ground = vel.length(); top_speed = maxf(top_speed, speed_ground)
	# back onto the surface, near the previous index
	var bi := idx; var bd := 1e9; var q := Vector2(position.x, position.y)
	for k in range(-24, 25):
		var s := reef.profile(w, idx + k * 0.25, position.z, t + dt)
		var d := q.distance_squared_to(Vector2(s.x, s.y))
		if d < bd: bd = d; bi = idx + k * 0.25
	idx = bi
	var s := reef.profile(w, idx, position.z, t + dt)
	position.x = s.x; position.y = s.y
	if position.z > Reef.RIDE_END: _end("made it to the channel")
	elif normal.y < 0.12: _end("went over with the lip")
	elif reef.foam(w, idx, position.z, t + dt) > 0.6: _end("caught by the whitewater")
	elif ahead > 45.0: _end("ran out onto the flat shoulder")
	elif position.y < 0.06 * w.crest_h and speed_water < 3.0: _end("lost the wave")
	basis = Basis(side, normal, -fwd).orthonormalized()

func _end(reason: String) -> void:
	riding = false; result = reason

## Hold a trim line: mid-face, a few metres ahead of the breaking section.
func _pilot() -> void:
	var k := 2.6 / w.crest_h            # same relative line on every wave size
	var target := clampf(0.50 + 0.035 * k * (ahead - 5.0 / k), 0.36, 0.72)
	var want := 0.30 + 0.55 * k * (position.y - target * w.crest_h) + 0.22 * sqrt(k) * vel.y
	brake = clampf((ahead * k - 6.0) * 0.25, 0.0, 1.0)
	steer = clampf((clampf(want, -0.7, 1.2) - heading) * 4.0, -1.0, 1.0)
