#version 460
#extension GL_EXT_ray_tracing : require
#extension GL_GOOGLE_include_directive : require

#define WORLD 1
#include "../rays/world.glsl"
#include "found.glsl"

layout (location = 0) rayPayloadInEXT Found found;
hitAttributeEXT vec2 at;

void main()
{
	Thing thing = things[gl_InstanceCustomIndexEXT];
	Corner here = corner(thing, gl_PrimitiveID, at);
	Material material = materials[thing.material];
	vec3 normal = normalize((here.normal * gl_WorldToObjectEXT).xyz);
	found.color = here.color;
	found.far = gl_HitTEXT;
	found.inside = dot(normal, gl_WorldRayDirectionEXT) > 0.0;
	found.normal = found.inside ? -normal : normal;
	found.kind = material.kind;
	found.number = material.numbers.y;
}
