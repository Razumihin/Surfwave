shader_type spatial;
render_mode cull_disabled, specular_schlick_ggx;
// One mesh per wave. Neighbouring waves share a seam halfway between their crests.

uniform sampler2DArray table : filter_nearest, repeat_disable;  // x, y, u, v
uniform sampler2DArray table2 : filter_nearest, repeat_disable; // label, foam
uniform sampler2D crest : filter_nearest, repeat_disable;       // crest x per (row, layer)
uniform sampler2D reef : filter_nearest, repeat_disable;        // reef edge x(z)
uniform sampler2D noise : filter_linear_mipmap_anisotropic, repeat_enable;
uniform sampler2D soft : filter_linear_mipmap_anisotropic, repeat_enable;
uniform sampler2D ripple : filter_linear_mipmap_anisotropic, repeat_enable, hint_normal;
uniform float D; uniform float tunit; uniform float dt; uniform float vert_row;
uniform float reef_z0; uniform float reef_dz;
uniform float time; uniform float z_shift;
uniform vec4 wa[3]; // this wave, the one ahead (shoreward), the one behind: layer, scale, t, slowness
uniform vec4 wb[3]; //   c0, c1, height factor, row_max
uniform float wx[3]; //  solver x of the breaking crest
uniform vec4 chop[16]; // wind sea: kx, kz, amplitude, omega
uniform float shore_x = 760.0;

varying vec2 mat_uv; varying float v_foam; varying float v_thin; varying vec3 wpos;

float edge(float z) {
	ivec2 sz = textureSize(reef, 0);
	float f = clamp((z - reef_z0) / reef_dz, 0.0, float(sz.x * sz.y) - 1.001);
	int i = int(f);
	return mix(texelFetch(reef, ivec2(i % sz.x, i / sz.x), 0).r, texelFetch(reef, ivec2((i + 1) % sz.x, (i + 1) / sz.x), 0).r, f - float(i));
}
float to_x(int k, float x, float row, float r) {
	return (x - wx[k]) * D * wa[k].y + wx[k] * D + (row - r) * dt * tunit * sqrt(wa[k].y) * (row < r ? wb[k].x : wb[k].y);
}
float row_of(int k, float z, float e) {
	return vert_row + (time - wa[k].z - e / wb[k].x - wa[k].w * z) / (tunit * sqrt(wa[k].y) * dt);
}
float crest_x(int k, float z, float e) {
	float row = row_of(k, z, e), r = clamp(row, 0.0, wb[k].w); int r0 = int(r); int l = int(wa[k].x);
	return to_x(k, mix(texelFetch(crest, ivec2(r0, l), 0).r, texelFetch(crest, ivec2(r0 + 1, l), 0).r, r - float(r0)), row, r) + e;
}
vec3 surf(int i, float z, out vec2 ex) {
	ivec3 sz = textureSize(table, 0); int l = int(wa[0].x);
	i = clamp(i, 0, sz.x - 1);
	float e = edge(z), row = row_of(0, z, e), r = clamp(row, 0.0, wb[0].w);
	int r0 = int(r); float f = r - float(r0);
	vec2 p = mix(texelFetch(table, ivec3(i, r0, l), 0).xy, texelFetch(table, ivec3(i, r0 + 1, l), 0).xy, f);
	ex = mix(texelFetch(table2, ivec3(i, r0, l), 0).xy, texelFetch(table2, ivec3(i, r0 + 1, l), 0).xy, f);
	float secs = max(row - r, 0.0) * dt * tunit;
	float die = exp(-secs / 9.0); // bores and small swells fade across reef flat and lagoon
	ex.x = to_x(0, ex.x, row, r) + e;
	ex.y *= die * step(vert_row, wb[0].w);
	float x = to_x(0, p.x, row, r) + e;
	float far = i == 0 ? -3000.0 : (i == sz.x - 1 ? 3000.0 : 0.0);
	x += far; ex.x += far;
	return vec3(x, p.y * D * wa[0].y * wb[0].z * die, z);
}

void vertex() {
	int i = int(VERTEX.x + 0.5);
	float z = VERTEX.z + z_shift;
	float lod = VERTEX.y; // local along-crest spacing
	vec2 ex, q;
	vec3 p = surf(i, z, ex), a = surf(i - 1, z, q), b = surf(i + 1, z, q);
	float dz = max(0.12, lod * 0.5);
	vec3 za = surf(i, z - dz, q), zb = surf(i, z + dz, q);
	vec3 nrm = normalize(cross(zb - za, b - a));
	// share the sea with the neighbouring waves
	float e = edge(z), me = crest_x(0, z, e);
	float hi = wa[1].x < 0.0 ? 1e6 : 0.5 * (me + crest_x(1, z, e)) + 0.3;
	float lo = wa[2].x < 0.0 ? -1e6 : 0.5 * (me + crest_x(2, z, e)) - 0.3;
	float inside = min(p.x - lo, hi - p.x);
	p.x = clamp(p.x, lo, hi);
	float seam = smoothstep(0.0, 12.0, inside);
	p.y *= seam;
	nrm = normalize(mix(vec3(0.0, 1.0, 0.0), nrm, seam));
	mat_uv = vec2(mix(p.x, ex.x, smoothstep(0.0, 40.0, inside)), z);
	// wind chop, calmed where the face goes steep
	float calm = smoothstep(0.55, 0.95, nrm.y) * smoothstep(0.0, 4.0, inside) / (1.0 + max(lod - 0.6, 0.0) * 0.8);
	calm *= smoothstep(0.0, 8.0, float(min(i, textureSize(table, 0).x - 1 - i))); // not on the stretched ends
	float h = 0.0; vec2 g = vec2(0.0);
	for (int k = 0; k < 16; k++) {
		float ph = dot(chop[k].xy, p.xz) - chop[k].w * time + float(k) * 2.4;
		h += chop[k].z * sin(ph); g += chop[k].z * chop[k].xy * cos(ph);
	}
	p.y += h * calm; nrm = normalize(nrm - vec3(g.x, 0.0, g.y) * calm);
	v_foam = ex.y; v_thin = smoothstep(0.18, 0.62, p.y / D) ;
	wpos = p; VERTEX = p; NORMAL = nrm;
	TANGENT = vec3(1.0, 0.0, 0.0); TANGENT = normalize(TANGENT - nrm * dot(TANGENT, nrm));
	if (abs(nrm.x) > 0.95) TANGENT = normalize(b - a);
	BINORMAL = normalize(cross(TANGENT, nrm));
}

float water_depth(vec2 w) {
	float u = (w.x - edge(w.y)) / D;
	float d = D * mix(1.0, 0.35, smoothstep(14.0, 19.2, u)) + max(14.0 - u, 0.0) * D * 0.16;
	d = mix(d, 4.5, smoothstep(34.0, 42.0, u)); // lagoon behind the reef flat
	return clamp(min(d, (shore_x - w.x) * 0.05), 0.0, 60.0);
}

void fragment() {
	vec3 n = normalize(NORMAL); vec2 uv = mat_uv;
	vec3 r1 = texture(ripple, uv * 0.11 + time * vec2(0.021, 0.013)).xyz * 2.0 - 1.0;
	vec3 r2 = texture(ripple, uv * vec2(0.37, 0.29) - time * vec2(0.03, -0.022)).xyz * 2.0 - 1.0;
	float dist = length(VERTEX);
	vec2 d = (r1.xy * 0.20 + r2.xy * 0.12) / (1.0 + dist * 0.012);
	n = normalize(n + TANGENT * d.x + BINORMAL * d.y);
	float ns = texture(noise, uv * 0.16).r * 0.6 + texture(noise, uv * 0.7).r * 0.4;
	float foam = smoothstep(0.75 - v_foam, 1.05 - v_foam * 0.9, ns + 0.12) * step(0.01, v_foam);
	float shore = 1.0 - smoothstep(0.0, 0.5, water_depth(wpos.xz) + ns * 0.3 - 0.2);
	foam = clamp(max(foam, shore * 0.8), 0.0, 1.0);

	// coral seen through clear Pacific water
	float h = water_depth(wpos.xz);
	vec2 bp = wpos.xz + d * h * 1.2;
	float spur = texture(soft, vec2(bp.x * 0.006, bp.y * 0.045)).r;
	float patch_n = texture(soft, bp * 0.021).r * 0.6 + texture(soft, bp * 0.11).r * 0.4;
	vec3 coral = mix(vec3(0.10, 0.075, 0.035), vec3(0.30, 0.24, 0.13), smoothstep(0.38, 0.68, patch_n * 0.65 + spur * 0.35));
	float lagoon = smoothstep(30.0, 42.0, (wpos.x - edge(wpos.z)) / D);
	coral = mix(coral, vec3(0.55, 0.50, 0.37), lagoon * smoothstep(0.35, 0.5, patch_n));
	float path = (h + max(wpos.y, 0.0)) * 1.9;
	vec3 trans = exp(-vec3(0.42, 0.075, 0.05) * path);
	vec3 deep = vec3(0.001, 0.040, 0.105);
	vec3 water = coral * trans + deep * (1.0 - trans.g * trans.b);
	vec3 lit = vec3(0.02, 0.40, 0.42);
	water = mix(water, lit, v_thin * 0.6);
	float fres = 0.02 + 0.98 * pow(1.0 - clamp(dot(n, VIEW), 0.0, 1.0), 5.0);
	ALBEDO = mix(water, vec3(0.62, 0.68, 0.71) + 0.26 * smoothstep(0.25, 0.8, ns), foam);
	ROUGHNESS = mix(0.09, 0.9, foam);
	EMISSION = lit * v_thin * 0.25 * (1.0 - foam) * (1.0 - fres);
	n = normalize(n + (TANGENT * (r2.x + r1.x) + BINORMAL * (r2.y + r1.y)) * foam * 0.5);
	NORMAL = n;
}
