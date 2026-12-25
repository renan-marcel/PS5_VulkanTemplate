// Light that a surface sends to the camera, or to another surface. `sun` is how
// much of the sun it gets, `open` how much of its half sphere is open, and
// `bounced` the light from other surfaces, or less than zero if nobody knows it.
vec3 lit(vec3 place, vec3 side, vec3 normal, vec3 back, vec4 color, float sun, float open, vec3 bounced)
{
	int part = part_of(place + side * 0.05);
	vec3 middle = normalize(scene.light.xyz + back);
	vec3 light = scene.sun.rgb * sun;
	vec3 gloss = scene.sun.rgb * sun * pow(max(dot(normal, middle), 0.0), 80.0) * color.a * 2.0;

	vec3 lamps = vec3(0.0);
	for (uint i = 0; i < scene.lamps_used; i++) {
		if (int(scene.lamps[i].w) != part) {
			continue;
		}
		vec3 way = scene.lamps[i].xyz - place;
		float square = dot(way, way);
		way *= inversesqrt(square);
		vec3 strong = scene.lamp_colors[i].rgb / (1.0 + square);
		lamps += strong;
		light += strong * max(dot(normal, way), 0.0) * mix(1.0, open, 0.5);
		gloss += strong * pow(max(dot(normal, normalize(way + back)), 0.0), 60.0) * color.a * 2.0;
	}
	// What walls send back inside, and next to nothing outside.
	vec3 around = part == 2 ? vec3(0.030, 0.035, 0.045) : vec3(0.05, 0.055, 0.065) + lamps * 0.22;
	light += bounced.r >= 0.0 ? bounced : around * (0.75 + 0.25 * normal.y) * open;
	return color.rgb * light + gloss;
}
