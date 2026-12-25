struct Object {
	vec4 ball;
	vec4 size; // Half of its box. The last is what it is.
};
layout (set = 0, binding = 0) uniform Scene {
	mat4 projection;
	mat4 view;
	vec4 eye;
	vec4 light;
} scene;
layout (set = 0, binding = 1) readonly buffer Boxes { Object boxes[]; };
layout (set = 0, binding = 2) readonly buffer Trees { Object trees[]; };

vec3 haze(vec3 way)
{
	float sun = pow(max(dot(way, scene.light.xyz), 0.0), 8.0);
	vec3 low = mix(vec3(0.66, 0.70, 0.76), vec3(0.98, 0.80, 0.58), sun * 0.8);
	return mix(low, vec3(0.24, 0.42, 0.68), pow(clamp(way.y, 0.0, 1.0), 0.65));
}

// Light, then the air in front of it.
vec3 outside(vec3 color, vec3 normal, vec3 place, float shine)
{
	vec3 way = place - scene.eye.xyz;
	float away = length(way);
	way /= away;
	float sun = max(dot(normal, scene.light.xyz), 0.0);
	vec3 around = mix(vec3(0.24, 0.23, 0.23), vec3(0.42, 0.47, 0.56), normal.y * 0.5 + 0.5);
	color *= around + sun * vec3(0.95, 0.84, 0.66);
	color = mix(color, haze(reflect(way, normal)), shine);
	return mix(haze(vec3(way.x, 0.0, way.z)), color, exp(-away * away / 220000.0));
}
