// Direction, length and height of each wave.
const vec4 WAVES[8] = vec4[](
	vec4(0.80, 0.60, 5.30, 0.0340), vec4(0.28, 0.96, 3.10, 0.0210), vec4(0.96, -0.28, 2.05, 0.0135),
	vec4(-0.60, 0.80, 1.27, 0.0080), vec4(0.352, 0.936, 0.71, 0.0036),
	// These are too fine for the mesh.
	vec4(0.936, 0.352, 0.43, 0.0020), vec4(-0.28, 0.96, 0.27, 0.0011), vec4(0.96, 0.28, 0.17, 0.0006));

struct Water {
	vec3 offset;
	vec3 normal;
};

// How high the rings of the impacts are at a distance.
float ring(float away, float age)
{
	float front = away - 1.5 * age;
	return 0.13 * exp(-age * 0.8) * exp(-front * front * 2.2) * cos(front * 8.0) * smoothstep(0.0, 0.15, age);
}

// A point of still water moves this far, on circles.
Water waves(vec2 place, int count)
{
	vec3 offset = vec3(0.0);
	vec2 slope = vec2(0.0);
	for (int i = 0; i < count; i++) {
		vec2 way = WAVES[i].xy;
		float number = 6.2831853 / WAVES[i].z;
		float height = WAVES[i].w * scene.strength;
		float turn = number * dot(way, place) - sqrt(9.81 * number) * scene.time;
		offset += vec3(way.x * cos(turn), sin(turn), way.y * cos(turn)).xyz * height * vec3(0.8, 1.0, 0.8);
		slope += way * cos(turn) * height * number;
	}
	for (int i = 0; i < 4; i++) {
		float age = scene.time - scene.impacts[i].z;
		vec2 way = place - scene.impacts[i].xy;
		float away = max(length(way), 1e-3);
		if (scene.impacts[i].w > 0.0 && age > 0.0) {
			offset.y += ring(away, age);
			slope += way / away * (ring(away + 0.01, age) - ring(away - 0.01, age)) / 0.02;
		}
	}
	return Water(offset, normalize(vec3(-slope.x, 1.0, -slope.y)));
}
