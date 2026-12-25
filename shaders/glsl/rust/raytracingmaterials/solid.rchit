#version 460
#extension GL_EXT_ray_tracing : require
#extension GL_GOOGLE_include_directive : require

#include "../rays/sky.glsl"
#include "hit.glsl"

// Matte surfaces scatter light, metal mirrors it.
void main()
{
	Corner at;
	Material material = common_parts(at);
	vec3 color = material.color * at.color;
	float metal = material.numbers.x;
	found.light = color * around(found.normal) * (1.0 - metal);
	found.sunlight = color * sun(found.normal) * (1.0 - metal);
	float edge = pow(1.0 - max(dot(-gl_WorldRayDirectionEXT, found.normal), 0.0), 5.0);
	found.mirror = mix(color, vec3(1.0), edge) * metal;
}
