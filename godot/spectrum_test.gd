extends SceneTree
func _init():
	for b in JSON.parse_string(FileAccess.get_file_as_string("res://buoys.json")):
		var q = SwellSpectrum.new(); q.setup_buoy(6.0, b, 7); var hh = []; var tt = 0.0; var br = 0
		for i in 300: var w = q.next_wave(); hh.append(w.h); tt += w.period; br += int(w.h > 1.62)
		hh.sort(); hh.reverse(); var top = 0.0
		for i in 100: top += hh[i] / 100.0
		var c = 0.0
		for v in q.chop(): c += v.z * v.z / 2.0
		print("%s %s: buoy Hs %.2f -> reef Hs %.2f, H1/3 %.2f, mean T %.1f, max %.1f, breaking %d%%, chop Hs %.2f" % [b.name, b.label, b.hs, q.hs_reef, top, tt / 300, hh[0], br / 3, 4 * sqrt(c)])
	for pr in [[1.2,12.0],[1.8,15.0],[2.6,18.0]]:
		var s = SwellSpectrum.new(); s.setup(6.0, pr[0], pr[1], 10.0, 7)
		var hs=[]; var T=0.0; var ps=[]; var seq=""
		var t0=Time.get_ticks_msec()
		for i in 300:
			var w=s.next_wave(); hs.append(w.h); T+=w.period; ps.append(rad_to_deg(asin(clampf(w.p*7.67,-1,1))))
			if i<40: seq+="%.1f "%w.h
		var srt=hs.duplicate(); srt.sort(); srt.reverse(); var a=0.0
		for i in 100: a+=srt[i]/100.0
		# lag-1 correlation of heights = groupiness
		var m=0.0; for h in hs: m+=h/300.0
		var c=0.0; var v=0.0
		for i in 299: c+=(hs[i]-m)*(hs[i+1]-m); v+=(hs[i]-m)**2
		ps.sort()
		print("deep Hs %.1f Tp %d -> reef Hs(spec) %.2f, H1/3 (waves) %.2f, max %.2f, mean T %.1f, group corr %.2f, angle at reef %.0f..%.0f deg, %d ms" % [pr[0],pr[1],s.hs_reef,a,srt[0],T/300,c/v,ps[15],ps[285],Time.get_ticks_msec()-t0]); print("   ",seq)
	print("Ks check T=15 d=6: ", SwellSpectrum.wavenumber(TAU/15,6.0))
	quit()
