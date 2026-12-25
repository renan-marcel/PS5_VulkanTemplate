#version 460
#extension GL_EXT_ray_tracing : require
#extension GL_GOOGLE_include_directive : require

#define WORLD 1
#include "../rays/world.glsl"
#include "hit.glsl"

hitAttributeEXT vec2 inside;

void main()
{
	Thing thing = things[gl_InstanceCustomIndexEXT];
	Corner at = corner(thing, gl_PrimitiveID, inside);
	vec3 normal = normalize((at.normal * gl_WorldToObjectEXT).xyz);
	found = Hit(at.color, gl_HitTEXT, faceforward(normal, gl_WorldRayDirectionEXT, normal), materials[thing.material].numbers.x);
}
