#include "scene.glsl"
#include "../common/outdoor.glsl"

layout (set = 0, binding = 1) uniform sampler2DArrayShadow map;

vec3 shade(vec3 position, vec3 normal, vec3 color, float shine)
{
	float free = sun_reaches(map, scene.map, scene.texel, position, normal);
	vec3 eye = normalize(scene.eye.xyz - position);
	return outdoor(color, normal, eye, normalize(scene.light.xyz), free, shine);
}
