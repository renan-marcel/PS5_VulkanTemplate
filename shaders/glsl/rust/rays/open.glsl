// Needs LIT, a set, MAP, a binding of it, and room.glsl.
layout (set = LIT, binding = MAP) uniform sampler2DShadow map;

// How much of the lamp reaches a place, from its map.
float open_at(vec3 place, vec3 normal)
{
	vec3 to = room.light.xyz - place;
	vec4 at = room.map * vec4(place + normal * 0.006 * length(to), 1.0);
	vec3 point = vec3(at.xy / at.w * 0.5 + 0.5, at.z / at.w - 0.0002);
	if (at.w <= 0.0 || any(greaterThan(abs(point.xy - 0.5), vec2(0.5)))) {
		return 1.0;
	}
	float sum = 0.0;
	for (int i = 0; i < 9; i++) {
		vec2 moved = point.xy + vec2(i % 3 - 1, i / 3 - 1) / vec2(textureSize(map, 0));
		sum += textureLod(map, vec3(moved, point.z), 0.0);
	}
	return sum / 9.0;
}
