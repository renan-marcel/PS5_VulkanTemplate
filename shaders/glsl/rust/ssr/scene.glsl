#include "../ssao/lens.glsl"

layout (set = 0, binding = 0) uniform Scene {
	mat4 projection;
	mat4 view;
	mat4 under; // The view of the world under the floor.
	vec4 lens;
	vec4 eye;
	vec4 light;
	uint way; // What surfaces mirror: 0 the sky, 1 also the floor's mirror, 2 the picture.
	uint sure; // Show where the picture has an answer.
} scene;

// Light without reflections. Directions are those of the world.
vec3 lit(vec3 color, vec3 normal)
{
	float sun = max(dot(normal, scene.light.xyz), 0.0);
	vec3 around = mix(vec3(0.30, 0.27, 0.25), vec3(0.46, 0.52, 0.62), normal.y * 0.5 + 0.5);
	return color * (around + sun * vec3(0.72, 0.66, 0.56));
}

vec3 sky(samplerCube around, vec3 way, float level)
{
	vec3 color = textureLod(around, vec3(way.x, -way.y, way.z), level).rgb;
	return pow(color / (color + 0.6), vec3(1.0 / 2.2));
}

// From the camera's directions to those of the world.
vec3 to_world(vec3 way)
{
	return way * mat3(scene.view);
}
