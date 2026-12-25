#include "../ssao/lens.glsl"
#include "../common/outdoor.glsl"

layout (set = 0, binding = 0) uniform Scene {
	mat4 projection;
	mat4 view;
	mat4 from_world; // To the shadow map.
	vec4 lens;
	vec4 eye;
	vec4 light;
	float density;   // How much light a meter of air catches.
	float reach;     // No ray is longer.
	float texel;     // Of the shadow map, in meters.
	uint steps;
	uint on;
	uint alone;      // Only the light in the air.
} scene;
layout (set = 0, binding = 1) uniform sampler2DArrayShadow map;

// From the camera's directions to those of the world.
vec3 to_world(vec3 way)
{
	return way * mat3(scene.view);
}

// How far along the camera's axis the surface of a pixel is.
float away_of(float depth)
{
	return depth >= 1.0 ? 1e4 : scene.lens.w / (depth + scene.lens.z);
}
