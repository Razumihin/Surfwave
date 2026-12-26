extends SceneTree
## Reference rides for checking the Bevy port: exact waves in, ride results out.
func _init():
	var reef := Reef.new(); var buoys: Array = JSON.parse_string(FileAccess.get_file_as_string("res://buoys.json")); var out := []
	for b in buoys:
		var s := SwellSpectrum.new(); s.setup_buoy(Reef.D, b, 11); var n := 0
		while n < 6:
			var d := s.next_wave(); var w := reef.make_wave(d)
			if not w.breaks or d.h < 0.8 * s.hs_reef: continue
			n += 1
			var f := Surfer.new(); f.reef = reef; var t := w.t; f.take_off(w, t); var path := []; var k := 0
			while f.riding and k < 60 * 60:
				f.step(t, 1.0 / 120.0); f.step(t + 1.0 / 120.0, 1.0 / 120.0); t += 1.0 / 60.0; k += 1
				if k % 60 == 0: path.append([f.position.x, f.position.y, f.position.z])
			out.append({"wave": {"t": d.t, "h": d.h, "period": d.period, "p": d.p}, "path": path, "result": f.result, "seconds": k / 60.0, "top": f.top_speed, "end_z": f.position.z})
			f.free()
	FileAccess.open("res://../app/tests/godot_rides.json", FileAccess.WRITE).store_string(JSON.stringify(out, "", true, true)); print(out.size(), " rides"); quit()
