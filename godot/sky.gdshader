shader_type sky;
uniform sampler2D soft : repeat_enable, filter_linear_mipmap;
void sky() {
	float y = max(EYEDIR.y, 0.0);
	vec3 col = mix(vec3(0.36, 0.55, 0.72), vec3(0.035, 0.14, 0.42), pow(y, 0.5));
	if (EYEDIR.y > 0.01) { // trade-wind cumulus
		vec2 p = EYEDIR.xz / (EYEDIR.y + 0.12) * 0.16 + TIME * 0.0008;
		float c = texture(soft, p).r * 0.6 + texture(soft, p * 2.7).r * 0.27 + texture(soft, p * 7.0).r * 0.13;
		float m = smoothstep(0.53, 0.70, c) * smoothstep(0.01, 0.12, EYEDIR.y);
		col = mix(col, mix(vec3(0.88, 0.87, 0.85), vec3(0.50, 0.56, 0.64), smoothstep(0.62, 0.85, c)), m * 0.85);
	}
	if (LIGHT0_ENABLED) col += LIGHT0_COLOR * pow(max(dot(EYEDIR, LIGHT0_DIRECTION), 0.0), 900.0) * 6.0;
	COLOR = EYEDIR.y < 0.0 ? mix(col, vec3(0.03, 0.16, 0.24), smoothstep(0.0, -0.15, EYEDIR.y)) : col;
}
