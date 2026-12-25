#version 460
#extension GL_EXT_ray_tracing : require
#extension GL_GOOGLE_include_directive : require

#include "hit.glsl"

// Makes its own light, less at its edges.
void main()
{
	Corner at;
	Material material = common_parts(at);
	float front = max(dot(-gl_WorldRayDirectionEXT, found.normal), 0.0);
	found.light = material.color * material.numbers.x * mix(0.45, 1.0, front);
}
