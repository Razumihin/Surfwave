extends Node3D
## Keys: A/D or arrows steer, S brake, P autopilot, C camera, N skip to next wave,
## 1-6 measured buoy spectra, 7-9 ideal groundswells, Space pause, Esc quit.
## Test flags (after --): --shots=<dir>   --ride-test=<swell 0..8>

const IDEAL := [["Small", 1.2, 12.0], ["Solid", 1.8, 15.0], ["Big", 2.6, 18.0]] # deep-water Hs (m), Tp (s)
const LOOKAHEAD := 240.0
const SLOTS := 7

var reef := Reef.new()
var sea := SwellSpectrum.new()
var surfer := Surfer.new()
var waves: Array[Reef.W] = []
var focus: Reef.W                    # wave being ridden or waited for
var swell := 3
var buoys: Array = JSON.parse_string(FileAccess.get_file_as_string("res://buoys.json"))
var title := ""
var t := 0.0
var mats: Array[ShaderMaterial] = []; var meshes: Array[MeshInstance3D] = []
var cam := Camera3D.new(); var spray := GPUParticles3D.new(); var rider := Node3D.new()
var label := Label.new(); var strip := Control.new()
var cam_mode := 0; var cut := true; var paused := false; var since_end := 99.0
var shots := ""; var rides := 0; var made := 0

func _ready() -> void:
	surfer.reef = reef
	for a in OS.get_cmdline_user_args():
		if a.begins_with("--shots="): shots = a.trim_prefix("--shots=")
		if a.begins_with("--ride-test="): _ride_test(int(a.trim_prefix("--ride-test="))); return
	_build_water(); _build_world(); _build_board(); _build_spray()
	add_child(cam); cam.fov = 62; cam.far = 7000
	var ui := CanvasLayer.new(); add_child(ui); ui.add_child(label); ui.add_child(strip)
	label.position = Vector2(16, 12); label.add_theme_font_size_override("font_size", 16)
	label.add_theme_color_override("font_shadow_color", Color(0, 0, 0, 0.7))
	strip.set_anchors_preset(Control.PRESET_BOTTOM_WIDE); strip.draw.connect(_draw_strip)
	set_swell(3)
	if shots != "": _take_shots()

# ---------------------------------------------------------------- waves

func set_swell(k: int, rng_seed := 11) -> void:
	swell = k; waves.clear(); surfer.riding = false; focus = null; since_end = 99.0; cut = true
	if k < buoys.size():
		var b: Dictionary = buoys[k]
		sea.setup_buoy(Reef.D, b, rng_seed)
		title = "%s, %s (buoy %s, %s): %.1f m, peak %.0f s from %03.0f°" % [b.name, b.label, b.station, b.time, b.hs, b.tp, b.dir]
	else:
		var s: Array = IDEAL[k - buoys.size()]
		sea.setup(Reef.D, s[1], s[2], 28.0, rng_seed)
		title = "%s ideal groundswell: %.1f m at %.0f s" % s
	for m in mats: m.set_shader_parameter("chop", sea.chop())
	t = 60.0; _feed(); _pick()
	if not mats.is_empty(): t = focus.t - 8.0

## Pull waves out of the spectrum until the horizon is covered.
func _feed() -> void:
	while waves.is_empty() or waves[-1].t < t + LOOKAHEAD:
		var w := reef.make_wave(sea.next_wave())
		if not waves.is_empty() and w.t - waves[-1].t < 6.0:  # overlapping crests: keep the larger
			if w.h > waves[-1].h and waves[-1] != focus: waves[-1] = w
			continue
		waves.append(w)
	while waves[0].t < t - 60.0 and waves[0] != focus: waves.pop_front()

## Next wave worth riding: at least 0.8 of the significant height, else the best coming.
func _pick() -> void:
	focus = null
	for w in waves:
		if w.t < t + 3.0 or not w.breaks: continue
		if w.h > 0.8 * sea.hs_reef: focus = w; return
		if focus == null or w.h > focus.h: focus = w

func _advance(dt: float) -> void:
	_feed()
	if not surfer.riding:
		since_end += dt
		if since_end > 2.5 and (focus == null or focus.t < t - 1.0): _pick(); cut = true
		if focus and t >= focus.t and since_end > 2.5: surfer.take_off(focus, t); cut = true
	else:
		if not surfer.autopilot:
			# D / right = down the face, A / left = up the face
			surfer.steer = Input.get_axis("ui_left", "ui_right") + float(Input.is_physical_key_pressed(KEY_D)) - float(Input.is_physical_key_pressed(KEY_A))
			surfer.brake = float(Input.is_physical_key_pressed(KEY_S))
		for k in 2: surfer.step(t + k * dt * 0.5, dt * 0.5)
		if not surfer.riding:
			since_end = 0.0; rides += 1; made += int(surfer.position.z > Reef.RIDE_END)
	t += dt

# ---------------------------------------------------------------- scene

func _grid(z0: float, z1: float, stride: int, spacing: Callable) -> ArrayMesh:
	var v := PackedVector3Array(); var ix := PackedInt32Array(); var z := z0; var cols := (reef.n - 1) / stride + 1
	var nz := 0
	while z < z1:
		var d: float = spacing.call(z)
		for i in cols: v.append(Vector3(mini(i * stride, reef.n - 1) if i < cols - 1 else reef.n - 1, d, z))
		z += d; nz += 1
	for r in nz - 1:
		for i in cols - 1:
			var q := r * cols + i
			ix.append_array([q, q + 1, q + cols, q + 1, q + cols + 1, q + cols])
	var arr := []; arr.resize(Mesh.ARRAY_MAX); arr[Mesh.ARRAY_VERTEX] = v; arr[Mesh.ARRAY_INDEX] = ix
	var m := ArrayMesh.new(); m.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arr); return m

func _build_water() -> void:
	var fine := _grid(-2400, 2400, 1, func(z: float): return clampf(0.10 + maxf(absf(z + 3.0) - 10.0, 0.0) * 0.035, 0.10, 40.0))
	var coarse := _grid(-2400, 2400, 2, func(z: float): return clampf(1.0 + maxf(absf(z - 50.0) - 330.0, 0.0) * 0.04, 1.0, 40.0))
	var params := {"D": Reef.D, "tunit": reef.tunit, "dt": reef.dt, "vert_row": float(reef.vert), "reef_z0": Reef.Z0, "reef_dz": reef.dz,
		"noise": _noise(1), "ripple": _noise(2), "soft": _noise(0), "chop": sea.chop() }
	sea.depth = Reef.D; params.chop = sea.chop(); params.merge(reef.tex)
	for s in SLOTS:
		var m := ShaderMaterial.new(); m.shader = load("res://wave.gdshader")
		for k in params: m.set_shader_parameter(k, params[k])
		var mi := MeshInstance3D.new(); mi.mesh = fine if s == 0 else coarse; mi.material_override = m
		mi.custom_aabb = AABB(Vector3(-4000, -10, -4000), Vector3(8000, 40, 8000))
		add_child(mi); mats.append(m); meshes.append(mi)

func _noise(kind: int) -> Texture2D: # 0 soft fbm, 1 cellular, 2 normal map
	var f := FastNoiseLite.new()
	f.noise_type = FastNoiseLite.TYPE_CELLULAR if kind == 1 else FastNoiseLite.TYPE_SIMPLEX_SMOOTH
	f.frequency = [0.008, 0.03, 0.012][kind]; f.fractal_octaves = 5
	var img := f.get_seamless_image(512, 512)
	if kind == 2: img.convert(Image.FORMAT_RGBA8); img.bump_map_to_normal_map(6.0)
	img.generate_mipmaps(kind == 2)
	return ImageTexture.create_from_image(img)

func _build_world() -> void:
	var sun := DirectionalLight3D.new(); add_child(sun)
	sun.rotation_degrees = Vector3(-44, 60, 0); sun.light_energy = 1.2; sun.light_color = Color(1, 0.96, 0.88)
	var e := Environment.new(); e.background_mode = Environment.BG_SKY; e.sky = Sky.new()
	var sm := ShaderMaterial.new(); sm.shader = load("res://sky.gdshader"); sm.set_shader_parameter("soft", _noise(0)); e.sky.sky_material = sm
	e.ambient_light_source = Environment.AMBIENT_SOURCE_SKY; e.tonemap_mode = Environment.TONE_MAPPER_ACES; e.tonemap_exposure = 0.95
	e.fog_enabled = true; e.fog_light_color = Color(0.36, 0.55, 0.72); e.fog_density = 0.00022; e.fog_sky_affect = 0.0
	var w := WorldEnvironment.new(); w.environment = e; add_child(w)
	# volcanic high island behind the lagoon
	var f := FastNoiseLite.new(); f.fractal_type = FastNoiseLite.FRACTAL_RIDGED; f.frequency = 0.0011; f.seed = 4; f.fractal_octaves = 5
	var st := SurfaceTool.new(); st.begin(Mesh.PRIMITIVE_TRIANGLES)
	var nx := 90; var nz := 220
	for j in nz:
		for i in nx:
			var u := i / float(nx - 1); var x := 700.0 + 2300.0 * u * u; var z := -3300.0 + 6600.0 * j / (nz - 1)
			x += 60.0 * sin(z * 0.004) * (1.0 - u)
			var inland := maxf(x - 790.0 - 40.0 * sin(z * 0.009), 0.0)
			var ends := 1.0 - smoothstep(1700.0, 3200.0, absf(z + 200.0))
			var y := -2.0 + minf(x - 715.0, 60.0) * 0.07 + smoothstep(0.0, 1300.0, inland) * ends * (260.0 + 800.0 * pow(maxf(f.get_noise_2d(x, z) * 0.5 + 0.5, 0.0), 1.7))
			var green := Color(0.045, 0.13, 0.035).lerp(Color(0.10, 0.19, 0.06), f.get_noise_2d(x * 9, z * 9) * 0.5 + 0.5)
			var col := Color(0.80, 0.73, 0.56).lerp(green, smoothstep(775.0, 800.0, x))
			st.set_color(col); st.add_vertex(Vector3(x, y, z))
	for j in nz - 1:
		for i in nx - 1:
			var q := j * nx + i
			for k in [q, q + nx, q + 1, q + 1, q + nx, q + nx + 1]: st.add_index(k)
	st.generate_normals()
	var im := StandardMaterial3D.new(); im.vertex_color_use_as_albedo = true; im.roughness = 1.0; im.cull_mode = BaseMaterial3D.CULL_DISABLED
	var mi := MeshInstance3D.new(); mi.mesh = st.commit(); mi.material_override = im; add_child(mi)

func _build_board() -> void:
	add_child(surfer); surfer.add_child(rider)
	var board := MeshInstance3D.new(); var m := SphereMesh.new(); m.radius = 0.5; m.height = 1.0; board.mesh = m
	board.scale = Vector3(0.52, 0.09, 1.9); board.position.y = 0.06
	board.material_override = _flat(Color(0.95, 0.9, 0.8)); surfer.add_child(board)
	for d in [[Vector3(0, 0.42, 0.25), Vector3(0.2, 0.75, 0.2), Color(0.08, 0.09, 0.12), 1.4],
			[Vector3(0, 0.95, 0.05), Vector3(0.36, 0.62, 0.26), Color(0.85, 0.2, 0.15), 1.4],
			[Vector3(0, 1.38, -0.05), Vector3(0.22, 0.26, 0.22), Color(0.55, 0.36, 0.25), 1.0]]:
		var b := MeshInstance3D.new(); var cm := CapsuleMesh.new(); cm.radius = 0.5; cm.height = d[3]
		b.mesh = cm; b.position = d[0]; b.scale = d[1]; b.material_override = _flat(d[2]); rider.add_child(b)

func _flat(col: Color) -> StandardMaterial3D:
	var m := StandardMaterial3D.new(); m.albedo_color = col; m.roughness = 0.6; return m

func _build_spray() -> void:
	spray.amount = 6000; spray.lifetime = 1.2; spray.local_coords = false
	var p := ParticleProcessMaterial.new(); p.emission_shape = ParticleProcessMaterial.EMISSION_SHAPE_BOX
	p.emission_box_extents = Vector3(0.7, 0.2, 7); p.direction = Vector3(1.3, 1, 0); p.spread = 35
	p.initial_velocity_min = 4.0; p.initial_velocity_max = 11.0; p.gravity = Vector3(0, -9.81, 0); p.scale_min = 0.4; p.scale_max = 1.7
	spray.process_material = p
	var q := QuadMesh.new(); q.size = Vector2(0.15, 0.15)
	var m := StandardMaterial3D.new(); m.billboard_mode = BaseMaterial3D.BILLBOARD_PARTICLES
	m.albedo_color = Color(1, 1, 1, 0.7); m.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA; m.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	var g := GradientTexture2D.new(); g.fill = GradientTexture2D.FILL_RADIAL; g.fill_from = Vector2(0.5, 0.5); g.fill_to = Vector2(1, 0.5)
	g.gradient = Gradient.new(); g.gradient.colors = PackedColorArray([Color.WHITE, Color(1, 1, 1, 0)])
	m.albedo_texture = g; q.material = m; spray.draw_pass_1 = q
	spray.visibility_aabb = AABB(Vector3(-40, -10, -60), Vector3(80, 50, 120)); add_child(spray)

# ---------------------------------------------------------------- per frame

func _unhandled_key_input(e: InputEvent) -> void:
	if not e.pressed or e.echo: return
	match e.keycode:
		KEY_P: surfer.autopilot = not surfer.autopilot
		KEY_C: cam_mode = (cam_mode + 1) % 5; cut = true
		KEY_N: skip()
		KEY_1, KEY_2, KEY_3, KEY_4, KEY_5, KEY_6, KEY_7, KEY_8, KEY_9: set_swell(e.keycode - KEY_1, randi())
		KEY_SPACE: paused = not paused
		KEY_ESCAPE: get_tree().quit()

func skip() -> void:
	surfer.riding = false; _pick(); since_end = 99.0; cut = true
	if focus: t = maxf(t, focus.t - 4.0)

func _physics_process(dt: float) -> void:
	if paused or cam.get_parent() == null: return
	_advance(dt); _update_visuals(dt)

func _update_visuals(dt: float) -> void:
	var f := focus if focus else waves[0]
	var zp := reef.pocket_z(f, t)
	var live: Array[Reef.W] = []
	for w in waves:
		if w == f or (t - w.t > -50.0 and t - w.t < 50.0): live.append(w)
	var slot := 1
	for m in meshes: m.visible = false
	for i in live.size():
		var w := live[i]; var s := 0
		if w != f:
			if slot >= SLOTS: continue
			s = slot; slot += 1
		var mat := mats[s]; meshes[s].visible = true
		var wa := PackedVector4Array(); var wb := PackedVector4Array(); var wx := PackedFloat32Array()
		for q in [w, live[i - 1] if i > 0 else null, live[i + 1] if i + 1 < live.size() else null]:
			if q == null: wa.append(Vector4(-1, 1, 0, 0)); wb.append(Vector4(1, 1, 0, 0)); wx.append(0)
			else:
				wa.append(Vector4(q.layer, q.s, q.t, q.p))
				wb.append(Vector4(q.c0, q.c1, q.y * smoothstep(-50.0, -36.0, t - q.t) * (1.0 - smoothstep(38.0, 50.0, t - q.t)), q.row_max))
				wx.append(reef.layers[q.layer].crest_x)
		mat.set_shader_parameter("wa", wa); mat.set_shader_parameter("wb", wb); mat.set_shader_parameter("wx", wx)
		mat.set_shader_parameter("time", t); mat.set_shader_parameter("z_shift", clampf(zp, -250.0, 330.0) if s == 0 else 0.0)

	var zl := reef.pocket_z(f, t - reef.lip_time(f)); var lx := reef.lip_x(f, zl)
	spray.position = Vector3(lx + 1.0, 0.3, zl - 7.0)
	spray.emitting = f.breaks and zl > -300.0 and zl < 330.0
	surfer.visible = surfer.riding
	if surfer.riding:
		# rider leans between the board's normal and vertical
		var up := (surfer.normal * 0.45 + Vector3.UP * 0.55).normalized()
		var back := surfer.global_basis.z; back = (back - up * back.dot(up)).normalized()
		rider.global_basis = Basis(up.cross(back), up, back)
	var p := surfer.position; var k := f.crest_h / 2.6
	var mode := cam_mode if surfer.riding else 4
	var pos: Vector3; var look: Vector3
	match mode:
		0: pos = Vector3(p.x + 7.5 * k, 2.6 * k, p.z + 9.0 * k); look = Vector3(p.x - 0.6, 1.3 * k, p.z - 2.5 * k)  # in front, looking back
		1: pos = Vector3(p.x + 3.8, p.y + 1.7, p.z - 5.5); look = p + Vector3(-0.6, 0.5, 4)                         # chase
		2:                                                                                                       # inside the tube
			var c := reef.tube(f, zl + 0.5, t); pos = Vector3(c.x, c.y, zl + 0.5); look = pos + Vector3(0.6, 0.05, 10)
		3: pos = Vector3(reef.edge(zp) + 215, 42, zp + 50); look = Vector3(reef.edge(zp) + 105, 0, zp - 15)        # drone
		4: pos = Vector3(reef.edge(255.0) + 150, 5.0, 300); look = Vector3(reef.edge(clampf(zp, 20, 230)) + 125, 1.0, clampf(zp, 20, 230)) # boat in the pass
	cam.position = pos if cut or mode in [2, 4] else cam.position.lerp(pos, 1.0 - exp(-7.0 * dt))
	cut = false; cam.look_at(look); cam.fov = 26.0 if mode == 4 else (75.0 if mode == 2 else 62.0)
	var state := ("RIDING, %s" % ("autopilot" if surfer.autopilot else "manual") + "   %.1f m wave   board %.1f m/s   %.0f m ahead of the break" % [f.h, surfer.speed_ground, surfer.ahead]) if surfer.riding \
		else ("%sNext wave: %.1f m in %.0f s" % [(surfer.result.capitalize() + ".   ") if since_end < 6.0 and surfer.result != "" else "", f.h, maxf(f.t - t, 0.0)])
	label.text = "%s   ->   %.1f m at the reef      %d fps      rides made %d/%d\n%s\nA/D steer   S brake   P autopilot   C camera   N next wave   1-6 buoy data   7-9 ideal swell   Space pause" % [
		title, sea.hs_reef, Engine.get_frames_per_second(), made, rides, state]
	strip.queue_redraw()

## Bars for the waves on the way: height, spacing and grouping straight from the spectrum.
func _draw_strip() -> void:
	var W := get_viewport().get_visible_rect().size; var y0 := W.y - 14.0 - strip.global_position.y
	strip.draw_line(Vector2(16, y0), Vector2(W.x - 16, y0), Color(1, 1, 1, 0.5))
	for w in waves:
		var s := w.t - t
		if s < -10.0 or s > 230.0: continue
		var x := 16.0 + (s + 10.0) / 240.0 * (W.x - 32.0); var h := w.h * 13.0
		var c := Color(1, 0.85, 0.3) if w == focus else (Color(1, 1, 1, 0.8) if w.breaks else Color(1, 1, 1, 0.3))
		strip.draw_rect(Rect2(x - 5, y0 - h, 10, h), c)
		if w.breaks: strip.draw_string(ThemeDB.fallback_font, Vector2(x - 9, y0 - h - 4), "%.1f" % w.h, HORIZONTAL_ALIGNMENT_LEFT, -1, 12, c)

# ---------------------------------------------------------------- tests

func _take_shots() -> void:
	set_physics_process(false); set_swell(3); await get_tree().process_frame
	for m in [4, 0, 1, 2, 3]:
		cam_mode = m; skip()
		if m == 4: t = focus.t + 6.0
		else: _advance(0.0); t = focus.t
		var fr := 0
		while fr < (60 if m == 4 else 420 + 60 * m):
			_advance(1.0 / 60.0); _update_visuals(1.0 / 60.0); fr += 1
			if fr % 12 == 0: await get_tree().process_frame
		await get_tree().process_frame; await RenderingServer.frame_post_draw
		get_viewport().get_texture().get_image().save_png("%s/reef%d.png" % [shots, m])
		print("cam %d: t=%.1f riding=%s h=%.1f ahead=%.1f result=%s" % [m, t, surfer.riding, focus.h, surfer.ahead, surfer.result])
	set_physics_process(true); cam_mode = 0
	for i in 5:
		await get_tree().create_timer(1.0).timeout; print("live fps ", Engine.get_frames_per_second())
	get_tree().quit()

func _ride_test(k: int) -> void:
	set_physics_process(false); set_swell(k, 11)
	var last := 0
	while rides < 10:
		_advance(1.0 / 60.0)
		if not surfer.riding and since_end > 2.5 and focus and focus.t > t + 1.0: t = focus.t - 0.5
		if rides > last:
			last = rides
			print("%s: %.1f m wave (table H=%.2f x%.2f, period %.0f s, angle %.0f deg): rode to z=%3.0f m, top %.1f m/s, %s" % [title.left(24), focus.h, reef.layers[focus.layer].h, focus.s, focus.period,
				rad_to_deg(asin(clampf(focus.p * reef.vunit, -1, 1))), surfer.position.z, surfer.top_speed, surfer.result])
	print("%s -> %.2f m at reef: made %d of %d" % [title, sea.hs_reef, made, rides]); get_tree().quit()
