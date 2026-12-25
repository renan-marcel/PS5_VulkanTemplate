#version 460
#extension GL_EXT_ray_tracing : require
#extension GL_GOOGLE_include_directive : require

#include "../rays/world.glsl"
#include "found.glsl"

layout (location = 0) rayPayloadInEXT Found found;
hitAttributeEXT vec2 inside;

vec3 turned(vec3 normal)
{
	// Scales that differ by axis bend normals the other way.
	return normalize((normal * gl_WorldToObjectEXT).xyz);
}

void main()
{
	Thing thing = things[gl_InstanceCustomIndexEXT];
	Material material = materials[thing.material];
	Corner at = corner(thing, gl_PrimitiveID, inside);
	// The triangle itself knows its side for sure. A smooth normal may point away
	// from the ray at an edge, where it is not used.
	vec3 plain = turned(out_of(thing, gl_PrimitiveID)), smoothed = turned(at.normal);
	float side = dot(plain, gl_WorldRayDirectionEXT) < 0.0 ? 1.0 : -1.0;
	bool good = dot(smoothed, gl_WorldRayDirectionEXT) * side < 0.0;
	found.normal = (good ? smoothed : plain) * side;
	found.far = gl_HitTEXT;
	found.color = material.color * (material.kind == 0 ? at.color : vec3(1.0));
	found.side = material.kind == 0 ? 0.0 : side;
}
